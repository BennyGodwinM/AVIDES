"""Dymos: fuel-optimal mission profile (climb, cruise, loiter, descent) on the sized design.

Performance only (no flight dynamics or stability). The aircraft is a quasi-steady point mass: lift equals
the weight (``cos(gamma)`` taken as 1 in the lift and drag), thrust minus drag drives the flight-path angle,
and kinetic-energy changes are neglected. Controls are Mach and throttle in every phase; altitude, range and
mass are states, so a "cruise" may become a cruise-climb. Phases follow the project's mission: a dynamic
climb, then each cruise (fixed range) and loiter (fixed endurance) segment in order, then a descent to the
start altitude. Fixed-fraction segments named climb or descent are replaced by those phases; any other fixed
segment (start, taxi, takeoff) stays a fixed fuel allowance at the start.

Data come from the sizing engine: wing area, takeoff mass and installed thrust (jets) or power (propeller)
from the sized design, the polar from ``physics.effective_aero``, the lapse from ``physics.alpha_atm`` and the
specific fuel consumption of each segment. Fuel flow is ``sfc * thrust`` for jets and propellers alike (this
is how the sizing engine's Breguet segments use sfc; a propeller's thrust is ``eta * power / V``). The thrust
is the installed maximum (afterburning included for ``low_bypass_max``) times the throttle, burned at the
cruise sfc, so climb fuel is approximate for afterburning engines.

Options (``[tools.dymos]``): ``cruise`` (``optimize`` altitude and Mach in a window around the project's, or
``fixed`` at the project's), ``mach_window`` ([low, high] multipliers of the project Mach/speed, default
[0.7, 1.1]), ``altitude_max_factor`` (1.3), ``altitude_max`` (m, cap 18000), ``transcription`` (``radau`` |
``gauss-lobatto``), ``segments`` (per phase, default 3), ``order`` (3), ``objective`` (``fuel`` |
``fuel_and_time``), ``time_weight`` (kg of fuel per hour of flight time in ``fuel_and_time``), ``cl_fraction``
(maximum CL as a fraction of ``cl_max_clean``, 0.8), ``idle_throttle`` (0.05), ``max_gamma_deg`` (15, climb and descent), ``cruise_gamma_deg`` (3: largest climb or descent angle in cruise and loiter, which stops the optimizer from trading altitude between segments),
``ground_fraction`` (0.99: start/takeoff allowance used when a replaced fixed segment also covers takeoff),
``max_iter`` (200), ``tol`` (1e-6).
"""

from __future__ import annotations

import math

import numpy as np

from .. import physics as ph
from .common import ToolError, check_keys, need, number, sized_design, table

KEYS = {
    "cruise",
    "mach_window",
    "altitude_max_factor",
    "altitude_max",
    "transcription",
    "segments",
    "order",
    "objective",
    "time_weight",
    "cl_fraction",
    "idle_throttle",
    "max_gamma_deg",
    "cruise_gamma_deg",
    "ground_fraction",
    "max_iter",
    "tol",
}
G = ph.G0


