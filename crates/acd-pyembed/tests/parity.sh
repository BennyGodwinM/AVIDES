#!/usr/bin/env bash
# Parity check: subprocess path (python -m acd_mdo --stdin) versus in-process embed, same request.
# usage: parity.sh REQUEST.json   env: PY (python with openmdao), EMBED (acd-pyembed built with --features embed)
# EMBED_SITE: site-packages dir holding openmdao/numpy/scipy (an embedded interpreter does not see a venv by itself).
set -euo pipefail
here="$(cd "$(dirname "$0")/../../.." && pwd)"
req="$1"; PY="${PY:-python3}"; EMBED="${EMBED:-$here/crates/acd-pyembed/target/debug/acd-pyembed}"
t0=$(date +%s.%N)
PYTHONPATH="$here/python" "$PY" -m acd_mdo --stdin < "$req" > /tmp/parity_sub.json
t1=$(date +%s.%N)
PYTHONPATH="${EMBED_SITE:-}" "$EMBED" --engine "$here/python" < "$req" > /tmp/parity_emb.json
t2=$(date +%s.%N)
"$PY" -I - /tmp/parity_sub.json /tmp/parity_emb.json <<'PY'
import json, sys, math, re
a, b = (json.load(open(p)) for p in sys.argv[1:3])
def walk(x, y, path=""):
    if path.endswith(("seconds", "elapsed_s", "time_s", "multistart.workers", "solver.workers")):
        return
    if isinstance(x, dict):
        assert x.keys() == y.keys(), f"keys differ at {path}"
        for k in x: walk(x[k], y[k], f"{path}.{k}")
    elif isinstance(x, list):
        assert len(x) == len(y), f"len differs at {path}"
        for i, (p, q) in enumerate(zip(x, y)): walk(p, q, f"{path}[{i}]")
    elif isinstance(x, float):
        assert math.isclose(x, y, rel_tol=1e-9, abs_tol=1e-12), f"{path}: {x} vs {y}"
    else:
        if path.endswith("summary_text"):
            x, y = (re.sub(r"time +\d+ ms", "", t) for t in (x, y))
        assert x == y or path.endswith(("seconds", "elapsed_s", "time_s")), f"{path}: {x!r} vs {y!r}"
walk(a, b)
print("PARITY OK: identical result JSON (", len(json.dumps(a)), "bytes )")
PY
printf 'subprocess %.2fs, embedded %.2fs\n' "$(echo "$t1-$t0" | bc)" "$(echo "$t2-$t1" | bc)"
