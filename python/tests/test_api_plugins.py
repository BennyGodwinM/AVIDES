"""Scripting API and plugin SDK."""

import json
import subprocess
import sys
import textwrap
from pathlib import Path

import pytest

from acd_mdo import api, plugins
from acd_mdo.plugins import PluginError

ROOT = Path(__file__).resolve().parents[2]
EXAMPLES = ROOT / "examples"
SCRIPTING = EXAMPLES / "scripting"


@pytest.fixture(autouse=True)
def _clean_registry(monkeypatch, tmp_path):
    monkeypatch.delenv("ACD_PLUGIN_DIR", raising=False)
    monkeypatch.delenv("ACD_PLUGINS", raising=False)
    monkeypatch.delenv("APPDATA", raising=False)
    monkeypatch.setenv("HOME", str(tmp_path / "home"))
    plugins.clear()
    yield
    plugins.clear()


def _write(tmp_path, name, body):
    f = tmp_path / name
    f.write_text(textwrap.dedent(body), encoding="utf-8")
    return f


def test_load_size_matches_engine():
    pr = api.load_project(EXAMPLES / "fighter.toml")
    r = api.size(pr, ws=3500.0)
    assert r["ok"] and r["w0"] > 0 and r["driver"]
    r2 = api.load_project(EXAMPLES / "fighter.toml").size(ws=3500.0, loading=r["required_loading"])
    assert r2["w0"] == pytest.approx(r["w0"])


def test_load_from_dict_and_toml_text():
    text = (EXAMPLES / "fighter.toml").read_text(encoding="utf-8")
    import tomllib

    a = api.load_project(text)
    b = api.load_project(tomllib.loads(text))
    assert api.size(a, ws=3500.0)["w0"] == pytest.approx(api.size(b, ws=3500.0)["w0"])


def test_bad_project_is_clear():
    with pytest.raises(api.ProjectError):
        api.load_project({"name": "x", "bogus": 1})
    with pytest.raises(api.ProjectError):
        api.load_project(EXAMPLES / "does_not_exist.toml")


def test_analyze_constraints():
    a = api.analyze_constraints(EXAMPLES / "fighter.toml", n=7)
    assert len(a["ws"]) == len(a["envelope"]) == 7
    assert a["ws_max"] and a["wing_loading_cap"] > 0
    assert all(len(v) == 7 for v in a["constraints"].values())


def test_optimize_returns_plain_json_dict():
    r = api.optimize(EXAMPLES / "fighter.toml")
    assert r["status"] in ("optimal", "feasible")
    json.loads(api.to_json(r))


def test_sweep_grid_zip_and_errors():
    pr = api.load_project(EXAMPLES / "fighter.toml")
    rows = api.sweep(pr, {"masses.payload": [1500.0, 1800.0], "aero.cd0": [0.02, 0.025]})
    assert len(rows) == 4 and rows[0]["masses.payload"] == 1500.0
    assert rows[1]["w0"] > rows[0]["w0"] or rows[1]["aero.cd0"] != rows[0]["aero.cd0"]
    z = api.sweep(pr, {"masses.payload": [1500.0, 1800.0], "aero.cd0": [0.02, 0.025]}, mode="zip")
    assert len(z) == 2
    with pytest.raises(ValueError):
        api.sweep(pr, {"masses.payload": [1.0], "aero.cd0": [1.0, 2.0]}, mode="zip")
    with pytest.raises(api.ProjectError):
        api.sweep(pr, {"aero.nope": [1.0]})
    bad = api.sweep(pr, {"masses.payload": [1800.0, 5.0e6]})
    assert bad[0]["status"] == "ok" and bad[1]["status"] in ("ok", "error")


def test_sweep_threads_match_serial():
    pr = api.load_project(EXAMPLES / "fighter.toml")
    p = {"masses.payload": [1500.0, 1800.0, 2100.0]}
    s = api.sweep(pr, p)
    t = api.sweep(pr, p, workers=3, executor="thread")
    assert [r["w0"] for r in s] == pytest.approx([r["w0"] for r in t])


def test_sweep_process_pool():
    pr = api.load_project(EXAMPLES / "fighter.toml")
    p = {"masses.payload": [1500.0, 1800.0]}
    assert [r["w0"] for r in api.sweep(pr, p, workers=2)] == pytest.approx([r["w0"] for r in api.sweep(pr, p)])


def test_csv_json_helpers(tmp_path):
    rows = [{"a": 1, "n": {"x": 2.0}, "l": [1, 2]}, {"a": 3, "extra": float("nan")}]
    text = api.to_csv(rows, tmp_path / "o.csv")
    assert text.splitlines()[0] == "a,n.x,l,extra"
    assert (tmp_path / "o.csv").read_text() == text
    assert json.loads(api.to_json(rows, tmp_path / "o.json"))[1]["extra"] is None


def test_example_plugin_registers_all_kinds():
    plugins.load([SCRIPTING / "example_plugin.py"])
    reg = plugins.registered()
    assert set(reg["aero_model"]) == {"riblet_drag"}
    assert "supercruise" in reg["constraint_kind"] and "combat_allowance" in reg["mission_segment"]
    assert "composite_airframe" in reg["weight_model"]


