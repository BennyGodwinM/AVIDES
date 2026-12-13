"""Plugin SDK: register custom models with decorators, load them from user ``.py`` files.

A plugin is an ordinary Python file that imports this module (or ``acd_mdo.api``) and registers
callables::

    from acd_mdo.plugins import aero_model

    @aero_model("my_polar", params={"k1_scale": 1.0}, description="Scale the induced-drag factor")
    def my_polar(aero, project, params):
        return {"k1": aero["k1"] * params["k1_scale"]}

Four extension points exist (the SDK interface, version ``SDK_VERSION``):

``aero_model(aero, project, params) -> dict``
    Receives the effective polar (after layout, buildup, CFD and geometry) and returns the entries
    to override: any of ``cd0, k1, k2, cl_max_clean, cl_max_takeoff, cl_max_landing,
    delta_cd0_takeoff``.
``weight_model(w0, project, params) -> float``
    Empty-weight fraction ``We/W0`` at takeoff mass ``w0`` (kg). Replaces the statistical model; the
    wing and engine adjustments of the built-in models do not apply.
``constraint_kind(constraint, aero, propulsion, ws, params) -> float``
    Required thrust (or power) loading at wing loading ``ws`` (N/m2). ``constraint`` is the
    normalised constraint dict (``beta``, ``name``, ``params``).
``mission_segment(segment, aero, ws, beta, project, params) -> float | (float, float)``
    Weight fraction ``W_end/W_start`` of the segment, optionally with its L/D. ``beta`` is the
    weight fraction at the start of the segment.

``w0``, ``ws`` and returned values may be *complex numbers*: the optimizer differentiates the
model by complex step. Write the arithmetic with ``numpy`` functions or plain operators and do not
use ``abs()``, ``max()``, ``min()``, ``float()`` or ``if`` on the values (take ``.real`` for a
branch that does not change the derivative). Plugin parameters are fixed data, not optimization
variables.

Projects select plugins in the free-form ``[mdo.plugin]`` table, which the Rust parser passes
through untouched (see :func:`apply`).
"""

from __future__ import annotations

import importlib.util
import inspect
import math
import os
import sys
from pathlib import Path

SDK_VERSION = 1
KINDS = ("aero_model", "weight_model", "constraint_kind", "mission_segment")
AERO_KEYS = ("cd0", "k1", "k2", "cl_max_clean", "cl_max_takeoff", "cl_max_landing", "delta_cd0_takeoff")
_ARITY = {"aero_model": 3, "weight_model": 3, "constraint_kind": 5, "mission_segment": 6}
_ARGS = {
    "aero_model": "(aero, project, params)",
    "weight_model": "(w0, project, params)",
    "constraint_kind": "(constraint, aero, propulsion, ws, params)",
    "mission_segment": "(segment, aero, ws, beta, project, params)",
}


class PluginError(ValueError):
    """A plugin is missing, malformed or returned something the engine cannot use."""


_REGISTRY: dict[str, dict[str, dict]] = {k: {} for k in KINDS}
_LOADED: dict[str, float] = {}  # resolved path -> mtime
_CURRENT_FILE: list[str | None] = [None]


def _register(kind: str, name: str, params: dict | None, description: str):
    if not isinstance(name, str) or not name.isidentifier():
        raise PluginError(f"{kind} name must be a valid identifier, got {name!r}")
    defaults = dict(params or {})
    for k, v in defaults.items():
        if isinstance(v, bool) or not isinstance(v, (int, float)):
            raise PluginError(f"{kind} '{name}': default for parameter '{k}' must be a number, got {v!r}")

    def deco(fn):
        if not callable(fn):
            raise PluginError(f"{kind} '{name}': the decorated object is not callable")
        try:
            n = len(inspect.signature(fn).parameters)
        except (TypeError, ValueError):
            n = _ARITY[kind]
        if n != _ARITY[kind]:
            raise PluginError(f"{kind} '{name}' must accept {_ARGS[kind]}, but takes {n} argument(s)")
        old = _REGISTRY[kind].get(name)
        src = _CURRENT_FILE[0] or getattr(fn, "__module__", "?")
        if old is not None and old["source"] != src:
            raise PluginError(f"{kind} '{name}' is already registered by {old['source']}; {src} cannot register it again")
        _REGISTRY[kind][name] = {"fn": fn, "params": defaults, "description": description, "source": src}
        return fn

    return deco


