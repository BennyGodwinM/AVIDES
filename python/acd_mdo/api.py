"""Scripting API: load, size, analyse, optimize and sweep acd projects from Python.

Everything returns plain ``dict`` / ``list`` / ``float`` values (JSON-safe) so results can go straight into
``json``, ``csv``, pandas or a notebook::

    from acd_mdo import api

    proj = api.load_project("examples/fighter.toml", plugins=["my_plugin.py"])
    print(api.size(proj, ws=3500)["w0"])
    rows = api.sweep(proj, {"masses.payload": [1500, 1800, 2100]}, analysis="size", workers=4)
    api.to_csv(rows, "payload_sweep.csv")

Units: every number is SI (N/m2, kg, m, s) except where a result key says otherwise. Parameter paths are the
dotted names of :func:`acd_mdo.project.parameters`, e.g. ``aero.cd0`` or ``constraints.2.altitude``.

Interface stability: the names in ``__all__`` and the keys documented in the docs page "Scripting API and
plugins" are stable within a major version; other keys of result dicts may be added but not removed.
"""

from __future__ import annotations

import concurrent.futures as cf
import copy
import csv
import io
import itertools
import json
import math
import os
import shutil
import subprocess
from pathlib import Path

import numpy as np
import tomllib

from . import optimize as _opt
from . import physics as ph
from . import plugins
from .optimize import MdoError
from .plugins import PluginError
from .project import ProjectError, normalise, parameters, set_param

__all__ = [
    "Project",
    "load_project",
    "size",
    "analyze_constraints",
    "optimize",
    "sweep",
    "run_cli",
    "to_csv",
    "to_json",
    "flatten",
    "ProjectError",
    "MdoError",
    "PluginError",
    "plugins",
]


class Project:
    """A validated project plus its ``[mdo]`` options. ``project`` is the normalised SI dict used by the engine."""

    def __init__(self, project: dict, options: dict | None = None, source: str | None = None):
        self.project = project
        self.options = dict(options or {})
        self.source = source

    @property
    def name(self) -> str:
        return self.project["name"]

    def with_params(self, values: dict[str, float]) -> Project:
        """Copy with parameters replaced, e.g. ``{"aero.cd0": 0.022}``. Unknown or non-numeric paths raise ProjectError."""
        q = self.project
        for path, v in values.items():
            q = set_param(q, path, float(v))
        return Project(q, self.options, self.source)

    def parameters(self) -> dict[str, float]:
        return parameters(self.project)

    def __repr__(self) -> str:
        return f"Project({self.name!r})"

    # Convenience methods mirroring the module functions.
    def size(self, **kw):
        return size(self, **kw)

    def analyze_constraints(self, **kw):
        return analyze_constraints(self, **kw)

    def optimize(self, **kw):
        return optimize(self, **kw)

    def sweep(self, *a, **kw):
        return sweep(self, *a, **kw)


def load_project(source, *, plugins: list | None = None, options: dict | None = None) -> Project:
    """Load a project from a ``.toml``/``.json`` path, TOML text, a raw dict, or an existing :class:`Project`.

    ``plugins`` lists extra plugin files or folders, loaded together with the default plugin folders; the
    project selects them in ``[mdo.plugin]`` (see :mod:`acd_mdo.plugins`). ``options`` override ``[mdo]`` keys.
    """
    if isinstance(source, Project):
        proj = Project(source.project, {**source.options, **(options or {})}, source.source)
        if plugins:
            _load_plugins(proj, plugins)
        return proj
    src = None
    if isinstance(source, dict):
        raw = source.get("project", source) if "project" in source else source
        opts = dict(source.get("options") or source.get("mdo") or {})
        p = normalise({k: v for k, v in raw.items() if k != "options"})
        opts = {**opts, **dict(raw.get("mdo") or {})}
    elif isinstance(source, (str, os.PathLike)) and not (isinstance(source, str) and "\n" in source):
        from .project import load

        src = str(source)
        try:
            p, opts = load(source)
        except OSError as e:
            raise ProjectError(f"cannot read project {source}: {e}") from None
    elif isinstance(source, str):
        try:
            raw = tomllib.loads(source)
        except tomllib.TOMLDecodeError as e:
            raise ProjectError(f"project text is not valid TOML: {e}") from None
        p, opts = normalise(raw), dict(raw.get("mdo") or {})
    else:
        raise ProjectError(f"cannot load a project from {type(source).__name__}")
    proj = Project(p, {**opts, **(options or {})}, src)
    _load_plugins(proj, plugins)
    return proj


def _load_plugins(proj: Project, extra: list | None) -> None:
    cfg = dict(proj.options.get("plugin") or {})
    files = list(cfg.get("files", [])) + [str(f) for f in (extra or [])]
    if files or cfg:
        cfg["files"] = files
        proj.options["plugin"] = cfg
        proj.project, rest = plugins.apply(proj.project, {"plugin": cfg})
        proj.options.pop("plugin", None)
        proj.options.update(rest)
    elif not proj.project.get("plugin"):
        plugins.load()  # default folders, so a script can use registered names directly


