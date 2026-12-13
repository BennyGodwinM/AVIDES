"""Every constraint kind and method of the Rust engine must appear in the golden parity fixtures.

A new constraint kind added in Rust without a golden fixture would otherwise escape the Rust/Python
parity check. This test fails until a fixture (an example project) exercises it.
"""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GOLDEN = sorted((Path(__file__).parent / "data" / "golden").glob("*.json"))


def _snake(name):
    return re.sub(r"(?<!^)([A-Z])", r"_\1", name).lower()


def _rust_variants(path, enum):
    src = (ROOT / path).read_text(encoding="utf-8")
    body = re.search(rf"pub enum {enum} \{{(.*?)\n\}}\n", src, re.S).group(1)
    return {_snake(v) for v in re.findall(r"^    ([A-Z][A-Za-z0-9]*)\s*[\{\,\(]", body, re.M)}


def _walk(o, key, seen):
    if isinstance(o, dict):
        if isinstance(o.get(key), str):
            seen.add(o[key])
        for v in o.values():
            _walk(v, key, seen)
    elif isinstance(o, list):
        for v in o:
            _walk(v, key, seen)


def test_every_constraint_kind_has_a_golden_fixture():
    want = _rust_variants("crates/acd-core/src/constraints.rs", "ConstraintKind")
    seen = set()
    for g in GOLDEN:
        _walk(json.loads(g.read_text(encoding="utf-8"))["project"].get("constraints", []), "type", seen)
    assert want, "no constraint kinds found in the Rust source"
    assert want <= seen, f"constraint kinds without a parity fixture: {sorted(want - seen)}"


def test_every_method_has_a_golden_fixture():
    want = _rust_variants("crates/acd-core/src/methods/mod.rs", "Method")
    seen = set()
    for g in GOLDEN:
        proj = json.loads(g.read_text(encoding="utf-8"))["project"]
        if isinstance(proj.get("method"), str):
            seen.add(proj["method"])
    assert want, "no methods found in the Rust source"
    assert want <= seen, f"methods without a parity fixture: {sorted(want - seen)}"
