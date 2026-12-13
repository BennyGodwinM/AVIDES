"""Robust design under uncertainty: chance-constrained, mean + k sigma or percentile objective.

Mirrors ``acd_uncertainty`` (Rust): the same ``[uncertainty]`` table, the same counter-based random
numbers (so the samples are identical to the Rust ones for a given seed), the same sample-average
approximation, so the two engines agree on the robust point. The Python engine adds an OpenMDAO
formulation of the same problem with common random numbers:

    min  J(m0_1 .. m0_N)        over (ws, loading)
    s.t. q_R(g_1 .. g_N) <= 0   (the R-quantile of the sample margins: at least a share R feasible)

``g_i`` is the feasibility margin of sample i at the design (positive where a constraint is
violated), ``m0_i`` its takeoff mass. Sample components and an aggregation component with analytic
partials make the problem an ordinary OpenMDAO model; SLSQP polishes the sample-average solution.

Usage: ``python -m acd_mdo robust project.toml [--samples N --seed S --reliability R --json]``.
"""

from __future__ import annotations

import math

import numpy as np
from scipy.special import ndtr, ndtri

from . import physics as ph
from .project import ProjectError, with_params
from .units import parse_quantity

U64 = np.uint64
_M = (1 << 64) - 1


def _mix(z):
    """SplitMix64 finaliser on uint64 arrays or scalars (wrapping arithmetic)."""
    z = np.asarray(z, dtype=U64)
    with np.errstate(over="ignore"):
        z = z + U64(0x9E3779B97F4A7C15)
        z = (z ^ (z >> U64(30))) * U64(0xBF58476D1CE4E5B9)
        z = (z ^ (z >> U64(27))) * U64(0x94D049BB133111EB)
        return z ^ (z >> U64(31))


def unit(seed, stream, k):
    """Uniform in (0, 1) from (seed, stream, k); identical to ``sampling::unit`` in Rust."""
    with np.errstate(over="ignore"):
        a = _mix(U64(seed) ^ _mix(np.asarray(stream, dtype=U64)))
        h = _mix(a ^ (np.asarray(k, dtype=U64) * U64(0xD1B54A32D192ED03)))
    return ((h >> U64(11)).astype(np.float64) + 0.5) / float(1 << 53)


def uniforms(method: str, seed: int, n: int, d: int) -> np.ndarray:
    if method == "monte_carlo":
        i = np.arange(n, dtype=U64)[:, None]
        k = np.arange(d, dtype=U64)[None, :]
        return unit(seed, i, k)
    u = np.zeros((n, d))
    for k in range(d):
        perm = list(range(n))
        for i in range(n - 1, 0, -1):
            j = int(unit(seed, (1 << 40) | k, i) * (i + 1))
            j = min(j, i)
            perm[i], perm[j] = perm[j], perm[i]
        jit = unit(seed, (2 << 40) | k, np.arange(n, dtype=U64))
        u[:, k] = (np.array(perm, dtype=np.float64) + jit) / n
    return u


# ---------------------------------------------------------------------------------------
# Distributions


class Dist:
    def __init__(self, kind, params, lo=None, hi=None):
        self.kind, self.p = kind, params
        self.lo = -math.inf if lo is None else lo
        self.hi = math.inf if hi is None else hi
        self.f_lo = self._cdf(self.lo) if lo is not None else 0.0
        self.f_hi = self._cdf(self.hi) if hi is not None else 1.0
        if not self.f_hi - self.f_lo > 1e-12:
            raise ProjectError("an uncertainty input's min/max window holds no probability mass")

    def _cdf(self, x):
        k, p = self.kind, self.p
        if k == "normal":
            return float(ndtr((x - p[0]) / p[1]))
        if k == "lognormal":
            return 0.0 if x <= 0 else float(ndtr((math.log(x) - p[0]) / p[1]))
        if k == "uniform":
            return min(max((x - p[0]) / (p[1] - p[0]), 0.0), 1.0)
        a, c, b = p
        if x <= a:
            return 0.0
        if x >= b:
            return 1.0
        if x <= c:
            return (x - a) ** 2 / ((b - a) * max(c - a, 1e-300))
        return 1.0 - (b - x) ** 2 / ((b - a) * max(b - c, 1e-300))

    def _inv(self, q):
        k, p = self.kind, self.p
        if k == "normal":
            return p[0] + p[1] * ndtri(q)
        if k == "lognormal":
            return np.exp(p[0] + p[1] * ndtri(q))
        if k == "uniform":
            return p[0] + q * (p[1] - p[0])
        a, c, b = p
        fc = (c - a) / (b - a)
        return np.where(q < fc, a + np.sqrt(q * (b - a) * (c - a)), b - np.sqrt((1.0 - q) * (b - a) * (b - c)))

    def inv(self, u):
        q = self.f_lo + np.clip(u, 0.0, 1.0) * (self.f_hi - self.f_lo)
        return np.clip(self._inv(np.clip(q, 1e-300, 1.0 - 1e-16)), self.lo, self.hi)


