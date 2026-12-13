"""Python rotorcraft sizing must reproduce `acd vtol` (Rust); fixtures from tools/update_golden.py (golden/vtol/)."""

import copy
import json
import os
from pathlib import Path

import pytest

from acd_mdo import rotorcraft as rc

GOLDEN_DIR = Path(os.environ.get("ACD_GOLDEN_DIR") or Path(__file__).parent / "data" / "golden") / "vtol"
GOLDEN = sorted(GOLDEN_DIR.glob("*.json"))
IDS = [g.stem for g in GOLDEN]
EXAMPLES = Path(__file__).parents[2] / "examples-vtol"


def test_fixtures_cover_every_vtol_example():
    assert {p.stem for p in EXAMPLES.glob("*.toml")} <= set(IDS)


@pytest.mark.parametrize("path", GOLDEN, ids=IDS)
def test_size_matches_rust(path):
    g = json.loads(path.read_text(encoding="utf-8"))
    p = rc.normalise(g["project"])
    s = rc.size(p)
    r = g["solution"]
    # Rust stops its damped closure at 1e-9 relative weight change; Python runs the same iteration.
    for k in r:
        if k in ("cases", "driving_case", "name", "iterations"):
            continue
        assert getattr(s, k) == pytest.approx(r[k], rel=1e-8), k
    assert s.driving_case == r["driving_case"] and s.name == r["name"]
    assert [c.name for c in s.cases] == [c["name"] for c in r["cases"]]
    for c, rc_ in zip(s.cases, r["cases"]):
        for k in ("power_per_weight", "power", "installed_power"):
            assert getattr(c, k) == pytest.approx(rc_[k], rel=1e-8), (c.name, k)


@pytest.mark.parametrize("path", GOLDEN, ids=IDS)
def test_sweep_matches_rust(path):
    g = json.loads(path.read_text(encoding="utf-8"))
    rows = rc.disk_loading_sweep(rc.normalise(g["project"]), 100.0, 1200.0)
    assert len(rows) == len(g["sweep_100_1200"])
    for row, ref in zip(rows, g["sweep_100_1200"]):  # the CLI prints rounded values (0, 2 and 0 decimals)
        assert row["disk_loading"] == pytest.approx(ref[0], abs=0.5)
        assert row["hover_w_per_n"] == pytest.approx(ref[1], abs=0.006)
        for key, v in (("climb_w_per_n", ref[2]), ("oei_w_per_n", ref[3])):
            assert (row[key] is None) == (v is None)
            if v is not None:
                assert row[key] == pytest.approx(v, abs=0.006)
        assert row["cruise_w_per_n"] == pytest.approx(ref[4], abs=0.006)
        assert row["installed_w_per_n"] == pytest.approx(ref[5], abs=0.006)
        assert row["gross_mass_kg"] == pytest.approx(ref[6], abs=0.51)


def test_loader_is_strict():
    p = rc.load(EXAMPLES / "tiltrotor.toml")
    for path, key in ((None, "bogus"), ("wing", "bogus"), ("requirements", "bogus"), ("masses", "bogus")):
        raw = copy.deepcopy(p)
        (raw if path is None else raw[path])[key] = 1
        with pytest.raises(rc.VtolError, match="unknown field `bogus`"):
            rc.normalise(raw)
    raw = copy.deepcopy(p)
    raw["rotors"][0]["typo"] = 1
    with pytest.raises(rc.VtolError, match="unknown field"):
        rc.normalise(raw)
    raw = copy.deepcopy(p)
    del raw["wing"]
    with pytest.raises(rc.VtolError, match="needs a \\[wing\\]"):
        rc.normalise(raw)
    raw = copy.deepcopy(p)
    del raw["masses"]["payload"]
    with pytest.raises(rc.VtolError, match="missing field `payload`"):
        rc.normalise(raw)


def test_momentum_theory_hand_value():
    assert rc.hover_induced_velocity(10_000.0, 1.225, 40.0) == pytest.approx(10.102, abs=0.01)
    assert rc.climb_power(1e4, 1.225, 40.0, 0.0, 0.7) == pytest.approx(rc.hover_power(1e4, 1.225, 40.0, 0.7))


def test_optimizer_lowers_gross_mass_and_respects_bounds():
    p = rc.load(EXAMPLES / "tiltrotor.toml")
    r = rc.optimize(p)
    assert r["optimum_gross_mass_kg"] <= r["baseline_gross_mass_kg"] * (1 + 1e-9)
    assert r["optimum_gross_mass_kg"] == pytest.approx(rc.gross_mass(p, **r["design"]), rel=1e-9)
    assert 0.5 <= r["design"]["figure_of_merit"] <= 0.85
    assert set(r["design"]) == {"disk_loading", "wing_loading", "figure_of_merit", "tip_speed"}


def test_cli_vtol(capsys):
    from acd_mdo.__main__ import main

    assert main(["--vtol", str(EXAMPLES / "helicopter.toml")]) == 0
    assert json.loads(capsys.readouterr().out)["gross_mass_kg"] > 0
    assert main(["--vtol", str(EXAMPLES / "helicopter.toml"), "--sweep", "100,800"]) == 0
    assert len(json.loads(capsys.readouterr().out)) == 25
