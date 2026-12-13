# Aircraft database build

1. `fetch_wikipedia.py titles.txt cache/` downloads the pages in `titles.txt` (`class|Wikipedia title`; paced, batched).
2. `build_db.py titles.txt cache/ raw_wikipedia.json` parses each `{{Aircraft specs}}` infobox to SI fields (committed output).
3. `make_toml.py raw_wikipedia.json book_entries.json ../../data/aircraft/aircraft.toml build_report.txt` assigns classes and
   propulsion kinds, drops entries lacking mass plus wing area (disc area for rotorcraft) and known-bad records, applies
   per-class sanity limits (W/S, T/W, P/W, disc loading, empty fraction; reasons in `build_report.txt`) and writes the TOML.
4. `spot_check.py ../../data/aircraft/aircraft.toml > spot_checks.md` compares entries with independent references.

`book_entries.json` holds optional hand-added entries (each with its book citation in `source`). Wikipedia data is CC BY-SA 4.0.
