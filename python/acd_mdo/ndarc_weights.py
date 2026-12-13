"""Empty-weight prediction from the NDARC AFDD parametric weight equations, mirroring ``acd_core::ndarc_weights``.

Source: W. Johnson, "NDARC: NASA Design and Analysis of Rotorcraft", NASA/TP-2015-218751, chapter 27.
Inputs of the equations are in pounds, feet, feet per second, horsepower and rpm; this module takes SI.
"""

from __future__ import annotations

import math

LB = 2.2046226
FT = 3.28084
FT2 = FT * FT
HP = 1.0 / 745.7
G0 = 9.80665

ND_DEFAULTS = {
    "ultimate_load_factor": 3.5,
    "flap_frequency": 1.10,
    "fuselage_length": None,
    "fuselage_wetted_area": None,
    "fixed_equipment": None,
    "engine_specific_power": 500.0,
    "engine_output_rpm": 6000.0,
    "drive_limit_fraction": 0.9,
    "retractable_gear": None,
}

# Median of (empty weight minus the parametric groups) over MTOW for the 46 turboshaft helicopters of data/aircraft.
FIXED_EQUIPMENT_FRACTION = 0.167


def nd_inputs(raw: dict | None) -> dict:
    raw = {} if raw is None else raw
    unknown = sorted(set(raw) - set(ND_DEFAULTS))
    if unknown:
        raise ValueError(f"unknown field `{unknown[0]}` in ndarc")
    nd = {**ND_DEFAULTS, **raw}
    ok = (
        nd["ultimate_load_factor"] >= 1.0
        and nd["flap_frequency"] >= 1.0
        and nd["engine_specific_power"] > 0.0
        and nd["engine_output_rpm"] > 0.0
        and 0.0 < nd["drive_limit_fraction"] <= 1.0
        and (nd["fuselage_length"] is None or nd["fuselage_length"] > 0.0)
        and (nd["fuselage_wetted_area"] is None or nd["fuselage_wetted_area"] > 0.0)
        and (nd["fixed_equipment"] is None or nd["fixed_equipment"] >= 0.0)
    )
    if not ok:
        raise ValueError("[ndarc]: ultimate_load_factor and flap_frequency >= 1, positive speeds and lengths, drive_limit_fraction in (0, 1]")
    return nd


