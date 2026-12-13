"""Vertical-lift sizing, mirroring ``acd_core::rotorcraft`` line for line.

Hover and climb by momentum theory, edgewise forward flight (Glauert induced velocity, profile,
parasite), wing-borne cruise, power cases, gross-weight closure and the disk-loading sweep.
Everything is SI. Inputs may be real or complex where the arithmetic allows (the closure's
branch decisions use real parts), but the weight closure is an iteration: see ``optimize_vtol``
for how derivatives are taken.
"""

from __future__ import annotations

import copy
import math
from dataclasses import dataclass, field

import numpy as np

from .physics import G0, isa_offset

try:
    import tomllib
except ModuleNotFoundError:  # Python 3.10
    import tomli as tomllib  # type: ignore

KINDS = ("helicopter", "compound", "tiltrotor", "tiltwing", "lift_cruise", "multicopter")
ROLES = ("lift", "tilt", "cruise")
MOUNTS = ("auto", "wingtip", "boom", "tail", "nose")
DEFAULT_BLADES = 3


class VtolError(ValueError):
    pass


def _re(x) -> float:
    return float(np.real(x))


# ---- strict loader -------------------------------------------------------------------------------------

_ROTOR = {
    "name": None,
    "count": 1,
    "role": "lift",
    "figure_of_merit": 0.72,
    "solidity": 0.10,
    "tip_speed": 200.0,
    "cd0_blade": 0.010,
    "prop_efficiency": 0.82,
    "radius_m": None,
    "blades": None,
    "mount": "auto",
    "stowed_in_cruise": False,
}
_WING = {"wing_loading": None, "cd0": 0.030, "k": 0.055, "cruise_lift_fraction": 1.0, "download_fraction": 0.0}
_REQ = {
    "hover_altitude": 0.0,
    "hover_delta_isa": 0.0,
    "hover_margin": 1.05,
    "vertical_climb_rate": 0.0,
    "engines": 2,
    "oei_rating": 1.25,
    "oei_hover_fraction": 0.0,
    "cruise_speed": None,
    "max_speed": 0.0,
    "oei_flight_speed": 0.0,
    "engine_lapse_exponent": 0.0,
    "transmission_efficiency": 1.0,
    "cruise_altitude": 0.0,
    "cruise_delta_isa": 0.0,
    "parasite_coefficient": 0.0,
}
_MASS = {
    "payload": None,
    "empty_fraction": 0.0,
    "weight_model": "fraction",
    "powerplant_specific": None,
    "energy_density": None,
    "specific_fuel_consumption": None,
    "hover_time": 0.0,
    "cruise_range": None,
    "reserve_factor": 1.20,
    "drive_efficiency": 0.90,
}
_TOP = {"name": None, "kind": "helicopter", "disk_loading": None, "rotors": None, "wing": None, "requirements": None, "masses": None, "ndarc": None}


def _table(raw, schema: dict, where: str) -> dict:
    """Fill defaults and reject unknown or missing fields (serde ``deny_unknown_fields``)."""
    if not isinstance(raw, dict):
        raise VtolError(f"{where} must be a table")
    unknown = sorted(set(raw) - set(schema))
    if unknown:
        raise VtolError(f"unknown field `{unknown[0]}` in {where}")
    out = {}
    for k, default in schema.items():
        if k in raw:
            out[k] = raw[k]
        elif default is None and k not in ("energy_density", "specific_fuel_consumption", "wing", "radius_m", "blades", "ndarc"):
            raise VtolError(f"missing field `{k}` in {where}")
        else:
            out[k] = default
    return out


