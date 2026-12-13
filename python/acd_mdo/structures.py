"""Structures as a weight model (``acd_core::structures`` + ``structures_weight``), complex-step safe.

``[structures] use_in_sizing = true`` replaces the statistical wing and fuselage structural mass
in the sizing weight closure with the wing box and fuselage shell of ``structures.rs``
(Nicolai and Carichner Ch. 19, Ex. 19.2). The arithmetic follows the Rust code line for line;
every function accepts real or complex arguments, and branch decisions (max, piecewise
gust speed) use the real part only. First-pass limits as in Rust: no buckling, torsion or
shear-web sizing, one load case, no concentrated masses.

If ``structures.rs`` changes, mirror it here (see ``tests/test_parity.py``).
"""

from __future__ import annotations

import numpy as np

G0 = 9.80665
RHO0 = 1.225
PSI = 6_894.757_293_168
FT = 0.3048
N_PANELS = 400

# Defaults of ``StructuresSpec`` (``None`` = absent).
STRUCTURES_DEFAULTS = {
    "n_limit": None,
    "ultimate_factor": 1.5,
    "aspect_ratio": 8.0,
    "taper_ratio": 0.4,
    "thickness_to_chord": 0.12,
    "box_depth_fraction": 0.9,
    "fty_mpa": 60.0e3 * PSI / 1.0e6,
    "ftu_mpa": 75.0e3 * PSI / 1.0e6,
    "density_kg_m3": 2800.0,
    "wing_mass_fraction": 0.08,
    "wing_fuel_kg": 0.0,
    "fuel_span_start": 0.0,
    "fuel_span_end": 0.65,
    "wing_non_optimum_factor": 1.0,
    "fuselage_length_m": None,
    "fuselage_diameter_m": None,
    "cabin_delta_p_pa": 0.0,
    "pressure_factor": 2.0,
    "fuselage_load_fraction": 0.5,
    "min_skin_mm": 0.8,
    "shell_area_factor": 0.85,
    "fuselage_non_optimum_factor": 1.6,
    "use_in_sizing": False,
    "fuselage_statistical_fraction": 0.0,
}
LOADS_DEFAULTS = {
    "category": "transport",
    "n_max": None,
    "n_min": None,
    "vc_eas_ms": None,
    "vd_eas_ms": None,
    "cl_alpha_per_rad": None,
    "aspect_ratio": None,
    "gust_altitude_m": 0.0,
    "gust": "far",
    "negative_clmax_ratio": None,
}
CATEGORY_NMAX = {
    "ga_normal": 3.8,
    "ga_utility": 4.4,
    "ga_aerobatic": 6.0,
    "transport": 3.5,
    "strategic_bomber": 3.0,
    "tactical_bomber": 4.0,
    "fighter": 7.5,
}


def _re(x) -> float:
    return float(np.real(x))


def _max(a, b):
    """``a.max(b)`` decided on the real part (complex-step safe)."""
    return a if _re(a) >= _re(b) else b


def _isa_density(h: float) -> float:
    from .physics import isa

    return float(np.real(isa(h).density))


def _ude_ms(profile: str, alt_m: float, v, vb, vc, vd):
    """``loads::ude_ms``: gust velocity (m/s) at equivalent airspeed ``v``."""
    if profile == "far":
        h_ft = alt_m / FT
        if h_ft <= 20_000.0:
            f = 1.0
        elif h_ft >= 50_000.0:
            f = 38.0 / 66.0
        else:
            f = 1.0 - (1.0 - 38.0 / 66.0) * (h_ft - 20_000.0) / 30_000.0
        u_b, u_c, u_d = 66.0 * f, 50.0 * f, 25.0 * f
        if _re(v) <= _re(vb):
            u = u_b + 0.0 * v
        elif _re(v) <= _re(vc):
            u = u_b + (u_c - u_b) * (v - vb) / (vc - vb)
        else:
            t = (v - vc) / (vd - vc)
            t = t if _re(t) < 1.0 else 1.0 + 0.0 * t
            u = u_c + (u_d - u_c) * t
        return u * FT
    # raymer
    if _re(v) <= _re(vc):
        u = 30.0 + 0.0 * v
    else:
        t = (v - vc) / (vd - vc)
        t = t if _re(t) < 1.0 else 1.0 + 0.0 * t
        u = 30.0 + (15.0 - 30.0) * t
    return u * FT


def gust_limit(ld: dict, w0, ws, cl_max):
    """``structures_weight::gust_limit``: positive limit load factor of the V-n envelope."""
    vc = ld["vc_eas_ms"]
    vd = ld["vd_eas_ms"] if ld["vd_eas_ms"] is not None else 1.4 * vc
    n_max = ld["n_max"] if ld["n_max"] is not None else CATEGORY_NMAX[ld["category"]]
    a = ld["cl_alpha_per_rad"] if ld["cl_alpha_per_rad"] is not None else 5.0
    ar = ld["aspect_ratio"] if ld["aspect_ratio"] is not None else 8.0
    s = w0 * G0 / ws
    chord = s / np.sqrt(ar * s)
    rho = _isa_density(ld["gust_altitude_m"])
    mu = 2.0 * ws / (rho * chord * a * G0)
    kg = 0.88 * mu / (5.3 + mu)
    qa = 0.5 * RHO0 * cl_max / ws
    u_b = _ude_ms(ld["gust"], ld["gust_altitude_m"], 0.0, 1.0, vc, vd)
    qb = kg * RHO0 * u_b * a / (2.0 * ws)
    v_root = (qb + np.sqrt(qb * qb + 4.0 * qa)) / (2.0 * qa)
    vb = v_root if _re(v_root) < vc else vc + 0.0 * v_root

    def dn(v):
        return kg * RHO0 * _ude_ms(ld["gust"], ld["gust_altitude_m"], v, vb, vc, vd) * v * a / (2.0 * ws)

    g_pos = None
    for x in (1.0 + dn(vb), 1.0 + dn(vc), 1.0 + dn(vd)):
        g_pos = x if g_pos is None or _re(x) > _re(g_pos) else g_pos
    return g_pos if _re(g_pos) > n_max else n_max + 0.0 * g_pos