def aero_model(name: str, *, params: dict | None = None, description: str = ""):
    """Register ``fn(aero, project, params) -> dict`` as a custom aerodynamic model."""
    return _register("aero_model", name, params, description)


def weight_model(name: str, *, params: dict | None = None, description: str = ""):
    """Register ``fn(w0, project, params) -> We/W0`` as a custom empty-weight model."""
    return _register("weight_model", name, params, description)


def constraint_kind(name: str, *, params: dict | None = None, description: str = ""):
    """Register ``fn(constraint, aero, propulsion, ws, params) -> required loading``."""
    return _register("constraint_kind", name, params, description)


def mission_segment(name: str, *, params: dict | None = None, description: str = ""):
    """Register ``fn(segment, aero, ws, beta, project, params) -> fraction`` as a mission segment."""
    return _register("mission_segment", name, params, description)


def registered() -> dict[str, dict[str, dict]]:
    """Plain description of everything registered: ``{kind: {name: {params, description, source}}}``."""
    return {k: {n: {x: v for x, v in e.items() if x != "fn"} for n, e in d.items()} for k, d in _REGISTRY.items()}


def clear() -> None:
    """Forget all plugins (tests)."""
    for d in _REGISTRY.values():
        d.clear()
    _LOADED.clear()


def get(kind: str, name: str) -> dict:
    d = _REGISTRY[kind]
    if name not in d:
        have = ", ".join(sorted(d)) or "none registered"
        raise PluginError(f"unknown {kind} '{name}' (registered: {have}). Load the plugin file with --plugin, ACD_PLUGIN_DIR or %APPDATA%/acd/plugins")
    return d[name]


# ---------------------------------------------------------------------------------------
# Discovery and loading


def default_dirs() -> list[Path]:
    """Plugin folders searched by default: ``ACD_PLUGIN_DIR`` (path-separated), ``%APPDATA%/acd/plugins``, ``~/.config/acd/plugins``."""
    dirs: list[Path] = []
    for d in os.environ.get("ACD_PLUGIN_DIR", "").split(os.pathsep):
        if d.strip():
            dirs.append(Path(d.strip()))
    if os.environ.get("APPDATA"):
        dirs.append(Path(os.environ["APPDATA"]) / "acd" / "plugins")
    dirs.append(Path.home() / ".config" / "acd" / "plugins")
    return dirs


def discover(extra: list | None = None) -> list[Path]:
    """All plugin ``.py`` files to load: default folders, ``ACD_PLUGINS`` (files), then ``extra`` files or folders."""
    files: list[Path] = []

    def add_dir(d: Path):
        if d.is_dir():
            files.extend(sorted(f for f in d.glob("*.py") if not f.name.startswith("_")))

    for d in default_dirs():
        add_dir(d)
    for f in os.environ.get("ACD_PLUGINS", "").split(os.pathsep):
        if f.strip():
            files.append(Path(f.strip()))
    for e in extra or []:
        e = Path(e)
        if e.is_dir():
            add_dir(e)
        elif e.suffix == ".py" or e.exists():
            files.append(e)
        else:
            raise PluginError(f"plugin path {e} does not exist")
    seen, out = set(), []
    for f in files:
        r = str(f.resolve())
        if r not in seen:
            seen.add(r)
            out.append(Path(r))
    return out


def load_file(path) -> None:
    """Import one plugin file, running its decorators. Reloads only if the file changed."""
    path = Path(path).resolve()
    if not path.is_file():
        raise PluginError(f"plugin file {path} does not exist")
    mtime = path.stat().st_mtime
    if _LOADED.get(str(path)) == mtime:
        return
    mod_name = f"acd_plugin_{abs(hash(str(path)))}"
    spec = importlib.util.spec_from_file_location(mod_name, path)
    if spec is None or spec.loader is None:
        raise PluginError(f"cannot import plugin {path}")
    mod = importlib.util.module_from_spec(spec)
    prev = _CURRENT_FILE[0]
    _CURRENT_FILE[0] = str(path)
    sys.modules[mod_name] = mod
    try:
        spec.loader.exec_module(mod)
    except PluginError as e:
        sys.modules.pop(mod_name, None)
        raise PluginError(f"{path.name}: {e}") from None
    except Exception as e:  # noqa: BLE001 - user code, report with the file name
        sys.modules.pop(mod_name, None)
        raise PluginError(f"plugin {path.name} failed to load: {type(e).__name__}: {e}") from e
    finally:
        _CURRENT_FILE[0] = prev
    _LOADED[str(path)] = mtime


