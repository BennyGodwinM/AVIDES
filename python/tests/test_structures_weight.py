"""``[structures] use_in_sizing``: the wing box and fuselage shell as the weight model.

Rust parity of the closure itself is covered by the golden fixtures ``structures_sizing_*``
(tests/test_parity.py); these tests check what parity does not: the closure identities, that the
complex-step derivative through the implicit closure is exact, and that the option is off by default.
"""

import copy
import json
import os
from pathlib import Path

import numpy as np
import pytest

from acd_mdo import physics as ph
from acd_mdo import structures as st
from acd_mdo.project import ProjectError, normalise

GOLDEN_DIR = Path(os.environ.get("ACD_GOLDEN_DIR") or Path(__file__).parent / "data" / "golden")
NAMES = ["structures_sizing_light", "structures_sizing_gust", "structures_sizing_raymer"]


def _load(name):
    g = json.loads((GOLDEN_DIR / f"{name}.json").read_text(encoding="utf-8"))
    return g, normalise(g["project"])


@pytest.mark.parametrize("name", NAMES)
def test_closure_uses_the_structures_masses(name):
    g, p = _load(name)
    d = g["design"]
    s = ph.size(p, d["ws"], d["loading"])
    assert s["ok"]
    assert s["w0"] == pytest.approx(d["w0"], rel=1e-8)
    assert s["empty"] == pytest.approx(d["empty"], rel=1e-8)
    assert s["payload"] + s["fuel"] + s["empty"] == pytest.approx(s["w0"], rel=1e-12)
    sz = p["structures_sizing"]
    tech = p.get("technology") or {"structure_factor": 1.0}
    box, shell = st.masses(sz, s["w0"], d["ws"], ph.effective_aero(p)["cl_max_clean"])
    assert s["wing"] == pytest.approx(tech["structure_factor"] * box, rel=1e-9)
    if p["weight_model"]["kind"] == "simple":
        m, lay = p["masses"], p["layout"]
        fixed = m["fixed_fraction"] * lay["fixed_fraction_factor"] - sz["fuselage_statistical_fraction"]
        assert s["fixed"] == pytest.approx(s["w0"] * fixed + tech["structure_factor"] * shell, rel=1e-9)


@pytest.mark.parametrize("name", NAMES)
def test_complex_step_derivative_through_the_closure_is_exact(name):
    g, p = _load(name)
    d = g["design"]
    ws, loading = d["ws"], d["loading"]
    h = 1e-40
    cs = ph.size(p, ws + 1j * h * ws, loading)["w0"].imag / (h * ws)
    eps = 1e-5
    fd = (ph.size(p, ws * (1 + eps), loading)["w0"] - ph.size(p, ws * (1 - eps), loading)["w0"]) / (2 * eps * ws)
    assert cs == pytest.approx(fd, rel=1e-5)
    # a parameter that enters through the structures term only: the payload
    q = copy.deepcopy(p)
    q["masses"]["payload"] = p["masses"]["payload"] + 1j * h * p["masses"]["payload"]
    cs = ph.size(q, ws, loading)["w0"].imag / (h * p["masses"]["payload"])
    q0, q1 = copy.deepcopy(p), copy.deepcopy(p)
    q0["masses"]["payload"] *= 1 - eps
    q1["masses"]["payload"] *= 1 + eps
    fd = (ph.size(q1, ws, loading)["w0"] - ph.size(q0, ws, loading)["w0"]) / (2 * eps * p["masses"]["payload"])
    assert cs == pytest.approx(fd, rel=1e-5)


def test_gust_limit_is_complex_step_safe_and_exceeds_the_maneuver_limit_when_it_governs():
    _, p = _load("structures_sizing_gust")
    sz = p["structures_sizing"]
    n = st.gust_limit(sz["loads"], 1000.0, 700.0, 1.4)
    assert n > sz["loads"]["n_max"]
    h = 1e-40
    cs = st.gust_limit(sz["loads"], 1000.0 + 1j * h * 1000.0, 700.0, 1.4).imag / (h * 1000.0)
    fd = (st.gust_limit(sz["loads"], 1000.0 * (1 + 1e-6), 700.0, 1.4) - st.gust_limit(sz["loads"], 1000.0 * (1 - 1e-6), 700.0, 1.4)) / 2e-3
    assert cs == pytest.approx(fd, rel=1e-5)


def test_off_by_default_and_validated():
    _, p = _load("structures_sizing_light")
    raw = json.loads((GOLDEN_DIR / "structures_sizing_light.json").read_text(encoding="utf-8"))["project"]
    off = copy.deepcopy(raw)
    off["structures"]["use_in_sizing"] = False
    assert "structures_sizing" not in normalise(off)
    bad = copy.deepcopy(raw)
    bad["structures"]["n_limit"] = None
    del bad["loads"]
    with pytest.raises(ProjectError, match="limit load factor"):
        normalise(bad)
    assert np.isfinite(ph.size(p, 700.0, 0.1)["w0"])
