"""Run every example project through both engines and keep the outputs for the user guide.

The guide quotes real program output: each page includes the text files written here with
``literalinclude``, and ``make_figures.py`` plots the JSON and CSV results. Re-run this script
(then ``make_figures.py``) whenever the engines change, so the guide never shows stale numbers.

    cargo build --release -p acd -p acd-mdo
    python docs/tools/run_examples.py          # writes docs/_generated/
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "target" / "release"
GEN = ROOT / "docs" / "_generated"
EXE = ".exe" if os.name == "nt" else ""

EXAMPLES = ["fighter", "turboprop_trainer", "tactical_airlifter", "male_uav"]


def run(args: list[str], out: Path | None = None) -> str:
    """Run a command from the repository root and return stdout with paths made relative."""
    res = subprocess.run(args, cwd=ROOT, capture_output=True, text=True, check=True)
    text = res.stdout.replace(str(ROOT) + os.sep, "").replace(str(ROOT), ".")
    # Timings vary run to run; keep them but make the docs build reproducible.
    if out is not None:
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(text, encoding="utf-8")
    return text


def main() -> int:
    acd, mdo = str(BIN / f"acd{EXE}"), str(BIN / f"acd-mdo{EXE}")
    if GEN.exists():
        shutil.rmtree(GEN)
    GEN.mkdir(parents=True)

    run([acd, "--help"], GEN / "cli" / "acd-help.txt")
    for sub in ("run", "check", "example", "pareto", "trade", "classes", "new", "tools", "mdo", "engine"):
    for sub in ("run", "check", "example", "pareto", "classes", "new", "tools", "oml", "mdo", "engine"):
        run([acd, sub, "--help"], GEN / "cli" / f"acd-{sub}-help.txt")
    run([mdo, "--help"], GEN / "cli" / "acd-mdo-help.txt")
    eng = run([mdo, "engine"])
    # Do not publish the build machine's paths.
    import json
    d = json.loads(eng)
    d["engine_path"] = "C:\\Tools\\acd\\engine"
    d["python_path"] = "C:\\Tools\\acd\\runtime\\python.exe"
    (GEN / "engine.txt").write_text(json.dumps(d, indent=2) + "\n", encoding="utf-8")
    for sub in ("run", "engine"):
        run([mdo, sub, "--help"], GEN / "cli" / f"acd-mdo-{sub}-help.txt")

    for name in EXAMPLES:
        toml = f"examples/{name}.toml"
        d = GEN / name
        out_rust, out_mdo = d / "acd", d / "mdo"
        run([acd, "check", toml], d / "check.txt")
        run([acd, "run", toml, "--out", str(out_rust.relative_to(ROOT))], d / "run.txt")
        run([acd, "run", toml, "--units", "si"], d / "run-si.txt")
        run([mdo, "run", toml, "--out", str(out_mdo.relative_to(ROOT))], d / "mdo.txt")
        print(f"{name}: ok")

    # Short-example variants (each is the base project with one --set or one edit).
    f = "examples/fighter.toml"
    run([mdo, "run", f, "--set", "multistart=16"], GEN / "short" / "multistart.txt")
    run([mdo, "run", f, "--set", "optimizer=COBYLA"], GEN / "short" / "cobyla.txt")
    run([mdo, "run", f, "--set", "objective=empty_weight"], GEN / "short" / "empty-weight.txt")
    run([mdo, "run", f, "--set", "objective=wing_area"], GEN / "short" / "wing-area.txt")

    # Variants edited from the fighter, for the short examples.
    base = (ROOT / "examples" / "fighter.toml").read_text(encoding="utf-8")
    variants = {
        "takeoff-2500": [('distance = "1500 ft"', 'distance = "2500 ft"'), ('name = "Takeoff 1500 ft"', 'name = "Takeoff 2500 ft"')],
        "fuel-objective": [('objective = "takeoff_weight"', 'objective = "fuel_weight"')],
        "dirty": [("cd0 = 0.020", "cd0 = 0.026")],
        "high-lift": [("cl_max_takeoff = 2.0", "cl_max_takeoff = 2.6")],
        "heavy-payload": [('payload = "1800 kg"', 'payload = "2600 kg"')],
        "hot-engine": [("throttle_ratio = 1.0", "throttle_ratio = 0.9")],
    }
    vdir = GEN / "short" / "variants"
    vdir.mkdir(parents=True, exist_ok=True)
    for key, edits in variants.items():
        text = base
        for a, b in edits:
            assert a in text, (key, a)
            text = text.replace(a, b)
        f = vdir / f"{key}.toml"
        f.write_text(text, encoding="utf-8")
        run([acd, "run", str(f.relative_to(ROOT))], GEN / "short" / f"{key}.txt")
    run([mdo, "run", "examples/fighter.toml", "--set", 'pareto={"objectives":["takeoff_weight","installed"],"points":5}', "--out", "docs/_generated/short/pareto-out"], GEN / "short" / "pareto.txt")
    run([mdo, "run", "examples/fighter.toml", "--set", 'parametric=[{"param":"aero.cd0","values":[0.018,0.02,0.022,0.026]}]', "--out", "docs/_generated/short/param-out"], GEN / "short" / "param.txt")
    run([mdo, "run", "examples/fighter.toml", "--set", 'design_variables=[{"param":"aero.cl_max_takeoff","lower":1.6,"upper":2.4}]'], GEN / "short" / "dv.txt")

    # Methods, layouts, weight models, class presets, geometry design variables.
    for m in ("mattingly", "torenbeek", "loftin"):
        text = base.replace('objective = "takeoff_weight"', f'objective = "takeoff_weight"\nmethod = "{m}"')
        f = vdir / f"method-{m}.toml"
        f.write_text(text, encoding="utf-8")
        run([acd, "run", str(f.relative_to(ROOT))], GEN / "short" / f"method-{m}.txt")
    for name in ("layout_canard", "layout_tandem", "layout_flying_wing", "layout_twin_boom", "layout_blended_wing_body",
                 "layout_stol", "layout_vtol_tiltrotor", "layout_vtol_lift_plus_cruise", "layout_vstol_vectored",
                 "weights_raymer", "weights_roskam"):
        run([acd, "run", f"examples/{name}.toml"], GEN / "short" / f"{name}.txt")
    run([acd, "classes"], GEN / "short" / "classes.txt")
    run([acd, "classes", "--sources"], GEN / "short" / "classes-sources.txt")
    run([acd, "new", "--class", "trainer", "--payload", "400 kg", "--range", "500 nmi", "--name", "My trainer"], GEN / "short" / "new-trainer.txt")
    run([acd, "new", "--class", "trainer", "--payload", "400 kg", "--range", "500 nmi", "--name", "My trainer", "--out", "docs/_generated/short/variants/my-trainer.toml"])
    run([acd, "run", "docs/_generated/short/variants/my-trainer.toml"], GEN / "short" / "my-trainer.txt")
    run([acd, "pareto", "examples/fighter.toml", "--objectives", "w0,thrust", "--sweep", "0"], GEN / "short" / "pareto-rust.txt")
    (GEN / "trades").mkdir(exist_ok=True)
    run([acd, "trades", "tornado", "examples/fighter.toml"], GEN / "trades" / "tornado.txt")
    run([acd, "trades", "growth", "examples/fighter.toml"], GEN / "trades" / "growth.txt")
    run([acd, "trades", "carpet", "examples/fighter.toml", "--a", "design.ws:-20%:+20%:3", "--b", "design.loading:-30%:+30%:3", "--x", "ws", "--y", "loading"], GEN / "trades" / "carpet.txt")
    run([mdo, "run", "examples/mdo_geometry_fighter.toml"], GEN / "short" / "geometry.txt")
    run([acd, "tools", "detect"], GEN / "short" / "tools-detect.txt")

    # Compact tables (imperial) for the pages that show study results.
    import csv
    lb, psf = 0.45359237, 4.4482216152605 / 0.09290304

    def rows(path):
        with open(path, newline="", encoding="utf-8") as fh:
            return list(csv.DictReader(fh))

    out = ["  takeoff weight (lb)   installed thrust (lbf)   W/S (psf)   T/W"]
    for r in rows(GEN / "short" / "pareto-out" / "mdo_pareto.csv"):
        out.append(f"  {float(r['takeoff_weight']) / lb:>16,.0f}   {float(r['installed']) / 4.4482216152605:>20,.0f}   {float(r['ws']) / psf:>9.1f}   {float(r['loading']):.3f}")
    (GEN / "short" / "pareto-table.txt").write_text("\n".join(out) + "\n", encoding="utf-8")
    out = ["     CD0   takeoff weight (lb)   W/S (psf)   T/W"]
    for r in rows(GEN / "short" / "param-out" / "mdo_parametric.csv"):
        out.append(f"  {float(r['value_si']):.3f}   {float(r['w0']) / lb:>18,.0f}   {float(r['ws']) / psf:>9.1f}   {float(r['loading']):.3f}")
    (GEN / "short" / "param-table.txt").write_text("\n".join(out) + "\n", encoding="utf-8")
    import oml_report

    oml_report.main()
    return 0


if __name__ == "__main__":
    sys.exit(main())