def load(paths: list | None = None) -> list[str]:
    """Load default-folder plugins plus ``paths``; returns the resolved file names loaded."""
    files = discover(paths)
    for f in files:
        load_file(f)
    return [str(f) for f in files]


# ---------------------------------------------------------------------------------------
# Project selection ([mdo.plugin])

PLUGIN_KEYS = {"files", "aero_model", "weight_model", "constraints", "mission", "params"}


def _params(kind: str, name: str, given: dict | None, where: str) -> dict:
    spec = _REGISTRY[kind][name]["params"]
    given = dict(given or {})
    extra = sorted(set(given) - set(spec))
    if extra:
        raise PluginError(f"{where}: unknown parameter(s) {', '.join(extra)} for {kind} '{name}' (it declares: {', '.join(spec) or 'none'})")
    out = dict(spec)
    for k, v in given.items():
        if isinstance(v, bool) or not isinstance(v, (int, float)):
            raise PluginError(f"{where}: parameter '{k}' must be a number, got {v!r}")
        out[k] = float(v)
    return out


def apply(p: dict, opts: dict | None) -> tuple[dict, dict]:
    """Resolve the ``plugin`` option into project ``p``. Returns ``(project, options_without_plugin)``.

    ``[mdo.plugin]`` keys: ``files`` (extra plugin files/folders), ``aero_model`` and ``weight_model``
    (a registered name), ``params`` (``{name: {param: value}}`` for those two), and the arrays
    ``constraints`` (``{kind, name, beta, params}`` tables appended to the constraints) and ``mission``
    (``{kind, name, index, params}``; inserted before position ``index``, default at the end).
    """
    opts = dict(opts or {})
    cfg = opts.pop("plugin", None)
    files = load(list((cfg or {}).get("files", [])) if cfg else None)
    if not cfg:
        return p, opts
    if not isinstance(cfg, dict):
        raise PluginError("[mdo.plugin] must be a table")
    extra = sorted(set(cfg) - PLUGIN_KEYS)
    if extra:
        raise PluginError(f"[mdo.plugin]: unsupported key(s) {', '.join(extra)} (allowed: {', '.join(sorted(PLUGIN_KEYS))})")
    q = {**p, "constraints": [dict(c) for c in p["constraints"]], "mission": [dict(s) for s in p["mission"]]}
    sel: dict = {"files": files}
    gp = cfg.get("params") or {}
    for kind in ("aero_model", "weight_model"):
        if cfg.get(kind):
            name = str(cfg[kind])
            get(kind, name)
            sel[kind] = {"name": name, "params": _params(kind, name, gp.get(name), f"[mdo.plugin.params.{name}]")}
    if "weight_model" in sel:
        q["weight_model"] = {"kind": "plugin", "name": sel["weight_model"]["name"]}
    for i, c in enumerate(cfg.get("constraints") or []):
        name = str(c.get("kind", ""))
        get("constraint_kind", name)
        where = f"[mdo.plugin] constraints[{i}]"
        bad = sorted(set(c) - {"kind", "name", "beta", "params"})
        if bad:
            raise PluginError(f"{where}: unsupported key(s) {', '.join(bad)}")
        beta = float(c.get("beta", 1.0))
        if not 0 < beta <= 1.2:
            raise PluginError(f"{where}: unreasonable beta {beta}")
        q["constraints"].append(
            {
                "type": "plugin",
                "plugin": name,
                "name": str(c.get("name", name)),
                "beta": beta,
                "cdr": 0.0,
                "params": _params("constraint_kind", name, c.get("params"), where),
            }
        )
    for i, s in enumerate(cfg.get("mission") or []):
        name = str(s.get("kind", ""))
        get("mission_segment", name)
        where = f"[mdo.plugin] mission[{i}]"
        bad = sorted(set(s) - {"kind", "name", "index", "params"})
        if bad:
            raise PluginError(f"{where}: unsupported key(s) {', '.join(bad)}")
        seg = {"type": "plugin", "plugin": name, "name": str(s.get("name", name)), "params": _params("mission_segment", name, s.get("params"), where)}
        idx = int(s.get("index", len(q["mission"])))
        q["mission"].insert(max(0, min(idx, len(q["mission"]))), seg)
    q["plugin"] = sel
    return q, opts


