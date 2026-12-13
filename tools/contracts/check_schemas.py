#!/usr/bin/env python3
"""Validate solution.json files against schemas/solution.schema.json.
Usage: python3 -I tools/contracts/check_schemas.py solution.json [...]"""
import json, sys, pathlib
import jsonschema
schema = json.loads((pathlib.Path(__file__).resolve().parents[2] / "schemas/solution.schema.json").read_text())
bad = 0
for f in sys.argv[1:]:
    try:
        jsonschema.validate(json.load(open(f)), schema)
        print("ok  ", f)
    except jsonschema.ValidationError as e:
        bad += 1
        print("FAIL", f, e.message[:200])
sys.exit(1 if bad else 0)
