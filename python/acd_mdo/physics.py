"""Constraint-diagram physics, mirroring ``acd-core`` line for line.

Every function here accepts real or complex inputs so OpenMDAO can take complex-step
derivatives through it. Branch decisions use the real part only.

References are the same as in the Rust engine: the master equation and takeoff roll follow
Mattingly, Heiser and Pratt, *Aircraft Engine Design* 2e (Sec. 2.2, Case 6, Eqs. 2.23 to 2.26),
lapse models follow Sec. 2.3.2, Eqs. 2.52 to 2.55.
"""

from __future__ import annotations

from dataclasses import dataclass, field

import numpy as np

G0 = 9.80665
R_AIR = 287.05287
GAMMA = 1.4
T0 = 288.15
P0 = 101_325.0
RHO0 = 1.225
LAPSE = 0.0065


def _re(x) -> float:
    return float(np.real(x))


@dataclass
class Atmosphere:
    temperature: object
    pressure: object
    density: object
    sound_speed: object
    theta: object
    delta: object
    sigma: object


def isa(h) -> Atmosphere:
    """ISA at geopotential altitude ``h`` (m), clamped to -5..32 km like the Rust engine."""
    hr = _re(h)
    if hr < -5_000.0:
        h = 0.0 * h - 5_000.0
    elif hr > 32_000.0:
        h = 0.0 * h + 32_000.0
    t11 = T0 - LAPSE * 11_000.0
    p11 = P0 * (t11 / T0) ** (G0 / (LAPSE * R_AIR))
    if _re(h) <= 11_000.0:
        t = T0 - LAPSE * h
        p = P0 * (t / T0) ** (G0 / (LAPSE * R_AIR))
    elif _re(h) <= 20_000.0:
        t = t11 + 0.0 * h
        p = p11 * np.exp(-G0 * (h - 11_000.0) / (R_AIR * t11))
    else:
        p20 = p11 * np.exp(-G0 * 9_000.0 / (R_AIR * t11))
        t = t11 + 0.001 * (h - 20_000.0)
        p = p20 * (t / t11) ** (-G0 / (0.001 * R_AIR))
    rho = p / (R_AIR * t)
    return Atmosphere(t, p, rho, np.sqrt(GAMMA * R_AIR * t), t / T0, p / P0, rho / RHO0)


def isa_offset(h, delta_isa) -> Atmosphere:
    """``acd_core::atmosphere::isa_offset``: pressure altitude ``h`` on a day ``delta_isa`` K off ISA.

    Pressure is the ISA pressure at ``h``; ``T = T_ISA + delta_isa``; ``rho = p / (R T)``. ``theta`` and
    ``sigma`` stay referred to sea-level ISA. Adding 0 leaves every ISA value bit-identical.
    """
    a = isa(h)
    t = a.temperature + delta_isa
    rho = a.pressure / (R_AIR * t)
    return Atmosphere(t, a.pressure, rho, np.sqrt(GAMMA * R_AIR * t), t / T0, a.delta, rho / RHO0)


def _atm(c: dict, h) -> Atmosphere:
    """Atmosphere of constraint ``c`` at pressure altitude ``h`` (its ``delta_isa``, default 0)."""
    return isa_offset(h, c.get("delta_isa", 0.0))


# ---------------------------------------------------------------------------------------
# Propulsion


def alpha(prop: dict, h, m):
    """Installed thrust (or power) lapse at altitude ``h`` (m) and Mach ``m`` (ISA day)."""
    return alpha_atm(prop, isa(h), m)


def alpha_atm(prop: dict, a: Atmosphere, m):
    """Lapse for an explicit atmosphere state (``Propulsion::alpha_atm``)."""
    ram = 1.0 + 0.2 * m * m
    theta0 = a.theta * ram
    delta0 = a.delta * ram**3.5
    kind = prop["kind"]
    if kind == "propeller":
        if prop.get("lapse", "piston") == "piston":
            return a.sigma - (1.0 - a.sigma) / 7.55
        return delta0
    tr = prop["throttle_ratio"]
    below = _re(theta0) <= _re(tr)
    if kind == "high_bypass":
        base = 1.0 - 0.49 * np.sqrt(m)
        return delta0 * base if below else delta0 * (base - 3.0 * (theta0 - tr) / (1.5 + m))
    if kind == "low_bypass_dry":
        return 0.6 * delta0 if below else 0.6 * delta0 * (1.0 - 3.8 * (theta0 - tr) / theta0)
    if kind == "low_bypass_max":
        return delta0 if below else delta0 * (1.0 - 3.5 * (theta0 - tr) / theta0)
    if kind == "turbojet":
        sm = np.sqrt(m)
        if not prop.get("military", False):
            base = 1.0 - 0.3 * (theta0 - 1.0) - 0.1 * sm
            return delta0 * base if below else delta0 * (base - 1.5 * (theta0 - tr) / theta0)
        if below:
            return 0.8 * delta0 * (1.0 - 0.16 * sm)
        return 0.8 * delta0 * (1.0 - 0.16 * sm - 24.0 * (theta0 - tr) / ((9.0 + m) * theta0))
    raise ValueError(f"unknown propulsion kind {kind}")


def is_propeller(prop: dict) -> bool:
    return prop["kind"] == "propeller"


def eta_at(prop: dict, v):
    """Propeller efficiency at airspeed ``v`` (mirrors Propulsion::eta_at): piecewise-linear
    ``eta_curve`` (constant outside), else the constant ``eta``. Complex-step safe (the segment is
    chosen on the real part)."""
    curve = prop.get("eta_curve") or []
    if not curve:
        return prop["eta"]
    vr = _re(v)
    if vr <= curve[0][0]:
        return curve[0][1] + 0.0 * v
    if vr >= curve[-1][0]:
        return curve[-1][1] + 0.0 * v
    i = next(k for k in range(1, len(curve)) if curve[k][0] > vr)
    (x0, y0), (x1, y1) = curve[i - 1], curve[i]
    return y0 + (v - x0) / (x1 - x0) * (y1 - y0)


def axis_label(prop: dict) -> str:
    return "P/W (W/N)" if is_propeller(prop) else "T/W"


# ---------------------------------------------------------------------------------------
# Constraints

BFL_REFERENCE_HEIGHT = 21.0  # m, twice the 35 ft obstacle (Torenbeek)
THRUST_TYPES = ("cruise", "turn", "climb", "specific_excess_power", "takeoff_roll", "climb_gradient", "balanced_field", "hover_floor", "plugin")
WS_TYPES = ("stall", "landing_roll")

ALPHA_FLOOR = 1e-4
SG_FLOOR_FRACTION = 0.05


@dataclass
class ConstraintEval:
    """Result of evaluating one constraint at a wing loading.

    ``required`` is the thrust (or power) loading for loading-type constraints and the
    wing-loading ceiling (N/m2) for wing-loading-type ones. ``impossible`` reproduces the Rust
    engine's ``Limit::Impossible``. ``aux`` holds smooth feasibility functions (``<= 0`` when the
    condition is physically reachable) that the optimizer uses instead of the hard flag.
    """

    kind: str  # "loading" | "max_ws"
    required: object
    impossible: bool = False
    aux: dict = field(default_factory=dict)
    detail: dict = field(default_factory=dict)


def _mach_speed(a, mach, speed):
    if mach is not None:
        return mach, mach * a.sound_speed
    if speed is not None:
        return speed / a.sound_speed, speed
    return 0.0, 0.0


WAVE_MODEL_MAX_MACH = 1.05  # Korn/Lock ramp is a transonic fit: held above this Mach (see acd_core::aero_buildup)


def wave_drag(aero: dict, m, cl):
    """Wave-drag coefficient for the geometry model; zero without geometry.

    ``Mdd`` is Korn's equation with simple sweep theory, ``Mdd = kappa/cos - (t/c)/cos^2 - 0.1 CL/cos^3``:
    Torenbeek, Advanced Aircraft Design (2013), Eqs. (10.46)-(10.48), pp. 301-302 (kappa ~ 0.95 for
    supercritical sections; the default 0.87 for conventional sections is Mason's value and is NOT in
    the library). Raymer 6th ed. gives only charts (Figs. 12.29-12.30, pp. 436-437). The ramp
    ``CDw = 20 (M - Mcrit)^4`` with ``Mcrit = Mdd - (0.1/80)^(1/3)`` is Malone and Mason (1995) and is
    also not in the library: still VERIFY. Torenbeek notes no analytic wave-drag expression is reliable (p. 87).
    """
    wv = aero.get("wave")
    if wv is None or m is None:
        return 0.0
    cs = wv["cos"]
    mdd = wv["kappa"] / cs - wv["tc"] / cs**2 - cl / (10.0 * cs**3)
    m = m if _re(m) <= WAVE_MODEL_MAX_MACH else WAVE_MODEL_MAX_MACH  # mirrors acd_core::aero_buildup::WAVE_MODEL_MAX_MACH
    x = m - (mdd - (0.1 / 80.0) ** (1.0 / 3.0))
    return 20.0 * x**4 if _re(x) > 0.0 else 0.0 * x


def thrust_to_weight_inst(aero: dict, q, v, w, n, ps, cd_extra, m=None):
    cl = n * w / q
    if aero.get("wave") is not None:
        cd_extra = cd_extra + wave_drag(aero, m, cl)
    return q / w * (aero["k1"] * cl * cl + aero["k2"] * cl + aero["cd0"] + cd_extra) + ps / v


def _finish(prop, beta, a, m, v, t_w, ev: ConstraintEval, track_lapse: bool = False) -> ConstraintEval:
    al = alpha_atm(prop, a, m)
    ev.detail["alpha"] = al
    if track_lapse:
        # Only the takeoff lapse moves with wing loading (through V_TO); elsewhere a
        # non-positive lapse is a property of the requirement, reported before optimizing.
        ev.aux["thrust_lapse"] = ALPHA_FLOOR / al - 1.0 if _re(al) > 0 else 1.0 + 0.0 * al
    if _re(al) <= 0.0:
        ev.impossible = True
        al = ALPHA_FLOOR + 0.0 * al
    t_sl = beta / al * t_w
    ev.required = t_sl * v / eta_at(prop, v) if is_propeller(prop) else t_sl
    return ev


