"""Structures as a weight model (``acd_core::structures`` + ``structures_weight``), complex-step safe.

``[structures] use_in_sizing = true`` replaces the statistical wing and fuselage structural mass
in the sizing weight closure with the wing box and fuselage shell of ``structures.rs``
(Nicolai and Carichner Ch. 19, Ex. 19.2). The arithmetic follows the Rust code line for line;
every function accepts real or complex arguments, and branch decisions (max, piecewise
gust speed) use the real part only. Optional terms as in Rust (all off by default): ``buckling``
(Torenbeek Eq. 11.71 cover stress, plate shear buckling of the spar webs, Raymer Eq. 14.33 shell
crippling), ``n_negative`` (second bending case), ``lower_stress_1g_mpa`` (fatigue limit of the
lower cover, Torenbeek 11.7.1), ``wing_min_gauge_mm``, ``zero_fuel_case``, ``torsion`` (wing torque about the elastic axis,
Bredt-Batho box, shear webs) and the vertical-tail fuselage case. No concentrated masses.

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
    "hoop_stress_1p_mpa": None,
    "combined_pressure_bending": False,
    "min_skin_mm": 0.8,
    "shell_area_factor": 0.85,
    "fuselage_non_optimum_factor": 1.6,
    "use_in_sizing": False,
    "fuselage_statistical_fraction": 0.0,
    "buckling": False,
    "elastic_modulus_mpa": 71_000.0,
    "poisson_ratio": 0.3,
    "farrar_efficiency": 0.85,
    "compression_stress_cap_mpa": 420.0,
    "rib_pitch_m": 0.75,
    "box_width_fraction": 0.45,
    "n_negative": None,
    "torsion": False,
    "shear_allowable_fraction": 0.5,
    "elastic_axis_fraction": 0.40,
    "sweep_qc_deg": 0.0,
    "elastic_axis_sweep_deg": None,
    "cm0": 0.0,
    "dive_speed_eas_ms": None,
    "vtail_area_m2": None,
    "vtail_arm_m": None,
    "vtail_cp_height_m": None,
    "maneuver_speed_eas_ms": None,
    "lower_stress_1g_mpa": None,
    "wing_min_gauge_mm": None,
    "zero_fuel_case": False,
}
CN_VTAIL = 0.45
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
    "mlw_ratio": None,
    "mzfw_ratio": None,
    "max_operating_altitude_m": None,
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


def _vmax(a, b):
    """Elementwise max decided on the real part."""
    return np.where(np.real(a) >= np.real(b), a, b)


def _vmin(a, b):
    return np.where(np.real(a) <= np.real(b), a, b)


def _vabs(a):
    return np.where(np.real(a) >= 0.0, a, -a)


def _min(a, b):
    return a if _re(a) <= _re(b) else b


def _isa_density(h: float) -> float:
    from .physics import isa

    return float(np.real(isa(h).density))


FAR25_UREF_FT = ((0.0, 56.0), (15_000.0, 44.0), (60_000.0, 20.86))
FAR25_H_MIN_FT = 30.0
FAR25_H_MAX_FT = 350.0
FAR25_H_STEPS = 32
FAR25_SIGMA_FT = ((0.0, 90.0), (24_000.0, 79.0), (60_000.0, 79.0))
FAR25_TURB_L_FT = 2500.0
VK_K = 1.339
TURB_N = 1400
TURB_X_MIN = 1e-6
TURB_X_MAX = 1e8
CONTINUOUS_GUSTS = ("far25_continuous", "far25_envelope")


def far25_sigma_ref_ms(alt_m: float) -> float:
    """``loads::far25_sigma_ref_ms``: 14 CFR 25.341(b)(3)(i) U_sigma_ref (m/s TAS), VB to VC."""
    h = alt_m / FT
    (h0, u0), (h1, u1), (_, u2) = FAR25_SIGMA_FT
    if h <= h0:
        u = u0
    elif h < h1:
        u = u0 + (u1 - u0) * (h - h0) / (h1 - h0)
    else:
        u = u2
    return u * FT


def far25_sigma_ms(ld: dict, v, vc, vd):
    """``loads::far25_sigma_ms``: U_sigma (m/s TAS): U_sigma_ref F_g to VC, half at VD."""
    alt = ld["gust_altitude_m"]
    u = far25_sigma_ref_ms(alt) * far25_fg(ld, alt)
    if _re(v) <= _re(vc):
        return u + 0.0 * v
    t = (v - vc) / (vd - vc)
    t = t if _re(t) < 1.0 else 1.0 + 0.0 * t
    return u * (1.0 - 0.5 * t)


def von_karman_phi(omega, scale):
    """``loads::von_karman_phi``: normalized von Karman PSD per rad/length (integral 0..inf is 1)."""
    x = VK_K * scale * omega
    return scale / np.pi * (1.0 + 8.0 / 3.0 * x * x) / (1.0 + x * x) ** (11.0 / 6.0)


def rms_response_sq(h2, scale):
    """``loads::rms_response_sq``: ``A^2 = int h2(Omega) Phi(Omega) dOmega`` of 25.341(b)(2).

    ``h2`` maps an array of spatial frequencies (rad/length) to ``|H|^2`` (complex-step safe: no
    ``abs``). Trapezoid rule on a log grid of ``x = 1.339 L Omega`` plus the analytic tail.
    """
    lx0, lx1 = np.log(TURB_X_MIN), np.log(TURB_X_MAX)
    dl = (lx1 - lx0) / TURB_N
    x = np.exp(lx0 + dl * np.arange(TURB_N + 1))
    om = x / (VK_K * scale)
    f = h2(om) * von_karman_phi(om, scale) * om
    total = (np.sum(f) - 0.5 * (f[0] + f[-1])) * dl
    om_max = TURB_X_MAX / (VK_K * scale)
    tail = 4.0 / (np.pi * VK_K) * TURB_X_MAX ** (-2.0 / 3.0)
    return total + h2(np.array([om_max]))[0] * tail


def turb_a1(ws, a, rho, l_m):
    """``loads::turb_a1``: heave-only rigid response ``A = a1 V`` (rms load factor per m/s TAS gust)."""
    lam = 2.0 * ws / (G0 * rho * a)
    return np.sqrt(rms_response_sq(lambda om: om * om / (G0 * G0 * (1.0 + lam * lam * om * om)), l_m))


def far25_uref_ms(alt_m: float) -> float:
    """``loads::far25_uref_ms``: 14 CFR 25.341(a)(5)(i) reference gust velocity (m/s EAS), VB to VC."""
    h = alt_m / FT
    (h0, u0), (h1, u1), (h2, u2) = FAR25_UREF_FT
    if h <= h0:
        u = u0
    elif h <= h1:
        u = u0 + (u1 - u0) * (h - h0) / (h1 - h0)
    elif h < h2:
        u = u1 + (u2 - u1) * (h - h1) / (h2 - h1)
    else:
        u = u2
    return u * FT


def far25_fg(ld: dict, alt_m: float) -> float:
    """``loads::far25_fg``: 25.341(a)(6) flight profile alleviation factor (1 without R1, R2, Zmo)."""
    r1, r2, zmo = ld.get("mlw_ratio"), ld.get("mzfw_ratio"), ld.get("max_operating_altitude_m")
    if r1 is None or r2 is None or zmo is None:
        return 1.0
    fgz = 1.0 - (zmo / FT) / 250_000.0
    fgm = np.sqrt(r2 * np.tan(np.pi / 4.0 * r1))
    fg0 = 0.5 * (fgz + fgm)
    t = min(max(alt_m / zmo, 0.0), 1.0)
    return fg0 + (1.0 - fg0) * t


def far25_uds_ms(uref, fg, h_m):
    """``loads::far25_uds_ms``: design gust velocity U_ref F_g (H/350 ft)^(1/6)."""
    return uref * fg * (h_m / (FAR25_H_MAX_FT * FT)) ** (1.0 / 6.0)


def far25_critical(uref, fg):
    """``loads::far25_critical``: ``(U_ds, H)`` of the gradient sweep (first maximum, as in Rust)."""
    h0, h1 = FAR25_H_MIN_FT * FT, FAR25_H_MAX_FT * FT
    best_u, best_h = None, h0
    for k in range(FAR25_H_STEPS):
        h = h0 + (h1 - h0) * k / (FAR25_H_STEPS - 1)
        u = far25_uds_ms(uref, fg, h)
        if best_u is None or _re(u) > _re(best_u):
            best_u, best_h = u, h
    return best_u, best_h


def _far25_ude_ms(ld: dict, v, vc, vd):
    alt = ld["gust_altitude_m"]
    uref = far25_uref_ms(alt)
    if _re(v) <= _re(vc):
        u = uref + 0.0 * v
    else:
        t = (v - vc) / (vd - vc)
        t = t if _re(t) < 1.0 else 1.0 + 0.0 * t
        u = uref + (0.5 * uref - uref) * t
    return far25_critical(u, far25_fg(ld, alt))[0]


def _gust_dn(ld: dict, v, vb, vc, vd, kg, a, ws, a1):
    """``LoadsSpec::gust_dn``: positive gust load factor increment at equivalent airspeed ``v``."""
    gust = ld["gust"]

    def discrete(u):
        return kg * RHO0 * u * v * a / (2.0 * ws)

    def turb():
        rho = _isa_density(ld["gust_altitude_m"])
        return a1 * v * np.sqrt(RHO0 / rho) * far25_sigma_ms(ld, v, vc, vd)

    if gust == "far25_continuous":
        return turb()
    if gust == "far25_envelope":
        d, t = discrete(_far25_ude_ms(ld, v, vc, vd)), turb()
        return d if _re(d) > _re(t) else t
    return discrete(_ude(ld, v, vb, vc, vd))


def _ude(ld: dict, v, vb, vc, vd):
    """``LoadsSpec::ude``: gust velocity of the spec's profile."""
    if ld["gust"] in ("far25", "far25_envelope"):
        return _far25_ude_ms(ld, v, vc, vd)
    if ld["gust"] == "far25_continuous":
        return far25_sigma_ms(ld, v, vc, vd)
    return _ude_ms(ld["gust"], ld["gust_altitude_m"], v, vb, vc, vd)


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
    a1 = turb_a1(ws, a, rho, FAR25_TURB_L_FT * FT) if ld["gust"] in CONTINUOUS_GUSTS else None
    # The gust line is linear in v up to VC for every profile: its slope is the value at 1 m/s.
    qb = _gust_dn(ld, 1.0, 1.0, vc, vd, kg, a, ws, a1)
    v_root = (qb + np.sqrt(qb * qb + 4.0 * qa)) / (2.0 * qa)
    vb = v_root if _re(v_root) < vc else vc + 0.0 * v_root

    def dn(v):
        return _gust_dn(ld, v, vb, vc, vd, kg, a, ws, a1)

    g_pos = None
    for x in (1.0 + dn(vb), 1.0 + dn(vc), 1.0 + dn(vd)):
        g_pos = x if g_pos is None or _re(x) > _re(g_pos) else g_pos
    return g_pos if _re(g_pos) > n_max else n_max + 0.0 * g_pos