FAMILIES = ("normal", "lognormal", "uniform", "triangular")
INPUT_KEYS = {"name", "dist", "spread", "sd", "half_width", "low", "high", "mode", "bias", "min", "max"}
TABLE_KEYS = {"samples", "seed", "sampling", "reliability", "design_point", "robust_objective", "inputs", "correlations"}


def _strict(where, raw, allowed):
    extra = sorted(set(raw) - set(allowed))
    if extra:
        raise ProjectError(f"[uncertainty]: unknown key `{extra[0]}` in {where}")


def distribution(inp: dict, nominal: float, lo=None, hi=None) -> Dist:
    name = inp["name"]
    rel = inp.get("spread", "relative") == "relative"
    if inp.get("spread", "relative") not in ("relative", "absolute"):
        raise ProjectError(f"[uncertainty] input '{name}': spread must be relative or absolute")
    sc = abs(nominal) if rel else 1.0
    kind = inp["dist"]
    if kind not in FAMILIES:
        raise ProjectError(f"[uncertainty] input '{name}': dist must be one of {', '.join(FAMILIES)}")
    centre = nominal + float(inp.get("bias") or 0.0) * sc
    lo = inp.get("min", lo)
    hi = inp.get("max", hi)

    def need(key):
        if inp.get(key) is None:
            raise ProjectError(f"[uncertainty] input '{name}': {kind} distribution needs `{key}`")
        return float(inp[key])

    if kind == "normal":
        sd = need("sd") * sc
        if not sd > 0:
            raise ProjectError(f"[uncertainty] input '{name}': sd must be positive")
        return Dist(kind, (centre, sd), lo, hi)
    if kind == "lognormal":
        sd = need("sd") * sc
        if not (sd > 0 and centre > 0):
            raise ProjectError(f"[uncertainty] input '{name}': lognormal needs a positive sd and nominal")
        s2 = math.log(1.0 + (sd / centre) ** 2)
        return Dist(kind, (math.log(centre) - 0.5 * s2, math.sqrt(s2)), lo, hi)
    if kind == "uniform":
        if inp.get("half_width") is not None and inp.get("low") is None and inp.get("high") is None:
            h = float(inp["half_width"]) * sc
            a, b = centre - h, centre + h
        elif inp.get("half_width") is None and inp.get("low") is not None and inp.get("high") is not None:
            a, b = nominal + float(inp["low"]) * sc, nominal + float(inp["high"]) * sc
        else:
            raise ProjectError(f"[uncertainty] input '{name}': uniform needs `half_width`, or both `low` and `high`")
        if not b > a:
            raise ProjectError(f"[uncertainty] input '{name}': uniform range is empty")
        return Dist(kind, (a, b), lo, hi)
    a, c, b = nominal + need("low") * sc, nominal + float(inp.get("mode") or 0.0) * sc, nominal + need("high") * sc
    if not (a < b and a <= c <= b):
        raise ProjectError(f"[uncertainty] input '{name}': triangular needs low < high and low <= mode <= high")
    return Dist(kind, (a, c, b), lo, hi)


def default_bound(path: str, nominal: float):
    leaf = path.rsplit(".", 1)[-1]
    lo = hi = None
    if path == "propulsion.eta":
        hi = 1.0
    elif path == "masses.fixed_fraction":
        lo, hi = 0.0, 0.95
    elif path == "masses.fuel_reserve_factor":
        lo = 1.0
    elif path in ("aero.cl_max_clean", "aero.cl_max_takeoff", "aero.cl_max_landing"):
        hi = 10.0
    if leaf == "fraction":
        hi = 1.0
    if leaf == "beta":
        hi = 1.2
    if nominal > 0:
        lo = max(0.0 if lo is None else lo, 1e-6 * nominal)
    elif nominal < 0:
        hi = min(0.0 if hi is None else hi, -1e-6 * abs(nominal))
    return lo, hi


