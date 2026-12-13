"""OpenConcept: electric and series-hybrid-electric propulsion sizing of the sized design (screening estimate).

The project is first sized with its own fuel-burning engine. This tool then swaps the powertrain for a battery and
electric motor (optionally a series hybrid: engine + generator + battery) and flies the project's mission with
OpenConcept's ``BasicMission`` (climb, cruise, descent: steady flight, throttle solved from thrust = drag + weight
component, motor / SOC battery components from ``openconcept.propulsion`` and ``openconcept.energy_storage``).

What it reports (propeller projects only):

* ``at_project_tow``: the energy, battery mass and motor power needed to fly the mission at the *project's* takeoff mass, and
  whether the mass budget of the fuel-burning aircraft (fuel + engine) could carry them ("drop-in" check).
* ``resized``: the takeoff mass after closing the weight loop with the electric powertrain (payload, fixed and wing
  mass fractions and the wing loading held at the project's values), the takeoff-mass delta against the fuel-burning
  sizing, and whether the loop closes at all.
* for a hybrid (``degree_of_hybridization`` < 1): the fuel burn, the battery energy share and the engine rating.

Approximations (all of this is a conceptual-design screening estimate, not a validated design):

* Climb, cruise and descent come from OpenConcept; cruise segments are merged into one cruise at the first cruise
  segment's altitude and speed with the summed range (differing later cruise conditions are reported as a note).
* Loiter segments are not OpenConcept phases; their energy is added analytically at the minimum-power speed at the
  cruise altitude and the mean mission weight.
* The project's ``fixed`` segments (taxi, takeoff, climb, landing allowances) are not flown. With ``fixed_segment_energy = true``
  their fuel fraction is converted to the equivalent shaft energy through the engine consumption and added to the energy
  need (default off: it is a weight allowance of the fuel-burning sizing, large for small aircraft, and where such a
  segment already contains the climb it double-counts it). The fuel burn is compared against the project's fuel for the
  flown (cruise and loiter) segments only, so the two are on the same footing. The takeoff and
  climb-constraint power of the project sets the motor rating floor.
* Propeller efficiency is the project's ``propulsion.eta`` (the project's sfc is a thrust-power sfc that already includes it).
* Battery specific energy is the pack value including losses; ``battery_reserve_soc`` is unusable reserve. No thermal
  management, inverter, wiring, cooling or battery-aging mass is modelled. Mass of the wing and fixed items scales with
  takeoff mass as in the project's simple weight model.

Options (``[tools.openconcept]``, unknown keys are an error): ``battery_specific_energy_wh_kg`` (300),
``battery_specific_power_kw_kg`` (5), ``battery_reserve_soc`` (0.1), ``motor_efficiency`` (0.97),
``motor_specific_power_kw_kg`` (5), ``propulsive_efficiency`` (project propulsion.eta), ``degree_of_hybridization``
(1 = all-electric; the share of the electrical energy that comes from the battery), ``generator_efficiency`` (0.95),
``generator_specific_power_kw_kg`` (5), ``engine_bsfc_kg_kwh`` (derived from the project's cruise sfc),
``engine_specific_power_kw_kg`` (project engine_specific), ``climb_rate_ft_min`` (500), ``descent_rate_ft_min`` (500),
``climb_speed_ratio`` (0.8, of the cruise equivalent airspeed), ``fixed_segment_energy`` (false), ``resize`` (true), ``max_iter`` (20), ``num_nodes`` (9).
"""

from __future__ import annotations

import math

import numpy as np

from .. import physics as ph
from .common import G0, ToolError, check_keys, need, number, sized_design, table

KEYS = {
    "battery_specific_energy_wh_kg",
    "battery_specific_power_kw_kg",
    "battery_reserve_soc",
    "motor_efficiency",
    "motor_specific_power_kw_kg",
    "propulsive_efficiency",
    "degree_of_hybridization",
    "generator_efficiency",
    "generator_specific_power_kw_kg",
    "engine_bsfc_kg_kwh",
    "engine_specific_power_kw_kg",
    "climb_rate_ft_min",
    "descent_rate_ft_min",
    "climb_speed_ratio",
    "fixed_segment_energy",
    "resize",
    "max_iter",
    "num_nodes",
}
FT_MIN = 0.3048 / 60.0
J_PER_KWH = 3.6e6


