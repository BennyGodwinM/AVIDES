#!/usr/bin/env python3
"""Move changelog.d/*.{added,changed,fixed,removed}.md fragments into CHANGELOG.md [Unreleased].

Usage: python tools/changelog/collect.py [--dry-run]
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ORDER = ["added", "changed", "fixed", "removed"]


def main() -> int:
    dry = "--dry-run" in sys.argv
    frags = {t: [] for t in ORDER}
    files = []
    for p in sorted((ROOT / "changelog.d").glob("*.md")):
        m = re.fullmatch(r"(.+)\.(added|changed|fixed|removed)\.md", p.name)
        if not m:
            continue
        text = p.read_text(encoding="utf-8").strip()
        if text:
            # Bullet-ise plain text; keep text that already starts with a list marker.
            frags[m.group(2)].append(text if text.startswith("- ") else "- " + text)
        files.append(p)
    if not files:
        print("no fragments")
        return 0
    cl = ROOT / "CHANGELOG.md"
    lines = cl.read_text(encoding="utf-8").split("\n")
    start = next(i for i, l in enumerate(lines) if l.startswith("## [Unreleased]"))
    end = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("## [")), len(lines))
    body = lines[start + 1 : end]
    for t in ORDER:
        if not frags[t]:
            continue
        head = "### " + t.capitalize()
        idx = next((i for i, l in enumerate(body) if l.strip() == head), None)
        if idx is None:
            while body and body[-1] == "":
                body.pop()
            body += ["", head] + frags[t] + [""]
        else:
            j = idx + 1
            while j < len(body) and not body[j].startswith("### "):
                j += 1
            k = j
            while k > idx + 1 and body[k - 1].strip() == "":
                k -= 1
            body[k:k] = frags[t]
    lines[start + 1 : end] = body
    if dry:
        print("\n".join(lines[start : start + 40]))
        return 0
    cl.write_text("\n".join(lines), encoding="utf-8")
    for p in files:
        p.unlink()
    print(f"collected {len(files)} fragment(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
