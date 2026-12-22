#!/usr/bin/env python3
"""Stage 2: raw_wikipedia.json -> data/aircraft/aircraft.toml (+ build_report.txt).

Applies class and propulsion assignment, drops entries lacking mass plus wing area (disc area
for rotorcraft), drops known-bad records, applies per-class sanity checks, and appends the
hand-added book entries in book_entries.json. Usage: make_toml.py raw.json book.json out.toml report.txt
"""
import json, re, sys, unicodedata

G = 9.80665

# Known-bad or unverifiable records (reason recorded in the report).
DROP = {
    "Boeing 767": "thrust unit bug (value in W, not N)",
    "Rockwell B-1 Lancer": "variable-sweep wing area ambiguity",
    "Leonardo AW609": "tiltrotor disc area bug",
    "Canadair CL-84 Dynavert": "disc loading bug",
    "North American X-15": "rocket plane",
    "Bell X-1": "rocket plane",
    "MacCready Gossamer Albatross": "human powered, out of scope",
    "Solar Impulse": "solar record aircraft, out of scope",
    "Scaled Composites Proteus": "research aircraft",
    "Scaled Composites White Knight": "research aircraft",
    "Rutan Voyager": "record aircraft, fuel fraction outlier",
    "Piaggio P.180 Avanti": "wing area unit bug (1124 m2)",
    "Airbus Helicopters H160": "disc area bug",
    "Sikorsky X2": "empty weight equals gross weight",
    "Bell MV-75 Cheyenne II": "disc area per rotor ambiguity",
    "Kamov Ka-50": "coaxial disc area ambiguity",
    "Curtiss-Wright X-19": "wing area unit bug",
    "Doak VZ-4": "wing area unit bug",
    "Hiller X-18": "experimental test bed, thrust-less data",
    "Lockheed AH-56 Cheyenne": "compound helicopter, partial data",
    "Piasecki 16H Pathfinder": "compound helicopter, partial data",
    "Kaman K-225": "experimental, partial data",
    "Mooney M20": None, "Spencer Air Car": "homebuilt amphibian, unverifiable",
    "Dornier Do X": "1929 outlier",
    "Beriev A-50": "AEW variant of Il-76, duplicate of Il-76 data",
    "Lockheed Constellation": None,
    "Eta (glider)": "motorised experimental glider",
    "Schempp-Hirth Nimbus-4": "motor glider variant, power listed for sustainer",
    "Saunders-Roe Princess": "single prototype, outlier",
    "Canadair CL-415": "aspect ratio bug (wing area ok); kept via CL-215",
    "Fairey Rotodyne": "compound gyrodyne, disc area ambiguous",
    "Eurocopter X³": "compound helicopter, disc area ambiguous",
}
DROP = {k: v for k, v in DROP.items() if v}
DROP.pop("Canadair CL-415", None)  # CL-415 data is fine

CLASS = {
    "Cessna 177 Cardinal": "ga_single", "Mooney M22 Mustang": "ga_twin",
    "Lockheed U-2": "uav_manned", "Pilatus PC-24": "bizjet", "Cirrus Vision SF50": "bizjet",
    "Beechcraft Premier I": "bizjet", "Boeing X-45": "uav",
    "PZL-104 Wilga": "ga_single", "Antonov An-2": "transport", "Pilatus PC-6 Porter": "ga_single",
    "Air Tractor AT-802": "ga_single", "Air Tractor AT-500 family": "ga_single",
    "Pilatus PC-9": "trainer", "Pilatus PC-21": "trainer", "Pilatus PC-7": "trainer",
    "Embraer EMB 312 Tucano": "trainer", "Embraer EMB 314 Super Tucano": "trainer",
    "Beechcraft T-34 Mentor": "trainer", "Beechcraft T-6 Texan II": "trainer",
    "North American T-6 Texan": "trainer", "Grob G 120": "trainer", "Fairchild PT-19": "trainer",
    "Slingsby T67 Firefly": "trainer", "Aermacchi MB-326": "trainer", "Aermacchi MB-339": "trainer",
    "FMA IA-63 Pampa": "trainer", "KAI T-50 Golden Eagle": "trainer", "Folland Gnat": "trainer",
    "Yakovlev Yak-52": "trainer", "Zlín Z-50": "ga_single",
    "Lockheed S-3 Viking": "transport", "Grumman E-2 Hawkeye": "transport",
    "Rolladen-Schneider LS8": "glider", "Fairchild Republic A-10 Thunderbolt II": "fighter",
    "Lockheed F-117 Nighthawk": "fighter", "Lockheed SR-71 Blackbird": "fighter",
    "Embraer EMB 120 Brasilia": "turboprop", "Concorde": "airliner",
    "Short SC.7 Skyvan": "turboprop", "Canadair CL-215": "seaplane",
    "Hawker Siddeley Harrier": "fighter", "Yakovlev Yak-38": "fighter",
    "Ryan X-13 Vertijet": "vtol", "Lockheed XFV": "vtol", "Convair XFY Pogo": "vtol",
    "Hawker Siddeley P.1127": "vtol", "EWR VJ 101": "vtol", "Dornier Do 31": "vtol",
    "Bell XV-3": "tiltrotor", "Bell XV-15": "tiltrotor", "Bell–Boeing V-22 Osprey": "tiltrotor",
    "Bell X-22": "tiltrotor", "LTV XC-142": "tiltrotor", "Bell Eagle Eye": "tiltrotor",
    "Vertol VZ-2": "tiltrotor",
}

