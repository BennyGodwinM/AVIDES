#!/usr/bin/env python3
"""Write version.json for the browser build: build id, version and what changed.

Usage: web-version.py OUT_DIR BUILD_ID
The notes are the unreleased changelog fragments (changelog.d/*.added|changed|fixed|removed.md),
in the Markdown layout the update dialog parses: a plain-language headline, then ### sections.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TITLES = {"added": "Added", "changed": "Changed", "fixed": "Fixed", "removed": "Removed"}


def version() -> str:
    m = re.search(r'^version\s*=\s*"([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)
    return m.group(1) if m else ""


def notes() -> str:
    groups = {k: [] for k in TITLES}
    for p in sorted((ROOT / "changelog.d").glob("*.md")):
        m = re.fullmatch(r"(.+)\.(added|changed|fixed|removed)\.md", p.name)
        text = " ".join(p.read_text(encoding="utf-8").split())
        if m and text:
            groups[m.group(2)].append(text.removeprefix("- "))
    total = sum(len(v) for v in groups.values())
    head = (
        f"The web app was updated with {total} change{'s' if total != 1 else ''} since release {version()}."
        if total
        else "The web app was updated."
    )
    out = [head, ""]
    for k, items in groups.items():
        if items:
            out += [f"### {TITLES[k]}"] + [f"- {i}" for i in items] + [""]
    return "\n".join(out)


def main() -> None:
    out, build = Path(sys.argv[1]), sys.argv[2]
    out.mkdir(parents=True, exist_ok=True)
    (out / "version.json").write_text(
        json.dumps({"build": build, "version": version(), "notes": notes()}, indent=1), encoding="utf-8"
    )


if __name__ == "__main__":
    main()