def ndarc_lines(
    *,
    helicopter: bool,
    weight_n,
    radius_m,
    n_rotor: int,
    blades: int,
    solidity: float,
    tip_speed: float,
    installed_w,
    fuel_kg,
    sfc: float,
    engines: int,
    wing: dict | None,
    cruise_speed: float,
    nd: dict,
    wing_area_m2=0.0,
):
    """Weight lines as a list of (name, kg, group) with group 'powerplant' or 'structure'."""
    nr = float(n_rotor)
    nb = float(blades)
    w_lb = weight_n / G0 * LB
    r_ft = radius_m * FT
    chord_ft = solidity * math.pi * radius_m / nb * FT
    vtip = tip_speed * FT
    rpm = tip_speed / radius_m * 60.0 / (2.0 * math.pi)
    nu = nd["flap_frequency"]
    eng_n = float(engines)
    mcp_hp = installed_w * HP * nd["drive_limit_fraction"]
    area_m2 = n_rotor * math.pi * radius_m**2
    disk_ft2 = area_m2 * FT2
    out = []
    w_blade = 0.02606 * nr * nb**0.6592 * r_ft**1.3371 * chord_ft**0.9959 * vtip**0.6682 * nu**2.5279
    w_hub = 0.003722 * nr * nb**0.2807 * r_ft**1.5377 * vtip**0.4290 * nu**2.1414 * (w_blade / nr) ** 0.5505
    out.append(("Rotor blades", w_blade, "structure"))
    out.append(("Rotor hubs", w_hub, "structure"))
    if helicopter:
        r_tr = 0.2 * r_ft
        out.append(("Tail rotor", 1.3778 * r_tr**0.0897 * (mcp_hp * r_ft / vtip) ** 0.8951, "structure"))
        s_ht, s_vt = 0.020 * disk_ft2, 0.025 * disk_ft2
        w_ht = 0.7176 * s_ht**1.1881 * 4.0**0.3173
        w_vt = 1.0460 * 1.6311 * s_vt**0.9441 * 1.5**0.5332
        out.append(("Tail surfaces", w_ht + w_vt, "structure"))
    elif wing is not None:
        s_wing_ft2 = wing_area_m2 * FT2
        vmax_kt = 1.15 * cruise_speed * 1.94384
        vdive = 1.25 * vmax_kt
        s_tail = 0.12 * s_wing_ft2
        one = s_tail * (0.00395 * s_tail**0.2 * vdive - 0.4885)
        out.append(("Tail surfaces", 2.0 * max(one, 0.0), "structure"))
    gbrs = 95.7634 * nr**0.38553 * mcp_hp**0.78137 * nd["engine_output_rpm"] ** 0.09899 / rpm**0.80686
    out.append(("Gear boxes and rotor shafts", gbrs, "powerplant"))
    if not helicopter and n_rotor >= 2:
        q_ds = mcp_hp / rpm
        x_hub = 2.4 * r_ft
        out.append(("Interconnect drive shaft", 1.166 * q_ds**0.3828 * x_hub**1.0455 * (0.01 * 60.0) ** 0.2693, "powerplant"))
    out.append(("Rotor brake", 0.000871 * w_blade * (0.01 * vtip) ** 2, "powerplant"))
    if nd["fuselage_length"] is not None:
        ell_ft = nd["fuselage_length"] * FT
    else:
        ell_ft = 1.95 * r_ft if helicopter else 3.2 * r_ft
    s_body = nd["fuselage_wetted_area"] * FT2 if nd["fuselage_wetted_area"] is not None else 0.45 * ell_ft * ell_ft
    basic = 5.896 * (w_lb / 1000.0) ** 0.4908 * nd["ultimate_load_factor"] ** 0.1323 * s_body**0.2544 * ell_ft**0.6100
    out.append(("Fuselage", basic * 1.06, "structure"))
    if wing is not None:
        s_ft2 = wing_area_m2 * FT2
        ar = 1.0 / (math.pi * 0.8 * max(wing["k"], 1e-3))
        w_wing = 5.66411 * (w_lb / 1000.0) ** 0.847 * nd["ultimate_load_factor"] ** 0.39579 * s_ft2**0.21754 * ar**0.50016 * (1.7 / 0.20) ** 0.09359
        out.append(("Wing", w_wing, "structure"))
    w_eng = installed_w / nd["engine_specific_power"] / G0 * LB
    w_each = w_eng / eng_n
    out.append(("Engines", w_eng, "powerplant"))
    out.append(("Engine accessories", 2.0088 * 1.4799 * w_each**0.5919 * eng_n**0.7858, "powerplant"))
    f_air = 0.3
    support = 0.0412 * w_each**1.1433 * eng_n**1.3762
    out.append(("Engine support", (1.0 - f_air) * support, "powerplant"))
    out.append(("Air induction", f_air * support, "powerplant"))
    s_nac = 0.4 * eng_n * (w_each / LB) ** 0.6 * FT2
    out.append(("Engine cowling", 0.2315 * s_nac**1.3476, "powerplant"))
    retract = (not helicopter) if nd["retractable_gear"] is None else nd["retractable_gear"]
    lg = 0.0325 * w_lb
    out.append(("Landing gear", lg * 1.08 * 1.14 if retract else lg * 1.14, "structure"))
    gallons = fuel_kg / 0.8 * 0.264172
    n_tank = 2.0
    tank = 0.4341 * max(gallons / n_tank, 0.0) ** 0.7717 * n_tank**0.5897
    flow_lb_hr = sfc * installed_w / 1000.0 * LB
    plumb = 50.0 + 2.0 * (0.01 * n_tank + 0.06 * eng_n) * (flow_lb_hr / eng_n) ** 0.866
    out.append(("Fuel tanks", tank, "powerplant"))
    out.append(("Fuel plumbing", plumb, "powerplant"))
    wfc = 0.2873 * (nr * nb) ** 0.6257 * chord_ft**1.3286 * (0.01 * vtip) ** 2.1129
    out.append(("Flight controls: boost mechanisms and hydraulics", wfc, "structure"))
    out.append(("Flight controls: boosted", 0.02324 * (nr * nb) ** 1.0042 * nr**0.1155 * chord_ft**2.2296 * (0.01 * vtip) ** 3.1877, "structure"))
    out.append(("Flight controls: non-boosted", 2.1785 * w_lb**0.3999 * nr**1.3855, "structure"))
    mtow_kg = weight_n / G0
    fixed_kg = nd["fixed_equipment"] if nd["fixed_equipment"] is not None else FIXED_EQUIPMENT_FRACTION * mtow_kg
    out.append(("Fixed equipment (not predicted)", fixed_kg * LB, "structure"))
    return [(name, lb / LB, group) for name, lb, group in out]


def ndarc_weights(p: dict, weight_n, installed_w, fuel_kg) -> dict:
    """Predicted empty weight of a normalised vertical-lift project (``rotorcraft.normalise``)."""
    from .rotorcraft import group_sizes

    nd = nd_inputs(p.get("ndarc"))
    helicopter = p["kind"] in ("helicopter", "compound")
    area = weight_n / p["disk_loading"]
    groups = [g for g in group_sizes(p, area) if g["role"] != "cruise"]
    n_rotor = sum(g["count"] for g in groups)
    rg = next(r for r in p["rotors"] if r["role"] != "cruise")
    radius = (area / (n_rotor * math.pi)) ** 0.5
    w = p["wing"]
    lines = ndarc_lines(
        helicopter=helicopter,
        weight_n=weight_n,
        radius_m=radius,
        n_rotor=n_rotor,
        blades=groups[0]["blades"],
        solidity=rg["solidity"],
        tip_speed=rg["tip_speed"],
        installed_w=installed_w,
        fuel_kg=fuel_kg,
        sfc=p["masses"]["specific_fuel_consumption"] if p["masses"]["specific_fuel_consumption"] is not None else 0.33,
        engines=p["requirements"]["engines"],
        wing=w,
        cruise_speed=max(p["requirements"]["cruise_speed"], p["requirements"]["max_speed"]),
        nd=nd,
        wing_area_m2=weight_n / w["wing_loading"] if w else 0.0,
    )
    empty = sum(kg for _, kg, _ in lines)
    pp = sum(kg for _, kg, g in lines if g == "powerplant")
    return {"lines": lines, "empty_kg": empty, "powerplant_kg": pp, "structure_kg": empty - pp}
