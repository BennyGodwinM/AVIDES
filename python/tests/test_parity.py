"""The Python physics must reproduce the Rust engine exactly.

Fixtures in tests/data/golden/ come from python/tools/update_golden.py: the project as the Rust
bridge serialises it plus a trimmed `acd run` solution, for every example and for several
examples under each textbook method.
"""

import json
import os
from pathlib import Path

import pytest

from acd_mdo import physics as ph
from acd_mdo.optimize import MdoError, run
from acd_mdo.project import normalise

GOLDEN_DIR = Path(os.environ.get("ACD_GOLDEN_DIR") or Path(__file__).parent / "data" / "golden")
GOLDEN = sorted(GOLDEN_DIR.glob("*.json"))
IDS = [g.stem for g in GOLDEN]


def _load(path):
    g = json.loads(path.read_text(encoding="utf-8"))
    return g, normalise(g["project"])


def _rel(p):
    # Statistical weight models: the Rust fixed-point iteration stops at 1e-9; Python solves the
    # closure to machine precision. Everything else is the same arithmetic.
    # The structures weight model closes the weight iteratively too.
    return 1e-12 if p["weight_model"]["kind"] == "simple" and not p.get("structures_sizing") else 1e-8


def test_fixtures_cover_every_example_method_layout_and_weight_model():
    examples = {p.stem for p in (Path(__file__).parents[2] / "examples").glob("*.toml")}
    assert examples <= set(IDS), sorted(examples - set(IDS))
    projects = [_load(g)[1] for g in GOLDEN]
    assert {p["method"] for p in projects} == {"mattingly", "torenbeek", "loftin", "raymer", "nicolai", "roskam"}
    assert {p["layout"]["lift_system"] for p in projects} == {"none", "stol", "lift_plus_cruise", "tiltrotor", "vectored_thrust"}
    assert {p["layout"]["kind"] for p in projects} >= {"conventional", "canard", "tandem_wing", "flying_wing", "blended_wing_body", "twin_boom"}
    assert {p["weight_model"]["kind"] for p in projects} == {"simple", "raymer", "roskam", "torenbeek_transport"}


@pytest.mark.parametrize("path", GOLDEN, ids=IDS)
def test_constraint_envelope_matches_rust(path):
    g, p = _load(path)
    # Display names: every constraint that is not a wing-loading limit, then the hover floor.
    names = [c["name"] for c in p["constraints"] if c["type"] not in ph.WS_TYPES and c["type"] != "hover_floor"]
    names += [c["name"] for c in p["constraints"] if c["type"] == "hover_floor"]
    assert names == g["constraint_names"]
    limits = {}
    aero = ph.effective_aero(p)
    for c in p["constraints"]:
        if c["type"] in ph.WS_TYPES:
            ev = ph.evaluate(c, aero, p["propulsion"], 1.0, p["method"], p["layout"])
            if not ev.impossible:
                limits[c["name"]] = float(ev.required)
    assert len(limits) == len(g["wing_loading_limits"])
    for name, v in g["wing_loading_limits"]:
        assert limits[name] == pytest.approx(v, rel=1e-12)
    rel = _rel(p)
    for pt in g["curve"]:
        req, _, per = ph.envelope(p, pt["ws"])
        assert len(per) == len(pt["per_constraint"])  # includes a wing-loading limit the method calls impossible
        for (name, mine), theirs in zip(per, pt["per_constraint"]):
            if theirs is None:
                assert mine is None, name
            else:
                assert mine == pytest.approx(theirs, rel=1e-12), name
        assert (req is None) == (pt["required"] is None)
        if pt["objective"] is not None:
            s = ph.size(p, pt["ws"], req)
            assert s["ok"]
            assert float(ph.objective_value(s, p["objective"])) == pytest.approx(pt["objective"], rel=rel)


@pytest.mark.parametrize("path", GOLDEN, ids=IDS)
def test_optimum_matches_rust(path):
    g, p = _load(path)
    d = g["design"]
    if d is None:
        # The Rust engine finds no feasible design (e.g. a field shorter than a method allows):
        # the OpenMDAO engine must refuse loudly too, not return something.
        with pytest.raises(MdoError):
            run(p, {})
        return
    r = run(p, {"check_totals": False, "sensitivities": False}, reference={"ws": d["ws"], "loading": d["loading"], "objective": d["objective"]})
    assert r["status"] == "optimal", r["kkt"]
    rel = max(_rel(p), 1e-7)
    assert r["design"]["w0"] == pytest.approx(d["w0"], rel=rel)
    assert r["design"]["ws"] == pytest.approx(d["ws"], rel=1e-4)
    assert r["design"]["loading"] == pytest.approx(d["loading"], rel=1e-4)
    # The gradient optimizer must never do worse than the Rust 1-D search.
    assert r["reference"]["objective_rel_improvement"] > -rel
    # Every constraint the Rust engine calls active is active here too.
    active = {c["name"] for c in r["constraints"] if c["active"]}
    assert set(d["active"]) <= active


def test_geometry_run_reports_baseline_not_rust_delta():
    from pathlib import Path

    from acd_mdo.optimize import run
    from acd_mdo.project import load

    p, o = load(Path(__file__).resolve().parents[2] / "examples" / "mdo_geometry_fighter.toml")
    r = run(p, o, {"ws": 100.0, "loading": 0.5, "objective": 1000.0})
    assert r["reference"]["comparable"] is False and r["reference"]["objective_rel_improvement"] is None
    assert r["baseline"]["improvement"] > 0


@pytest.mark.parametrize("path", GOLDEN, ids=IDS)
def test_catalog_engine_scaling_matches_rust(path):
    from acd_mdo import engines

    g, p = _load(path)
    rust = g.get("engine")
    assert bool(rust) == bool(p["propulsion"].get("engine")), "engine selection and Rust report disagree"
    if not rust:
        return
    py = engines.scale(p["propulsion"], rust["required_rating"], rust["engines"])
    assert py["id"] == rust["id"]
    for k in ("reference_rating", "scale_factor", "mass_kg", "length_m", "diameter_m", "sfc"):
        assert py[k] == pytest.approx(rust[k], rel=1e-12), k
    if rust["mass_kg_nicolai"]:
        assert py["mass_kg_nicolai"] == pytest.approx(tuple(rust["mass_kg_nicolai"]), rel=1e-12)
