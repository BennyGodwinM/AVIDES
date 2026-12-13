"""Design checks as optimizer constraints (``[mdo.check_constraints]``, carrier W/S ceilings)."""

import json
import os
import subprocess
import sys
import warnings
from pathlib import Path

import numpy as np
import openmdao.api as om
import pytest
from openmdao.utils.assert_utils import assert_check_partials

from acd_mdo import physics as ph
from acd_mdo.model import ConstraintComp, check_labels
from acd_mdo.optimize import run
from acd_mdo.project import ProjectError, load, normalise_check_constraints

from .conftest import ENGINE, ROOT

GOLDEN_DIR = Path(os.environ.get("ACD_GOLDEN_DIR") or Path(__file__).parent / "data" / "golden")
CARRIER = sorted(g for g in GOLDEN_DIR.glob("*.json") if "carrier_checks" in json.loads(g.read_text(encoding="utf-8")))
EXAMPLE = ROOT / "examples" / "carrier_trainer_checks.toml"
ON = {"enabled": True}


def test_golden_fixtures_include_carrier_projects():
    assert {"carrier_trainer", "carrier_trainer_checks"} <= {g.stem for g in CARRIER}


@pytest.mark.parametrize("path", CARRIER, ids=[g.stem for g in CARRIER])
def test_ceilings_reproduce_the_rust_report_checks(path):
    """At the design W/S the Rust report values follow from the Python ceilings (same arithmetic)."""
    from acd_mdo.project import normalise

    g = json.loads(path.read_text(encoding="utf-8"))
    p = normalise(g["project"])
    cc = normalise_check_constraints(ON, p["carrier"])
    ws = g["design"]["ws"]
    aero = ph.effective_aero(p)
    lim = dict(ph.carrier_ws_limits(cc["carrier"], aero["cl_max_takeoff"], aero["cl_max_landing"]))
    rep = {c["name"]: c for c in g["carrier_checks"]}
    c = cc["carrier"]
    r = ws / lim["Wing loading over Eq. 5.10 limit"]
    assert r == pytest.approx(rep["Wing loading over Eq. 5.10 limit"]["value"], rel=1e-12)
    # Sink rate scales with sqrt(W/S): the ceiling is where it equals the capability.
    hi = rep["Approach sink rate"]["hi"]
    assert hi * np.sqrt(ws / lim["Approach sink rate"]) == pytest.approx(rep["Approach sink rate"]["value"], rel=1e-12)
    # Engaging speed: (limit + wod) sqrt(W/S / ceiling) - wod over the limit.
    k = "Engaging speed over arresting gear limit"
    if k in lim:
        ve = (c["arresting_limit_speed"] + c["wod"]) * np.sqrt(ws / lim[k]) - c["wod"]
        assert ve / c["arresting_limit_speed"] == pytest.approx(rep[k]["value"], rel=1e-12)


def test_off_by_default_changes_nothing():
    p, o = load(ROOT / "examples" / "carrier_trainer.toml")
    assert "check_constraints" not in o and "check_constraints" not in p
    assert check_labels(p) == []
    assert normalise_check_constraints({"enabled": False}, p["carrier"]) is None
    assert normalise_check_constraints(None, None) is None
    r = run(p, {"check_totals": False, "sensitivities": False})
    assert not [c for c in r["constraints"] if c["kind"] == "check"]


def test_input_is_validated():
    p, _ = load(EXAMPLE)
    c = p["carrier"]
    for bad, msg in [
        ({"enabled": 1}, "enabled"),
        ({"enabled": True, "sections": ["stability"]}, "cannot be a constraint"),
        ({"enabled": True, "checks": ["Overturn angle, carrier limit"]}, "unknown check"),
        ({"enabled": True, "bogus": 1}, "unsupported"),
    ]:
        with pytest.raises(ProjectError, match=msg):
            normalise_check_constraints(bad, c)
    with pytest.raises(ProjectError, match="no \\[carrier\\] table"):
        normalise_check_constraints(ON, None)
    no_cat = {**c, "catapult_end_speed": None}
    with pytest.raises(ProjectError, match="no limit"):
        normalise_check_constraints({"enabled": True, "checks": ["Wing loading over Eq. 5.10 limit"]}, no_cat)
    assert len(normalise_check_constraints(ON, no_cat)["checks"]) == 2


def test_component_partials_are_exact(tmp_path):
    p, o = load(EXAMPLE)
    p = {**p, "check_constraints": normalise_check_constraints(o["check_constraints"], p["carrier"])}
    prob = om.Problem(reports=False, work_dir=str(tmp_path))
    prob.model.add_subsystem("c", ConstraintComp(project=p), promotes=["*"])
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        prob.setup(force_alloc_complex=True)
        prob.set_val("ws", 1500.0)
        prob.run_model()
        data = prob.check_partials(method="cs", out_stream=None)
    assert_check_partials(data, atol=1e-8, rtol=1e-8)
    assert prob.get_val("g_check").shape == (3,)


def test_constraint_binds_and_matches_the_ceiling():
    p, o = load(EXAMPLE)
    base = run(p, {"check_totals": False, "sensitivities": False, "check_constraints": {"enabled": False}})
    r = run(p, o)
    assert r["status"] == "optimal"
    rows = {c["name"]: c for c in r["constraints"] if c["kind"] == "check"}
    sink = rows["carrier: Approach sink rate"]
    assert sink["active"] and sink["multiplier"] > 0
    assert r["design"]["ws"] == pytest.approx(sink["ws_max"], rel=1e-8)
    assert r["design"]["ws"] < base["design"]["ws"]
    assert r["design"]["w0"] > base["design"]["w0"]
    assert not rows["carrier: Wing loading over Eq. 5.10 limit"]["active"]


def test_geometry_moves_the_ceiling_through_clmax(tmp_path):
    p, o = load(EXAMPLE)
    cc = normalise_check_constraints(ON, p["carrier"])
    q = {**p, "check_constraints": cc}
    a = ph.effective_aero(q)
    lo = dict(ph.check_ws_limits(q, {**a, "cl_max_landing": a["cl_max_landing"] * 0.9}))
    hi = dict(ph.check_ws_limits(q, a))
    assert lo["Approach sink rate"] == pytest.approx(0.9 * hi["Approach sink rate"], rel=1e-12)


def test_native_and_openmdao_engines_agree(tmp_path):
    exe = ROOT / "target" / "release" / ("acd-mdo.exe" if sys.platform == "win32" else "acd-mdo")
    if not exe.exists():
        pytest.skip("release acd-mdo binary not built")
    env = {**os.environ, "ACD_MDO_ENGINE": str(ENGINE), "ACD_PYTHON": sys.executable}
    res = {}
    for eng in ("native", "python"):
        out = subprocess.run([str(exe), "run", str(EXAMPLE), "--set", f"engine={eng}", "--json"], capture_output=True, text=True, env=env, check=True)
        res[eng] = json.loads(out.stdout)
    n, py = res["native"], res["python"]
    assert n["engine"] == "native" and n["status"] == py["status"] == "optimal"
    for k in ("ws", "loading", "w0"):
        assert n["design"][k] == pytest.approx(py["design"][k], rel=1e-6)
    nr = {c["name"]: c for c in n["constraints"] if c["kind"] == "check"}
    pr = {c["name"]: c for c in py["constraints"] if c["kind"] == "check"}
    assert nr.keys() == pr.keys() and len(nr) == 3
    for k in nr:
        assert nr[k]["ws_max"] == pytest.approx(pr[k]["ws_max"], rel=1e-9)
        assert nr[k]["active"] == pr[k]["active"]
