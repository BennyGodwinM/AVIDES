"""Wing-geometry design variables (``[mdo.geometry]``)."""

from pathlib import Path

import numpy as np
import pytest

from acd_mdo import physics as ph
from acd_mdo.optimize import run
from acd_mdo.project import ProjectError, normalise_geometry

GEO = {"aspect_ratio": 3.5, "sweep": 35.0, "thickness": 0.06, "ar_exponent": 0.785}
DVS = [
    {"param": "geometry.aspect_ratio", "lower": 1.0, "upper": 8.0},
    {"param": "geometry.sweep", "lower": 0.0, "upper": 55.0},
    {"param": "geometry.thickness", "lower": 0.04, "upper": 0.12},
]


def test_reference_geometry_reproduces_the_baseline(fighter):
    base = run(fighter, {})
    same = run(fighter, {"geometry": {**GEO, "wave_drag": False}})
    assert same["design"]["w0"] == pytest.approx(base["design"]["w0"], rel=1e-9)


def test_scales_follow_the_textbook_trends():
    g = normalise_geometry(GEO)
    assert ph.geometry_scales(g)["k1"] == pytest.approx(1.0)
    hi = ph.geometry_scales({**g, "aspect_ratio": 7.0})
    assert 0.5 < hi["k1"] < 1.0  # K1 falls with AR, but Oswald e falls too (Raymer Eq. 12.49)
    assert hi["wing_mass"] > 1.0
    swept = ph.geometry_scales({**g, "sweep": 55.0})
    assert swept["cl_max"] < 1.0 and swept["wing_mass"] > 1.0
    assert ph.geometry_scales({**g, "thickness": 0.12})["wing_mass"] < 1.0


def test_wave_drag_grows_with_mach_and_falls_with_sweep(fighter):
    g = normalise_geometry(GEO)
    p = {**fighter, "geometry": g}
    a = ph.effective_aero(p)
    assert ph.wave_drag(a, 0.5, 0.3) == 0.0
    assert ph.wave_drag(a, 1.1, 0.3) > ph.wave_drag(a, 0.95, 0.3) > 0.0
    more = ph.effective_aero({**fighter, "geometry": {**g, "sweep": 55.0}})
    assert ph.wave_drag(more, 1.0, 0.3) < ph.wave_drag(a, 1.0, 0.3)


def test_geometry_optimisation_is_interior_and_gradients_are_exact(fighter):
    r = run(fighter, {"geometry": GEO, "design_variables": DVS})
    assert r["status"] == "optimal"
    assert r["derivative_check"]["ok"], r["derivative_check"]
    g = r["design"]["geometry"]
    assert 1.0 < g["aspect_ratio"] < 8.0
    assert g["span"] == pytest.approx(np.sqrt(g["aspect_ratio"] * g["wing_area"]))
    assert set(r["design"]["design_variables"]) == {d["param"] for d in DVS}


def test_geometry_input_is_validated(fighter):
    with pytest.raises(ProjectError):
        normalise_geometry({"aspect_ratio": 3.0, "bogus": 1})
    with pytest.raises(ProjectError):
        normalise_geometry({"sweep": 10.0})
    with pytest.raises(ProjectError):
        normalise_geometry({"aspect_ratio": 3.0, "thickness": 0.9})


def test_oswald_efficiency_matches_raymer_equations():
    # Eq. (12.48), straight wing, A = 8: 1.78 (1 - 0.045 * 8^0.68) - 0.64
    assert ph.oswald_efficiency(8.0, 0.0) == pytest.approx(1.78 * (1 - 0.045 * 8**0.68) - 0.64)
    # Eq. (12.49), swept, A = 3.5, 35 deg
    assert ph.oswald_efficiency(3.5, 35.0) == pytest.approx(4.61 * (1 - 0.045 * 3.5**0.68) * np.cos(np.radians(35.0)) ** 0.15 - 3.1)
    # linear interpolation between 0 and 30 deg, continuous at 30
    assert ph.oswald_efficiency(5.0, 15.0) == pytest.approx(
        0.5 * (1.78 * (1 - 0.045 * 5**0.68) - 0.64 + 4.61 * (1 - 0.045 * 5**0.68) * np.cos(np.radians(15.0)) ** 0.15 - 3.1)
    )
    assert ph.oswald_efficiency(5.0, 30.0) == pytest.approx(4.61 * (1 - 0.045 * 5**0.68) * np.cos(np.radians(30.0)) ** 0.15 - 3.1)


