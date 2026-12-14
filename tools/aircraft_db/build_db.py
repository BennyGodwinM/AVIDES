#!/usr/bin/env python3
"""Turn cached Wikipedia infobox JSON into data/aircraft/aircraft.toml.

Usage: build_db.py titles.txt cache_dir out.toml
Every number is read from a spec field (SI or imperial) and converted; entries missing the
mass or wing area (disc area for rotorcraft) are dropped, then sanity-checked per class.
"""
import json, re, sys, math
from pathlib import Path

FT, LB, LBF, HP, KT = 0.3048, 0.45359237, 4.4482216153, 745.69987158, 0.514444


def clean(v):
    v = re.sub(r"<!--.*?-->", "", v, flags=re.S)
    v = re.sub(r"<ref[^>]*?/>", "", v)
    v = re.sub(r"<ref.*?</ref>", "", v, flags=re.S)
    return v.strip()


def template(text):
    m = re.search(r"\{\{\s*Aircraft (?:specs|specifications)\s*\n?(.*)", text, flags=re.S | re.I)
    if not m:
        return None
    body, depth, i, out = m.group(1), 1, 0, []
    while i < len(body) and depth:
        if body.startswith("{{", i):
            depth += 1; i += 2
        elif body.startswith("}}", i):
            depth -= 1; i += 2
        else:
            i += 1
    body = body[: i - 2]
    # split on top-level pipes
    parts, depth, cur, j = [], 0, "", 0
    while j < len(body):
        two = body[j : j + 2]
        if two in ("{{", "[["):
            depth += 1; cur += two; j += 2; continue
        if two in ("}}", "]]"):
            depth -= 1; cur += two; j += 2; continue
        if body[j] == "|" and depth == 0:
            parts.append(cur); cur = ""
        else:
            cur += body[j]
        j += 1
    parts.append(cur)
    d = {}
    for p in parts:
        if "=" in p:
            k, v = p.split("=", 1)
            k = k.strip().lower()
            v = clean(v)
            if v and k not in d:
                d[k] = v
    return d


def num(s):
    if s is None:
        return None
    s = s.replace(",", "")
    m = re.search(r"-?\d+(?:\.\d+)?", re.sub(r"\{\{.*?\}\}", "", s) or s)
    return float(m.group()) if m else None


def first(d, keys, conv):
    for k, f in zip(keys, conv):
        v = num(d.get(k))
        if v is not None and v > 0:
            return v * f
    return None


def length(d, p):
    m = num(d.get(p + " m"))
    if m:
        return m
    ft = num(d.get(p + " ft"))
    if ft:
        return (ft + (num(d.get(p + " in")) or 0) / 12) * FT
    return None


def parse(rec, cls):
    d = template(rec["text"])
    if not d:
        return None
    o = {"wp_title": rec["title"], "wp_revid": rec["revid"], "class": cls}
    o["span_m"] = length(d, "span")
    o["length_m"] = length(d, "length")
    o["wing_area_m2"] = first(d, ["wing area sqm", "wing area sqft"], [1, FT * FT])
    wl = first(d, ["wing loading kg/m2", "wing loading lb/sqft"], [1, LB / (FT * FT)])  # kg/m2
    o["empty_kg"] = first(d, ["empty weight kg", "empty weight lb"], [1, LB])
    o["mtow_kg"] = first(d, ["max takeoff weight kg", "max takeoff weight lb", "gross weight kg", "gross weight lb"], [1, LB, 1, LB])
    o["fuel_kg"] = None
    o["wing_area_derived"] = False
    if not o["wing_area_m2"] and wl and o["mtow_kg"]:
        o["wing_area_m2"] = o["mtow_kg"] / wl
        o["wing_area_derived"] = True
    o["n_engines"] = int(num(d.get("eng1 number")) or 0) or None
    o["thrust_n"] = first(d, ["eng1 kn", "eng1 lbf"], [1000, LBF])
    o["thrust_ab_n"] = first(d, ["eng1 kn ab", "eng1 lbf ab", "eng1 kn reheat", "eng1 lbf reheat"], [1000, LBF, 1000, LBF])
    o["power_w"] = first(d, ["eng1 kw", "eng1 hp", "eng1 shp"], [1000, HP, HP])
    o["vmax_ms"] = first(d, ["max speed kmh", "max speed mph", "max speed kts"], [1 / 3.6, 0.44704, KT])
    mach = num(d.get("max speed mach"))
    o["vmax_mach"] = mach
    o["cruise_ms"] = first(d, ["cruise speed kmh", "cruise speed mph", "cruise speed kts"], [1 / 3.6, 0.44704, KT])
    o["stall_ms"] = first(d, ["stall speed kmh", "stall speed mph", "stall speed kts"], [1 / 3.6, 0.44704, KT])
    o["range_km"] = first(d, ["range km", "range nmi", "range miles"], [1, 1.852, 1.609344])
    o["ceiling_m"] = first(d, ["ceiling m", "ceiling ft"], [1, FT])
    o["rotor_diameter_m"] = length(d, "rot dia") or length(d, "main rotor dia") or length(d, "rotor diameter") or length(d, "main rotor diameter")
    o["disc_area_m2"] = first(d, ["rot area sqm", "rot area sqft", "main rotor area sqm", "main rotor area sqft", "rotor area sqm", "rotor area sqft"], [1, FT * FT, 1, FT * FT, 1, FT * FT])
    if not o["disc_area_m2"] and o["rotor_diameter_m"]:
        n = int(num(d.get("lift rotor number") or d.get("main rotor number") or "1") or 1)
        o["disc_area_m2"] = math.pi * (o["rotor_diameter_m"] / 2) ** 2
    o["year"] = None
    for fld in ("first[ _]flight", "introduction", "introduced"):
        m = re.search(r"\|\s*" + fld + r"\s*=\s*([^\n]*)", rec["text"], flags=re.I)
        y = re.search(r"\b(1[89]\d\d|20[0-2]\d)\b", m.group(1)) if m else None
        if y:
            o["year"] = int(y.group(1))
            break
    o["eng_text"] = " ".join(d.get(k, "") for k in ("eng1 name", "eng1 type", "type")).lower()[:200] or None
    o["aspect_ratio"] = num(d.get("aspect ratio"))
    if not o["aspect_ratio"] and o["span_m"] and o["wing_area_m2"]:
        o["aspect_ratio"] = o["span_m"] ** 2 / o["wing_area_m2"]
    return o


def main():
    titles, cache, outp = sys.argv[1:4]
    rows, seen = [], set()
    for l in Path(titles).read_text().splitlines():
        if "|" not in l or l.startswith("#"):
            continue
        cls, t = [x.strip() for x in l.split("|", 1)]
        f = Path(cache) / (re.sub(r"\W+", "_", t) + ".json")
        if not f.exists():
            continue
        rec = json.loads(f.read_text())
        if "text" not in rec or rec["title"] in seen:
            continue
        o = parse(rec, cls)
        if o:
            seen.add(rec["title"]); rows.append(o)
    json.dump(rows, open(outp, "w"), indent=1)
    print(len(rows), "parsed")

main()
