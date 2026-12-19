#!/usr/bin/env python3
"""Fail if release-note text holds an @mention outside inline code.

GitHub turns "@name" in release notes and PR text into a mention of that user (it links their account
and notifies them), so text like @@FILL@@ once credited a stranger on a release page. Put such text
in backticks or avoid the at-sign.

Usage: python tools/changelog/check_mentions.py FILE...   (default: CHANGELOG.md and changelog.d/*.md)
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ALLOWED = {"BennyGodwinM"}  # the repo owner, used by the generated "What's Changed" list
MENTION = re.compile(r"(?<![\w`@/.])@+([A-Za-z0-9][A-Za-z0-9_-]*)")


def strip_code(line: str) -> str:
    return re.sub(r"`[^`]*`", "", line)


def check(path: Path) -> list[str]:
    bad, fence = [], False
    for n, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.lstrip().startswith("```"):
            fence = not fence
            continue
        if fence:
            continue
        for m in MENTION.finditer(strip_code(line)):
            if m.group(1) not in ALLOWED:
                bad.append(f"{path}:{n}: stray mention '@{m.group(1)}' (put it in backticks)")
    return bad


def main() -> int:
    files = [Path(a) for a in sys.argv[1:]] or [ROOT / "CHANGELOG.md", *sorted((ROOT / "changelog.d").glob("*.md"))]
    bad = [b for f in files if f.exists() for b in check(f)]
    for b in bad:
        print("::error::" + b)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