def test_gradients_do_not_depend_on_the_hash_seed():
    """Regression: sparsity detected at the start point dropped wave-drag entries, and OpenMDAO's
    variable ordering (hash-seed dependent) decided whether the optimizer then converged."""
    import os
    import subprocess
    import sys
    from pathlib import Path

    code = (
        "import sys; sys.path.insert(0, '.');"
        "from acd_mdo import project; from acd_mdo.optimize import run;"
        "from tests.test_geometry import GEO, DVS;"
        "p, _ = project.load('../examples/fighter.toml');"
        "r = run(p, {'geometry': GEO, 'design_variables': DVS});"
        "print(r['status'], r['derivative_check']['ok'])"
    )
    root = Path(__file__).resolve().parents[1]
    for seed in ("0", "9", "11"):
        out = subprocess.run(
            [sys.executable, "-c", code],
            cwd=root,
            env={**os.environ, "PYTHONHASHSEED": seed, "PYTHONPATH": str(root)},
            capture_output=True,
            text=True,
            timeout=300,
        )
        assert out.stdout.split()[-2:] == ["optimal", "True"], (seed, out.stdout, out.stderr[-500:])


def _buildup_fighter():
    from pathlib import Path

    from acd_mdo.project import load

    p, _ = load(Path(__file__).resolve().parents[2] / "examples" / "aero_buildup_fighter.toml")
    return p


def test_buildup_follows_geometry_and_keeps_complex_step_exact():
    p = _buildup_fighter()
    b = p["aero_buildup"]
    g = normalise_geometry({"aspect_ratio": b["aspect_ratio"], "sweep": b["le_sweep_deg"], "thickness": 0.06, "wave_drag": False})
    base = ph.effective_aero({**p, "geometry": g})
    thick = ph.effective_aero({**p, "geometry": {**g, "thickness": 0.12}})
    assert thick["cd0"] > base["cd0"]  # thicker wing: larger form factor
    hi = ph.effective_aero({**p, "geometry": {**g, "aspect_ratio": g["aspect_ratio"] + 1.0}})
    assert hi["k1"] != base["k1"] and hi["cd0"] == pytest.approx(base["cd0"])
    z = ph.effective_aero({**p, "geometry": {**g, "sweep": g["sweep"] + 1e-30j}})  # complex step must not raise
    assert np.isfinite(z["cd0"].real)


def test_buildup_geometry_optimisation_runs():
    p = _buildup_fighter()
    r = run(p, {"geometry": {**GEO, "wave_drag": False}, "design_variables": DVS})
    assert r["success"] if "success" in r else r["design"]["w0"] > 0
    assert 0.04 <= r["design"]["geometry"]["thickness"] <= 0.12


# --- [structures] use_in_sizing with the geometry design variables -------------------------------

STRUCT_PROJECT = Path(__file__).parent / "data" / "projects" / "mdo_geometry_structures.toml"


def _struct_case():
    from acd_mdo.project import load

    p, o = load(STRUCT_PROJECT)
    assert p["structures_sizing"] is not None
    return p, o


def _ar_only(o, lo=1.0, hi=8.0):
    return {**o, "design_variables": [{"param": "geometry.aspect_ratio", "lower": lo, "upper": hi}]}


def test_box_takes_the_planform_from_the_design_vector():
    from acd_mdo import structures as st

    p, o = _struct_case()
    sz = p["structures_sizing"]
    g = {**normalise_geometry(o["geometry"]), "aspect_ratio": 6.0, "sweep": 20.0, "thickness": 0.09}
    e = st.with_geometry(sz, g)
    assert (e["aspect_ratio"], e["thickness_to_chord"], e["sweep_qc_deg"]) == (6.0, 0.09, 20.0)
    assert e["taper_ratio"] == sz["taper_ratio"]
    assert e["loads"]["aspect_ratio"] == 6.0
    assert sz["aspect_ratio"] == 3.5  # input untouched
    assert st.with_geometry(sz, None) is sz


