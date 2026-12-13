"""Dymos mission tool (skipped when dymos is not installed)."""

import pytest

from acd_mdo import analysis
from acd_mdo.analysis.common import ToolError

pytest.importorskip("dymos")
from acd_mdo.analysis import dymos_tool  # noqa: E402


def _project(base, **opts):
    p = dict(base)
    p["tools"] = {"dymos": opts}
    return p


def test_listed():
    assert {t["name"]: t for t in analysis.available()}["dymos"]["available"] is True


def test_unknown_key_is_an_error(fighter):
    with pytest.raises(ToolError, match="unsupported"):
        dymos_tool.options(_project(fighter, bogus=1))
    with pytest.raises(ToolError):
        dymos_tool.options(_project(fighter, cruise="sideways"))
    with pytest.raises(ToolError):
        dymos_tool.options(_project(fighter, mach_window=[1.2, 1.0]))


def test_plan_replaces_climb_and_descent(fighter):
    from acd_mdo.analysis.common import sized_design

    p = _project(fighter)
    pl = dymos_tool.plan(p, sized_design(p), dymos_tool.options(p))
    assert [s["type"] for s in pl["segments"]] == ["cruise", "loiter", "cruise"]
    assert pl["allowance"] == pytest.approx(0.97)


def test_fighter_fixed_cruise_matches_breguet(fighter):
    r = analysis.run_tool("dymos", _project(fighter, cruise="fixed"))
    assert r["converged"], r
    f = r["fuel"]
    assert f["ratio_to_sizing"] == pytest.approx(1.0, abs=0.06)
    assert sum(x["fuel_kg"] for x in r["phases"]) + f["allowance_kg"] == pytest.approx(f["mission_kg"])
    cruise = [x for x in r["phases"] if x["type"] == "cruise"]
    assert all(x["range_m"] == pytest.approx(250 * 1852.0, rel=1e-3) for x in cruise)
    assert r["phases"][-1]["altitude_end_m"] == pytest.approx(0.0, abs=1.0)
    assert r["suggest"]["fuel_fraction"] == pytest.approx(f["mission_with_reserve_kg"] / r["model"]["takeoff_mass_kg"])
    assert "Dymos" in analysis.summary("dymos", r)


def test_turboprop_fixed_cruise(turboprop):
    r = analysis.run_tool("dymos", _project(turboprop[0], cruise="fixed"))
    assert r["converged"], r
    assert 0.7 < r["fuel"]["ratio_to_sizing"] < 1.1