def normalise(raw: dict) -> dict:
    """Validate a parsed project and return it with every default filled in."""
    p = _table(raw, _TOP, "project")
    if p["kind"] not in KINDS:
        raise VtolError(f"unknown kind `{p['kind']}`")
    if not isinstance(p["rotors"], list):
        raise VtolError("rotors must be an array of [[rotors]] tables")
    p["rotors"] = [_table(r, _ROTOR, f"rotors[{i}]") for i, r in enumerate(p["rotors"])]
    for r in p["rotors"]:
        if r["role"] not in ROLES:
            raise VtolError(f"unknown rotor role `{r['role']}`")
        if r["mount"] not in MOUNTS:
            raise VtolError(f"unknown rotor mount `{r['mount']}`")
    if p["wing"] is not None:
        p["wing"] = _table(p["wing"], _WING, "wing")
    p["requirements"] = _table(p["requirements"], _REQ, "requirements")
    p["masses"] = _table(p["masses"], _MASS, "masses")
    q = p["requirements"]
    if q["parasite_coefficient"] <= 0.0:
        # NDARC drag-area trends in m2 per kN^(2/3): 0.0343 k with k = 2.5 (helicopter), 1.6 (tiltrotor), 1.4 (turboprop).
        q["parasite_coefficient"] = {
            "helicopter": 0.086,
            "compound": 0.086,
            "multicopter": 0.011,
            "tiltrotor": 0.055,
            "tiltwing": 0.055,
            "lift_cruise": 0.048,
        }[p["kind"]]
    _validate(p)
    return p


def load_text(text: str) -> dict:
    try:
        return normalise(tomllib.loads(text))
    except tomllib.TOMLDecodeError as e:
        raise VtolError(f"project file is not valid: {e}") from e


def load(path) -> dict:
    from pathlib import Path

    return load_text(Path(path).read_text(encoding="utf-8"))


def _validate(p: dict) -> None:
    def bad(m):
        raise VtolError(f"invalid project: {m}")

    if not _re(p["disk_loading"]) > 0.0:
        bad("disk_loading must be positive")
    if not p["rotors"]:
        bad("at least one [[rotors]] group is needed")
    if not any(r["role"] != "cruise" and r["count"] > 0 for r in p["rotors"]):
        bad("at least one rotor group must provide lift (role lift or tilt)")
    for r in p["rotors"]:
        if r["count"] < 1 or not (0.0 < _re(r["figure_of_merit"]) <= 1.0):
            bad("rotor count must be >= 1 and figure_of_merit in (0, 1]")
        if not (_re(r["solidity"]) > 0.0 and _re(r["tip_speed"]) > 0.0 and _re(r["cd0_blade"]) > 0.0):
            bad("rotor solidity, tip_speed and cd0_blade must be positive")
        if not (0.0 < _re(r["prop_efficiency"]) <= 1.0):
            bad("prop_efficiency must be in (0, 1]")
        if r["radius_m"] is not None and not _re(r["radius_m"]) > 0.0:
            bad("rotor radius_m must be positive")
        if r["blades"] is not None and not 2 <= r["blades"] <= 12:
            bad("rotor blades must be in 2 to 12")
        if r["stowed_in_cruise"] and r["role"] != "lift":
            bad("stowed_in_cruise applies to lift groups only")
    if any(r["stowed_in_cruise"] for r in p["rotors"]) and p["wing"] is None:
        bad("stowed_in_cruise needs a [wing] table (the wing carries the weight in cruise)")
    w = p["wing"]
    if w is not None:
        if not (_re(w["wing_loading"]) > 0.0 and w["cd0"] > 0.0 and w["k"] > 0.0):
            bad("wing_loading, cd0 and k must be positive")
        if not (0.0 <= w["cruise_lift_fraction"] <= 1.0 and 0.0 <= w["download_fraction"] <= 1.0):
            bad("wing cruise_lift_fraction and download_fraction must be in [0, 1]")
    elif p["kind"] in ("tiltrotor", "tiltwing", "lift_cruise", "compound"):
        bad("this kind needs a [wing] table")
    q = p["requirements"]
    if not (q["cruise_speed"] > 0.0 and q["hover_margin"] >= 1.0 and q["engines"] >= 1 and q["oei_rating"] >= 1.0):
        bad("cruise_speed > 0, hover_margin >= 1, engines >= 1 and oei_rating >= 1 are required")
    if not (q["max_speed"] >= 0.0 and q["oei_flight_speed"] >= 0.0 and q["engine_lapse_exponent"] >= 0.0):
        bad("max_speed, oei_flight_speed and engine_lapse_exponent must be >= 0")
    if not (0.0 < q["transmission_efficiency"] <= 1.0):
        bad("transmission_efficiency must be in (0, 1]")
    m = p["masses"]
    if m["weight_model"] not in ("fraction", "ndarc"):
        raise VtolError(f"unknown weight_model `{m['weight_model']}`")
    fraction_ok = m["weight_model"] == "ndarc" or 0.0 < m["empty_fraction"] < 1.0
    if not (m["payload"] > 0.0 and fraction_ok and m["powerplant_specific"] > 0.0):
        bad("payload, empty_fraction in (0,1) and powerplant_specific must be positive")
    if m["weight_model"] == "ndarc":
        from .ndarc_weights import nd_inputs

        if p["kind"] not in ("helicopter", "compound", "tiltrotor", "tiltwing"):
            bad('weight_model = "ndarc" applies to helicopter, compound, tiltrotor and tiltwing')
        if m["specific_fuel_consumption"] is None:
            bad('weight_model = "ndarc" needs specific_fuel_consumption (turboshaft or piston engines)')
        try:
            nd_inputs(p["ndarc"])
        except ValueError as e:
            bad(str(e))
    elif p["ndarc"] is not None:
        bad('[ndarc] needs masses.weight_model = "ndarc"')
    if not (m["cruise_range"] >= 0.0 and m["hover_time"] >= 0.0 and m["reserve_factor"] >= 1.0):
        bad("cruise_range, hover_time must be >= 0 and reserve_factor >= 1")
    if m["energy_density"] is None and m["specific_fuel_consumption"] is None:
        bad("set energy_density (electric) or specific_fuel_consumption (fuel engines)")


