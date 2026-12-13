"""pyCycle (NASA): turbojet or high-bypass turbofan cycle deck for the sized engine.

A design-point cycle is matched to the project's sea-level static thrust (the sized installed thrust), then
run off-design over an altitude and Mach grid at maximum power: turbine inlet temperature held at the design
value unless the shaft would exceed ``nmech_limit`` times its design corrected speed (or the component maps run out),
in which case T4 is reduced until it does not. The result is a thrust-lapse and TSFC table, compared with the
project's own lapse model (``physics.alpha``) and its mission sfc.

Cycle structure after pyCycle's ``simple_turbojet`` example (Apache-2.0, NASA/OpenMDAO). Uninstalled thrust:
no inlet or nozzle installation losses beyond the cycle's own pressure recovery and nozzle coefficient.

The turbofan architecture (``architecture = "turbofan"``, automatic when ``propulsion.kind`` is ``high_bypass``) is a
two-spool, separate-exhaust engine after pyCycle's ``high_bypass_turbofan`` example, reduced to fan, high-pressure compressor,
burner, HP and LP turbines and two nozzles (no booster, bleeds or customer power extraction), with tabular thermodynamics. The design
point is at sea-level static; off-design solves bypass ratio, both spool speeds and airflow at maximum T4. The speed limit
applies to the corrected speed of both spools.

Options (``[tools.pycycle]``): ``architecture`` (``"turbojet"`` or ``"turbofan"``), ``opr`` (13.5 turbojet, 30 turbofan), ``t4_k``
(1317 / 1600, turbine inlet total temperature), ``comp_eff`` (0.83 / 0.87), ``turb_eff`` (0.86 / 0.89), ``nozzle_cv`` (0.99),
``burner_dp`` (0.03 / 0.05), ``nmech_limit`` (1.03), turbofan only: ``bpr`` (5, design bypass ratio) and ``fan_pr`` (1.6, fan pressure ratio),
``altitudes_m`` and ``machs`` (the grid; a full default run takes about a minute), ``design_thrust_n`` (default: the sized installed thrust).
"""

from __future__ import annotations

import math

import numpy as np

from .. import physics as ph
from .common import ToolError, check_keys, cruise_condition, need, number, sized_design, table

KEYS = {
    "architecture",
    "bpr",
    "fan_pr",
    "opr",
    "t4_k",
    "comp_eff",
    "turb_eff",
    "nozzle_cv",
    "burner_dp",
    "nmech_limit",
    "altitudes_m",
    "machs",
    "design_thrust_n",
}
LBF = 4.4482216152605
K_TO_R = 1.8
NMECH_DESIGN = 8070.0  # rpm of the bundled maps; only the ratio matters
LP_DESIGN, HP_DESIGN = 4666.1, 14705.7  # turbofan spool speeds (rpm) of the example deck; only the ratios matter
ARCHITECTURES = ("turbojet", "turbofan")


def options(p: dict) -> dict:
    t = table(p, "pycycle")
    check_keys("tools.pycycle", t, KEYS)
    arch = t.get("architecture")
    if arch is None:
        arch = "turbofan" if p["propulsion"].get("kind") == "high_bypass" else "turbojet"
    if arch not in ARCHITECTURES:
        raise ToolError(f"[tools.pycycle] architecture must be one of {', '.join(ARCHITECTURES)}")
    tf = arch == "turbofan"
    if not tf and ("bpr" in t or "fan_pr" in t):
        raise ToolError("[tools.pycycle] bpr and fan_pr apply to the turbofan architecture only")
    n = "tools.pycycle"
    o = {
        "architecture": arch,
        "opr": number(n, t, "opr", 30.0 if tf else 13.5, 2.0, 80.0),
        "t4_k": number(n, t, "t4_k", 1600.0 if tf else 1317.0, 900.0, 2200.0),
        "comp_eff": number(n, t, "comp_eff", 0.87 if tf else 0.83, 0.5, 0.95),
        "turb_eff": number(n, t, "turb_eff", 0.89 if tf else 0.86, 0.5, 0.95),
        "nozzle_cv": number(n, t, "nozzle_cv", 0.99, 0.8, 1.0),
        "burner_dp": number(n, t, "burner_dp", 0.05 if tf else 0.03, 0.0, 0.2),
        "nmech_limit": number(n, t, "nmech_limit", 1.03, 1.0, 1.15),
        "design_thrust_n": None if "design_thrust_n" not in t else number(n, t, "design_thrust_n", 0.0, 100.0),
    }
    if tf:
        o["bpr"] = number(n, t, "bpr", 5.0, 2.0, 10.0)
        o["fan_pr"] = number(n, t, "fan_pr", 1.6, 1.1, 2.5)
        if o["fan_pr"] >= o["opr"]:
            raise ToolError("[tools.pycycle] fan_pr must be below opr")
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