def options(p: dict) -> dict:
    t = table(p, "dymos")
    check_keys("tools.dymos", t, KEYS)
    o: dict = {}
    o["cruise"] = str(t.get("cruise", "optimize")).lower()
    if o["cruise"] not in ("optimize", "fixed"):
        raise ToolError("[tools.dymos] cruise must be 'optimize' or 'fixed'")
    w = t.get("mach_window", [0.7, 1.1])
    if not (isinstance(w, (list, tuple)) and len(w) == 2 and all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in w)):
        raise ToolError("[tools.dymos] mach_window must be [low, high]")
    if not 0.1 <= w[0] <= 1.0 <= w[1] <= 2.0:
        raise ToolError("[tools.dymos] mach_window must satisfy 0.1 <= low <= 1 <= high <= 2")
    o["mach_window"] = (float(w[0]), float(w[1]))
    o["altitude_max_factor"] = number("tools.dymos", t, "altitude_max_factor", 1.3, 1.0, 3.0)
    o["altitude_max"] = number("tools.dymos", t, "altitude_max", 18000.0, 1000.0, 30000.0)
    o["transcription"] = str(t.get("transcription", "radau")).lower()
    if o["transcription"] not in ("radau", "gauss-lobatto"):
        raise ToolError("[tools.dymos] transcription must be 'radau' or 'gauss-lobatto'")
    o["segments"] = int(number("tools.dymos", t, "segments", 3, 2, 20))
    o["order"] = int(number("tools.dymos", t, "order", 3, 3, 7))
    o["objective"] = str(t.get("objective", "fuel")).lower()
    if o["objective"] not in ("fuel", "fuel_and_time"):
        raise ToolError("[tools.dymos] objective must be 'fuel' or 'fuel_and_time'")
    o["time_weight"] = number("tools.dymos", t, "time_weight", 0.0, 0.0, 1e5)
    o["cl_fraction"] = number("tools.dymos", t, "cl_fraction", 0.8, 0.2, 1.0)
    o["idle_throttle"] = number("tools.dymos", t, "idle_throttle", 0.05, 0.0, 0.5)
    o["max_gamma_deg"] = number("tools.dymos", t, "max_gamma_deg", 15.0, 1.0, 60.0)
    o["cruise_gamma_deg"] = number("tools.dymos", t, "cruise_gamma_deg", 3.0, 0.0, 30.0)
    o["ground_fraction"] = number("tools.dymos", t, "ground_fraction", 0.99, 0.9, 1.0)
    o["max_iter"] = int(number("tools.dymos", t, "max_iter", 200, 5, 5000))
    o["tol"] = number("tools.dymos", t, "tol", 1e-6, 1e-10, 1e-2)
    return o


def _speed_mach(seg: dict) -> float:
    if seg.get("mach"):
        return float(seg["mach"])
    a = ph.isa(float(seg.get("altitude") or 0.0))
    return float(seg["speed"]) / float(a.sound_speed)


def _speed(seg: dict) -> float:
    return _speed_mach(seg) * float(ph.isa(float(seg.get("altitude") or 0.0)).sound_speed)


def plan(p: dict, design: dict, o: dict) -> dict:
    """Mission phases and the fixed start allowance from the project's segments."""
    segs = p["mission"]
    flying = [s for s in segs if s["type"] in ("cruise", "loiter")]
    cruises = [s for s in flying if s["type"] == "cruise"]
    if not cruises:
        raise ToolError("the project's mission has no cruise segment; the Dymos mission needs one")
    allowance, notes = 1.0, []
    for s in segs:
        if s["type"] != "fixed":
            continue
        low = s["name"].lower()
        dynamic = "climb" in low or "descent" in low
        ground = any(k in low for k in ("takeoff", "taxi", "start"))
        if dynamic and not ground:
            notes.append(f"'{s['name']}' (fraction {s['fraction']:.4f}) replaced by a dynamic phase")
        elif dynamic:
            allowance *= o["ground_fraction"]
            notes.append(f"'{s['name']}' replaced by dynamic phases; start/takeoff allowance {o['ground_fraction']:.3f} kept")
        else:
            allowance *= float(s["fraction"])
            notes.append(f"'{s['name']}' kept as a fixed allowance ({s['fraction']:.4f})")
    h_ref = max(float(s.get("altitude") or 0.0) for s in cruises)
    m_ref = max(_speed_mach(s) for s in cruises)
    sfc0 = float(cruises[0]["sfc"])
    return {
        "segments": flying,
        "allowance": allowance,
        "notes": notes,
        "h_ref": h_ref,
        "m_ref": m_ref,
        "v_ref": _speed(cruises[0]),
        "sfc_climb": sfc0,
        "sfc_descent": float(cruises[-1]["sfc"]),
        "w0": float(design["w0"]),
        "reserve": float(p["masses"]["fuel_reserve_factor"]),
    }


