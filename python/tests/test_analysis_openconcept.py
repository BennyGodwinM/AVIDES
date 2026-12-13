"""OpenConcept electric / hybrid-electric propulsion sizing tool (skipped when openconcept is not installed)."""

import copy
import math

import pytest

from acd_mdo import analysis, project
from acd_mdo import physics as ph
from acd_mdo.analysis.common import G0, ToolError

from .conftest import ROOT

pytest.importorskip("openconcept")
from acd_mdo.analysis import openconcept_tool as oc  # noqa: E402


@pytest.fixture(scope="module")
def uas():
    p, _ = project.load(ROOT / "examples" / "class_uas_tactical.toml")
    for s in p["mission"]:
        if s["type"] == "loiter":
            s["endurance"] = 3600.0  # the example's 8 h endurance needs a battery heavier than the aircraft
    return p


def _with(p, **opts):
    q = copy.deepcopy(p)
    q["tools"] = {"openconcept": opts}
    return q


def test_tool_is_registered():
    names = {t["name"]: t for t in analysis.available()}
    assert names["openconcept"]["available"] is True
    assert names["openconcept"]["packages"] == ["openconcept"]


def test_unknown_option_is_an_error(uas):
    with pytest.raises(ToolError, match="nope"):
        oc.options(_with(uas, nope=1))


def test_out_of_range_and_type_errors(uas):
    with pytest.raises(ToolError, match="degree_of_hybridization"):
        oc.options(_with(uas, degree_of_hybridization=1.5))
    with pytest.raises(ToolError, match="resize"):
        oc.options(_with(uas, resize="yes"))
    with pytest.raises(ToolError, match="odd"):
        oc.options(_with(uas, num_nodes=10))


def test_jet_project_is_rejected(fighter):
    with pytest.raises(ToolError, match="propeller"):
        oc.options(fighter)


def test_all_electric_energy_matches_hand_calculation(uas):
    r = analysis.run_tool("openconcept", _with(uas, resize=False))
    d, pr = r["at_project_tow"], r["project"]
    assert d["flight"]["converged"]
    # level-flight estimate at the project mass: cruise range plus the minimum-power loiter, at the cruise altitude
    aero = ph.effective_aero(uas)
    rho = float(ph.isa(pr["cruise_altitude_m"]).density)
    v = pr["cruise_speed"]
    w = pr["w0_kg"] * G0
    s = pr["wing_area"]
    cl = w / (0.5 * rho * v * v * s)
    drag = w * (aero["cd0"] + aero["k1"] * cl * cl) / cl
    eta = 0.8 * 0.97
    e_cruise = drag * pr["range_m"] / eta
    e_loiter = d["loiter"]["elec_energy_j"]
    e_hand = (e_cruise + e_loiter) / 3.6e6
    # OpenConcept adds the climb (extra potential energy) and uses the variable-density altitude profile: within 15 %
    assert d["bus_energy_kwh"] == pytest.approx(e_hand, rel=0.15)
    assert d["battery_kg"] == pytest.approx(d["bus_energy_kwh"] * 1000.0 / (300.0 * 0.9), rel=1e-6)


def test_drop_in_and_resize_with_better_battery(uas):
    r = analysis.run_tool("openconcept", _with(uas, battery_specific_energy_wh_kg=1000.0))
    d, rs = r["at_project_tow"], r["resized"]
    assert d["feasible"] is True and d["margin_kg"] > 0
    assert rs["closed"] and rs["feasible"]
    assert rs["w0_kg"] < r["project"]["w0_kg"]  # a lighter powertrain than the engine plus fuel: the loop settles lower
    assert rs["delta_w0_kg"] == pytest.approx(rs["w0_kg"] - r["project"]["w0_kg"])
    assert "SCREENING" in analysis.summary("openconcept", r)


def test_weak_battery_does_not_close(uas):
    r = analysis.run_tool("openconcept", _with(uas, battery_specific_energy_wh_kg=100.0))
    assert r["at_project_tow"]["feasible"] is False
    assert r["resized"]["closed"] is False


def test_hybrid_burns_less_fuel_with_more_battery(uas):
    lo = analysis.run_tool("openconcept", _with(uas, degree_of_hybridization=0.2, resize=False, battery_specific_energy_wh_kg=500.0))
    hi = analysis.run_tool("openconcept", _with(uas, degree_of_hybridization=0.6, resize=False, battery_specific_energy_wh_kg=500.0))
    f_lo, f_hi = lo["at_project_tow"]["fuel_kg"], hi["at_project_tow"]["fuel_kg"]
    assert 0 < f_hi < f_lo
    # fuel = (1 - H) x bus energy x bsfc / eta_gen x reserve factor
    e = lo["at_project_tow"]["bus_energy_kwh"] * 3.6e6
    expect = 0.8 * e * lo["options"]["engine_bsfc_kg_kwh"] / 3.6e6 / 0.95 * uas["masses"]["fuel_reserve_factor"]
    assert f_lo == pytest.approx(expect, rel=1e-6)
    assert lo["hybrid"]["fuel_burning_flown_segments_kg"] > 0
    assert math.isfinite(lo["hybrid"]["fuel_vs_fuel_burning_percent"])