def _turbofan_classes(om, pyc, o):
    class Turbofan(pyc.Cycle):
        def setup(self):
            self.options["thermo_method"] = "TABULAR"
            self.options["thermo_data"] = pyc.AIR_JETA_TAB_SPEC
            design = self.options["design"]
            add = self.add_subsystem
            add("fc", pyc.FlightConditions())
            add("inlet", pyc.Inlet())
            add("fan", pyc.Compressor(map_data=pyc.FanMap, map_extrap=True), promotes_inputs=[("Nmech", "LP_Nmech")])
            add("splitter", pyc.Splitter())
            add("hpc", pyc.Compressor(map_data=pyc.HPCMap, map_extrap=True), promotes_inputs=[("Nmech", "HP_Nmech")])
            add("burner", pyc.Combustor(fuel_type="FAR"))
            add("hpt", pyc.Turbine(map_data=pyc.HPTMap, map_extrap=True), promotes_inputs=[("Nmech", "HP_Nmech")])
            add("lpt", pyc.Turbine(map_data=pyc.LPTMap, map_extrap=True), promotes_inputs=[("Nmech", "LP_Nmech")])
            add("core_nozz", pyc.Nozzle(nozzType="CV", lossCoef="Cv"))
            add("byp_nozz", pyc.Nozzle(nozzType="CV", lossCoef="Cv"))
            add("lp_shaft", pyc.Shaft(num_ports=2), promotes_inputs=[("Nmech", "LP_Nmech")])
            add("hp_shaft", pyc.Shaft(num_ports=2), promotes_inputs=[("Nmech", "HP_Nmech")])
            add("perf", pyc.Performance(num_nozzles=2, num_burners=1))
            c = self.connect
            c("inlet.Fl_O:tot:P", "perf.Pt2")
            c("hpc.Fl_O:tot:P", "perf.Pt3")
            c("burner.Wfuel", "perf.Wfuel_0")
            c("inlet.F_ram", "perf.ram_drag")
            c("core_nozz.Fg", "perf.Fg_0")
            c("byp_nozz.Fg", "perf.Fg_1")
            c("fan.trq", "lp_shaft.trq_0")
            c("lpt.trq", "lp_shaft.trq_1")
            c("hpc.trq", "hp_shaft.trq_0")
            c("hpt.trq", "hp_shaft.trq_1")
            c("fc.Fl_O:stat:P", "core_nozz.Ps_exhaust")
            c("fc.Fl_O:stat:P", "byp_nozz.Ps_exhaust")
            b = add("balance", om.BalanceComp())

            def spool(name, shaft, var):
                # net shaft power zero; ``var`` is the turbine pressure ratio (design) or the spool speed (off-design)
                kw = {"val": 1.5, "eq_units": "hp", "use_mult": True, "mult_val": -1}
                if design:
                    b.add_balance(name, lower=1.001, upper=8, **kw)
                    c(f"balance.{name}", f"{var}.PR")
                else:
                    b.add_balance(name, units="rpm", lower=500.0, **kw)
                    c(f"balance.{name}", var)
                c(f"{shaft}.pwr_in_real", f"balance.lhs:{name}")
                c(f"{shaft}.pwr_out_real", f"balance.rhs:{name}")

            b.add_balance("FAR", eq_units="degR", lower=1e-4, val=0.017)
            c("balance.FAR", "burner.Fl_I:FAR")
            c("burner.Fl_O:tot:T", "balance.lhs:FAR")
            self.promotes("balance", inputs=[("rhs:FAR", "T4_MAX")])
            if design:
                b.add_balance("W", units="lbm/s", eq_units="lbf")
                c("balance.W", "fc.W")
                c("perf.Fn", "balance.lhs:W")
                self.promotes("balance", inputs=[("rhs:W", "Fn_DES")])
                spool("lpt_PR", "lp_shaft", "lpt")
                spool("hpt_PR", "hp_shaft", "hpt")
            else:
                b.add_balance("W", units="lbm/s", lower=10.0, upper=20000.0, eq_units="inch**2")
                c("balance.W", "fc.W")
                c("core_nozz.Throat:stat:area", "balance.lhs:W")
                b.add_balance("BPR", lower=1.0, upper=15.0, eq_units="inch**2")
                c("balance.BPR", "splitter.BPR")
                c("byp_nozz.Throat:stat:area", "balance.lhs:BPR")
                spool("lp_Nmech", "lp_shaft", "LP_Nmech")
                spool("hp_Nmech", "hp_shaft", "HP_Nmech")
            fl = self.pyc_connect_flow
            fl("fc.Fl_O", "inlet.Fl_I")
            fl("inlet.Fl_O", "fan.Fl_I")
            fl("fan.Fl_O", "splitter.Fl_I")
            fl("splitter.Fl_O1", "hpc.Fl_I")
            fl("hpc.Fl_O", "burner.Fl_I")
            fl("burner.Fl_O", "hpt.Fl_I")
            fl("hpt.Fl_O", "lpt.Fl_I")
            fl("lpt.Fl_O", "core_nozz.Fl_I")
            fl("splitter.Fl_O2", "byp_nozz.Fl_I")
            n = self.nonlinear_solver = om.NewtonSolver()
            n.options.update(
                {
                    "atol": 1e-8,
                    "rtol": 1e-99,
                    "iprint": -1,
                    "maxiter": 50,
                    "solve_subsystems": True,
                    "max_sub_solves": 1000,
                    "reraise_child_analysiserror": False,
                }
            )
            ls = n.linesearch = om.ArmijoGoldsteinLS()
            ls.options["maxiter"] = 3
            ls.options["rho"] = 0.75
            self.linear_solver = om.DirectSolver()
            super().setup()

    class Engine(pyc.MPCycle):
        def setup(self):
            self.pyc_add_pnt("DESIGN", Turbofan())
            for k, v in dict(inlet=0.6, fan=0.4578, hpc=0.25, burner=0.1, hpt=0.365, lpt=0.41).items():
                self.set_input_defaults(f"DESIGN.{k}.MN", v)
            self.set_input_defaults("DESIGN.splitter.BPR", o["bpr"])
            self.set_input_defaults("DESIGN.splitter.MN1", 0.31)
            self.set_input_defaults("DESIGN.splitter.MN2", 0.45)
            self.set_input_defaults("DESIGN.LP_Nmech", LP_DESIGN, units="rpm")
            self.set_input_defaults("DESIGN.HP_Nmech", HP_DESIGN, units="rpm")
            self.pyc_add_cycle_param("burner.dPqP", o["burner_dp"])
            self.pyc_add_cycle_param("core_nozz.Cv", o["nozzle_cv"])
            self.pyc_add_cycle_param("byp_nozz.Cv", o["nozzle_cv"])
            self.pyc_add_pnt("OD", Turbofan(design=False))
            self.set_input_defaults("OD.fc.MN", 1e-6)
            self.set_input_defaults("OD.fc.alt", 0.0, units="m")
            self.set_input_defaults("OD.fc.dTs", 0.0, units="degR")
            self.pyc_use_default_des_od_conns()
            self.pyc_connect_des_od("core_nozz.Throat:stat:area", "balance.rhs:W")
            self.pyc_connect_des_od("byp_nozz.Throat:stat:area", "balance.rhs:BPR")
            super().setup()

    return Engine


