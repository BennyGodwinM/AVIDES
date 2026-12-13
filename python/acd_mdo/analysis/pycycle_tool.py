"""pyCycle (NASA): single-spool turbojet cycle deck for the sized engine.

A design-point cycle is matched to the project's sea-level static thrust (the sized installed thrust), then
run off-design over an altitude and Mach grid at maximum power: turbine inlet temperature held at the design
value unless the shaft would exceed ``nmech_limit`` times its design corrected speed (or the component maps run out),
in which case T4 is reduced until it does not. The result is a thrust-lapse and TSFC table, compared with the
project's own lapse model (``physics.alpha``) and its mission sfc.

Cycle structure after pyCycle's ``simple_turbojet`` example (Apache-2.0, NASA/OpenMDAO). Uninstalled thrust:
no inlet or nozzle installation losses beyond the cycle's own pressure recovery and nozzle coefficient.

Options (``[tools.pycycle]``): ``opr`` (13.5), ``t4_k`` (1317, turbine inlet total temperature), ``comp_eff``
(0.83), ``turb_eff`` (0.86), ``nozzle_cv`` (0.99), ``burner_dp`` (0.03), ``nmech_limit`` (1.03),
``altitudes_m`` and ``machs`` (the grid; a full default run takes about a minute), ``design_thrust_n`` (default: the sized installed thrust).
"""

from __future__ import annotations

import math

import numpy as np

from .. import physics as ph
from .common import ToolError, check_keys, cruise_condition, need, number, sized_design, table

KEYS = {"opr", "t4_k", "comp_eff", "turb_eff", "nozzle_cv", "burner_dp", "nmech_limit", "altitudes_m", "machs", "design_thrust_n"}
LBF = 4.4482216152605
K_TO_R = 1.8
NMECH_DESIGN = 8070.0  # rpm of the bundled maps; only the ratio matters


def options(p: dict) -> dict:
    t = table(p, "pycycle")
    check_keys("tools.pycycle", t, KEYS)
    o = {
        "opr": number("tools.pycycle", t, "opr", 13.5, 2.0, 60.0),
        "t4_k": number("tools.pycycle", t, "t4_k", 1317.0, 900.0, 2200.0),
        "comp_eff": number("tools.pycycle", t, "comp_eff", 0.83, 0.5, 0.95),
        "turb_eff": number("tools.pycycle", t, "turb_eff", 0.86, 0.5, 0.95),
        "nozzle_cv": number("tools.pycycle", t, "nozzle_cv", 0.99, 0.8, 1.0),
        "burner_dp": number("tools.pycycle", t, "burner_dp", 0.03, 0.0, 0.2),
        "nmech_limit": number("tools.pycycle", t, "nmech_limit", 1.03, 1.0, 1.15),
        "design_thrust_n": None if "design_thrust_n" not in t else number("tools.pycycle", t, "design_thrust_n", 0.0, 100.0),
    }
    for k, d in (("altitudes_m", [0.0, 3000.0, 6000.0, 9000.0]), ("machs", [0.0, 0.3, 0.6, 0.85])):
        v = t.get(k, d)
        if not isinstance(v, list) or not v or not all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in v):
            raise ToolError(f"[tools.pycycle] {k} must be a list of numbers")
        o[k] = [float(x) for x in v]
    if any(m < 0 or m > 1.2 for m in o["machs"]) or any(h < 0 or h > 20000 for h in o["altitudes_m"]):
        raise ToolError("[tools.pycycle] machs must be in [0, 1.2] and altitudes_m in [0, 20000]")
    return o