def n_limit(sz: dict, w0, ws, cl_max):
    if sz["n_limit"] is not None:
        return sz["n_limit"] + 0.0 * w0
    return gust_limit(sz["loads"], w0, ws, cl_max)


def masses(sz: dict, w0, ws, cl_max):
    """``(box_kg, shell_kg)`` of ``StructuresSpec::size`` at takeoff mass ``w0`` (kg) and wing loading ``ws``."""
    n = n_limit(sz, w0, ws, cl_max)
    s_m2 = w0 * G0 / ws
    w = w0 * G0
    ar, lam = sz["aspect_ratio"], sz["taper_ratio"]
    b = np.sqrt(ar * s_m2)
    cr = 2.0 * s_m2 / (b * (1.0 + lam))
    semi = b / 2.0
    fty, ftu = sz["fty_mpa"] * 1.0e6, sz["ftu_mpa"] * 1.0e6
    ult = sz["ultimate_factor"]

    def chord(y):
        return cr * (1.0 - (1.0 - lam) * 2.0 * y / b)

    dy = semi / N_PANELS
    idx = np.arange(N_PANELS, dtype=float)
    ym = (idx + 0.5) * dy
    m_wing = sz["wing_mass_fraction"] * w0 / 2.0
    m_fuel = sz["wing_fuel_kg"] / 2.0
    f0, f1 = sz["fuel_span_start"] * semi, sz["fuel_span_end"] * semi
    # Schrenk lift per span (Nicolai Eqs. 19.3 and 19.4) at the panel centres.
    lift_tot = n * w
    trap = 2.0 * lift_tot / (b * (1.0 + lam)) * (1.0 - (1.0 - lam) * (2.0 * ym / b))
    inside = 1.0 - (2.0 * ym / b) ** 2
    inside = np.where(np.real(inside) > 0.0, inside, 0.0 * inside)
    ell = 4.0 * lift_tot / (np.pi * b) * np.sqrt(inside)
    lift = 0.5 * (trap + ell) * dy
    struct_w = m_wing * G0 * chord(ym) / (cr * (1.0 + lam) / 2.0 * semi) * dy
    in_tank = (np.real(ym) >= _re(f0)) & (np.real(ym) <= _re(f1))
    fuel_w = np.where(in_tank, m_fuel * G0 * dy / (f1 - f0), 0.0 * dy)
    net = lift - n * (struct_w + fuel_w)

    # Shear and moment from the tip inward: sequential sums in the same order as the Rust loop.
    shear_tail = np.cumsum(net[::-1])[::-1]  # shear at the inboard edge of panel i
    shear = np.concatenate([shear_tail, [0.0 * dy]])
    terms = 0.5 * (shear[:-1] + shear[1:]) * dy
    moment_tail = np.cumsum(terms[::-1])[::-1]
    moment = np.concatenate([moment_tail, [0.0 * dy]])

    d_mid = sz["box_depth_fraction"] * sz["thickness_to_chord"] * chord(ym)
    msum = moment[:-1] + moment[1:]
    msum = np.where(np.real(msum) > 0.0, msum, 0.0 * msum)
    p_mid = 0.5 * msum / d_mid
    a_y = p_mid / fty
    a_u = ult * p_mid / ftu
    a_mid = np.where(np.real(a_y) >= np.real(a_u), a_y, a_u)
    volume = np.cumsum(a_mid * dy)[-1]
    box = 4.0 * volume * sz["density_kg_m3"] * sz["wing_non_optimum_factor"]

    shell = 0.0 * w0
    if sz["fuselage_length_m"] is not None:
        length, dia = sz["fuselage_length_m"], sz["fuselage_diameter_m"]
        r = dia / 2.0
        m = n * sz["fuselage_load_fraction"] * w * length / 8.0
        t_b = ult * m / (np.pi * r * r * ftu)
        t_p = sz["pressure_factor"] * sz["cabin_delta_p_pa"] * r / ftu
        t_min = sz["min_skin_mm"] / 1000.0
        t = _max(_max(t_b, t_p), t_min + 0.0 * t_b)
        skin = np.pi * dia * length * sz["shell_area_factor"] * t * sz["density_kg_m3"]
        shell = skin * sz["fuselage_non_optimum_factor"]
    return box, shell


def delta_mass(sz: dict, w0, ws, cl_max, wing_frac, structure_factor):
    """Empty-mass change of the structures weight model, ``structures_weight`` module docs.

    Returns ``(box, shell, delta)`` in kg, technology structure factor applied.
    """
    box, shell = masses(sz, w0, ws, cl_max)
    box, shell = structure_factor * box, structure_factor * shell
    fr = sz["fuselage_statistical_fraction"] if sz["fuselage_length_m"] is not None else 0.0
    return box, shell, box + shell - w0 * (wing_frac + fr)
