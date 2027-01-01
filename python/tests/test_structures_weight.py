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
NAMES = ["structures_sizing_light", "structures_sizing_gust", "structures_sizing_raymer", "structures_sizing_buckling", "structures_sizing_wingbox"]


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


def test_buckling_torsion_terms_add_mass_and_are_validated():
    _, p = _load("structures_sizing_buckling")
    sz = dict(p["structures_sizing"])
    base = dict(sz, buckling=False, torsion=False, n_negative=None, vtail_area_m2=None, vtail_arm_m=None, vtail_cp_height_m=None, maneuver_speed_eas_ms=None)
    w0, ws, clmax = 1378.0, 700.0, 1.4
    box0, shell0 = st.masses(base, w0, ws, clmax)
    box1, shell1 = st.masses(sz, w0, ws, clmax)
    assert box1 > box0 and shell1 > shell0
    # each switch alone cannot lower the mass
    for k, v in (("buckling", True), ("torsion", True)):
        b, s = st.masses(dict(base, **{k: v}), w0, ws, clmax)
        assert b >= box0 and s >= shell0
    # complex-step derivative with respect to W0 is exact
    h = 1e-40
    cs = st.masses(sz, w0 + 1j * h * w0, ws, clmax)[0].imag / (h * w0)
    fd = (st.masses(sz, w0 * (1 + 1e-6), ws, clmax)[0] - st.masses(sz, w0 * (1 - 1e-6), ws, clmax)[0]) / (2e-6 * w0)
    assert cs == pytest.approx(fd, rel=1e-5)
    g, _ = _load("structures_sizing_buckling")
    bad = copy.deepcopy(g["project"])
    bad["structures"]["vtail_area_m2"] = None
    with pytest.raises(ProjectError):
        normalise(bad)


def test_far25_gust_profile_matches_the_regulation_and_rust():
    """14 CFR 25.341(a): U_ref 56 / 44 / 20.86 ft/s, F_g = 0.5 (F_gz + F_gm), (H/350 ft)^(1/6)."""
    ft = 0.3048
    assert st.far25_uref_ms(0.0) == pytest.approx(17.07, abs=0.005)  # CS-25 value
    assert st.far25_uref_ms(4572.0) == pytest.approx(13.41, abs=0.005)
    assert st.far25_uref_ms(18288.0) == pytest.approx(6.36, abs=0.005)
    uref = st.far25_uref_ms(0.0)
    u, h = st.far25_critical(uref, 1.0)
    assert u / ft == pytest.approx(56.0) and h / ft == pytest.approx(350.0)
    assert st.far25_uds_ms(uref, 1.0, 30.0 * ft) / u == pytest.approx((30.0 / 350.0) ** (1.0 / 6.0))
    ld = {"mlw_ratio": 0.8, "mzfw_ratio": 0.85, "max_operating_altitude_m": 41_000.0 * ft}
    fgz, fgm = 1.0 - 41_000.0 / 250_000.0, np.sqrt(0.85 * np.tan(np.pi * 0.8 / 4.0))
    assert st.far25_fg(ld, 0.0) == pytest.approx(0.5 * (fgz + fgm)) and st.far25_fg(ld, 0.0) == pytest.approx(0.8109, abs=1e-3)
    assert st.far25_fg(ld, 41_000.0 * ft) == pytest.approx(1.0)
    assert st.far25_fg({"mlw_ratio": None, "mzfw_ratio": None, "max_operating_altitude_m": None}, 0.0) == 1.0


def test_far25_limit_is_complex_step_safe_and_follows_the_gust_line():
    _, p = _load("structures_sizing_far25")
    ld = p["structures_sizing"]["loads"]
    assert ld["gust"] == "far25"
    n = st.gust_limit(ld, 1000.0, 700.0, 1.4)
    assert n > ld["n_max"]
    h = 1e-40
    cs = st.gust_limit(ld, 1000.0 + 1j * h * 1000.0, 700.0, 1.4).imag / (h * 1000.0)
    fd = (st.gust_limit(ld, 1000.0 * (1 + 1e-6), 700.0, 1.4) - st.gust_limit(ld, 1000.0 * (1 - 1e-6), 700.0, 1.4)) / 2e-3
    assert cs == pytest.approx(fd, rel=1e-5)