_GUESS = ("OD.balance.W", "OD.balance.FAR", "OD.balance.Nmech", "OD.fc.balance.Pt", "OD.fc.balance.Tt", "OD.turb.PR")
_GUESS_TF = (
    "OD.balance.W",
    "OD.balance.FAR",
    "OD.balance.BPR",
    "OD.balance.lp_Nmech",
    "OD.balance.hp_Nmech",
    "OD.fc.balance.Pt",
    "OD.fc.balance.Tt",
    "OD.hpt.PR",
    "OD.lpt.PR",
    "OD.fan.map.RlineMap",
    "OD.hpc.map.RlineMap",
)


def _resid_tj(prob) -> float:
    return float(abs(prob.get_val("OD.shaft.pwr_net", units="hp")[0]))


def _resid_tf(prob) -> float:
    return max(
        abs(float(prob.get_val(f"OD.{s}.pwr_in_real", units="hp")[0]) + float(prob.get_val(f"OD.{s}.pwr_out_real", units="hp")[0]))
        for s in ("lp_shaft", "hp_shaft")
    )


# Per architecture: balance guesses, the T4 input, the spool speed variables (with the design speed used as the corrected-speed
# reference), the shaft power residual that must close, and (turbofan) the bypass ratio output.
_SPECS = {
    "turbojet": {"guess": _GUESS, "t4": "OD.balance.T4_target", "speeds": (("OD.balance.Nmech", NMECH_DESIGN),), "resid": _resid_tj, "bpr": None},
    "turbofan": {
        "guess": _GUESS_TF,
        "t4": "OD.T4_MAX",
        "speeds": (("OD.balance.lp_Nmech", LP_DESIGN), ("OD.balance.hp_Nmech", HP_DESIGN)),
        "resid": _resid_tf,
        "bpr": "OD.balance.BPR",
    },
}


