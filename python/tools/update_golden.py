"""Regenerate the Rust parity fixtures in python/tests/data/golden/.

Run after changing the Rust physics:  python python/tools/update_golden.py [--out DIR]
(default DIR is python/tests/data/golden; CI writes to a temp folder and points the tests at it
with ACD_GOLDEN_DIR, so Python is always checked against the *current* Rust engine).
Needs cargo. Then run the Python tests; tests/test_parity.py shows exactly where
python/acd_mdo/physics.py has to follow the Rust engine.

Each fixture holds the project exactly as the Rust bridge serialises it (so the strict
normaliser is tested on the real wire format) and a trimmed Rust solution: the design point,
the constraint names, the wing-loading limits and every 20th point of the boundary curve.
Every example is covered, and a set of jet examples is repeated under the Torenbeek and
Loftin methods (no example selects them itself).
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "python" / "tests" / "data" / "golden"
METHOD_CASES = ["fighter", "class_transport", "class_bomber", "layout_stol", "weights_raymer", "layout_blended_wing_body", "turboprop_trainer"]
EXE = ".exe" if sys.platform == "win32" else ""


def rust(example: Path, method: str | None, tmp: Path) -> dict:
    src = example
    if method:
        src = tmp / f"{example.stem}_{method}.toml"
        src.write_text(f'method = "{method}"\n' + example.read_text(encoding="utf-8"), encoding="utf-8")
    acd = ROOT / "target" / "release" / f"acd{EXE}"
    mdo = ROOT / "target" / "release" / f"acd-mdo{EXE}"
    out = tmp / "out"
    run = subprocess.run([str(acd), "run", str(src), "--out", str(out)], capture_output=True, text=True)
    if run.returncode != 0:
        if "no feasible design point" in run.stderr:
            return {}  # the CLI reports infeasible projects as an error and writes no solution
        raise subprocess.CalledProcessError(run.returncode, run.args, run.stdout, run.stderr)
    sol = json.loads((out / "solution.json").read_text())
    req = json.loads(subprocess.run([str(mdo), "run", str(src), "--dump-request"], check=True, capture_output=True, text=True).stdout)
    d = sol["design"]
    unc = None
    if method is None and "[uncertainty]" in example.read_text(encoding="utf-8"):
        raw = subprocess.run(
            [str(acd), "uncertainty", str(src), "--json", "--robust", "--raw", "--samples", "150", "--sobol"], check=True, capture_output=True, text=True
        )
        u = json.loads(raw.stdout)
        st, rb = u["study"], u["robust"]
        unc = {
            "samples": st["samples"],
            "seed": st["seed"],
            "x_first_rows": [st["raw"]["x"][i * len(st["raw"]["names"]) : (i + 1) * len(st["raw"]["names"])] for i in range(5)],
            "nominal": st["nominal"],
            "fixed_p_feasible": st["fixed"]["p_feasible"],
            "mass_mean": st["mass"]["mean"],
            "robust": {k: rb[k] for k in ("reliability", "ws", "loading", "objective_value", "p_feasible", "nominal_p_feasible")},
        }
    fixture = {
        "source": f"{example.name}" + (f" with method = {method}" if method else ""),
        "project": req["project"],
        "design": None
        if d is None
        else {
            "ws": d["ws"],
            "loading": d["loading"],
            "objective": d["objective"],
            "w0": d["sized"]["w0"],
            "empty": d["sized"]["empty"],
            "fuel": d["sized"]["fuel"],
            "active": d["active"],
        },
        "constraint_names": sol["constraint_names"],
        "wing_loading_limits": sol["wing_loading_limits"],
        "curve": [{"ws": c["ws"], "required": c["required"], "per_constraint": c["per_constraint"], "objective": c["objective"]} for c in sol["curve"][::20]],
    }
    if sol.get("carrier"):  # carrier checks (the W/S-only ones are optimizer constraints, see test_check_constraints)
        fixture["carrier_checks"] = [{"name": c["name"], "value": c["value"], "hi": c["hi"]} for c in sol["carrier"]["checks"]]
    if (
        sol.get("stability") and '"stability"' in example.read_text(encoding="utf-8") and "[mdo.check_constraints]" in example.read_text(encoding="utf-8")
    ):  # report values the stability checks of [mdo.check_constraints] are tested against
        fixture["stability_report"] = {
            "static_margin": (sol.get("balance") or {}).get("static_margin_aft", sol["stability"]["static_margin"]),
            "htail_volume": sol["stability"]["htail_volume"],
            "vtail_volume": sol["stability"]["vtail_volume"],
        }
    if sol.get("engine"):  # catalog engine scaling (only for projects with `[propulsion] engine`)
        fixture["engine"] = sol["engine"]
    if unc:
        fixture["uncertainty"] = unc
    return fixture


def vtol_fixture(example: Path) -> dict:
    """Rust `acd vtol --json` solution and `--sweep` table for one examples-vtol project, with the parsed project."""
    try:
        import tomllib
    except ModuleNotFoundError:
        import tomli as tomllib  # type: ignore
    acd = str(ROOT / "target" / "release" / f"acd{EXE}")
    sol = json.loads(subprocess.run([acd, "vtol", str(example), "--json"], check=True, capture_output=True, text=True).stdout)
    table = subprocess.run([acd, "vtol", str(example), "--sweep", "100,1200"], check=True, capture_output=True, text=True).stdout.strip().splitlines()[1:]
    rows = [[None if x.strip() == "-" else float(x) for x in line.split(",")] for line in table]
    return {"source": example.name, "project": tomllib.loads(example.read_text(encoding="utf-8")), "solution": sol, "sweep_100_1200": rows}


def main() -> int:
    out = Path(sys.argv[sys.argv.index("--out") + 1]) if "--out" in sys.argv else OUT
    subprocess.run(["cargo", "build", "-q", "--release", "-p", "acd", "-p", "acd-mdo"], cwd=ROOT, check=True)
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob("*.json"):
        old.unlink()
    cases = [(e, None) for e in sorted((ROOT / "examples").glob("*.toml"))]
    # Test-only projects that exercise features no shipped example uses.
    cases += [(e, None) for e in sorted((ROOT / "python" / "tests" / "data" / "projects").glob("*.toml"))]
    cases += [(ROOT / "examples" / f"{n}.toml", m) for n in METHOD_CASES for m in ("torenbeek", "loftin", "raymer", "nicolai", "roskam")]
    for example, method in cases:
        with tempfile.TemporaryDirectory() as t:
            g = rust(example, method, Path(t))
        if not g:
            print(f"skipped {example.stem} {method or ''} (infeasible in the Rust engine)")
            continue
        name = example.stem + (f"__{method}" if method else "")
        (out / f"{name}.json").write_text(json.dumps(g, indent=1) + "\n", encoding="utf-8", newline="\n")
        print(f"wrote {name}")
    # Vertical-lift fixtures live in a vtol/ subfolder so the fixed-wing parity glob above is untouched.
    vout = out / "vtol"
    vout.mkdir(parents=True, exist_ok=True)
    for old in vout.glob("*.json"):
        old.unlink()
    for example in sorted((ROOT / "examples-vtol").glob("*.toml")):
        (vout / f"{example.stem}.json").write_text(json.dumps(vtol_fixture(example), indent=1) + "\n", encoding="utf-8", newline="\n")
        print(f"wrote vtol/{example.stem}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