def with_geometry(sz: dict, g: dict | None) -> dict:
    """Structures box and gust mean chord at the current wing geometry (``[mdo.geometry]``).

    With the geometry model on, the design vector owns the planform: aspect ratio, quarter-chord
    sweep and thickness-to-chord of the box (and the aspect ratio of the ``[loads]`` gust chord)
    replace the ``[structures]`` / ``[loads]`` values, so the optimizer trades them against box
    weight. Taper ratio stays the ``[structures]`` value. Values keep their number type (complex
    step). Without geometry ``sz`` is returned unchanged.
    """
    if not g:
        return sz
    out = {**sz, "aspect_ratio": g["aspect_ratio"], "thickness_to_chord": g["thickness"], "sweep_qc_deg": g["sweep"]}
    if sz.get("loads") is not None:
        out["loads"] = {**sz["loads"], "aspect_ratio": g["aspect_ratio"]}
    return out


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

    if sz["zero_fuel_case"] and _re(m_fuel) > 0.0:
        # Empty tanks: the fuel weight leaves both the lift and the relief.
        lift_zf = n * (w - 2.0 * m_fuel * G0)
        trap_zf = 2.0 * lift_zf / (b * (1.0 + lam)) * (1.0 - (1.0 - lam) * (2.0 * ym / b))
        ell_zf = 4.0 * lift_zf / (np.pi * b) * np.sqrt(inside)
        net_zf = 0.5 * (trap_zf + ell_zf) * dy - n * struct_w
        shear_zf = np.concatenate([np.cumsum(net_zf[::-1])[::-1], [0.0 * dy]])
        terms_zf = 0.5 * (shear_zf[:-1] + shear_zf[1:]) * dy
        moment_zf = np.concatenate([np.cumsum(terms_zf[::-1])[::-1], [0.0 * dy]])
        shear = _vmax(shear, shear_zf)
        moment = _vmax(moment, moment_zf)

    e_mod = sz["elastic_modulus_mpa"] * 1.0e6
    rib = sz["rib_pitch_m"]
    nu = sz["poisson_ratio"]
    kf = sz["farrar_efficiency"]
    sig_cap = _min(sz["compression_stress_cap_mpa"] * 1.0e6, ftu)
    buckling, torsion = sz["buckling"], sz["torsion"]
    n_neg_ratio = 0.0 if sz["n_negative"] is None else sz["n_negative"] / n

    t_min = 0.0 if sz["wing_min_gauge_mm"] is None else sz["wing_min_gauge_mm"] / 1000.0
    s1 = sz["lower_stress_1g_mpa"]

    def a_tension(p):
        return _vmax(p / fty, ult * p / ftu)

    def a_buckling(p, wbox):
        if not buckling:
            return 0.0 * p
        pos = np.real(p) > 0.0
        ps = np.where(pos, p, 1.0 + 0.0 * p)
        sig = _vmin(kf * np.sqrt(e_mod * (ult * ps / wbox) / rib), sig_cap + 0.0 * ps)
        return np.where(pos, ult * ps / sig, 0.0 * p)

    def covers(p, wbox):
        pn = p * n_neg_ratio
        floor = t_min * wbox
        upper = _vmax(_vmax(_vmax(a_tension(p), a_buckling(p, wbox)), a_tension(pn)), floor)
        a_fatigue = 0.0 * p if s1 is None else p / (n * s1 * 1.0e6)
        lower = _vmax(_vmax(_vmax(_vmax(a_tension(p), a_fatigue), a_tension(pn)), a_buckling(pn, wbox)), floor)
        return upper, lower

    d_mid = sz["box_depth_fraction"] * sz["thickness_to_chord"] * chord(ym)
    w_mid = sz["box_width_fraction"] * chord(ym)
    msum = moment[:-1] + moment[1:]
    msum = np.where(np.real(msum) > 0.0, msum, 0.0 * msum)
    p_mid = 0.5 * msum / d_mid
    up, lo = covers(p_mid, w_mid)
    vol_caps = np.cumsum((up + lo) * dy)[-1]
    bending = 2.0 * vol_caps * sz["density_kg_m3"]
    box = bending * sz["wing_non_optimum_factor"]

    if torsion:
        # Torque about the elastic axis, tip inward (``size`` in structures.rs).
        k_taper = 2.0 * cr * (1.0 - lam) / b
        tan_qc = np.tan(sz["sweep_qc_deg"] * (np.pi / 180.0))
        tan_le = tan_qc + 0.25 * k_taper
        tan_ea = tan_qc if sz["elastic_axis_sweep_deg"] is None else np.tan(sz["elastic_axis_sweep_deg"] * (np.pi / 180.0))
        cos_ea = 1.0 / np.sqrt(1.0 + tan_ea * tan_ea)
        q_dive = 0.0 if sz["dive_speed_eas_ms"] is None else 0.5 * RHO0 * sz["dive_speed_eas_ms"] ** 2
        off = 0.25 * chord(ym) + ym * tan_le - sz["elastic_axis_fraction"] * cr - ym * tan_ea
        lift_unit = 0.5 * (2.0 * w / (b * (1.0 + lam)) * (1.0 - (1.0 - lam) * (2.0 * ym / b)) + 4.0 * w / (np.pi * b) * np.sqrt(inside)) * dy
        a_cum = np.cumsum((-lift_unit * off * cos_ea)[::-1])[::-1]
        b_cum = np.cumsum((sz["cm0"] * q_dive * chord(ym) ** 2 * dy * cos_ea)[::-1])[::-1]
        cases = [n, 1.0 + 0.0 * n] + ([-sz["n_negative"] + 0.0 * n] if sz["n_negative"] is not None else [])
        t_panel = None
        for nc in cases:
            t = _vabs(nc * a_cum + b_cum)
            t_panel = t if t_panel is None else _vmax(t_panel, t)
        torque = np.concatenate([t_panel, [0.0 * dy]])
        tau_a = sz["shear_allowable_fraction"] * ftu
        t_mid = 0.5 * (torque[:-1] + torque[1:])
        v_mid = 0.5 * _vabs(shear[:-1] + shear[1:])
        q_t = ult * t_mid / (2.0 * (w_mid * d_mid) * 1.0)
        q_w = q_t + ult * v_mid / (2.0 * d_mid)
        web_t = _vmax(q_w / tau_a, t_min + 0.0 * q_w)
        if buckling:
            ks = 5.35 + 4.0 * np.where(np.real(rib + 0.0 * d_mid) >= np.real(d_mid), (d_mid / rib) ** 2, (rib / d_mid) ** 2)
            kk = ks * np.pi**2 / (12.0 * (1.0 - nu * nu))
            web_t = _vmax(web_t, (q_w * d_mid**2 / (kk * e_mod)) ** (1.0 / 3.0))
        web_kg = 2.0 * np.cumsum(2.0 * d_mid * web_t * dy)[-1] * sz["density_kg_m3"]
        t_skin = q_t / tau_a
        vol_skin = np.cumsum((w_mid * _vmax(t_skin - up / w_mid, 0.0 * t_skin) + w_mid * _vmax(t_skin - lo / w_mid, 0.0 * t_skin)) * dy)[-1]
        box = box + web_kg + 2.0 * vol_skin * sz["density_kg_m3"]

    shell = 0.0 * w0
    if sz["fuselage_length_m"] is not None:
        length, dia = sz["fuselage_length_m"], sz["fuselage_diameter_m"]
        r = dia / 2.0
        n_f = n if sz["n_negative"] is None else _max(n, sz["n_negative"] + 0.0 * n)
        m = n_f * sz["fuselage_load_fraction"] * w * length / 8.0

        def t_buck(mm):
            return np.sqrt(ult * mm / (0.3 * np.pi * e_mod * r)) if buckling else 0.0 * mm

        t_b = _max(ult * m / (np.pi * r * r * ftu), t_buck(m))
        t_p = sz["pressure_factor"] * sz["cabin_delta_p_pa"] * r / ftu
        t_vt = 0.0 * t_b
        if sz["vtail_area_m2"] is not None:
            y_v = CN_VTAIL * 0.5 * RHO0 * sz["maneuver_speed_eas_ms"] ** 2 * sz["vtail_area_m2"]
            ms = y_v * sz["vtail_arm_m"]
            t_side = _max(ult * ms / (np.pi * r * r * ftu), t_buck(ms) + 0.0 * t_b)
            tau = ult * (y_v / (np.pi * r) + abs(y_v * sz["vtail_cp_height_m"]) / (2.0 * np.pi * r * r))
            t_vt = _max(t_side, tau / (sz["shear_allowable_fraction"] * ftu) + 0.0 * t_b)
        t_min = sz["min_skin_mm"] / 1000.0
        dp = sz["cabin_delta_p_pa"]
        t_fat = 0.0 if sz["hoop_stress_1p_mpa"] is None else dp * r / (sz["hoop_stress_1p_mpa"] * 1.0e6)
        t_c = 0.0 * t_b
        if sz["combined_pressure_bending"] and dp > 0.0:
            t_c = ult * (m / (np.pi * r * r) + dp * r / 2.0) / ftu
        t = _max(_max(_max(t_b, t_p), t_vt), t_min + 0.0 * t_b)
        t = _max(_max(t, t_fat + 0.0 * t_b), t_c)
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
