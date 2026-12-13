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
from acd_mdo.project import ProjectError, load, normalise_check_constraints, normalise_geometry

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
        ({"enabled": True, "sections": ["balance"]}, r"cannot be a constraint \(constrainable: carrier, stability, solar\)"),
        ({"enabled": True, "sections": ["solar"]}, r"selects section 'solar' but the project has no \[solar\] table"),
        ({"enabled": True, "checks": ["Static margin at this CG"]}, "belongs to section 'stability', which is not in sections"),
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
    assert lo["carrier: Approach sink rate"] == pytest.approx(0.9 * hi["carrier: Approach sink rate"], rel=1e-12)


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


# ---------------------------------------------------------------------------------------
# Stability (static margin, tail volumes) and solar cruise CL as constraints

STAB_EXAMPLE = ROOT / "examples" / "stability_checks_light.toml"
SOLAR_EXAMPLE = ROOT / "examples" / "solar_hale_checks.toml"
SM = "Static margin at this CG"


def _stab_project(path=STAB_EXAMPLE, **options):
    p, o = load(path)
    cc = normalise_check_constraints({**o["check_constraints"], **options}, p.get("carrier"), p.get("stability"), p.get("balance"), p.get("solar"))
    q = {**p, "check_constraints": cc}
    if o.get("geometry"):
        q["geometry"] = normalise_geometry(o["geometry"])
    return q, o


def test_stability_and_solar_input_errors_match_the_native_engine():
    """The same messages as `check_constraints_are_validated` in crates/acd-mdo/src/native.rs."""
    p, _ = load(STAB_EXAMPLE)
    s, b = p["stability"], p["balance"]
    args = (None, s, b, None)
    with pytest.raises(ProjectError, match="selects section 'stability' but the project has no \\[stability\\] table"):
        normalise_check_constraints({"enabled": True, "sections": ["stability"]}, None, None, None, None)
    with pytest.raises(ProjectError, match="check 'Approach sink rate' belongs to section 'carrier', which is not in sections"):
        normalise_check_constraints({"enabled": True, "sections": ["stability"], "checks": ["Approach sink rate"]}, *args)
    with pytest.raises(ProjectError, match="unknown check 'Gear stroke' \\(choose from: .*Static margin at this CG.*Cruise CL over 0.9 CLmax\\)"):
        normalise_check_constraints({"enabled": True, "sections": ["stability"], "checks": ["Gear stroke"]}, *args)
    with pytest.raises(ProjectError, match="\\[balance\\] needs at least one \\[\\[balance.fuel_tank\\]\\]"):
        normalise_check_constraints({"enabled": True, "sections": ["stability"]}, None, s, {**b, "fuel_tank": []}, None)
    sol = load(SOLAR_EXAMPLE)[0]["solar"]
    with pytest.raises(ProjectError, match="mass and wing_area_m2 must be unset"):
        normalise_check_constraints(
            {"enabled": True, "sections": ["solar"], "checks": ["Cruise CL over 0.9 CLmax"]}, None, None, None, {**sol, "mass_given": True}
        )
    assert normalise_check_constraints({"enabled": True, "sections": ["solar"]}, None, None, None, {**sol, "area_given": True})["checks"] == []


def test_default_off_for_the_new_sections():
    p, o = load(STAB_EXAMPLE)
    assert normalise_check_constraints({**o["check_constraints"], "enabled": False}, None, p["stability"], p["balance"]) is None
    q = {k: v for k, v in p.items() if k != "check_constraints"}
    assert check_labels(q) == [] and ph.stability_row_labels(q) == []
    # Selecting only the carrier section (the default) adds no stability rows.
    cc = normalise_check_constraints({"enabled": True}, {"catapult_end_speed": None, **load(EXAMPLE)[0]["carrier"]}, p["stability"], p["balance"])
    assert not any(n in cc["checks"] for n in ph.STABILITY_CHECK_ORDER)


def test_static_margin_follows_aspect_ratio_and_mass():
    p, _ = _stab_project()
    ws, w0, empty, fuel = 700.0, 1700.0, 1000.0, 250.0

    def sm(ar=7.5, w=w0, ws_=ws):
        q = {**p, "geometry": {**p["geometry"], "aspect_ratio": ar}}
        lo, hi = ph.stability_check_margins(q, ws_, w, empty, fuel)[:2]
        return (1.0 - lo) * ph.static_margin_limits("twin_turboprop")[0]

    assert sm(10.0) != pytest.approx(sm(6.0), abs=1e-3)
    assert sm(ws_=900.0) != pytest.approx(sm(), abs=1e-6)  # the wing area enters through W0 / (W/S)
    assert sm(w=2000.0) != pytest.approx(sm(), abs=1e-6)


def test_stability_partials_are_exact(tmp_path):
    from acd_mdo.model import StabilityComp

    p, _ = _stab_project()
    prob = om.Problem(reports=False, work_dir=str(tmp_path))
    prob.model.add_subsystem("c", StabilityComp(project=p), promotes=["*"])
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        prob.setup(force_alloc_complex=True)
        for k, v in {"ws": 700.0, "w0": 1700.0, "empty": 1000.0, "fuel": 250.0}.items():
            prob.set_val(k, v)
        prob.run_model()
        data = prob.check_partials(method="cs", out_stream=None)
    assert_check_partials(data, atol=1e-8, rtol=1e-8)
    assert prob.get_val("g_stab").shape == (6,)


