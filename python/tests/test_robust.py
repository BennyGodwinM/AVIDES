"""Robust design: samples and answers agree with the Rust engine (acd_uncertainty) for the same seed."""

import json
import os
from pathlib import Path

import numpy as np
import pytest

from acd_mdo import robust
from acd_mdo.project import ProjectError, normalise

GOLDEN_DIR = Path(os.environ.get("ACD_GOLDEN_DIR") or Path(__file__).parent / "data" / "golden")
FIXTURE = GOLDEN_DIR / "uncertainty_fighter.json"
pytestmark = pytest.mark.skipif(not FIXTURE.exists(), reason="no uncertainty golden fixture")


@pytest.fixture(scope="module")
def case():
    g = json.loads(FIXTURE.read_text(encoding="utf-8"))
    p = normalise(g["project"])
    return g["uncertainty"], p


def test_python_samples_equal_rust_samples(case):
    u, p = case
    spec = robust.Spec(p["uncertainty"], p)
    x = spec.draw(u["samples"], u["seed"])
    for i, row in enumerate(u["x_first_rows"]):
        assert np.allclose(x[i], row, rtol=1e-9, atol=0), (i, x[i], row)


def test_counter_hash_matches_known_values():
    # SplitMix64 reference: mix(0) = 0xE220A8397B1DCDAF
    assert int(robust._mix(0)) == 0xE220A8397B1DCDAF


def test_robust_point_matches_rust(case):
    u, p = case
    r = robust.find(p, samples=u["samples"], seed=u["seed"], polish=False)
    g = u["robust"]
    assert r["ws"] == pytest.approx(g["ws"], rel=1e-6)
    assert r["loading"] == pytest.approx(g["loading"], rel=1e-6)
    assert r["objective_value"] == pytest.approx(g["objective_value"], rel=1e-8)
    assert r["p_feasible"] == pytest.approx(g["p_feasible"], abs=1e-12)
    assert r["nominal_p_feasible"] == pytest.approx(g["nominal_p_feasible"], abs=1e-12)
    assert r["nominal"]["w0"] == pytest.approx(u["nominal"]["w0"], rel=1e-6)


def test_openmdao_polish_never_worsens_and_meets_reliability(case):
    u, p = case
    base = robust.find(p, samples=60, seed=7, polish=False)
    pol = robust.find(p, samples=60, seed=7, polish=True)
    assert pol["objective_value"] <= base["objective_value"] * (1 + 1e-9)
    assert pol["p_feasible"] >= pol["reliability"] - 1e-12


def test_percentile_and_k_sigma_objectives_cost_more_than_the_mean(case):
    u, p = case
    out = {}
    for name, obj in {"mean": {"kind": "mean"}, "ks": {"kind": "mean_k_sigma", "k": 1.5}, "pct": {"kind": "percentile", "p": 0.95}}.items():
        q = dict(p)
        q["uncertainty"] = dict(p["uncertainty"], robust_objective=obj)
        out[name] = robust.find(q, samples=60, seed=3, polish=False)["objective_value"]
    assert out["ks"] > out["mean"] and out["pct"] > out["mean"]


def test_bad_tables_are_named(case):
    u, p = case
    q = dict(p)
    q["uncertainty"] = dict(p["uncertainty"], reliabilty=0.9)
    with pytest.raises(ProjectError, match="reliabilty"):
        robust.find(q, samples=20)
    q["uncertainty"] = dict(p["uncertainty"], inputs=[{"name": "aero.cd00", "dist": "normal", "sd": 0.1}])
    with pytest.raises(ProjectError, match="aero.cd00"):
        robust.find(q, samples=20)
