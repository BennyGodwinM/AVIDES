#!/usr/bin/env python3
"""Fail when a UI screenshot has content touching the right window edge (a tab laid out wider than the window).
usage: check_edge.py <dir-of-pngs> [edge_px=6]
The last `edge_px` columns of a correctly laid-out tab hold only the panel background."""
import sys, glob, os
from PIL import Image
import numpy as np

d = sys.argv[1]; edge = int(sys.argv[2]) if len(sys.argv) > 2 else 8
bad = []
for f in sorted(glob.glob(os.path.join(d, "*.png"))):
    a = np.asarray(Image.open(f).convert("RGB")).astype(int)
    h, w, _ = a.shape
    # Ignore the title/tab bar and the bottom bars (Next-step bar and status bar, about 62 px); the central area is what overflows.
    # The outermost 4 px may hold the floating scroll bar, which is fine; overflowing content runs through the
    # columns before it too.
    band = a[int(h * 0.12):int(h * 0.90), w - edge - 4:w - 4, :]
    diff = np.abs(band - np.median(band.reshape(-1, 3), axis=0)).sum(axis=2)
    frac = (diff > 40).mean()
    if frac > 0.02:
        bad.append((os.path.basename(f), round(frac * 100, 1)))
for n, p in bad:
    print(f"EDGE OVERFLOW {n}: {p}% of the right-edge strip is content")
print("edge check:", "FAILED" if bad else "ok", f"({len(glob.glob(os.path.join(d, '*.png')))} screenshots)")
sys.exit(1 if bad else 0)