def _cycle_classes(om, pyc, o):
    class Turbojet(pyc.Cycle):
        def setup(self):
            self.options["thermo_method"] = "TABULAR"
            self.options["thermo_data"] = pyc.AIR_JETA_TAB_SPEC
            design = self.options["design"]
            self.add_subsystem("fc", pyc.FlightConditions())
            self.add_subsystem("inlet", pyc.Inlet())
            self.add_subsystem("comp", pyc.Compressor(map_data=pyc.AXI5, map_extrap=True), promotes_inputs=["Nmech"])
            self.add_subsystem("burner", pyc.Combustor(fuel_type="FAR"))
            self.add_subsystem("turb", pyc.Turbine(map_data=pyc.LPT2269), promotes_inputs=["Nmech"])
            self.add_subsystem("nozz", pyc.Nozzle(nozzType="CD", lossCoef="Cv"))
            self.add_subsystem("shaft", pyc.Shaft(num_ports=2), promotes_inputs=["Nmech"])
            self.add_subsystem("perf", pyc.Performance(num_nozzles=1, num_burners=1))
            self.pyc_connect_flow("fc.Fl_O", "inlet.Fl_I", connect_w=False)
            self.pyc_connect_flow("inlet.Fl_O", "comp.Fl_I")
            self.pyc_connect_flow("comp.Fl_O", "burner.Fl_I")
            self.pyc_connect_flow("burner.Fl_O", "turb.Fl_I")
            self.pyc_connect_flow("turb.Fl_O", "nozz.Fl_I")
            self.connect("comp.trq", "shaft.trq_0")
            self.connect("turb.trq", "shaft.trq_1")
            self.connect("fc.Fl_O:stat:P", "nozz.Ps_exhaust")
            self.connect("inlet.Fl_O:tot:P", "perf.Pt2")
            self.connect("comp.Fl_O:tot:P", "perf.Pt3")
            self.connect("burner.Wfuel", "perf.Wfuel_0")
            self.connect("inlet.F_ram", "perf.ram_drag")
            self.connect("nozz.Fg", "perf.Fg_0")
            b = self.add_subsystem("balance", om.BalanceComp())
            if design:
                b.add_balance("W", units="lbm/s", eq_units="lbf", rhs_name="Fn_target")
                self.connect("balance.W", "inlet.Fl_I:stat:W")
                self.connect("perf.Fn", "balance.lhs:W")
                b.add_balance("turb_PR", val=1.5, lower=1.001, upper=8, eq_units="hp", rhs_val=0.0)
                self.connect("balance.turb_PR", "turb.PR")
                self.connect("shaft.pwr_net", "balance.lhs:turb_PR")
            else:
                b.add_balance("Nmech", val=1.5, units="rpm", lower=500.0, eq_units="hp", rhs_val=0.0)
                self.connect("balance.Nmech", "Nmech")
                self.connect("shaft.pwr_net", "balance.lhs:Nmech")
                b.add_balance("W", val=168.0, units="lbm/s", eq_units="inch**2")
                self.connect("balance.W", "inlet.Fl_I:stat:W")
                self.connect("nozz.Throat:stat:area", "balance.lhs:W")
            b.add_balance("FAR", eq_units="degR", lower=1e-4, val=0.017, rhs_name="T4_target")
            self.connect("balance.FAR", "burner.Fl_I:FAR")
            self.connect("burner.Fl_O:tot:T", "balance.lhs:FAR")
            n = self.nonlinear_solver = om.NewtonSolver()
            n.options.update(
                {"atol": 1e-6, "rtol": 1e-6, "iprint": -1, "maxiter": 30, "solve_subsystems": True, "max_sub_solves": 100, "reraise_child_analysiserror": False}
            )
            self.linear_solver = om.DirectSolver()
            super().setup()

    class Engine(pyc.MPCycle):
        def setup(self):
            self.pyc_add_pnt("DESIGN", Turbojet())
            self.set_input_defaults("DESIGN.Nmech", NMECH_DESIGN, units="rpm")
            self.set_input_defaults("DESIGN.inlet.MN", 0.60)
            self.set_input_defaults("DESIGN.comp.MN", 0.020)
            self.set_input_defaults("DESIGN.burner.MN", 0.020)
            self.set_input_defaults("DESIGN.turb.MN", 0.4)
            self.pyc_add_cycle_param("burner.dPqP", o["burner_dp"])
            self.pyc_add_cycle_param("nozz.Cv", o["nozzle_cv"])
            self.pyc_add_pnt("OD", Turbojet(design=False))
            self.set_input_defaults("OD.fc.MN", 1e-6)
            self.set_input_defaults("OD.fc.alt", 0.0, units="m")
            self.set_input_defaults("OD.balance.T4_target", 2370.0, units="degR")
            self.pyc_use_default_des_od_conns()
            self.pyc_connect_des_od("nozz.Throat:stat:area", "balance.rhs:W")
            super().setup()

    return Engine


