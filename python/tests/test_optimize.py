"""Optimizer, constraint analysis and studies."""

import json
import subprocess
import sys
import warnings

import numpy as np
import openmdao.api as om
import pytest
from openmdao.utils.assert_utils import assert_check_partials

from acd_mdo.model import ConstraintComp, MissionComp, WeightComp
from acd_mdo.optimize import MdoError, run
from acd_mdo.project import ProjectError, set_param

from .conftest import ENGINE, ROOT


@pytest.mark.parametrize("comp", [ConstraintComp, MissionComp, WeightComp])
def test_component_partials(fighter, comp, tmp_path):
    # Move sea-level conditions off the ISA clamp at h = 0, where a finite difference straddles the kink.
    p = fighter
    for i, c in enumerate(fighter["constraints"]):
        if c["altitude"] == 0.0:
            p = set_param(p, f"constraints.{i}.altitude", 100.0)
    prob = om.Problem(reports=False, work_dir=str(tmp_path))
    prob.model.add_subsystem("c", comp(project=p), promotes=["*"])
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        prob.setup(force_alloc_complex=True)
    prob.set_val("ws", 3300.0)
    if comp is not MissionComp:
        prob.set_val("loading", 0.8)
    if comp is WeightComp:
        prob.set_val("fuel_fraction", 0.17)
    prob.run_model()
    data = prob.check_partials(method="fd", form="central", step=1e-6, step_calc="rel_avg", out_stream=None, compact_print=True)
    assert_check_partials(data, atol=1e-3, rtol=1e-4)


def test_fighter_optimum_and_analysis(fighter_result):
    r = fighter_result
    assert r["status"] == "optimal"
    d = r["design"]
    assert d["payload"] + d["fuel"] + d["empty"] == pytest.approx(d["w0"], rel=1e-12)
    active = [c["name"] for c in r["constraints"] if c["active"]]
    assert active == ["Takeoff 1500 ft"]
    to = next(c for c in r["constraints"] if c["name"] == "Takeoff 1500 ft")
    assert to["multiplier"] > 0 and abs(to["g"]) < 1e-6
    assert all(c["multiplier"] == 0 for c in r["constraints"] if not c["active"])
    assert r["kkt"]["satisfied"] and r["kkt"]["stationarity"] < 1e-6
    assert r["derivative_check"]["ok"]
    assert r["multistart"]["feasible"] == 4 and r["multistart"]["distinct_optima"] == 1


def test_payload_elasticity_is_exactly_one(fighter_result):
    # W0 is proportional to payload in this weight model, at a fixed design point and so at the optimum.
    s = next(s for s in fighter_result["sensitivities"] if s["param"] == "masses.payload")
    assert s["elasticity"] == pytest.approx(1.0, rel=1e-9)


@pytest.mark.parametrize(
    "param, rel_step", [("constraints.0.distance", 1e-3), ("aero.cd0", 1e-3), ("masses.wing_mass_per_area", 1e-3), ("constraints.0.mu", 1e-2)]
)
def test_sensitivities_match_reoptimization(fighter, fighter_result, param, rel_step):
    """Envelope-theorem sensitivities must equal central differences of the re-optimized objective."""
    s = next(s for s in fighter_result["sensitivities"] if s["param"] == param)
    v = s["value"]
    opts = {"check_totals": False, "sensitivities": False}
    hi = run(set_param(fighter, param, v * (1 + rel_step)), opts)["design"]["w0"]
    lo = run(set_param(fighter, param, v * (1 - rel_step)), opts)["design"]["w0"]
    fd = (hi - lo) / (2 * rel_step * v)
    assert s["derivative"] == pytest.approx(fd, rel=2e-3, abs=1e-6 * fighter_result["design"]["w0"])