def thrust_available_factor(c: dict) -> float:
    """``Constraint::thrust_available_factor``: part-throttle factor times (n - 1) / n with one engine out."""
    n = c.get("engines_total")
    oei = (n - 1) / n if n is not None and n >= 2 else 1.0
    return c.get("thrust_factor", 1.0) * oei


def evaluate(c: dict, aero: dict, prop: dict, ws, method: str = "mattingly", layout: dict | None = None) -> ConstraintEval:
    """Evaluate ``c`` (see ``_evaluate``) and apply the constraint's available-thrust factor to loading results."""
    ev = _evaluate(c, aero, prop, ws, method, layout)
    f = thrust_available_factor(c)
    if f != 1.0 and ev.kind == "loading" and not ev.impossible:
        ev.required = ev.required / f
    return ev


def _evaluate(c: dict, aero: dict, prop: dict, ws, method: str = "mattingly", layout: dict | None = None) -> ConstraintEval:
    """Evaluate constraint ``c`` at takeoff wing loading ``ws`` (N/m2) under ``method``.

    Mirrors ``acd_core::methods::evaluate``: Torenbeek and Loftin override only the takeoff and
    landing constraints and fall back to the Mattingly master equation for the rest. ``aero``
    must already include the layout (``effective_aero``). ``hover_floor`` constraints come from
    the layout's lift system and need ``layout``.
    """
    if c["type"] == "hover_floor":
        return ConstraintEval("loading", hover_floor(layout, prop) + 0.0 * ws)
    if c["type"] == "plugin":
        from . import plugins

        return ConstraintEval("loading", plugins.run_constraint(c, aero, prop, ws) + 0.0 * ws)
    if method == "torenbeek":
        ev = _torenbeek(c, aero, prop, ws)
        if ev is not None:
            return ev
    elif method == "loftin":
        ev = _loftin(c, aero, prop, ws)
        if ev is not None:
            return ev
    elif method == "raymer":
        ev = _raymer(c, aero, prop, ws)
        if ev is not None:
            return ev
    elif method == "nicolai":
        ev = _nicolai(c, aero, prop, ws)
        if ev is not None:
            return ev
    elif method == "roskam":
        ev = _roskam(c, aero, prop, ws)
        if ev is not None:
            return ev
    elif method != "mattingly":
        raise ValueError(f"unknown method {method}")
    return _mattingly(c, aero, prop, ws)


def _mattingly(c: dict, aero: dict, prop: dict, ws) -> ConstraintEval:
    t = c["type"]
    beta = c["beta"]
    w = beta * ws
    if t == "stall":
        rho = _atm(c, c["altitude"]).density
        cl_max = aero[{"clean": "cl_max_clean", "takeoff": "cl_max_takeoff", "landing": "cl_max_landing"}[c.get("configuration", "clean")]]
        return ConstraintEval("max_ws", 0.5 * rho * c["speed"] ** 2 * cl_max / beta)
    if t == "climb_gradient":
        # FAR 25 style: gradient flown at k Vs of a configuration; T/W independent of W/S (acd-core ClimbGradient).
        a = _atm(c, c["altitude"])
        cfg = c.get("configuration", "clean")
        cl_max = aero[{"clean": "cl_max_clean", "takeoff": "cl_max_takeoff", "landing": "cl_max_landing"}[cfg]]
        extra = aero["delta_cd0_takeoff"] if cfg == "takeoff" else 0.0
        k = c["speed_factor"]
        v = k * np.sqrt(2.0 * w / (a.density * cl_max))
        cl = cl_max / (k * k)
        cd = aero["cd0"] + extra + c["cdr"] + aero["k1"] * cl * cl + aero["k2"] * cl
        gradient = c["gradient"]
        if c.get("stall_rate_coefficient") is not None:
            # FAR 23.67: rate of climb = coefficient * Vso^2 (ft/min, kt), Vso in the landing configuration.
            v_so = np.sqrt(2.0 * w / (a.density * aero["cl_max_landing"]))
            gradient = c["stall_rate_coefficient"] * (v_so / 0.514444) ** 2 * 0.00508 / v
        ev = ConstraintEval("loading", None)
        ev.detail.update(speed=v, mach=v / a.sound_speed)
        _finish(prop, beta, a, v / a.sound_speed, v, gradient + cd / cl, ev)
        return ev
    if t == "balanced_field":
        # Torenbeek Eq. 9.11 solved for T/W at V2 (acd-core balanced_field_t_w): L n t^2 - (L c + A n + h) t + A c = 0.
        a = _atm(c, c["altitude"])
        v2f = c["v2_speed_factor"]
        cl2 = aero["cl_max_takeoff"] / (v2f * v2f)
        cd2 = aero["cd0"] + aero["delta_cd0_takeoff"] + c["cdr"] + aero["k1"] * cl2 * cl2 + aero["k2"] * cl2
        cc = cd2 / cl2
        n = 1.0 - 1.0 / c["engines"]
        a_run = w / (a.density * G0 * cl2 * c["run_factor"])
        dist = c["distance"]
        b = dist * cc + a_run * n + BFL_REFERENCE_HEIGHT
        t_w = (b + np.sqrt(b * b - 4.0 * dist * n * a_run * cc)) / (2.0 * dist * n)
        v2 = v2f * np.sqrt(2.0 * w / (a.density * aero["cl_max_takeoff"]))
        ev = ConstraintEval("loading", None)
        ev.detail.update(speed=v2, mach=v2 / a.sound_speed)
        _finish(prop, beta, a, v2 / a.sound_speed, v2, t_w, ev)
        return ev
    if t == "landing_roll":
        rho = _atm(c, c["altitude"]).density
        if c.get("model", "simple") == "mattingly":
            return _mattingly_landing(c, aero, rho)
        v_td = np.sqrt(2.0 * c["decel_g"] * G0 * c["distance"])
        v_s = v_td / c["touchdown_speed_factor"]
        return ConstraintEval("max_ws", 0.5 * rho * v_s * v_s * aero["cl_max_landing"] / beta)
    if t == "takeoff_roll":
        ev = ConstraintEval("loading", None)
        a = _atm(c, c["altitude"])
        k = c["liftoff_speed_factor"]
        mu = c["mu"]
        v_s = np.sqrt(2.0 * w / (a.density * aero["cl_max_takeoff"]))
        v_to = k * v_s
        s_r = c["rotation_time"] * v_to
        if c.get("obstacle_height") is not None:
            return _takeoff_obstacle(c, aero, prop, a, ws, ev)
        s_g = c["distance"] - s_r
        ev.aux["rotation_distance"] = s_r / ((1.0 - SG_FLOOR_FRACTION) * c["distance"]) - 1.0
        ev.detail.update(v_to=v_to, s_ground=s_g, s_rotation=s_r)
        if _re(s_g) <= 0.0:
            ev.impossible = True
        if _re(s_g) < SG_FLOOR_FRACTION * _re(c["distance"]):
            s_g = 0.0 * s_g + SG_FLOOR_FRACTION * c["distance"]
        cl = aero["cl_max_takeoff"] / (k * k)
        psi = aero["cd0"] + aero["delta_cd0_takeoff"] + c["cdr"] + k1_ground(aero) * cl * cl + aero["k2"] * cl - mu * cl
        x = psi * k * k * beta / aero["cl_max_takeoff"]
        e = s_g * a.density * G0 * psi / w
        if abs(_re(e)) < 1e-9:
            big_a = beta * v_to * v_to / (2.0 * G0 * s_g)
        else:
            big_a = x / -np.expm1(-e)
        m = 0.7 * v_to / a.sound_speed
        ev.detail["mach"] = m
        _finish(prop, beta, a, m, 0.7 * v_to, big_a / beta + mu, ev, track_lapse=True)
        return ev
    # Master-equation family.
    h = c["altitude"]
    atm = _atm(c, h)
    m, v = _mach_speed(atm, c.get("mach"), c.get("speed"))
    n = c.get("n", 1.0) if t in ("turn", "specific_excess_power") else 1.0
    ps = {"climb": c.get("rate"), "specific_excess_power": c.get("ps")}.get(t, 0.0)
    ev = ConstraintEval("loading", None)
    q = 0.5 * atm.density * v * v
    cl = n * w / q
    ev.detail.update(cl=cl, q=q, mach=m, speed=v)
    ev.aux["lift_coefficient"] = cl / aero["cl_max_clean"] - 1.0
    if _re(cl) > _re(aero["cl_max_clean"]):
        ev.impossible = True
    t_w = thrust_to_weight_inst(aero, q, v, w, n, ps, c["cdr"], m=m)
    _finish(prop, beta, atm, m, v, t_w, ev)
    return ev


TRANSITION_CL_FRACTION = 0.8  # Mattingly Sec. 2.2.6: CL = 0.8 CLmax in rotation and transition
BRAKING_CL_FRACTION = 0.8


def _mattingly_landing(c: dict, aero: dict, rho) -> ConstraintEval:
    """Case 7 landing, Eqs. (2.31)-(2.37): ``S_L = t_FR V_TD + S_B`` (``MattinglyLanding``).

    Solves ``a ws + b sqrt(ws) = S_L`` for the largest ``W_TO/S``. Everything that can make it
    impossible is independent of the wing loading, so ``check_requirements`` reports it up front.
    """
    beta, cl_max, k_td = c["beta"], aero["cl_max_landing"], c["touchdown_speed_factor"]
    mu_b, rev = c["braking_mu"], c["reverse_thrust"]
    bad = ConstraintEval("max_ws", float("nan"), impossible=True)
    decel0 = mu_b + rev
    if _re(decel0) <= 0.0:
        return bad
    cl = BRAKING_CL_FRACTION * cl_max / (k_td * k_td)
    psi = aero["cd0"] + c["cdr"] + c["chute_cd"] + k1_ground(aero) * cl * cl + aero["k2"] * cl - mu_b * cl
    x = psi * k_td * k_td / (cl_max * decel0)
    if _re(x) <= -1.0:
        return bad
    f = k_td * k_td / (cl_max * decel0) if abs(_re(x)) < 1e-9 else np.log1p(x) / psi
    a = beta / (rho * G0) * f  # S_B per unit wing loading
    b = c["free_roll_time"] * k_td * np.sqrt(2.0 * beta / (rho * cl_max))
    s_l = c["distance"]
    if _re(a) <= 0.0 or _re(s_l) <= 0.0:
        return bad
    root = (-b + np.sqrt(b * b + 4.0 * a * s_l)) / (2.0 * a)
    return ConstraintEval("max_ws", root * root)


