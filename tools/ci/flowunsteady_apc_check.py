"""Compares the isolated APC 10x7 run with McCrink and Gregory's measurement.

Experimental thrust, torque and efficiency at J = 0.40 (APC Thin-Electric 10x7, 9200 rpm) are the
values FLOWUnsteady's examples/propeller/propeller_postprocessing.jl takes from McCrink and
Gregory (2017, "Blade Element Momentum Modeling of Low-Reynolds Electric Propulsion Systems",
J. Aircraft, Figs. 16 and 20): CT 0.0923, CQ 0.00912, eta 0.656. The simulated values are the means
over the last revolution of the rotor monitor's convergence file.
Usage: flowunsteady_apc_check.py CSV TOLERANCE
"""
import csv
import sys

import numpy as np

EXP = {"CT": 0.0923, "CQ": 0.00912, "eta": 0.656}


def main():
    path, tol = sys.argv[1], float(sys.argv[2])
    rows = list(csv.DictReader(open(path)))
    t = np.array([float(r["T"]) for r in rows])
    rpm = float(rows[-1]["RPM_1"])
    last = t >= t[-1] - 60.0 / rpm
    sim = {
        "CT": np.mean([float(r["CT_1"]) for r, m in zip(rows, last) if m]),
        "CQ": np.mean([float(r["CQ_1"]) for r, m in zip(rows, last) if m]),
        "eta": np.mean([float(r["eta_1"]) for r, m in zip(rows, last) if m]),
    }
    worst = 0.0
    print(f"{'':6}{'AVIDES case':>14}{'measured':>12}{'error':>9}")
    for k, v in EXP.items():
        err = (sim[k] - v) / v
        worst = max(worst, abs(err))
        print(f"{k:6}{sim[k]:14.5f}{v:12.5f}{100 * err:8.1f}%")
    assert worst <= tol, f"worst error {100 * worst:.1f}% exceeds {100 * tol:.0f}%"
    print("APC 10x7 J=0.40 agreement OK")


main()
