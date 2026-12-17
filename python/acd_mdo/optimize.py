"""Optimization runs and post-optimal constraint analysis.

``run(project, options)`` is the single entry point the CLI and the Rust bridge use. It:

1. finds a starting point on the Rust-style constraint envelope (grid scan),
2. solves the problem with an OpenMDAO driver (SciPy SLSQP by default; COBYLA, trust-constr,
   or pyOptSparse optimizers when installed),
3. optionally repeats from Latin-hypercube starts (multistart) and keeps the best,
4. analyses the optimum: active set, Lagrange multipliers (non-negative least squares on the
   KKT stationarity condition), KKT residuals, and post-optimal sensitivities of the objective
   to every project parameter (envelope theorem: df*/dp = df/dp + sum_i lambda_i dg_i/dp),
5. checks total derivatives against finite differences,
6. runs any requested Pareto (epsilon-constraint) and parametric (re-optimize per value) studies,
7. compares with the Rust engine's design point when the bridge supplies it.
"""

from __future__ import annotations

import atexit
import contextlib
import io
import math
import multiprocessing as mp
import os
import shutil
import sys
import tempfile
import time
import warnings
from concurrent.futures import ProcessPoolExecutor

import numpy as np
import openmdao
import openmdao.api as om
import scipy
from scipy.optimize import nnls
from scipy.stats import qmc

from . import physics as ph
from . import progress
from .model import (
    OBJ_SOURCE,
    SizingGroup,
    aux_labels,
    check_labels,
    objective_weights,
    stability_labels,
    thrust_constraints,
    wing_loading_constraints,
)
from .project import (
    ProjectError,
    input_name,
    normalise_check_constraints,
    normalise_cost,
    normalise_geometry,
    param_dim,
    param_label,
    parameters,
    set_param,
    with_params,
)
from .units import parse_quantity

SCIPY_OPTIMIZERS = ("SLSQP", "COBYLA", "trust-constr")
PYOPTSPARSE_OPTIMIZERS = ("IPOPT", "SNOPT", "SLSQP-pyoptsparse", "PSQP", "NSGA2", "ALPSO")
ACTIVE_TOL = 1e-4

PYOPTSPARSE_HELP = (
    "pyOptSparse is not installed. It is not on PyPI as a wheel and has no Windows build, so the Windows app does not ship it; "
    "install it from conda-forge (`conda install -c conda-forge pyoptsparse`, Linux/macOS) or build it from https://github.com/mdolab/pyoptsparse. "
    "SNOPT additionally needs a licensed SNOPT library built into pyOptSparse; IPOPT needs a pyOptSparse built with IPOPT. "
    "Use SLSQP (default), COBYLA or trust-constr otherwise."
)


def optimizer_status(name: str) -> str | None:
    """None when `name` can run now, otherwise the reason it cannot."""
    if name in SCIPY_OPTIMIZERS:
        return None
    try:
        import pyoptsparse
    except ImportError:
        return PYOPTSPARSE_HELP
    try:
        pyoptsparse.OPT(name.replace("-pyoptsparse", ""))
    except Exception as e:  # missing compiled library or licence
        return f"pyOptSparse is installed but optimizer {name} is not usable in this build ({str(e).splitlines()[0] if str(e) else type(e).__name__})"
    return None


def capabilities() -> dict:
    """Optimizers usable right now, with the reason for each one that is not."""
    status = {n: optimizer_status(n) for n in SCIPY_OPTIMIZERS + PYOPTSPARSE_OPTIMIZERS}
    return {
        "optimizers": [n for n, r in status.items() if r is None],
        "unavailable": {n: ("pyOptSparse not installed" if r == PYOPTSPARSE_HELP else r) for n, r in status.items() if r is not None},
    }


DEFAULTS = {
    "optimizer": "SLSQP",
    "tol": 1e-10,
    "maxiter": 300,
    "multistart": 0,
    "seed": 0,
    "check_totals": True,
    "sensitivities": True,
    "design_variables": [],
    "pareto": None,
    "parametric": [],
    "doe": None,
    "workers": 0,
}


DOE_METHODS = ("lhs", "sobol", "random", "grid")


class MdoError(RuntimeError):
    pass


# ---------------------------------------------------------------------------------------
# Options