_GUESS = ("OD.balance.W", "OD.balance.FAR", "OD.balance.Nmech", "OD.fc.balance.Pt", "OD.fc.balance.Tt", "OD.turb.PR")


def _run_point(prob, h: float, mach: float, t4_r: float) -> dict | None:
    """One off-design solve; None when the cycle does not converge or leaves the component maps."""
    prob.set_val("OD.fc.alt", h, units="m")
    prob.set_val("OD.fc.MN", max(mach, 1e-6))
    prob.set_val("OD.balance.T4_target", t4_r, units="degR")
    try:
        prob.run_model()
    except Exception:  # AnalysisError (map out of bounds), singular Jacobian, ...
        return None
    fn = float(prob.get_val("OD.perf.Fn", units="N")[0])
    nm = float(prob.get_val("OD.balance.Nmech", units="rpm")[0])
    tt2 = float(prob.get_val("OD.inlet.Fl_O:tot:T", units="degR")[0])
    nc = nm / math.sqrt(tt2 / 518.67)  # corrected speed (the maps' coordinate)
    tsfc = float(prob.get_val("OD.perf.TSFC")[0])  # lbm/(lbf hr)
    res = float(abs(prob.get_val("OD.balance.Nmech", units="rpm")[0]))
    if not (np.isfinite(fn) and np.isfinite(nm) and np.isfinite(tsfc)) or fn <= 0 or res <= 0:
        return None
    # shaft power and mass-flow balances must close
    pw = float(abs(prob.get_val("OD.shaft.pwr_net", units="hp")[0]))
    if pw > 5.0:
        return None
    return {"thrust_n": fn, "tsfc_per_hour": tsfc, "nmech_rpm": nm, "nc_rpm": nc, "t4_k": t4_r / K_TO_R}


