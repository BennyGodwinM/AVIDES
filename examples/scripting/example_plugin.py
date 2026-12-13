"""Example acd plugin: one of each extension point. Load it with

    acd mdo examples/scripting/fighter_plugin.toml --plugin examples/scripting/example_plugin.py

or drop it into a plugins folder (ACD_PLUGIN_DIR, %APPDATA%/acd/plugins). Values may be complex numbers
(complex-step derivatives), so use numpy functions and plain operators, not abs/max/min/if on values.
"""

import numpy as np

from acd_mdo.plugins import aero_model, constraint_kind, mission_segment, weight_model


@aero_model("riblet_drag", params={"cd0_reduction": 0.03}, description="Riblet film: cuts parasite drag by a fraction")
def riblet_drag(aero, project, params):
    return {"cd0": aero["cd0"] * (1.0 - params["cd0_reduction"])}


@weight_model("composite_airframe", params={"a": 0.55, "c": -0.06}, description="Raymer-shaped We/W0 = a * W0^c")
def composite_airframe(w0, project, params):
    return params["a"] * w0 ** params["c"]


@constraint_kind("supercruise", params={"mach": 1.2, "altitude": 11000.0}, description="Dry (non-afterburning) supersonic cruise, T/W")
def supercruise(constraint, aero, propulsion, ws, params):
    # Required T/W = q * CD / (beta * W/S) with the polar's induced term; thrust lapse is not modelled here.
    rho = 1.225 * np.exp(-params["altitude"] / 8500.0)
    v = params["mach"] * 295.0
    q = 0.5 * rho * v * v
    beta = constraint["beta"]
    cl = beta * ws / q
    cd = aero["cd0"] + aero["k1"] * cl * cl
    return q * cd / (beta * ws) * beta


@mission_segment("combat_allowance", params={"fraction": 0.96}, description="A fixed combat fuel allowance")
def combat_allowance(segment, aero, ws, beta, project, params):
    return params["fraction"]