def test_extra_design_variable_reaches_bound_with_multiplier(fighter):
    # A higher takeoff CLmax shortens the takeoff run, so with takeoff active the optimizer pushes it to its bound.
    r = run(fighter, {"design_variables": [{"param": "aero.cl_max_takeoff", "lower": 1.6, "upper": 2.3}], "check_totals": False})
    assert r["design"]["design_variables"]["aero.cl_max_takeoff"] == pytest.approx(2.3, rel=1e-6)
    assert {"variable": "p__aero__cl_max_takeoff", "side": "upper"} in r["kkt"]["active_bounds"]
    assert r["kkt"]["satisfied"]
    base = run(fighter, {"check_totals": False, "sensitivities": False})
    assert r["design"]["w0"] < base["design"]["w0"]
    assert all(s["param"] != "aero.cl_max_takeoff" for s in r["sensitivities"])


@pytest.mark.parametrize("optimizer", ["COBYLA", "trust-constr"])
def test_other_scipy_optimizers_agree(fighter, fighter_result, optimizer):
    r = run(fighter, {"optimizer": optimizer, "check_totals": False, "sensitivities": False, "maxiter": 2000, "tol": 1e-10})
    assert r["design"]["w0"] == pytest.approx(fighter_result["design"]["w0"], rel=1e-4)


def test_blended_objective(fighter, fighter_result):
    fuel_only = run(fighter, {"objective": "fuel_weight", "check_totals": False, "sensitivities": False})
    blend = run(fighter, {"objective": {"takeoff_weight": 1.0, "fuel_weight": 1.0}, "check_totals": False, "sensitivities": False})
    assert fuel_only["design"]["fuel"] <= fighter_result["design"]["fuel"] * (1 + 1e-6)
    assert blend["design"]["w0"] >= fighter_result["design"]["w0"] * (1 - 1e-7)
    assert blend["design"]["fuel"] >= fuel_only["design"]["fuel"] * (1 - 1e-7)
    assert set(blend["design"]["objective"]) == {"takeoff_weight", "fuel_weight"}


def test_pareto_front_is_monotone(turboprop):
    p, _ = turboprop
    r = run(p, {"pareto": {"objectives": ["takeoff_weight", "installed"], "points": 6}, "check_totals": False, "sensitivities": False})
    pts = [q for q in r["pareto"]["points"] if q["feasible"]]
    assert len(pts) >= 5
    a = [q["takeoff_weight"] for q in pts]
    b = [q["installed"] for q in pts]
    assert all(x <= y * (1 + 1e-6) for x, y in zip(a, a[1:]))
    assert all(x >= y * (1 - 1e-6) for x, y in zip(b, b[1:]))


def test_parametric_study_is_consistent(turboprop):
    p, o = turboprop
    r = run(p, dict(o, multistart=0, check_totals=False, sensitivities=False))
    stall = r["parametric"][0]
    assert stall["param"] == "constraints.2.speed"
    w0 = [q["w0"] for q in stall["rows"]]
    assert all(x > y for x, y in zip(w0, w0[1:])), "higher allowed stall speed must give a lighter aircraft"
    base = next(q for q in stall["rows"] if abs(q["value"] - p["constraints"][2]["speed"]) < 1e-9)
    assert base["w0"] == pytest.approx(r["design"]["w0"], rel=1e-7)
    # The study must not leave the problem modified.
    assert r["design"]["w0"] == pytest.approx(run(p, {"check_totals": False, "sensitivities": False})["design"]["w0"], rel=1e-9)


def test_infeasible_requirements_raise(fighter):
    bad = set_param(fighter, "masses.engine_specific", 0.5)
    with pytest.raises(MdoError, match="no feasible point"):
        run(bad, {})