STAB_GOLDEN = [g for g in sorted(GOLDEN_DIR.glob("*.json")) if "stability_report" in json.loads(g.read_text(encoding="utf-8"))]


def test_golden_fixtures_include_the_stability_project():
    assert "stability_checks_light" in {g.stem for g in STAB_GOLDEN}


@pytest.mark.parametrize("path", STAB_GOLDEN, ids=[g.stem for g in STAB_GOLDEN])
def test_margins_reproduce_the_rust_report(path):
    """At the Rust design point the Python static margin and tail volumes equal the Rust report values."""
    from acd_mdo.project import normalise

    g = json.loads(path.read_text(encoding="utf-8"))
    p = normalise(g["project"])
    rep = g["stability_report"]
    d = g["design"]
    cc = normalise_check_constraints({"enabled": True, "sections": ["stability"]}, None, p["stability"], p.get("balance"))
    q = {**p, "check_constraints": cc}
    rows = ph.stability_check_margins(q, d["ws"], d["w0"], d["empty"], d["fuel"])
    st = cc["stability"]
    lo_sm, hi_sm = ph.static_margin_limits(st["class"])
    ch0, cv0 = ph._TAIL_VOLUMES[st["class"]]
    sm = rows[1] + 1.0
    assert sm * hi_sm == pytest.approx(rep["static_margin"], rel=1e-9)
    assert (1.0 - rows[0]) * lo_sm == pytest.approx(rep["static_margin"], rel=1e-9)
    assert (rows[3] + 1.0) * 1.3 * ch0 == pytest.approx(rep["htail_volume"], rel=1e-12)
    assert (rows[5] + 1.0) * 1.3 * cv0 == pytest.approx(rep["vtail_volume"], rel=1e-12)


def test_stability_constraint_binds_and_moves_the_design():
    p, o = load(STAB_EXAMPLE)
    off = run(p, {**o, "check_totals": False, "sensitivities": False, "check_constraints": {"enabled": False}})
    on = run(p, {**o, "check_totals": False, "sensitivities": False})
    assert on["status"] == "optimal"
    rows = {c["name"]: c for c in on["constraints"] if c["kind"] == "check"}
    assert len(rows) == 6
    sm = rows["stability: Static margin at this CG (upper bound)"]
    assert sm["active"] and sm["multiplier"] > 0 and "ws_max" not in sm
    assert abs(on["design"]["geometry"]["aspect_ratio"] - off["design"]["geometry"]["aspect_ratio"]) > 0.5
    assert not [c for c in off["constraints"] if c["kind"] == "check"]


def test_solar_ceiling_matches_the_report_check():
    p, o = _stab_project(SOLAR_EXAMPLE, sections=["solar"])
    aero = ph.effective_aero(p)
    ((name, ws_max),) = ph.check_ws_limits(p, aero)
    assert name == "solar: Cruise CL over 0.9 CLmax"
    sol = p["check_constraints"]["solar"]
    q = 0.5 * float(ph.isa(sol["altitude"]).density) * sol["speed"] ** 2
    assert ws_max / q == pytest.approx(0.9 * aero["cl_max_clean"], rel=1e-12)  # CL = (W/S) / q at the ceiling
    r = run(p, {**o, "check_totals": False, "sensitivities": False})
    row = next(c for c in r["constraints"] if c["name"] == name)
    assert row["active"] and r["design"]["ws"] == pytest.approx(ws_max, rel=1e-8)


def test_native_and_openmdao_agree_on_the_new_checks():
    exe = ROOT / "target" / "release" / ("acd-mdo.exe" if sys.platform == "win32" else "acd-mdo")
    if not exe.exists():
        pytest.skip("release acd-mdo binary not built")
    env = {**os.environ, "ACD_MDO_ENGINE": str(ENGINE), "ACD_PYTHON": sys.executable}
    for path, n_rows in ((STAB_EXAMPLE, 6), (SOLAR_EXAMPLE, 1)):
        res = {}
        for eng in ("native", "python"):
            out = subprocess.run([str(exe), "run", str(path), "--set", f"engine={eng}", "--json"], capture_output=True, text=True, env=env, check=True)
            res[eng] = json.loads(out.stdout)
        n, py = res["native"], res["python"]
        assert n["engine"] == "native" and n["status"] == py["status"] == "optimal"
        for k in ("ws", "loading", "w0"):
            assert n["design"][k] == pytest.approx(py["design"][k], rel=1e-6)
        nr = {c["name"]: c for c in n["constraints"] if c["kind"] == "check"}
        pr = {c["name"]: c for c in py["constraints"] if c["kind"] == "check"}
        assert nr.keys() == pr.keys() and len(nr) == n_rows
        for k in nr:
            assert nr[k]["g"] == pytest.approx(pr[k]["g"], abs=1e-6)
            assert nr[k]["active"] == pr[k]["active"]
            assert nr[k].get("ws_max") == pytest.approx(pr[k].get("ws_max"), rel=1e-9)
