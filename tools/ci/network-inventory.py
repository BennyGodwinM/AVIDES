#!/usr/bin/env python3
"""Fail when source code that can open a network connection is not in the inventory.

    python3 tools/ci/network-inventory.py             # check the tree
    python3 tools/ci/network-inventory.py --selftest  # prove a new request is caught

The inventory is the table in docs/about/security.md: each file that uses a network primitive must
appear there (and each file listed there must still use one).
"""

import pathlib
import re
import sys
import tempfile

REPO = pathlib.Path(__file__).resolve().parent.parent.parent
DOC = "docs/about/security.md"
ROOTS = ["crates/*/src", "crates/*/web", "python/acd_mdo"]
SUFFIXES = {".rs", ".py", ".js", ".html"}
PRIMITIVE = re.compile(
    r"\bureq::|\breqwest::|\bhyper::|\bTcpStream\b|\bTcpListener\b|\bUdpSocket\b|\btiny_http::"
    r"|\bfetch_with_|\bfetch\(|\bRequest::new_with|\bWebSocket\b|\bXmlHttpRequest\b|\bsendBeacon\b"
    r"|\burllib\b|^\s*import (?:socket|requests)\b|\bhttp\.client\b|Invoke-WebRequest"
    r"|[\"'](?:curl|wget)[\"']",
    re.MULTILINE,
)
LISTED = re.compile(r"^\|\s*`([^`]+\.(?:rs|py|js|html))`", re.MULTILINE)


def users(root):
    found = set()
    for pattern in ROOTS:
        for base in root.glob(pattern):
            for f in base.rglob("*"):
                if f.suffix in SUFFIXES and f.name != "tests.rs":
                    if PRIMITIVE.search(f.read_text(encoding="utf-8", errors="replace")):
                        found.add(f.relative_to(root).as_posix())
    return found


def check(root):
    listed = set(LISTED.findall((root / DOC).read_text(encoding="utf-8")))
    used = users(root)
    bad = [f"{f}: can use the network but is not in {DOC}" for f in sorted(used - listed)]
    bad += [f"{f}: listed in {DOC} but no longer uses the network" for f in sorted(listed - used)]
    return bad


def selftest():
    with tempfile.TemporaryDirectory() as d:
        root = pathlib.Path(d)
        (root / "docs/about").mkdir(parents=True)
        (root / DOC).write_text("| File | |\n|---|---|\n", encoding="utf-8")
        (root / "crates/x/src").mkdir(parents=True)
        (root / "crates/x/src/lib.rs").write_text('fn f() { ureq::get("u"); }\n', encoding="utf-8")
        if not check(root):
            print("selftest: a new request was not caught")
            return 1
    print("selftest: a new request is caught")
    return 0


def main(argv):
    if argv == ["--selftest"]:
        return selftest()
    bad = check(REPO)
    for line in bad:
        print("::error::" + line)
    print(f"{len(bad)} problem(s)" if bad else "network inventory matches the code")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