def _ode_class(om):
    class MissionODE(om.ExplicitComponent):
        """Quasi-steady point-mass equations of motion; complex-step partials through physics.py."""

        def initialize(self):
            self.options.declare("num_nodes", types=int)
            self.options.declare("cfg", types=dict)

        def setup(self):
            nn = self.options["num_nodes"]
            for n, u in (("h", "m"), ("mass", "kg"), ("mach", None), ("throttle", None)):
                self.add_input(n, shape=nn, units=u)
            for n, u in (("hdot", "m/s"), ("rdot", "m/s"), ("mdot", "kg/s"), ("cl", None), ("sin_gamma", None), ("tas", "m/s")):
                self.add_output(n, shape=nn, units=u)
            self.declare_partials("*", "*", method="cs")
            self.declare_coloring(wrt="*", method="cs", num_full_jacs=2, show_summary=False, show_sparsity=False)

        def compute(self, inp, out):
            c = self.options["cfg"]
            aero, prop, s_ref, inst, sfc, v_ref = c["aero"], c["prop"], c["wing_area"], c["installed"], c["sfc"], c["v_ref"]
            is_prop = ph.is_propeller(prop)
            for i in range(self.options["num_nodes"]):
                a = ph.isa(inp["h"][i])
                m = inp["mach"][i]
                v = m * a.sound_speed
                q = 0.5 * a.density * v * v
                w = inp["mass"][i] * G
                cl = w / (q * s_ref)
                cd = aero["cd0"] + aero["k1"] * cl * cl + aero["k2"] * cl + ph.wave_drag(aero, m, cl)
                tmax = ph.alpha_atm(prop, a, m) * inst
                if is_prop:
                    tmax = tmax * prop["eta"] / v
                t = inp["throttle"][i] * tmax
                sg = (t - q * s_ref * cd) / w
                cg = np.sqrt(max(1.0 - sg * sg, 1e-6))
                out["hdot"][i] = v * sg
                out["rdot"][i] = v * cg
                # propeller: the project's sfc is the thrust-equivalent c = cbhp V / eta at the design speed, so burn power-based
                out["mdot"][i] = -(sfc * v / v_ref if is_prop else sfc) * t / G
                out["cl"][i] = cl
                out["sin_gamma"][i] = sg
                out["tas"][i] = v

    return MissionODE


def _bounds(o: dict, pl: dict, seg: dict | None, kind: str) -> dict:
    """Altitude and Mach bounds of a phase."""
    h_max = min(o["altitude_max"], max(pl["h_ref"] * o["altitude_max_factor"], pl["h_ref"] + 1000.0))
    lo, hi = o["mach_window"]
    if kind in ("cruise", "loiter") and o["cruise"] == "fixed" and seg and kind == "cruise":
        h = float(seg.get("altitude") or 0.0)
        m = _speed_mach(seg)
        return {"h": (max(h - 30.0, 0.0), h + 30.0), "mach": (m, m)}  # a window: SLSQP stalls on states with equal bounds
    if kind == "cruise":
        h = float(seg.get("altitude") or 0.0)
        m = _speed_mach(seg)
        return {"h": (0.0, h_max), "mach": (max(0.12, lo * m), hi * m)}
    return {"h": (0.0, h_max), "mach": (0.12, hi * pl["m_ref"])}


def _point(base: dict, aero: dict, h: float, m: float, mass: float) -> tuple[float, float, float, float]:
    """Speed, drag, maximum thrust and weight at a flight point (CL from L = W): the basis of the initial guess."""
    a = ph.isa(h)
    v = m * float(a.sound_speed)
    q = 0.5 * float(a.density) * v * v
    w = mass * G
    cl = w / (q * base["wing_area"])
    d = q * base["wing_area"] * (aero["cd0"] + aero["k1"] * cl * cl + aero["k2"] * cl + float(ph.wave_drag(aero, m, cl)))
    tmax = float(ph.alpha_atm(base["prop"], a, m)) * base["installed"]
    if ph.is_propeller(base["prop"]):
        tmax *= base["prop"]["eta"] / v
    return v, d, max(tmax, 1.0), w