# ---------------------------------------------------------------------------------------
# The spec


EMPTY_FRACTION_FACTOR = "weight_model.empty_fraction_factor"


class Spec:
    def __init__(self, raw: dict, p: dict):
        if not isinstance(raw, dict):
            raise ProjectError("[uncertainty] must be a table")
        _strict("the table", raw, TABLE_KEYS)
        self.samples = int(raw.get("samples", 2000))
        self.seed = int(raw.get("seed", 42))
        self.sampling = raw.get("sampling", "lhs")
        if self.sampling not in ("lhs", "monte_carlo"):
            raise ProjectError("[uncertainty]: sampling must be lhs or monte_carlo")
        self.reliability = float(raw.get("reliability", 0.95))
        if not 0 < self.reliability < 1:
            raise ProjectError("[uncertainty]: reliability must be in (0, 1)")
        self.objective = dict(raw.get("robust_objective") or {"kind": "mean"})
        kind = self.objective.get("kind")
        if kind not in ("mean", "mean_k_sigma", "percentile"):
            raise ProjectError("[uncertainty]: robust_objective.kind must be mean, mean_k_sigma or percentile")
        self.inputs = list(raw.get("inputs") or [])
        if not self.inputs:
            raise ProjectError("[uncertainty]: no inputs are defined")
        for i in self.inputs:
            _strict(f"input '{i.get('name')}'", i, INPUT_KEYS)
        self.corr = list(raw.get("correlations") or [])
        self.design_point = raw.get("design_point")
        self.paths, self.nominal, self.dists = [], [], []
        for inp in self.inputs:
            path, nom = _resolve(p, inp["name"])
            lo, hi = default_bound(inp["name"], nom)
            self.paths.append(path)
            self.nominal.append(nom)
            self.dists.append(distribution(inp, nom, lo, hi))
        self.chol = self._cholesky()

    def _cholesky(self):
        if not self.corr:
            return None
        names = [i["name"] for i in self.inputs]
        d = len(names)
        r = np.eye(d)
        for c in self.corr:
            _strict("a correlation", c, {"a", "b", "rho"})
            if c["a"] not in names or c["b"] not in names:
                raise ProjectError("[uncertainty]: a correlation refers to an input that is not listed")
            i, j = names.index(c["a"]), names.index(c["b"])
            r[i, j] = r[j, i] = float(c["rho"])
        try:
            return np.linalg.cholesky(r)
        except np.linalg.LinAlgError:
            raise ProjectError("[uncertainty]: the correlation matrix is not positive definite") from None

    def draw(self, n: int, seed: int) -> np.ndarray:
        d = len(self.dists)
        u = uniforms(self.sampling, seed, n, d)
        if self.chol is not None:
            z = ndtri(u) @ self.chol.T
            u = np.clip(ndtr(z), 1e-12, 1.0 - 1e-12)
        return np.column_stack([self.dists[k].inv(u[:, k]) for k in range(d)])


def _resolve(p: dict, path: str):
    """Rust-style parameter path to (python path, nominal value)."""
    if path == EMPTY_FRACTION_FACTOR:
        return ("@empty", 1.0)
    for sec in ("mission", "constraints"):
        if path.startswith(sec + "."):
            tail = path[len(sec) + 1 :]
            names = [c["name"] for c in p[sec]]
            best = None
            for i, n in enumerate(names):
                if tail.startswith(n + ".") and (best is None or len(n) > len(names[best])):
                    best = i
            if best is None:
                head, _, field = tail.partition(".")
                if head.isdigit() and int(head) < len(names):
                    best, field = int(head), field
                else:
                    raise ProjectError(f"[uncertainty] input '{path}': no {sec} entry matches that name")
            else:
                field = tail[len(names[best]) + 1 :]
            v = p[sec][best].get(field)
            if not isinstance(v, (int, float)) or isinstance(v, bool):
                raise ProjectError(f"[uncertainty] input '{path}': that field is not a number in this project")
            return (f"{sec}.{best}.{field}", float(v))
    parts = path.split(".")
    if len(parts) == 2 and parts[0] in p and isinstance(p[parts[0]], dict):
        v = p[parts[0]].get(parts[1])
        if isinstance(v, (int, float)) and not isinstance(v, bool):
            return (path, float(v))
    raise ProjectError(f"[uncertainty] input '{path}': not a numeric parameter of this project")