def _obstacle_distance(g: dict, tw):
    """``TakeoffGeometry::distance``: total takeoff distance for ``T_SL/W_TO = tw`` or ``None``."""
    w = g["beta"] * g["ws"]
    v_to = g["k"] * np.sqrt(2.0 * w / (g["rho"] * g["cl_max"]))
    big_a = g["alpha_g"] * tw - g["beta"] * g["mu"]
    x = g["psi"] * g["k"] ** 2 * g["beta"] / g["cl_max"]
    if _re(big_a) <= 0.0 or (_re(g["psi"]) > 0.0 and _re(x) >= _re(big_a)):
        return None
    if abs(_re(g["psi"])) < 1e-12:
        s_g = g["beta"] * v_to * v_to / (2.0 * G0 * big_a)
    else:
        s_g = -w / (g["rho"] * G0 * g["psi"]) * np.log(1.0 - x / big_a)
    s_r = g["t_r"] * v_to
    q = 0.5 * g["rho"] * v_to * v_to
    sin_th = g["alpha_c"] / g["beta"] * tw - q * g["cd_climb"] / w
    if _re(sin_th) <= 0.0 or _re(sin_th) >= 1.0:
        return None
    # Transition flown at no less than 1.15 Vs (mirrors acd-core MIN_TRANSITION_SPEED_FACTOR)
    k_tr = max(g["k"], 1.15)
    v_tr = v_to * k_tr / g["k"]
    n = TRANSITION_CL_FRACTION * k_tr**2
    if _re(n) <= 1.0:
        return None
    r = v_tr * v_tr / (G0 * (n - 1.0))
    th = np.arcsin(sin_th)
    h_tr = r * (1.0 - np.cos(th))
    if _re(g["h_obs"]) > _re(h_tr):
        s_air = r * np.sin(th) + (g["h_obs"] - h_tr) / np.tan(th)
    else:
        s_air = r * np.sin(np.arccos(1.0 - g["h_obs"] / r))
    return s_g + s_r + s_air


def _obstacle_required_tw(g: dict, s_to):
    """``required_tsl_w``: scan up from the lift-off limit, bisect on the real parts, then one
    complex Newton step so the complex step differentiates the implicit root exactly."""
    real = {k: (_re(v) if not isinstance(v, str) else v) for k, v in g.items()}
    s_real = _re(s_to)

    def meets(tw):
        s = _obstacle_distance(real, tw)
        return s is not None and _re(s) <= s_real

    lo, hi = 0.0, 0.02
    while not meets(hi):
        lo = hi
        hi *= 1.15
        if hi > 20.0:
            return None
    for _ in range(80):
        mid = 0.5 * (lo + hi)
        if meets(mid):
            hi = mid
        else:
            lo = mid
    if not any(np.iscomplexobj(v) for v in g.values() if not isinstance(v, str)) and not np.iscomplexobj(s_to):
        return hi
    h = 1e-30
    d = np.imag(_obstacle_distance({k: v for k, v in real.items()}, hi + 1j * h)) / h
    f = _obstacle_distance(g, hi + 0.0j) - s_to
    return hi - f / d


def k1_ground(aero: dict):
    """Ground-roll induced-drag factor (Nicolai and Carichner Vol. 1, Sec. 10.2); mirrors `Aero::k1_ground`."""
    hb = aero.get("ground_effect_h_over_b")
    if hb is not None and 0.0 < hb <= 0.25:
        hb = max(hb, 0.033)
        sigma = (1.0 - 1.32 * hb) / (1.05 + 7.4 * hb)
        return aero["k1"] * (1.0 - sigma)
    return aero["k1"]


def _takeoff_obstacle(c: dict, aero: dict, prop: dict, a, ws, ev: ConstraintEval) -> ConstraintEval:
    """Takeoff over an obstacle, Mattingly Case 6 with Eqs. (2.26)-(2.30)."""
    beta, k, mu = c["beta"], c["liftoff_speed_factor"], c["mu"]
    w = beta * ws
    v_to = k * np.sqrt(2.0 * w / (a.density * aero["cl_max_takeoff"]))
    cl = aero["cl_max_takeoff"] / (k * k)
    c0 = aero["cd0"] + aero["delta_cd0_takeoff"] + c["cdr"]
    psi = c0 + k1_ground(aero) * cl * cl + aero["k2"] * cl - mu * cl
    clm = TRANSITION_CL_FRACTION * aero["cl_max_takeoff"]
    al_g = alpha_atm(prop, a, 0.7 * v_to / a.sound_speed)
    al_c = alpha_atm(prop, a, v_to / a.sound_speed)
    ev.detail.update(v_to=v_to, s_rotation=c["rotation_time"] * v_to, mach=0.7 * v_to / a.sound_speed)
    ev.aux["rotation_distance"] = c["rotation_time"] * v_to / ((1.0 - SG_FLOOR_FRACTION) * c["distance"]) - 1.0
    ev.aux["thrust_lapse"] = ALPHA_FLOOR / al_g - 1.0 if _re(al_g) > 0 and _re(al_c) > 0 else 1.0 + 0.0 * al_g
    ev.detail["alpha"] = al_g
    g = {
        "rho": a.density,
        "beta": beta,
        "ws": ws,
        "cl_max": aero["cl_max_takeoff"],
        "k": k,
        "mu": mu,
        "psi": psi,
        "t_r": c["rotation_time"],
        "h_obs": c["obstacle_height"],
        "alpha_g": al_g,
        "alpha_c": al_c,
        "cd_climb": c0 + aero["k1"] * clm * clm + aero["k2"] * clm,
    }
    tw = _obstacle_required_tw(g, c["distance"])
    if tw is None:
        ev.impossible = True
        tw = 20.0 + 0.0 * ws
    ev.required = tw * 0.7 * v_to / eta_at(prop, 0.7 * v_to) if is_propeller(prop) else tw
    return ev


# ---------------------------------------------------------------------------------------
# Method overlays (acd-core methods/torenbeek.rs and methods/loftin.rs)

TORENBEEK_N_ENG = 2.0
TORENBEEK_K_T = 0.85
TORENBEEK_H_TO = 21.0
TORENBEEK_CL2_RATIO = 0.786


def _torenbeek_takeoff_tw(k_d, l_to, rho, span_term):
    """Torenbeek (2013) Eq. (9.19)."""
    a = k_d - 1.0 / TORENBEEK_N_ENG
    return 1.15 * np.sqrt(span_term / (a * l_to * TORENBEEK_K_T * rho * G0)) + 2.0 * TORENBEEK_H_TO / (a * l_to)


def _torenbeek(c: dict, aero: dict, prop: dict, ws) -> ConstraintEval | None:
    t = c["type"]
    if t == "landing_roll":
        # Eq. (9.25) inverted for the approach speed, then Eq. (9.26).
        l_lf = c["distance"]
        if _re(l_lf) <= 250.0:
            return ConstraintEval("max_ws", float("nan"), impossible=True)
        v_app = np.sqrt(2.0 * G0 * (l_lf - 250.0) / (1.56 / c["decel_g"] + 1.07))
        rho = _atm(c, c["altitude"]).density
        return ConstraintEval("max_ws", 0.335 * rho * v_app * v_app * aero["cl_max_landing"] / c["beta"])
    if t == "takeoff_roll":
        if is_propeller(prop):
            return None  # chapter 9 is formulated for thrust; the master equation is used
        a = _atm(c, c["altitude"])
        w = c["beta"] * ws
        c0 = aero["cd0"] + aero["delta_cd0_takeoff"] + c["cdr"]
        span_term = w * aero["k1"]
        ev = ConstraintEval("loading", None)
        tw = _torenbeek_takeoff_tw(1.0, c["distance"], a.density, span_term)
        # Same 30 fixed-point iterations on k_D = 1 - C0/(T/W) (Eq. 9.13) as the Rust engine; the
        # complex step differentiates exactly this map.
        for _ in range(30):
            kd = 1.0 - c0 / tw
            if _re(kd) - 1.0 / TORENBEEK_N_ENG <= 0.0:
                ev.impossible = True
                kd = 0.0 * kd + 1.0 / TORENBEEK_N_ENG + 1e-3
            tw = _torenbeek_takeoff_tw(kd, c["distance"], a.density, span_term)
        kd = 1.0 - c0 / tw
        ev.aux["engine_out_margin"] = (1.0 / TORENBEEK_N_ENG) / kd - 1.0 if _re(kd) > 0 else 1.0 + 0.0 * kd
        if not np.isfinite(_re(tw)) or _re(kd) - 1.0 / TORENBEEK_N_ENG <= 0.0:
            ev.impossible = True
        v2 = np.sqrt(2.0 * w / (a.density * TORENBEEK_CL2_RATIO * aero["cl_max_takeoff"]))
        ev.detail.update(v2=v2, k_d=kd)
        return _finish(prop, c["beta"], a, v2 / a.sound_speed, v2, tw, ev, track_lapse=True)
    return None


LOFTIN_K_L = 0.107
LOFTIN_K_TO = 2.34


def _loftin(c: dict, aero: dict, prop: dict, ws) -> ConstraintEval | None:
    t = c["type"]
    if t == "landing_roll":
        sigma = _atm(c, c["altitude"]).sigma
        # Scholz Eq. (5.5)/(5.6); beta is m_ML/m_MTO.
        return ConstraintEval("max_ws", LOFTIN_K_L * sigma * aero["cl_max_landing"] * c["distance"] / c["beta"] * G0)
    if t == "takeoff_roll":
        if is_propeller(prop):
            return None  # the regression is for jets
        sigma = _atm(c, c["altitude"]).sigma
        # Scholz Eq. (5.10). No thrust lapse: the regression is in sea-level static thrust.
        return ConstraintEval("loading", LOFTIN_K_TO * (c["beta"] * ws / G0) / (c["distance"] * sigma * aero["cl_max_takeoff"]))
    return None