def _guess(base: dict, aero: dict, o: dict, kind: str, seg: dict | None, h_a: float, h_b: float, m: float, mass: float, sfc: float) -> dict:
    """Consistent first guess of a phase: constant throttle, duration, range and end mass."""
    hm = 0.5 * (h_a + h_b)
    v, d, tmax, w = _point(base, aero, hm, m, mass)
    if kind == "climb":
        tau = min((d + 0.08 * w) / tmax, 1.0)
        sg = (tau * tmax - d) / w
        dur = max(h_b - h_a, 1.0) / (v * max(sg, 0.02))
    elif kind == "descent":
        tau = min(max((d - 0.05 * w) / tmax, o["idle_throttle"]), 1.0)
        sg = (tau * tmax - d) / w
        dur = max(h_a - h_b, 1.0) / (v * max(-sg, 0.02))
    else:
        tau = min(max(d / tmax, o["idle_throttle"]), 1.0)
        dur = float(seg["endurance"]) if kind == "loiter" else float(seg["range"]) / v
    t = tau * tmax
    if ph.is_propeller(base["prop"]):
        sfc = sfc * v / base["v_ref"]
    return {"tau": tau, "dur": dur, "range": v * dur, "mass_end": mass - sfc * t * dur / G}


def build(p: dict, design: dict, o: dict):
    om = need("openmdao.api", "openmdao")
    dm = need("dymos", "dymos")
    pl = plan(p, design, o)
    aero = ph.effective_aero(p)
    base = {
        "v_ref": pl["v_ref"],
        "aero": aero,
        "prop": p["propulsion"],
        "wing_area": float(design["wing_area"]),
        "installed": float(design["installed"]),
    }
    ode = _ode_class(om)
    h0 = 0.0
    w_start = pl["w0"] * pl["allowance"]
    prob = om.Problem(reports=False)
    traj = dm.Trajectory()
    prob.model.add_subsystem("traj", traj)

    def transcription():
        kw = {"num_segments": o["segments"], "order": o["order"], "compressed": True}
        return dm.Radau(**kw) if o["transcription"] == "radau" else dm.GaussLobatto(**kw)

    def add_phase(name, kind, seg, sfc, first=False, last=False):
        cfg = dict(base, sfc=sfc, v_ref=pl["v_ref"])
        phs = dm.Phase(ode_class=ode, ode_init_kwargs={"cfg": cfg}, transcription=transcription())
        b = _bounds(o, pl, seg, kind)
        if kind == "loiter":
            phs.set_time_options(fix_initial=False, fix_duration=True, duration_val=float(seg["endurance"]), units="s", duration_ref=1000.0)
        else:
            phs.set_time_options(fix_initial=first, duration_bounds=(30.0, 40000.0), units="s", duration_ref=1000.0)
        phs.add_state("h", rate_source="hdot", units="m", fix_initial=first, fix_final=last, lower=b["h"][0], upper=b["h"][1], ref=1e4, defect_ref=1e4)
        phs.add_state("r", rate_source="rdot", units="m", fix_initial=True, lower=0.0, ref=1e5, defect_ref=1e5)
        phs.add_state("mass", rate_source="mdot", units="kg", fix_initial=first, lower=0.2 * pl["w0"], upper=1.01 * pl["w0"], ref=pl["w0"], defect_ref=pl["w0"])
        phs.add_control("mach", lower=b["mach"][0], upper=b["mach"][1], opt=b["mach"][0] < b["mach"][1], val=0.5 * sum(b["mach"]), units=None)
        lo_t = o["idle_throttle"] if kind == "descent" else o["idle_throttle"]
        phs.add_control("throttle", lower=lo_t, upper=1.0, val=0.6, units=None)
        phs.add_path_constraint("cl", upper=o["cl_fraction"] * aero["cl_max_clean"])
        g = math.sin(math.radians(o["max_gamma_deg"] if kind in ("climb", "descent") else o["cruise_gamma_deg"]))
        phs.add_path_constraint("sin_gamma", lower=-g, upper=g)
        phs.add_timeseries_output(["cl", "tas", "sin_gamma"])
        if kind == "cruise":
            phs.add_boundary_constraint("r", loc="final", equals=float(seg["range"]), ref=1e5)
        return phs

    phases, objs = [], {}
    climb = add_phase("climb", "climb", None, pl["sfc_climb"], first=True)
    traj.add_phase("climb", climb)
    phases.append(("climb", "climb", None))
    objs["climb"] = climb
    for i, s in enumerate(pl["segments"]):
        n = f"seg{i + 1}"
        ph_ = add_phase(n, s["type"], s, float(s["sfc"]))
        traj.add_phase(n, ph_)
        objs[n] = ph_
        phases.append((n, s["type"], s))
    desc = add_phase("descent", "descent", None, pl["sfc_descent"], last=True)
    traj.add_phase("descent", desc)
    objs["descent"] = desc
    phases.append(("descent", "descent", None))
    names = [n for n, _, _ in phases]
    traj.link_phases(names, vars=["time", "h", "mass"])
    prob.model.add_subsystem(
        "obj",
        om.ExecComp(
            "J = (m0 - mf) + w * t / 3600.0",
            m0={"val": w_start, "units": "kg"},
            mf={"val": w_start, "units": "kg"},
            t={"val": 0.0, "units": "s"},
            w={"val": o["time_weight"]},
        ),
    )
    prob.model.connect(f"traj.{names[-1]}.timeseries.mass", "obj.mf", src_indices=[-1])
    prob.model.connect(f"traj.{names[-1]}.timeseries.time", "obj.t", src_indices=[-1])
    prob.model.add_objective("obj.J", ref=100.0)
    prob.driver = om.ScipyOptimizeDriver(optimizer="SLSQP", tol=o["tol"], maxiter=o["max_iter"], disp=False)
    prob.driver.declare_coloring()
    prob.setup(force_alloc_complex=False)
    # initial guesses: constant-altitude profile, speeds from the project
    h_c = pl["h_ref"]
    t_acc, mass = 0.0, w_start
    for n, kind, s in phases:
        b = _bounds(o, pl, s, kind)
        m_guess = 0.5 * sum(b["mach"]) if kind != "cruise" else _speed_mach(s)
        if kind == "loiter":
            m_guess = max(b["mach"][0], 0.6 * pl["m_ref"])
        h_a, h_b = {"climb": (h0, h_c), "descent": (h_c, h0)}.get(kind, (h_c, h_c))
        h_a, h_b = (min(max(x, b["h"][0]), b["h"][1]) for x in (h_a, h_b)) if kind not in ("climb", "descent") else (h_a, h_b)
        sfc = {"climb": pl["sfc_climb"], "descent": pl["sfc_descent"]}.get(kind) or float(s["sfc"])
        g = _guess(base, aero, o, kind, s, h_a, h_b, m_guess, mass, sfc)
        phs = objs[n]
        phs.set_time_val(initial=t_acc, duration=g["dur"])
        phs.set_state_val("h", [h_a, h_b])
        phs.set_state_val("r", [0.0, g["range"]])
        phs.set_state_val("mass", [mass, g["mass_end"]])
        phs.set_control_val("mach", m_guess)
        phs.set_control_val("throttle", g["tau"])
        t_acc += g["dur"]
        mass = g["mass_end"]
    return prob, pl, aero, phases, w_start


