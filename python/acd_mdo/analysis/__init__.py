"""Analysis tools built on OpenMDAO packages (OpenAeroStruct, pyCycle, Dymos, OpenConcept).

Each tool module exposes ``run(project, design=None) -> dict`` and is listed in ``TOOLS``. The tools
are optional: a missing package is reported by ``available()`` and by a clear ``ToolError``.
"""

from __future__ import annotations

import importlib

from .common import ToolError, have

# name -> (module, python packages it needs, one-line description)
TOOLS: dict[str, tuple[str, tuple[str, ...], str]] = {
    "oas": ("oas", ("openaerostruct",), "OpenAeroStruct coupled wing aerodynamics and structures"),
    "openconcept": ("openconcept_tool", ("openconcept",), "OpenConcept electric / series-hybrid propulsion sizing (screening estimate)"),
    "dymos": ("dymos_tool", ("dymos",), "Dymos fuel-optimal mission profile (climb, cruise, loiter, descent)"),
    "pycycle": ("pycycle_tool", ("pycycle.api",), "pyCycle turbojet deck: thrust lapse and TSFC over altitude and Mach"),
}


def available() -> list[dict]:
    """Tool name, description, and whether its packages import."""
    out = []
    for name, (_, pkgs, desc) in TOOLS.items():
        missing = [k for k in pkgs if not have(k)]
        out.append({"name": name, "description": desc, "packages": list(pkgs), "available": not missing, "missing": missing})
    return out


def run_tool(name: str, p: dict, design: dict | None = None) -> dict:
    import contextlib
    import io

    if name not in TOOLS:
        raise ToolError(f"unknown analysis tool '{name}'; available: {', '.join(TOOLS)}")
    mod, pkgs, _ = TOOLS[name]
    missing = [k for k in pkgs if not have(k)]
    if missing:
        raise ToolError(f"tool '{name}' needs the Python package(s) {', '.join(missing)}: pip install {' '.join(missing)}")
    m = importlib.import_module(f".{mod}", __name__)
    # OpenMDAO solvers print to stdout, which carries the JSON reply in the bridge protocol.
    # Its output folders (<script>_out: coloring files, recordings) go to a throwaway directory, not the user's working one.
    import os
    import tempfile

    old = {k: os.environ.get(k) for k in ("OPENMDAO_WORKDIR", "OPENMDAO_REPORTS")}
    with tempfile.TemporaryDirectory(prefix="acd_om_") as work:
        os.environ["OPENMDAO_WORKDIR"] = work
        os.environ["OPENMDAO_REPORTS"] = "0"
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                return m.run(p, design)
        finally:
            for k, v in old.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v


def summary(name: str, result: dict) -> str:
    return importlib.import_module(f".{TOOLS[name][0]}", __name__).summary(result)