def options(p: dict) -> dict:
    t = table(p, "openconcept")
    check_keys("tools.openconcept", t, KEYS)
    w = "tools.openconcept"
    prop = p["propulsion"]
    if not ph.is_propeller(prop):
        raise ToolError('the openconcept tool needs a propeller project (propulsion.kind = "propeller"); jets have no shaft-power sizing here')
    cruise = next((s for s in p["mission"] if s["type"] == "cruise"), None)
    if cruise is None:
        raise ToolError("the project's mission has no cruise segment; the openconcept tool needs one")
    o = {
        "e_batt": number(w, t, "battery_specific_energy_wh_kg", 300.0, 20.0, 2000.0),
        "p_batt": number(w, t, "battery_specific_power_kw_kg", 5.0, 0.1, 50.0),
        "reserve_soc": number(w, t, "battery_reserve_soc", 0.1, 0.0, 0.8),
        "eta_m": number(w, t, "motor_efficiency", 0.97, 0.5, 1.0),
        "p_motor": number(w, t, "motor_specific_power_kw_kg", 5.0, 0.1, 50.0),
        "eta_p": number(w, t, "propulsive_efficiency", float(prop["eta"]), 0.2, 1.0),
        "hybrid": number(w, t, "degree_of_hybridization", 1.0, 0.0, 1.0),
        "eta_g": number(w, t, "generator_efficiency", 0.95, 0.5, 1.0),
        "p_gen": number(w, t, "generator_specific_power_kw_kg", 5.0, 0.1, 50.0),
        "climb_rate": number(w, t, "climb_rate_ft_min", 500.0, 50.0, 6000.0) * FT_MIN,
        "descent_rate": number(w, t, "descent_rate_ft_min", 500.0, 50.0, 6000.0) * FT_MIN,
        "climb_ratio": number(w, t, "climb_speed_ratio", 0.8, 0.3, 1.0),
        "max_iter": int(number(w, t, "max_iter", 12, 2, 100)),
        "num_nodes": int(number(w, t, "num_nodes", 9, 5, 31)),
        "resize": _flag(t, "resize", True),
        "fixed_energy": _flag(t, "fixed_segment_energy", False),
    }
    if o["num_nodes"] % 2 == 0:
        raise ToolError("[tools.openconcept] num_nodes must be odd (Simpson integration)")
    sfc = float(cruise.get("sfc") or 0.0)
    v = _cruise_speed(cruise)
    if "engine_bsfc_kg_kwh" in t:
        o["bsfc"] = number(w, t, "engine_bsfc_kg_kwh", 0.0, 0.05, 1.0) / J_PER_KWH
        o["bsfc_source"] = "option"
    elif sfc > 0:
        # project sfc: fuel weight per thrust per time; shaft-power sfc = sfc * eta / (g * V)  [kg/J]
        o["bsfc"] = sfc * float(prop["eta"]) / (G0 * v)
        o["bsfc_source"] = "project cruise sfc"
    else:
        o["bsfc"] = 0.0
        o["bsfc_source"] = "none"
    if o["hybrid"] < 1.0 and o["bsfc"] <= 0:
        raise ToolError("a hybrid needs an engine consumption: give a cruise sfc in the mission or [tools.openconcept] engine_bsfc_kg_kwh")
    o["p_engine"] = number(w, t, "engine_specific_power_kw_kg", p["masses"]["engine_specific"] * G0 / 1000.0, 0.1, 50.0)
    return o


def _flag(t: dict, key: str, default: bool) -> bool:
    v = t.get(key, default)
    if not isinstance(v, bool):
        raise ToolError(f"tools.openconcept.{key} must be true or false")
    return v


def _cruise_speed(seg: dict) -> float:
    a = ph.isa(float(seg.get("altitude") or 0.0))
    if seg.get("mach"):
        return float(seg["mach"]) * float(a.sound_speed)
    return float(seg["speed"])


