"""Checks which way the rotor wake goes in a FLOWUnsteady hover-to-cruise run.

In hover the rotor axis is vertical, so the slipstream leaves downward (z decreases); in cruise it
leaves aft (x increases, the vehicle flies along -x). Reads the particle positions of two output
steps and fails if the wake does not go the way the tilt angle says. Usage:
  flowunsteady_wake_check.py DIR RUN_NAME EARLY_STEP LATE_STEP
"""
import sys

import h5py
import numpy as np


def positions(path):
    with h5py.File(path, "r") as f:
        names = []
        f.visititems(lambda n, o: names.append((n, o.shape)) if isinstance(o, h5py.Dataset) else None)
        print(path, names)
        key = next(n for n, sh in names if n.lower() in ("x", "position", "positions") or n.endswith("/X"))
        x = np.array(f[key])
    return x if x.shape[0] == 3 else x.T


def main():
    d, run, early, late = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    xe = positions(f"{d}/{run}_pfield.{early}.h5")
    xl = positions(f"{d}/{run}_pfield.{late}.h5")
    for name, x in (("early", xe), ("late", xl)):
        print(name, "n =", x.shape[1], "mean xyz =", x.mean(axis=1), "min xyz =", x.min(axis=1), "max xyz =", x.max(axis=1))
    # early: the wake sits below the rotors (z < 0 in the wing frame, hubs are at about z = 0)
    assert xe[2].mean() < -0.1 * (xe[0].max() - xe[0].min() + 1e-9) or xe[2].min() < -1.0, "hover wake does not go down"
    assert abs(xe[2].mean()) > abs(xe[0].mean()), "hover wake goes sideways, not down"
    # late: the wake trails behind, in +x, further than it went down
    assert xl[0].max() - xl[0].min() > xl[2].max() - xl[2].min(), "cruise wake does not trail aft"
    print("wake direction OK")


main()