def test_far25_inputs_are_validated():
    raw = json.loads((GOLDEN_DIR / "structures_sizing_far25.json").read_text(encoding="utf-8"))["project"]
    bad = copy.deepcopy(raw)
    bad["loads"]["mlw_ratio"] = 1.5
    with pytest.raises(ProjectError, match="mlw_ratio"):
        normalise(bad)
    bad = copy.deepcopy(raw)
    bad["loads"]["gust"] = "mil8861"
    with pytest.raises(ProjectError, match="far25"):
        normalise(bad)


def test_von_karman_psd_limits_and_normalization():
    """25.341(b)(2): Phi(0) = L/pi, slope -5/3, integral 0..inf = 1 (matches the Rust tests)."""
    scale = st.FAR25_TURB_L_FT * 0.3048
    assert st.von_karman_phi(0.0, scale) == pytest.approx(scale / np.pi, rel=1e-12)
    slope = np.log(st.von_karman_phi(10.0, scale) / st.von_karman_phi(1.0, scale)) / np.log(10.0)
    assert slope == pytest.approx(-5.0 / 3.0, abs=1e-3)
    assert st.rms_response_sq(lambda om: np.ones_like(om), scale) == pytest.approx(1.0, abs=2e-5)
    assert st.rms_response_sq(lambda om: 4.0 * np.ones_like(om), 100.0) == pytest.approx(4.0, abs=8e-5)


def test_turbulence_intensity_profile_and_heave_worked_number():
    ft = 0.3048
    assert st.far25_sigma_ref_ms(0.0) / ft == pytest.approx(90.0)
    assert st.far25_sigma_ref_ms(12_000.0 * ft) / ft == pytest.approx(84.5)
    assert st.far25_sigma_ref_ms(24_000.0 * ft) / ft == pytest.approx(79.0)
    assert st.far25_sigma_ref_ms(60_000.0 * ft) / ft == pytest.approx(79.0)
    ld = {"gust_altitude_m": 0.0, "mlw_ratio": None, "mzfw_ratio": None, "max_operating_altitude_m": None}
    assert st.far25_sigma_ms(ld, 84.0, 60.0, 84.0) / ft == pytest.approx(45.0)
    assert st.far25_sigma_ms(ld, 72.0, 60.0, 84.0) / ft == pytest.approx(67.5)
    # Worked number (scipy quad of the same integral): a1 = 9.2224e-4, bound 1/(g lam) = 2.5521e-3.
    a1 = st.turb_a1(1200.0, 5.0, 1.225, st.FAR25_TURB_L_FT * ft)
    assert a1 == pytest.approx(9.2224e-4, abs=2e-8)
    assert a1 * 60.0 * 90.0 * ft == pytest.approx(1.518, abs=2e-3)


@pytest.mark.parametrize("gust", ["far25_continuous", "far25_envelope"])
def test_continuous_turbulence_limit_is_complex_step_safe(gust):
    _, p = _load("structures_sizing_far25_continuous")
    ld = dict(p["structures_sizing"]["loads"])
    assert ld["gust"] == "far25_continuous"
    ld["gust"] = gust
    n = st.gust_limit(ld, 1000.0, 700.0, 1.4)
    assert n > ld["n_max"]
    h = 1e-40
    cs = st.gust_limit(ld, 1000.0 + 1j * h * 1000.0, 700.0, 1.4).imag / (h * 1000.0)
    fd = (st.gust_limit(ld, 1000.0 * (1 + 1e-6), 700.0, 1.4) - st.gust_limit(ld, 1000.0 * (1 - 1e-6), 700.0, 1.4)) / 2e-3
    assert cs == pytest.approx(fd, rel=1e-5)
    if gust == "far25_envelope":
        lim = [st.gust_limit(dict(ld, gust=g), 1000.0, 700.0, 1.4) for g in ("far25", "far25_continuous")]
        assert n == pytest.approx(max(lim))
