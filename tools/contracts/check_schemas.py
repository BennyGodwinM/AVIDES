#!/usr/bin/env python3
"""Validate `acd` JSON outputs against the published schemas.

A file named *manifest*.json is checked against schemas/manifest.schema.json, any other against
schemas/solution.schema.json.
Usage: python3 -I tools/contracts/check_schemas.py solution.json manifest.json [...]"""

import json
import pathlib
import sys

import jsonschema

SCHEMAS = pathlib.Path(__file__).resolve().parents[2] / "schemas"
bad = 0
for f in sys.argv[1:]:
    name = "manifest" if "manifest" in pathlib.Path(f).name else "solution"
    schema = json.loads((SCHEMAS / f"{name}.schema.json").read_text(encoding="utf-8"))
    try:
        jsonschema.validate(
            json.loads(pathlib.Path(f).read_text(encoding="utf-8")), schema
        )
        print("ok  ", f)
    except jsonschema.ValidationError as e:
        bad += 1
        print("FAIL", f, e.message[:200])
sys.exit(1 if bad else 0)