def _aircraft_class(aero: dict, o: dict):
    om = need("openmdao.api", "openmdao")
    from openconcept.energy_storage import SOCBattery
    from openconcept.propulsion import SimpleMotor
    from openconcept.utilities import AddSubtractComp, Integrator

    h = o["hybrid"]

    class Aircraft(om.Group):
        def initialize(self):
            self.options.declare("num_nodes", default=1)
            self.options.declare("flight_phase", default=None)

        def setup(self):
            nn = self.options["num_nodes"]
            self.add_subsystem(
                "motor",
                SimpleMotor(num_nodes=nn, efficiency=o["eta_m"], weight_inc=1.0 / (o["p_motor"] * 1000.0)),
                promotes_inputs=["throttle", ("elec_power_rating", "ac|propulsion|motor|rating")],
            )
            self.add_subsystem(
                "prop",
                om.ExecComp(
                    "thrust = eta_p * shaft / Utrue",
                    thrust={"units": "N", "shape": (nn,)},
                    shaft={"units": "W", "shape": (nn,), "val": np.ones(nn)},
                    Utrue={"units": "m/s", "shape": (nn,), "val": np.full(nn, 50.0)},
                    eta_p={"val": o["eta_p"]},
                ),
                promotes_inputs=[("Utrue", "fltcond|Utrue")],
                promotes_outputs=["thrust"],
            )
            self.connect("motor.shaft_power_out", "prop.shaft")
            self.add_subsystem(
                "drag",
                om.ExecComp(
                    "drag = q * S * (cd0 + k1 * CL**2 + k2 * CL)",
                    drag={"units": "N", "shape": (nn,)},
                    q={"units": "Pa", "shape": (nn,), "val": np.full(nn, 1000.0)},
                    CL={"shape": (nn,), "val": np.full(nn, 0.5)},
                    S={"units": "m**2", "val": 10.0},
                    cd0={"val": aero["cd0"]},
                    k1={"val": aero["k1"]},
                    k2={"val": aero["k2"]},
                ),
                promotes_inputs=[("q", "fltcond|q"), ("CL", "fltcond|CL"), ("S", "ac|geom|wing|S_ref")],
                promotes_outputs=["drag"],
            )
            self.add_subsystem(
                "split",
                om.ExecComp(
                    "load_batt = h * load",
                    load_batt={"units": "W", "shape": (nn,)},
                    load={"units": "W", "shape": (nn,), "val": np.ones(nn)},
                    h={"val": h},
                ),
            )
            self.connect("motor.elec_load", "split.load")
            self.add_subsystem(
                "batt",
                SOCBattery(num_nodes=nn, specific_energy=o["e_batt"], specific_power=o["p_batt"] * 1000.0, efficiency=1.0),
                promotes_inputs=["duration", ("battery_weight", "ac|weights|W_battery")],
            )
            self.connect("split.load_batt", "batt.elec_load")
            if h < 1.0:
                self.add_subsystem(
                    "engine",
                    om.ExecComp(
                        "fuel_flow = (1 - h) * load * bsfc / eta_g",
                        fuel_flow={"units": "kg/s", "shape": (nn,)},
                        load={"units": "W", "shape": (nn,), "val": np.ones(nn)},
                        h={"val": h},
                        bsfc={"val": o["bsfc"]},
                        eta_g={"val": o["eta_g"]},
                    ),
                    promotes_outputs=["fuel_flow"],
                )
                self.connect("motor.elec_load", "engine.load")
                integ = self.add_subsystem(
                    "intfuel", Integrator(num_nodes=nn, method="simpson", diff_units="s", time_setup="duration"), promotes_inputs=["*"], promotes_outputs=["*"]
                )
                integ.add_integrand("fuel_used", rate_name="fuel_flow", val=1.0, units="kg")
                self.add_subsystem(
                    "weight",
                    AddSubtractComp(output_name="weight", input_names=["ac|weights|MTOW", "fuel_used"], units="kg", vec_size=[1, nn], scaling_factors=[1, -1]),
                    promotes_inputs=["*"],
                    promotes_outputs=["weight"],
                )
            else:
                from openconcept.utilities import LinearInterpolator

                self.add_subsystem(
                    "weight",
                    LinearInterpolator(num_nodes=nn, units="kg"),
                    promotes_inputs=[("start_val", "ac|weights|MTOW"), ("end_val", "ac|weights|MTOW")],
                    promotes_outputs=[("vec", "weight")],
                )

    return Aircraft