TURBOJET = {
    "Convair F-102 Delta Dagger", "Convair F-106 Delta Dart", "Dassault Mirage III", "Dassault Mirage 5",
    "Dassault Mirage F1", "Dassault-Breguet Super Étendard", "De Havilland Vampire", "Douglas A-4 Skyhawk",
    "Douglas F4D Skyray", "English Electric Lightning", "English Electric Canberra", "Gloster Javelin",
    "Gloster Meteor", "Grumman F-9 Cougar", "Grumman F9F Panther", "Grumman F-11 Tiger", "Hawker Hunter",
    "Hawker P.1052", "Heinkel He 162 Volksjäger", "IAI Kfir", "Lockheed F-104 Starfighter",
    "Lockheed P-80 Shooting Star", "Lockheed SR-71 Blackbird", "Lockheed XF-90", "Lockheed T-33",
    "Lockheed U-2", "McDonnell F2H Banshee", "McDonnell F-101 Voodoo", "Messerschmitt Me 262",
    "Mikoyan-Gurevich MiG-9", "Mikoyan-Gurevich MiG-15", "Mikoyan-Gurevich MiG-17", "Mikoyan-Gurevich MiG-19",
    "Mikoyan-Gurevich MiG-21", "Mikoyan-Gurevich MiG-23", "Mikoyan-Gurevich MiG-25", "Mikoyan MiG-27",
    "Nanchang Q-5", "North American F-100 Super Sabre", "North American F-86 Sabre", "North American FJ-1 Fury",
    "Northrop F-5", "Northrop F-89 Scorpion", "Northrop T-38 Talon", "Republic F-105 Thunderchief",
    "Saab 32 Lansen", "Saab 35 Draken", "Saab 37 Viggen", "Sukhoi Su-7", "Sukhoi Su-9", "Sukhoi Su-15",
    "Sukhoi Su-17", "Sukhoi Su-24", "Supermarine Swift", "Vought F-8 Crusader", "Vought F7U Cutlass",
    "Chengdu J-7", "Shenyang J-8", "Fiat G.91", "Folland Gnat", "Cessna T-37 Tweet", "Fouga CM.170 Magister",
    "Aero L-39 Albatros", "Boeing 707", "Handley Page Victor", "Vickers Valiant", "Avro Vulcan",
    "Boeing B-47 Stratojet", "Convair B-58 Hustler", "Tupolev Tu-16", "Myasishchev M-4", "Tupolev Tu-22M",
    "Tupolev Tu-144", "Concorde", "Ryan Firebee", "Lockheed JetStar", "Learjet 23", "Dassault Falcon 20",
    "Lockheed Martin X-35", "Boeing X-32", "Northrop YF-17", "Lockheed F-117 Nighthawk", "Saab 105",
    "Hawker Siddeley Harrier", "Yakovlev Yak-38", "Yakovlev Yak-141", "Ryan X-13 Vertijet",
    "Hawker Siddeley P.1127", "EWR VJ 101", "Sukhoi Su-25", "Dassault/Dornier Alpha Jet",
    "Aermacchi MB-326", "Aermacchi MB-339", "KAI T-50 Golden Eagle", "Shenyang J-11",
    "Cessna Citation I", "Learjet 35",
}
# Jets not in TURBOJET default to turbofan (modern fighters, airliners, bizjets, tankers).