def ensure(p: dict) -> dict:
    """Make sure the plugin files a project depends on are loaded (worker processes start empty)."""
    sel = p.get("plugin")
    if sel:
        for f in sel.get("files", []):
            load_file(f)
    return sel or {}


# ---------------------------------------------------------------------------------------
# Hooks called by physics.py (validated; errors name the plugin)


def _real(x) -> float:
    return float(x.real) if isinstance(x, complex) else float(x)


def _call(kind: str, name: str, *args):
    try:
        return _REGISTRY[kind][name]["fn"](*args)
    except PluginError:
        raise
    except Exception as e:  # noqa: BLE001 - user code
        raise PluginError(f"{kind} '{name}' raised {type(e).__name__}: {e}") from e


def _number(kind: str, name: str, what: str, v):
    try:
        r = _real(v)
    except (TypeError, ValueError):
        raise PluginError(f"{kind} '{name}': {what} must be a number, got {v!r}") from None
    if not math.isfinite(r):
        raise PluginError(f"{kind} '{name}': {what} is not finite ({r})")
    return v


def run_aero(p: dict, aero: dict) -> dict:
    sel = ensure(p).get("aero_model")
    if not sel:
        return aero
    name = sel["name"]
    new = _call("aero_model", name, dict(aero), p, dict(sel["params"]))
    if not isinstance(new, dict):
        raise PluginError(f"aero_model '{name}' must return a dict of overrides, got {type(new).__name__}")
    bad = sorted(set(new) - set(AERO_KEYS))
    if bad:
        raise PluginError(f"aero_model '{name}' returned unknown key(s) {', '.join(bad)} (allowed: {', '.join(AERO_KEYS)})")
    out = dict(aero)
    for k, v in new.items():
        out[k] = _number("aero_model", name, k, v)
    if _real(out["cd0"]) <= 0 or _real(out["k1"]) <= 0:
        raise PluginError(f"aero_model '{name}' produced cd0={_real(out['cd0'])}, k1={_real(out['k1'])}; both must be positive")
    return out


def empty_fraction(p: dict, model: dict, w0):
    """``(We/W0, d/dW0)`` for a plugin weight model; the derivative is a central difference."""
    sel = ensure(p).get("weight_model")
    if not sel:
        raise PluginError(f"weight_model '{model.get('name')}' needs its plugin file loaded")
    name = sel["name"]

    def f(w):
        v = _number("weight_model", name, "We/W0", _call("weight_model", name, w, p, dict(sel["params"])))
        if not 0 < _real(v) < 1:
            raise PluginError(f"weight_model '{name}' returned We/W0 = {_real(v)}; it must be between 0 and 1")
        return v

    val = f(w0)
    w = _real(w0)
    h = 1e-6 * w
    df = (_real(f(w + h)) - _real(f(w - h))) / (2 * h)
    return val, df


def run_constraint(c: dict, aero: dict, prop: dict, ws):
    name = c["plugin"]
    get("constraint_kind", name)
    v = _number("constraint_kind", name, "required loading", _call("constraint_kind", name, dict(c), dict(aero), dict(prop), ws, dict(c["params"])))
    if _real(v) < 0:
        raise PluginError(f"constraint_kind '{name}' returned a negative loading ({_real(v)})")
    return v


def run_segment(p: dict, s: dict, aero: dict, ws, beta):
    ensure(p)
    name = s["plugin"]
    get("mission_segment", name)
    r = _call("mission_segment", name, dict(s), dict(aero), ws, beta, p, dict(s["params"]))
    ld = None
    if isinstance(r, (tuple, list)):
        if len(r) != 2:
            raise PluginError(f"mission_segment '{name}' must return a fraction or (fraction, l_over_d)")
        r, ld = r
        _number("mission_segment", name, "L/D", ld)
    _number("mission_segment", name, "fraction", r)
    if not 0 < _real(r) <= 1:
        raise PluginError(f"mission_segment '{name}' returned fraction {_real(r)}; it must be in (0, 1]")
    return r, ld