def _run_point(prob, spec: dict, h: float, mach: float, t4_r: float) -> dict | None:
    """One off-design solve; None when the cycle does not converge or leaves the component maps."""
    prob.set_val("OD.fc.alt", h, units="m")
    prob.set_val("OD.fc.MN", max(mach, 1e-6))
    prob.set_val(spec["t4"], t4_r, units="degR")
    try:
        prob.run_model()
    except Exception:  # AnalysisError (map out of bounds), singular Jacobian, ...
        return None
    fn = float(prob.get_val("OD.perf.Fn", units="N")[0])
    tt2 = float(prob.get_val("OD.inlet.Fl_O:tot:T", units="degR")[0])
    nms = [float(prob.get_val(v, units="rpm")[0]) for v, _ in spec["speeds"]]
    ncs = [nm / math.sqrt(tt2 / 518.67) for nm in nms]  # corrected speeds (the maps' coordinate)
    ratio = max(nc / d for nc, (_, d) in zip(ncs, spec["speeds"]))
    tsfc = float(prob.get_val("OD.perf.TSFC")[0])  # lbm/(lbf hr)
    if not (np.isfinite(fn) and np.isfinite(tsfc) and np.all(np.isfinite(nms)) and np.isfinite(tt2)) or fn <= 0 or min(nms) <= 0:
        return None
    # shaft power and mass-flow balances must close
    if spec["resid"](prob) > 5.0:
        return None
    pt = {"thrust_n": fn, "tsfc_per_hour": tsfc, "nmech_rpm": nms[0], "nc_rpm": ncs[0], "nc_ratio": ratio, "t4_k": t4_r / K_TO_R}
    if spec["bpr"]:
        pt["bpr"] = float(prob.get_val(spec["bpr"])[0])
    return pt