def _mission_problem(aero: dict, o: dict):
    om = need("openmdao.api", "openmdao")
    from openconcept.mission import BasicMission

    aircraft = _aircraft_class(aero, o)

    class Analysis(om.Group):
        def setup(self):
            iv = self.add_subsystem("ac", om.IndepVarComp(), promotes_outputs=["*"])
            iv.add_output("ac|geom|wing|S_ref", val=10.0, units="m**2")
            iv.add_output("ac|weights|MTOW", val=1000.0, units="kg")
            iv.add_output("ac|weights|W_battery", val=100.0, units="kg")
            iv.add_output("ac|propulsion|motor|rating", val=1e5, units="W")
            self.add_subsystem(
                "analysis",
                BasicMission(num_nodes=o["num_nodes"], aircraft_model=aircraft),
                promotes_inputs=["*"],
                promotes_outputs=["*"],
            )

    prob = om.Problem(reports=False)
    prob.model = Analysis()
    prob.model.nonlinear_solver = om.NewtonSolver(iprint=-1, solve_subsystems=True, maxiter=60, atol=1e-8, rtol=1e-14)
    prob.model.linear_solver = om.DirectSolver()
    prob.model.nonlinear_solver.linesearch = om.BoundsEnforceLS(bound_enforcement="scalar")
    prob.setup()
    return prob


def _flight(prob, cruise: dict, aero: dict, o: dict, w0: float, s: float, rating: float, rng: float, w_batt: float) -> dict:
    """Run climb + cruise + descent for takeoff mass ``w0`` (kg), wing area ``s`` (m2), range ``rng`` (m)."""
    nn = o["num_nodes"]
    h = float(cruise.get("altitude") or 0.0)
    atm = ph.isa(h)
    v = _cruise_speed(cruise)
    sigma = math.sqrt(float(atm.density) / float(ph.isa(0.0).density))
    u_cruise = v * sigma
    # climb no slower than 1.3 x clean stall at the takeoff mass (sea level)
    rho0 = float(ph.isa(0.0).density)
    v_stall = math.sqrt(2.0 * w0 * G0 / (rho0 * s * aero["cl_max_clean"]))
    u_climb = max(o["climb_ratio"] * u_cruise, 1.3 * v_stall)
    prob.set_val("ac|geom|wing|S_ref", s, units="m**2")
    prob.set_val("ac|weights|MTOW", w0, units="kg")
    prob.set_val("ac|weights|W_battery", w_batt, units="kg")
    prob.set_val("ac|propulsion|motor|rating", rating, units="W")
    prob.set_val("climb.fltcond|vs", np.full(nn, o["climb_rate"]), units="m/s")
    prob.set_val("cruise.fltcond|vs", np.zeros(nn), units="m/s")
    prob.set_val("descent.fltcond|vs", np.full(nn, -o["descent_rate"]), units="m/s")
    prob.set_val("climb.fltcond|Ueas", np.full(nn, u_climb), units="m/s")
    prob.set_val("cruise.fltcond|Ueas", np.full(nn, u_cruise), units="m/s")
    prob.set_val("descent.fltcond|Ueas", np.full(nn, u_climb), units="m/s")
    prob.set_val("cruise|h0", h, units="m")
    prob.set_val("mission_range", rng, units="m")
    prob.run_model()
    phases = ("climb", "cruise", "descent")
    peak_load = max(float(np.max(prob.get_val(f"{ph_}.motor.elec_load", units="W"))) for ph_ in phases)
    peak_throttle = max(float(np.max(prob.get_val(f"{ph_}.throttle"))) for ph_ in phases)
    soc_end = float(np.atleast_1d(prob.get_val("descent.batt.SOC_final"))[0])
    e_batt_wh = (1.0 - soc_end) * w_batt * o["e_batt"]
    fuel = float(np.atleast_1d(prob.get_val("descent.fuel_used_final", units="kg"))[0]) if o["hybrid"] < 1.0 else 0.0
    dur = {k: float(np.atleast_1d(prob.get_val(f"{k}.duration", units="s"))[0]) for k in phases}
    # converged: steady flight (zero horizontal acceleration) and the range closed
    res = max(float(np.max(np.abs(prob.get_val(f"{k}.accel_horiz")))) for k in phases)
    got = float(np.atleast_1d(prob.get_val("descent.ode_integ_phase.range_final", units="m"))[0])
    end_h = float(np.atleast_1d(prob.get_val("descent.ode_integ_phase.fltcond|h_final", units="m"))[0])
    return {
        "e_batt_wh": e_batt_wh,
        "fuel_kg": fuel,
        "peak_elec_w": peak_load,
        "peak_throttle": peak_throttle,
        "durations_s": dur,
        "u_climb": u_climb,
        "u_cruise_eas": u_cruise,
        "cl_cruise": float(np.mean(prob.get_val("cruise.fltcond|CL"))),
        "converged": bool(res < 1e-3 and abs(got - rng) < 1e-3 * rng + 1.0 and abs(end_h) < 1.0 and peak_throttle < 1.05 - 1e-6),
        "residuals": {"accel": res, "range_error_m": got - rng, "final_altitude_m": end_h},
    }