# Raymer, Aircraft Design: A Conceptual Approach, 6th ed., ch. 5 (acd-core methods/raymer.rs).
# Takeoff lines are straight-line fits digitised from Fig. 5.4 (page 130) by the Rust engine, mirrored here.
RAYMER_TOP_LINES = {  # (propeller, over_50ft): (slope, intercept), distance in ft = slope * TOP + intercept
    (False, False): (23.4, -1567.0),
    (False, True): (24.5, -1117.0),
    (True, False): (8.31, -280.0),
    (True, True): (10.6, -300.0),
}
RAYMER_S_A = 183.0  # obstacle-clearance constant of Eq. (5.11), m
_PSF_PER_PA = 1.0 / 47.880_258
_WPN_PER_HP_LB = 745.699_87 / 4.448_222
_FT = 3.280_839_9


def _raymer(c: dict, aero: dict, prop: dict, ws) -> ConstraintEval | None:
    t = c["type"]
    if t == "landing_roll":
        # Eq. (5.11): S_land = 5 (W/S) / (sigma CLmax) + Sa in kg/m2 and m; 0.66 on the roll with reverse thrust.
        sigma = _atm(c, c["altitude"]).sigma
        k = 5.0 * 0.66 if _re(c.get("reverse_thrust", 0.0)) > 0.0 else 5.0
        ground = c["distance"] - RAYMER_S_A
        if _re(ground) <= 0.0:
            return ConstraintEval("max_ws", float("nan"), impossible=True)
        return ConstraintEval("max_ws", ground * sigma * aero["cl_max_landing"] / k * G0 / c["beta"])
    if t == "takeoff_roll":
        # Eqs. (5.8)/(5.9) through the takeoff parameter: TOP = (distance - intercept) / slope.
        sigma = _atm(c, c["altitude"]).sigma
        slope, intercept = RAYMER_TOP_LINES[(is_propeller(prop), c.get("obstacle_height") is not None)]
        top = (c["distance"] * _FT - intercept) / slope
        if _re(top) <= 0.0:
            return ConstraintEval("loading", float("nan"), impossible=True)
        cl_to = aero["cl_max_takeoff"] / 1.21
        per_w = c["beta"] * ws * _PSF_PER_PA / (top * sigma * cl_to)
        return ConstraintEval("loading", per_w * _WPN_PER_HP_LB if is_propeller(prop) else per_w)
    return None


# Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 1, ch. 6 (acd-core methods/nicolai.rs).
NICOLAI_THETA_APP = 3.0 * np.pi / 180.0  # approach glide angle


def _nicolai(c: dict, aero: dict, prop: dict, ws) -> ConstraintEval | None:
    t = c["type"]
    if t == "landing_roll":
        # Eq. (6.5): S_L = 79.4 (W/S)/(sigma CLmax) + 50/tan(theta_app) in ft and psf, solved for W/S.
        sigma = _atm(c, c["altitude"]).sigma
        x = (c["distance"] * _FT - 50.0 / np.tan(NICOLAI_THETA_APP)) / 79.4
        if _re(x) <= 0.0:
            return ConstraintEval("max_ws", float("nan"), impossible=True)
        return ConstraintEval("max_ws", x * sigma * aero["cl_max_landing"] / _PSF_PER_PA / c["beta"])
    if t == "takeoff_roll":
        if is_propeller(prop):
            return None  # Eq. (6.3) is a thrust relation; the master equation is used
        # Eq. (6.3): S_TO = 20.9 x/(T/W) + 69.6 sqrt(x), x = (W/S)/(sigma CLmax) in psf, solved for T/W.
        sigma = _atm(c, c["altitude"]).sigma
        x = c["beta"] * ws * _PSF_PER_PA / (sigma * aero["cl_max_takeoff"])
        s_to = c["distance"] * _FT
        ev = ConstraintEval("loading", None)
        floor_room = SG_FLOOR_FRACTION * s_to
        room = s_to - 69.6 * np.sqrt(x)
        ev.aux["takeoff_room"] = 69.6 * np.sqrt(x) / ((1.0 - SG_FLOOR_FRACTION) * s_to) - 1.0
        if _re(room) <= 0.0:
            ev.impossible = True
        if _re(room) < _re(floor_room):
            room = 0.0 * room + floor_room
        ev.required = 20.9 * x / room
        return ev
    return None


# Roskam, Airplane Design Part I, ch. 3 (acd-core methods/roskam.rs).
ROSKAM_TOG = (4.9, 0.009)  # Eq. (3.4): s_TOG = 4.9 TOP23 + 0.009 TOP23^2
ROSKAM_TO_OVER_TOG = 1.66  # Eq. (3.5)
ROSKAM_TOFL_PER_TOP25 = 37.5  # Eq. (3.8)
ROSKAM_LANDING_K_FAR23 = 0.5136  # Eq. (3.14), ft and kt
ROSKAM_LANDING_K_FAR25 = 0.3 * 1.3 * 1.3  # Eq. (3.16) with V_A = 1.3 V_sL
_MS_PER_KT = 0.514_444_4


def _roskam(c: dict, aero: dict, prop: dict, ws) -> ConstraintEval | None:
    t = c["type"]
    if t == "landing_roll":
        # FAR 23 (props, Eq. 3.14) or FAR 25 (jets, Eq. 3.16): stall speed from the distance, then Eq. (3.1).
        if c["distance"] <= 0.0:
            return ConstraintEval("max_ws", float("nan"), impossible=True)
        k = ROSKAM_LANDING_K_FAR23 if is_propeller(prop) else ROSKAM_LANDING_K_FAR25
        vs = np.sqrt(c["distance"] * _FT / k) * _MS_PER_KT
        rho = _atm(c, c["altitude"]).density
        return ConstraintEval("max_ws", 0.5 * rho * vs**2 * aero["cl_max_landing"] / c["beta"])
    if t == "takeoff_roll":
        sigma = _atm(c, c["altitude"]).sigma
        s_ft = c["distance"] * _FT
        ws_psf = c["beta"] * ws * _PSF_PER_PA
        if is_propeller(prop):
            # Eqs. (3.4)/(3.6) solved for TOP23, then Eq. (3.2) for P/W.
            k = ROSKAM_TO_OVER_TOG if c.get("obstacle_height") is not None else 1.0
            a, b = ROSKAM_TOG[0] * k, ROSKAM_TOG[1] * k
            top = (-a + np.sqrt(a * a + 4.0 * b * s_ft)) / (2.0 * b)
            if _re(top) <= 0.0:
                return ConstraintEval("loading", float("nan"), impossible=True)
            return ConstraintEval("loading", ws_psf / (top * sigma * aero["cl_max_takeoff"]) * _WPN_PER_HP_LB)
        top25 = s_ft / ROSKAM_TOFL_PER_TOP25
        if _re(top25) <= 0.0:
            return ConstraintEval("loading", float("nan"), impossible=True)
        return ConstraintEval("loading", ws_psf / (top25 * sigma * aero["cl_max_takeoff"]))
    return None


# ---------------------------------------------------------------------------------------
# Layouts (acd-core layout.rs)


def surrogate_polar(sg: dict, g: dict):
    """cd0 and k1 from the CFD response surface (``acd_core::aero_cfd::Surrogate::eval``), complex-step safe."""
    u = [2.0 * (g[v] - lo) / (hi - lo) - 1.0 for v, lo, hi in zip(sg["vars"], sg["lo"], sg["hi"])]
    n = len(u)
    t = [1.0, *u, *[x * x for x in u]]
    for i in range(n):
        for j in range(i + 1, n):
            t.append(u[i] * u[j])
    return sum(c * x for c, x in zip(sg["cd0_coeffs"], t)), sum(c * x for c, x in zip(sg["k1_coeffs"], t))


_FLAP_DELTA_OPT = {"none": 1.0, "plain": 60.0, "split": 60.0, "slotted": 40.0, "fowler": 40.0, "double_slotted": 50.0, "triple_slotted": 50.0}
_FLAP_F = {"plain": 0.0144, "split": 0.0144}


def high_lift_buildup(h: dict, cl_max_clean_aero: float) -> dict:
    """``acd_core::high_lift::HighLift::buildup`` (Raymer Eqs. 12.15, 12.21, 12.61 with Table 12.2)."""
    ce = h["extended_chord_ratio"]
    cos_c4 = np.cos(h["sweep_deg"] * (np.pi / 180.0))
    hinge = h["hinge_sweep_deg"] if h["hinge_sweep_deg"] is not None else h["sweep_deg"]
    cos_hl = np.cos(hinge * (np.pi / 180.0))
    clean = cl_max_clean_aero if h["cl_max_section"] is None else 0.9 * h["cl_max_section"] * cos_c4
    sf = h["flapped_area_fraction"] if h["flapped_area_fraction"] is not None else h["flap_span_fraction"]
    ft = h["flap_type"]
    dcl = {"none": 0.0, "plain": 0.9, "split": 0.9, "slotted": 1.3, "fowler": 1.3 * ce, "double_slotted": 1.6 * ce, "triple_slotted": 1.9 * ce}[ft]
    full = 0.9 * dcl * sf * cos_hl

    def at(delta):
        if delta <= 0.0:
            return 0.0
        return full * min(max(delta / _FLAP_DELTA_OPT[ft], 0.0), 1.0) ** 0.5

    def cd0(delta):
        if ft == "none":
            return 0.0
        return _FLAP_F.get(ft, 0.0074) * h["flap_chord_ratio"] * sf * max(delta - 10.0, 0.0)

    sle = h["le_span_fraction"] if h["le_span_fraction"] is not None else sf
    le_dcl = {"none": 0.0, "fixed_slot": 0.2, "le_flap": 0.3, "kruger": 0.3, "slat": 0.4 * ce}[h["le_device"]]
    le = 0.9 * le_dcl * sle * cos_hl
    dt, dl = at(h["deflection_takeoff_deg"]), at(h["deflection_landing_deg"])
    return {
        "cl_max_clean": clean,
        "cl_max_takeoff": clean + dt + le,
        "cl_max_landing": clean + dl + le,
        "flap_cd0_takeoff": cd0(h["deflection_takeoff_deg"]),
        "flap_cd0_landing": cd0(h["deflection_landing_deg"]),
    }