# ---- physics -------------------------------------------------------------------------------------------


def hover_induced_velocity(thrust, rho, area):
    return (thrust / (2.0 * rho * area)) ** 0.5


def hover_power(thrust, rho, area, fm):
    return thrust * hover_induced_velocity(thrust, rho, area) / fm


def climb_power(thrust, rho, area, vc, fm):
    vh = hover_induced_velocity(thrust, rho, area)
    vi = -vc / 2.0 + ((vc / 2.0) ** 2 + vh * vh) ** 0.5
    return thrust * vc + thrust * vi / fm


def edgewise_power(thrust, rho, area, v, sigma, cd0b, tip, parasite_area):
    """Level-flight edgewise power: Glauert induced (kappa = 1.15, 80 damped iterations as in Rust), profile, parasite."""
    kappa = 1.15
    vh = hover_induced_velocity(thrust, rho, area)
    vi = vh
    for _ in range(80):
        vi = 0.5 * vi + 0.5 * kappa * vh * vh / (v * v + vi * vi) ** 0.5
    mu = v / tip
    p_ind = thrust * vi
    p_prof = sigma * cd0b / 8.0 * rho * area * tip**3 * (1.0 + 4.65 * mu * mu)
    p_par = 0.5 * rho * v**3 * parasite_area
    return p_ind + p_prof + p_par


def wing_borne_drag(weight, wing_area, w: dict, parasite_area, rho, v):
    q = 0.5 * rho * v * v
    lift = w["cruise_lift_fraction"] * weight
    cl = lift / (q * wing_area)
    return q * wing_area * (w["cd0"] + w["k"] * cl * cl) + q * parasite_area


@dataclass
class PowerCase:
    name: str
    power_per_weight: float
    power: float
    installed_power: float