def _proj(source) -> Project:
    return source if isinstance(source, Project) else load_project(source)


def _f(x):
    x = float(np.real(x))
    return x if math.isfinite(x) else None


def size(source, *, ws: float | None = None, loading: float | None = None) -> dict:
    """Size the aircraft at wing loading ``ws`` (N/m2) and thrust/power loading ``loading``.

    Defaults: ``ws`` is the best point of the constraint envelope for the project objective, ``loading`` is the
    envelope's required loading at ``ws``. Returns masses (kg), areas (m2), the driving constraint and ``ok``.
    """
    proj = _proj(source)
    p = proj.project
    if ws is None:
        o = _opt.resolve_options(p, {k: v for k, v in proj.options.items() if k in ("objective", "ws_bounds")})
        ws = _opt.starting_point(p, o)["ws"]
    req, driver, per = ph.envelope(p, float(ws))
    if loading is None:
        if req is None:
            raise MdoError(f"no loading satisfies every constraint at ws={ws:.6g} N/m2")
        loading = req
    s = ph.size(p, float(ws), float(loading))
    out = {k: (bool(v) if k == "ok" else _f(v)) for k, v in s.items()}
    out.update(ws=float(ws), loading=float(loading), required_loading=_f(req) if req is not None else None, driver=driver, axis=ph.axis_label(p["propulsion"]))
    return out


def analyze_constraints(source, *, ws_values=None, n: int = 50) -> dict:
    """Constraint analysis: required loading per constraint over a wing-loading range, the envelope and the cap.

    Returns ``{"axis", "ws", "envelope", "driver", "constraints": {name: [..]}, "ws_max": {name: value},
    "wing_loading_cap", "cap_driver"}``; ``None`` marks an impossible point.
    """
    proj = _proj(source)
    p = proj.project
    cap, cap_name = ph.wing_loading_cap(p)
    if ws_values is None:
        hi = min(p["sweep"]["ws_max"], cap) if math.isfinite(cap) else p["sweep"]["ws_max"]
        ws_values = np.linspace(p["sweep"]["ws_min"], max(hi, p["sweep"]["ws_min"] * 1.0001), int(n))
    ws_list = [float(w) for w in ws_values]
    cons: dict[str, list] = {}
    env, drv = [], []
    for w in ws_list:
        r, d, per = ph.envelope(p, w)
        env.append(r)
        drv.append(d)
        for name, v in per:
            cons.setdefault(name, []).append(v)
    aero = ph.effective_aero(p)
    ws_max = {}
    for c in p["constraints"]:
        if c["type"] in ph.WS_TYPES:
            ev = ph.evaluate(c, aero, p["propulsion"], 1.0, p["method"], p["layout"])
            ws_max[c["name"]] = None if ev.impossible else _f(ev.required)
    return {
        "axis": ph.axis_label(p["propulsion"]),
        "ws": ws_list,
        "envelope": env,
        "driver": drv,
        "constraints": cons,
        "ws_max": ws_max,
        "wing_loading_cap": _f(cap) if math.isfinite(cap) else None,
        "cap_driver": cap_name,
    }


def optimize(source, **options) -> dict:
    """Run the OpenMDAO optimizer. ``options`` are ``[mdo]`` keys (``optimizer``, ``multistart``, ``design_variables`` ...)."""
    proj = _proj(source)
    opts = {**proj.options, **options}
    return _opt.run(proj.project, opts)


# ---------------------------------------------------------------------------------------
# Sweeps


def _point(job: dict) -> dict:
    """Worker entry point: evaluate one sweep point. Module-level so it pickles for process pools."""
    for f in job.get("plugin_files", []):
        plugins.load_file(f)
    p = job["project"]
    try:
        if job["analysis"] == "optimize":
            r = _opt.run(p, dict(job["options"]))
            d = r["design"]
            return {"status": r["status"], "ws": d["ws"], "loading": d["loading"], "w0": d["w0"], "objective": d.get("objective"), "seconds": r["seconds"]}
        proj = Project(p, job["options"])
        return {"status": "ok", **size(proj, ws=job.get("ws"))}
    except (ProjectError, MdoError, PluginError, ValueError, ArithmeticError) as e:
        return {"status": "error", "error": str(e)}


