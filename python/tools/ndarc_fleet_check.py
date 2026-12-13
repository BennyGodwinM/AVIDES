"""Fit the unpredicted-equipment fraction of the NDARC weight model on the fleet database.

For every turboshaft helicopter of data/aircraft/aircraft.toml with empty weight, installed power and rotor diameter, the
NDARC parametric groups (acd_mdo.ndarc_weights, without the fixed equipment) are evaluated at the published MTOW; the
residual (published empty weight minus the groups) over MTOW is the fraction of gross weight that NDARC leaves to the
fixed equipment. The median is FIXED_EQUIPMENT_FRACTION. Assumed for every helicopter (not in the database): 4 blades,
solidity 0.08, tip speed 215 m/s, fuel 12% of MTOW, sfc 0.33 kg/(kW h).

Run: python python/tools/ndarc_fleet_check.py
"""

from __future__ import annotations

import statistics as st
import sys
from pathlib import Path

import tomllib

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from acd_mdo.ndarc_weights import FIXED_EQUIPMENT_FRACTION, G0, nd_inputs, ndarc_lines  # noqa: E402


def main() -> None:
    fleet = tomllib.loads((ROOT / "data" / "aircraft" / "aircraft.toml").read_text(encoding="utf-8"))["aircraft"]
    heli = [
        r
        for r in fleet
        if r["class"] == "helicopter"
        and r["propulsion"] == "turboshaft"
        and r.get("empty_kg")
        and r.get("power_w")
        and r.get("rotor_diameter_m")
        and r["mtow_kg"] > 1500
    ]
    nd = nd_inputs({"fixed_equipment": 0.0})
    rows = []
    for r in heli:
        lines = ndarc_lines(
            helicopter=True,
            weight_n=r["mtow_kg"] * G0,
            radius_m=r["rotor_diameter_m"] / 2,
            n_rotor=1,
            blades=4,
            solidity=0.08,
            tip_speed=215.0,
            installed_w=r["power_w"],
            fuel_kg=0.12 * r["mtow_kg"],
            sfc=0.33,
            engines=max(r["n_engines"], 1),
            wing=None,
            cruise_speed=70.0,
            nd=nd,
        )
        pred = sum(kg for _, kg, _ in lines)
        rows.append((r["name"], r["mtow_kg"], r["empty_kg"], pred, (r["empty_kg"] - pred) / r["mtow_kg"]))
    for name, mtow, empty, pred, frac in sorted(rows, key=lambda x: x[1]):
        print(f"{name[:32]:32s} MTOW {mtow:7.0f}  empty {empty:6.0f}  groups {pred:6.0f}  residual/MTOW {frac:6.3f}")
    fr = [x[4] for x in rows]
    q = st.quantiles(fr, n=4)
    print(f"\n{len(rows)} helicopters: median {st.median(fr):.3f}, mean {st.mean(fr):.3f}, sd {st.pstdev(fr):.3f}, quartiles {q[0]:.3f} to {q[2]:.3f}")
    print(f"FIXED_EQUIPMENT_FRACTION in the model: {FIXED_EQUIPMENT_FRACTION}")


if __name__ == "__main__":
    main()