@dataclass
class Solution:
    name: str
    gross_weight_n: float
    gross_mass_kg: float
    disk_area_m2: float
    rotor_radius_m: float
    wing_area_m2: float
    installed_power_w: float
    installed_power_to_weight: float
    driving_case: str
    cases: list = field(default_factory=list)
    powerplant_mass_kg: float = 0.0
    structure_mass_kg: float = 0.0
    energy_mass_kg: float = 0.0
    payload_mass_kg: float = 0.0
    hover_power_loading_n_per_kw: float = 0.0
    cruise_power_w: float = 0.0
    cruise_lift_to_drag: float = 0.0
    iterations: int = 0
    groups: list = field(default_factory=list)
    weight_lines: list = field(default_factory=list)


def group_sizes(p: dict, area) -> list[dict]:
    """Radius and disk area of every rotor group for a total lifting disk area ``area`` (m2), like ``rotorcraft::group_sizes``.

    Groups with ``radius_m`` keep it; the other lift and tilt groups share the remaining area with one common radius.
    A cruise group without ``radius_m`` has radius ``None`` (the OML sizes the propeller).
    """
    lifting = [r for r in p["rotors"] if r["role"] != "cruise"]
    fixed = sum(r["count"] * math.pi * r["radius_m"] ** 2 for r in lifting if r["radius_m"] is not None)
    n_free = sum(r["count"] for r in lifting if r["radius_m"] is None)
    r_free = 0.0
    if n_free:
        rest = area - fixed
        if not _re(rest) > 0.0:
            raise VtolError(
                f"invalid project: rotor groups with radius_m take {fixed:.2f} m2 of disk, but the disk loading leaves only {_re(area):.2f} m2 for all lifting rotors"
            )
        r_free = (rest / (n_free * math.pi)) ** 0.5
    out = []
    for r in p["rotors"]:
        rad = r["radius_m"] if r["radius_m"] is not None else (None if r["role"] == "cruise" else r_free)
        out.append(
            {
                "name": r["name"],
                "role": r["role"],
                "count": r["count"],
                "radius_m": rad,
                "disk_area_m2": None if rad is None else math.pi * rad**2,
                "blades": r["blades"] if r["blades"] is not None else DEFAULT_BLADES,
            }
        )
    return out


def lift_rotors(p: dict):
    """Count and count-weighted mean figure of merit, solidity, blade cd0 and tip speed of the hover-capable rotors."""
    n, fm, sigma, cd, tip = 0, 0.0, 0.0, 0.0, 0.0
    for r in p["rotors"]:
        if r["role"] == "cruise":
            continue
        w = float(r["count"])
        n += r["count"]
        fm += w * r["figure_of_merit"]
        sigma += w * r["solidity"]
        cd += w * r["cd0_blade"]
        tip += w * r["tip_speed"]
    return n, fm / n, sigma / n, cd / n, tip / n


def _cruise_power(p, weight, area, ac, sigma, cd0b, tip, f, v):
    prop_eta = min(r["prop_efficiency"] for r in p["rotors"])
    w = p["wing"]
    if w is not None:
        s = weight / w["wing_loading"]
        d = wing_borne_drag(weight, s, w, f, ac.density, v)
        rotor_lift = (1.0 - w["cruise_lift_fraction"]) * weight
        pw = d * v / prop_eta
        if _re(rotor_lift) > 0.0:
            pw = pw + edgewise_power(rotor_lift, ac.density, area, v, sigma, cd0b, tip, 0.0)
        return pw, weight * max(w["cruise_lift_fraction"], 1e-9) / d
    pw = edgewise_power(weight, ac.density, area, v, sigma, cd0b, tip, f)
    return pw, weight * v / pw