TURBOPROP = {
    "Short 330", "Short 360", "Short SC.7 Skyvan", "Beechcraft 1900", "Cessna 441 Conquest II",
    "Fairchild Swearingen Metroliner", "Embraer EMB 120 Brasilia", "De Havilland Canada Dash 7", "Saab 340",
    "Saab 2000", "Fokker F27 Friendship", "Dornier 328", "CASA C-212 Aviocar", "Antonov An-24",
    "Pilatus PC-9", "Pilatus PC-21", "Pilatus PC-6 Porter", "Air Tractor AT-802", "Air Tractor AT-500 family",
    "Embraer EMB 110 Bandeirante", "Fokker 50", "Let L-410 Turbolet", "CASA/IPTN CN-235", "Antonov An-26",
    "Antonov An-32", "Xi'an MA60", "Epic E1000", "Embraer EMB 312 Tucano", "Embraer EMB 314 Super Tucano",
    "Beechcraft T-34 Mentor", "Beechcraft T-6 Texan II", "Pilatus PC-7", "Pilatus PC-12", "SOCATA TBM",
    "Daher Kodiak", "Cessna 208 Caravan", "Vickers Viscount", "Lockheed L-188 Electra", "Bristol Britannia",
    "Lockheed C-130 Hercules", "Airbus A400M Atlas", "Antonov An-12", "Transall C-160", "Alenia C-27J Spartan",
    "Douglas C-133 Cargomaster", "Lockheed P-3 Orion", "Breguet 1150 Atlantic", "Grumman E-2 Hawkeye",
    "Grumman C-2 Greyhound", "Grumman OV-1 Mohawk", "North American Rockwell OV-10 Bronco",
    "Beechcraft C-12 Huron", "Tupolev Tu-95", "Beriev Be-12", "Shin Meiwa US-1A", "Canadair CL-215",
    "Canadair CL-415", "De Havilland Canada DHC-5 Buffalo", "Dornier Seastar", "Bell–Boeing V-22 Osprey",
    "Bell XV-15", "Bell X-22", "LTV XC-142", "Convair XFY Pogo", "Lockheed XFV", "Seawind International Seawind",
}
TURBOPROP.discard("Canadair CL-215"); TURBOPROP.discard("Seawind International Seawind")
PISTON_ROTOR = {
    "Robinson R22", "Robinson R44", "Bell 47", "Hiller OH-23 Raven", "Schweizer S300", "Enstrom F-28",
    "Sikorsky H-34", "Piasecki H-21", "Bell XV-3", "Vertol VZ-2",
}
TURBOSHAFT_NAMES_NONE = set()


def slug(t):
    t = unicodedata.normalize("NFKD", t).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "-", t.lower()).strip("-")


def propulsion(r, cls):
    t = r["wp_title"]
    if cls == "glider":
        return "other"
    if cls in ("helicopter", "tiltrotor"):
        return "piston" if t in PISTON_ROTOR else "turboshaft"
    et = r.get("eng_text") or ""
    if r["thrust_n"] and not r["power_w"]:
        if et:
            return "turbojet" if "turbojet" in et and "fan" not in et else "turbofan"
        return "turbojet" if t in TURBOJET else "turbofan"
    if r["power_w"]:
        if et:
            return "turboprop" if re.search(r"turbo-?prop|turboshaft|pt6|tpe|garrett|allison|t56|m601", et) else "piston"
        return "turboprop" if (t in TURBOPROP) else "piston"
    return "other"