def _version(mod: str) -> str:
    import importlib.metadata as md

    try:
        return md.version(mod)
    except md.PackageNotFoundError:
        return "unknown"


def run(p: dict, design: dict | None = None) -> dict:
    """Run in a scratch directory: OpenMDAO writes its ``*_out`` folders (coloring, reports) to ``OPENMDAO_WORKDIR``."""
    import os
    import tempfile

    old = os.environ.get("OPENMDAO_WORKDIR")
    with tempfile.TemporaryDirectory(prefix="acd_dymos_") as tmp:
        os.environ["OPENMDAO_WORKDIR"] = tmp
        try:
            return _run(p, design)
        finally:
            if old is None:
                os.environ.pop("OPENMDAO_WORKDIR", None)
            else:
                os.environ["OPENMDAO_WORKDIR"] = old


def _run(p: dict, design: dict | None = None) -> dict:
    o = options(p)
    design = sized_design(p, design)
    prob, pl, aero, phases, w_start = build(p, design, o)
    result = prob.run_driver()
    failed = not bool(result.success if hasattr(result, "success") else result is False)
    out_phases = []
    mass_prev = w_start
    t_tot = r_tot = 0.0
    for n, kind, s in phases:
        ts = lambda v: np.real(prob.get_val(f"traj.{n}.timeseries.{v}")).reshape(-1)  # noqa: E731
        t, h, r, m, mach, thr, cl, tas = (ts(k) for k in ("time", "h", "r", "mass", "mach", "throttle", "cl", "tas"))
        dur = float(t[-1] - t[0])
        label = {"climb": "Climb", "descent": "Descent"}.get(kind) or s["name"]
        out_phases.append(
            {
                "phase": n,
                "name": label,
                "type": kind,
                "fuel_kg": float(m[0] - m[-1]),
                "time_s": dur,
                "range_m": float(r[-1] - r[0]),
                "altitude_start_m": float(h[0]),
                "altitude_end_m": float(h[-1]),
                "mach_mean": float(np.mean(mach)),
                "tas_mean_ms": float(np.mean(tas)),
                "throttle_mean": float(np.mean(thr)),
                "cl_max": float(np.max(cl)),
                "profile": {
                    "time_s": [float(x - t[0]) for x in t],
                    "altitude_m": [float(x) for x in h],
                    "mach": [float(x) for x in mach],
                    "mass_kg": [float(x) for x in m],
                },
            }
        )
        mass_prev = float(m[-1])
        t_tot += dur
        r_tot += float(r[-1] - r[0])
    burned = w_start - mass_prev
    allowance_fuel = pl["w0"] - w_start
    total = burned + allowance_fuel
    sizing_mission = float(design["fuel"]) / pl["reserve"]
    cruise_ph = [x for x in out_phases if x["type"] == "cruise"]
    frac_climb = out_phases[0]
    implied = pl["reserve"] * total / pl["w0"]
    cons = _constraint_violation(prob, phases)
    warnings = _bound_warnings(o, pl, phases, out_phases)
    converged = (not failed) and cons < 1e-3 * 1.0
    res = {
        "tool": "dymos",
        "package": {"dymos": _version("dymos"), "openmdao": _version("openmdao")},
        "options": {
            k: o[k] for k in ("cruise", "mach_window", "transcription", "segments", "order", "objective", "time_weight", "cl_fraction", "idle_throttle")
        },
        "model": {
            "takeoff_mass_kg": pl["w0"],
            "start_allowance": pl["allowance"],
            "wing_area_m2": float(design["wing_area"]),
            "installed": float(design["installed"]),
            "aero": {k: float(aero[k]) for k in ("cd0", "k1", "k2", "cl_max_clean")},
            "notes": pl["notes"],
        },
        "phases": [{k: v for k, v in x.items() if k != "profile"} for x in out_phases],
        "profile": {x["phase"]: x["profile"] for x in out_phases},
        "fuel": {
            "allowance_kg": allowance_fuel,
            "flight_kg": burned,
            "mission_kg": total,
            "mission_with_reserve_kg": total * pl["reserve"],
            "reserve_factor": pl["reserve"],
            "sizing_mission_kg": sizing_mission,
            "sizing_with_reserve_kg": float(design["fuel"]),
            "ratio_to_sizing": total / sizing_mission if sizing_mission else None,
        },
        "time_s": t_tot,
        "range_m": r_tot,
        "cruise": [
            {
                "name": x["name"],
                "altitude_start_m": x["altitude_start_m"],
                "altitude_end_m": x["altitude_end_m"],
                "mach_mean": x["mach_mean"],
                "tas_mean_ms": x["tas_mean_ms"],
            }
            for x in cruise_ph
        ],
        "suggest": {
            "fuel_fraction": implied,
            "sizing_fuel_fraction": float(design["fuel_fraction"]) if "fuel_fraction" in design else float(design["fuel"]) / pl["w0"],
            "climb_fraction": 1.0 - frac_climb["fuel_kg"] / w_start,
            "descent_fraction": 1.0 - out_phases[-1]["fuel_kg"] / max(out_phases[-1]["profile"]["mass_kg"][0], 1.0),
        },
        "max_constraint_violation": cons,
        "optimizer_success": not failed,
        "warnings": warnings,
        "converged": bool(converged),
    }
    return res