def effective_aero(p: dict) -> dict:
    """``ResolvedLayout::apply_aero``: the user's polar with the layout deltas applied."""
    a, d = p["aero"], p["layout"]
    cd0, k1 = a["cd0"], a["k1"]
    if p.get("aero_buildup"):
        from . import aero_buildup as ab

        b = p["aero_buildup"]
        if p.get("geometry"):
            b = ab.with_geometry(b, p["geometry"])
        cd0 = ab.parasite(b, 1.0, b["mach"], b["altitude"])["cd0"]
        k1 = ab.k1(b["aspect_ratio"], b["le_sweep_deg"])
    if p.get("aero_cfd"):  # the CFD polar wins over the buildup and aero.cd0/k1
        cd0, k1 = p["aero_cfd"]["cd0"], p["aero_cfd"]["k1"]
    cfd = p.get("aero_cfd")
    cfd_sg = cfd["surrogate"] if cfd and cfd.get("surrogate") and p.get("geometry") else None
    if cfd_sg:  # geometry moves: the CFD response surface gives cd0 and k1 directly
        cd0, k1 = surrogate_polar(cfd_sg, p["geometry"])
    a = dict(a)
    hl = p.get("high_lift")
    if hl and hl["from_high_lift"]:  # [high_lift] replaces the typed-in CLmax values and adds the flap drag
        b = high_lift_buildup(hl, a["cl_max_clean"])
        a["cl_max_clean"], a["cl_max_takeoff"], a["cl_max_landing"] = b["cl_max_clean"], b["cl_max_takeoff"], b["cl_max_landing"]
        a["delta_cd0_takeoff"] = a["delta_cd0_takeoff"] + b["flap_cd0_takeoff"]
    out = {
        "cd0": cd0 * d["cd0_factor"] + d["delta_cd0"],
        "k1": k1 * d["k1_factor"],
        "k2": a["k2"],
        "cl_max_clean": a["cl_max_clean"] * d["cl_max_clean_factor"],
        "cl_max_takeoff": a["cl_max_takeoff"] * d["cl_max_takeoff_factor"],
        "cl_max_landing": a["cl_max_landing"] * d["cl_max_landing_factor"],
        "delta_cd0_takeoff": a["delta_cd0_takeoff"],
    }
    g = p.get("geometry")
    if g:
        s = geometry_scales(g)
        # with a buildup the geometry already enters cd0 and k1 through its components; with a CFD
        # polar the analytic scaling applies unless a CFD response surface replaced it above
        if not cfd_sg and (not p.get("aero_buildup") or p.get("aero_cfd")):
            out["cd0"] = out["cd0"] * s["cd0"]
            out["k1"] = out["k1"] * s["k1"]
        for k in ("cl_max_clean", "cl_max_takeoff", "cl_max_landing"):
            out[k] = out[k] * s["cl_max"]
        # the Euler CFD already contains wave drag, so the response surface replaces the wave term
        out["wave"] = {"kappa": g["kappa"], "tc": g["thickness"], "cos": s["cos"]} if g["wave_drag"] and not cfd_sg else None
    if p.get("plugin"):
        from . import plugins

        out = plugins.run_aero(p, out)
    return out


OSWALD_E_FLOOR = 0.7  # Raymer 6th ed. p. 444: e "is typically between 0.7 and 0.85"


def oswald_efficiency(ar, sweep_deg):
    """Raymer 6th ed. Eqs. (12.48) and (12.49), p. 444: empirical Oswald efficiency.

    Straight wing: ``1.78 (1 - 0.045 A^0.68) - 0.64``; swept (LE sweep >= 30 deg):
    ``4.61 (1 - 0.045 A^0.68) cos(LE)^0.15 - 3.1``; linear interpolation in sweep between 0 and 30.
    The single ``sweep`` input is used as the leading-edge sweep. Valid for "normal" AR (not sailplanes); a result below 0.7 (the low end of Raymer's typical band, e.g. 0.41 at A=10, 35 deg) is replaced by 0.7, as in the Rust engine.
    """
    lam = sweep_deg if _re(sweep_deg) >= 0.0 else -sweep_deg
    x = 1.0 - 0.045 * ar**0.68
    e_straight = 1.78 * x - 0.64
    e_swept = 4.61 * x * np.cos(lam * (np.pi / 180.0)) ** 0.15 - 3.1
    if _re(lam) >= 30.0:
        e = e_swept
    else:
        t = lam / 30.0
        e = (1.0 - t) * e_straight + t * e_swept
    return e if _re(e) >= OSWALD_E_FLOOR else OSWALD_E_FLOOR * (e * 0.0 + 1.0)


def geometry_scales(g: dict) -> dict:
    """Scale factors relative to the reference planform.

    Verified against the library (chapter, equation, page):

    * ``K1 = 1/(pi A e)`` with Raymer's empirical Oswald ``e(A, sweep)``: Raymer 6th ed. Eqs. (12.47)-(12.49), p. 444.
    * Wing CD0: the wing's share scales with Raymer's wing form factor
      ``[1 + 0.6/(x/c)m (t/c) + 100 (t/c)^4] [1.34 M^0.18 cos(sweep)^0.28]``, Eq. (12.30), pp. 422-423
      (the Mach term cancels against the reference at the same Mach).
    * CLmax scales with ``cos(sweep)``: Raymer Eq. (12.15), p. 405 (quarter-chord sweep, moderate sweep).
    * Wing mass: Raymer's statistical wing weights, Eq. (15.1) fighter p. 572 (``A^0.785 (t/c)^-0.4 / cos(sweep)``)
      and Eq. (15.25) transport p. 574 (``A^0.5 (t/c)^-0.4 / cos(sweep)``); set ``ar_exponent`` to match the class.
    """
    cs = np.cos(g["sweep"] * (np.pi / 180.0))
    cs0 = np.cos(g["ref_sweep"] * (np.pi / 180.0))
    tc, tc0 = g["thickness"], g["ref_thickness"]
    xcm = g["xcm"]

    def ff(t, c):
        return (1.0 + 0.6 / xcm * t + 100.0 * t**4) * c**0.28

    sh = g["wing_cd0_share"]
    ar, ar0 = g["aspect_ratio"], g["ref_aspect_ratio"]
    return {
        "cos": cs,
        "k1": ar0 * oswald_efficiency(ar0, g["ref_sweep"]) / (ar * oswald_efficiency(ar, g["sweep"])),
        "cd0": (1.0 - sh) + sh * ff(tc, cs) / ff(tc0, cs0),
        "cl_max": cs / cs0,
        "wing_mass": (ar / ar0) ** g["ar_exponent"] * (tc / tc0) ** -0.4 * cs0 / cs,
    }


def wing_mass_factor(p: dict):
    f = p["layout"]["wing_mass_factor"]
    g = p.get("geometry")
    return f * geometry_scales(g)["wing_mass"] if g else f


_RHO_SL = None


def sea_level_density() -> float:
    """``isa(0).density`` exactly as the Rust engine computes it (not the rounded 1.225)."""
    global _RHO_SL
    if _RHO_SL is None:
        _RHO_SL = float(isa(0.0).density)
    return _RHO_SL


def hover_power_loading(disk_loading, figure_of_merit, margin, rho):
    """Actuator-disk momentum theory: ``P/W = margin sqrt(DL/(2 rho)) / FM`` (W/N)."""
    return margin * np.sqrt(disk_loading / (2.0 * rho)) / figure_of_merit


def hover_floor(layout: dict, prop: dict):
    """Installed T/W (or P/W) floor for hover: tiltrotor and vectored thrust."""
    if layout["lift_system"] == "tiltrotor" and is_propeller(prop):
        return hover_power_loading(layout["disk_loading"], layout["figure_of_merit"], layout["hover_margin"], sea_level_density())
    return layout["hover_margin"]


def lift_system_fraction(layout: dict):
    f = layout["lift_system_fraction"]
    if f is not None:
        return f
    # Lift + cruise: lift-unit mass from hover power over installed W/kg, plus 0.03 for booms.
    pw = hover_power_loading(layout["disk_loading"], layout["figure_of_merit"], layout["hover_margin"], sea_level_density())
    return pw * G0 / layout["lift_power_specific"] + 0.03


# ---------------------------------------------------------------------------------------
# Mission and sizing


def _raymer_climb(m):
    """Raymer Eqs. 6.9 (subsonic) and 6.10 (supersonic) climb/accelerate weight fraction."""
    if np.real(m) < 1.0:
        return 1.0065 - 0.0325 * m
    return 0.991 - 0.007 * m - 0.01 * m * m


# Propeller loiter flies at 0.866 (L/D)max: Raymer 6th ed. p. 41.
PROP_LOITER_LD_FACTOR = 0.866


def fuel_fraction(p: dict, ws) -> dict:
    aero = effective_aero(p)
    beta = 1.0
    segs = []
    for s in p["mission"]:
        ld = None
        if s["type"] == "plugin":
            from . import plugins

            frac, ld = plugins.run_segment(p, s, aero, ws, beta)
        elif s["type"] == "fixed":
            frac = s["fraction"]
        elif s["type"] == "cruise":
            a = isa(s["altitude"])
            if s.get("mach") is not None:
                v = s["mach"] * a.sound_speed
            else:
                v = s["speed"]
            q = 0.5 * a.density * v * v
            cl = beta * ws / q
            cd = aero["cd0"] + aero["k1"] * cl * cl + aero["k2"] * cl
            if aero.get("wave") is not None:
                cd = cd + wave_drag(aero, v / a.sound_speed, cl)
            ld = cl / cd
            frac = np.exp(-s["range"] * s["sfc"] / (v * ld))
        elif s["type"] == "climb":
            frac = _raymer_climb(s["mach"])
        elif s["type"] in ("combat", "hover"):
            frac = np.exp(-s["sfc"] * s["thrust_ratio"] * s["duration"])
        else:
            # Best L/D of CD = CD0 + K1 CL^2 + K2 CL: 1 / (2 sqrt(CD0 K1) + K2), like the Rust engine.
            ld = 1.0 / np.maximum(2.0 * np.sqrt(aero["cd0"] * aero["k1"]) + aero["k2"], 1e-3)
            if s.get("propeller"):
                ld = ld * PROP_LOITER_LD_FACTOR
            frac = np.exp(-s["endurance"] * s["sfc"] / ld)
        beta = beta * frac
        segs.append({"name": s["name"], "fraction": frac, "l_over_d": ld})
    return {
        "segments": segs,
        "end_fraction": beta,
        "fuel_fraction": p["masses"]["fuel_reserve_factor"] * (1.0 - beta),
    }


DENOM_MIN = 0.02
KG_TO_LB = 2.204_622_621_848_776


