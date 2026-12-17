"""Command line: ``python -m acd_mdo PROJECT [--out DIR]`` or ``python -m acd_mdo --stdin``.

``--stdin`` reads a bridge request ``{"project": ..., "options": ..., "reference": ...}`` and
writes the result JSON to stdout. Errors are reported as ``{"error": "..."}`` with exit code 2
so the caller always receives JSON.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import warnings
from pathlib import Path


def _write_outputs(result: dict, out: Path, units: str | None) -> list[str]:
    from . import report

    out.mkdir(parents=True, exist_ok=True)
    files = {
        "mdo.json": json.dumps(result, indent=2),
        "mdo_report.html": report.html_report(result, units),
        "mdo_constraints.csv": report.constraints_csv(result),
        "mdo_sensitivities.csv": report.sensitivities_csv(result),
    }
    if "pareto" in result:
        files["mdo_pareto.csv"] = report.pareto_csv(result)
    if "parametric" in result:
        files["mdo_parametric.csv"] = report.parametric_csv(result)
    if result.get("doe", {}).get("rows"):
        files["mdo_doe.csv"] = report.doe_csv(result)
    for name, text in files.items():
        (out / name).write_text(text, encoding="utf-8")
    return list(files)


def _leave(code: int, live: bool) -> int:
    """Exit code for the stdin protocol. In live mode the process ends right here: the cancel listener thread is
    blocked reading stdin, and on Windows interpreter shutdown can wait on it (and on pool workers) indefinitely,
    which would leave the caller waiting on a process that has already produced its answer."""
    if live:
        sys.stdout.flush()
        sys.stderr.flush()
        os._exit(code)
    return code


def _vtol(a) -> int:
    from dataclasses import asdict

    from . import rotorcraft as rc

    if not a.project:
        print("error: give a vertical-lift project file", file=sys.stderr)
        return 2
    try:
        p = rc.load(a.project)
        if a.sweep:
            lo, _, hi = a.sweep.partition(",")
            out = rc.disk_loading_sweep(p, float(lo), float(hi))
        elif a.optimize:
            out = rc.optimize(p)
        else:
            out = asdict(rc.size(p))
    except (rc.VtolError, ValueError, OSError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    print(json.dumps(out, indent=2))
    return 0


_STDIN_CACHE: list = []


def _stdin_tool() -> bool:
    """True when the stdin request names an analysis tool (the text is kept for _run_tool)."""
    import io

    text = sys.stdin.read()
    _STDIN_CACHE.append(text)
    sys.stdin = io.StringIO(text)  # the optimizer path reads the same text
    try:
        return "tool" in json.loads(text)
    except ValueError:
        return False


def _run_tool(a) -> int:
    """``--tool NAME PROJECT`` or a stdin request ``{"tool": NAME, "project": ...}`` -> tool result."""
    from . import analysis
    from .analysis.common import ToolError
    from .optimize import MdoError
    from .project import ProjectError, load, request

    try:
        if a.stdin:
            data = json.loads(_STDIN_CACHE[0] if _STDIN_CACHE else sys.stdin.read())
            name = data["tool"]
            p, _ = request(data)
            design = data.get("design")
        else:
            name = a.tool
            if not a.project:
                raise ToolError("give a project file")
            p, _ = load(a.project)
            design = None
        result = analysis.run_tool(name, p, design)
        if a.stdin or a.json:
            json.dump(result, sys.stdout, indent=None if a.stdin else 2)
            sys.stdout.write("\n")
        else:
            print(analysis.summary(name, result))
        return 0
    except (ToolError, ProjectError, MdoError, ValueError, KeyError, OSError) as e:
        if a.stdin:
            json.dump({"error": str(e)}, sys.stdout)
            sys.stdout.write("\n")
        else:
            print(f"error: {e}", file=sys.stderr)
        return 2


def _robust_main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(prog="acd_mdo robust", description="Robust design from the project's [uncertainty] table")
    ap.add_argument("project")
    ap.add_argument("--samples", type=int)
    ap.add_argument("--seed", type=int)
    ap.add_argument("--reliability", type=float)
    ap.add_argument("--no-polish", action="store_true", help="skip the OpenMDAO SLSQP polish of the sample-average answer")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args(argv)
    warnings.simplefilter("ignore")
    from . import robust
    from .project import ProjectError, load

    try:
        p, _ = load(a.project)
        r = robust.find(p, a.samples, a.seed, a.reliability, polish=not a.no_polish)
    except (ProjectError, OSError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    print(json.dumps(r, indent=2) if a.json else robust.summary(r))
    return 0


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if args and args[0] == "robust":
        return _robust_main(args[1:])
    ap = argparse.ArgumentParser(prog="acd_mdo", description="OpenMDAO optimization for acd project files")
    ap.add_argument("project", nargs="?", help="project .toml (or a bridge request .json)")
    ap.add_argument("--stdin", action="store_true", help="read a JSON request from stdin, write JSON to stdout")
    ap.add_argument("--out", type=Path, help="write mdo.json, mdo_report.html and CSV tables here")
    ap.add_argument("--units", choices=["si", "imperial"], help="display units (default: the project's)")
    ap.add_argument("--json", action="store_true", help="print the full result JSON instead of the summary")
    ap.add_argument("--set", action="append", default=[], metavar="KEY=VALUE", help="override an [mdo] option, e.g. --set multistart=8 --set optimizer=COBYLA")
    ap.add_argument(
        "--plugin", action="append", default=[], metavar="PATH", help="load a plugin .py file or folder (repeatable); see docs 'Scripting API and plugins'"
    )
    ap.add_argument(
        "--live",
        action="store_true",
        help="with --stdin: first line is the request, then stream ACD-PROGRESS events on stderr; 'cancel' on stdin stops the run",
    )
    ap.add_argument(
        "--vtol", action="store_true", help="treat PROJECT as a vertical-lift project (examples-vtol/*.toml): size it, or with --optimize minimise gross mass"
    )
    ap.add_argument("--sweep", metavar="MIN,MAX", help="with --vtol: disk-loading sweep (N/m2)")
    ap.add_argument(
        "--optimize",
        action="store_true",
        help="with --vtol: OpenMDAO minimisation of gross mass over disk loading, wing loading, figure of merit and tip speed",
    )

    ap.add_argument("--tool", metavar="NAME", help="run an analysis tool (oas, openconcept) on the sized project instead of the optimizer")
    ap.add_argument("--tools", action="store_true", help="list the analysis tools and whether their Python packages are installed (JSON)")
    ap.add_argument("--version", action="store_true", help="print engine and library versions as JSON")
    a = ap.parse_args(args)
    warnings.simplefilter("ignore")
    # Windows consoles default to a legacy code page (cp1252) that cannot print λ, ² or ≤.
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")

    if a.version:
        import numpy
        import openmdao
        import scipy

        from . import __version__
        from .optimize import capabilities

        print(
            json.dumps(
                {
                    "acd_mdo": __version__,
                    "openmdao": openmdao.__version__,
                    "numpy": numpy.__version__,
                    "scipy": scipy.__version__,
                    "python": sys.version.split()[0],
                    "capabilities": capabilities(),
                }
            )
        )
        return 0

    if a.vtol:
        return _vtol(a)

    if a.tools:
        from . import analysis

        print(json.dumps(analysis.available()))
        return 0

    from .optimize import MdoError, run
    from .project import ProjectError, load, request

    if a.tool or (a.stdin and not a.live and _stdin_tool()):
        return _run_tool(a)

    if a.stdin:
        from . import progress

        try:
            if a.live:
                data = json.loads(sys.stdin.readline())
                progress.enable()
                progress.listen_for_cancel()
            else:
                data = json.loads(sys.stdin.read())
            p, opts = request(data)
            result = run(p, opts, data.get("reference"))
            if data.get("out"):
                result["written"] = _write_outputs(result, Path(data["out"]), data.get("units"))
            if data.get("summary"):
                from .report import summary

                result["summary_text"] = summary(result, data.get("units"))
        except (ProjectError, MdoError, ValueError, KeyError) as e:
            json.dump({"error": str(e)}, sys.stdout)
            sys.stdout.write("\n")
            return _leave(2, a.live)
        except Exception:
            if progress.cancelled():  # OpenMDAO may wrap the Cancelled raised inside a component
                json.dump({"error": "cancelled", "cancelled": True}, sys.stdout)
                sys.stdout.write("\n")
                return _leave(3, a.live)
            raise
        progress.emit("done")
        json.dump(result, sys.stdout)
        sys.stdout.write("\n")  # one line: the Rust bridge reads exactly one line (see live.rs)
        return _leave(0, a.live)

    if not a.project:
        ap.error("give a project file or --stdin")
    try:
        p, opts = load(a.project)
        for kv in a.set:
            k, _, v = kv.partition("=")
            try:
                opts[k.strip()] = json.loads(v)
            except json.JSONDecodeError:
                opts[k.strip()] = v
        if a.plugin:
            cfg = dict(opts.get("plugin") or {})
            cfg["files"] = [*cfg.get("files", []), *(str(Path(x).resolve()) for x in a.plugin)]
            opts["plugin"] = cfg
        result = run(p, opts)
    except (ProjectError, MdoError, ValueError, OSError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    if a.json:
        print(json.dumps(result, indent=2))
    else:
        from .report import summary

        print(summary(result, a.units))
    if a.out:
        files = _write_outputs(result, a.out, a.units)
        print(f"wrote {', '.join(files)} to {a.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