# Per-class sanity limits (W/S N/m2, T/W, P/W W/kg, disc loading kg/m2, empty fraction)
LIM = {
    "ga_single": dict(ws=(250, 2000), pw=(60, 320), ef=(0.4, 0.85)),
    "ga_twin": dict(ws=(700, 1800), pw=(90, 220), ef=(0.45, 0.80)),
    "turboprop": dict(ws=(800, 4200), pw=(100, 300), ef=(0.45, 0.75)),
    "bizjet": dict(ws=(1800, 5200), tw=(0.2, 0.5), ef=(0.45, 0.70)),
    "airliner": dict(ws=(1000, 8500), tw=(0.18, 0.4), pw=(80, 260), ef=(0.35, 0.7)),
    "transport": dict(ws=(700, 8000), tw=(0.15, 0.4), pw=(80, 300), ef=(0.28, 0.72)),
    "bomber": dict(ws=(1800, 8000), tw=(0.14, 0.45), pw=(80, 300), ef=(0.28, 0.65)),
    "fighter": dict(ws=(1000, 10500), tw=(0.2, 1.1), pw=(100, 420), ef=(0.3, 0.8)),
    "trainer": dict(ws=(500, 4500), tw=(0.2, 0.7), pw=(100, 420), ef=(0.45, 0.75)),
    "seaplane": dict(ws=(400, 3600), pw=(60, 260), ef=(0.45, 0.80)),
    "glider": dict(ws=(150, 600), ef=(0.4, 0.8)),
    "uav": dict(ws=(100, 3500), ef=(0.3, 0.85)),
    "uav_manned": dict(ws=(1000, 4000)),
    "vtol": dict(ws=(800, 6000)),
    "helicopter": dict(dl=(8, 90), pw=(120, 400), ef=(0.35, 0.85)),
    "tiltrotor": dict(dl=(8, 120), pw=(200, 700), ef=(0.4, 0.9)),
}


def reclass(t, cls, r):
    """Category-derived classes are crude: fix the obvious ones from the data (curated CLASS map wins)."""
    if t in CLASS or "eng_text" not in r:
        return cls
    ne = r["n_engines"] or 1
    if cls in ("ga_single", "ga_twin"):
        if r["thrust_n"] and not r["power_w"]:
            return "bizjet"
        if r["mtow_kg"] and r["mtow_kg"] > 6000:
            return "transport"
        return "ga_single" if ne == 1 else "ga_twin"
    return cls


def build(raw, book):
    rows, report, seen = [], [], set()
    for r in raw:
        t = r["wp_title"]
        if t in DROP:
            report.append(f"DROP {t}: {DROP[t]}"); continue
        cls = reclass(t, CLASS.get(t, r["class"]), r)
        if cls == "uav_manned":
            cls = "fighter"  # U-2 kept as high-altitude jet in the fighter group is wrong; drop below
            report.append(f"DROP {t}: manned reconnaissance aircraft, does not fit any class"); continue
        rotor = cls in ("helicopter", "tiltrotor")
        if not r["mtow_kg"]:
            report.append(f"DROP {t}: no mtow"); continue
        if rotor:
            if not r["disc_area_m2"]:
                report.append(f"DROP {t}: no disc area"); continue
        elif not r["wing_area_m2"]:
            report.append(f"DROP {t}: no wing area"); continue
        if "eng_text" in r:  # newly harvested (category-derived) entry: quality gate
            has_geo = r["disc_area_m2"] if rotor else r["wing_area_m2"]
            if not (has_geo and r["empty_kg"] and (r["power_w"] or r["thrust_n"] or cls == "glider") and (r["year"] or 0) >= 1945):
                continue
            if cls in ("ga_single", "ga_twin", "seaplane") and r["mtow_kg"] < 450:
                continue  # ultralights and light-sport kits are below the FAR 23 design range
        r = dict(r)
        if t == "Mooney M22 Mustang": r["n_engines"] = 1
        if cls == "glider":
            r["n_engines"] = None; r["power_w"] = None; r["thrust_n"] = None
        prop = propulsion(r, cls)
        ne = r["n_engines"] or 1
        # recompute aspect ratio from geometry, fall back to the stated value
        if r["span_m"] and r["wing_area_m2"]:
            r["aspect_ratio"] = r["span_m"] ** 2 / r["wing_area_m2"]
        if r["empty_kg"] and r["empty_kg"] >= r["mtow_kg"]:
            report.append(f"NOTE {t}: empty >= mtow, empty weight removed"); r["empty_kg"] = None
        lim = LIM.get(cls, {})
        W = r["mtow_kg"] * G
        m = {
            "ws": W / r["wing_area_m2"] if r["wing_area_m2"] else None,
            "tw": ne * r["thrust_n"] / W if r["thrust_n"] else None,
            "pw": ne * r["power_w"] / r["mtow_kg"] if r["power_w"] else None,
            "dl": r["mtow_kg"] / r["disc_area_m2"] if r["disc_area_m2"] else None,
            "ef": r["empty_kg"] / r["mtow_kg"] if r["empty_kg"] else None,
        }
        bad = False
        for k, (lo, hi) in lim.items():
            v = m[k]
            if v is None or lo <= v <= hi:
                continue
            if k in ("ws", "dl"):
                report.append(f"DROP {t}: {k}={v:.3g} outside [{lo},{hi}] for {cls}"); bad = True; break
            fld = {"tw": "thrust_n", "pw": "power_w", "ef": "empty_kg"}[k]
            report.append(f"FIX {t}: {k}={v:.3g} outside [{lo},{hi}] for {cls}, {fld} removed")
            r[fld] = None
            if k == "tw": r["thrust_ab_n"] = None
        if bad:
            continue
        if not r["thrust_n"] and not r["power_w"] and prop in ("turbojet", "turbofan", "piston", "turboprop", "turboshaft") and cls != "glider":
            prop = "other" if cls == "glider" else prop
        i = slug(t)
        while i in seen:
            i += "-x"
        seen.add(i)
        o = {"id": i, "name": t, "class": cls, "propulsion": prop}
        for k in ["year", "mtow_kg", "empty_kg", "wing_area_m2", "span_m", "length_m", "n_engines", "thrust_n",
                  "thrust_ab_n", "power_w", "vmax_ms", "cruise_ms", "stall_ms", "range_km", "ceiling_m",
                  "rotor_diameter_m", "disc_area_m2"]:
            if r.get(k) is not None:
                o[k] = r[k]
        o["source"] = f"Wikipedia '{t}' rev {r['wp_revid']} (infobox, citing manufacturer/operator data)"
        if r.get("wing_area_derived"):
            o["source"] += "; wing area derived from the stated wing loading"
        rows.append(o)
    for b in book:
        b = dict(b)
        b.setdefault("id", slug(b["name"]))
        rows.append(b)
    return rows, report