def resolve_options(p: dict, raw: dict) -> dict:
    o = dict(DEFAULTS)
    unknown = set(raw) - set(DEFAULTS) - {"objective", "ws_bounds", "loading_bounds", "geometry", "cost", "check_constraints"}
    if unknown:
        raise ProjectError(f"unknown [mdo] option(s): {', '.join(sorted(unknown))}")
    o.update(raw)
    o.pop("geometry", None)
    o.pop("cost", None)
    o.pop("check_constraints", None)
    o["objective"] = objective_weights(raw.get("objective", p["objective"]))
    opt = str(o["optimizer"])
    if opt not in SCIPY_OPTIMIZERS + PYOPTSPARSE_OPTIMIZERS:
        raise ProjectError(f"optimizer must be one of {SCIPY_OPTIMIZERS + PYOPTSPARSE_OPTIMIZERS}")
    o["optimizer"] = opt
    o["tol"] = float(o["tol"])
    o["maxiter"] = int(o["maxiter"])
    o["multistart"] = int(o["multistart"])
    o["workers"] = int(o["workers"])
    allp = parameters(p)
    dvs = []
    for d in o["design_variables"]:
        path = d.get("param") if isinstance(d, dict) else None
        if path not in allp:
            raise ProjectError(f"design variable {d!r}: 'param' must be one of the project parameters")
        dim = param_dim(p, path)
        lo = parse_quantity(d["lower"], dim) if dim else float(d["lower"])
        hi = parse_quantity(d["upper"], dim) if dim else float(d["upper"])
        if not lo < hi:
            raise ProjectError(f"design variable '{path}' needs lower < upper")
        dvs.append({"param": path, "lower": lo, "upper": hi})
    o["design_variables"] = dvs
    if "ws_bounds" in raw:
        lo, hi = (parse_quantity(v, "wing_loading") for v in raw["ws_bounds"])
        o["ws_bounds"] = (lo, hi)
    else:
        o["ws_bounds"] = (p["sweep"]["ws_min"], p["sweep"]["ws_max"])
    if "loading_bounds" in raw:
        o["loading_bounds"] = tuple(float(v) for v in raw["loading_bounds"])
    pareto = o["pareto"]
    if pareto:
        objs = pareto.get("objectives")
        if not (isinstance(objs, list) and len(objs) == 2 and all(k in OBJ_SOURCE for k in objs) and objs[0] != objs[1]):
            raise ProjectError("pareto.objectives must be two different objective names")
        o["pareto"] = {"objectives": objs, "points": int(pareto.get("points", 11))}
    doe = o["doe"]
    if doe:
        method = str(doe.get("method", "lhs"))
        if method not in DOE_METHODS:
            raise ProjectError(f"doe.method must be one of {DOE_METHODS}")
        n = int(doe.get("samples", 50))
        if not 2 <= n <= 5000:
            raise ProjectError("doe.samples must be between 2 and 5000")
        extra = []
        for d in doe.get("parameters", []):
            path = d.get("param") if isinstance(d, dict) else None
            if path not in allp:
                raise ProjectError(f"doe parameter {d!r}: 'param' must be one of the project parameters")
            dim = param_dim(p, path)
            lo = parse_quantity(d["lower"], dim) if dim else float(d["lower"])
            hi = parse_quantity(d["upper"], dim) if dim else float(d["upper"])
            if not lo < hi:
                raise ProjectError(f"doe parameter '{path}' needs lower < upper")
            extra.append({"param": path, "lower": lo, "upper": hi})
        o["doe"] = {"method": method, "samples": n, "parameters": extra}
    studies = []
    for s in o["parametric"]:
        path = s.get("param")
        if path not in allp:
            raise ProjectError(f"parametric study {s!r}: 'param' must be one of the project parameters")
        dim = param_dim(p, path)
        if "values" in s:
            vals = [parse_quantity(v, dim) if dim else float(v) for v in s["values"]]
        else:
            lo = parse_quantity(s["lower"], dim) if dim else float(s["lower"])
            hi = parse_quantity(s["upper"], dim) if dim else float(s["upper"])
            vals = list(np.linspace(lo, hi, int(s.get("points", 9))))
        studies.append({"param": path, "values": vals})
    o["parametric"] = studies
    return o


# ---------------------------------------------------------------------------------------
# Starting point


def _blend(sized: dict, weights: dict, refs: dict) -> float:
    return sum(w * ph.objective_value(sized, k) / refs[k] for k, w in weights.items())


def scan(p: dict, n: int = 200, ws_bounds=None) -> list[dict]:
    """Rust-equivalent envelope scan: required loading and sizing at ``n`` wing loadings."""
    cap, _ = ph.wing_loading_cap(p)
    lo, hi = ws_bounds or (p["sweep"]["ws_min"], p["sweep"]["ws_max"])
    hi = min(hi, cap)
    hi = max(hi, lo * 1.0001)
    pts = []
    for ws in np.linspace(lo, hi, n):
        req, driver, per = ph.envelope(p, float(ws))
        sized = ph.size(p, float(ws), req) if req is not None else None
        pts.append({"ws": float(ws), "required": req, "driver": driver, "per": per, "sized": sized if sized and sized["ok"] else None})
    return pts


def check_requirements(p: dict) -> None:
    """Fail early, with a clear message, for conditions no design can meet."""
    aero = ph.effective_aero(p)
    for c in p["constraints"]:
        ev = ph.evaluate(c, aero, p["propulsion"], p["sweep"]["ws_min"], p["method"], p["layout"])
        if ev.kind == "max_ws" and ev.impossible:
            raise MdoError(
                f"constraint '{c['name']}': the {p['method']} method cannot meet this requirement (e.g. landing field too short for its approach-speed relation)"
            )
        if c["type"] in ph.THRUST_TYPES and c["type"] != "takeoff_roll" and "alpha" in ev.detail:
            if float(np.real(ev.detail["alpha"])) <= 0.0:
                raise MdoError(
                    f"constraint '{c['name']}': the engine model gives no thrust at this altitude and Mach (lapse {float(np.real(ev.detail['alpha'])):.3g})"
                )


def doe(p: dict, o: dict, prob: om.Problem, start: dict) -> dict:
    """Design of experiments: evaluate the model (no optimization) at sampled design points.

    Samples every design variable (wing loading, thrust/power loading and any extra
    ``design_variables``) inside its bounds and records the objective, the worst constraint
    violation and feasibility at each point, plus standardized linear main effects of every
    variable on the objective (a quick screening of which variables matter).
    """
    spec = o["doe"]
    n = spec["samples"]
    if spec["parameters"]:
        # Sample extra project parameters too: a problem that carries them as variables (never optimized here).
        o = dict(o, design_variables=o["design_variables"] + spec["parameters"])
        prob = build(p, o, start)
    dv_meta = prob.model.get_design_vars(recurse=True, use_prom_ivc=True)
    names = list(dv_meta)
    lo = np.array([float(np.ravel(dv_meta[k]["lower"])[0]) for k in names])
    hi = np.array([float(np.ravel(dv_meta[k]["upper"])[0]) for k in names])
    li = names.index("loading")
    hi[li] = min(hi[li], 1.5 * start["max_required"])
    d = len(names)
    label = {input_name(q["param"]): q["param"] for q in o["design_variables"]}
    show = [label.get(k, k) for k in names]
    if spec["method"] == "grid":
        per = max(2, int(round(n ** (1.0 / d))))
        axes = [np.linspace(0.0, 1.0, per)] * d
        U = np.array(np.meshgrid(*axes, indexing="ij")).reshape(d, -1).T
    elif spec["method"] == "sobol":
        U = qmc.Sobol(d=d, scramble=True, seed=o["seed"]).random(n)
    elif spec["method"] == "random":
        U = np.random.default_rng(o["seed"]).random((n, d))
    else:
        U = qmc.LatinHypercube(d=d, seed=o["seed"]).random(n)
    X = qmc.scale(U, lo, hi)
    keys = list(o["objective"])
    state = {k: _val(prob, k) for k in names}
    rows = []
    for i, x in enumerate(X):
        for k, v in zip(names, x):
            prob.set_val(k, float(v))
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                prob.run_model()
            viol = max_violation(prob, p)
            row = {
                "x": {k: float(v) for k, v in zip(show, x)},
                "objective": _val(prob, "objective"),
                "outputs": {k: _val(prob, OBJ_SOURCE[k]) for k in keys},
                "w0": _val(prob, "w0"),
                "violation": viol,
                "feasible": viol < 1e-6,
            }
        except Exception:  # noqa: BLE001 - a sample outside the model's validity is recorded, not fatal
            row = {"x": {k: float(v) for k, v in zip(show, x)}, "objective": None, "outputs": {}, "w0": None, "violation": None, "feasible": False}
        rows.append(row)
        progress.job_done(i + 1, len(X))
    _restore(prob, state)
    with contextlib.redirect_stdout(io.StringIO()):
        prob.run_model()
    ok = [r for r in rows if r["objective"] is not None and math.isfinite(r["objective"])]
    effects = []
    if len(ok) >= 3:
        Xo = np.array([[r["x"][k] for k in show] for r in ok])
        y = np.array([r["objective"] for r in ok])
        ys = y.std()
        for j, k in enumerate(show):
            sd = Xo[:, j].std()
            if sd > 0 and ys > 0:
                c = float(np.corrcoef(Xo[:, j], y)[0, 1])
                slope = float(np.polyfit(Xo[:, j], y, 1)[0] * sd / ys)
            else:
                c = slope = 0.0
            effects.append({"param": k, "correlation": c, "standardized_effect": slope})
        effects.sort(key=lambda e: -abs(e["standardized_effect"]))
    feas = [r for r in ok if r["feasible"]]
    best = min(feas, key=lambda r: r["objective"]) if feas else None
    return {
        "method": spec["method"],
        "samples": len(rows),
        "feasible": len(feas),
        "variables": [{"param": k, "lower": float(a), "upper": float(b)} for k, a, b in zip(show, lo, hi)],
        "best": best,
        "effects": effects,
        "rows": rows,
    }