def apply(p: dict, spec: Spec, x) -> dict:
    vals = {}
    empty = 1.0
    for path, v in zip(spec.paths, x):
        if path == "@empty":
            empty = float(v)
        else:
            vals[path] = float(v)
    q = with_params(p, vals)
    if empty != 1.0:
        q["layout"]["empty_weight_factor"] = q["layout"]["empty_weight_factor"] * empty
    return q


# ---------------------------------------------------------------------------------------
# Sample evaluation


class Sample:
    """One perturbed project with its wing-loading ceiling."""

    def __init__(self, q: dict):
        self.q = q
        self.cap, self.cap_driver = ph.wing_loading_cap(q)

    def required(self, ws: float):
        if ws > self.cap:
            return None
        return ph.envelope(self.q, ws)[0]

    def mass(self, ws: float, loading: float):
        s = ph.size(self.q, ws, loading)
        return float(s["w0"]) if s.get("ok", True) and s.get("w0") is not None else None

    def margin(self, ws: float, loading: float, ref: float) -> float:
        """Largest normalised violation: positive means infeasible (inf where the boundary does not exist)."""
        g = ws / self.cap - 1.0 if math.isfinite(self.cap) else -1.0
        req = ph.envelope(self.q, ws)[0]
        if req is None:
            return float("inf")
        return max(g, (req - loading) / ref)


def objective_of(obj: dict, m: np.ndarray) -> float:
    kind = obj["kind"]
    if kind == "mean":
        return float(np.mean(m))
    if kind == "mean_k_sigma":
        return float(np.mean(m) + float(obj.get("k", 1.0)) * np.std(m, ddof=1))
    return float(np.quantile(m, float(obj.get("p", 0.95))))  # linear interpolation, as Rust type 7


def _eval_ws(samples, ws, reliability, obj):
    req = np.array([np.inf if (r := s.required(ws)) is None else r for s in samples])
    req.sort()
    k = min(max(math.ceil(reliability * len(req)), 1), len(req))
    l0 = req[k - 1]
    if not math.isfinite(l0):
        return None
    loading = float(l0) * (1.0 + 1e-9)
    m = [mm for s in samples if (mm := s.mass(ws, loading)) is not None]
    if len(m) < 2:
        return None
    m = np.array(m)
    return loading, objective_of(obj, m), m


def _share(samples, ws, loading) -> float:
    ok = 0
    for s in samples:
        r = s.required(ws)
        if r is not None and r <= loading * (1 + 1e-12):
            ok += 1
    return ok / len(samples)


def saa(samples, p, reliability, obj):
    """Grid scan plus golden section over W/S, exactly as ``robust::find`` in Rust."""
    g = 41
    a, b = p["sweep"]["ws_min"], p["sweep"]["ws_max"]
    grid = [a + (b - a) * i / (g - 1) for i in range(g)]
    curve, vals = [], []
    for ws in grid:
        e = _eval_ws(samples, ws, reliability, obj)
        curve.append({"ws": ws, "loading": e and e[0], "objective": e and e[1]})
        vals.append(math.inf if e is None else e[1])
    bi = int(np.argmin(vals))
    if not math.isfinite(vals[bi]):
        raise ProjectError(f"no design reaches {reliability * 100:.1f} % reliability with these distributions")
    lo, hi = grid[max(bi - 1, 0)], grid[min(bi + 1, g - 1)]
    gr = 0.618033988749895

    def f(ws):
        e = _eval_ws(samples, ws, reliability, obj)
        return math.inf if e is None else e[1]

    c, d = hi - gr * (hi - lo), lo + gr * (hi - lo)
    fc, fd = f(c), f(d)
    for _ in range(24):
        if fc < fd:
            hi, d, fd = d, c, fc
            c = hi - gr * (hi - lo)
            fc = f(c)
        else:
            lo, c, fc = c, d, fd
            d = lo + gr * (hi - lo)
            fd = f(d)
    ws = 0.5 * (lo + hi)
    if f(ws) > vals[bi]:
        ws = grid[bi]
    return ws, _eval_ws(samples, ws, reliability, obj), curve