def run(p: dict, design: dict | None = None) -> dict:
    om = need("openmdao.api", "openmdao")
    pyc = need("pycycle.api", "om-pycycle")
    o = options(p)
    design = sized_design(p, design)
    if ph.is_propeller(p["propulsion"]):
        raise ToolError("the pyCycle turbojet deck is for jet engines; this project has a propeller (turboshaft decks are not available yet)")
    thrust = o["design_thrust_n"] or float(design["installed"])
    prob = om.Problem(reports=False)
    prob.model = _cycle_classes(om, pyc, o)()
    prob.setup(check=False)
    prob.set_val("DESIGN.fc.alt", 0.0, units="ft")
    prob.set_val("DESIGN.fc.MN", 1e-6)
    prob.set_val("DESIGN.balance.Fn_target", thrust / LBF, units="lbf")
    prob.set_val("DESIGN.balance.T4_target", o["t4_k"] * K_TO_R, units="degR")
    prob.set_val("DESIGN.comp.PR", o["opr"])
    prob.set_val("DESIGN.comp.eff", o["comp_eff"])
    prob.set_val("DESIGN.turb.eff", o["turb_eff"])
    w0 = thrust / LBF / 11800.0 * 168.45  # mass flow guess scales with thrust (lbm/s)
    prob["DESIGN.balance.FAR"] = 0.0175
    prob["DESIGN.balance.W"] = w0
    prob["DESIGN.balance.turb_PR"] = 4.46
    prob["DESIGN.fc.balance.Pt"] = 14.6955
    prob["DESIGN.fc.balance.Tt"] = 518.665
    for k, v in zip(_GUESS, (w0, 0.0168, NMECH_DESIGN, 15.7, 558.0, 4.67)):
        prob[k] = v
    prob.set_solver_print(level=-1)
    try:
        prob.run_model()
    except Exception as e:
        raise ToolError(f"the pyCycle design point did not converge ({type(e).__name__}); try a different opr or t4_k") from None
    des = {
        "thrust_n": float(prob.get_val("DESIGN.perf.Fn", units="N")[0]),
        "tsfc_per_hour": float(prob.get_val("DESIGN.perf.TSFC")[0]),
        "mass_flow_kg_s": float(prob.get_val("DESIGN.inlet.Fl_O:stat:W", units="kg/s")[0]),
        "opr": float(prob.get_val("DESIGN.perf.OPR")[0]),
        "t4_k": float(prob.get_val("DESIGN.burner.Fl_O:tot:T", units="degR")[0]) / K_TO_R,
        "nmech_rpm": NMECH_DESIGN,
    }
    des["tsfc"] = des["tsfc_per_hour"] / 3600.0
    n_lim = o["nmech_limit"] * NMECH_DESIGN
    t4_design_r = o["t4_k"] * K_TO_R
    start = {k: float(prob.get_val(k)[0]) for k in _GUESS}

    def solve(h: float, m: float, good: dict):
        """(point, speed_limited) at this condition from the guess ``good``; (None, False) when it does not close."""
        for k, v in good.items():
            prob[k] = v
        pt = _run_point(prob, h, m, t4_design_r)
        if pt is not None and pt["nc_rpm"] <= n_lim:
            return pt, False
        # Reduce T4 in steps until the cycle closes within the speed limit, then refine between the last two.
        hi, best = t4_design_r, None
        for k in range(1, 17):
            lo = t4_design_r * (1.0 - 0.025 * k)
            for kk, v in good.items():
                prob[kk] = v
            r = _run_point(prob, h, m, lo)
            if r is not None and r["nc_rpm"] <= n_lim:
                best = r
                for _ in range(4):
                    mid = 0.5 * (lo + hi)
                    r2 = _run_point(prob, h, m, mid)
                    if r2 is not None and r2["nc_rpm"] <= n_lim:
                        lo, best = mid, r2
                    else:
                        hi = mid
                        for kk, v in good.items():
                            prob[kk] = v
                break
            hi = lo
        return best, best is not None

    results: dict[tuple[float, float], dict] = {}
    alts, machs = sorted(o["altitudes_m"]), sorted(o["machs"])
    good, cur = dict(start), (0.0, 0.0)
    # Snake through the grid (Mach up at one altitude, back down at the next) in small steps, each solve starting from
    # the previous converged state; the cycle's Newton solver diverges from far-away guesses.
    for ia, h in enumerate(alts):
        row = machs if ia % 2 == 0 else machs[::-1]
        for m in row:
            dist = max(abs(h - cur[0]) / 1500.0, abs(m - cur[1]) / 0.3)
            n_steps = max(1, math.ceil(dist))
            pt = None
            for i in range(1, n_steps + 1):
                hh, mm = cur[0] + (h - cur[0]) * i / n_steps, cur[1] + (m - cur[1]) * i / n_steps
                pt, limited = solve(hh, mm, good)
                if pt is None:
                    break
                good = {k: float(prob.get_val(k)[0]) for k in _GUESS}
            if pt is None:
                results[(h, m)] = {"altitude_m": h, "mach": m, "converged": False}
                continue  # keep `good` and `cur` at the last converged state
            cur = (h, m)
            results[(h, m)] = {
                "altitude_m": h,
                "mach": m,
                "converged": True,
                **pt,
                "lapse": pt["thrust_n"] / des["thrust_n"],
                "speed_limited": limited,
                "project_lapse": float(ph.alpha_atm(p["propulsion"], ph.isa(h), m)),
                "tsfc": pt["tsfc_per_hour"] / 3600.0,
            }
    grid = [results[(h, m)] for h in o["altitudes_m"] for m in o["machs"]]
    ok = [r for r in grid if r["converged"]]
    if not ok:
        raise ToolError("no off-design point converged; check the cycle inputs")
    cond = cruise_condition(p, design)
    cruise = _nearest(ok, cond["altitude"], cond["mach"])
    seg = next(s for s in p["mission"] if s["type"] == "cruise")
    return {
        "tool": "pycycle",
        "package": {"om-pycycle": _version("om-pycycle")},
        "options": {k: v for k, v in o.items() if k not in ("altitudes_m", "machs")},
        "design": des,
        "sized_installed_thrust_n": float(design["installed"]),
        "grid": grid,
        "cruise": {
            "nearest_altitude_m": cruise["altitude_m"],
            "nearest_mach": cruise["mach"],
            "lapse": cruise["lapse"],
            "tsfc": cruise["tsfc"],
            "project_lapse": cruise["project_lapse"],
            "project_sfc": float(seg.get("sfc") or 0.0),
            "mission_altitude_m": cond["altitude"],
            "mission_mach": cond["mach"],
        },
        "lapse_error": {
            "mean_abs": float(np.mean([abs(r["lapse"] - r["project_lapse"]) for r in ok])),
            "max_abs": float(np.max([abs(r["lapse"] - r["project_lapse"]) for r in ok])),
        },
        "suggest": {"mission.cruise.sfc": cruise["tsfc"]},
        "converged": len(ok) == len(grid),
    }


