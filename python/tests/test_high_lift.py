"""[high_lift]: flap and slat CLmax buildup (mirrors acd_core::high_lift)."""

import math
from pathlib import Path

import pytest

from acd_mdo import physics, project

ROOT = Path(__file__).resolve().parents[2]
BASE = {"flap_type": "slotted", "le_device": "none"}


def norm(**kw):
    return project.normalise_high_lift({**BASE, **kw})


def test_slotted_landing_matches_hand_calc():
    h = norm()
    b = physics.high_lift_buildup(h, 1.4)
    # 0.9 * 1.3 * 0.6 cos(0) at the optimum deflection of 40 deg
    assert b["cl_max_landing"] == pytest.approx(1.4 + 0.702)
    ratio = (b["cl_max_takeoff"] - 1.4) / 0.702
    assert 0.6 <= ratio <= 0.8


def test_flap_drag_eq_12_61():
    b = physics.high_lift_buildup(norm(), 1.4)
    assert b["flap_cd0_landing"] == pytest.approx(0.0074 * 0.25 * 0.6 * 30.0)
    assert physics.high_lift_buildup(norm(deflection_takeoff_deg=8.0), 1.4)["flap_cd0_takeoff"] == 0.0
    assert physics.high_lift_buildup(norm(flap_type="plain"), 1.4)["flap_cd0_landing"] == pytest.approx(0.0144 * 0.25 * 0.6 * 30.0)


def test_section_clmax_slat_and_sweep():
    b = physics.high_lift_buildup(norm(cl_max_section=1.6, sweep_deg=30.0, le_device="slat"), 9.0)
    c = math.cos(math.radians(30.0))
    assert b["cl_max_clean"] == pytest.approx(0.9 * 1.6 * c)
    assert b["cl_max_landing"] == pytest.approx(b["cl_max_clean"] + 0.9 * 1.3 * 0.6 * c + 0.9 * 0.4 * 1.2 * 0.6 * c)


def test_no_flap_no_increment():
    b = physics.high_lift_buildup(norm(flap_type="none"), 1.5)
    assert (b["cl_max_takeoff"], b["cl_max_landing"], b["flap_cd0_landing"]) == (1.5, 1.5, 0.0)


def test_loader_rejects_bad_input():
    with pytest.raises(project.ProjectError):
        norm(flap_type="bogus")
    with pytest.raises(project.ProjectError):
        norm(flap_chord_ratio=0.9)
    with pytest.raises(project.ProjectError):
        norm(extra=1)
    with pytest.raises(project.ProjectError):
        norm(from_high_lift="yes")


def test_effective_aero_uses_buildup_only_when_enabled():
    p, _ = project.load(ROOT / "examples" / "high_lift_transport.toml")
    on = physics.effective_aero(p)
    p["high_lift"]["from_high_lift"] = False
    off = physics.effective_aero(p)
    assert off["cl_max_takeoff"] == pytest.approx(p["aero"]["cl_max_takeoff"])
    assert on["cl_max_landing"] > off["cl_max_takeoff"] - 1.0
    assert on["delta_cd0_takeoff"] > off["delta_cd0_takeoff"]
    assert on["cl_max_takeoff"] != off["cl_max_takeoff"]