def starting_point(p: dict, o: dict) -> dict:
    check_requirements(p)
    pts = scan(p, 200, o["ws_bounds"])
    ok = [q for q in pts if q["sized"] is not None]
    if not ok:
        raise MdoError("no feasible point on the constraint envelope; the requirements cannot all be met with this weight model")
    refs = {k: abs(ph.objective_value(ok[0]["sized"], k)) or 1.0 for k in OBJ_SOURCE}
    best = min(ok, key=lambda q: _blend(q["sized"], o["objective"], refs))
    refs = {k: abs(ph.objective_value(best["sized"], k)) or 1.0 for k in OBJ_SOURCE}
    max_req = max(q["required"] for q in pts if q["required"] is not None)
    return {"ws": best["ws"], "loading": best["required"], "sized": best["sized"], "refs": refs, "max_required": max_req, "scan": pts}


# ---------------------------------------------------------------------------------------
# Problem construction


_WORK_DIR: str | None = None


def _work_dir() -> str:
    """Private scratch folder for OpenMDAO's per-problem output (colouring files and so on)."""
    global _WORK_DIR
    if _WORK_DIR is None:
        _WORK_DIR = tempfile.mkdtemp(prefix="acd_mdo_")
        atexit.register(shutil.rmtree, _WORK_DIR, True)
    return _WORK_DIR


def _driver(o: dict):
    opt = o["optimizer"]
    if opt == "trust-constr":
        # OpenMDAO's trust-constr wrapper (3.4x) keeps only the last entry of each vector
        # constraint and returns infeasible points here, so this optimizer is driven directly
        # through SciPy by `_solve_direct`; the OpenMDAO driver is only a placeholder.
        return om.ScipyOptimizeDriver(optimizer="SLSQP", tol=o["tol"], maxiter=o["maxiter"], disp=False, singular_jac_behavior="ignore")
    if opt in SCIPY_OPTIMIZERS:
        d = om.ScipyOptimizeDriver(optimizer=opt, tol=o["tol"], maxiter=o["maxiter"], disp=False, singular_jac_behavior="ignore")
        return d
    reason = optimizer_status(opt)
    if reason:
        raise MdoError(f"optimizer {opt} is not available: {reason}")
    return om.pyOptSparseDriver(optimizer=opt.replace("-pyoptsparse", ""), print_results=False)


def build(p: dict, o: dict, start: dict, extra_constraints: dict | None = None) -> om.Problem:
    refs = start["refs"]
    prob = om.Problem(work_dir=_work_dir(), model=SizingGroup(project=p, weights=o["objective"], refs=refs, loading_ref=float(start["loading"])), reports=False)
    prob.driver = _driver(o)
    ws_lo, ws_hi = o["ws_bounds"]
    l_lo, l_hi = o.get("loading_bounds") or (1e-3 * start["max_required"], 3.0 * start["max_required"])
    m = prob.model
    m.add_design_var("ws", lower=ws_lo, upper=ws_hi, ref=start["ws"])
    m.add_design_var("loading", lower=l_lo, upper=l_hi, ref=start["loading"])
    for d in o["design_variables"]:
        ref = max(abs(d["lower"]), abs(d["upper"]))
        m.add_design_var(input_name(d["param"]), lower=d["lower"], upper=d["upper"], ref=ref)
    m.add_objective("objective")
    for name, n in (
        ("g_loading", len(thrust_constraints(p))),
        ("g_wing_loading", len(wing_loading_constraints(p))),
        ("g_aux", len(aux_labels(p))),
        ("g_check", len(check_labels(p))),
        ("g_stab", len(stability_labels(p))),
    ):
        if n:
            m.add_constraint(name, upper=0.0)
    m.add_constraint("denominator", lower=ph.DENOM_MIN * 1.001)
    for name, (lo, hi) in (extra_constraints or {}).items():
        m.add_constraint(name, lower=lo, upper=hi, ref=refs[_obj_key(name)] if _obj_key(name) else 1.0)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        prob.setup(force_alloc_complex=True, check=False)
    prob.set_val("ws", start["ws"])
    prob.set_val("loading", start["loading"])
    prob._acd_direct = "trust-constr" if o["optimizer"] == "trust-constr" else None
    with contextlib.redirect_stdout(io.StringIO()):
        prob.final_setup()
    return prob


def _obj_key(output: str) -> str | None:
    for k, v in OBJ_SOURCE.items():
        if v == output:
            return k
    return None