def empty_fraction(model: dict, w0, p: dict | None = None):
    """Statistical ``We/W0`` at takeoff mass ``w0`` (kg) and its derivative d/dW0."""
    if model["kind"] == "plugin":
        from . import plugins

        return plugins.empty_fraction(p, model, w0)
    if model["kind"] == "raymer":
        k = (1.04 if model["variable_sweep"] else 1.0) * (0.95 if model["composite"] else 1.0)
        f = model["a"] * w0 ** model["c"] * k
        return f, model["c"] * f / w0
    # Roskam Eq. (2.16): WE = 10^((log10 WTO - A)/B) in lb.
    w_lb = w0 * KG_TO_LB
    we = 10.0 ** ((np.log10(w_lb) - model["a"]) / model["b"]) / KG_TO_LB
    f = we / w0
    return f, f * (1.0 / model["b"] - 1.0) / w0


def transport_parts(g: dict, w0, ws, loading, payload) -> dict:
    """Torenbeek jet transport buildup groups in kg, mirroring ``TransportGeometry::parts`` (complex-step safe)."""
    length, d = g["fuselage_length_m"], g["fuselage_diameter_m"]
    items = g["operator_items_n_per_seat"]
    if items is None:
        items = 350.0 if d < 4.5 else 500.0
    n_ult = 3.75
    w_mto = w0 * G0
    s_w = w_mto / ws
    b_w = np.sqrt(g["aspect_ratio"] * s_w)
    eta = 0.36 * np.sqrt(1.0 + g["taper"])
    cos_sweep = np.cos(g["sweep_deg"] * (np.pi / 180.0))
    # Eq. 8.1: k sqrt(W_MZF) + secondary structure.
    k = 0.0013 * n_ult * np.sqrt(w_mto) * (eta * b_w / 100.0) * (b_w * b_w / s_w) / (g["thickness_ratio"] * cos_sweep**2)
    secondary = 210.0 * s_w
    fuselage = 60.0 * d**2 * (length + 1.5) + 160.0 * np.sqrt(n_ult) * d * length  # Eq. 8.3
    gear = 0.039 * (1.0 + length / 1100.0) * w_mto  # Eq. 8.7
    power_plant = 0.25 * (loading * w_mto) + g["engines"] * 8000.0  # Eq. 8.8
    systems = 270.0 * length * d + 150.0 * length  # Eq. 8.9
    furnishings = 12.0 * length * d * (3.0 * d + 0.5 * g["decks"] + 1.0) + 3500.0  # Eq. 8.10
    rest = systems + furnishings + g["seats"] * items
    r_h, r_v = 0.10, 0.07  # Eq. 8.5
    fixed = (1.0 + r_h) * secondary + (1.0 + r_v) * fuselage + gear + power_plant + rest
    b = (1.0 + r_h) * k
    root = 0.5 * (b + np.sqrt(b * b + 4.0 * (fixed + payload * G0)))
    wing = k * root + secondary
    return {
        "wing": wing / G0,
        "other_structure": (r_h * wing + (1.0 + r_v) * fuselage + gear) / G0,
        "power_plant": power_plant / G0,
        "systems_and_equipment": rest / G0,
    }


def _bracketed_root(short, lo):
    """Smallest ``w`` with ``short(w) = 0``, scanning up from ``lo`` (regula falsi, Illinois); None if none."""
    f_lo = short(lo)
    while lo < 1.0e7:
        hi = lo * 1.3
        f_hi = short(hi)
        if f_hi >= 0.0:
            break
        lo, f_lo = hi, f_hi
    else:
        return None
    x = hi
    for _ in range(60):
        x = (lo * f_hi - hi * f_lo) / (f_hi - f_lo)
        fx = short(x)
        if abs(fx) < 1e-12 or hi - lo < 1e-9 * hi:
            break
        if fx < 0.0:
            lo, f_lo, f_hi = x, fx, 0.5 * f_hi
        else:
            hi, f_hi, f_lo = x, fx, 0.5 * f_lo
    return x


def size(p: dict, ws, loading, fuel_frac=None) -> dict:
    """Weight closure, mirroring ``acd_core::sizing::size_with`` (``ok`` False where it returns None).

    Statistical models close ``W0 = payload / (base - We/W0(W0))``. The Rust engine's damped
    fixed-point iteration is reproduced for the real part (same answer, same failure cases),
    then Newton steps on the residual polish the root, which also carries complex-step
    perturbations exactly, so derivatives are exact through the implicit closure.
    """
    m, lay, model = p["masses"], p["layout"], p["weight_model"]
    if fuel_frac is None:
        fuel_frac = fuel_fraction(p, ws)["fuel_fraction"]
    lift_frac = lift_system_fraction(lay)
    payload = m["payload"]
    # Technology factors scale wing, engine and fixed fractions; the growth margin g multiplies every
    # empty-weight term by (1 + g), as in acd_core::sizing::size_core.
    tech = p.get("technology") or {"structure_factor": 1.0, "propulsion_factor": 1.0, "systems_factor": 1.0, "growth_margin": 0.0}
    gm = 1.0 + tech["growth_margin"]
    ok = True
    sz = p.get("structures_sizing")
    if sz is not None:  # the design vector's wing geometry drives the box (no-op without [mdo.geometry])
        from . import structures as _st

        sz = _st.with_geometry(sz, p.get("geometry"))
    if model["kind"] == "simple" and sz is None:
        wing_frac = m["wing_mass_per_area"] * wing_mass_factor(p) * tech["structure_factor"] * G0 / ws
        engine_frac = loading / m["engine_specific"] * tech["propulsion_factor"]
        fixed_frac = m["fixed_fraction"] * lay["fixed_fraction_factor"] * tech["systems_factor"]
        denom = 1.0 - fuel_frac - gm * (fixed_frac + wing_frac + engine_frac + lift_frac)
        ok = _re(denom) > DENOM_MIN
        w0 = payload / denom
    else:
        simple = model["kind"] == "simple"
        plain_wing = m["wing_mass_per_area"] * wing_mass_factor(p) * tech["structure_factor"] * G0 / ws
        simple_fixed = m["fixed_fraction"] * lay["fixed_fraction_factor"] * tech["systems_factor"]
        if simple:
            wing_frac = plain_wing
            engine_frac = loading / m["engine_specific"] * tech["propulsion_factor"]
            base = 1.0 - fuel_frac - gm * (simple_fixed + wing_frac + engine_frac + lift_frac)
        else:
            r_ws, r_l = model.get("reference_wing_loading"), model.get("reference_loading")
            wing_frac = 0.0 * ws if r_ws is None else m["wing_mass_per_area"] * wing_mass_factor(p) * tech["structure_factor"] * G0 * (1.0 / ws - 1.0 / r_ws)
            engine_frac = 0.0 * loading if r_l is None else (loading - r_l) / m["engine_specific"] * tech["propulsion_factor"]
            base = 1.0 - fuel_frac - gm * (lift_frac + wing_frac + engine_frac)
        ewf = lay["empty_weight_factor"] * gm
        aero_s = effective_aero(p) if sz is not None else None
        cl_max = None if sz is None else aero_s["cl_max_clean"]

        def st_delta(w, ws_, cl_, pw, sf):
            """Structures empty-mass change at takeoff mass ``w`` (kg), see ``structures.delta_mass``."""
            from . import structures as st

            return st.delta_mass(sz, w, ws_, cl_, pw, sf)

        transport = model["kind"] == "torenbeek_transport"

        def built(w, g, ws_, loading_, payload_):
            """(We/W0, wing kg, power plant kg) of the buildup with the component technology factors."""
            part = transport_parts(g, w, ws_, loading_, payload_)
            wing = part["wing"] * wing_mass_factor(p) * tech["structure_factor"]
            engine = part["power_plant"] * tech["propulsion_factor"]
            empty = wing + engine + part["other_structure"] * tech["structure_factor"] + part["systems_and_equipment"] * tech["systems_factor"]
            return empty / w, wing, engine

        def stat(w):
            if simple:
                return 0.0 * w, 0.0 * w
            if transport:
                h = 1e-6 * abs(_re(w))
                f = built(w, model, ws, loading, payload)[0]
                df = (built(w + h, model, ws, loading, payload)[0] - built(w - h, model, ws, loading, payload)[0]) / (2.0 * h)
                return f * ewf, df * ewf
            f, df = empty_fraction(model, w, p)
            return f * ewf, df * ewf

        def frac(w):
            f, df = stat(w)
            if sz is not None:
                f = f + gm * st_delta(w, ws, cl_max, plain_wing, tech["structure_factor"])[2] / w
            return f, df

        # Rust iteration, real arithmetic.
        b_r = _re(base)
        pay_r = _re(payload)
        model_r = {k: (_re(v) if isinstance(v, (complex, np.complexfloating)) else v) for k, v in model.items()}
        ewf_r = _re(ewf)
        ws_r, cl_r, pw_r, gm_r = _re(ws), None if sz is None else _re(cl_max), _re(plain_wing), _re(gm)

        load_r = _re(loading)

        def frac_r(w):
            if transport:
                f = built(w, model_r, ws_r, load_r, pay_r)[0].real * ewf_r
            else:
                f = 0.0 if simple else empty_fraction(model_r, w, p)[0] * ewf_r
            if sz is not None:
                f = f + gm_r * st_delta(w, ws_r, cl_r, pw_r, tech["structure_factor"])[2] / w
            return f

        if not b_r > DENOM_MIN:
            ok = False
            w = pay_r / max(b_r, 1e-3)
        elif transport:
            root = _bracketed_root(lambda x: b_r - frac_r(x) - pay_r / x, pay_r / b_r)
            ok = root is not None
            w = pay_r / b_r if root is None else root
        else:
            w = pay_r / b_r
            for i in range(200):
                dn = b_r - frac_r(w)
                if not dn > DENOM_MIN:
                    ok = False
                    break
                nxt = pay_r / dn
                if not np.isfinite(nxt) or nxt > 1.0e9:
                    ok = False
                    break
                mixed = nxt if i < 3 else 0.5 * (w + nxt)
                done = abs(nxt - w) < 1e-9 * w
                w = mixed
                if done:
                    break
            if ok:
                dn = b_r - frac_r(w)
                ok = dn > DENOM_MIN
        # Newton on R(W) = W (base - f(W)) - payload, in the input's number type. The structures
        # term has no analytic derivative; its slope (real part, central difference) only sets the
        # step, so the complex perturbation still converges to the exact root.
        w0 = w + 0.0 * base
        h = 1.0e-6
        for _ in range(4):
            f, df = frac(w0)
            r = w0 * (base - f) - payload
            dr = base - f - w0 * df
            if sz is not None and ok:
                wr = _re(w0)
                sf = tech["structure_factor"]
                g_hi = gm_r * st_delta(wr * (1 + h), ws_r, cl_r, pw_r, sf)[2]
                g_lo = gm_r * st_delta(wr * (1 - h), ws_r, cl_r, pw_r, sf)[2]
                g_mid = gm_r * st_delta(wr, ws_r, cl_r, pw_r, sf)[2]
                # frac() carries G/W (G = gm delta) without its slope: add d(G/W)/dW * W = G' - G/W.
                dr = dr - ((g_hi - g_lo) / (2.0 * h * wr) - g_mid / wr)
            w0 = w0 - r / dr
        if sz is None:
            fixed_frac, _ = frac(w0)
            denom = base - fixed_frac
            fixed_frac = fixed_frac / gm
            if transport:  # report the buildup's wing and power plant; the rest is "other empty"
                _, wing_kg, engine_kg = built(w0, model, ws, loading, payload)
                wing_frac, engine_frac = wing_kg / w0, engine_kg / w0
                fixed_frac = fixed_frac - wing_frac - engine_frac
        else:
            f, _ = frac(w0)
            denom = base - f
            bx, sh, _d = st_delta(w0, ws, cl_max, plain_wing, tech["structure_factor"])
            fr = sz["fuselage_statistical_fraction"] if sz["fuselage_length_m"] is not None else 0.0
            if simple:
                wing_frac = bx / w0
                fixed_frac = simple_fixed + sh / w0 - fr
            else:
                total = f / gm + wing_frac + engine_frac
                wf, ef = bx / w0, loading / m["engine_specific"] * tech["propulsion_factor"]
                if _re(wf + ef) > 0.9 * _re(total):
                    k = 0.9 * total / (wf + ef)
                    wf, ef = wf * k, ef * k
                wing_frac, engine_frac = wf, ef
                fixed_frac = total - wf - ef
    out = {
        "ok": bool(ok),
        "denominator": denom,
        "w0": w0,
        "payload": payload + 0.0 * w0,
        "fuel": w0 * fuel_frac,
        "wing": w0 * wing_frac,
        "engine": w0 * engine_frac,
        "fixed": w0 * fixed_frac,
        "lift_system": w0 * lift_frac,
    }
    out["growth"] = tech["growth_margin"] * (out["wing"] + out["engine"] + out["fixed"] + out["lift_system"])
    out["empty"] = out["wing"] + out["engine"] + out["fixed"] + out["lift_system"] + out["growth"]
    out["wing_area"] = w0 * G0 / ws
    out["installed"] = loading * w0 * G0
    out["cost"] = program_cost(p, w0, out["empty"], out["installed"], _max_mach(p))["unit"] if "propulsion" in p else 0.0 * w0
    return out