def power_cases(p: dict, weight):
    """All power cases at gross weight (N): (cases, cruise power, cruise L/D, disk area, wing area)."""
    q = p["requirements"]
    area = weight / p["disk_loading"]
    _, fm, sigma, cd0b, tip = lift_rotors(p)
    cases = []
    ah = isa_offset(q["hover_altitude"], q["hover_delta_isa"])
    w = p["wing"]
    t_hover = q["hover_margin"] * weight * (1.0 + (0.05 * w["download_fraction"] if w else 0.0))
    p_hover = hover_power(t_hover, ah.density, area, fm)
    n_lapse = q["engine_lapse_exponent"]

    def lapse(rho):
        base = max((rho / 1.225) ** n_lapse, 0.05) if n_lapse > 0.0 else 1.0
        return base * q["transmission_efficiency"]

    cases.append(PowerCase("Hover OGE", p_hover / weight, p_hover, p_hover / lapse(ah.density)))
    if q["vertical_climb_rate"] > 0.0:
        pc = climb_power(t_hover, ah.density, area, q["vertical_climb_rate"], fm)
        cases.append(PowerCase(f"Vertical climb {q['vertical_climb_rate']:.1f} m/s", pc / weight, pc, pc / lapse(ah.density)))
    if q["engines"] >= 2 and q["oei_hover_fraction"] > 0.0:
        t = q["oei_hover_fraction"] * weight
        po = hover_power(t, ah.density, area, fm)
        eng = max(q["engines"] - 1.0, 1.0) / q["engines"] * q["oei_rating"]
        cases.append(PowerCase("OEI hover", po / weight, po, po / eng / lapse(ah.density)))
    ac = isa_offset(q["cruise_altitude"], q["cruise_delta_isa"])
    f = q["parasite_coefficient"] * max((weight / 1000.0) ** (2.0 / 3.0), 1e-9)
    p_cruise, ld = _cruise_power(p, weight, area, ac, sigma, cd0b, tip, f, q["cruise_speed"])
    cases.append(PowerCase(f"Cruise {q['cruise_speed']:.0f} m/s", p_cruise / weight, p_cruise, p_cruise / lapse(ac.density)))
    if q["max_speed"] > 0.0:
        pm, _ = _cruise_power(p, weight, area, ac, sigma, cd0b, tip, f, q["max_speed"])
        cases.append(PowerCase(f"Max speed {q['max_speed']:.0f} m/s", pm / weight, pm, pm / lapse(ac.density)))
    if q["engines"] >= 2 and q["oei_flight_speed"] > 0.0:
        po, _ = _cruise_power(p, weight, area, ah, sigma, cd0b, tip, f, q["oei_flight_speed"])
        eng = max(q["engines"] - 1.0, 1.0) / q["engines"] * q["oei_rating"]
        cases.append(PowerCase(f"OEI flight {q['oei_flight_speed']:.0f} m/s", po / weight, po, po / eng / lapse(ah.density)))
    wing_area = weight / w["wing_loading"] if w else 0.0
    return cases, p_cruise, ld, area, wing_area


def _closure_step(p: dict, w):
    """One evaluation of the weight closure: returns (new weight, details)."""
    m = p["masses"]
    payload_n = m["payload"] * G0
    cases, p_cruise, ld, area, wing_area = power_cases(p, w)
    idx, inst = 0, 0.0
    for i, c in enumerate(cases):
        if _re(c.installed_power) > _re(inst):
            idx, inst = i, c.installed_power
    p_hover = cases[0].power
    v = p["requirements"]["cruise_speed"]
    t_cruise = m["cruise_range"] / v if v > 0.0 else 0.0
    shaft_energy_j = (p_hover * m["hover_time"] + p_cruise * t_cruise) / p["requirements"]["transmission_efficiency"]
    if m["specific_fuel_consumption"] is not None:
        energy_mass = m["specific_fuel_consumption"] * (shaft_energy_j / 3.6e6) * m["reserve_factor"]
    else:
        energy_mass = shaft_energy_j / 3600.0 / m["drive_efficiency"] / m["energy_density"] * m["reserve_factor"]
    if m["weight_model"] == "ndarc":
        from .ndarc_weights import ndarc_weights

        nw = ndarc_weights(p, w, inst, energy_mass)
        pp_n = nw["powerplant_kg"] * G0
        w_new = payload_n + nw["empty_kg"] * G0 + energy_mass * G0
        struct_kg, lines = nw["structure_kg"], nw["lines"]
    else:
        pp_n = inst / m["powerplant_specific"]
        w_new = (payload_n + pp_n + energy_mass * G0) / (1.0 - m["empty_fraction"])
        struct_kg, lines = m["empty_fraction"] * w / G0, []
    return w_new, (cases, p_cruise, ld, area, wing_area, idx, inst, pp_n, energy_mass, struct_kg, lines)