def _solve_direct(prob: om.Problem, method: str) -> dict:
    """Run a SciPy optimizer on the OpenMDAO model, using the model's analytic total derivatives.

    Uses the driver's design variables, objective and constraints (with their scaling), so it
    solves exactly the problem the OpenMDAO driver would.
    """
    from scipy.optimize import Bounds, NonlinearConstraint, minimize

    t0 = time.perf_counter()
    drv = prob.driver
    dvs = prob.model.get_design_vars(recurse=True, use_prom_ivc=True)
    cons = prob.model.get_constraints(recurse=True, use_prom_ivc=True)
    objs = list(prob.model.get_objectives(recurse=True, use_prom_ivc=True))
    names = list(dvs)
    ref = np.array([float(np.ravel(dvs[n]["ref"])[0]) if dvs[n]["ref"] is not None else 1.0 for n in names])
    lo = np.array([float(np.ravel(dvs[n]["lower"])[0]) for n in names]) / ref
    hi = np.array([float(np.ravel(dvs[n]["upper"])[0]) for n in names]) / ref
    cnames = list(cons)
    clo = np.concatenate(
        [
            np.full(
                cons[c]["size"], -np.inf if cons[c]["lower"] is None or np.all(np.ravel(cons[c]["lower"]) < -1e29) else float(np.ravel(cons[c]["lower"])[0])
            )
            for c in cnames
        ]
    )
    chi = np.concatenate(
        [
            np.full(cons[c]["size"], np.inf if cons[c]["upper"] is None or np.all(np.ravel(cons[c]["upper"]) > 1e29) else float(np.ravel(cons[c]["upper"])[0]))
            for c in cnames
        ]
    )
    cref = np.concatenate([np.full(cons[c]["size"], float(np.ravel(cons[c]["ref"])[0]) if cons[c]["ref"] is not None else 1.0) for c in cnames])
    cache = {}

    def evaluate(x):
        key = tuple(np.round(x, 15))
        if cache.get("key") != key:
            for n, v, r in zip(names, x, ref):
                prob.set_val(n, v * r)
            with contextlib.redirect_stdout(io.StringIO()):
                prob.run_model()
            J = prob.compute_totals(of=objs + cnames, wrt=names, return_format="dict")
            f = _val(prob, objs[0])
            g = np.concatenate([_vec(prob, c) for c in cnames]) / cref
            gf = np.array([float(np.ravel(J[objs[0]][n])[0]) for n in names]) * ref
            Jg = np.vstack([np.column_stack([np.asarray(J[c][n]).reshape(cons[c]["size"], -1)[:, 0] for n in names]) for c in cnames]) * ref / cref[:, None]
            cache.update(key=key, f=f, g=g, gf=gf, Jg=Jg)
        return cache

    x0 = np.array([_val(prob, n) for n in names]) / ref
    x0 = np.clip(x0, lo, hi)
    nl = NonlinearConstraint(lambda x: evaluate(x)["g"], clo / cref, chi / cref, jac=lambda x: evaluate(x)["Jg"])
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        res = minimize(
            lambda x: evaluate(x)["f"],
            x0,
            jac=lambda x: evaluate(x)["gf"],
            method=method,
            bounds=Bounds(lo, hi),
            constraints=[nl],
            options={"maxiter": drv.options["maxiter"], "gtol": drv.options["tol"], "xtol": drv.options["tol"]},
        )
    evaluate(res.x)
    return {"success": bool(res.success), "iterations": int(getattr(res, "nit", 0)), "message": str(res.message), "seconds": time.perf_counter() - t0}


def _solve(prob: om.Problem) -> dict:
    if getattr(prob, "_acd_direct", None):
        return _solve_direct(prob, prob._acd_direct)
    t0 = time.perf_counter()
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()):
        warnings.simplefilter("ignore")
        res = prob.run_driver()
    success = bool(res.success) if hasattr(res, "success") else not res
    return {
        "success": success,
        "iterations": int(getattr(prob.driver, "iter_count", 0)),
        "message": str(getattr(getattr(prob.driver, "result", None), "message", "")),
        "seconds": time.perf_counter() - t0,
    }


def _solve_robust(prob: om.Problem, p: dict, tries: int = 2) -> dict:
    """Solve, then warm-restart from the end point while the result is unconverged or infeasible.

    SLSQP can stall just short of its tolerance on the nonconvex geometry problems (the path
    depends on the variable ordering inside OpenMDAO, which varies between processes); a restart
    from the stalled point re-linearises and normally finishes in a few iterations.
    """
    sol = _solve(prob)
    for _ in range(tries):
        if sol["success"] and max_violation(prob, p) <= 1e-8:
            break
        again = _solve(prob)
        sol = {
            **again,
            "iterations": sol["iterations"] + again["iterations"],
            "seconds": sol["seconds"] + again["seconds"],
            "restarts": sol.get("restarts", 0) + 1,
        }
    return sol


def _val(prob, name) -> float:
    return float(np.asarray(prob.get_val(name)).ravel()[0])


def _vec(prob, name) -> np.ndarray:
    return np.asarray(prob.get_val(name), dtype=float).ravel()


def max_violation(prob: om.Problem, p: dict) -> float:
    v = 0.0
    if thrust_constraints(p):
        v = max(v, float(np.max(_vec(prob, "g_loading"))))
    if wing_loading_constraints(p):
        v = max(v, float(np.max(_vec(prob, "g_wing_loading"))))
    if aux_labels(p):
        v = max(v, float(np.max(_vec(prob, "g_aux"))))
    if check_labels(p):
        v = max(v, float(np.max(_vec(prob, "g_check"))))
    if stability_labels(p):
        v = max(v, float(np.max(_vec(prob, "g_stab"))))
    v = max(v, ph.DENOM_MIN * 1.001 - _val(prob, "denominator"))
    return max(v, 0.0)


# ---------------------------------------------------------------------------------------
# Post-optimal analysis


