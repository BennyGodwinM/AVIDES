"""OpenMDAO model of the constraint-diagram sizing problem.

Layout (all variables promoted to the top level)::

    design  (IVC)      ws [N/m2], loading [T/W or W/N]
    params  (IVC)      every numeric project parameter, p__<path>
    constraints        required loading per constraint and normalised margins
    mission            Breguet fuel fraction (depends on ws through L/D)
    weights            weight closure and derived quantities
    objective          weighted, normalised objective

Margins are written so that ``g <= 0`` is feasible:

* ``g_loading[i] = (required_i(ws) - loading) / loading_ref``  (thrust or power constraints;
  linear in ``loading``, which keeps trust-region and interior-point methods well behaved)
* ``g_wing_loading[j] = ws / ws_max_j - 1``         (stall, landing)
* ``g_check[k] = ws / ws_max_k - 1``         (selected design checks, ``[mdo.check_constraints]``; only when on)
* ``g_stab[k]``: selected stability checks (``1 - value / lower`` and ``value / upper - 1``, two rows per check)
* ``g_aux[k]``: smooth physical-reachability conditions (CL below CLmax, rotation distance
  shorter than the field, positive thrust lapse). The Rust engine reports these as
  "impossible"; the optimizer needs them as constraints instead.
* ``closure = denominator`` with a lower bound, so the weight closure converges.

The constraint and mission components use complex-step partials, which are exact to machine
precision, so ``check_totals`` doubles as a check of the derivative plumbing. The weight
component has analytic partials.
"""

from __future__ import annotations

import numpy as np
import openmdao.api as om

from . import physics as ph
from . import progress
from .project import OBJECTIVES, input_name, parameters, with_params


def _subset(params: dict, prefixes: tuple[str, ...]) -> list[str]:
    return [k for k in params if k.startswith(prefixes)]


def thrust_constraints(p: dict) -> list[int]:
    return [i for i, c in enumerate(p["constraints"]) if c["type"] in ph.THRUST_TYPES]


def wing_loading_constraints(p: dict) -> list[int]:
    return [i for i, c in enumerate(p["constraints"]) if c["type"] in ph.WS_TYPES]


def check_labels(p: dict) -> list[str]:
    """Row labels of the selected design checks (the same labels the native engine reports)."""
    return [n for n, _ in ph.check_ws_limits(p, ph.effective_aero(p))]


def stability_labels(p: dict) -> list[str]:
    """Row labels of the selected stability checks (two rows per check: lower and upper bound)."""
    return ph.stability_row_labels(p)


def aux_labels(p: dict) -> list[tuple[int, str]]:
    out = []
    aero = ph.effective_aero(p)
    for i in thrust_constraints(p):
        ev = ph.evaluate(p["constraints"][i], aero, p["propulsion"], 3000.0, p["method"], p["layout"])
        out.extend((i, k) for k in ev.aux)
    return out


def _color(comp) -> None:
    """Colour the complex-step evaluations, unless the model has terms that switch on and off.

    Sparsity is detected once at the starting point. The wave-drag ramp and the obstacle-clearance
    takeoff are exactly zero (or independent of some parameters) there but not elsewhere, so a
    pattern detected at the start would drop real derivative entries later and mislead the optimizer.
    """
    p = comp.options["project"]
    switching = (p.get("geometry") or {}).get("wave_drag") or any(c.get("obstacle_height") is not None for c in p["constraints"])
    if not switching:
        comp.declare_coloring(wrt="*", method="cs", show_summary=False)


class _ParamComp(om.ExplicitComponent):
    """Base class: declares a set of parameter inputs and rebuilds the project from them."""

    def initialize(self):
        self.options.declare("project", types=dict)
        self.options.declare("prefixes", types=tuple)
        self.options.declare("loading_ref", default=1.0, types=float)

    def _declare_params(self):
        p = self.options["project"]
        allp = parameters(p)
        self._pnames = _subset(allp, self.options["prefixes"])
        for path in self._pnames:
            self.add_input(input_name(path), val=allp[path])

    def _project(self, inputs):
        vals = {path: inputs[input_name(path)][0] for path in self._pnames}
        return with_params(self.options["project"], vals)