@pytest.mark.parametrize(
    "opts, message",
    [
        ({"optimizer": "magic"}, "optimizer must be"),
        ({"objective": "range"}, "unknown objective"),
        ({"nonsense": 1}, "unknown \\[mdo\\] option"),
        ({"design_variables": [{"param": "aero.zzz", "lower": 0, "upper": 1}]}, "design variable"),
        ({"design_variables": [{"param": "aero.cd0", "lower": 1, "upper": 0}]}, "lower < upper"),
        ({"pareto": {"objectives": ["takeoff_weight"]}}, "two different"),
        ({"parametric": [{"param": "nope", "values": [1]}]}, "parametric study"),
    ],
)
def test_option_validation(fighter, opts, message):
    with pytest.raises((ProjectError, ValueError), match=message):
        run(fighter, opts)


def _cli(*args, stdin=None):
    return subprocess.run([sys.executable, "-m", "acd_mdo", *args], cwd=ENGINE, input=stdin, capture_output=True, text=True, timeout=300)


def test_cli_file_mode_writes_reports(tmp_path):
    r = _cli(str(ROOT / "examples" / "turboprop_trainer.toml"), "--out", str(tmp_path), "--set", "multistart=2")
    assert r.returncode == 0, r.stderr
    assert "status OPTIMAL" in r.stdout
    for f in ("mdo.json", "mdo_report.html", "mdo_constraints.csv", "mdo_sensitivities.csv", "mdo_pareto.csv", "mdo_parametric.csv"):
        assert (tmp_path / f).stat().st_size > 0
    html = (tmp_path / "mdo_report.html").read_text(encoding="utf-8")
    for section in ("Design point", "Constraint diagram", "Constraint analysis", "Post-optimal sensitivities", "Pareto front", "Parametric study"):
        assert section in html


def test_cli_stdin_bridge_protocol(fighter):
    req = {"project": fighter, "options": {"check_totals": False}, "reference": None, "summary": True}
    r = _cli("--stdin", stdin=json.dumps(req))
    assert r.returncode == 0, r.stderr
    out = json.loads(r.stdout)
    assert out["status"] == "optimal" and "summary_text" in out
    bad = _cli("--stdin", stdin=json.dumps({"project": {"name": "x"}}))
    assert bad.returncode == 2
    assert "error" in json.loads(bad.stdout)


def test_cli_version():
    r = _cli("--version")
    assert r.returncode == 0
    assert "openmdao" in json.loads(r.stdout)


def test_result_is_strict_json(fighter_result):
    json.loads(json.dumps(fighter_result, allow_nan=False))
    assert np.isfinite(fighter_result["design"]["w0"])


def test_parallel_studies_match_serial(fighter):
    """Process-pool execution must give exactly the serial results."""
    opts = {
        "multistart": 4,
        "check_totals": False,
        "sensitivities": False,
        "parametric": [{"param": "constraints.0.distance", "values": ["1300 ft", "1700 ft", "2100 ft"]}],
    }
    serial = run(fighter, dict(opts, workers=1))
    par = run(fighter, dict(opts, workers=2))
    assert par["multistart"]["workers"] == 2
    assert [r["objective"] for r in par["multistart"]["runs"]] == pytest.approx([r["objective"] for r in serial["multistart"]["runs"]], rel=1e-12)
    assert [q["w0"] for q in par["parametric"][0]["rows"]] == pytest.approx([q["w0"] for q in serial["parametric"][0]["rows"]], rel=1e-12)


def test_cli_prints_on_legacy_windows_code_page():
    """Windows consoles default to cp1252, which has no λ or ²; the summary must still print."""
    import os

    env = dict(os.environ, PYTHONIOENCODING="cp1252")
    r = subprocess.run([sys.executable, "-m", "acd_mdo", str(ROOT / "examples" / "fighter.toml")], cwd=ENGINE, capture_output=True, env=env, timeout=300)
    assert r.returncode == 0, r.stderr.decode("utf-8", "replace")
    assert "λ" in r.stdout.decode("utf-8")