def _constraint_rows(p: dict, prob: om.Problem):
    """(label, kind, output name, index, sign, g value) for every inequality, in g<=0 form."""
    rows = []
    for k, i in enumerate(thrust_constraints(p)):
        rows.append((p["constraints"][i]["name"], "loading", "g_loading", k, 1.0, _vec(prob, "g_loading")[k]))
    for k, j in enumerate(wing_loading_constraints(p)):
        rows.append((p["constraints"][j]["name"], "wing_loading", "g_wing_loading", k, 1.0, _vec(prob, "g_wing_loading")[k]))
    for k, (i, lab) in enumerate(aux_labels(p)):
        rows.append((f"{p['constraints'][i]['name']} [{lab.replace('_', ' ')}]", "reachability", "g_aux", k, 1.0, _vec(prob, "g_aux")[k]))
    for k, lab in enumerate(check_labels(p)):
        rows.append((lab, "check", "g_check", k, 1.0, _vec(prob, "g_check")[k]))
    for k, lab in enumerate(stability_labels(p)):
        rows.append((lab, "check", "g_stab", k, 1.0, _vec(prob, "g_stab")[k]))
    d = _val(prob, "denominator")
    rows.append(("weight closure", "closure", "denominator", 0, -1.0, (ph.DENOM_MIN * 1.001 - d)))
    return rows


def analyse(p: dict, o: dict, prob: om.Problem, start: dict) -> dict:
    dv_meta = prob.model.get_design_vars(recurse=True, use_prom_ivc=True)
    dv_names = list(dv_meta)
    dv_vals = {n: _val(prob, n) for n in dv_names}
    rows = _constraint_rows(p, prob)
    of = ["objective"] + sorted({r[2] for r in rows})
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        J = prob.compute_totals(of=of, wrt=dv_names, return_format="dict")

    # Gradients in variable-scaled space (x / ref) for conditioning.
    scale = np.array([abs(dv_meta[n]["ref"]) if dv_meta[n]["ref"] is not None else 1.0 for n in dv_names], dtype=float)
    scale = np.where(scale > 0, scale, 1.0)

    def grad(of_name, idx, sign=1.0):
        return (
            sign
            * np.array(
                [
                    np.asarray(J[of_name][n]).reshape(-1, 1)[idx, 0] if np.asarray(J[of_name][n]).size > 1 else float(np.asarray(J[of_name][n]).ravel()[0])
                    for n in dv_names
                ]
            )
            * scale
        )

    gf = grad("objective", 0)
    active = [r for r in rows if r[5] > -ACTIVE_TOL]
    cols, labels = [], []
    for r in active:
        cols.append(grad(r[2], r[3], r[4]))
        labels.append(("constraint", r[0]))
    bounds = []
    for k, n in enumerate(dv_names):
        lo, hi = dv_meta[n]["lower"], dv_meta[n]["upper"]
        x = dv_vals[n]
        tol = ACTIVE_TOL * max(1.0, abs(x))
        e = np.zeros(len(dv_names))
        if hi is not None and x >= float(np.ravel(hi)[0]) - tol:
            e[k] = 1.0
            cols.append(e.copy())
            labels.append(("upper bound", n))
            bounds.append((n, "upper"))
        if lo is not None and x <= float(np.ravel(lo)[0]) + tol:
            e[k] = -1.0
            cols.append(e.copy())
            labels.append(("lower bound", n))
            bounds.append((n, "lower"))
    if cols:
        A = np.column_stack(cols)
        lam, _ = nnls(A, -gf)
        resid = gf + A @ lam
    else:
        lam = np.zeros(0)
        resid = gf
    gnorm = float(np.linalg.norm(gf)) or 1.0
    lam_by = {labels[i]: float(lam[i]) for i in range(len(labels))}

    # Physical scale of the objective: f_phys = f * ref / weight for a single objective.
    weights = o["objective"]
    single = len(weights) == 1
    phys = (start["refs"][next(iter(weights))] / next(iter(weights.values()))) if single else 1.0

    table = []
    for r in rows:
        lm = lam_by.get(("constraint", r[0]), 0.0)
        entry = {
            "name": r[0],
            "kind": r[1],
            "g": float(r[5]),
            "active": bool(r[5] > -ACTIVE_TOL),
            "multiplier": lm * phys,
        }
        table.append(entry)
    # Required loading and ceiling values for the readable table.
    for k, i in enumerate(thrust_constraints(p)):
        name = p["constraints"][i]["name"]
        for e in table:
            if e["name"] == name and e["kind"] == "loading":
                e["required"] = float(_vec(prob, "required")[k])
                e["margin_percent"] = 100.0 * (_val(prob, "loading") - e["required"]) / e["required"] if e["required"] > 0 else None
    for k, j in enumerate(wing_loading_constraints(p)):
        name = p["constraints"][j]["name"]
        for e in table:
            if e["name"] == name and e["kind"] == "wing_loading":
                e["ws_max"] = float(_vec(prob, "ws_max")[k])
                e["margin_percent"] = -100.0 * e["g"] / (1.0 + e["g"])

    for k, lab in enumerate(check_labels(p)):
        for e in table:
            if e["name"] == lab and e["kind"] == "check":
                e["ws_max"] = float(_vec(prob, "ws_max_check")[k])
                e["margin_percent"] = -100.0 * e["g"] / (1.0 + e["g"])
    for lab in stability_labels(p):
        for e in table:
            if e["name"] == lab and e["kind"] == "check":
                e["margin_percent"] = -100.0 * e["g"]  # relative margin of `value / bound - 1`, no W/S ceiling

    feas = max_violation(prob, p)
    comp = float(max((abs(lam[i] * rows_g) for i, rows_g in enumerate([r[5] for r in active])), default=0.0))
    kkt = {
        "stationarity": float(np.linalg.norm(resid)) / gnorm,
        "max_violation": feas,
        "complementarity": comp,
        "active_bounds": [{"variable": n, "side": s} for n, s in bounds],
        "satisfied": bool(np.linalg.norm(resid) / gnorm < 1e-3 and feas < 1e-6),
    }

    out = {"constraints": table, "kkt": kkt, "objective_scale": phys}
    if o["sensitivities"]:
        out["sensitivities"] = sensitivities(p, o, prob, active, lam[: len(active)], phys)
    return out


