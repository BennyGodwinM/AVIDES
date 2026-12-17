"""Checks the rotor tilt and wake direction of a FLOWUnsteady hover-to-cruise run.

Reads the blade surfaces and particle fields the run wrote and fails when:
  * the rotor axis is not vertical early (hover) or not along x late (cruise),
  * the hub is not above the wing plane (the AVIDES hub position is lost) or falls more than 1 m
    in the run (the vehicle only translates along -x),
  * the air near the rotor does not move downward early (thrust up in hover).
Usage: flowunsteady_wake_check.py DIR RUN EARLY_STEP LATE_STEP ROTOR_RADIUS_M
"""
import sys

import h5py
import numpy as np


def vtk_points(path):
    lines = open(path).read().split("\n")
    i = next(k for k, ln in enumerate(lines) if ln.startswith("POINTS"))
    n = int(lines[i].split()[1])
    vals = " ".join(lines[i + 1 :]).split()
    return np.array(vals[: 3 * n], float).reshape(n, 3)


def disc(d, run, rotor, step):
    """Hub centre and rotor axis (unit, sign undetermined) from the root and tip of two blades."""
    b = [vtk_points(f"{d}/{run}_Tilt{rotor}_Rotor_Blade{k}_vlm.{step}.vtk") for k in (1, 2)]
    r1, r2, t1, t2 = b[0][0], b[1][0], b[0][-1], b[1][-1]
    # root and tip points lie on the lifting line: take the centre from the blade lines' mean
    centre = (r1 + r2) / 2
    n = np.cross(t1 - r1, t2 - r2)
    return centre, n / np.linalg.norm(n)


def main():
    d, run, early, late, radius = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), float(sys.argv[5])
    with h5py.File(f"{d}/{run}_pfield.{early}.h5", "r") as f:
        x = np.array(f["X"])
        vel = np.array(f["velocity"])
    for rotor in (1, 2):
        hub_e, ax_e = disc(d, run, rotor, early)
        hub_l, ax_l = disc(d, run, rotor, late)
        print(f"rotor {rotor}: early hub {hub_e.round(2)} axis {ax_e.round(3)}; late hub {hub_l.round(2)} axis {ax_l.round(3)}")
        assert abs(ax_e[2]) > 0.95, "hover rotor axis is not vertical"
        assert abs(ax_l[0]) > 0.95, "cruise rotor axis is not along x"
        assert hub_e[2] > 0.5, "hub is not above the wing plane: the AVIDES hub height is lost"
        assert abs(hub_l[2] - hub_e[2]) < 1.0, "the hub moved vertically although the vehicle only translates along -x"
        near = np.linalg.norm(x - hub_e, axis=1) < 1.5 * radius
        vz = vel[near, 2].mean()
        print(f"  {near.sum()} particles within 1.5 R of the hub, mean vertical velocity {vz:.2f} m/s")
        assert near.sum() > 50, "too few particles near the rotor to judge the wake"
        # thrust up means the air is pulled down through the disc
        assert vz < -1.0, "the hover wake does not move downward: the rotor thrust points down"
    print("rotor tilt and wake direction OK")


main()
