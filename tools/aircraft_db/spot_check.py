#!/usr/bin/env python3
"""Spot-check database entries against independent reference values.

References are well-known published figures (type-certificate / manufacturer data as widely
quoted) and Roskam, Airplane Design Part I, Tables 2.5-2.9 (W_TO in lb). Prints a markdown table;
mismatches above 5 percent usually mean a different variant than the reference.
Usage: spot_check.py aircraft.toml > spot_checks.md
"""
import sys, tomllib

LB = 0.45359237
# name: (W0 kg, S m2 or None, reference text)
REF = {
    "Cessna 172": (1111, 16.2, "Cessna 172S POH"),
    "Cessna 208 Caravan": (3629, 25.96, "Cessna 208 TCDS A37CE"),
    "Pilatus PC-12": (4740, 25.81, "Pilatus PC-12 data sheet"),
    "Learjet 35": (18000 * LB, 23.53, "Learjet 35A AFM (18,000 lb)"),
    "Gulfstream V": (90500 * LB, 105.6, "Gulfstream V data (90,500 lb)"),
    "Douglas DC-3": (25200 * LB, 91.7, "DC-3 TCDS (25,200 lb)"),
    "Boeing 737": (115500 * LB, None, "Roskam Part I Table 2.9, 737-200 (115,500 lb)"),
    "Boeing 727": (184800 * LB, None, "Roskam Part I Table 2.9, 727-200 (184,800 lb)"),
    "Boeing 747": (775000 * LB, None, "Roskam Part I Table 2.9, 747-200B (775,000 lb)"),
    "Airbus A310": (291000 * LB, None, "Roskam Part I Table 2.9, A310-202 (291,000 lb)"),
    "Ilyushin Il-62": (357150 * LB, None, "Roskam Part I Table 2.9, Il-62M (357,150 lb)"),
    "Concorde": (185070, 358.25, "Concorde type data (408,000 lb)"),
    "Boeing B-52 Stratofortress": (488000 * LB, 371.6, "B-52H Dash-1 (488,000 lb)"),
    "Lockheed C-130 Hercules": (155000 * LB, 162.1, "C-130H (155,000 lb)"),
    "Lockheed C-5 Galaxy": (840000 * LB, 576.0, "C-5A (840,000 lb)"),
    "General Dynamics F-16 Fighting Falcon": (21772, 27.87, "F-16C Block 50 max take-off (48,000 lb)"),
    "McDonnell Douglas F-15 Eagle": (68000 * LB, 56.5, "F-15C max take-off (68,000 lb)"),
    "Grumman F-14 Tomcat": (74349 * LB, 52.49, "F-14A max take-off (74,349 lb)"),
    "McDonnell Douglas F-4 Phantom II": (61795 * LB, 49.24, "F-4E max take-off (61,795 lb)"),
    "Lockheed Martin F-22 Raptor": (83500 * LB, 78.04, "F-22A max take-off (83,500 lb)"),
    "Lockheed Martin F-35 Lightning II": (70000 * LB, 42.7, "F-35A max take-off (70,000 lb)"),
    "Fairchild Republic A-10 Thunderbolt II": (51000 * LB, 47.01, "A-10A max take-off (51,000 lb)"),
    "Northrop T-38 Talon": (12093 * LB, 15.79, "T-38A max take-off (12,093 lb)"),
    "Supermarine Spitfire": (3039, 22.48, "Spitfire Mk I (6,700 lb)"),
    "North American P-51 Mustang": (12100 * LB, 21.83, "P-51D max take-off (12,100 lb)"),
    "Lockheed SR-71 Blackbird": (172000 * LB, 167.0, "SR-71A max take-off (172,000 lb)"),
    "Bell 206": (1451, None, "Bell 206B-3 max gross (3,200 lb)"),
    "Sikorsky UH-60 Black Hawk": (22000 * LB, None, "UH-60A max gross (22,000 lb)"),
    "Bell–Boeing V-22 Osprey": (52600 * LB, None, "MV-22B max take-off, STO (52,600 lb)"),
    "Boeing AH-64 Apache": (23000 * LB, None, "AH-64D max gross (23,000 lb)"),
    "Mil Mi-8": (13000, None, "Mi-8T max take-off"),
}
DISC = {"Bell 206": (10.16, "dia 10.16 m"), "Sikorsky UH-60 Black Hawk": (16.36, "dia 16.36 m"),
        "Boeing AH-64 Apache": (14.63, "dia 14.63 m"), "Mil Mi-8": (21.29, "dia 21.29 m"),
        "Bell–Boeing V-22 Osprey": (11.58, "2 rotors, dia 11.58 m")}
import math

db = {a["name"]: a for a in tomllib.load(open(sys.argv[1], "rb"))["aircraft"]}
print("| Aircraft | W0 database (kg) | W0 reference (kg) | diff | S database (m2) | S reference (m2) | diff | Reference |")
print("|---|---|---|---|---|---|---|---|")
bad = 0
for n, (w, s, src) in REF.items():
    a = db.get(n)
    if not a:
        print(f"| {n} | not in database | {w:.0f} | | | | | {src} |"); continue
    dw = a["mtow_kg"] / w - 1
    sa = a.get("wing_area_m2")
    if s is None and n in DISC:
        d, _ = DISC[n]; s = None
        ds = ""; sdb = f"disc {a.get('disc_area_m2', 0):.0f}"
        n_r = 2 if "V-22" in n else 1
        sref = f"disc {n_r * math.pi * d * d / 4:.0f}"
        ds = f"{a.get('disc_area_m2', 0) / (n_r * math.pi * d * d / 4) - 1:+.1%}"
    elif s is not None and sa:
        sdb = f"{sa:.1f}"; sref = f"{s:.1f}"; ds = f"{sa / s - 1:+.1%}"
    else:
        sdb = f"{sa:.1f}" if sa else "-"; sref = "-"; ds = ""
    flag = " **" if abs(dw) > 0.05 or (ds and abs(float(ds.strip('%+')) ) > 5) else ""
    bad += bool(flag)
    print(f"| {n}{flag} | {a['mtow_kg']:.0f} | {w:.0f} | {dw:+.1%} | {sdb} | {sref} | {ds} | {src} |")
print(f"\n{len(REF)} spot checks, {bad} differ by more than 5 percent (marked **).")