def size(p: dict, tol: float = 1e-9) -> Solution:
    """Close the gross-weight loop with the same damped iteration as Rust (``tol`` is the relative weight change)."""
    m = p["masses"]
    payload_n = m["payload"] * G0
    w = payload_n / max(1.0 - m["empty_fraction"], 0.05) * 2.0
    last, iters = None, 0
    for i in range(500):
        iters = i + 1
        w_new, last = _closure_step(p, w)
        w_next = 0.5 * w + 0.5 * w_new
        if abs(_re(w_next) - _re(w)) / _re(w) < tol:
            w = w_next
            break
        w = w_next
        if not math.isfinite(_re(w)) or _re(w) > 1e12:
            raise VtolError("invalid project: weight closure diverged: powerplant or energy mass exceeds what the aircraft can lift")
    cases, p_cruise, ld, area, wing_area, idx, inst, pp_n, energy_mass, struct_kg, lines = last
    hover = cases[0]
    n = lift_rotors(p)[0]
    return Solution(
        name=p["name"],
        gross_weight_n=w,
        gross_mass_kg=w / G0,
        disk_area_m2=area,
        rotor_radius_m=(area / (n * math.pi)) ** 0.5,
        wing_area_m2=wing_area,
        installed_power_w=inst,
        installed_power_to_weight=inst / w,
        driving_case=cases[idx].name,
        powerplant_mass_kg=pp_n / G0,
        structure_mass_kg=struct_kg,
        weight_lines=lines,
        energy_mass_kg=energy_mass,
        payload_mass_kg=m["payload"],
        hover_power_loading_n_per_kw=w / (hover.power / 1000.0),
        cruise_power_w=p_cruise,
        cruise_lift_to_drag=ld,
        iterations=iters,
        cases=cases,
        groups=group_sizes(p, area),
    )


def disk_loading_sweep(p: dict, dl_min: float, dl_max: float, n: int = 25) -> list[dict]:
    n = max(n, 2)
    out = []
    for i in range(n):
        dl = dl_min + (dl_max - dl_min) * i / (n - 1)
        q = copy.deepcopy(p)
        q["disk_loading"] = dl
        try:
            s = size(q)
        except VtolError:
            continue

        def by(prefix, s=s):
            return next((c.power_per_weight for c in s.cases if c.name.startswith(prefix)), None)

        oei = next((c.installed_power / s.gross_weight_n for c in s.cases if c.name == "OEI hover"), None)
        out.append(
            {
                "disk_loading": dl,
                "hover_w_per_n": by("Hover"),
                "climb_w_per_n": by("Vertical"),
                "oei_w_per_n": oei,
                "cruise_w_per_n": by("Cruise"),
                "installed_w_per_n": s.installed_power_to_weight,
                "gross_mass_kg": s.gross_mass_kg,
            }
        )
    return out


# ---- OpenMDAO ------------------------------------------------------------------------------------------


def gross_mass(p: dict, disk_loading=None, wing_loading=None, figure_of_merit=None, tip_speed=None) -> float:
    """Gross mass (kg) with the design variables applied: FM and tip speed scale every hover-capable rotor group."""
    q = copy.deepcopy(p)
    if disk_loading is not None:
        q["disk_loading"] = disk_loading
    if wing_loading is not None and q["wing"] is not None:
        q["wing"]["wing_loading"] = wing_loading
    for r in q["rotors"]:
        if r["role"] != "cruise":
            if figure_of_merit is not None:
                r["figure_of_merit"] = figure_of_merit
            if tip_speed is not None:
                r["tip_speed"] = tip_speed
    return size(q, tol=1e-13).gross_mass_kg