# ---------------------------------------------------------------------------------------
# Cost (Raymer, Aircraft Design: A Conceptual Approach, 6th ed., ch. 18, modified DAPCA IV, eqs. 18.1-18.9)

COST_DEFAULTS = {
    "quantity": 200.0,  # Q: production run (lesser of run or five years)
    "flight_test_aircraft": 4.0,  # FTA, typically 2-6
    "engines": 1.0,  # engines per aircraft
    "max_speed_kt": None,  # V; None takes the fastest constraint speed
    "cargo": False,  # QC hours 0.076 (cargo) or 0.133 of manufacturing hours
    "material_factor": 1.0,  # hours multiplier: aluminium 1, graphite 1.1-1.8, titanium 1.1-1.8, steel 1.5-2
    "modern_factor": 1.0,  # Raymer suggests 1.2 for modern (stealth/composite) designs
    "wrap_rates": {"engineering": 115.0, "tooling": 118.0, "quality": 108.0, "manufacturing": 98.0},  # USD/h, 2012
    "engine_unit_cost": None,  # USD per engine; None uses Raymer's turbojet CER (jets) or 150 USD/kW (propeller, an assumption)
    "turbine_inlet_k": 1600.0,
    "avionics_cost": 0.0,  # USD per aircraft (Raymer: 4000-8000 USD/lb)
    "escalation": 1.0,  # 2012 USD to the year wanted
}
COST_KEYS = set(COST_DEFAULTS)
_LB, _LBF, _KT = 2.20462262, 4.4482216, 1.0 / 0.514444


def _max_mach(p: dict) -> float:
    ms = [c["mach"] for c in p.get("constraints", []) if c.get("mach") is not None and c.get("enabled", True) is not False]
    return float(max(ms)) if ms else 0.9


def _max_speed_ms(p: dict) -> float:
    best = 0.0
    for c in p.get("constraints", []):
        if c.get("enabled", True) is False:
            continue
        a = isa(c.get("altitude", 0.0) or 0.0).sound_speed
        v = c["mach"] * a if c.get("mach") is not None else c.get("speed")
        if v is not None and float(_re(v)) > best:
            best = float(_re(v))
    return best or 150.0


def program_cost(p: dict, w0, empty, installed, max_mach=None) -> dict:
    """RDT&E plus flyaway cost of the whole run, and per aircraft (USD, 2012 unless escalated).

    Raymer 6th ed. Eqs. 18.3 to 18.9, pp. 696-697; engine CER Eq. 18.8 (fps form, coefficient 3112, checked on the page image).
    """
    k = {**COST_DEFAULTS, **(p.get("cost") or {})}
    rates = {**COST_DEFAULTS["wrap_rates"], **k["wrap_rates"]}
    we = empty * _LB
    v = k["max_speed_kt"] if k["max_speed_kt"] is not None else _max_speed_ms(p) * _KT
    if _re(we) <= 0.0 or _re(v) <= 0.0:  # failed weight closure in a trial step: no meaningful cost
        return {"program": 0.0 * we, "unit": 0.0 * we, "hours": {}, "engine_unit": 0.0}
    q, fta, ne = k["quantity"], k["flight_test_aircraft"], k["engines"]
    hm = 7.37 * we**0.82 * v**0.484 * q**0.641
    hours = {
        "engineering": 4.86 * we**0.777 * v**0.894 * q**0.163,
        "tooling": 5.99 * we**0.777 * v**0.696 * q**0.263,
        "manufacturing": hm,
        "quality": (0.076 if k["cargo"] else 0.133) * hm,
    }
    labour = sum(k["material_factor"] * k["modern_factor"] * hours[n] * rates[n] for n in hours)
    dev_support = 91.3 * we**0.630 * v**1.3
    flt_test = 2498.0 * we**0.325 * v**0.822 * fta**1.21
    materials = 22.1 * we**0.921 * v**0.621 * q**0.799
    if k["engine_unit_cost"] is not None:
        eng = k["engine_unit_cost"]
    elif is_propeller(p["propulsion"]):
        eng = 150.0 * installed / ne / 1000.0
    else:
        t_lbf = installed / ne / _LBF
        m = max_mach if max_mach is not None else 0.9
        eng = 3112.0 * (0.043 * t_lbf + 243.25 * m + 0.969 * k["turbine_inlet_k"] * 1.8 - 2228.0)
    total = labour + dev_support + flt_test + materials + (eng + k["avionics_cost"]) * ne * q
    total = total * k["escalation"]
    return {"program": total, "unit": total / q, "hours": hours, "engine_unit": eng}


def objective_value(sized: dict, name: str):
    return {
        "takeoff_weight": sized["w0"],
        "empty_weight": sized["empty"],
        "fuel_weight": sized["fuel"],
        "wing_area": sized["wing_area"],
        "installed": sized["installed"],
        "cost": sized["cost"],
    }[name]


# ---------------------------------------------------------------------------------------
# Rust-equivalent envelope (used for starting points and parity checks)


def envelope(p: dict, ws: float) -> tuple[float | None, str | None, list]:
    """Required loading at ``ws`` (None if any constraint is impossible), its driver, per-constraint list.

    Mirrors ``methods::boundary`` followed by ``ResolvedLayout::apply_floor``: the hover floor
    is reported last and only where the other constraints are feasible.
    """
    aero = effective_aero(p)
    req = 0.0
    driver = None
    per = []
    floors = []
    for c in p.get("constraints", []):
        if c["type"] == "hover_floor":
            floors.append(c)
            continue
        ev = evaluate(c, aero, p["propulsion"], ws, p["method"], p["layout"])
        if ev.kind == "max_ws" and not ev.impossible:
            continue
        if ev.impossible:
            per.append((c["name"], None))
            req = None
            continue
        per.append((c["name"], float(ev.required)))
        if req is not None and ev.required > req:
            req, driver = float(ev.required), c["name"]
    for c in floors:
        fl = float(hover_floor(p["layout"], p["propulsion"]))
        per.append((c["name"], None if req is None else fl))
        if req is not None and fl > req:
            req, driver = fl, c["name"]
    return req, driver, per


def carrier_ws_limits(c: dict, cl_max_takeoff, cl_max_landing) -> list[tuple[str, object]]:
    """Carrier checks that depend only on W/S, as ``(name, largest W/S in N/m2)``.

    Mirrors ``acd_core::carrier::ws_limits``. ``c`` holds the carrier inputs in SI (see
    ``project.normalise_check_constraints``). The values are the exact inverses of the report
    checks of the same names (Raymer Eq. 5.10 and Sec. 5.3 / 11.4), so they stay complex-step safe.
    """
    rho, wod = c["air_density_kg_m3"], c["wod"]
    out = []
    if c["catapult_end_speed"] is not None:
        va = c["catapult_end_speed"] + wod + c["thrust_speed_gain"]
        out.append(("Wing loading over Eq. 5.10 limit", 0.5 * rho * va * va * cl_max_takeoff / c["launch_speed_margin"] ** 2))

    def at_approach(v):  # W/S whose approach speed (margin x landing stall speed) equals v
        return 0.5 * rho * cl_max_landing / c["landing_mass_fraction"] * (v / c["approach_margin"]) ** 2

    sin_g = float(np.sin(np.radians(c["glideslope_deg"])))
    if sin_g > 0.0:
        out.append(("Approach sink rate", at_approach(c["sink_rate_capability"] / sin_g)))
    if c["arresting_limit_mass"] and c["arresting_limit_speed"] is not None and c["arresting_limit_speed"] + wod > 0.0:
        out.append(("Engaging speed over arresting gear limit", at_approach(c["arresting_limit_speed"] + wod)))
    return out