def _bound_warnings(o: dict, pl: dict, phases: list, out: list) -> list[str]:
    """Say where the optimum sits on a window edge: the answer then depends on that option, not on the physics."""
    w = []
    if o["cruise"] != "optimize":
        return w
    for (_, kind, seg), x in zip(phases, out):
        if kind != "cruise":
            continue
        b = _bounds(o, pl, seg, kind)
        hm = max(x["altitude_start_m"], x["altitude_end_m"], max(x["profile"]["altitude_m"]))
        if hm >= 0.995 * b["h"][1]:
            w.append(f"'{x['name']}' reaches the altitude cap of {b['h'][1]:.0f} m (raise altitude_max_factor or altitude_max)")
        lo, hi = min(x["profile"]["mach"]), max(x["profile"]["mach"])
        if lo <= 1.005 * b["mach"][0] or hi >= 0.995 * b["mach"][1]:
            w.append(f"'{x['name']}' sits on the Mach window edge [{b['mach'][0]:.2f}, {b['mach'][1]:.2f}] (change mach_window)")
    return w


def _constraint_violation(prob, phases) -> float:
    """Largest path or boundary violation of the converged solution (collocation defects are solved by the optimizer)."""
    v = 0.0
    for n, kind, s in phases:
        if kind == "cruise":
            r = np.real(prob.get_val(f"traj.{n}.timeseries.r")).reshape(-1)
            v = max(v, abs(float(r[-1]) - float(s["range"])) / float(s["range"]))
    return v