# ---------------------------------------------------------------------------------------
# OpenMDAO formulation


def _om_polish(samples, ws0, loading0, p, reliability, obj, maxiter=60):
    import openmdao.api as om

    n = len(samples)
    ref = max(loading0, 1e-9)
    kq = min(max(math.ceil(reliability * n), 1), n)

    class SampleComp(om.ExplicitComponent):
        def setup(self):
            self.add_input("ws", val=ws0)
            self.add_input("loading", val=loading0)
            self.add_output("g", val=np.zeros(n))
            self.add_output("mass", val=np.zeros(n))
            self.declare_partials("*", "*", method="fd", step=1e-6, step_calc="rel")

        def compute(self, inputs, outputs):
            ws, ld = float(inputs["ws"][0]), float(inputs["loading"][0])
            g = np.empty(n)
            m = np.empty(n)
            for i, s in enumerate(samples):
                g[i] = min(s.margin(ws, ld, ref), 1e3)
                mm = s.mass(ws, ld)
                m[i] = mm if mm is not None else 1e9
            outputs["g"], outputs["mass"] = g, m

    class Aggregate(om.ExplicitComponent):
        def setup(self):
            self.add_input("g", val=np.zeros(n))
            self.add_input("mass", val=np.zeros(n))
            self.add_output("q", val=0.0)
            self.add_output("J", val=0.0)
            self.declare_partials("q", "g")
            self.declare_partials("J", "mass")

        def _weights(self, m):
            kind = obj["kind"]
            if kind == "mean":
                return np.full(n, 1.0 / n)
            if kind == "mean_k_sigma":
                k = float(obj.get("k", 1.0))
                sd = np.std(m, ddof=1)
                return np.full(n, 1.0 / n) + (k * (m - m.mean()) / ((n - 1) * sd) if sd > 0 else 0.0)
            order = np.argsort(m)
            h = float(obj.get("p", 0.95)) * (n - 1)
            i = int(math.floor(h))
            j = min(i + 1, n - 1)
            w = np.zeros(n)
            w[order[i]] += 1.0 - (h - i)
            w[order[j]] += h - i
            return w

        def compute(self, inputs, outputs):
            outputs["q"] = np.sort(inputs["g"])[kq - 1]
            outputs["J"] = objective_of(obj, inputs["mass"])

        def compute_partials(self, inputs, partials):
            idx = int(np.argsort(inputs["g"])[kq - 1])
            row = np.zeros((1, n))
            row[0, idx] = 1.0
            partials["q", "g"] = row
            partials["J", "mass"] = self._weights(np.asarray(inputs["mass"])).reshape(1, n)

    prob = om.Problem(reports=False)
    prob.model.add_subsystem("samples", SampleComp(), promotes=["*"])
    prob.model.add_subsystem("agg", Aggregate(), promotes=["*"])
    prob.model.add_design_var("ws", lower=p["sweep"]["ws_min"], upper=p["sweep"]["ws_max"], ref=ws0)
    prob.model.add_design_var("loading", lower=1e-6, ref=ref)
    prob.model.add_constraint("q", upper=0.0)
    prob.model.add_objective("J", ref=max(abs(objective_of(obj, np.array([1.0, 1.0]))), 1.0) * 1.0e3)
    prob.driver = om.ScipyOptimizeDriver(optimizer="SLSQP", tol=1e-10, maxiter=maxiter, disp=False)
    prob.setup()
    prob.set_val("ws", ws0)
    prob.set_val("loading", loading0)
    prob.run_driver()
    return float(prob.get_val("ws")[0]), float(prob.get_val("loading")[0])


