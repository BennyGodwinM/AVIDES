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
        if k in ("cases", "driving_case", "name", "iterations", "weight_lines"):
            continue
        assert getattr(s, k) == pytest.approx(r[k], rel=1e-8), k
    assert s.driving_case == r["driving_case"] and s.name == r["name"]
    assert [c.name for c in s.cases] == [c["name"] for c in r["cases"]]
    lines = r.get("weight_lines", [])
    assert [ln[0] for ln in s.weight_lines] == [ln["name"] for ln in lines]
    for ln, rl in zip(s.weight_lines, lines):
        assert ln[1] == pytest.approx(rl["kg"], rel=1e-8) and ln[2] == rl["group"], ln[0]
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


def test_group_fields_are_optional_strict_and_size_the_groups():
    p = rc.load(EXAMPLES / "tiltrotor.toml")
    assert all(r["radius_m"] is None and r["blades"] is None and r["mount"] == "auto" and not r["stowed_in_cruise"] for r in p["rotors"])
    s = rc.size(p)
    (g,) = s.groups
    assert g["radius_m"] == pytest.approx(s.rotor_radius_m) and g["blades"] == 3
    # A fixed radius takes its disk out of the total; the other group shares the rest; hover power is unchanged.
    q = copy.deepcopy(p)
    q["rotors"][0]["count"] = 2
    extra = copy.deepcopy(q["rotors"][0])
    extra.update(name="small", role="lift", count=2, radius_m=1.0, blades=4)
    q["rotors"].append(extra)
    s2 = rc.size(q)
    a_total = s2.disk_area_m2
    g0, g1 = s2.groups
    assert g1["radius_m"] == 1.0 and g1["blades"] == 4
    assert 2 * g0["disk_area_m2"] + 2 * g1["disk_area_m2"] == pytest.approx(a_total)
    # Bad values are refused.
    for key, val in (("radius_m", -1.0), ("blades", 1), ("mount", "roof"), ("stowed_in_cruise", True)):
        bad = copy.deepcopy(p)
        bad["rotors"][0][key] = val
        with pytest.raises(rc.VtolError):
            rc.normalise(bad)


def test_new_power_cases_lapse_and_drivetrain():
    p = rc.load(EXAMPLES / "tiltrotor.toml")
    w = 50_000.0
    base = rc.power_cases(p, w)[0]
    q = copy.deepcopy(p)
    q["requirements"].update(max_speed=1.2 * p["requirements"]["cruise_speed"], oei_flight_speed=0.7 * p["requirements"]["cruise_speed"])
    q["requirements"]["transmission_efficiency"] = 0.95
    cases = rc.power_cases(q, w)[0]
    assert len(cases) == len(base) + 2
    assert cases[0].installed_power == pytest.approx(base[0].installed_power / 0.95)
    oei = next(c for c in cases if c.name.startswith("OEI flight"))
    assert oei.installed_power == pytest.approx(oei.power / (0.5 * q["requirements"]["oei_rating"] * 0.95))
    r = copy.deepcopy(p)
    r["requirements"]["engine_lapse_exponent"] = 0.8
    r["requirements"]["hover_altitude"] = 1500.0
    assert rc.power_cases(r, w)[0][0].installed_power > base[0].installed_power


def test_ndarc_weight_model_and_defaults():
    p = rc.load(EXAMPLES / "s76_ndarc.toml")
    s = rc.size(p)
    assert len(s.weight_lines) > 15
    empty = sum(kg for _, kg, _ in s.weight_lines)
    assert empty == pytest.approx(s.structure_mass_kg + s.powerplant_mass_kg, rel=1e-9)
    # NDARC drag-area default by kind (m2 per kN^(2/3)): 0.0343 k with k = 2.5 helicopter, 1.6 tiltrotor.
    assert p["requirements"]["parasite_coefficient"] == pytest.approx(0.086)
    assert rc.load(EXAMPLES / "v22_osprey_ndarc.toml")["requirements"]["parasite_coefficient"] == pytest.approx(0.055)
    bad = copy.deepcopy(p)
    bad["masses"]["specific_fuel_consumption"] = None
    bad["masses"]["energy_density"] = 200.0
    with pytest.raises(rc.VtolError):
        rc._validate(bad)
    frac = rc.load(EXAMPLES / "s76.toml")
    frac["ndarc"] = {}
    with pytest.raises(rc.VtolError):
        rc._validate(frac)