def sensitivities(p, o, prob, active, lam, phys) -> list[dict]:
    """Post-optimal df*/dp for every parameter that is not a design variable."""
    dvp = {d["param"] for d in o["design_variables"]}
    allp = {k: v for k, v in parameters(p).items() if k not in dvp}
    wrt = [input_name(k) for k in allp]
    of = ["objective"] + sorted({r[2] for r in active})
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        J = prob.compute_totals(of=of, wrt=wrt, return_format="dict")
    f_star = _val(prob, "objective") * phys
    out = []
    for path, v in allp.items():
        n = input_name(path)
        d = float(np.ravel(J["objective"][n])[0])
        for li, r in zip(lam, active):
            col = np.ravel(J[r[2]][n])
            d += li * r[4] * float(col[r[3]] if col.size > 1 else col[0])
        d *= phys
        out.append(
            {
                "param": path,
                "label": param_label(p, path),
                "value": v,
                "derivative": d,
                "elasticity": d * v / f_star if f_star else None,
            }
        )
    out.sort(key=lambda e: -abs(e["elasticity"] or 0.0))
    return out


def derivative_check(prob: om.Problem, p: dict) -> dict:
    of = ["objective", "w0"]
    if thrust_constraints(p):
        of.append("g_loading")
    if wing_loading_constraints(p):
        of.append("g_wing_loading")
    if check_labels(p):
        of.append("g_check")
    if stability_labels(p):
        of.append("g_stab")
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()):
        warnings.simplefilter("ignore")
        data = prob.check_totals(of=of, method="fd", form="central", step=1e-6, step_calc="rel_avg", out_stream=None, compact_print=True)
    worst_rel, worst_abs, worst = 0.0, 0.0, None
    for key, d in data.items():
        a = np.asarray(d["J_fwd"], dtype=float)
        f = np.asarray(d["J_fd"], dtype=float)
        err = float(np.max(np.abs(a - f))) if a.size else 0.0
        mag = float(np.max(np.abs(f))) if f.size else 0.0
        rel = err / mag if mag > 1e-12 else err
        if rel > worst_rel:
            worst_rel, worst = rel, f"d {key[0]} / d {key[1]}"
        worst_abs = max(worst_abs, err)
    return {
        "method": "central finite difference",
        "max_relative_error": worst_rel,
        "max_absolute_error": worst_abs,
        "worst": worst,
        "pairs": len(data),
        "ok": worst_rel < 1e-4,
    }


# ---------------------------------------------------------------------------------------
# Result extraction


def design_point(prob: om.Problem, p: dict, o: dict) -> dict:
    d = {
        "ws": _val(prob, "ws"),
        "loading": _val(prob, "loading"),
        "objective": None,
        "w0": _val(prob, "w0"),
        "payload": p["masses"]["payload"],
        "fuel": _val(prob, "fuel"),
        "wing": _val(prob, "wing"),
        "engine": _val(prob, "engine"),
        "fixed": _val(prob, "fixed"),
        "lift_system": _val(prob, "lift_system"),
        "growth": _val(prob, "growth"),
        "empty": _val(prob, "empty"),
        "wing_area": _val(prob, "wing_area"),
        "installed": _val(prob, "installed"),
        "cost": _val(prob, "cost"),
        "fuel_fraction": _val(prob, "fuel_fraction"),
        "design_variables": {dv["param"]: _val(prob, input_name(dv["param"])) for dv in o["design_variables"]},
    }
    w = o["objective"]
    d["objective"] = {k: d[OBJ_SOURCE[k]] for k in w}
    if p.get("geometry"):
        q = with_params(p, {k: float(v) for k, v in d["design_variables"].items()})
        g, ae = q["geometry"], ph.effective_aero(q)
        d["geometry"] = {
            "aspect_ratio": g["aspect_ratio"],
            "sweep": g["sweep"],
            "thickness": g["thickness"],
            "wing_area": d["wing_area"],
            "span": math.sqrt(g["aspect_ratio"] * d["wing_area"]),
            "cd0": float(np.real(ae["cd0"])),
            "k1": float(np.real(ae["k1"])),
            "cl_max_clean": float(np.real(ae["cl_max_clean"])),
            "wing_mass_factor": float(np.real(ph.wing_mass_factor(q))),
        }
    segs = []
    fr = _vec(prob, "segment_fraction")
    ld = _vec(prob, "segment_l_over_d")
    for k, s in enumerate(p["mission"]):
        segs.append({"name": s["name"], "fraction": float(fr[k]), "l_over_d": float(ld[k]) if s["type"] in ("cruise", "loiter") else None})
    d["mission"] = segs
    return d


def _project_at(p: dict, prob: om.Problem, o: dict) -> dict:
    q = p
    for dv in o["design_variables"]:
        q = set_param(q, dv["param"], _val(prob, input_name(dv["param"])))
    return q


# ---------------------------------------------------------------------------------------
# Studies


def _restore(prob, state):
    for n, v in state.items():
        prob.set_val(n, v)


# Studies are many independent optimizations, so they run in parallel worker processes
# (OpenMDAO problems are not thread-safe and the GIL would serialise threads anyway). Each
# job rebuilds its own problem; results are identical to a serial run.


def _job(job: dict) -> dict:
    """Run one optimization described by a picklable job dict (worker-process entry point)."""
    warnings.simplefilter("ignore")
    p, o, start = job["project"], job["options"], job["start"]
    prob = build(p, o, start, extra_constraints=job.get("extra"))
    for name, v in (job.get("x0") or {}).items():
        prob.set_val(name, v)
    r = _solve(prob)
    viol = max_violation(prob, p)
    names = list(prob.model.get_design_vars(recurse=True, use_prom_ivc=True))
    return {
        "success": r["success"],
        "feasible": viol < 1e-6,
        "objective": _val(prob, "objective"),
        "x": {k: _val(prob, k) for k in names},
        "outputs": {k: _val(prob, v) for k, v in OBJ_SOURCE.items()},
        "w0": _val(prob, "w0"),
        "ws": _val(prob, "ws"),
        "loading": _val(prob, "loading"),
        "active": [row[0] for row in _constraint_rows(p, prob) if row[5] > -ACTIVE_TOL],
    }


# Starting a worker process costs about a second (interpreter plus OpenMDAO import) while one
# optimization of this model takes about 0.1 s, so with `workers = 0` (auto) the pool is only
# used for batches large enough to win. `workers = N` forces N processes.
AUTO_PARALLEL_MIN_JOBS = 48