def find(p: dict, samples: int | None = None, seed: int | None = None, reliability: float | None = None, polish: bool = True) -> dict:
    """Robust design for a normalised project that carries an ``[uncertainty]`` table."""
    raw = p.get("uncertainty")
    if raw is None:
        raise ProjectError("the project has no [uncertainty] table")
    spec = Spec(raw, p)
    n = int(samples or spec.samples)
    sd = spec.seed if seed is None else int(seed)
    rel = spec.reliability if reliability is None else float(reliability)
    X = spec.draw(n, sd)
    samp = [Sample(apply(p, spec, X[i])) for i in range(n)]
    nominal = Sample(apply(p, spec, spec.nominal))
    ws, e, curve = saa(samp, p, rel, spec.objective)
    loading, value, masses = e
    engine = "sample-average approximation"
    ws_f, ld_f = ws, loading
    if polish:
        try:
            ws_o, ld_o = _om_polish(samp, ws, loading, p, rel, spec.objective)
            share = _share(samp, ws_o, ld_o)
            m = np.array([mm for s in samp if (mm := s.mass(ws_o, ld_o)) is not None])
            j_o = objective_of(spec.objective, m)
            if share >= rel - 1e-12 and j_o < value * (1 - 1e-9):
                ws_f, ld_f, value, masses = ws_o, ld_o, j_o, m
                engine = "OpenMDAO SLSQP on the sample-average problem"
        except Exception as ex:  # the SAA answer is already a valid result
            engine = f"sample-average approximation (OpenMDAO polish failed: {ex})"
    nom_ws, nom_load, nom_w0 = _nominal_optimum(nominal, p)
    return {
        "reliability": rel,
        "objective": spec.objective,
        "engine": engine,
        "ws": ws_f,
        "loading": ld_f,
        "p_feasible": _share(samp, ws_f, ld_f),
        "objective_value": value,
        "mass_mean": float(np.mean(masses)),
        "nominal": {"ws": nom_ws, "loading": nom_load, "w0": nom_w0},
        "nominal_p_feasible": _share(samp, nom_ws, nom_load),
        "mass_penalty_pct": 100.0 * (value - nom_w0) / nom_w0,
        "curve": curve,
        "samples": n,
        "seed": sd,
    }


def _nominal_optimum(s: Sample, p: dict):
    """Minimum-objective point on the nominal envelope (grid plus the ceiling, golden refinement)."""
    a, b = p["sweep"]["ws_min"], p["sweep"]["ws_max"]
    hi = min(b, s.cap)
    grid = [a + (b - a) * i / 79 for i in range(80)]
    cand = [w for w in grid if w <= hi]
    if not cand or hi - cand[-1] > 1e-9 * hi:
        cand.append(hi)
    obj = p["objective"]

    def f(ws):
        r = s.required(ws)
        if r is None:
            return math.inf
        z = ph.size(s.q, ws, r)
        if not z.get("ok", True) or z.get("w0") is None:
            return math.inf
        return float(ph.objective_value(z, obj))

    vals = [f(w) for w in cand]
    bi = int(np.argmin(vals))
    lo, up = cand[max(bi - 1, 0)], cand[min(bi + 1, len(cand) - 1)]
    gr = 0.618033988749895
    c, d = up - gr * (up - lo), lo + gr * (up - lo)
    fc, fd = f(c), f(d)
    for _ in range(60):
        if up - lo < 1e-7 * up:
            break
        if fc < fd:
            up, d, fd = d, c, fc
            c = up - gr * (up - lo)
            fc = f(c)
        else:
            lo, c, fc = c, d, fd
            d = lo + gr * (up - lo)
            fd = f(d)
    ws = 0.5 * (lo + up)
    if f(ws) > vals[bi]:
        ws = cand[bi]
    r = s.required(ws)
    z = ph.size(s.q, ws, r)
    return ws, r, float(z["w0"])


def summary(r: dict, system: str = "si") -> str:
    return (
        f"Robust design ({r['reliability'] * 100:.1f} % reliability, {r['objective']['kind']}; {r['engine']})\n"
        f"  W/S {r['ws']:.1f} N/m2, loading {r['loading']:.4f}\n"
        f"  objective {r['objective_value']:.1f} kg ({r['mass_penalty_pct']:+.1f} % against the nominal optimum {r['nominal']['w0']:.1f} kg)\n"
        f"  feasible in {r['p_feasible'] * 100:.1f} % of the samples (the nominal optimum: {r['nominal_p_feasible'] * 100:.1f} %)\n"
    )


def _unused():  # keep the unit parser import for design-point strings
    return parse_quantity