def _loiter(p: dict, aero: dict, o: dict, w_kg: float, s: float, h: float) -> dict:
    """Minimum-power loiter: electrical energy (J at the bus), duration (s) over all loiter segments."""
    t = sum(float(seg["endurance"]) for seg in p["mission"] if seg["type"] == "loiter")
    if t <= 0:
        return {"duration_s": 0.0, "elec_energy_j": 0.0, "elec_power_w": 0.0, "speed": 0.0}
    rho = float(ph.isa(h).density)
    cl = math.sqrt(3.0 * aero["cd0"] / aero["k1"])
    cd = aero["cd0"] + aero["k1"] * cl * cl + aero["k2"] * cl
    wt = w_kg * G0
    v = math.sqrt(2.0 * wt / (rho * s * cl))
    drag = wt * cd / cl
    shaft = drag * v / o["eta_p"]
    elec = shaft / o["eta_m"]
    return {"duration_s": t, "elec_energy_j": elec * t, "elec_power_w": elec, "speed": v}


class _Case:
    """Everything needed to evaluate the electric powertrain at one takeoff mass."""

    def __init__(self, p: dict, design: dict, o: dict):
        self.p, self.o = p, o
        self.d = design
        self.aero = ph.effective_aero(p)
        cruises = [s for s in p["mission"] if s["type"] == "cruise"]
        self.cruise = cruises[0]
        self.range = sum(float(s["range"]) for s in cruises)
        self.notes = []
        for s in cruises[1:]:
            if (
                abs(float(s.get("altitude") or 0.0) - float(self.cruise.get("altitude") or 0.0)) > 1.0
                or abs(_cruise_speed(s) - _cruise_speed(self.cruise)) > 0.5
            ):
                self.notes.append(f"cruise segment '{s['name']}' differs from '{self.cruise['name']}'; it was flown at the first cruise's altitude and speed")
        self.ws = float(design["ws"])  # N/m2, held
        self.w_ref = float(design["w0"])
        self.frac_other = (float(design["fixed"]) + float(design["wing"]) + float(design.get("lift_system") or 0.0)) / self.w_ref
        self.loading = float(design["installed"]) / (self.w_ref * G0)  # shaft W per N of weight
        self.prob = _mission_problem(self.aero, o)
        self.runs = 0

    def evaluate(self, w0: float) -> dict:
        """Powertrain masses and the resulting takeoff mass for a wing-loading-constant aircraft of takeoff mass ``w0``."""
        o, p = self.o, self.p
        s = w0 * G0 / self.ws
        h = float(self.cruise.get("altitude") or 0.0)
        rating0 = 4.0 * float(self.d["installed"]) * w0 / self.w_ref / o["eta_m"]
        f = _flight(self.prob, self.cruise, self.aero, o, w0, s, rating0, self.range, w_batt=1000.0)
        self.runs += 1
        lo = _loiter(p, self.aero, o, w0 - 0.5 * f["fuel_kg"], s, h)
        e_mission_j = f["e_batt_wh"] * 3600.0 / max(o["hybrid"], 1e-12) if o["hybrid"] > 0 else 0.0
        if o["hybrid"] <= 0:
            # no battery: the bus energy is not tracked by the SOC; rebuild it from fuel burn (fuel = bus energy * bsfc / eta_g)
            e_mission_j = f["fuel_kg"] * o["eta_g"] / o["bsfc"] if o["bsfc"] > 0 else 0.0
        e_fixed_j = 0.0
        if o["fixed_energy"] and o["bsfc"] > 0:
            # the project charges its takeoff / landing allowances as a fuel fraction; convert that fuel to the equivalent shaft energy
            keep = math.prod(float(sg["fraction"]) for sg in p["mission"] if sg["type"] == "fixed")
            e_fixed_j = (1.0 - keep) * w0 / o["bsfc"] / o["eta_m"]
        e_bus_j = e_mission_j + lo["elec_energy_j"] + e_fixed_j
        e_batt_j = o["hybrid"] * e_bus_j
        fuel_kg = (1.0 - o["hybrid"]) * e_bus_j * o["bsfc"] / o["eta_g"] * p["masses"]["fuel_reserve_factor"] if o["hybrid"] < 1.0 else 0.0
        # rated powers: the project's takeoff / climb sizing power or the mission peak, whichever is larger
        p_shaft_sizing = float(self.d["installed"]) * w0 / self.w_ref
        p_elec_rated = max(p_shaft_sizing / o["eta_m"], f["peak_elec_w"], lo["elec_power_w"])
        e_usable_wh = e_batt_j / 3600.0
        m_batt_energy = e_usable_wh / (o["e_batt"] * (1.0 - o["reserve_soc"]))
        m_batt_power = o["hybrid"] * p_elec_rated / (o["p_batt"] * 1000.0)
        m_batt = max(m_batt_energy, m_batt_power)
        m_motor = p_elec_rated * o["eta_m"] / (o["p_motor"] * 1000.0)
        m_gen = m_eng = 0.0
        if o["hybrid"] < 1.0:
            p_gen = (1.0 - o["hybrid"]) * p_elec_rated
            m_gen = p_gen / (o["p_gen"] * 1000.0)
            m_eng = p_gen / o["eta_g"] / (o["p_engine"] * 1000.0)
        w_new = float(p["masses"]["payload"]) + self.frac_other * w0 + m_motor + m_batt + m_gen + m_eng + fuel_kg
        return {
            "w0_in": w0,
            "w0_out": w_new,
            "wing_area": s,
            "battery_kg": m_batt,
            "battery_energy_limited": m_batt_energy >= m_batt_power,
            "battery_energy_kwh": e_batt_j / J_PER_KWH,
            "battery_nameplate_kwh": m_batt * o["e_batt"] / 1000.0,
            "bus_energy_kwh": e_bus_j / J_PER_KWH,
            "motor_kg": m_motor,
            "generator_kg": m_gen,
            "engine_kg": m_eng,
            "fuel_kg": fuel_kg,
            "motor_shaft_kw": p_elec_rated * o["eta_m"] / 1000.0,
            "motor_elec_kw": p_elec_rated / 1000.0,
            "mission_peak_elec_kw": f["peak_elec_w"] / 1000.0,
            "sizing_shaft_kw": p_shaft_sizing / 1000.0,
            "loiter": lo,
            "flight": f,
        }