def run(p: dict, design: dict | None = None) -> dict:
    om = need("openmdao.api", "openmdao")
    pyc = need("pycycle.api", "om-pycycle")
    o = options(p)
    design = sized_design(p, design)
    if ph.is_propeller(p["propulsion"]):
        raise ToolError("the pyCycle decks are for jet engines; this project has a propeller (turboshaft decks are not available yet)")
    thrust = o["design_thrust_n"] or float(design["installed"])
    arch = o["architecture"]
    spec = _SPECS[arch]
    prob = om.Problem(reports=False)
    prob.model = (_turbofan_classes if arch == "turbofan" else _cycle_classes)(om, pyc, o)()
    prob.setup(check=False)
    prob.set_val("DESIGN.fc.alt", 0.0, units="ft")
    prob.set_val("DESIGN.fc.MN", 1e-6)
    if arch == "turbofan":
        w0 = thrust / LBF / 59.0  # airflow guess (lbm/s); about 59 lbf per lbm/s for a bypass ratio of 5
        prob.set_val("DESIGN.Fn_DES", thrust / LBF, units="lbf")
        prob.set_val("DESIGN.T4_MAX", o["t4_k"] * K_TO_R, units="degR")
        prob.set_val("DESIGN.fan.PR", o["fan_pr"])
        prob.set_val("DESIGN.fan.eff", min(o["comp_eff"] + 0.02, 0.95))
        prob.set_val("DESIGN.hpc.PR", o["opr"] / o["fan_pr"])
        prob.set_val("DESIGN.hpc.eff", o["comp_eff"])
        prob.set_val("DESIGN.hpt.eff", o["turb_eff"])
        prob.set_val("DESIGN.lpt.eff", min(o["turb_eff"] + 0.01, 0.95))
        prob.set_val("OD.T4_MAX", o["t4_k"] * K_TO_R, units="degR")
        prob["DESIGN.balance.FAR"] = 0.025
        prob["DESIGN.balance.W"] = w0
        prob["DESIGN.balance.lpt_PR"] = 4.0
        prob["DESIGN.balance.hpt_PR"] = 3.0
        prob["DESIGN.fc.balance.Pt"] = 14.7
        prob["DESIGN.fc.balance.Tt"] = 518.67
        guess = (w0, 0.025, o["bpr"], LP_DESIGN, HP_DESIGN, 14.7, 518.67, 3.0, 4.0, 2.0, 2.0)
    else:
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
        guess = (w0, 0.0168, NMECH_DESIGN, 15.7, 558.0, 4.67)
    for k, v in zip(spec["guess"], guess):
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
        "nmech_rpm": spec["speeds"][0][1],
    }
    if arch == "turbofan":
        des["bpr"] = float(prob.get_val("DESIGN.splitter.BPR")[0])
        des["fan_pr"] = o["fan_pr"]
    des["tsfc"] = des["tsfc_per_hour"] / 3600.0
    n_lim = o["nmech_limit"]
    t4_design_r = o["t4_k"] * K_TO_R
    start = {k: float(prob.get_val(k)[0]) for k in spec["guess"]}

    def solve(h: float, m: float, good: dict):
        """(point, speed_limited) at this condition from the guess ``good``; (None, False) when it does not close."""
        for k, v in good.items():
            prob[k] = v
        pt = _run_point(prob, spec, h, m, t4_design_r)
        if pt is not None and pt["nc_ratio"] <= n_lim:
            return pt, False
        # Reduce T4 in steps until the cycle closes within the speed limit, then refine between the last two.
        hi, best = t4_design_r, None
        for k in range(1, 17):
            lo = t4_design_r * (1.0 - 0.025 * k)
            for kk, v in good.items():
                prob[kk] = v
            r = _run_point(prob, spec, h, m, lo)
            if r is not None and r["nc_ratio"] <= n_lim:
                best = r
                for _ in range(4):
                    mid = 0.5 * (lo + hi)
                    r2 = _run_point(prob, spec, h, m, mid)
                    if r2 is not None and r2["nc_ratio"] <= n_lim:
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
                good = {k: float(prob.get_val(k)[0]) for k in spec["guess"]}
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
        "architecture": arch,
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


def _arch_label(d: dict) -> str:
    return f"two-spool turbofan (design BPR {d['bpr']:.1f}, fan PR {d['fan_pr']:.2f})" if "bpr" in d else "single-spool turbojet"


def summary(r: dict) -> str:
    d, c = r["design"], r["cruise"]
    lines = [
        f"pyCycle {r['package']['om-pycycle']}: {_arch_label(d)}, OPR {d['opr']:.1f}, T4 {d['t4_k']:.0f} K, SLS thrust {d['thrust_n'] / 1000:.1f} kN, TSFC {d['tsfc_per_hour']:.3f} lb/(lbf h), airflow {d['mass_flow_kg_s']:.1f} kg/s",
        f"  cruise ~M {c['nearest_mach']:.2f} at {c['nearest_altitude_m']:.0f} m: lapse {c['lapse']:.3f} (project model {c['project_lapse']:.3f}), TSFC {c['tsfc'] * 3600:.3f} 1/h (mission sfc {c['project_sfc'] * 3600:.3f} 1/h)",
        f"  lapse vs project model over the grid: mean {r['lapse_error']['mean_abs']:.3f}, max {r['lapse_error']['max_abs']:.3f}",
        "  alt (m)  Mach  lapse  project  TSFC (1/h)  T4 (K)  note",
    ]
    for g in r["grid"]:
        if g["converged"]:
            lines.append(
                f"  {g['altitude_m']:7.0f}  {g['mach']:4.2f}  {g['lapse']:5.3f}  {g['project_lapse']:7.3f}  {g['tsfc'] * 3600:10.3f}  {g['t4_k']:6.0f}  {'speed-limited' if g['speed_limited'] else ''}{' BPR %.2f' % g['bpr'] if 'bpr' in g else ''}"
            )
        else:
            lines.append(f"  {g['altitude_m']:7.0f}  {g['mach']:4.2f}  no solution (outside the compressor/turbine maps)")
    return "\n".join(lines)