def test_pyoptsparse_optimizers_report_clear_error_or_work():
    import pytest

    from acd_mdo import optimize as opt

    caps = opt.capabilities()
    assert {"SLSQP", "COBYLA", "trust-constr"} <= set(caps["optimizers"])
    assert set(caps["optimizers"]) | set(caps["unavailable"]) == set(opt.SCIPY_OPTIMIZERS + opt.PYOPTSPARSE_OPTIMIZERS)
    for name in opt.PYOPTSPARSE_OPTIMIZERS:
        if name in caps["unavailable"]:
            with pytest.raises(opt.MdoError, match=f"optimizer {name} is not available"):
                opt._driver({"optimizer": name, "tol": 1e-6, "maxiter": 10})
            assert caps["unavailable"][name]
            assert "Windows" in str(opt.optimizer_status(name)) or "not usable" in str(opt.optimizer_status(name))
        else:
            opt._driver({"optimizer": name, "tol": 1e-6, "maxiter": 10})


def test_version_lists_capabilities(capsys):
    import json

    from acd_mdo.__main__ import main

    assert main(["--version"]) == 0
    assert "SLSQP" in json.loads(capsys.readouterr().out)["capabilities"]["optimizers"]


def test_doe_samples_design_space(fighter):
    r = run(fighter, {"check_totals": False, "sensitivities": False, "doe": {"method": "lhs", "samples": 24}})
    d = r["doe"]
    assert d["samples"] == 24 and len(d["rows"]) == 24
    assert d["feasible"] > 0 and d["best"]["feasible"]
    assert {e["param"] for e in d["effects"]} == {"ws", "loading"}
    for m in ("grid", "sobol", "random"):
        assert run(fighter, {"check_totals": False, "sensitivities": False, "doe": {"method": m, "samples": 16}})["doe"]["samples"] >= 9


def test_doe_rejects_bad_method(fighter):
    from acd_mdo.project import ProjectError

    with pytest.raises(ProjectError):
        run(fighter, {"doe": {"method": "nope"}})


def test_doe_over_project_parameters_and_csv(fighter):
    from acd_mdo import report

    spec = {"method": "lhs", "samples": 20, "parameters": [{"param": "aero.cd0", "lower": 0.02, "upper": 0.04}]}
    r = run(fighter, {"check_totals": False, "sensitivities": False, "doe": spec})
    d = r["doe"]
    assert [v["param"] for v in d["variables"]] == ["ws", "loading", "aero.cd0"]
    assert all(0.02 <= row["x"]["aero.cd0"] <= 0.04 for row in d["rows"])
    # The sampled parameter is a real input: it changes the objective, so it has a nonzero effect.
    assert abs(next(e for e in d["effects"] if e["param"] == "aero.cd0")["standardized_effect"]) > 0.01
    # ...and the optimum itself is untouched by it.
    base = run(fighter, {"check_totals": False, "sensitivities": False})
    assert abs(r["design"]["w0"] - base["design"]["w0"]) < 1e-6
    lines = report.doe_csv(r).strip().splitlines()
    assert len(lines) == 21 and lines[0].startswith("ws,loading,aero.cd0,takeoff_weight")


def test_doe_over_parametric_study(fighter):
    spec = {"method": "lhs", "samples": 12}
    r = run(
        fighter, {"check_totals": False, "sensitivities": False, "doe": spec, "parametric": [{"param": "aero.cd0", "lower": 0.02, "upper": 0.03, "points": 3}]}
    )
    rows = r["parametric"][0]["rows"]
    assert len(rows) == 3
    assert all(isinstance(row["doe"]["best"], (dict, type(None))) for row in rows)
    assert all(row["doe"]["samples"] == 12 and 0 <= row["doe"]["feasible"] <= 12 for row in rows)
    # Without a DOE the rows carry none.
    r2 = run(fighter, {"check_totals": False, "sensitivities": False, "parametric": [{"param": "aero.cd0", "lower": 0.02, "upper": 0.03, "points": 3}]})
    assert all("doe" not in row for row in r2["parametric"][0]["rows"])