def summary(r: dict) -> str:
    f, m = r["fuel"], r["model"]
    lines = [
        f"Dymos {r['package']['dymos']}: point-mass mission optimization ({r['options']['transcription']}, {r['options']['segments']} segments x order {r['options']['order']}, cruise {r['options']['cruise']})",
        f"  model      W0 {m['takeoff_mass_kg']:.0f} kg, S {m['wing_area_m2']:.2f} m2, CD0 {m['aero']['cd0']:.4f}, k1 {m['aero']['k1']:.4f}",
    ]
    for x in r["phases"]:
        lines.append(
            f"  {x['name'][:22]:22s} {x['fuel_kg']:8.1f} kg  {x['time_s'] / 60:7.1f} min  {x['range_m'] / 1852:7.1f} nmi  h {x['altitude_start_m']:6.0f}->{x['altitude_end_m']:6.0f} m  M {x['mach_mean']:.2f}"
        )
    lines += [
        f"  allowance  {f['allowance_kg']:.1f} kg (fixed start/takeoff fraction)",
        f"  mission    {f['mission_kg']:.1f} kg in {r['time_s'] / 3600:.2f} h, {r['range_m'] / 1852:.0f} nmi; sizing engine {f['sizing_mission_kg']:.1f} kg (ratio {f['ratio_to_sizing']:.3f})",
        f"  fuel frac  {r['suggest']['fuel_fraction']:.4f} with reserve (sizing used {r['suggest']['sizing_fuel_fraction']:.4f})",
        *[f"  warning    {x}" for x in r.get("warnings", [])],
        "  converged  " + ("yes" if r["converged"] else "NO (treat the numbers with care)"),
    ]
    return "\n".join(lines)