def solar_ws_limits(sol: dict, cl_max_clean) -> list[tuple[str, object]]:
    """Solar checks that are W/S ceilings: ``(name, largest W/S in N/m2)``. Mirrors ``acd_core::solar::ws_limits``.

    ``CL = (W/S) / q <= 0.9 CLmax_clean`` at the cruise altitude and speed, when the mass and wing area of
    ``[solar]`` are the sized ones (neither overridden).
    """
    if sol["mass_given"] or sol["area_given"] or not sol["speed"] > 0.0:
        return []
    q = 0.5 * isa(sol["altitude"]).density * sol["speed"] ** 2
    return [("Cruise CL over 0.9 CLmax", 0.9 * cl_max_clean * q)]


def check_ws_limits(p: dict, aero: dict) -> list[tuple[str, object]]:
    """Selected W/S-ceiling design checks (``[mdo.check_constraints]``) as ``(row label, largest W/S)``.

    Carrier checks first, then solar, as the native engine lists them; labels carry the section.
    """
    cc = p.get("check_constraints")
    if not cc:
        return []
    out = []
    if cc.get("carrier"):
        out += [(f"carrier: {n}", w) for n, w in carrier_ws_limits(cc["carrier"], aero["cl_max_takeoff"], aero["cl_max_landing"]) if n in cc["checks"]]
    if cc.get("solar"):
        out += [(f"solar: {n}", w) for n, w in solar_ws_limits(cc["solar"], aero["cl_max_clean"]) if n in cc["checks"]]
    return out


# Raymer Table 6.4 (horizontal, vertical) tail volume coefficients and the static margin band, as
# ``acd_core::stability::TailClass::{typical_volumes, static_margin_band}``.
_TAIL_VOLUMES = {
    "sailplane": (0.50, 0.02),
    "homebuilt": (0.50, 0.04),
    "ga_single": (0.70, 0.04),
    "ga_twin": (0.80, 0.07),
    "agricultural": (0.50, 0.04),
    "twin_turboprop": (0.90, 0.08),
    "flying_boat": (0.70, 0.06),
    "jet_trainer": (0.70, 0.06),
    "jet_fighter": (0.40, 0.09),
    "military_cargo": (1.00, 0.08),
    "jet_transport": (1.00, 0.09),
}
STABILITY_CHECK_ORDER = ("Static margin at this CG", "Horizontal tail volume coefficient", "Vertical tail volume coefficient")


def static_margin_limits(cls: str) -> tuple[float, float]:
    """``TailClass::static_margin_limits``: the band of the static margin check, lower end at least 0.05."""
    if cls == "jet_fighter":
        lo, hi = -0.15, 0.10
    elif cls in ("jet_transport", "military_cargo", "twin_turboprop"):
        lo, hi = 0.05, 0.15
    else:
        lo, hi = 0.05, 0.25
    return min(max(lo, 0.05), hi), hi


def lift_slope(ar, sweep_deg, mach):
    """``stability::lift_slope``: Raymer Eq. 12.6 with section efficiency 0.95 (per rad)."""
    t = np.tan(sweep_deg * (np.pi / 180.0))
    return 2.0 * np.pi * ar / (2.0 + np.sqrt(4.0 + ar**2 * (1.0 - mach * mach + t * t) / (0.95 * 0.95)))


def _aft_cg_mac(b: dict, empty_kg, payload_kg, fuel_kg, reserve_factor, mac):
    """CG (fraction of MAC) of the most aft load state, as ``balance::analyse`` finds it (``aft_most``).

    States: the bare empty weight, and every payload subset with crew on, fuel at full, 25/50/75 % of the
    usable fuel burned, reserve left and dry tanks (tanks burn in the listed order).
    """
    le = b["mac_le_station"]

    def x_of(it):
        return it["station"] if it["station"] is not None else le + it["mac_frac"] * mac

    def kg_of(it, pool):
        if it["fraction"] is not None:
            return it["fraction"] * pool
        return it["mass"] if it["mass"] is not None else 0.0

    empty = [(kg_of(i, empty_kg), x_of(i)) for i in b["empty"]]
    crew = [(kg_of(i, payload_kg), x_of(i)) for i in b["crew"]]
    pay = [(kg_of(i, payload_kg), x_of(i)) for i in b["payload"]]
    tanks = [(kg_of(i, fuel_kg), x_of(i)) for i in b["fuel_tank"]]
    frac = b["landing_fuel_fraction"] if b["landing_fuel_fraction"] > 0.0 else 1.0 - 1.0 / max(reserve_factor, 1.0)
    burnable = fuel_kg * (1.0 - frac)

    def after(burned):
        left, out = burned, []
        for kg, x in tanks:
            take = left if _re(left) < _re(kg) else kg  # left.min(kg).max(0)
            if _re(take) < 0.0:
                take = 0.0 * take
            left = left - take
            out.append((kg - take, x))
        return out

    def cg(parts):
        m = sum(k for k, _ in parts)
        return None if _re(m) <= 0.0 else (sum(k * x for k, x in parts) / m - le) / mac

    states = [cg(empty)]
    np_ = len(pay)
    for mask in range(1 << np_):
        sel = [pay[i] for i in range(np_) if mask >> i & 1]
        for burned in [burnable * f for f in (0.0, 0.25, 0.5, 0.75, 1.0)] + [fuel_kg]:
            states.append(cg(empty + crew + sel + after(burned)))
    states = [v for v in states if v is not None]
    return max(states, key=_re)


def stability_check_margins(p: dict, ws, w0, empty, fuel):
    """Margins of the selected stability checks: ``acd_core::stability::check_margins``.

    Two rows per check (``1 - value / lower`` then ``value / upper - 1``), ``<= 0`` when the report check
    passes. The wing area is ``W0 g / (W/S)``; aspect ratio and quarter-chord sweep follow ``[mdo.geometry]``
    when it moves them. Complex-step safe (the most aft CG is chosen on the real parts).
    """
    cc = p["check_constraints"]
    st, bal = cc["stability"], cc.get("balance")
    geo = p.get("geometry")
    ar = geo["aspect_ratio"] if geo else st["aspect_ratio"]
    sweep = geo["sweep"] if geo else st["sweep_quarter_deg"]
    s = w0 * G0 / ws
    b = np.sqrt(ar * s)
    taper = st["taper"]
    cr = 2.0 * s / (b * (1.0 + taper))
    mac = 2.0 / 3.0 * cr * (1.0 + taper + taper * taper) / (1.0 + taper)
    ch0, cv0 = _TAIL_VOLUMES[st["class"]]
    # Raymer Sec. 6.4 (p. 160): T-tail -5 % on both volumes, H-tail (twin fin) -5 % horizontal.
    tt = st.get("tail_type", "conventional")
    ch0 *= 0.95 if tt in ("t_tail", "twin_fin") else 1.0
    cv0 *= 0.95 if tt == "t_tail" else 1.0
    # Sadraey Eq. 6.28: a T-tail sees the free stream (eta = 1) when the input is left at 0.9.
    eta_t = 1.0 if (tt == "t_tail" and abs(st["tail_efficiency"] - 0.9) < 1e-12) else st["tail_efficiency"]
    ch = st["htail_volume"] if st["htail_volume"] > 0.0 else ch0
    cv = st["vtail_volume"] if st["vtail_volume"] > 0.0 else cv0
    lf = st["fuselage_length_m"] if st["fuselage_length_m"] > 0.0 else 0.75 * b
    df = st["fuselage_diameter_m"] if st["fuselage_diameter_m"] > 0.0 else 0.12 * lf
    arm = st["tail_arm_fuselage_frac"] * lf
    sh = ch * s * mac / arm
    a_w = lift_slope(ar, sweep, st["mach"])
    a_h = lift_slope(st["htail_aspect_ratio"], st["tail_sweep_quarter_deg"], st["mach"])
    deps = 2.0 * a_w / (np.pi * ar)
    tail_term = eta_t * (sh / s) * a_h * (1.0 - deps)
    a_total = a_w + tail_term
    v_fus = 0.6 * np.pi / 4.0 * df * df * lf
    cm_a_fus = 2.0 * 0.9 * v_fus / (s * mac)
    x_np = (a_w * st["wing_ac_mac"] + tail_term * (0.25 + arm / mac) - cm_a_fus) / a_total
    cg = st["cg_mac"]
    if bal is not None:
        bmac = bal["mac"] if bal["mac"] > 0.0 else mac
        cg = _aft_cg_mac(bal, empty, p["masses"]["payload"], fuel, p["masses"]["fuel_reserve_factor"], bmac)
    sm = x_np - cg
    rows = {
        "Static margin at this CG": (sm, static_margin_limits(st["class"])),
        "Horizontal tail volume coefficient": (ch, (0.7 * ch0, 1.3 * ch0)),
        "Vertical tail volume coefficient": (cv, (0.7 * cv0, 1.3 * cv0)),
    }
    out = []
    for n in STABILITY_CHECK_ORDER:
        if n in cc["checks"]:
            v, (lo, hi) = rows[n]
            out += [1.0 - v / lo, v / hi - 1.0]
    return out


def stability_row_labels(p: dict) -> list[str]:
    """Row labels of the selected stability checks, as ``stability::check_row_labels`` (native engine labels)."""
    cc = p.get("check_constraints")
    if not cc or not cc.get("stability"):
        return []
    return [f"stability: {n} ({b} bound)" for n in STABILITY_CHECK_ORDER if n in cc["checks"] for b in ("lower", "upper")]


def wing_loading_cap(p: dict) -> tuple[float, str | None]:
    aero = effective_aero(p)
    best = (float("inf"), None)
    for c in p.get("constraints", []):
        if c["type"] in WS_TYPES:
            ev = evaluate(c, aero, p["propulsion"], 1.0, p["method"], p["layout"])
            if not ev.impossible and float(ev.required) < best[0]:
                best = (float(ev.required), c["name"])
    return best