class ConstraintComp(_ParamComp):
    def initialize(self):
        super().initialize()
        self.options["prefixes"] = ("aero.", "propulsion.", "constraints.", "layout.", "geometry.")

    def setup(self):
        p = self.options["project"]
        self._thrust = thrust_constraints(p)
        self._ws = wing_loading_constraints(p)
        self._aux = aux_labels(p)
        self._checks = [n for n, _ in ph.check_ws_limits(p, ph.effective_aero(p))]
        self.add_input("ws", val=3000.0, units="N/m**2")
        self.add_input("loading", val=0.5)
        self._declare_params()
        nt, nw, na = len(self._thrust), len(self._ws), len(self._aux)
        self.add_output("required", val=np.ones(max(nt, 1)))
        self.add_output("g_loading", val=np.zeros(max(nt, 1)))
        self.add_output("ws_max", val=np.ones(max(nw, 1)))
        self.add_output("g_wing_loading", val=np.zeros(max(nw, 1)))
        self.add_output("g_aux", val=np.zeros(max(na, 1)))
        if self._checks:
            self.add_output("ws_max_check", val=np.ones(len(self._checks)))
            self.add_output("g_check", val=np.zeros(len(self._checks)))
        self.declare_partials("*", "*", method="cs")
        # Most constraints depend on a handful of parameters: let OpenMDAO detect the sparsity
        # and colour the complex-step evaluations.
        _color(self)

    def compute(self, inputs, outputs):
        p = self._project(inputs)
        aero = ph.effective_aero(p)
        ws = inputs["ws"][0]
        loading = inputs["loading"][0]
        if not np.iscomplexobj(ws):
            progress.note(ws=float(ws), loading=float(loading))
        req, gl = [], []
        aux = {}
        for i in self._thrust:
            ev = ph.evaluate(p["constraints"][i], aero, p["propulsion"], ws, p["method"], p["layout"])
            req.append(ev.required)
            gl.append((ev.required - loading) / self.options["loading_ref"])
            for k, v in ev.aux.items():
                aux[(i, k)] = v
        wmax, gw = [], []
        for j in self._ws:
            ev = ph.evaluate(p["constraints"][j], aero, p["propulsion"], ws, p["method"], p["layout"])
            wmax.append(ev.required)
            gw.append(ws / ev.required - 1.0)
        if req:
            outputs["required"] = req
            outputs["g_loading"] = gl
        if wmax:
            outputs["ws_max"] = wmax
            outputs["g_wing_loading"] = gw
        if self._aux:
            outputs["g_aux"] = [aux[key] for key in self._aux]
        if self._checks:
            lim = ph.check_ws_limits(p, aero)
            outputs["ws_max_check"] = [w for _, w in lim]
            outputs["g_check"] = [ws / w - 1.0 for _, w in lim]


class StabilityComp(_ParamComp):
    """Static margin and tail volume margins of the sized design (``[mdo.check_constraints]``, section stability).

    Inputs are the design wing loading, the sized masses and the wing geometry; the wing area is ``W0 g / (W/S)``.
    """

    def initialize(self):
        super().initialize()
        self.options["prefixes"] = ("masses.", "geometry.")

    def setup(self):
        self._labels = stability_labels(self.options["project"])
        for name in ("ws", "w0", "empty", "fuel"):
            self.add_input(name, val=3000.0 if name == "ws" else 1000.0)
        self._declare_params()
        self.add_output("g_stab", val=np.zeros(len(self._labels)))
        self.declare_partials("*", "*", method="cs")

    def compute(self, inputs, outputs):
        p = self._project(inputs)
        outputs["g_stab"] = ph.stability_check_margins(p, inputs["ws"][0], inputs["w0"][0], inputs["empty"][0], inputs["fuel"][0])


class MissionComp(_ParamComp):
    def initialize(self):
        super().initialize()
        self.options["prefixes"] = ("aero.", "mission.", "masses.fuel_reserve_factor", "layout.", "geometry.")

    def setup(self):
        p = self.options["project"]
        self.add_input("ws", val=3000.0, units="N/m**2")
        self._declare_params()
        n = max(len(p["mission"]), 1)
        self.add_output("fuel_fraction", val=0.2)
        self.add_output("segment_fraction", val=np.ones(n))
        self.add_output("segment_l_over_d", val=np.zeros(n))
        self.declare_partials("*", "*", method="cs")
        _color(self)

    def compute(self, inputs, outputs):
        p = self._project(inputs)
        r = ph.fuel_fraction(p, inputs["ws"][0])
        outputs["fuel_fraction"] = r["fuel_fraction"]
        if r["segments"]:
            outputs["segment_fraction"] = [s["fraction"] for s in r["segments"]]
            outputs["segment_l_over_d"] = [0.0 if s["l_over_d"] is None else s["l_over_d"] for s in r["segments"]]


