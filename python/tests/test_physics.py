"""Physics checks: the same hand calculations the Rust unit tests use, plus complex-step safety."""

from pathlib import Path

import numpy as np
import pytest

from acd_mdo import physics as ph
from acd_mdo.project import normalise_layout

LAYOUT = normalise_layout(None)[0]
SIMPLE = {"kind": "simple"}

AERO = {"cd0": 0.02, "k1": 0.12, "k2": 0.0, "cl_max_clean": 1.4, "cl_max_takeoff": 1.8, "cl_max_landing": 2.2, "delta_cd0_takeoff": 0.01}
HB = {"kind": "high_bypass", "throttle_ratio": 1.07}
LBM = {"kind": "low_bypass_max", "throttle_ratio": 1.0}


def test_isa_sea_level_and_tropopause():
    a = ph.isa(0.0)
    assert a.density == pytest.approx(1.225, abs=1e-3)
    assert a.sound_speed == pytest.approx(340.29, abs=0.05)
    assert ph.isa(11_000.0).pressure == pytest.approx(22_632.0, abs=10)
    assert ph.isa(20_000.0).pressure == pytest.approx(5_474.9, abs=10)
    # Below sea level the troposphere formula continues (clamped at -5 km, like the Rust engine).
    assert ph.isa(-500.0).density > ph.isa(0.0).density
    assert ph.isa(-9_000.0).density == ph.isa(-5_000.0).density


def test_sea_level_static_lapse_is_unity():
    assert ph.alpha(LBM, 0.0, 0.0) == pytest.approx(1.0, abs=1e-12)
    assert ph.alpha(HB, 0.0, 0.0) == pytest.approx(1.0, abs=1e-12)


def test_turbojet_matches_book_equation():
    a = ph.isa(10_000.0)
    ram = 1 + 0.2 * 0.81
    th, de = a.theta * ram, a.delta * ram**3.5
    exp_max = de * (1 - 0.3 * (th - 1) - 0.1 * 0.9**0.5 - 1.5 * (th - 0.85) / th)
    exp_mil = 0.8 * de * (1 - 0.16 * 0.9**0.5 - 24 * (th - 0.85) / ((9 + 0.9) * th))
    assert ph.alpha({"kind": "turbojet", "throttle_ratio": 0.85, "military": False}, 10_000.0, 0.9) == pytest.approx(exp_max, abs=1e-12)
    assert ph.alpha({"kind": "turbojet", "throttle_ratio": 0.85, "military": True}, 10_000.0, 0.9) == pytest.approx(exp_mil, abs=1e-12)


def test_cruise_minimum_is_two_sqrt_k_cd0():
    alt = ph.isa(10_000.0)
    v = 0.8 * alt.sound_speed
    q = 0.5 * alt.density * v * v
    ws_opt = q * (AERO["cd0"] / AERO["k1"]) ** 0.5
    c = {"type": "cruise", "altitude": 10_000.0, "mach": 0.8, "speed": None, "beta": 1.0, "cdr": 0.0}
    t = ph.evaluate(c, AERO, HB, ws_opt).required
    expect = 2 * (AERO["k1"] * AERO["cd0"]) ** 0.5 / ph.alpha(HB, 10_000.0, 0.8)
    assert t == pytest.approx(expect, rel=1e-12)
    for f in (0.7, 1.4):
        assert ph.evaluate(c, AERO, HB, ws_opt * f).required > t


def test_takeoff_inversion_matches_numeric_integration():
    ws, dist, mu, k, t_r = 3500.0, 450.0, 0.05, 1.2, 3.0
    c = {"type": "takeoff_roll", "altitude": 0.0, "distance": dist, "mu": mu, "liftoff_speed_factor": k, "rotation_time": t_r, "beta": 1.0, "cdr": 0.0}
    t_sl = ph.evaluate(c, AERO, LBM, ws).required
    atm = ph.isa(0.0)
    v_to = k * (2 * ws / (atm.density * AERO["cl_max_takeoff"])) ** 0.5
    alpha = ph.alpha(LBM, 0.0, 0.7 * v_to / atm.sound_speed)
    cl = AERO["cl_max_takeoff"] / k**2
    psi = AERO["cd0"] + AERO["delta_cd0_takeoff"] + AERO["k1"] * cl * cl - mu * cl
    n = 200_000
    vm = (np.arange(n) + 0.5) * v_to / n
    accel = ph.G0 * (alpha * t_sl - mu - psi * 0.5 * atm.density * vm**2 / ws)
    s = np.sum(vm * (v_to / n) / accel)
    assert s + t_r * v_to == pytest.approx(dist, abs=0.5)


def test_stall_limit_scales_with_speed_squared():
    mk = lambda v: {"type": "stall", "altitude": 0.0, "speed": v, "beta": 1.0, "cdr": 0.0}  # noqa: E731
    a1 = ph.evaluate(mk(50.0), AERO, HB, 1.0).required
    a2 = ph.evaluate(mk(100.0), AERO, HB, 1.0).required
    assert a2 / a1 == pytest.approx(4.0)
    assert a1 == pytest.approx(0.5 * 1.225 * 2500 * 1.4, abs=1.0)