def sweep(
    source,
    params: dict[str, list] | None = None,
    *,
    mode: str = "grid",
    analysis: str = "size",
    workers: int = 1,
    executor: str = "process",
    ws: float | None = None,
    options: dict | None = None,
) -> list[dict]:
    """Batch / parametric sweep over project parameters.

    ``params`` maps parameter paths to value lists. ``mode="grid"`` runs the Cartesian product, ``"zip"`` pairs
    the lists. ``analysis`` is ``"size"`` (envelope sizing, fast; at ``ws`` or the best envelope point) or
    ``"optimize"`` (full OpenMDAO run per point; ``options`` are extra ``[mdo]`` keys). ``workers`` > 1 runs points
    in parallel with ``concurrent.futures`` (``executor="process"``, default, or ``"thread"``). A point that
    fails gives ``{"status": "error", "error": ...}`` instead of aborting the batch. Rows keep input order and
    contain the swept values under their parameter paths.
    """
    proj = _proj(source)
    params = params or {}
    if analysis not in ("size", "optimize"):
        raise ValueError("analysis must be 'size' or 'optimize'")
    if mode not in ("grid", "zip"):
        raise ValueError("mode must be 'grid' or 'zip'")
    if executor not in ("process", "thread"):
        raise ValueError("executor must be 'process' or 'thread'")
    names = list(params)
    lists = [list(params[k]) for k in names]
    if mode == "zip":
        if len({len(x) for x in lists}) > 1:
            raise ValueError("mode='zip' needs lists of equal length")
        combos = list(zip(*lists)) if lists else [()]
    else:
        combos = list(itertools.product(*lists)) if lists else [()]
    files = (proj.project.get("plugin") or {}).get("files", [])
    opts = {**proj.options, **(options or {})}
    jobs = []
    for combo in combos:
        values = dict(zip(names, combo))
        jobs.append(
            {
                "project": proj.with_params(values).project if values else proj.project,
                "options": opts,
                "analysis": analysis,
                "ws": ws,
                "plugin_files": files,
                "values": values,
            }
        )
    workers = max(1, int(workers))
    if workers == 1 or len(jobs) < 2:
        results = [_point(j) for j in jobs]
    else:
        if executor == "process":
            import multiprocessing as mp

            pool = cf.ProcessPoolExecutor(max_workers=workers, mp_context=mp.get_context("spawn"))
        else:
            pool = cf.ThreadPoolExecutor(max_workers=workers)
        with pool:
            results = list(pool.map(_point, jobs))
    return [{**j["values"], **r} for j, r in zip(jobs, results)]


# ---------------------------------------------------------------------------------------
# Rust CLI


def run_cli(
    project_path, *, out=None, plugins: list | None = None, set_options: dict | None = None, acd: str | None = None, timeout: float | None = None
) -> dict:
    """Run ``acd mdo --json`` (the Rust front end, which calls this same engine) and return its result dict.

    ``acd`` is the executable (default: ``ACD_BIN``, then ``acd`` on PATH). The Rust path also runs the Rust
    solver as a reference first and rejects the project if the Rust parser does not know a field.
    """
    exe = acd or os.environ.get("ACD_BIN") or shutil.which("acd")
    if not exe:
        raise MdoError("the 'acd' executable was not found; set ACD_BIN or add it to PATH")
    cmd = [exe, "mdo", str(project_path), "--json"]
    if out:
        cmd += ["--out", str(out)]
    for f in plugins or []:
        cmd += ["--plugin", str(f)]
    for k, v in (set_options or {}).items():
        cmd += ["--set", f"{k}={json.dumps(v)}"]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    if r.returncode != 0:
        raise MdoError(f"acd mdo failed ({r.returncode}): {(r.stderr or r.stdout).strip()}")
    return json.loads(r.stdout)


# ---------------------------------------------------------------------------------------
# Output helpers


def flatten(row: dict, prefix: str = "") -> dict:
    """Flatten nested dicts to dotted keys; lists of scalars become ``;``-joined text, other lists stay JSON."""
    out = {}
    for k, v in row.items():
        key = f"{prefix}{k}"
        if isinstance(v, dict):
            out.update(flatten(v, key + "."))
        elif isinstance(v, (list, tuple)):
            out[key] = ";".join(str(x) for x in v) if all(not isinstance(x, (dict, list, tuple)) for x in v) else json.dumps(v)
        else:
            out[key] = v
    return out


def to_csv(rows, path=None) -> str:
    """Rows (a list of dicts, or one dict) as CSV text; also written to ``path`` when given."""
    rows = [rows] if isinstance(rows, dict) else list(rows)
    flat = [flatten(r) for r in rows]
    cols: list[str] = []
    for r in flat:
        cols.extend(k for k in r if k not in cols)
    buf = io.StringIO()
    w = csv.DictWriter(buf, fieldnames=cols, lineterminator="\n")
    w.writeheader()
    w.writerows(flat)
    text = buf.getvalue()
    if path is not None:
        Path(path).write_text(text, encoding="utf-8", newline="")
    return text


def to_json(obj, path=None, indent: int | None = 2) -> str:
    """JSON text of a result (NaN/inf become null); also written to ``path`` when given."""
    text = json.dumps(_opt._clean(copy.deepcopy(obj)), indent=indent)
    if path is not None:
        Path(path).write_text(text, encoding="utf-8")
    return text