class WeightComp(_ParamComp):
    """Weight closure for every weight model and layout (``sizing::size_with``).

    Complex-step partials: the statistical models close the weight with Newton steps carried
    out in complex arithmetic (see ``physics.size``), so the derivatives through the implicit
    closure are exact, not finite-difference approximations.
    """

    OUTPUTS = ("denominator", "w0", "fuel", "wing", "engine", "fixed", "lift_system", "growth", "empty", "wing_area", "installed", "cost")

    def initialize(self):
        super().initialize()
        self.options["prefixes"] = ("masses.", "layout.", "weight_model.", "geometry.")  # cost options are fixed data on the project

    def setup(self):
        self.add_input("ws", val=3000.0, units="N/m**2")
        self.add_input("loading", val=0.5)
        self.add_input("fuel_fraction", val=0.2)
        self._declare_params()
        for out in self.OUTPUTS:
            self.add_output(out, val=1.0)
        self.declare_partials("*", "*", method="cs")
        _color(self)

    def compute(self, inputs, o):
        p = self._project(inputs)
        s = ph.size(p, inputs["ws"][0], inputs["loading"][0], fuel_frac=inputs["fuel_fraction"][0])
        for out in self.OUTPUTS:
            o[out] = s[out]


class ObjectiveComp(om.ExplicitComponent):
    """``f = sum_k w_k * obj_k / ref_k``: one objective, or a weighted blend of several."""

    def initialize(self):
        self.options.declare("weights", types=dict)
        self.options.declare("refs", types=dict)

    def setup(self):
        for k in self.options["weights"]:
            self.add_input(k, val=1.0)
        self.add_output("objective", val=1.0)
        self.declare_partials("objective", list(self.options["weights"]))

    def compute(self, inputs, outputs):
        w, r = self.options["weights"], self.options["refs"]
        outputs["objective"] = sum(w[k] * inputs[k][0] / r[k] for k in w)
        if not np.iscomplexobj(outputs["objective"]):
            progress.tick(float(outputs["objective"][0]))

    def compute_partials(self, inputs, J):
        w, r = self.options["weights"], self.options["refs"]
        for k in w:
            J["objective", k] = w[k] / r[k]


OBJ_SOURCE = {
    "takeoff_weight": "w0",
    "empty_weight": "empty",
    "fuel_weight": "fuel",
    "wing_area": "wing_area",
    "installed": "installed",
    "cost": "cost",
}


class SizingGroup(om.Group):
    def initialize(self):
        self.options.declare("project", types=dict)
        self.options.declare("weights", types=dict)
        self.options.declare("refs", types=dict)
        self.options.declare("loading_ref", default=1.0, types=float)

    def setup(self):
        p = self.options["project"]
        design = om.IndepVarComp()
        design.add_output("ws", val=3000.0, units="N/m**2")
        design.add_output("loading", val=0.5)
        self.add_subsystem("design", design, promotes=["*"])
        params = om.IndepVarComp()
        for path, v in parameters(p).items():
            params.add_output(input_name(path), val=v)
        self.add_subsystem("params", params, promotes=["*"])
        self.add_subsystem("constraints", ConstraintComp(project=p, loading_ref=self.options["loading_ref"]), promotes=["*"])
        self.add_subsystem("mission", MissionComp(project=p), promotes=["*"])
        self.add_subsystem("weights", WeightComp(project=p), promotes=["*"])
        if stability_labels(p):
            self.add_subsystem("stability", StabilityComp(project=p), promotes=["*"])
        w = self.options["weights"]
        obj = ObjectiveComp(weights=w, refs=self.options["refs"])
        self.add_subsystem("objective_comp", obj, promotes_outputs=["objective"])
        for k in w:
            self.connect(OBJ_SOURCE[k], f"objective_comp.{k}")


def objective_weights(spec) -> dict:
    """Normalise an objective spec (a name or ``{name: weight}``) to a weight dict."""
    if isinstance(spec, str):
        spec = {spec: 1.0}
    if not isinstance(spec, dict) or not spec:
        raise ValueError("objective must be a name or a table of {name = weight}")
    for k, v in spec.items():
        if k not in OBJECTIVES:
            raise ValueError(f"unknown objective '{k}'; choose from {OBJECTIVES}")
        if not isinstance(v, (int, float)) or v < 0:
            raise ValueError(f"objective weight for '{k}' must be a non-negative number")
    if not any(v > 0 for v in spec.values()):
        raise ValueError("at least one objective weight must be positive")
    return {k: float(v) for k, v in spec.items()}
