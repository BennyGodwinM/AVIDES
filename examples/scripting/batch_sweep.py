"""Batch / parametric sweep through the scripting API.

    python examples/scripting/batch_sweep.py [out_dir]

Sweeps payload and parasite drag on the plugin example project, in parallel, and writes CSV and JSON.
Needs `pip install openmdao numpy scipy` and `acd_mdo` importable (run from python/ or `pip install -e python`).
The `__main__` guard is required: worker processes re-import this file.
"""

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "python"))

from acd_mdo import api  # noqa: E402


def main(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    proj = api.load_project(HERE / "fighter_plugin.toml", plugins=[HERE / "example_plugin.py"])

    print("constraint analysis:", api.analyze_constraints(proj, n=5)["driver"])
    print("size:", round(api.size(proj)["w0"], 1), "kg")

    rows = api.sweep(
        proj,
        {"masses.payload": [1500.0, 1800.0, 2100.0], "aero.cd0": [0.018, 0.020, 0.022]},
        analysis="size",
        workers=4,
    )
    for r in rows:
        print(f"payload {r['masses.payload']:.0f} kg  cd0 {r['aero.cd0']:.3f}  W0 {r.get('w0', float('nan')):.0f} kg  {r['status']}")
    api.to_csv(rows, out / "sweep.csv")

    result = api.optimize(proj)
    print("optimizer:", result["status"], round(result["design"]["w0"], 1), "kg")
    api.to_json(result, out / "mdo.json")


if __name__ == "__main__":
    main(Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / "out")
