"""pyCycle turbojet deck (skipped when om-pycycle is not installed)."""

import pytest

from acd_mdo import analysis
from acd_mdo.analysis.common import ToolError

pytest.importorskip("pycycle.api")
pytest.importorskip("pycycle.elements")
from acd_mdo.analysis import pycycle_tool  # noqa: E402


@pytest.fixture()
def jet(fighter):
    p = dict(fighter)
    p["tools"] = {"pycycle": {"altitudes_m": [0.0, 3000.0], "machs": [0.0, 0.6]}}
    return p


def test_unknown_option_rejected(jet):
    jet["tools"]["pycycle"]["bogus"] = 1
    with pytest.raises(ToolError, match="bogus"):
        pycycle_tool.options(jet)


def test_propeller_rejected(turboprop):
    p, _ = turboprop
    p = dict(p)
    p["tools"] = {}
    with pytest.raises(ToolError, match="propeller"):
        analysis.run_tool("pycycle", p, {"installed": 1e4, "wing_area": 10.0, "w0": 1000.0, "fuel": 100.0, "wing": 100.0})


def test_lapse_table(jet):
    r = analysis.run_tool("pycycle", jet)
    g = {(x["altitude_m"], x["mach"]): x for x in r["grid"]}
    sls = g[(0.0, 0.0)]
    assert r["design"]["thrust_n"] == pytest.approx(r["sized_installed_thrust_n"], rel=1e-3)
    assert sls["lapse"] == pytest.approx(1.0, abs=1e-3)
    assert 0.6 < sls["tsfc"] * 3600 < 1.0  # dry turbojet, lb/(lbf h)
    assert g[(3000.0, 0.0)]["lapse"] < 0.85  # thrust falls with altitude
    assert g[(0.0, 0.6)]["tsfc"] > sls["tsfc"]  # and TSFC rises with Mach
    assert all(x["converged"] for x in r["grid"])


@pytest.fixture(scope="module")
def transport():
    from pathlib import Path

    from acd_mdo import project

    p, _ = project.load(Path(__file__).resolve().parents[2] / "examples" / "class_transport.toml")
    return p


def test_architecture_default_follows_propulsion(jet, transport):
    assert pycycle_tool.options(jet)["architecture"] == "turbojet"
    transport = dict(transport)
    transport["tools"] = {}
    assert pycycle_tool.options(transport)["architecture"] == "turbofan"
    transport["tools"] = {"pycycle": {"architecture": "turbojet"}}
    assert pycycle_tool.options(transport)["architecture"] == "turbojet"


def test_turbofan_option_errors(jet):
    jet["tools"]["pycycle"]["bpr"] = 6.0
    with pytest.raises(ToolError, match="turbofan"):
        pycycle_tool.options(jet)
    jet["tools"]["pycycle"] = {"architecture": "turbofan", "fan_pr": 40.0}
    with pytest.raises(ToolError, match="fan_pr"):
        pycycle_tool.options(jet)
    jet["tools"]["pycycle"] = {"architecture": "ramjet"}
    with pytest.raises(ToolError, match="architecture"):
        pycycle_tool.options(jet)


def test_turbofan_lapse_table(transport):
    p = dict(transport)
    p["tools"] = {"pycycle": {"altitudes_m": [0.0], "machs": [0.0, 0.3]}}
    r = analysis.run_tool("pycycle", p)
    assert r["architecture"] == "turbofan"
    g = {(x["altitude_m"], x["mach"]): x for x in r["grid"]}
    sls = g[(0.0, 0.0)]
    assert r["design"]["thrust_n"] == pytest.approx(r["sized_installed_thrust_n"], rel=1e-3)
    assert r["design"]["bpr"] == pytest.approx(5.0, rel=1e-3)
    assert sls["lapse"] == pytest.approx(1.0, abs=1e-3)
    assert 0.3 < sls["tsfc"] * 3600 < 0.5  # high-bypass SLS static, lb/(lbf h)
    assert 0.7 < g[(0.0, 0.3)]["lapse"] < 0.85  # thrust falls with speed
    assert g[(0.0, 0.3)]["tsfc"] > sls["tsfc"]
    assert all(x["converged"] for x in r["grid"])
    assert "turbofan" in analysis.summary("pycycle", r)