def workers_for(o: dict, n_jobs: int) -> int:
    w = int(o.get("workers", 0))
    if w <= 0:
        if n_jobs < AUTO_PARALLEL_MIN_JOBS:
            return 1
        w = os.cpu_count() or 1
    if sys.platform == "win32":
        w = min(w, 61)  # ProcessPoolExecutor rejects max_workers > 61 on Windows
    return max(1, min(w, n_jobs))


def run_jobs(jobs: list[dict], o: dict) -> list[dict]:
    """Run jobs in a process pool (or serially when that is faster), preserving order."""
    n = workers_for(o, len(jobs))
    out = []
    if n <= 1 or len(jobs) < 2:
        for j in jobs:
            out.append(_job(j))
            progress.job_done(len(out), len(jobs))
        return out
    ctx = mp.get_context("spawn")  # same behaviour on Windows, macOS and Linux
    pool = ProcessPoolExecutor(max_workers=n, mp_context=ctx)
    try:
        for r in pool.map(_job, jobs, chunksize=1 if progress.enabled() else max(1, len(jobs) // (4 * n))):
            out.append(r)
            progress.job_done(len(out), len(jobs))
    except BaseException:
        pool.shutdown(wait=False, cancel_futures=True)
        # Stop running workers now: on cancel or error nothing they compute is wanted, and a worker that outlives
        # this process keeps the parent's stdout/stderr pipes open, which would block the caller reading them.
        for proc in list(getattr(pool, "_processes", {}).values()):
            try:
                proc.terminate()
            except Exception:  # noqa: BLE001 - best effort during unwinding
                pass
        raise
    pool.shutdown()
    return out


def multistart(p, o, prob, start, best) -> dict:
    n = o["multistart"]
    dv_meta = prob.model.get_design_vars(recurse=True, use_prom_ivc=True)
    names = list(dv_meta)
    lo = np.array([float(np.ravel(dv_meta[k]["lower"])[0]) for k in names])
    hi = np.array([float(np.ravel(dv_meta[k]["upper"])[0]) for k in names])
    # Loading bounds are wide; sample them on the envelope's scale instead.
    li = names.index("loading")
    hi[li] = min(hi[li], 1.5 * start["max_required"])
    sampler = qmc.LatinHypercube(d=len(names), seed=o["seed"])
    X = qmc.scale(sampler.random(n), lo, hi)
    jobs = [{"project": p, "options": o, "start": start, "x0": dict(zip(names, map(float, x)))} for x in X]
    results = run_jobs(jobs, o)
    runs = []
    best_state = {k: _val(prob, k) for k in names}
    best_f = best["objective"]
    for x, r in zip(X, results):
        runs.append({"start": dict(zip(names, map(float, x))), "objective": r["objective"], "feasible": r["feasible"], "success": r["success"], "end": r["x"]})
        if r["feasible"] and r["objective"] < best_f - 1e-12:
            best_f, best_state = r["objective"], r["x"]
    _restore(prob, best_state)
    with contextlib.redirect_stdout(io.StringIO()):
        prob.run_model()
    feas = [r["objective"] for r in runs if r["feasible"]]
    distinct = []
    for f in sorted(feas):
        if not distinct or abs(f - distinct[-1]) > 1e-5 * max(1.0, abs(f)):
            distinct.append(f)
    return {
        "starts": n,
        "feasible": len(feas),
        "distinct_optima": len(distinct),
        "spread": (max(feas) - min(feas)) if feas else None,
        "workers": workers_for(o, n),
        "runs": runs,
    }


def pareto(p: dict, o: dict, start: dict) -> list[dict]:
    a, b = o["pareto"]["objectives"]
    npts = o["pareto"]["points"]
    oa = dict(o, objective={a: 1.0}, multistart=0)
    ob = dict(o, objective={b: 1.0}, multistart=0)
    ends = run_jobs([{"project": p, "options": oa, "start": start}, {"project": p, "options": ob, "start": start}], dict(o, workers=1))
    b_hi = ends[0]["outputs"][b]
    b_lo = ends[1]["outputs"][b]
    eps_list = [float(e) for e in np.linspace(b_hi, b_lo, npts)]
    jobs = [{"project": p, "options": oa, "start": start, "extra": {OBJ_SOURCE[b]: (None, eps)}} for eps in eps_list]
    front = []
    for eps, r in zip(eps_list, run_jobs(jobs, o)):
        front.append(
            {
                "epsilon": eps,
                a: r["outputs"][a],
                b: r["outputs"][b],
                "ws": r["ws"],
                "loading": r["loading"],
                "feasible": r["feasible"] and r["outputs"][b] <= eps * (1 + 1e-6),
                "success": r["success"],
            }
        )
    return front


def parametric(p: dict, o: dict, prob: om.Problem, start: dict) -> list[dict]:
    base = {k: _val(prob, k) for k in prob.model.get_design_vars(recurse=True, use_prom_ivc=True)}
    so = dict(o, multistart=0, parametric=[], pareto=None)
    jobs, index = [], []
    for si, s in enumerate(o["parametric"]):
        for v in s["values"]:
            jobs.append({"project": set_param(p, s["param"], v), "options": so, "start": start, "x0": base})
            index.append(si)
    results = run_jobs(jobs, o)
    studies = [{"param": s["param"], "label": param_label(p, s["param"]), "dim": param_dim(p, s["param"]), "rows": []} for s in o["parametric"]]
    vals = [v for s in o["parametric"] for v in s["values"]]
    for si, v, r in zip(index, vals, results):
        studies[si]["rows"].append(
            {
                "value": float(v),
                "objective": {k: r["outputs"][k] for k in o["objective"]},
                "w0": r["w0"],
                "ws": r["ws"],
                "loading": r["loading"],
                "active": r["active"],
                "feasible": r["feasible"],
                "success": r["success"],
            }
        )
    if o["doe"]:
        # Design-space sampling at every parametric value: how much of the space is feasible and the best sample there.
        sample = dict(o, doe=dict(o["doe"], parameters=[]), design_variables=[])
        for s, st in zip(o["parametric"], studies):
            for v, row in zip(s["values"], st["rows"]):
                q = set_param(p, s["param"], v)
                d = doe(q, sample, build(q, sample, start), start)
                row["doe"] = {"samples": d["samples"], "feasible": d["feasible"], "best": d["best"]["outputs"] if d["best"] else None}
    return studies


# ---------------------------------------------------------------------------------------
# Entry point


def compare_reference(p: dict, design: dict, reference: dict | None) -> dict | None:
    if not reference:
        return None
    ws_r, l_r = reference.get("ws"), reference.get("loading")
    if ws_r is None or l_r is None:
        return {"available": False}
    req, _, _ = ph.envelope(p, ws_r)
    sized = ph.size(p, ws_r, l_r)
    obj_name = p["objective"]
    rust_obj = reference.get("objective")
    py_at_rust = float(ph.objective_value(sized, obj_name))
    ours = float(ph.objective_value({**design, "w0": design["w0"]}, obj_name))
    # With the geometry model on, drag polar and wing weight come from the geometry, which the Rust
    # reference (fixed CD0/K) does not model, so the two objectives are not like for like.
    # Likewise `[mdo.check_constraints]` are applied by the optimizer only, so a tighter optimum is expected.
    comparable = not p.get("geometry") and not p.get("check_constraints")
    return {
        "available": True,
        "comparable": comparable,
        "rust": {"ws": ws_r, "loading": l_r, "objective": rust_obj},
        "physics_parity": {
            "required_loading_rel_diff": abs(req - l_r) / l_r if req else None,
            "objective_rel_diff": abs(py_at_rust - rust_obj) / abs(rust_obj) if rust_obj else None,
        },
        "objective_rel_improvement": (rust_obj - ours) / abs(rust_obj) if rust_obj and comparable else None,
        "ws_rel_diff": abs(design["ws"] - ws_r) / ws_r,
    }


def run(p: dict, raw_options: dict | None = None, reference: dict | None = None) -> dict:
    t0 = time.perf_counter()
    from . import plugins

    p, raw_options = plugins.apply(p, raw_options)
    if raw_options and raw_options.get("geometry") is not None:
        p = {**p, "geometry": normalise_geometry(raw_options["geometry"])}
    if raw_options and raw_options.get("cost") is not None:
        p = {**p, "cost": normalise_cost(raw_options["cost"])}
    if raw_options and raw_options.get("check_constraints") is not None:
        cc = normalise_check_constraints(raw_options["check_constraints"], p.get("carrier"), p.get("stability"), p.get("balance"), p.get("solar"))
        if cc:
            p = {**p, "check_constraints": cc}
    o = resolve_options(p, raw_options or {})
    progress.set_total(2 + bool(o["multistart"] > 0) + bool(o["check_totals"]) + bool(o["parametric"]) + bool(o["pareto"]) + bool(o["doe"]))
    progress.stage("optimize")
    start = starting_point(p, o)
    prob = build(p, o, start)
    sol = _solve_robust(prob, p)
    best = {"objective": _val(prob, "objective")}
    if o["multistart"] > 0:
        progress.stage("multistart")
    ms = multistart(p, o, prob, start, best) if o["multistart"] > 0 else None
    viol = max_violation(prob, p)
    design = design_point(prob, p, o)
    progress.emit("design", ws=design["ws"], loading=design["loading"], w0=design["w0"], status="feasible" if viol < 1e-6 else "infeasible")
    progress.stage("analysis")
    analysis = analyse(p, o, prob, start)
    result = {
        "engine": {"name": "acd-mdo", "openmdao": openmdao.__version__, "numpy": np.__version__, "scipy": scipy.__version__},
        "project": p["name"],
        "units": p["units"],
        "axis_label": ph.axis_label(p["propulsion"]),
        "optimizer": o["optimizer"],
        "objective_spec": o["objective"],
        "model": {
            "method": p["method"],
            "layout": p["layout"]["kind"],
            "lift_system": p["layout"]["lift_system"],
            "weight_model": p["weight_model"]["kind"] + (f" ({p['weight_model']['class']})" if p["weight_model"].get("class") else ""),
        },
        "status": "optimal" if (viol < 1e-6 and analysis["kkt"]["satisfied"]) else ("feasible" if viol < 1e-6 else "infeasible"),
        "solver": sol,
        "design": design,
        "constraints": analysis["constraints"],
        "kkt": analysis["kkt"],
        "sensitivities": analysis.get("sensitivities", []),
        "design_variables": [{"param": "ws"}, {"param": "loading"}]
        + [{"param": d["param"], "lower": d["lower"], "upper": d["upper"]} for d in o["design_variables"]],
        "envelope": [{"ws": q["ws"], "required": q["required"], "driver": q["driver"], "per": q["per"]} for q in start["scan"]],
        "wing_loading_cap": ph.wing_loading_cap(_project_at(p, prob, o))[0],
    }
    if ms:
        result["multistart"] = ms
    if o["check_totals"]:
        progress.stage("derivative check")
        result["derivative_check"] = derivative_check(prob, p)
    if o["parametric"]:
        progress.stage("parametric study")
        result["parametric"] = parametric(p, o, prob, start)
    if o["pareto"]:
        progress.stage("pareto front")
        result["pareto"] = {"objectives": o["pareto"]["objectives"], "points": pareto(p, o, start)}
    if o["doe"]:
        progress.stage("design of experiments")
        result["doe"] = doe(p, o, prob, start)
    ref = compare_reference(p, design, reference)
    if ref is not None:
        result["reference"] = ref
    if p.get("geometry"):
        b = float(ph.objective_value(start["sized"], p["objective"]))
        ours = float(ph.objective_value(design, p["objective"]))
        result["baseline"] = {"label": "start geometry at its best wing loading", "objective": b, "improvement": (b - ours) / abs(b) if b else None}
    result["seconds"] = time.perf_counter() - t0
    return _clean(result)


def _clean(x):
    """Make the result JSON-safe (no NaN/inf, no numpy scalars)."""
    if isinstance(x, dict):
        return {str(k): _clean(v) for k, v in x.items()}
    if isinstance(x, (list, tuple)):
        return [_clean(v) for v in x]
    if isinstance(x, (np.floating, float)):
        f = float(x)
        return f if math.isfinite(f) else None
    if isinstance(x, (np.integer,)):
        return int(x)
    if isinstance(x, np.bool_):
        return bool(x)
    return x
