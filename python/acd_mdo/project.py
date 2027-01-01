"""Project loading and normalisation.

Accepts either a TOML project file (same schema as the Rust ``acd`` tool, with unit strings)
or the JSON the Rust bridge sends (``serde`` output of ``acd_core::Project``, all SI). Both
become one plain ``dict`` in SI with every default filled in, so the physics code never has
to guess.

Every numeric scalar in the project is also exposed as a *parameter* with a dotted path such
as ``aero.cd0``, ``masses.payload`` or ``constraints.3.distance``. The OpenMDAO model takes
each parameter as an input, which is what makes post-optimal sensitivities and extra design
variables possible.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path

from .units import parse_quantity

try:  # Python 3.11+
    import tomllib
except ModuleNotFoundError:  # pragma: no cover
    import tomli as tomllib  # type: ignore


MAX_PLAUSIBLE_CL_MAX = 10.0  # mirrors acd_core::project::MAX_PLAUSIBLE_CL_MAX


class ProjectError(ValueError):
    pass


# Dimension of each quantity-valued field (others are dimensionless).
CONSTRAINT_DIMS = {"altitude": "length", "speed": "speed", "rate": "speed", "ps": "speed", "distance": "length", "obstacle_height": "length"}
SEGMENT_DIMS = {"range": "length", "altitude": "length", "speed": "speed", "sfc": "sfc", "endurance": "time", "duration": "time"}
MASS_DIMS = {"payload": "mass"}
SWEEP_DIMS = {"ws_min": "wing_loading", "ws_max": "wing_loading"}

CONSTRAINT_FIELDS = {
    "cruise": {"altitude": None, "mach": "opt", "speed": "opt"},
    "turn": {"altitude": None, "mach": "opt", "speed": "opt", "n": None},
    "climb": {"altitude": None, "mach": "opt", "speed": "opt", "rate": None},
    "specific_excess_power": {"altitude": None, "mach": "opt", "speed": "opt", "n": None, "ps": None},
    "takeoff_roll": {"altitude": None, "distance": None, "mu": 0.04, "liftoff_speed_factor": 1.2, "rotation_time": 3.0, "obstacle_height": "opt"},
    "landing_roll": {
        "altitude": None,
        "distance": None,
        "decel_g": 0.4,
        "touchdown_speed_factor": 1.15,
        "free_roll_time": 3.0,
        "braking_mu": 0.4,
        "reverse_thrust": 0.0,
        "chute_cd": 0.0,
    },
    "stall": {"altitude": None, "speed": None},
    "climb_gradient": {"altitude": None, "gradient": None, "speed_factor": None, "stall_rate_coefficient": "opt"},
    "balanced_field": {"altitude": None, "distance": None, "engines": None, "v2_speed_factor": 1.2, "run_factor": 0.85},
}
SEGMENT_FIELDS = {
    "fixed": {"fraction": None},
    "cruise": {"range": None, "altitude": None, "mach": "opt", "speed": "opt", "sfc": None},
    "loiter": {"endurance": None, "sfc": None},  # plus the optional boolean `propeller` (see below)
    "climb": {"mach": None},
    "combat": {"duration": None, "thrust_ratio": None, "sfc": None},
    "hover": {"duration": None, "thrust_ratio": 1.0, "sfc": None},
}
PROPULSION_DEFAULTS = {
    "high_bypass": {"throttle_ratio": 1.07},
    "low_bypass_dry": {"throttle_ratio": 1.0},
    "low_bypass_max": {"throttle_ratio": 1.0},
    "turbojet": {"throttle_ratio": 1.0, "military": False},
    "propeller": {"eta": 0.8, "lapse": "piston", "eta_curve": []},
}
AERO_DEFAULTS = {"k2": 0.0, "delta_cd0_takeoff": 0.0}
AERO_OPTIONAL = ("ground_effect_h_over_b",)
AERO_REQUIRED = ("cd0", "k1", "cl_max_clean", "cl_max_takeoff", "cl_max_landing")
MASS_DEFAULTS = {"fixed_fraction": 0.25, "wing_mass_per_area": 35.0, "engine_specific": 7.0, "fuel_reserve_factor": 1.06}
OBJECTIVES = ("takeoff_weight", "empty_weight", "fuel_weight", "wing_area", "installed", "cost")

# Non-numeric fields that are never parameters.
_STRUCTURAL = {
    "name",
    "type",
    "kind",
    "lapse",
    "military",
    "class",
    "composite",
    "variable_sweep",
    "lift_system",
    "source",
    "configuration",
    "model",
    "ref_aspect_ratio",
    "ref_sweep",
    "ref_thickness",
}


def _num(where: str, key: str, value, dim: str | None):
    if dim is None:
        if isinstance(value, bool) or not isinstance(value, (int, float)):
            raise ProjectError(f"{where}.{key} must be a number")
        return float(value)
    try:
        return parse_quantity(value, dim)
    except ValueError as e:
        raise ProjectError(f"{where}.{key}: {e}") from None


def _fill(where: str, raw: dict, spec: dict, dims: dict) -> dict:
    out = {}
    for key, default in spec.items():
        if key in raw and raw[key] is not None:
            out[key] = _num(where, key, raw[key], dims.get(key))
        elif default == "opt":
            out[key] = None
        elif default is None:
            raise ProjectError(f"{where} is missing '{key}'")
        else:
            out[key] = float(default)
    return out


# ---------------------------------------------------------------------------------------
# Strict input checking. The Rust engine keeps growing; any field this engine does not model
# must fail loudly with its name, never be ignored (a silently ignored field gives a result
# that differs from the Rust one without warning).

# `component_weights` and `stability` are Rust-side report-only sections; they never affect sizing, so they are accepted and ignored.
# `[structures] use_in_sizing = true` is the exception: it feeds the weight closure (normalise_structures) and is modelled here.
# `uncertainty` is read by `acd uncertainty` and by the robust option (acd_mdo.robust); `acd_mdo` sizing ignores it.
# `component_weights` is a Rust-side report-only buildup; it never affects sizing, so it is accepted and ignored (`loads` and `structures` are the same: report only).
# `component_weights`, `stability` and `subsystems` are Rust-side report-only tables; they never affect sizing, so they are accepted and ignored.
# `installation` (propulsion integration first look) is likewise Rust-side and report-only.
# `component_weights` is a Rust-side report-only buildup; it never affects sizing, so it is accepted and ignored (`loads` is the same: V-n report only).
# `component_weights` and `stability` are Rust-side report-only sections; it never affects sizing, so it is accepted and ignored.
# `component_weights`, `stability`, `balance`, `solar`, `powertrain`, `landing_gear`, `ir_signature`, `decision`, `survivability`, `stores` and `store_options` are Rust-side report-only sections; they never affect sizing, so they are accepted and ignored.
TOP_LEVEL = {
    "schema_version",
    "marking",
    "programme",  # who the design is for; no effect on sizing
    "targets",  # file format version; no effect on sizing
    "name",
    "units",
    "objective",
    "method",
    "aero",
    "propulsion",
    "masses",
    "weight_model",
    "layout",
    "mission",
    "constraints",
    "sweep",
    "mdo",
    "oml",  # layout overrides, read by the Rust acd-oml crate; ignored here
    "configuration",  # builder components, read by the Rust acd-oml crate; sizing uses [aero_buildup] only
    "aero_buildup",
    "aero_cfd",
    "high_lift",
    "survivability",
    "stores",
    "store_options",
    "component_weights",
    "uncertainty",
    "environment",  # report-only (Rust: acd environment); ignored here
    "subsystems",
    "installation",
    "tools",
    "loads",
    "structures",
    "detail_checks",  # hand checks of single parts; no effect on sizing
    "aeroelastics",  # report-only (Rust: acd aeroelastics); ignored here
    "modules",  # which app modules are shown (UI only); ignored here
    "vtol",  # the Vertical lift tab's inputs (Rust only); ignored here
    "draft",  # new-project assumed values and required inputs (UI only); ignored here
    "stability",
    "technology",
    "performance",  # report-only payload-range inputs (Rust: acd run); ignored here
    "balance",
    "solar",
    "powertrain",
    "alt_mission",  # report-only multi-mission envelope (Rust: acd run); ignored here
    "family",  # report-only aircraft family variants (Rust: acd run); ignored here
    "landing_gear",
    "ir_signature",
    "carrier",  # report-only carrier and austere-field operations (Rust: acd run); ignored here
    "supersonic",
    "concepts",
    "decision",
    "materials",  # report-only structural materials trade (Rust: acd run); ignored here
    "qfd",  # report-only requirements derivation (Rust: acd run); ignored here
    "snapshots",  # saved versions kept by the app; ignored here
    "history",  # edit history kept by the app (who, when, what, why); ignored here
}
METHODS = ("mattingly", "torenbeek", "loftin", "raymer", "nicolai", "roskam")
STALL_CONFIGS = ("clean", "takeoff", "landing")
LANDING_MODELS = ("simple", "mattingly")


def _flag(where: str, key: str, value) -> bool:
    if not isinstance(value, bool):
        raise ProjectError(f"{where}.{key} must be true or false")
    return value


def _strict(where: str, raw: dict, allowed) -> None:
    extra = sorted(set(raw) - set(allowed))
    if extra:
        raise ProjectError(
            f"{where}: unsupported field(s) {', '.join(repr(k) for k in extra)}. The OpenMDAO engine does not model "
            "them yet, so its result would differ from the Rust engine; remove them or update python/acd_mdo."
        )


# Raymer 6th ed. Table 3.1: (A_imperial, A_metric for W0 in kg, C), as in acd-core weights.rs.
RAYMER_CLASSES = {
    "sailplane_unpowered": (0.86, 0.83, -0.05),
    "sailplane_powered": (0.91, 0.88, -0.05),
    "homebuilt_metal_wood": (1.19, 1.11, -0.09),
    "homebuilt_composite": (1.15, 1.07, -0.09),
    "ga_single_engine": (2.36, 2.05, -0.18),
    "ga_twin_engine": (1.51, 1.40, -0.10),
    "agricultural": (0.74, 0.72, -0.03),
    "twin_turboprop": (0.96, 0.92, -0.05),
    "flying_boat": (1.09, 1.05, -0.05),
    "jet_trainer": (1.59, 1.47, -0.10),
    "jet_fighter": (2.34, 2.11, -0.13),
    "military_cargo_bomber": (0.93, 0.88, -0.07),
    "jet_transport": (1.02, 0.97, -0.06),
    "uav_tactical_ucav": (1.67, 1.47, -0.16),
    "uav_high_altitude": (2.75, 2.39, -0.18),
    "uav_small": (0.97, 0.93, -0.06),
}
# Roskam Part I Table 2.15: (A, B), weights in lb.
ROSKAM_CLASSES = {
    "twin_engine_propeller": (0.0966, 1.0298),
    "business_jet": (0.2678, 0.9979),
    "regional_turboprop": (0.3774, 0.9647),
    "transport_jet": (0.0833, 1.0383),
    "trainer_piston_prop": (0.5627, 0.8761),
    "trainer_turboprop": (-1.4041, 1.4660),
    "fighter_jet_external_load": (0.5091, 0.9505),
    "fighter_jet_clean": (0.1362, 1.0116),
    "flying_boat_amphibian": (0.1703, 1.0083),
    "supersonic_cruise": (0.4221, 0.9876),
}
# AVIDES fits to data/aircraft (acd-core weights.rs, FittedClass): (A, C), W0 in kg.
FITTED_CLASSES = {
    "jet_airliner": (1.367, -0.0828),
    "jet_trainer": (1.933, -0.1398),
    "single_turboprop": (1.210, -0.0974),
}
_ADJUST = ("reference_loading", "reference_wing_loading")


def _opt_num(where, raw, key):
    v = raw.get(key)
    return None if v is None else _num(where, key, v, None)


# TransportGeometry::validate bounds (acd-core weights.rs).
_TRANSPORT = {
    "aspect_ratio": (3.0, 20.0),
    "taper": (0.05, 1.0),
    "thickness_ratio": (0.04, 0.25),
    "sweep_deg": (0.0, 60.0),
    "fuselage_length_m": (5.0, 100.0),
    "fuselage_diameter_m": (1.0, 12.0),
    "seats": (0, 1000),
    "engines": (1, 8),
    "decks": (0, 3),
}


def _transport(where, raw) -> dict:
    _strict(where, raw, {"kind", "operator_items_n_per_seat", *_TRANSPORT})
    out = {"kind": "torenbeek_transport"}
    for key, (lo, hi) in _TRANSPORT.items():
        value = raw.get(key, {"engines": 2, "decks": 1}.get(key))
        v = _num(where, key, value, None)
        if not lo <= v <= hi:
            raise ProjectError(f"weight_model.{key} must be between {lo} and {hi}, got {v}")
        out[key] = float(v)
    items = _opt_num(where, raw, "operator_items_n_per_seat")
    if items is not None and not 0.0 <= items <= 2000.0:
        raise ProjectError("weight_model.operator_items_n_per_seat must be between 0 and 2000 N")
    out["operator_items_n_per_seat"] = items
    return out


def normalise_weight_model(raw) -> dict:
    if raw is None:
        raw = {"kind": "simple"}
    if isinstance(raw, str):
        raw = {"kind": raw}
    if not isinstance(raw, dict):
        raise ProjectError("weight_model must be a table")
    kind = raw.get("kind", "simple")
    w = "weight_model"
    if kind == "simple":
        _strict(w, raw, {"kind"})
        return {"kind": "simple"}
    if kind in ("raymer", "raymer_custom"):
        if kind == "raymer":
            _strict(w, raw, {"kind", "class", "composite", "variable_sweep", *_ADJUST})
            if raw.get("class") not in RAYMER_CLASSES:
                raise ProjectError(f"weight_model.class must be one of {sorted(RAYMER_CLASSES)}")
            _, a, c = RAYMER_CLASSES[raw["class"]]
        else:
            _strict(w, raw, {"kind", "a", "c", "composite", "variable_sweep", *_ADJUST})
            a, c = _num(w, "a", raw.get("a"), None), _num(w, "c", raw.get("c"), None)
            if not (a > 0 and c <= 0):
                raise ProjectError("raymer_custom needs a > 0 and c <= 0")
        return {
            "kind": "raymer",
            "class": raw.get("class"),
            "a": float(a),
            "c": float(c),
            "composite": bool(raw.get("composite", False)),
            "variable_sweep": bool(raw.get("variable_sweep", False)),
            **{k: _opt_num(w, raw, k) for k in _ADJUST},
        }
    if kind == "torenbeek_transport":
        return _transport(w, raw)
    if kind == "fitted":
        _strict(w, raw, {"kind", "class", *_ADJUST})
        if raw.get("class") not in FITTED_CLASSES:
            raise ProjectError(f"weight_model.class must be one of {sorted(FITTED_CLASSES)}")
        a, c = FITTED_CLASSES[raw["class"]]
        # Same closure form as Raymer's table, with no composite or sweep factor.
        return {
            "kind": "raymer",
            "class": raw["class"],
            "a": a,
            "c": c,
            "composite": False,
            "variable_sweep": False,
            **{k: _opt_num(w, raw, k) for k in _ADJUST},
        }
    if kind in ("roskam", "roskam_custom"):
        if kind == "roskam":
            _strict(w, raw, {"kind", "class", *_ADJUST})
            if raw.get("class") not in ROSKAM_CLASSES:
                raise ProjectError(f"weight_model.class must be one of {sorted(ROSKAM_CLASSES)}")
            a, b = ROSKAM_CLASSES[raw["class"]]
        else:
            _strict(w, raw, {"kind", "a", "b", *_ADJUST})
            a, b = _num(w, "a", raw.get("a"), None), _num(w, "b", raw.get("b"), None)
            if not b > 0:
                raise ProjectError("roskam_custom needs b > 0")
        return {"kind": "roskam", "class": raw.get("class"), "a": float(a), "b": float(b), **{k: _opt_num(w, raw, k) for k in _ADJUST}}
    raise ProjectError(f"weight_model.kind '{kind}' is not supported (simple, raymer, raymer_custom, roskam, roskam_custom, fitted, torenbeek_transport)")


# Layout defaults, as in acd-core layout.rs (LayoutKind::deltas). Missing keys are 1.0 (0.0 for delta_cd0).
LAYOUT_KINDS = {
    "conventional": {},
    "three_surface": {
        "cd0_factor": 1.02,
        "k1_factor": 0.98,
        "cl_max_clean_factor": 0.97,
        "cl_max_takeoff_factor": 0.98,
        "cl_max_landing_factor": 0.98,
        "fixed_fraction_factor": 1.02,
    },
    "canard": {"k1_factor": 1.05, "cl_max_clean_factor": 0.95, "cl_max_takeoff_factor": 0.97, "cl_max_landing_factor": 0.97, "fixed_fraction_factor": 0.98},
    "tandem_wing": {
        "cd0_factor": 1.03,
        "k1_factor": 0.95,
        "cl_max_clean_factor": 1.055,
        "cl_max_takeoff_factor": 0.98,
        "cl_max_landing_factor": 0.98,
        "fixed_fraction_factor": 0.97,
        "wing_mass_factor": 1.05,
    },
    "joined_wing": {
        "cd0_factor": 1.03,
        "k1_factor": 0.93,
        "cl_max_clean_factor": 1.055,
        "cl_max_takeoff_factor": 0.98,
        "cl_max_landing_factor": 0.98,
        "fixed_fraction_factor": 0.97,
        "wing_mass_factor": 0.80,
    },
    "box_wing": {
        "cd0_factor": 1.08,
        "k1_factor": 0.685,
        "cl_max_clean_factor": 1.0,
        "cl_max_takeoff_factor": 0.98,
        "cl_max_landing_factor": 0.98,
        "fixed_fraction_factor": 0.95,
        "wing_mass_factor": 1.10,
    },
    "flying_wing": {
        "cd0_factor": 0.41,
        "k1_factor": 1.57,
        "cl_max_clean_factor": 0.90,
        "cl_max_takeoff_factor": 0.80,
        "cl_max_landing_factor": 0.80,
        "fixed_fraction_factor": 0.80,
        "wing_mass_factor": 0.90,
        "empty_weight_factor": 0.93,
    },
    "blended_wing_body": {
        "cd0_factor": 0.47,
        "k1_factor": 1.32,
        "cl_max_clean_factor": 0.90,
        "cl_max_takeoff_factor": 0.85,
        "cl_max_landing_factor": 0.85,
        "fixed_fraction_factor": 0.85,
        "wing_mass_factor": 1.0,
        "empty_weight_factor": 0.97,
    },
    "twin_boom": {"cd0_factor": 1.06, "fixed_fraction_factor": 1.04, "empty_weight_factor": 1.02},
}
LIFT_SYSTEMS = ("none", "stol", "lift_plus_cruise", "tiltrotor", "vectored_thrust")
DELTA_KEYS = (
    "cd0_factor",
    "k1_factor",
    "cl_max_clean_factor",
    "cl_max_takeoff_factor",
    "cl_max_landing_factor",
    "delta_cd0",
    "fixed_fraction_factor",
    "wing_mass_factor",
    "empty_weight_factor",
)
LIFT_KEYS = ("hover_margin", "disk_loading", "figure_of_merit", "lift_power_specific", "stol_distance")
LIFT_DEFAULTS = {"hover_margin": 1.2, "disk_loading": 500.0, "figure_of_merit": 0.7, "lift_power_specific": 2000.0, "stol_distance": 300.0}


def normalise_layout(raw, oml=None) -> tuple[dict, list[dict]]:
    """Resolve a layout like ``Layout::resolve``. Returns (layout, extra constraints)."""
    if raw is None:
        raw = {}
    if isinstance(raw, str):
        raw = {"kind": raw}
    if not isinstance(raw, dict):
        raise ProjectError("layout must be a name or a table")
    _strict("layout", raw, {"kind", "lift_system", *DELTA_KEYS, *LIFT_KEYS, "lift_system_fraction"})
    kind = raw.get("kind", "conventional")
    if kind not in LAYOUT_KINDS:
        raise ProjectError(f"layout.kind must be one of {sorted(LAYOUT_KINDS)}")
    lift = raw.get("lift_system", "none")
    if lift not in LIFT_SYSTEMS:
        raise ProjectError(f"layout.lift_system must be one of {list(LIFT_SYSTEMS)}")
    for k in (*DELTA_KEYS, *LIFT_KEYS):
        if k != "delta_cd0" and raw.get(k) is not None and not _num("layout", k, raw[k], None) > 0:
            raise ProjectError(f"layout.{k} must be positive")
    if raw.get("figure_of_merit") is not None and raw["figure_of_merit"] > 1.0:
        raise ProjectError("layout.figure_of_merit must be at most 1")
    lsf = raw.get("lift_system_fraction")
    if lsf is not None and not (0.0 <= _num("layout", "lift_system_fraction", lsf, None) < 0.6):
        raise ProjectError("layout.lift_system_fraction must be in [0, 0.6)")

    d = {k: (0.0 if k == "delta_cd0" else 1.0) for k in DELTA_KEYS}
    d.update(LAYOUT_KINDS[kind])
    # A high, shoulder or parasol wing is ~20 % heavier than a low wing (Sadraey Sec. 5.3.1); see layout.rs.
    if isinstance(oml, dict) and oml.get("wing_position") in ("high", "shoulder", "parasol"):
        d["wing_mass_factor"] *= 1.2
    lp = {k: float(raw[k]) if raw.get(k) is not None else LIFT_DEFAULTS[k] for k in LIFT_KEYS}
    fraction = 0.0
    extra = []
    if lift == "stol":
        d["cl_max_takeoff_factor"] *= 1.30
        d["cl_max_landing_factor"] *= 1.30
        d["delta_cd0"] += 0.004
        fraction = 0.02
        dist = lp["stol_distance"]
        extra = [
            {
                "type": "takeoff_roll",
                "name": f"STOL takeoff roll {dist:.0f} m (layout)",
                "altitude": 0.0,
                "distance": dist,
                "mu": 0.04,
                "liftoff_speed_factor": 1.2,
                "rotation_time": 1.0,
                "beta": 1.0,
                "cdr": 0.0,
                "source": "layout",
            },
            {
                "type": "landing_roll",
                "name": f"STOL landing roll {dist:.0f} m (layout)",
                "altitude": 0.0,
                "distance": dist,
                "decel_g": 0.4,
                "touchdown_speed_factor": 1.15,
                "beta": 1.0,
                "cdr": 0.0,
                "source": "layout",
            },
        ]
    elif lift == "lift_plus_cruise":
        d["delta_cd0"] += 0.010
        fraction = None  # hover power / lift_power_specific + 0.03, computed in physics (depends on parameters)
    elif lift == "tiltrotor":
        d["delta_cd0"] += 0.006
        fraction = 0.06
        extra = [{"type": "hover_floor", "name": "Hover power from disk loading (layout)", "beta": 1.0, "cdr": 0.0, "source": "layout"}]
    elif lift == "vectored_thrust":
        d["delta_cd0"] += 0.002
        fraction = 0.03
        extra = [{"type": "hover_floor", "name": "Hover thrust margin (layout)", "beta": 1.0, "cdr": 0.0, "source": "layout"}]
    for k in DELTA_KEYS:
        if raw.get(k) is not None:
            d[k] = float(raw[k])
    if lsf is not None:
        fraction = float(lsf)
    layout = {"kind": kind, "lift_system": lift, **d, "lift_system_fraction": fraction}
    # Lift parameters that still matter after resolution become parameters (sensitivities).
    if lift in ("lift_plus_cruise", "tiltrotor", "vectored_thrust"):
        layout["hover_margin"] = lp["hover_margin"]
    if lift in ("lift_plus_cruise", "tiltrotor"):
        layout["disk_loading"] = lp["disk_loading"]
        layout["figure_of_merit"] = lp["figure_of_merit"]
    if lift == "lift_plus_cruise":
        layout["lift_power_specific"] = lp["lift_power_specific"]
    return layout, extra


def _eta_curve(v) -> list:
    """`[[speed m/s, eta], ...]`: increasing speeds, eta in (0, 1] (mirrors Project::validate)."""
    if not isinstance(v, list):
        raise ProjectError("propulsion.eta_curve must be a list of [speed, eta] points")
    pts = []
    for q in v:
        if not isinstance(q, (list, tuple)) or len(q) != 2:
            raise ProjectError("propulsion.eta_curve points must be [speed, eta]")
        x, y = float(q[0]), float(q[1])
        if not (x >= 0.0 and 0.0 < y <= 1.0):
            raise ProjectError("propulsion.eta_curve points must be [speed >= 0 m/s, eta in (0, 1]]")
        pts.append([x, y])
    if any(b[0] <= a[0] for a, b in zip(pts, pts[1:])):
        raise ProjectError("propulsion.eta_curve speeds must increase")
    return pts


def normalise(raw: dict) -> dict:
    """Return a validated, SI, defaults-filled copy of a raw project dict."""
    if not isinstance(raw, dict):
        raise ProjectError("project must be a table")
    _strict("project", raw, TOP_LEVEL)
    p: dict = {"name": str(raw.get("name", "unnamed")), "units": str(raw.get("units", "si")).lower()}
    if p["units"] not in ("si", "imperial"):
        raise ProjectError("units must be 'si' or 'imperial'")
    p["objective"] = str(raw.get("objective", "takeoff_weight"))
    if p["objective"] not in OBJECTIVES[:3]:
        raise ProjectError(f"objective must be one of {OBJECTIVES[:3]}")
    p["method"] = str(raw.get("method", "mattingly"))
    if p["method"] not in METHODS:
        raise ProjectError(f"method '{p['method']}' is not supported (one of {', '.join(METHODS)})")

    aero_raw = raw.get("aero") or {}
    _strict("aero", aero_raw, (*AERO_REQUIRED, *AERO_DEFAULTS, *AERO_OPTIONAL))
    aero = {}
    for k in AERO_REQUIRED:
        if k not in aero_raw:
            raise ProjectError(f"aero is missing '{k}'")
        aero[k] = _num("aero", k, aero_raw[k], None)
    for k, d in AERO_DEFAULTS.items():
        aero[k] = _num("aero", k, aero_raw.get(k, d), None)
    for k in AERO_OPTIONAL:
        if aero_raw.get(k) is not None:
            aero[k] = _num("aero", k, aero_raw[k], None)
    if aero["cd0"] <= 0 or aero["k1"] <= 0:
        raise ProjectError("aero.cd0 and aero.k1 must be positive")
    for k in ("cl_max_clean", "cl_max_takeoff", "cl_max_landing"):
        if aero[k] > MAX_PLAUSIBLE_CL_MAX:
            raise ProjectError(
                f"aero.{k} = {aero[k]} is not physical (more than {MAX_PLAUSIBLE_CL_MAX}); powered lift is modelled through the layout lift system"
            )
    p["aero"] = aero
    if raw.get("aero_buildup") is not None:
        p["aero_buildup"] = normalise_aero_buildup(raw["aero_buildup"])
    if raw.get("aero_cfd") is not None:
        p["aero_cfd"] = normalise_aero_cfd(raw["aero_cfd"])
    if raw.get("high_lift") is not None:
        p["high_lift"] = normalise_high_lift(raw["high_lift"])

    prop_raw = raw.get("propulsion") or {}
    kind = prop_raw.get("kind")
    if kind not in PROPULSION_DEFAULTS:
        raise ProjectError(f"propulsion.kind must be one of {sorted(PROPULSION_DEFAULTS)}")
    _strict("propulsion", prop_raw, {"kind", "engine", *PROPULSION_DEFAULTS[kind]})
    prop = {"kind": kind}
    for k, d in PROPULSION_DEFAULTS[kind].items():
        v = prop_raw.get(k, d)
        if k == "military":
            prop[k] = bool(v)
        elif k == "eta_curve":
            prop[k] = _eta_curve(v)
        elif k == "lapse":
            if v not in ("piston", "pressure_ratio"):
                raise ProjectError("propulsion.lapse must be 'piston' or 'pressure_ratio'")
            prop[k] = v
        else:
            prop[k] = _num("propulsion", k, v, None)
    if kind == "propeller" and not 0 < prop["eta"] <= 1:
        raise ProjectError("propulsion.eta must be in (0, 1]")
    if prop_raw.get("engine") is not None:
        # Catalog engine: report-only (Rust `acd run` shows the scale factor); checked so a typo fails here too.
        if not isinstance(prop_raw["engine"], str):
            raise ProjectError("propulsion.engine must be a string (an id from `acd engines`)")
        prop["engine"] = prop_raw["engine"]
        try:
            from . import engines

            engines.check_selection(prop)
        except ValueError as e:
            raise ProjectError(str(e)) from None
    p["propulsion"] = prop

    m_raw = raw.get("masses") or {}
    _strict("masses", m_raw, {"payload", *MASS_DEFAULTS})
    if "payload" not in m_raw:
        raise ProjectError("masses is missing 'payload'")
    masses = {"payload": _num("masses", "payload", m_raw["payload"], "mass")}
    for k, d in MASS_DEFAULTS.items():
        masses[k] = _num("masses", k, m_raw.get(k, d), None)
    if not masses["wing_mass_per_area"] > 0:
        raise ProjectError("masses.wing_mass_per_area must be positive")
    if not masses["fuel_reserve_factor"] >= 1:
        raise ProjectError("masses.fuel_reserve_factor must be at least 1 (1.06 = 6 % reserve)")
    p["masses"] = masses

    p["mission"] = []
    for i, s in enumerate(raw.get("mission") or []):
        t = s.get("type")
        if t not in SEGMENT_FIELDS:
            raise ProjectError(f"mission[{i}].type must be one of {sorted(SEGMENT_FIELDS)}")
        _strict(f"mission[{i}] ({t})", s, {"type", "name", *SEGMENT_FIELDS[t], *(("propeller",) if t == "loiter" else ())})
        seg = {"type": t, "name": str(s.get("name", f"segment {i}"))}
        seg.update(_fill(f"mission[{i}]", s, SEGMENT_FIELDS[t], SEGMENT_DIMS))
        if t == "loiter":
            # Propeller loiter flies at 0.866 (L/D)max (Raymer p. 41); default from the propulsion block, like acd-core.
            flag = s.get("propeller")
            seg["propeller"] = (p["propulsion"]["kind"] == "propeller") if flag is None else bool(flag)
        if t == "cruise" and seg["mach"] is None and seg["speed"] is None:
            raise ProjectError(f"mission[{i}] needs 'mach' or 'speed'")
        if t == "cruise" and seg["mach"] is not None and not seg["mach"] > 0:
            raise ProjectError(f"mission segment '{seg['name']}' needs mach > 0")
        if t == "cruise" and seg["speed"] is not None and not seg["speed"] > 0:
            raise ProjectError(f"mission segment '{seg['name']}' needs speed > 0")
        if t == "fixed" and not 0 < seg["fraction"] <= 1:
            raise ProjectError(f"mission segment '{seg['name']}': fraction must be in (0, 1], got {seg['fraction']}")
        if t == "cruise" and not (seg["range"] >= 0 and seg["sfc"] > 0):
            raise ProjectError(f"mission segment '{seg['name']}' needs range >= 0 and sfc > 0")
        if t == "loiter" and not (seg["endurance"] >= 0 and seg["sfc"] > 0):
            raise ProjectError(f"mission segment '{seg['name']}' needs endurance >= 0 and sfc > 0")
        if t == "climb" and not 0.0 < seg["mach"] < 5.0:
            raise ProjectError(f"mission segment '{seg['name']}' needs 0 < mach < 5")
        if t in ("combat", "hover") and not (seg["duration"] >= 0 and seg["sfc"] > 0 and seg["thrust_ratio"] > 0):
            raise ProjectError(f"mission segment '{seg['name']}' needs duration >= 0, thrust_ratio > 0 and sfc > 0")
        p["mission"].append(seg)

    cons = raw.get("constraints") or []
    if not any(c.get("enabled", True) for c in cons):
        raise ProjectError("at least one enabled constraint is required")
    p["constraints"] = []
    for i, c in enumerate(cons):
        t = c.get("type")
        if t not in CONSTRAINT_FIELDS:
            raise ProjectError(f"constraints[{i}].type must be one of {sorted(CONSTRAINT_FIELDS)}")
        _strict(
            f"constraints[{i}] ({t})",
            c,
            {
                "type",
                "name",
                "beta",
                "cdr",
                "delta_isa",
                "enabled",
                "thrust_factor",
                "engines_total",
                *CONSTRAINT_FIELDS[t],
                *(("configuration",) if t in ("stall", "climb_gradient") else ()),
                *(("model",) if t == "landing_roll" else ()),
            },
        )
        if not _flag(f"constraints[{i}]", "enabled", c.get("enabled", True)):
            continue
        con = {"type": t, "name": str(c.get("name", f"constraint {i}"))}
        con.update(_fill(f"constraints[{i}]", c, CONSTRAINT_FIELDS[t], CONSTRAINT_DIMS))
        if t in ("stall", "climb_gradient"):
            con["configuration"] = c.get("configuration", "clean")
            if con["configuration"] not in STALL_CONFIGS:
                raise ProjectError(f"constraints[{i}].configuration must be one of {list(STALL_CONFIGS)}")
        if t == "balanced_field" and not (con["engines"] >= 2 and con["distance"] > 0):
            raise ProjectError(f"constraint '{con['name']}' needs engines >= 2 and a positive distance")
        if t == "landing_roll":
            con["model"] = c.get("model", "simple")
            if con["model"] not in LANDING_MODELS:
                raise ProjectError(f"constraints[{i}].model must be one of {list(LANDING_MODELS)}")
        if "delta_isa" in c:
            con["delta_isa"] = _num(f"constraints[{i}]", "delta_isa", c["delta_isa"], None)
        if "thrust_factor" in c:
            con["thrust_factor"] = _num(f"constraints[{i}]", "thrust_factor", c["thrust_factor"], None)
            if not con["thrust_factor"] > 0:
                raise ProjectError(f"constraint '{con['name']}' needs thrust_factor > 0")
        if "engines_total" in c:
            con["engines_total"] = int(_num(f"constraints[{i}]", "engines_total", c["engines_total"], None))
        con["beta"] = _num(f"constraints[{i}]", "beta", c.get("beta", 1.0), None)
        con["cdr"] = _num(f"constraints[{i}]", "cdr", c.get("cdr", 0.0), None)
        if not (0 < con["beta"] <= 1.2):
            raise ProjectError(f"constraint '{con['name']}' has an unreasonable beta")
        if "mach" in con and con["mach"] is None and con["speed"] is None:
            raise ProjectError(f"constraint '{con['name']}' needs 'mach' or 'speed'")
        p["constraints"].append(con)

    p["technology"] = normalise_technology(raw.get("technology"))
    p["weight_model"] = normalise_weight_model(raw.get("weight_model"))
    sz = normalise_structures(raw.get("structures"), raw.get("loads"))
    if sz is not None:
        p["structures_sizing"] = sz
    p["layout"], extra = normalise_layout(raw.get("layout"), raw.get("oml"))
    p["constraints"].extend(extra)

    sw = raw.get("sweep") or {}
    _strict("sweep", sw, {"ws_min", "ws_max", "n_ws", "n_loading", "loading_max"})
    sweep = {k: _num("sweep", k, sw[k], dims) for k, dims in SWEEP_DIMS.items() if k in sw}
    if len(sweep) != 2:
        raise ProjectError("sweep needs ws_min and ws_max")
    if not (0 < sweep["ws_min"] < sweep["ws_max"]):
        raise ProjectError("sweep needs 0 < ws_min < ws_max")
    sweep["n_ws"] = int(sw.get("n_ws", 400))
    sweep["n_loading"] = int(sw.get("n_loading", 120))
    sweep["loading_max"] = None if sw.get("loading_max") is None else float(sw["loading_max"])
    p["sweep"] = sweep
    if raw.get("tools") is not None:
        if not isinstance(raw["tools"], dict):
            raise ProjectError("[tools] must be a table")
        # Settings of external tools and of the analysis tools (acd_mdo.analysis); read there, not by the sizing engine.
        p["tools"] = raw["tools"]
    if raw.get("uncertainty") is not None:
        p["uncertainty"] = raw["uncertainty"]  # raw table; typed and validated by acd_mdo.robust
    if raw.get("carrier") is not None:
        p["carrier"] = carrier_inputs(raw["carrier"])  # only the inputs of the W/S-only checks (see [mdo.check_constraints])
    if raw.get("stability") is not None:
        p["stability"] = stability_inputs(raw["stability"], raw.get("oml"))  # only what the stability checks of [mdo.check_constraints] read
    if raw.get("balance") is not None:
        p["balance"] = balance_inputs(raw["balance"])  # the CG range (most aft load state) of the same checks
    if raw.get("solar") is not None:
        p["solar"] = solar_inputs(raw["solar"])  # the cruise point of the solar cruise-CL check
    return p


def load(path: str | Path) -> tuple[dict, dict]:
    """Load a ``.toml`` project or a ``.json`` bridge request. Returns ``(project, mdo_options)``."""
    path = Path(path)
    text = path.read_text(encoding="utf-8")
    if path.suffix.lower() == ".json":
        data = json.loads(text)
        return request(data)
    try:
        raw = tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        raise ProjectError(f"project file is not valid: {e}") from None
    return normalise(raw), dict(raw.get("mdo") or {})


def request(data: dict) -> tuple[dict, dict]:
    """Decode a bridge request ``{"project": ..., "options": ...}`` (or a bare project)."""
    if "project" in data:
        return normalise(data["project"]), dict(data.get("options") or {})
    return normalise(data), dict(data.get("mdo") or {})


# ---------------------------------------------------------------------------------------
# Parameters


def parameters(p: dict) -> dict[str, float]:
    """All numeric scalars of a normalised project, keyed by dotted path."""
    out: dict[str, float] = {}
    for sec in ("aero", "propulsion", "masses", "layout", "weight_model") + (("geometry",) if p.get("geometry") else ()):
        for k, v in p[sec].items():
            if k not in _STRUCTURAL and isinstance(v, float):
                out[f"{sec}.{k}"] = v
    for sec in ("mission", "constraints"):
        for i, item in enumerate(p[sec]):
            for k, v in item.items():
                if k not in _STRUCTURAL and isinstance(v, float):
                    out[f"{sec}.{i}.{k}"] = v
    return out


GEOMETRY_KEYS = {
    "aspect_ratio",
    "sweep",
    "thickness",
    "ref_aspect_ratio",
    "ref_sweep",
    "ref_thickness",
    "wing_cd0_share",
    "kappa",
    "wave_drag",
    "ar_exponent",
    "xcm",
    "wing_components",
}


FLAP_TYPES = ("none", "plain", "split", "slotted", "fowler", "double_slotted", "triple_slotted")
LE_DEVICES = ("none", "fixed_slot", "le_flap", "kruger", "slat")
HIGH_LIFT_DEFAULTS = {
    "flap_chord_ratio": 0.25,
    "flap_span_fraction": 0.6,
    "deflection_takeoff_deg": 20.0,
    "deflection_landing_deg": 40.0,
    "extended_chord_ratio": 1.2,
    "sweep_deg": 0.0,
}
HIGH_LIFT_OPTIONAL = ("flapped_area_fraction", "le_span_fraction", "hinge_sweep_deg", "cl_max_section")
HIGH_LIFT_KEYS = {"from_high_lift", "flap_type", "le_device", *HIGH_LIFT_DEFAULTS, *HIGH_LIFT_OPTIONAL}


def normalise_high_lift(raw: dict) -> dict:
    """``[high_lift]``: flap and slat CLmax buildup (acd_core::high_lift); same ranges as ``HighLift::check``."""
    if not isinstance(raw, dict):
        raise ProjectError("[high_lift] must be a table")
    _strict("high_lift", raw, HIGH_LIFT_KEYS)
    out = {"from_high_lift": _flag("high_lift", "from_high_lift", raw.get("from_high_lift", False))}
    for key, allowed, default in (("flap_type", FLAP_TYPES, "slotted"), ("le_device", LE_DEVICES, "none")):
        v = raw.get(key, default)
        if v not in allowed:
            raise ProjectError(f"high_lift.{key} must be one of {', '.join(allowed)}")
        out[key] = v
    for k, d in HIGH_LIFT_DEFAULTS.items():
        out[k] = _num("high_lift", k, raw.get(k, d), None)
    for k in HIGH_LIFT_OPTIONAL:
        out[k] = None if raw.get(k) is None else _num("high_lift", k, raw[k], None)
    area = out["flapped_area_fraction"] if out["flapped_area_fraction"] is not None else out["flap_span_fraction"]
    le = out["le_span_fraction"] if out["le_span_fraction"] is not None else area
    hinge = out["hinge_sweep_deg"] if out["hinge_sweep_deg"] is not None else out["sweep_deg"]
    for k, v, lo, hi in (
        ("flap_chord_ratio", out["flap_chord_ratio"], 0.05, 0.5),
        ("flap_span_fraction", out["flap_span_fraction"], 0.0, 1.0),
        ("flapped_area_fraction", area, 0.0, 1.0),
        ("le_span_fraction", le, 0.0, 1.0),
        ("deflection_takeoff_deg", out["deflection_takeoff_deg"], 0.0, 90.0),
        ("deflection_landing_deg", out["deflection_landing_deg"], 0.0, 90.0),
        ("extended_chord_ratio", out["extended_chord_ratio"], 1.0, 1.6),
        ("sweep_deg", out["sweep_deg"], -60.0, 60.0),
        ("hinge_sweep_deg", hinge, -60.0, 60.0),
    ):
        if not lo <= v <= hi:
            raise ProjectError(f"[high_lift] {k} = {v} must be in [{lo}, {hi}]")
    if out["cl_max_section"] is not None and not 0.3 <= out["cl_max_section"] <= 3.0:
        raise ProjectError(f"[high_lift] cl_max_section = {out['cl_max_section']} must be in [0.3, 3.0]")
    return out


AERO_CFD_KEYS = {"cd0", "k1", "cl_alpha_per_deg", "source", "surrogate"}
SURROGATE_KEYS = {"vars", "lo", "hi", "cd0_coeffs", "k1_coeffs", "points", "rms_cd0", "rms_k1"}
SURROGATE_VARS = {"aspect_ratio", "sweep", "thickness"}


def normalise_aero_cfd(raw: dict) -> dict:
    """``[aero_cfd]``: CFD polar whose cd0 and k1 replace aero.cd0/k1 and any buildup (acd_core::aero_cfd).

    An optional ``surrogate`` (quadratic response surface of cd0 and k1 over the wing geometry
    variables, fitted from a CFD design of experiments) replaces the analytic geometry scaling
    when the optimizer varies the geometry.
    """
    if not isinstance(raw, dict):
        raise ProjectError("[aero_cfd] must be a table")
    _strict("aero_cfd", raw, AERO_CFD_KEYS)
    for k in ("cd0", "k1"):
        if k not in raw:
            raise ProjectError(f"aero_cfd is missing '{k}'")
    cd0, k1 = float(raw["cd0"]), float(raw["k1"])
    if not (0.0 < cd0 < 1.0 and 0.0 < k1 < 2.0):
        raise ProjectError("[aero_cfd] needs 0 < cd0 < 1 and 0 < k1 < 2")
    out = {
        "cd0": cd0,
        "k1": k1,
        "cl_alpha_per_deg": raw.get("cl_alpha_per_deg"),
        "source": str(raw.get("source") or ""),
        "surrogate": None,
    }
    sg = raw.get("surrogate")
    if sg is not None:
        _strict("aero_cfd.surrogate", sg, SURROGATE_KEYS)
        n = len(sg.get("vars", []))
        bad = [v for v in sg.get("vars", []) if v not in SURROGATE_VARS]
        if n == 0 or bad:
            raise ProjectError(f"aero_cfd.surrogate vars must be a non-empty subset of {sorted(SURROGATE_VARS)}")
        lo, hi = [float(x) for x in sg["lo"]], [float(x) for x in sg["hi"]]
        m = 1 + 2 * n + n * (n - 1) // 2
        if len(lo) != n or len(hi) != n or any(h <= lo_ for lo_, h in zip(lo, hi)):
            raise ProjectError("aero_cfd.surrogate needs lo < hi for each variable")
        c0, c1 = [float(x) for x in sg["cd0_coeffs"]], [float(x) for x in sg["k1_coeffs"]]
        if len(c0) != m or len(c1) != m:
            raise ProjectError(f"aero_cfd.surrogate needs {m} coefficients per response for {n} variables")
        out["surrogate"] = {"vars": list(sg["vars"]), "lo": lo, "hi": hi, "cd0_coeffs": c0, "k1_coeffs": c1}
    return out


AERO_BUILDUP_KEYS = {"components", "misc_d_over_q", "leakage_fraction", "roughness", "mach", "altitude_m", "aspect_ratio", "le_sweep_deg"}
COMPONENT_KEYS = {"name", "form", "s_wet", "length", "q", "laminar", "tc", "xc_max", "sweep_max_t_deg", "fineness", "legacy_form_factor"}


def normalise_aero_buildup(raw: dict) -> dict:
    """``[aero_buildup]``: component drag buildup that replaces aero.cd0 and aero.k1 (see acd_core::aero_buildup).

    The Rust bridge sends ``shape`` as a nested table (``form`` inside it); the TOML form is flat.
    """
    if not isinstance(raw, dict):
        raise ProjectError("[aero_buildup] must be a table")
    _strict("aero_buildup", raw, AERO_BUILDUP_KEYS)
    for k in ("mach", "aspect_ratio", "components"):
        if k not in raw:
            raise ProjectError(f"aero_buildup is missing '{k}'")
    comps = []
    for i, c in enumerate(raw["components"]):
        flat = {**{k: v for k, v in c.items() if k != "shape"}, **dict(c.get("shape", {}))}
        _strict(f"aero_buildup.components[{i}]", flat, COMPONENT_KEYS)
        if flat.get("form") not in ("lifting", "fuselage", "nacelle"):
            raise ProjectError(f"aero_buildup.components[{i}].form must be lifting, fuselage or nacelle")
        out = {k: (v if isinstance(v, (str, bool)) else float(v)) for k, v in flat.items()}
        out.setdefault("q", 1.0)
        out.setdefault("laminar", 0.0)
        if out["form"] == "fuselage":
            out.setdefault("legacy_form_factor", False)
        comps.append(out)
    rough = raw.get("roughness")
    return {
        "components": comps,
        "misc_d_over_q": float(raw.get("misc_d_over_q", 0.0)),
        "leakage_fraction": float(raw.get("leakage_fraction", 0.0)),
        "roughness": None if rough is None else float(rough[0] if isinstance(rough, list) else rough),
        "mach": float(raw["mach"]),
        "altitude": float(raw.get("altitude_m", 0.0)),
        "aspect_ratio": float(raw["aspect_ratio"]),
        "le_sweep_deg": float(raw.get("le_sweep_deg", 0.0)),
    }


def normalise_technology(raw) -> dict:
    """``[technology]``: component mass multipliers and the weight-growth margin (Raymer sec. 15.3, Table 15.4)."""
    t = {"structure_factor": 1.0, "propulsion_factor": 1.0, "systems_factor": 1.0, "growth_margin": 0.0}
    if raw is None:
        return t
    if not isinstance(raw, dict):
        raise ProjectError("[technology] must be a table")
    _strict("technology", raw, set(t))
    for k in t:
        if k in raw:
            t[k] = _num("technology", k, raw[k], None)
    for k in ("structure_factor", "propulsion_factor", "systems_factor"):
        if not 0.0 < t[k] <= 2.0:
            raise ProjectError(f"technology.{k} must be in (0, 2]")
    if not 0.0 <= t["growth_margin"] <= 0.5:
        raise ProjectError("technology.growth_margin must be in [0, 0.5]")
    return t


def normalise_structures(raw, loads_raw) -> dict | None:
    """``[structures] use_in_sizing``: wing box and fuselage shell as the structural weight model.

    Returns ``None`` when the table is absent or report-only (``use_in_sizing`` false); the table is
    then ignored, as before. Otherwise the numbers of ``StructuresSpec`` plus the ``[loads]`` table
    for the limit load factor (``acd_core::structures_weight``).
    """
    from .structures import CATEGORY_NMAX, LOADS_DEFAULTS, STRUCTURES_DEFAULTS

    if raw is None:
        return None
    if not isinstance(raw, dict):
        raise ProjectError("[structures] must be a table")
    if not _flag("structures", "use_in_sizing", raw.get("use_in_sizing", False)):
        return None
    _strict("structures", raw, set(STRUCTURES_DEFAULTS))
    sz = {}
    for k, default in STRUCTURES_DEFAULTS.items():
        if k == "use_in_sizing":
            continue
        v = raw.get(k)
        if isinstance(default, bool):
            sz[k] = default if v is None else _flag("structures", k, v)
            continue
        sz[k] = default if v is None else _num("structures", k, v, None)
    for k in (
        "ultimate_factor",
        "aspect_ratio",
        "thickness_to_chord",
        "box_depth_fraction",
        "fty_mpa",
        "ftu_mpa",
        "density_kg_m3",
        "pressure_factor",
        "min_skin_mm",
        "shell_area_factor",
        "wing_non_optimum_factor",
        "fuselage_non_optimum_factor",
        "elastic_modulus_mpa",
        "farrar_efficiency",
        "compression_stress_cap_mpa",
        "rib_pitch_m",
        "box_width_fraction",
        "shear_allowable_fraction",
    ):
        if not sz[k] > 0.0:
            raise ProjectError(f"structures.{k} must be positive")
    if not 0.0 <= sz["poisson_ratio"] < 0.5:
        raise ProjectError("structures.poisson_ratio must be in [0, 0.5)")
    if sz["box_width_fraction"] >= 1.0 or not 0.0 <= sz["elastic_axis_fraction"] < 1.0:
        raise ProjectError("structures.box_width_fraction and elastic_axis_fraction must be below 1")
    for k in ("n_negative", "dive_speed_eas_ms", "vtail_area_m2", "vtail_arm_m", "maneuver_speed_eas_ms"):
        if sz[k] is not None and not sz[k] > 0.0:
            raise ProjectError(f"structures.{k} must be positive")
    if sz["torsion"] and sz["cm0"] != 0.0 and sz["dive_speed_eas_ms"] is None:
        raise ProjectError("structures: torsion with cm0 needs dive_speed_eas_ms")
    vt = [sz[k] is not None for k in ("vtail_area_m2", "vtail_arm_m", "vtail_cp_height_m", "maneuver_speed_eas_ms")]
    if any(vt) != all(vt):
        raise ProjectError("structures: give vtail_area_m2, vtail_arm_m, vtail_cp_height_m and maneuver_speed_eas_ms together")
    if sz["n_limit"] is not None and not sz["n_limit"] > 0.0:
        raise ProjectError("structures.n_limit must be positive")
    if not 0.0 < sz["taper_ratio"] <= 1.0:
        raise ProjectError("structures.taper_ratio must be in (0, 1]")
    if not (0.0 <= sz["wing_mass_fraction"] < 1.0 and sz["wing_fuel_kg"] >= 0.0):
        raise ProjectError("structures.wing_mass_fraction must be in [0, 1) and wing_fuel_kg non-negative")
    if not 0.0 <= sz["fuel_span_start"] < sz["fuel_span_end"] <= 1.0:
        raise ProjectError("structures needs 0 <= fuel_span_start < fuel_span_end <= 1")
    if sz["cabin_delta_p_pa"] < 0.0:
        raise ProjectError("structures.cabin_delta_p_pa must be non-negative")
    if not 0.0 <= sz["fuselage_statistical_fraction"] < 1.0:
        raise ProjectError("structures.fuselage_statistical_fraction must be in [0, 1)")
    if (sz["fuselage_length_m"] is None) != (sz["fuselage_diameter_m"] is None):
        raise ProjectError("structures: give fuselage_length_m and fuselage_diameter_m together")
    for k in ("fuselage_length_m", "fuselage_diameter_m"):
        if sz[k] is not None and not sz[k] > 0.0:
            raise ProjectError(f"structures.{k} must be positive")
    sz["loads"] = None
    if sz["n_limit"] is None:
        if loads_raw is None:
            raise ProjectError("[structures] use_in_sizing needs a limit load factor: set n_limit or add a [loads] table")
        if not isinstance(loads_raw, dict):
            raise ProjectError("[loads] must be a table")
        _strict("loads", loads_raw, set(LOADS_DEFAULTS))
        ld = {}
        for k, default in LOADS_DEFAULTS.items():
            v = loads_raw.get(k)
            ld[k] = default if v is None else (str(v) if k in ("category", "gust") else _num("loads", k, v, None))
        if ld["category"] not in CATEGORY_NMAX:
            raise ProjectError(f"loads.category must be one of {sorted(CATEGORY_NMAX)}")
        if ld["gust"] not in ("far", "raymer", "far25", "far25_continuous", "far25_envelope"):
            raise ProjectError("loads.gust must be 'far', 'raymer', 'far25', 'far25_continuous' or 'far25_envelope'")
        for k in ("mlw_ratio", "mzfw_ratio"):
            if ld[k] is not None and not 0.0 < ld[k] <= 1.0:
                raise ProjectError(f"loads.{k} must be in (0, 1]")
        if ld["max_operating_altitude_m"] is not None and not ld["max_operating_altitude_m"] > 0.0:
            raise ProjectError("loads.max_operating_altitude_m must be positive")
        if ld["vc_eas_ms"] is None:
            raise ProjectError("[structures] use_in_sizing with [loads] needs vc_eas_ms")
        sz["loads"] = ld
    return sz


def normalise_cost(raw: dict) -> dict:
    """Cost model options (``[mdo.cost]``, Raymer ch. 18 modified DAPCA IV); unset keys take ph.COST_DEFAULTS."""
    from .physics import COST_DEFAULTS

    if not isinstance(raw, dict):
        raise ProjectError("[mdo.cost] must be a table")
    unknown = set(raw) - set(COST_DEFAULTS)
    if unknown:
        raise ProjectError(f"unsupported field(s) {', '.join(repr(k) for k in sorted(unknown))} in [mdo.cost]")
    c = {}
    for k, v in raw.items():
        if k == "cargo":
            c[k] = bool(v)
        elif k == "wrap_rates":
            if not isinstance(v, dict) or set(v) - set(COST_DEFAULTS["wrap_rates"]):
                raise ProjectError("cost wrap_rates must be a table with engineering, tooling, quality, manufacturing")
            c[k] = {n: float(x) for n, x in v.items()}
        elif v is None or isinstance(v, bool) or not isinstance(v, (int, float)) or v < 0:
            raise ProjectError(f"cost {k} must be a non-negative number")
        else:
            c[k] = float(v)
    if c.get("quantity", 1.0) < 1 or c.get("engines", 1.0) < 1:
        raise ProjectError("cost quantity and engines must be at least 1")
    return c


def carrier_inputs(raw) -> dict:
    """The ``[carrier]`` inputs the W/S-only checks read, in SI, with the Rust defaults (``CarrierInputs``)."""
    if not isinstance(raw, dict):
        raise ProjectError("[carrier] must be a table")
    speeds = {"catapult_end_speed", "thrust_speed_gain", "wind_over_deck", "ship_speed", "headwind", "sink_rate_capability", "arresting_limit_speed"}
    c = {
        "catapult_end_speed": None,
        "thrust_speed_gain": 5.0 * 1852.0 / 3600.0,
        "wind_over_deck": None,
        "ship_speed": 0.0,
        "headwind": 0.0,
        "launch_speed_margin": 1.10,
        "air_density_kg_m3": 1.13,
        "landing_mass_fraction": 0.85,
        "approach_margin": 1.2,
        "glideslope_deg": 3.5,
        "sink_rate_capability": 6.0,
        "arresting_limit_speed": None,
    }
    for k in c:
        if raw.get(k) is not None:
            c[k] = _num("carrier", k, raw[k], "speed" if k in speeds else None)
    c["arresting_limit_mass"] = raw.get("arresting_limit_mass") is not None
    c["wod"] = c["wind_over_deck"] if c["wind_over_deck"] is not None else c["ship_speed"] + c["headwind"]
    return c


STABILITY_CLASSES = (
    "sailplane",
    "homebuilt",
    "ga_single",
    "ga_twin",
    "agricultural",
    "twin_turboprop",
    "flying_boat",
    "jet_trainer",
    "jet_fighter",
    "military_cargo",
    "jet_transport",
)


def stability_inputs(raw, oml=None) -> dict:
    """The ``[stability]`` inputs the static margin and tail volume checks read, with the Rust defaults.

    Mirrors the fields of ``acd_core::stability::StabilityInputs`` used by ``analyse`` for the neutral
    point, static margin and tail volumes, and the range check of ``StabilityInputs::check``.
    """
    if not isinstance(raw, dict):
        raise ProjectError("[stability] must be a table")
    cls = raw.get("class", "ga_single")
    if cls not in STABILITY_CLASSES:
        raise ProjectError(f"[stability] class '{cls}' is not one of {', '.join(STABILITY_CLASSES)}")
    d = {
        "aspect_ratio": 8.0,
        "taper": 0.45,
        "sweep_quarter_deg": 0.0,
        "mach": 0.2,
        "htail_volume": 0.0,
        "vtail_volume": 0.0,
        "htail_aspect_ratio": 4.0,
        "tail_sweep_quarter_deg": 10.0,
        "tail_efficiency": 0.9,
        "fuselage_length_m": 0.0,
        "fuselage_diameter_m": 0.0,
        "tail_arm_fuselage_frac": 0.6,
        "wing_ac_mac": 0.25,
        "cg_mac": 0.25,
    }
    out = {"class": cls}
    for k, v in d.items():
        out[k] = _num("stability", k, raw[k], None) if raw.get(k) is not None else v
    # Tail arrangement ([stability] tail_type, else [oml] tail): scales the typical volumes and the
    # default tail efficiency, as in acd_vehicle::stability::TailType.
    tt = raw.get("tail_type") or (oml.get("tail") if isinstance(oml, dict) else None)
    tt = "twin_fin" if tt == "h_tail" else tt
    out["tail_type"] = tt if tt in ("conventional", "t_tail", "v_tail", "cruciform", "twin_fin") else "conventional"
    ok = (
        1.0 < out["aspect_ratio"] <= 100.0
        and abs(_num("stability", "sweep_quarter_deg", raw.get("sweep_quarter_deg", 0.0), None)) < 80.0
        and abs(out["tail_sweep_quarter_deg"]) < 80.0
        and abs(_num("stability", "dihedral_deg", raw.get("dihedral_deg", 0.0), None)) < 45.0
        and -1.0 <= out["cg_mac"] <= 2.0
        and -1.0 <= out["wing_ac_mac"] <= 2.0
        and 0.0 < out["taper"] <= 1.5
        and out["htail_aspect_ratio"] > 0.5
        and 0.0 < out["tail_efficiency"] <= 1.2
        and 0.1 < out["tail_arm_fuselage_frac"] < 1.0
        and 0.0 <= out["mach"] < 1.0
        and out["htail_volume"] >= 0.0
        and out["vtail_volume"] >= 0.0
        and out["fuselage_length_m"] >= 0.0
        and out["fuselage_diameter_m"] >= 0.0
    )
    if not ok:
        raise ProjectError(
            "[stability] has a value out of range (aspect ratios, taper, sweep, dihedral, CG, efficiency, arm fraction, Mach, control surface ratios)"
        )
    return out


def balance_inputs(raw) -> dict:
    """The ``[balance]`` items that place the most aft CG: stations (m), masses (kg) and pool fractions."""
    if not isinstance(raw, dict):
        raise ProjectError("[balance] must be a table")

    def items(kind, mass_ok):
        out = []
        for it in raw.get(kind) or []:
            if not isinstance(it, dict):
                raise ProjectError(f"[[balance.{kind}]] items must be tables")
            frac, mass = it.get("fraction"), it.get("mass")
            if (frac is None) == (mass is None) or (mass is not None and not mass_ok):
                raise ProjectError(f"[[balance.{kind}]] `{it.get('name', '')}`: give a fraction" + (" or a mass" if mass_ok else ""))
            if (it.get("station") is None) == (it.get("mac_frac") is None):
                raise ProjectError(f"[[balance.{kind}]] `{it.get('name', '')}`: give a station or a mac_frac")
            out.append(
                {
                    "fraction": None if frac is None else float(frac),
                    "mass": None if mass is None else _num("balance", "mass", mass, "mass"),
                    "station": None if it.get("station") is None else _num("balance", "station", it["station"], "length"),
                    "mac_frac": None if it.get("mac_frac") is None else float(it["mac_frac"]),
                }
            )
        return out

    out = {
        "mac_le_station": _num("balance", "mac_le_station", raw["mac_le_station"], "length") if raw.get("mac_le_station") is not None else 0.0,
        "mac": _num("balance", "mac", raw["mac"], "length") if raw.get("mac") is not None else 0.0,
        "landing_fuel_fraction": float(raw.get("landing_fuel_fraction") or 0.0),
        "empty": items("empty", False),
        "crew": items("crew", True),
        "payload": items("payload", True),
        "fuel_tank": items("fuel_tank", False),
    }
    if not out["empty"]:
        raise ProjectError("[balance] needs at least one [[balance.empty]] group with a fraction of the empty weight")
    return out


def solar_inputs(raw) -> dict:
    """The ``[solar]`` inputs of the cruise-CL check: cruise altitude and speed, and whether the mass or area is overridden."""
    if not isinstance(raw, dict):
        raise ProjectError("[solar] must be a table")
    return {
        "altitude": _num("solar", "altitude", raw["altitude"], "length") if raw.get("altitude") is not None else 0.0,
        "speed": _num("solar", "speed", raw["speed"], "speed") if raw.get("speed") is not None else 0.0,
        "mass_given": raw.get("mass") is not None,
        "area_given": raw.get("wing_area_m2") is not None,
    }


CHECK_SECTIONS = ("carrier", "stability", "solar")
CARRIER_WS_CHECKS = (
    "Wing loading over Eq. 5.10 limit",
    "Approach sink rate",
    "Engaging speed over arresting gear limit",
)
STABILITY_CHECKS = ("Static margin at this CG", "Horizontal tail volume coefficient", "Vertical tail volume coefficient")
SOLAR_CHECKS = ("Cruise CL over 0.9 CLmax",)
CHECK_OF_SECTION = {"carrier": CARRIER_WS_CHECKS, "stability": STABILITY_CHECKS, "solar": SOLAR_CHECKS}


def normalise_check_constraints(raw, carrier, stability=None, balance=None, solar=None) -> dict | None:
    """Design checks used as optimizer constraints (``[mdo.check_constraints]``), or ``None`` when off.

    Mirrors ``with_checks`` in ``crates/acd-mdo/src/native.rs`` (same errors, same order). ``carrier``,
    ``stability``, ``balance`` and ``solar`` are the project's normalised tables (``carrier_inputs``,
    ``stability_inputs``, ``balance_inputs``, ``solar_inputs``), ``None`` when absent. The result carries the
    selected check names and those inputs in SI, so the physics needs no unit parsing.
    """
    if raw is None:
        return None
    if not isinstance(raw, dict):
        raise ProjectError("[mdo.check_constraints] must be a table")
    unknown = set(raw) - {"enabled", "sections", "checks"}
    if unknown:
        raise ProjectError(f"unsupported field(s) {', '.join(repr(k) for k in sorted(unknown))} in [mdo.check_constraints]")
    if not _flag("[mdo.check_constraints]", "enabled", raw.get("enabled", False)):
        return None

    def names(key, default):
        v = raw.get(key, default)
        if not isinstance(v, list) or not all(isinstance(x, str) for x in v):
            raise ProjectError(f"[mdo.check_constraints] {key} must be a list of strings")
        return v

    sections = names("sections", ["carrier"])
    for sec in sections:
        if sec not in CHECK_SECTIONS:
            raise ProjectError(f"[mdo.check_constraints] section '{sec}' cannot be a constraint (constrainable: {', '.join(CHECK_SECTIONS)})")
    tables = {"carrier": carrier, "stability": stability, "solar": solar}
    for sec in CHECK_SECTIONS:
        if sec in sections and not isinstance(tables[sec], dict):
            raise ProjectError(f"[mdo.check_constraints] selects section '{sec}' but the project has no [{sec}] table")
    available = []
    if "carrier" in sections:
        available += [n for n, _ in _carrier_limits(carrier, 1.0, 1.0)]
    if "stability" in sections:
        available += list(STABILITY_CHECKS)
    if "solar" in sections and not (solar["mass_given"] or solar["area_given"]) and solar["speed"] > 0.0:
        available += list(SOLAR_CHECKS)
    chosen = names("checks", available)
    every = [n for sec in CHECK_SECTIONS for n in CHECK_OF_SECTION[sec]]
    for n in chosen:
        sec = next((s for s in CHECK_SECTIONS if n in CHECK_OF_SECTION[s]), None)
        if sec is None:
            raise ProjectError(f"[mdo.check_constraints] unknown check '{n}' (choose from: {', '.join(every)})")
        if sec not in sections:
            raise ProjectError(f"[mdo.check_constraints] check '{n}' belongs to section '{sec}', which is not in sections")
        if n not in available:
            if sec == "solar":
                raise ProjectError(
                    f"[mdo.check_constraints] check '{n}' has no limit with this [solar] table (mass and wing_area_m2 must be unset: the check follows the sized W/S)"
                )
            raise ProjectError(f"[mdo.check_constraints] check '{n}' has no limit with this [{sec}] table (a needed input is missing)")
    if any(n in STABILITY_CHECKS for n in chosen) and balance is not None and not balance["fuel_tank"]:
        raise ProjectError("[mdo.check_constraints] [balance] needs at least one [[balance.fuel_tank]] to place the most aft CG")
    out = {"checks": list(chosen), "carrier": dict(carrier) if carrier else None}
    if any(n in STABILITY_CHECKS for n in chosen):
        out["stability"] = dict(stability)
        out["balance"] = balance
    if any(n in SOLAR_CHECKS for n in chosen):
        out["solar"] = dict(solar)
    return out


def _carrier_limits(c: dict, cl_to, cl_land) -> list[tuple[str, object]]:
    """``physics.carrier_ws_limits`` without the import cycle: ``(name, W/S ceiling)`` pairs."""
    from .physics import carrier_ws_limits

    return carrier_ws_limits(c, cl_to, cl_land)


def normalise_geometry(raw: dict) -> dict:
    """Wing-geometry design space (``[mdo.geometry]``): the initial/reference planform.

    The project's polar is taken to belong to the reference geometry (``ref_*``, default the
    values given here); the engine scales it as geometry moves. Angles are in degrees.
    """
    if not isinstance(raw, dict):
        raise ProjectError("[mdo.geometry] must be a table")
    unknown = set(raw) - GEOMETRY_KEYS
    if unknown:
        raise ProjectError(f"unsupported field(s) {', '.join(repr(k) for k in sorted(unknown))} in [mdo.geometry]")
    if "aspect_ratio" not in raw:
        raise ProjectError("[mdo.geometry] needs 'aspect_ratio'")
    g = {
        "aspect_ratio": float(raw["aspect_ratio"]),
        "sweep": float(raw.get("sweep", 0.0)),
        "thickness": float(raw.get("thickness", 0.10)),
        "wing_cd0_share": float(raw.get("wing_cd0_share", 0.30)),
        "kappa": float(raw.get("kappa", 0.87)),
        "ar_exponent": float(raw.get("ar_exponent", 0.5)),
        "xcm": float(raw.get("xcm", 0.3)),
        "wave_drag": bool(raw.get("wave_drag", True)),
        "wing_components": [str(n) for n in raw.get("wing_components", [])],
    }
    for k in ("aspect_ratio", "sweep", "thickness"):
        g["ref_" + k] = float(raw.get("ref_" + k, g[k]))
    if not 0.05 <= g["xcm"] <= 0.95:
        raise ProjectError("geometry xcm (chordwise position of maximum thickness) must be in [0.05, 0.95]")
    if g["aspect_ratio"] <= 0 or g["ref_aspect_ratio"] <= 0:
        raise ProjectError("geometry aspect_ratio must be positive")
    if not (0.0 < g["thickness"] < 0.5 and 0.0 < g["ref_thickness"] < 0.5):
        raise ProjectError("geometry thickness (t/c) must be in (0, 0.5)")
    if not (0.0 <= abs(g["sweep"]) < 80.0 and abs(g["ref_sweep"]) < 80.0):
        raise ProjectError("geometry sweep must be within +-80 degrees")
    if not 0.0 <= g["wing_cd0_share"] <= 1.0:
        raise ProjectError("geometry wing_cd0_share must be in [0, 1]")
    return g


def param_dim(p: dict, path: str) -> str | None:
    parts = path.split(".")
    key = parts[-1]
    if parts[0] == "constraints":
        return CONSTRAINT_DIMS.get(key)
    if parts[0] == "mission":
        return SEGMENT_DIMS.get(key)
    if parts[0] == "masses":
        return MASS_DIMS.get(key)
    if path == "weight_model.reference_wing_loading":
        return "wing_loading"
    return None


def param_label(p: dict, path: str) -> str:
    parts = path.split(".")
    if parts[0] in ("constraints", "mission"):
        return f"{p[parts[0]][int(parts[1])]['name']}: {parts[2]}"
    return path


def with_params(p: dict, values: dict) -> dict:
    """Shallow-structured copy of ``p`` with parameters replaced (values may be complex)."""
    q = {
        "name": p["name"],
        "units": p["units"],
        "objective": p["objective"],
        "aero": dict(p["aero"]),
        "propulsion": dict(p["propulsion"]),
        "masses": dict(p["masses"]),
        "method": p["method"],
        "layout": dict(p["layout"]),
        "weight_model": dict(p["weight_model"]),
        "mission": [dict(s) for s in p["mission"]],
        "constraints": [dict(c) for c in p["constraints"]],
        "sweep": p["sweep"],
    }
    if p.get("geometry"):
        q["geometry"] = dict(p["geometry"])
    if p.get("aero_buildup"):
        q["aero_buildup"] = p["aero_buildup"]
    if p.get("aero_cfd"):
        q["aero_cfd"] = dict(p["aero_cfd"])
    if p.get("high_lift"):
        q["high_lift"] = dict(p["high_lift"])
    if p.get("cost"):
        q["cost"] = dict(p["cost"])
    if p.get("check_constraints"):
        q["check_constraints"] = p["check_constraints"]
    if p.get("technology"):
        q["technology"] = dict(p["technology"])
    if p.get("structures_sizing"):
        q["structures_sizing"] = p["structures_sizing"]
    if p.get("plugin"):
        q["plugin"] = p["plugin"]
    for path, v in values.items():
        parts = path.split(".")
        if len(parts) == 2:
            q[parts[0]][parts[1]] = v
        else:
            q[parts[0]][int(parts[1])][parts[2]] = v
    return q


def set_param(p: dict, path: str, value: float) -> dict:
    q = copy.deepcopy(p)
    parts = path.split(".")
    target = q[parts[0]] if len(parts) == 2 else q[parts[0]][int(parts[1])]
    key = parts[-1]
    if key not in target or not isinstance(target[key], float):
        raise ProjectError(f"'{path}' is not a numeric parameter of this project")
    target[key] = float(value)
    return q


def input_name(path: str) -> str:
    """OpenMDAO-safe variable name for a parameter path."""
    return "p__" + path.replace(".", "__")