def build_problem(p: dict, bounds: dict | None = None):
    """OpenMDAO problem minimising gross mass over disk loading, wing loading (if there is a wing), figure of merit and tip speed.

    The weight closure is a damped fixed-point iteration with data-dependent branches (driving power case), so the
    component uses finite-difference partials (central, step 1e-6 relative) rather than complex step or analytic ones.
    """
    import openmdao.api as om

    _, fm0, _, _, tip0 = lift_rotors(p)
    wing = p["wing"]
    b = {
        "disk_loading": (0.4 * p["disk_loading"], 2.5 * p["disk_loading"]),
        "figure_of_merit": (0.5, 0.85),
        "tip_speed": (0.7 * tip0, 1.3 * tip0),
    }
    if wing:
        b["wing_loading"] = (0.4 * wing["wing_loading"], 2.5 * wing["wing_loading"])
    b.update(bounds or {})

    class VtolSizing(om.ExplicitComponent):
        def setup(self):
            self.add_input("disk_loading", p["disk_loading"], units="N/m**2")
            if wing:
                self.add_input("wing_loading", wing["wing_loading"], units="N/m**2")
            self.add_input("figure_of_merit", fm0)
            self.add_input("tip_speed", tip0, units="m/s")
            self.add_output("gross_mass", 1000.0, units="kg")
            self.declare_partials("gross_mass", "*", method="fd", form="central", step=1e-6, step_calc="rel")

        def compute(self, i, o):
            o["gross_mass"] = gross_mass(
                p,
                float(i["disk_loading"][0]),
                float(i["wing_loading"][0]) if wing else None,
                float(i["figure_of_merit"][0]),
                float(i["tip_speed"][0]),
            )

    prob = om.Problem(reports=False)
    prob.model.add_subsystem("sizing", VtolSizing(), promotes=["*"])
    for name, (lo, hi) in b.items():
        prob.model.add_design_var(name, lower=lo, upper=hi, ref=0.5 * (lo + hi))
    prob.model.add_objective("gross_mass", ref=1000.0)
    prob.driver = om.ScipyOptimizeDriver(optimizer="SLSQP", tol=1e-9, maxiter=200, disp=False)
    prob.setup(check=False)
    return prob


def optimize(p: dict, bounds: dict | None = None) -> dict:
    """Minimise gross mass; returns baseline and optimum design variables, masses and the sized optimum."""
    base = size(p, tol=1e-13).gross_mass_kg
    prob = build_problem(p, bounds)
    prob.run_driver()
    names = ("disk_loading", "wing_loading", "figure_of_merit", "tip_speed") if p["wing"] else ("disk_loading", "figure_of_merit", "tip_speed")
    dv = {k: float(prob.get_val(k)[0]) for k in names}
    q = copy.deepcopy(p)
    q["disk_loading"] = dv["disk_loading"]
    if q["wing"] is not None:
        q["wing"]["wing_loading"] = dv["wing_loading"]
    for r in q["rotors"]:
        if r["role"] != "cruise":
            r["figure_of_merit"] = dv["figure_of_merit"]
            r["tip_speed"] = dv["tip_speed"]
    s = size(q, tol=1e-13)
    return {
        "name": p["name"],
        "baseline_gross_mass_kg": base,
        "optimum_gross_mass_kg": s.gross_mass_kg,
        "design": dv,
        "driving_case": s.driving_case,
        "installed_power_w": s.installed_power_w,
        "rotor_radius_m": s.rotor_radius_m,
        "derivatives": "finite difference (central) through the weight closure",
    }
