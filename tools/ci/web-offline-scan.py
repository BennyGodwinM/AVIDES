#!/usr/bin/env python3
"""Fail when the built browser app refers to a web address that is not on the allow list.

    python3 tools/ci/web-offline-scan.py web-dist     # scan a build (tools/build-web.sh)
    python3 tools/ci/web-offline-scan.py --selftest   # prove the scan catches an injected CDN link

The app must run from a plain local web server with no internet (docs/getting-started/browser.md).
Page files (HTML, JS, CSS, JSON) may only name addresses in web-url-allowlist.txt and may not use
@import or protocol-relative links. The WebAssembly files may also name the citation links found
under data/, which are shown to the user and never fetched.
"""
import pathlib
import re
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
TEXT = {".html", ".js", ".css", ".json", ".webmanifest", ".svg"}
URL = re.compile(rb"(?:https?|wss?)://[A-Za-z0-9._\-]+(?::\d+)?[A-Za-z0-9._~:/?#@!$&*+,;=%()\-]*", re.I)
RELATIVE = re.compile(rb"""(?:\b(?:src|href)\s*=\s*["']|url\(\s*["']?|\bfrom\s+["']|\bimport\s*\(\s*["'])//""", re.I)


def urls(blob):
    """Addresses with a real host. Rust packs strings end to end, so `https://` can be glued to a
    word that is not a host; those have no dot and are skipped."""
    for m in URL.finditer(blob):
        u = m.group().decode("ascii", "replace")
        host = re.split(r"[/?#]", u.split("://", 1)[1], maxsplit=1)[0].split(":")[0]
        if "." in host or host == "localhost":
            yield u


def allow_list():
    lines = (HERE / "web-url-allowlist.txt").read_text(encoding="utf-8").splitlines()
    return [s.split()[0] for s in lines if s.strip() and not s.startswith("#")]


def data_links():
    found = set()
    for f in (REPO / "data").rglob("*"):
        if f.is_file():
            found.update(u.rstrip(").,;") for u in urls(f.read_bytes()))
    return sorted(found)


def scan(dist):
    allowed = allow_list()
    cited = data_links()
    bad = []
    files = [f for f in sorted(dist.rglob("*")) if f.suffix in TEXT or f.suffix == ".wasm"]
    if not files:
        return [f"{dist}: no files to scan"]
    for f in files:
        blob = f.read_bytes()
        ok = allowed + cited if f.suffix == ".wasm" else allowed
        for u in sorted(set(urls(blob))):
            if not any(u.startswith(a) for a in ok):
                bad.append(f"{f.name}: address not on the allow list: {u[:120]}")
        if f.suffix in TEXT:
            if re.search(rb"@import\b", blob):
                bad.append(f"{f.name}: uses @import")
            if RELATIVE.search(blob):
                bad.append(f"{f.name}: protocol-relative link")
    return bad


def selftest():
    cases = {
        "index.html": b'<script src="https://cdn.jsdelivr.net/npm/x.js"></script>',
        "a.css": b"@import 'fonts.css';",
        "b.html": b'<link href="//fonts.example.com/f.css">',
        "app.wasm": b"\0https://unlisted.example.com/lib.js\0",
    }
    for name, body in cases.items():
        with tempfile.TemporaryDirectory() as d:
            (pathlib.Path(d) / name).write_bytes(body)
            if not scan(pathlib.Path(d)):
                print(f"selftest: {name} was not caught")
                return 1
    print("selftest: injected links are caught")
    return 0


def main(argv):
    if argv == ["--selftest"]:
        return selftest()
    if len(argv) != 1:
        print(__doc__)
        return 2
    bad = scan(pathlib.Path(argv[0]))
    for line in bad:
        print("::error::" + line)
    print(f"{len(bad)} problem(s)" if bad else "no outside links that the allow list does not name")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
