"""Analysis tools: framework and OpenAeroStruct (skipped when openaerostruct is not installed)."""

import json
import subprocess
import sys

import pytest

from acd_mdo import analysis
from acd_mdo.analysis.common import ToolError, cruise_condition, planform

from .conftest import ENGINE

pytest.importorskip("openaerostruct")
from acd_mdo.analysis import oas  # noqa: E402


@pytest.fixture()
def wing_project(fighter):
    p = dict(fighter)
    p["tools"] = {"inputs": {"aspect_ratio": 6.0, "taper": 0.35, "sweep_le_deg": 30.0}, "oas": {"num_y": 9, "max_iter": 60}}
    return p


def test_tools_listed():
    names = {t["name"]: t for t in analysis.available()}
    assert names["oas"]["available"] is True


def test_planform_from_tools_inputs(wing_project):
    pf = planform(wing_project, {"wing_area": 20.0})
    assert pf["span"] == pytest.approx((6.0 * 20.0) ** 0.5)
    assert pf["root_chord"] * (1 + 0.35) * pf["span"] / 2 == pytest.approx(20.0)


def test_cruise_condition_matches_mission(wing_project):
    c = cruise_condition(wing_project)
    assert c["mach"] == pytest.approx(0.85)
    assert c["altitude"] == pytest.approx(10668.0)
    assert 0.35 < c["rho"] < 0.4


def test_unknown_option_is_an_error(wing_project):
    wing_project["tools"]["oas"] = {"nope": 1}
    with pytest.raises(ToolError, match="nope"):
        oas.options(wing_project)


def test_even_panel_count_rejected(wing_project):
    wing_project["tools"]["oas"] = {"num_y": 10}
    with pytest.raises(ToolError, match="odd"):
        oas.options(wing_project)


def test_oas_trims_and_reports(wing_project):
    r = analysis.run_tool("oas", wing_project)
    assert r["converged"]
    c = r["cruise"]
    # trimmed: CL is the weight over q S (the OAS wing weight adds a little)
    q = 0.5 * r["condition"]["rho"] * r["condition"]["speed"] ** 2
    cl_expected = (r["masses"]["cruise_kg"] - r["masses"]["sized_wing_kg"] + r["wing"]["structural_mass_kg"] / 2.0) * 9.80665 / (q * r["planform"]["wing_area"])
    assert c["CL"] == pytest.approx(cl_expected, rel=0.15)
    assert 4.0 < c["L_over_D"] < 25.0
    assert c["CD"] == pytest.approx(c["CD_induced"] + c["CD_viscous"] + c["CD_wave"], rel=1e-3)
    assert r["manoeuvre"]["yield_margin"] >= -1e-5
    assert r["suggest"]["masses.wing_mass_per_area"] > 0


def test_cli_lists_tools():
    out = subprocess.run([sys.executable, "-m", "acd_mdo", "--tools"], capture_output=True, text=True, check=True, cwd=ENGINE)
    assert json.loads(out.stdout)[0]["name"] == "oas"


def test_tool_leaves_no_output_folder_in_cwd(wing_project, tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    wing_project["tools"]["oas"]["optimize"] = False
    analysis.run_tool("oas", wing_project)
    assert not [p for p in tmp_path.iterdir() if p.name.endswith("_out")]


def test_unknown_structure_is_an_error(wing_project):
    wing_project["tools"]["oas"] = {"structure": "honeycomb"}
    with pytest.raises(ToolError, match="structure"):
        oas.options(wing_project)


def test_wingbox_reports_thickness_distributions(wing_project):
    wing_project["tools"]["oas"] = {"structure": "wingbox", "num_y": 9, "max_iter": 80}
    r = analysis.run_tool("oas", wing_project)
    w = r["wing"]
    assert r["converged"]
    assert r["options"]["structure"] == "wingbox"
    assert w["structural_mass_kg"] > 0 and w["ratio_to_sized"] > 0.05
    assert w["mass_per_area"] == pytest.approx(r["suggest"]["masses.wing_mass_per_area"])
    for k in ("spar_thickness_cp_m", "skin_thickness_cp_m", "spar_thickness_m", "skin_thickness_m"):
        assert all(x >= 0.002 - 1e-9 for x in w[k])
    assert "thickness_cp_m" not in w
    assert "wing-box" in oas.summary(r)