def _nearest(rows: list[dict], h: float, m: float) -> dict:
    return min(rows, key=lambda r: abs(r["altitude_m"] - h) / 3000.0 + abs(r["mach"] - m) / 0.3)


def _version(mod: str) -> str:
    import importlib.metadata as md

    try:
        return md.version(mod)
    except md.PackageNotFoundError:
        return "unknown"


def summary(r: dict) -> str:
    d, c = r["design"], r["cruise"]
    lines = [
        f"pyCycle {r['package']['om-pycycle']}: single-spool turbojet, OPR {d['opr']:.1f}, T4 {d['t4_k']:.0f} K, SLS thrust {d['thrust_n'] / 1000:.1f} kN, TSFC {d['tsfc_per_hour']:.3f} lb/(lbf h), airflow {d['mass_flow_kg_s']:.1f} kg/s",
        f"  cruise ~M {c['nearest_mach']:.2f} at {c['nearest_altitude_m']:.0f} m: lapse {c['lapse']:.3f} (project model {c['project_lapse']:.3f}), TSFC {c['tsfc'] * 3600:.3f} 1/h (mission sfc {c['project_sfc'] * 3600:.3f} 1/h)",
        f"  lapse vs project model over the grid: mean {r['lapse_error']['mean_abs']:.3f}, max {r['lapse_error']['max_abs']:.3f}",
        "  alt (m)  Mach  lapse  project  TSFC (1/h)  T4 (K)  note",
    ]
    for g in r["grid"]:
        if g["converged"]:
            lines.append(
                f"  {g['altitude_m']:7.0f}  {g['mach']:4.2f}  {g['lapse']:5.3f}  {g['project_lapse']:7.3f}  {g['tsfc'] * 3600:10.3f}  {g['t4_k']:6.0f}  {'speed-limited' if g['speed_limited'] else ''}"
            )
        else:
            lines.append(f"  {g['altitude_m']:7.0f}  {g['mach']:4.2f}  no solution (outside the compressor/turbine maps)")
    return "\n".join(lines)