def terms(source):
    """(licence, rights) for a record's source. An unknown kind of source stops the build."""
    if source.startswith("Wikipedia '"):
        return "CC-BY-SA-4.0", "attribute-share-alike"
    if source.startswith(("USAF fact sheet", "US Navy fact file")):
        return "US-government-work", "cite-source"
    cited = ("Jenkinson,", "AeroVironment ", "Insitu ", "IAI ", "Singapore MINDEF", "Elbit ", "Baykar ", "Joby ")
    if source.startswith(cited):
        return "cited-facts", "cite-source"
    raise SystemExit(f"no licence and rights recorded for source: {source[:80]!r}; add it to terms()")


def fmt(v):
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, int):
        return str(v)
    return repr(round(v, 4))


def main():
    raw = json.load(open(sys.argv[1])); book = json.load(open(sys.argv[2]))
    rows, report = build(raw, book)
    order = ["ga_single", "ga_twin", "turboprop", "bizjet", "airliner", "transport", "bomber", "fighter",
             "trainer", "uav", "glider", "seaplane", "helicopter", "tiltrotor", "vtol"]
    rows.sort(key=lambda o: (order.index(o["class"]) if o["class"] in order else 99, o["name"]))
    out = ["# Historical aircraft database. Generated by tools/aircraft_db/make_toml.py; do not edit by hand.",
           "# Values are approximate (infobox data of public Wikipedia pages, CC BY-SA 4.0, plus the cited books).",
           "# Verify against the manufacturer's data before relying on any number. SI units; thrust and power are per engine.", ""]
    for o in rows:
        o["licence"], o["rights"] = terms(o.get("source", ""))
        out.append("[[aircraft]]")
        for k, v in o.items():
            out.append(f"{k} = {fmt(v)}")
        out.append("")
    open(sys.argv[3], "w").write("\n".join(out))
    import collections
    c = collections.Counter(o["class"] for o in rows)
    report.append(f"KEPT {len(rows)}: " + ", ".join(f"{k}={v}" for k, v in sorted(c.items())))
    open(sys.argv[4], "w").write("\n".join(report) + "\n")
    print(report[-1])

main()