def run(p: dict, design: dict | None = None) -> dict:
    import os
    import tempfile

    # OpenMDAO writes a '<script>_out' folder per problem into the working directory; keep it out of the user's folder
    old = os.environ.get("OPENMDAO_WORKDIR")
    with tempfile.TemporaryDirectory(prefix="acd_openconcept_") as tmp:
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
    case = _Case(p, design, o)
    w_ref = case.w_ref
    base = case.evaluate(w_ref)
    avail = w_ref - float(p["masses"]["payload"]) - case.frac_other * w_ref  # mass left for the powertrain and its energy
    need_mass = base["w0_out"] - float(p["masses"]["payload"]) - case.frac_other * w_ref
    drop_in = {
        "mass_available_kg": avail,
        "mass_required_kg": need_mass,
        "margin_kg": avail - need_mass,
        "feasible": bool(avail >= need_mass and base["flight"]["converged"]),
        **{
            k: base[k]
            for k in (
                "battery_kg",
                "battery_energy_kwh",
                "battery_nameplate_kwh",
                "motor_kg",
                "motor_shaft_kw",
                "generator_kg",
                "engine_kg",
                "fuel_kg",
                "bus_energy_kwh",
            )
        },
        "mission_peak_elec_kw": base["mission_peak_elec_kw"],
        "sizing_shaft_kw": base["sizing_shaft_kw"],
        "battery_energy_limited": base["battery_energy_limited"],
        "fuel_burning": {"fuel_kg": float(design["fuel"]), "engine_kg": float(design["engine"]), "installed_shaft_kw": float(design["installed"]) / 1000.0},
        "flight": base["flight"],
        "loiter": base["loiter"],
    }
    flown = (
        float(design["w0"])
        * (1.0 - math.prod(float(sg["fraction"]) for sg in design["mission"] if sg["l_over_d"] is not None))
        * float(p["masses"]["fuel_reserve_factor"])
    )
    drop_in["fuel_burning"]["fuel_flown_segments_kg"] = flown
    resized = None
    if o["resize"]:
        # weight loop W = f(W): fixed point first, then secant steps on the residual f(W) - W
        hist = [w_ref]
        pts = [(w_ref, base["w0_out"] - w_ref)]
        closed, diverged = False, False
        last = base
        for _ in range(o["max_iter"]):
            w_in, r_in = pts[-1]
            if abs(r_in) < 1e-3 * w_in:
                closed = True
                break
            if len(pts) < 2 or pts[-1][1] == pts[-2][1]:
                w_next = w_in + r_in
            else:
                (w_a, r_a), (w_b, r_b) = pts[-2], pts[-1]
                w_next = w_b - r_b * (w_b - w_a) / (r_b - r_a)
                if r_b > 0 and w_next <= w_b:  # a secant step against the residual's sign: take the plain fixed-point step
                    w_next = w_b + r_b
                w_next = min(max(w_next, 0.2 * w_b), 3.0 * w_b)
            if w_next > 20.0 * w_ref or w_next <= 0 or (w_next > 8.0 * w_ref and r_in > 0):
                diverged = True
                break
            last = case.evaluate(w_next)
            hist.append(w_next)
            pts.append((w_next, last["w0_out"] - w_next))
        if closed:
            fl = last["flight"]
            resized = {
                "closed": True,
                "w0_kg": last["w0_out"],
                "delta_w0_kg": last["w0_out"] - w_ref,
                "delta_w0_percent": 100.0 * (last["w0_out"] / w_ref - 1.0),
                "wing_area": last["wing_area"],
                "battery_kg": last["battery_kg"],
                "battery_energy_kwh": last["battery_energy_kwh"],
                "battery_nameplate_kwh": last["battery_nameplate_kwh"],
                "motor_kg": last["motor_kg"],
                "motor_shaft_kw": last["motor_shaft_kw"],
                "generator_kg": last["generator_kg"],
                "engine_kg": last["engine_kg"],
                "fuel_kg": last["fuel_kg"],
                "fuel_delta_percent": 100.0 * (last["fuel_kg"] / flown - 1.0) if flown > 0 else None,
                "flight": fl,
                "iterations": len(hist) - 1,
                "feasible": bool(fl["converged"]),
            }
        else:
            msg = (
                "the electric weight loop does not close (the powertrain and battery mass grow faster than the takeoff mass): the mission is not feasible at this specific energy"
                if diverged
                else f"the electric weight loop did not converge in {o['max_iter']} iterations; raise [tools.openconcept] max_iter"
            )
            resized = {"closed": False, "diverged": diverged, "w0_history_kg": hist, "message": msg}
    hyb = None
    if o["hybrid"] < 1.0:
        src = resized if resized and resized.get("closed") else drop_in
        hyb = {
            "degree_of_hybridization": o["hybrid"],
            "fuel_kg": src["fuel_kg"],
            "fuel_vs_fuel_burning_percent": 100.0 * (src["fuel_kg"] / flown - 1.0) if flown > 0 else None,
            "fuel_burning_flown_segments_kg": flown,
            "battery_kg": src["battery_kg"],
            "engine_kg": src["engine_kg"],
            "generator_kg": src["generator_kg"],
            "basis": "resized" if src is resized else "project takeoff mass",
        }
    return {
        "tool": "openconcept",
        "screening_estimate": True,
        "package": {"openconcept": _version("openconcept")},
        "options": {
            "battery_specific_energy_wh_kg": o["e_batt"],
            "battery_specific_power_kw_kg": o["p_batt"],
            "battery_reserve_soc": o["reserve_soc"],
            "motor_efficiency": o["eta_m"],
            "motor_specific_power_kw_kg": o["p_motor"],
            "propulsive_efficiency": o["eta_p"],
            "degree_of_hybridization": o["hybrid"],
            "generator_efficiency": o["eta_g"],
            "engine_bsfc_kg_kwh": o["bsfc"] * J_PER_KWH,
            "engine_bsfc_source": o["bsfc_source"],
            "climb_rate_ft_min": o["climb_rate"] / FT_MIN,
            "descent_rate_ft_min": o["descent_rate"] / FT_MIN,
            "num_nodes": o["num_nodes"],
        },
        "project": {
            "w0_kg": w_ref,
            "payload_kg": float(p["masses"]["payload"]),
            "wing_area": float(design["wing_area"]),
            "fuel_kg": float(design["fuel"]),
            "engine_kg": float(design["engine"]),
            "range_m": case.range,
            "cruise_altitude_m": float(case.cruise.get("altitude") or 0.0),
            "cruise_speed": _cruise_speed(case.cruise),
            "cd0": case.aero["cd0"],
            "k1": case.aero["k1"],
        },
        "at_project_tow": drop_in,
        "resized": resized,
        "hybrid": hyb,
        "notes": case.notes,
        "mission_runs": case.runs,
    }