def test_unreachable_conditions_are_flagged_and_smooth():
    c = {"type": "turn", "altitude": 3_000.0, "mach": 0.4, "speed": None, "n": 9.0, "beta": 1.0, "cdr": 0.0}
    ev = ph.evaluate(c, AERO, LBM, 6000.0)
    assert ev.impossible and ev.aux["lift_coefficient"] > 0
    ok = ph.evaluate(c, AERO, LBM, 500.0)
    assert not ok.impossible and ok.aux["lift_coefficient"] < 0
    to = {"type": "takeoff_roll", "altitude": 0.0, "distance": 60.0, "mu": 0.04, "liftoff_speed_factor": 1.2, "rotation_time": 3.0, "beta": 1.0, "cdr": 0.0}
    ev = ph.evaluate(to, AERO, LBM, 5000.0)
    assert ev.impossible and ev.aux["rotation_distance"] > 0 and np.isfinite(ev.required)


def test_breguet_and_loiter_match_hand_calc():
    p = {
        "aero": dict(AERO, k1=0.1, delta_cd0_takeoff=0.0),
        "layout": LAYOUT,
        "masses": {"fuel_reserve_factor": 1.0},
        "mission": [
            {"type": "cruise", "name": "c", "range": 1.0e6, "altitude": 0.0, "mach": None, "speed": 200.0, "sfc": 1 / 3600},
        ],
    }
    r = ph.fuel_fraction(p, 3000.0)
    q = 0.5 * 1.225 * 200**2
    cl = 3000 / q
    ld = cl / (0.02 + 0.1 * cl * cl)
    assert r["end_fraction"] == pytest.approx(np.exp(-1e6 / 3600 / (200 * ld)), abs=1e-6)
    p["mission"] = [{"type": "loiter", "name": "l", "endurance": 3600.0, "sfc": 0.8 / 3600}]
    p["aero"]["k1"] = 0.08
    ld = 0.5 / (0.02 * 0.08) ** 0.5
    assert ph.fuel_fraction(p, 3000.0)["end_fraction"] == pytest.approx(np.exp(-0.8 / ld), abs=1e-9)


def test_weights_sum_to_takeoff_and_diverge_flag():
    p = {
        "aero": AERO,
        "layout": LAYOUT,
        "weight_model": SIMPLE,
        "masses": {"payload": 1500.0, "fixed_fraction": 0.25, "wing_mass_per_area": 35.0, "engine_specific": 7.0, "fuel_reserve_factor": 1.06},
        "mission": [{"type": "fixed", "name": "f", "fraction": 0.95}],
    }
    s = ph.size(p, 3500.0, 0.8)
    assert s["ok"]
    assert s["payload"] + s["fuel"] + s["empty"] == pytest.approx(s["w0"], rel=1e-12)
    assert not ph.size(p, 3500.0, 10.0)["ok"]


@pytest.mark.parametrize("ctype", ["cruise", "turn", "climb", "specific_excess_power", "takeoff_roll"])
def test_complex_step_matches_finite_difference(fighter, ctype):
    c = next(c for c in fighter["constraints"] if c["type"] == ctype) if any(c["type"] == ctype for c in fighter["constraints"]) else None
    if c is None:
        c = {"type": ctype, "altitude": 3000.0, "mach": 0.6, "speed": None, "n": 2.0, "rate": 10.0, "ps": 50.0, "beta": 0.9, "cdr": 0.0}
    f = lambda ws: ph.evaluate(c, fighter["aero"], fighter["propulsion"], ws).required  # noqa: E731
    ws = 3300.0
    h = 1e-30
    cs = np.imag(f(ws + 1j * h)) / h
    fd = (f(ws * (1 + 1e-6)) - f(ws * (1 - 1e-6))) / (2e-6 * ws)
    assert cs == pytest.approx(fd, rel=1e-5)


def test_technology_growth_margin_and_factors_match_closure():
    from acd_mdo import physics as ph
    from acd_mdo import project as pj

    path = Path(__file__).resolve().parents[2] / "examples" / "class_trainer.toml"
    p, _ = pj.load(path)
    assert p["technology"]["growth_margin"] == 0.0
    base = ph.size(p, 3000.0, 0.5)
    q = pj.with_params(p, {})
    q["technology"] = pj.normalise_technology({"structure_factor": 0.9, "systems_factor": 0.95, "growth_margin": 0.05})
    s = ph.size(q, 3000.0, 0.5)
    assert abs(s["growth"] - 0.05 * (s["wing"] + s["engine"] + s["fixed"] + s["lift_system"])) < 1e-9
    assert abs(s["payload"] + s["fuel"] + s["empty"] - s["w0"]) < 1e-6
    assert base["growth"] == 0.0 and abs(base["payload"] + base["fuel"] + base["empty"] - base["w0"]) < 1e-6
    with pytest.raises(pj.ProjectError):
        pj.normalise_technology({"growth_margin": 0.9})
    with pytest.raises(pj.ProjectError):
        pj.normalise_technology({"bogus": 1.0})
