"""Render LaTeX math (matplotlib mathtext, Computer Modern) to transparent PNGs. Usage: tex2png.py jobs.json
jobs.json = [[tex, out.png], ...]. Light text for dark cards."""
import json, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
plt.rcParams["mathtext.fontset"] = "cm"
for tex, out in json.load(open(sys.argv[1])):
    fig = plt.figure(figsize=(0.1, 0.1), dpi=300)
    fig.text(0, 0, f"${tex}$", fontsize=40, color="#e6edf6")
    fig.savefig(out, dpi=300, transparent=True, bbox_inches="tight", pad_inches=0.12)
    plt.close(fig)
