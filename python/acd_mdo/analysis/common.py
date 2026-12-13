"""Shared inputs for the analysis tools: the sized design point, wing planform and flight condition.

Every tool starts from the same place: size the aircraft with the project's own engine, then take the
design wing area and masses plus a few extra inputs from the project's ``[tools]`` table. The planform
inputs are the ones the external tools already share (``[tools.inputs]``: aspect_ratio, taper,
sweep_le_deg, thickness_ratio, load_factor), so one set of numbers drives every tool.
"""

from __future__ import annotations

import math

from .. import physics as ph

G0 = ph.G0


class ToolError(RuntimeError):
    """A tool could not run (missing package, bad input, solver failure). The message is user-facing."""


def need(module: str, package: str | None = None, extra: str = ""):
    """Import ``module`` or raise a ToolError that says how to install it."""
    import importlib

    try:
        return importlib.import_module(module)
    except ImportError as e:
        pkg = package or module.split(".")[0]
        raise ToolError(f"this tool needs the Python package '{pkg}' ({e}). Install it with: pip install {pkg}{extra}") from None


def have(module: str) -> bool:
    import importlib.util

    try:
        return importlib.util.find_spec(module) is not None
    except (ImportError, ValueError):
        return False


def table(p: dict, name: str) -> dict:
    """``[tools.<name>]`` of the project (empty when absent)."""
    t = (p.get("tools") or {}).get(name) or {}
    if not isinstance(t, dict):
        raise ToolError(f"[tools.{name}] must be a table")
    return dict(t)


def check_keys(where: str, t: dict, allowed: set[str]) -> None:
    bad = sorted(set(t) - allowed)
    if bad:
        raise ToolError(f"unsupported field(s) {', '.join(repr(k) for k in bad)} in [{where}]; allowed: {', '.join(sorted(allowed))}")


def number(where: str, t: dict, key: str, default: float, lo: float | None = None, hi: float | None = None) -> float:
    v = t.get(key, default)
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
        raise ToolError(f"{where}.{key} must be a number")
    v = float(v)
    if (lo is not None and v < lo) or (hi is not None and v > hi):
        raise ToolError(f"{where}.{key} = {v} is outside [{lo}, {hi}]")
    return v


def sized_design(p: dict, design: dict | None = None) -> dict:
    """The design point the tools analyse: an MDO/sizing ``design`` dict if given, otherwise size the project now."""
    if design is not None:
        return design
    from ..optimize import run

    res = run(p, {"multistart": 0, "check_totals": False})
    if res["status"] == "infeasible":
        raise ToolError("the project has no feasible design point; fix the requirements before running an analysis tool")
    return res["design"]


def planform(p: dict, design: dict) -> dict:
    """Wing planform from the design wing area and ``[tools.inputs]``."""
    t = table(p, "inputs")
    s = float(design["wing_area"])
    ar = number("tools.inputs", t, "aspect_ratio", 8.0, 0.5, 40.0)
    taper = number("tools.inputs", t, "taper", 0.4, 0.05, 1.0)
    sweep = number("tools.inputs", t, "sweep_le_deg", 0.0, -60.0, 80.0)
    tc = number("tools.inputs", t, "thickness_ratio", 0.12, 0.02, 0.4)
    span = math.sqrt(ar * s)
    root = 2.0 * s / (span * (1.0 + taper))
    return {
        "wing_area": s,
        "aspect_ratio": ar,
        "taper": taper,
        "sweep_le_deg": sweep,
        "thickness_ratio": tc,
        "span": span,
        "root_chord": root,
        "tip_chord": root * taper,
        "mac": 2.0 / 3.0 * root * (1.0 + taper + taper**2) / (1.0 + taper),
    }


def cruise_condition(p: dict, design: dict | None = None) -> dict:
    """Flight condition of the first cruise segment (the project's design cruise)."""
    seg = next((s for s in p["mission"] if s["type"] == "cruise"), None)
    if seg is None:
        raise ToolError("the project's mission has no cruise segment; the tool needs one for its flight condition")
    h = float(seg.get("altitude") or 0.0)
    a = ph.isa(h)
    speed = seg.get("speed")
    mach = seg.get("mach")
    if mach:
        v = float(mach) * float(a.sound_speed)
    elif speed:
        v = float(speed)
    else:
        raise ToolError(f"cruise segment '{seg['name']}' has neither mach nor speed")
    t = float(a.temperature)
    mu = 1.458e-6 * t**1.5 / (t + 110.4)  # Sutherland
    return {
        "altitude": h,
        "mach": v / float(a.sound_speed),
        "speed": v,
        "rho": float(a.density),
        "speed_of_sound": float(a.sound_speed),
        "temperature": t,
        "mu": mu,
        "re_per_m": float(a.density) * v / mu,
        "segment": seg["name"],
    }