def test_structures_weight_is_complex_step_exact_in_the_geometry():
    p, o = _struct_case()
    g0 = normalise_geometry(o["geometry"])
    # torsion on, so that sweep enters the box as well
    sz = {**p["structures_sizing"], "torsion": True, "cm0": -0.05, "dive_speed_eas_ms": 300.0}
    for key, step in (("aspect_ratio", 0.2), ("thickness", 0.004), ("sweep", 1.0)):

        def box(x, key=key, sz=sz):
            q = {**p, "structures_sizing": sz, "geometry": {**g0, key: x}}
            return ph.size(q, 3150.0, 0.8)["wing"]

        x0 = g0[key]
        cs = box(x0 + 1e-30j).imag / 1e-30
        fd = (box(x0 + step * 1e-3) - box(x0 - step * 1e-3)) / (2e-3 * step)
        assert cs == pytest.approx(fd, rel=2e-4), key


def test_aspect_ratio_trades_induced_drag_against_box_weight():
    p, o = _struct_case()
    r = run(p, _ar_only(o))
    assert r["status"] == "optimal" and r["derivative_check"]["ok"], r["derivative_check"]
    ar = r["design"]["geometry"]["aspect_ratio"]
    assert 2.0 < ar < 6.0  # interior optimum: the box gets heavy at high AR
    # the optimum beats both ends of the box
    for a in (1.5, 8.0):
        end = run(p, _ar_only(o, a - 1e-3, a + 1e-3))
        assert end["design"]["w0"] > r["design"]["w0"] * (1 + 1e-3), a
    # the statistical wing mass (no structures model) wants a much lower AR than the wing box
    off = {k: v for k, v in p.items() if k != "structures_sizing"}
    stat = run(off, _ar_only(o))
    assert stat["design"]["geometry"]["aspect_ratio"] < ar - 0.5


def test_three_geometry_variables_with_the_structures_box():
    p, o = _struct_case()
    r = run(p, o)
    assert r["status"] == "optimal" and r["derivative_check"]["ok"], r["derivative_check"]
    g = r["design"]["geometry"]
    assert 1.0 < g["aspect_ratio"] < 8.0


def test_oswald_efficiency_floor_matches_rust():
    # Raymer Eq. (12.49) at A = 10, LE 35 deg gives 0.41 by hand; Raymer p. 444 says typical e is
    # 0.7 to 0.85, so the engine uses the 0.7 floor (same as acd-core).
    raw = 4.61 * (1 - 0.045 * 10**0.68) * np.cos(np.radians(35.0)) ** 0.15 - 3.1
    assert raw == pytest.approx(0.41, abs=0.005)
    assert ph.oswald_efficiency(10.0, 35.0) == pytest.approx(0.7)
    assert ph.oswald_efficiency(20.0, 0.0) == pytest.approx(0.7)


def test_prop_loiter_uses_0866_of_max_ld():
    # Hand calculation (Raymer p. 41): CD0 0.02, K1 0.08 -> (L/D)max 12.5, prop loiter 10.825;
    # 1 h at equivalent sfc 0.8 /h gives exp(-0.8 / 10.825) = 0.92876.
    p = {
        "aero": {"cd0": 0.02, "k1": 0.08, "k2": 0.0},
        "mission": [{"type": "loiter", "name": "l", "endurance": 3600.0, "sfc": 0.8 / 3600.0, "propeller": True}],
        "masses": {"fuel_reserve_factor": 1.0},
    }
    monkey = ph.effective_aero
    ph.effective_aero = lambda _p: _p["aero"]
    try:
        r = ph.fuel_fraction(p, 3000.0)
        assert r["segments"][0]["l_over_d"] == pytest.approx(10.825)
        assert r["end_fraction"] == pytest.approx(0.92876, abs=5e-5)
        p["mission"][0]["propeller"] = False
        assert ph.fuel_fraction(p, 3000.0)["segments"][0]["l_over_d"] == pytest.approx(12.5)
    finally:
        ph.effective_aero = monkey
