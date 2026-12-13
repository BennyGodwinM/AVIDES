"""[aero_cfd]: CFD polar and its geometry response surface (mirrors acd_core::aero_cfd)."""

import numpy as np
import pytest

from acd_mdo import physics, project

SG = {
    "vars": ["aspect_ratio", "sweep", "thickness"],
    "lo": [6.0, 0.0, 0.08],
    "hi": [12.0, 30.0, 0.14],
    # u-space: cd0 = 0.02 + 0.004 u1 + 0.001 u2^2 ; k1 = 0.08 - 0.02 u1 + 0.005 u1 u2
    "cd0_coeffs": [0.02, 0.004, 0, 0, 0, 0.001, 0, 0, 0, 0],
    "k1_coeffs": [0.08, -0.02, 0, 0, 0, 0, 0, 0.005, 0, 0],
}


def test_surrogate_matches_hand_evaluation():
    g = {"aspect_ratio": 9.0, "sweep": 15.0, "thickness": 0.11}  # centre: u = 0
    assert physics.surrogate_polar(SG, g) == pytest.approx((0.02, 0.08))
    g = {"aspect_ratio": 12.0, "sweep": 30.0, "thickness": 0.11}  # u1 = u2 = 1
    cd0, k1 = physics.surrogate_polar(SG, g)
    assert cd0 == pytest.approx(0.02 + 0.004 + 0.001)
    assert k1 == pytest.approx(0.08 - 0.02 + 0.005)


def test_surrogate_is_complex_step_safe():
    g = {"aspect_ratio": 10.0 + 1e-30j, "sweep": 10.0, "thickness": 0.1}
    cd0, k1 = physics.surrogate_polar(SG, g)
    h = 1e-6
    fd = (physics.surrogate_polar(SG, {**g, "aspect_ratio": 10.0 + h})[1] - physics.surrogate_polar(SG, {**g, "aspect_ratio": 10.0 - h})[1]) / (2 * h)
    assert k1.imag / 1e-30 == pytest.approx(fd, rel=1e-6)


def test_loader_rejects_bad_surrogate():
    base = {"cd0": 0.02, "k1": 0.07, "surrogate": dict(SG)}
    assert project.normalise_aero_cfd(base)["surrogate"]["vars"] == SG["vars"]
    with pytest.raises(project.ProjectError):
        project.normalise_aero_cfd({**base, "surrogate": {**SG, "cd0_coeffs": [1.0]}})
    with pytest.raises(project.ProjectError):
        project.normalise_aero_cfd({**base, "surrogate": {**SG, "vars": ["span", "sweep", "thickness"]}})
    with pytest.raises(project.ProjectError):
        project.normalise_aero_cfd({"cd0": 0.02, "k1": -1.0})


def test_surrogate_replaces_geometry_scaling_and_wave_drag(fighter):
    geo = project.normalise_geometry({"aspect_ratio": 12.0, "sweep": 30.0, "thickness": 0.11})
    cfd = project.normalise_aero_cfd({"cd0": 0.02, "k1": 0.07, "surrogate": SG})
    plain = physics.effective_aero({**fighter, "aero_cfd": {**cfd, "surrogate": None}, "geometry": geo})
    q = physics.effective_aero({**fighter, "aero_cfd": cfd, "geometry": geo})
    d = fighter["layout"]
    assert q["cd0"] == pytest.approx(0.025 * d["cd0_factor"] + d["delta_cd0"])
    assert q["k1"] == pytest.approx(0.065 * d["k1_factor"])
    assert q["wave"] is None
    assert plain["wave"] is not None and plain["cd0"] != q["cd0"]
    assert np.isfinite(q["cl_max_clean"])
