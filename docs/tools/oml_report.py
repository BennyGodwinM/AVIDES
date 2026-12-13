"""Run the layout (acd-oml) on the fighter and the airlifter and keep the report for the guide.

The guide quotes these files with ``literalinclude`` (``docs/_generated/oml/``). Called by
``run_examples.py``; run it alone with

    python docs/tools/oml_report.py
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GEN = ROOT / "docs" / "_generated" / "oml"
NAMES = {"fighter.toml": "fighter", "tactical_airlifter.toml": "airlifter"}


def render(block: list[str]) -> str:
    out: list[str] = []
    lines = [b.split("|") for b in block if b.startswith("LINE|")]
    group = None
    for _, g, name, val, unit, _src in lines:
        if g != group:
            out.append(f"{g}")
            group = g
        out.append(f"  {name:<34}{float(val):>12.3f}  {unit}")
    out.append("")
    out.append("Centre-of-gravity cases (static margin and CG as % of wing MAC)")
    out.append(f"  {'case':<18}{'mass kg':>9}{'x_cg m':>9}{'SM':>8}{'%MAC':>8}")
    for b in block:
        if b.startswith("CG|"):
            _, n, m, x, sm, pm = b.split("|")
            out.append(f"  {n:<18}{m:>9}{float(x):>9.2f}{float(sm):>8.3f}{float(pm):>8.1f}")
    out.append("")
    out.append("Notes")
    for b in block:
        if b.startswith("NOTE|"):
            out.append("  - " + b[5:])
    return "\n".join(out) + "\n"


def main() -> int:
    res = subprocess.run(
        ["cargo", "test", "-p", "acd-oml", "--test", "doc_report", "--", "--nocapture", "--test-threads=1"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    GEN.mkdir(parents=True, exist_ok=True)
    cur: list[str] | None = None
    name = ""
    for raw in res.stdout.splitlines():
        if "DOC-BEGIN " in raw:  # libtest prints "test name ... " before the first line
            name = NAMES[raw.split("DOC-BEGIN ")[1].split()[0]]
            cur = []
        elif raw.startswith("DOC-END") and cur is not None:
            (GEN / f"{name}.txt").write_text(render(cur), encoding="utf-8")
            (GEN / f"{name}-facts.txt").write_text("\n".join(x for x in cur if x.startswith(("INPUT", "FUEL|", "AREA|", "AIRFOIL|"))) + "\n", encoding="utf-8")
            cur = None
        elif cur is not None:
            cur.append(raw)
    print("oml reports: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