def test_example_project_uses_plugins_and_changes_result():
    base = api.load_project(EXAMPLES / "fighter.toml")
    plug = api.load_project(SCRIPTING / "fighter_plugin.toml", plugins=[SCRIPTING / "example_plugin.py"])
    p = plug.project
    assert p["weight_model"]["kind"] == "plugin"
    assert any(c["type"] == "plugin" for c in p["constraints"])
    assert any(s["type"] == "plugin" for s in p["mission"])
    assert api.size(plug, ws=3500.0)["w0"] != pytest.approx(api.size(base, ws=3500.0)["w0"])
    r = api.optimize(plug)
    assert r["status"] in ("optimal", "feasible")
    assert r["derivative_check"]["ok"] if "derivative_check" in r and "ok" in r["derivative_check"] else True


def test_plugin_aero_model_effect(tmp_path):
    f = _write(
        tmp_path,
        "p.py",
        """
        from acd_mdo.plugins import aero_model
        @aero_model("dbl", params={"f": 2.0})
        def dbl(aero, project, params):
            return {"cd0": aero["cd0"] * params["f"]}
        """,
    )
    from acd_mdo import physics as ph

    base = api.load_project(EXAMPLES / "fighter.toml")
    raw = base.project
    proj = api.load_project(EXAMPLES / "fighter.toml", plugins=[f], options={"plugin": {"aero_model": "dbl"}})
    assert ph.effective_aero(proj.project)["cd0"] == pytest.approx(2.0 * ph.effective_aero(raw)["cd0"])


def test_directory_and_env_discovery(tmp_path, monkeypatch):
    d = tmp_path / "plugs"
    d.mkdir()
    _write(d, "a.py", "from acd_mdo.plugins import mission_segment\n@mission_segment('m1')\ndef m1(s, a, ws, b, p, params):\n    return 0.99\n")
    _write(d, "_hidden.py", "raise RuntimeError('must not load')\n")
    monkeypatch.setenv("ACD_PLUGIN_DIR", str(d))
    plugins.load()
    assert "m1" in plugins.registered()["mission_segment"]


def test_errors_are_clear(tmp_path):
    with pytest.raises(PluginError, match="does not exist"):
        plugins.load([tmp_path / "missing.py"])
    bad = _write(tmp_path, "syntax.py", "def (:\n")
    with pytest.raises(PluginError, match="failed to load"):
        plugins.load_file(bad)
    arity = _write(tmp_path, "arity.py", "from acd_mdo.plugins import aero_model\n@aero_model('x')\ndef x(a):\n    return {}\n")
    with pytest.raises(PluginError, match=r"must accept \(aero, project, params\)"):
        plugins.load_file(arity)
    dup1 = _write(tmp_path, "d1.py", "from acd_mdo.plugins import mission_segment\n@mission_segment('same')\ndef f(s, a, ws, b, p, q):\n    return 1.0\n")
    dup2 = _write(tmp_path, "d2.py", "from acd_mdo.plugins import mission_segment\n@mission_segment('same')\ndef f(s, a, ws, b, p, q):\n    return 1.0\n")
    plugins.load_file(dup1)
    with pytest.raises(PluginError, match="already registered"):
        plugins.load_file(dup2)
    with pytest.raises(PluginError, match="unknown aero_model 'nope'"):
        api.load_project(EXAMPLES / "fighter.toml", options={"plugin": {"aero_model": "nope"}})


def test_return_value_validation(tmp_path):
    f = _write(
        tmp_path,
        "v.py",
        """
        from acd_mdo.plugins import aero_model, constraint_kind, mission_segment, weight_model
        @aero_model("badkey")
        def a(aero, project, params):
            return {"cdo": 1.0}
        @aero_model("neg")
        def b(aero, project, params):
            return {"cd0": -1.0}
        @mission_segment("bigfrac")
        def c(s, aero, ws, beta, project, params):
            return 1.5
        @weight_model("badw")
        def d(w0, project, params):
            return 2.0
        @constraint_kind("boom", params={"x": 1.0})
        def e(c, aero, prop, ws, params):
            raise RuntimeError("kaput")
        """,
    )
    for sel, msg in [
        ({"aero_model": "badkey"}, "unknown key"),
        ({"aero_model": "neg"}, "must be positive"),
        ({"mission": [{"kind": "bigfrac"}]}, "must be in"),
        ({"weight_model": "badw"}, "between 0 and 1"),
        ({"constraints": [{"kind": "boom"}]}, "kaput"),
    ]:
        proj = api.load_project(EXAMPLES / "fighter.toml", plugins=[f], options={"plugin": sel})
        with pytest.raises(PluginError, match=msg):
            api.optimize(proj)
    with pytest.raises(PluginError, match="unknown parameter"):
        api.load_project(EXAMPLES / "fighter.toml", plugins=[f], options={"plugin": {"constraints": [{"kind": "boom", "params": {"y": 1}}]}})
    with pytest.raises(PluginError, match="unsupported key"):
        api.load_project(EXAMPLES / "fighter.toml", plugins=[f], options={"plugin": {"aero": "x"}})


def test_cli_plugin_flag(tmp_path):
    cmd = [sys.executable, "-m", "acd_mdo", str(SCRIPTING / "fighter_plugin.toml"), "--plugin", str(SCRIPTING / "example_plugin.py"), "--json"]
    r = subprocess.run(cmd, capture_output=True, text=True, cwd=ROOT / "python")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout)["model"]["weight_model"] == "plugin"
    r = subprocess.run(cmd[:-3], capture_output=True, text=True, cwd=ROOT / "python")
    assert r.returncode == 2 and "unknown aero_model" in r.stderr


def test_run_cli_missing_binary(monkeypatch):
    monkeypatch.delenv("ACD_BIN", raising=False)
    monkeypatch.setenv("PATH", "")
    with pytest.raises(api.MdoError, match="not found"):
        api.run_cli(EXAMPLES / "fighter.toml")