def _version(mod: str) -> str:
    import importlib.metadata as md

    try:
        return md.version(mod)
    except md.PackageNotFoundError:
        return "unknown"


def summary(r: dict) -> str:
    pr, d, rs = r["project"], r["at_project_tow"], r["resized"]
    hybrid = r["options"]["degree_of_hybridization"] < 1.0
    kind = f"series hybrid (battery share {r['options']['degree_of_hybridization']:.2f})" if hybrid else "all-electric"
    lines = [
        f"OpenConcept {r['package']['openconcept']}: {kind} powertrain on the sized design (SCREENING ESTIMATE)",
        f"  battery    {r['options']['battery_specific_energy_wh_kg']:.0f} Wh/kg, {r['options']['battery_reserve_soc'] * 100:.0f} % reserve; motor {r['options']['motor_specific_power_kw_kg']:.1f} kW/kg, eta {r['options']['motor_efficiency']:.2f}",
        f"  project    W0 {pr['w0_kg']:.0f} kg, S {pr['wing_area']:.2f} m2, fuel {pr['fuel_kg']:.0f} kg, engine {pr['engine_kg']:.0f} kg, range {pr['range_m'] / 1852:.0f} nmi, CD0 {pr['cd0']:.4f}, k1 {pr['k1']:.4f}",
        f"  at project takeoff mass: bus energy {d['bus_energy_kwh']:.1f} kWh, battery {d['battery_kg']:.0f} kg ({d['battery_nameplate_kwh']:.1f} kWh nameplate), motor {d['motor_shaft_kw']:.0f} kW ({d['motor_kg']:.0f} kg)",
        f"    mass budget  need {d['mass_required_kg']:.0f} kg of powertrain+energy vs {d['mass_available_kg']:.0f} kg available -> "
        + ("FEASIBLE (drop-in)" if d["feasible"] else "NOT feasible without resizing"),
    ]
    if hybrid:
        lines.append(
            f"    hybrid  fuel {d['fuel_kg']:.1f} kg (fuel-burning aircraft {d['fuel_burning']['fuel_flown_segments_kg']:.1f} kg on the same segments), engine {d['engine_kg']:.0f} kg, generator {d['generator_kg']:.0f} kg"
        )
    if rs is None:
        pass
    elif rs["closed"]:
        lines.append(
            f"  resized    W0 {rs['w0_kg']:.0f} kg ({rs['delta_w0_kg']:+.0f} kg, {rs['delta_w0_percent']:+.1f} %), battery {rs['battery_kg']:.0f} kg, motor {rs['motor_shaft_kw']:.0f} kW, wing {rs['wing_area']:.2f} m2"
        )
        if hybrid:
            lines.append(f"    hybrid  fuel {rs['fuel_kg']:.1f} kg ({rs['fuel_delta_percent']:+.0f} % vs the fuel-burning aircraft's flown segments)")
    else:
        lines.append(f"  resized    {rs['message']}")
    for n in r["notes"]:
        lines.append(f"  note       {n}")
    fl = d["flight"]
    lines.append("  mission    " + ("converged" if fl["converged"] else "NOT converged (treat with care)"))
    return "\n".join(lines)
