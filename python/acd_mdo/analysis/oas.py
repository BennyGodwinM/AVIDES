"""OpenAeroStruct: coupled vortex-lattice aerodynamics and wing-box/tube structure on the sized wing.

Takes the sized design point (wing area, masses) and the planform from ``[tools.inputs]``, builds a
two-point aerostructural model (1 g cruise and a manoeuvre) and, unless ``optimize = false``, optimizes
the twist and the structural thickness for minimum fuel burn (jets) or structural mass, with the lift
equal to the weight at both points and no yield at the manoeuvre. It reports what the sizing engine only
assumes: the induced-drag factor k1 and span efficiency, the cruise L/D, the aeroelastic tip deflection and
a wing mass to compare with ``masses.wing_mass_per_area``.

Options (``[tools.oas]``): ``num_y`` (spanwise panels per half wing, odd, default 15), ``num_x`` (chordwise
nodes, 3), ``material`` (``aluminum`` | ``steel`` | ``titanium`` | ``cfrp`` or ``E``/``G``/``yield_stress``/
``density`` in Pa and kg/m3), ``safety_factor`` (1.5), ``max_load_factor`` (2.5), ``optimize`` (true),
``objective`` (``fuel_burn`` | ``structural_mass``), ``design_twist`` and ``design_thickness`` (true),
``cd0_other`` (drag of everything except the wing skin friction, default 70 % of the sizing CD0),
``wing_weight_ratio`` (2.0: secondary structure on top of the beam), ``ct`` (specific fuel consumption, 1/s),
``min_thickness`` (wingbox minimum gauge, m, 0.002), ``structure`` (``tube`` default | ``wingbox``: a thin-walled box between 10 % and 60 % chord with spar and skin
thickness variables, on an analytic NACA 4-digit-style section of the project's thickness ratio).
"""

from __future__ import annotations

import math

import numpy as np

from .. import physics as ph
from .common import ToolError, cruise_condition, need, number, planform, sized_design, table

MATERIALS = {
    "aluminum": {"E": 70e9, "G": 27e9, "yield_stress": 450e6, "density": 2800.0},
    "steel": {"E": 200e9, "G": 77e9, "yield_stress": 900e6, "density": 7850.0},
    "titanium": {"E": 110e9, "G": 42e9, "yield_stress": 830e6, "density": 4430.0},
    "cfrp": {"E": 70e9, "G": 27e9, "yield_stress": 600e6, "density": 1600.0},
}
KEYS = {
    "num_y",
    "num_x",
    "material",
    "E",
    "G",
    "yield_stress",
    "density",
    "safety_factor",
    "max_load_factor",
    "optimize",
    "objective",
    "design_twist",
    "design_thickness",
    "cd0_other",
    "wing_weight_ratio",
    "ct",
    "max_iter",
    "structure",
    "min_thickness",
}


def options(p: dict) -> dict:
    t = table(p, "oas")
    bad = sorted(set(t) - KEYS)
    if bad:
        raise ToolError(f"unsupported field(s) {bad} in [tools.oas]; allowed: {sorted(KEYS)}")
    mat = str(t.get("material", "aluminum")).lower()
    if mat not in MATERIALS:
        raise ToolError(f"[tools.oas] material must be one of {sorted(MATERIALS)}")
    o = dict(MATERIALS[mat])
    for k in ("E", "G", "yield_stress", "density"):
        o[k] = number("tools.oas", t, k, o[k], 1e3)
    o["material"] = mat
    o["structure"] = str(t.get("structure", "tube")).lower()
    if o["structure"] not in ("tube", "wingbox"):
        raise ToolError("[tools.oas] structure must be 'tube' or 'wingbox'")
    o["num_y"] = int(number("tools.oas", t, "num_y", 15, 5, 41))
    if o["num_y"] % 2 == 0:
        raise ToolError("[tools.oas] num_y must be odd")
    o["num_x"] = int(number("tools.oas", t, "num_x", 3, 2, 9))
    o["safety_factor"] = number("tools.oas", t, "safety_factor", 1.5, 1.0, 5.0)
    o["max_load_factor"] = number("tools.oas", t, "max_load_factor", 2.5, 1.0, 12.0)
    o["wing_weight_ratio"] = number("tools.oas", t, "wing_weight_ratio", 2.0, 1.0, 5.0)
    if o["structure"] == "wingbox" and "wing_weight_ratio" not in t:
        o["wing_weight_ratio"] = 1.25
    o["min_thickness"] = number("tools.oas", t, "min_thickness", 0.002, 1e-4, 0.05)
    o["max_iter"] = int(number("tools.oas", t, "max_iter", 200, 5, 5000))
    for k in ("optimize", "design_twist", "design_thickness"):
        o[k] = bool(t.get(k, True))
    o["objective"] = str(t.get("objective", "fuel_burn" if not ph.is_propeller(p["propulsion"]) else "structural_mass"))
    if o["objective"] not in ("fuel_burn", "structural_mass"):
        raise ToolError("[tools.oas] objective must be 'fuel_burn' or 'structural_mass'")
    o["cd0_other"] = None if "cd0_other" not in t else number("tools.oas", t, "cd0_other", 0.0, 0.0, 1.0)
    o["ct"] = None if "ct" not in t else number("tools.oas", t, "ct", 0.0, 1e-7, 1e-2)
    return o


def _mesh(pf: dict, num_x: int, num_y: int) -> np.ndarray:
    """Half-wing lattice with the planform's taper and leading-edge sweep (y negative to positive like OAS)."""
    mesh_mod = need("openaerostruct.meshing.mesh_generator", "openaerostruct")
    mesh = mesh_mod.generate_mesh({"num_y": num_y, "num_x": num_x, "wing_type": "rect", "symmetry": True, "span": pf["span"], "root_chord": pf["root_chord"]})
    y = mesh[0, :, 1]
    eta = np.abs(y) / (pf["span"] / 2.0)
    chord = pf["root_chord"] * (1.0 - (1.0 - pf["taper"]) * eta)
    x_le = np.abs(y) * math.tan(math.radians(pf["sweep_le_deg"]))
    for i in range(num_x):
        mesh[i, :, 0] = x_le + chord * i / (num_x - 1)
    return mesh


def _naca_box(t_over_c: float, n: int = 31) -> dict:
    """Upper/lower surface of a symmetric NACA 4-digit-style section between 10 % and 60 % chord (unit chord)."""
    x = np.linspace(0.1, 0.6, n)
    yt = 5.0 * t_over_c * (0.2969 * np.sqrt(x) - 0.1260 * x - 0.3516 * x**2 + 0.2843 * x**3 - 0.1015 * x**4)
    c = np.complex128
    return {"data_x_upper": x.astype(c), "data_x_lower": x.astype(c), "data_y_upper": yt.astype(c), "data_y_lower": (-yt).astype(c)}


def build(p: dict, design: dict, o: dict):
    om = need("openmdao.api", "openmdao")
    geom = need("openaerostruct.integration.aerostruct_groups", "openaerostruct")
    pf = planform(p, design)
    cond = cruise_condition(p, design)
    seg = next(s for s in p["mission"] if s["type"] == "cruise")
    sized_wing = float(design["wing"])
    w_cruise = float(design["w0"]) - 0.5 * float(design["fuel"])
    w_max = float(design["w0"])
    cd0 = float(p["aero"]["cd0"])
    cd0_other = o["cd0_other"] if o["cd0_other"] is not None else 0.7 * cd0
    ct = o["ct"] if o["ct"] is not None else float(seg.get("sfc") or 0.0)
    if ct <= 0:
        raise ToolError("the cruise segment has no sfc; set [tools.oas] ct (specific fuel consumption, 1/s)")
    mesh = _mesh(pf, o["num_x"], o["num_y"])
    wingbox = o["structure"] == "wingbox"
    surf = {
        "name": "wing",
        "symmetry": True,
        "S_ref_type": "projected",
        "mesh": mesh,
        "fem_model_type": "wingbox" if wingbox else "tube",
        "twist_cp": np.zeros(3),
        "CL0": 0.0,
        "CD0": cd0_other,
        "k_lam": 0.05,
        "t_over_c_cp": np.array([pf["thickness_ratio"]]),
        "c_max_t": 0.38,
        "with_viscous": True,
        "with_wave": cond["mach"] > 0.7,
        "E": o["E"],
        "G": o["G"],
        "yield": o["yield_stress"] / o["safety_factor"],
        "mrho": o["density"],
        "fem_origin": 0.35,
        "wing_weight_ratio": o["wing_weight_ratio"],
        "struct_weight_relief": True,
        "distributed_fuel_weight": False,
        "exact_failure_constraint": False,
    }
    if wingbox:
        surf.update(_naca_box(pf["thickness_ratio"]))
        surf.update(
            {
                "spar_thickness_cp": np.full(3, 0.01),
                "skin_thickness_cp": np.full(3, 0.01),
                "original_wingbox_airfoil_t_over_c": pf["thickness_ratio"],
                "strength_factor_for_upper_skin": 1.0,
                "fem_origin": 0.35,
            }
        )
    else:
        surf["thickness_cp"] = np.array([0.03, 0.03, 0.03])
    prob = om.Problem(reports=False)
    iv = om.IndepVarComp()
    iv.add_output("Mach_number", val=cond["mach"])
    iv.add_output("v", val=cond["speed"], units="m/s")
    iv.add_output("re", val=cond["re_per_m"], units="1/m")
    iv.add_output("rho", val=cond["rho"], units="kg/m**3")
    iv.add_output("speed_of_sound", val=cond["speed_of_sound"], units="m/s")
    iv.add_output("CT", val=ct, units="1/s")
    iv.add_output("R", val=float(seg["range"]), units="m")
    iv.add_output("empty_cg", val=np.zeros(3), units="m")
    iv.add_output("W0_0", val=w_cruise - sized_wing, units="kg")
    iv.add_output("W0_1", val=w_max - sized_wing, units="kg")
    iv.add_output("alpha_0", val=2.0, units="deg")
    iv.add_output("alpha_1", val=5.0, units="deg")
    iv.add_output("load_factor_0", val=1.0)
    iv.add_output("load_factor_1", val=o["max_load_factor"])
    prob.model.add_subsystem("flight", iv, promotes=["*"])
    prob.model.add_subsystem("wing", geom.AerostructGeometry(surface=surf))
    for i in range(2):
        pt = f"AS_point_{i}"
        prob.model.add_subsystem(pt, geom.AerostructPoint(surfaces=[surf]))
        for src, dst in [
            ("v", "v"),
            ("Mach_number", "Mach_number"),
            ("re", "re"),
            ("rho", "rho"),
            ("CT", "CT"),
            ("R", "R"),
            ("speed_of_sound", "speed_of_sound"),
            ("empty_cg", "empty_cg"),
            (f"W0_{i}", "W0"),
            (f"alpha_{i}", "alpha"),
            (f"load_factor_{i}", "load_factor"),
        ]:
            prob.model.connect(src, f"{pt}.{dst}")
        c = f"{pt}.coupled.wing"
        prob.model.connect("wing.local_stiff_transformed", f"{c}.local_stiff_transformed")
        prob.model.connect("wing.nodes", f"{c}.nodes")
        prob.model.connect("wing.mesh", f"{c}.mesh")
        prob.model.connect("wing.nodes", f"{pt}.wing_perf.nodes")
        if wingbox:
            prob.model.connect("wing.element_mass", f"{c}.element_mass")
            for v in ("Qz", "J", "A_enc", "htop", "hbottom", "hfront", "hrear"):
                prob.model.connect(f"wing.{v}", f"{pt}.wing_perf.{v}")
            prob.model.connect("wing.spar_thickness", f"{pt}.wing_perf.spar_thickness")
        else:
            prob.model.connect("wing.radius", f"{pt}.wing_perf.radius")
            prob.model.connect("wing.thickness", f"{pt}.wing_perf.thickness")
        prob.model.connect("wing.t_over_c", f"{pt}.wing_perf.t_over_c")
        prob.model.connect("wing.cg_location", f"{pt}.total_perf.wing_cg_location")
        prob.model.connect("wing.structural_mass", f"{pt}.total_perf.wing_structural_mass")
        prob.model.add_constraint(f"{pt}.L_equals_W", equals=0.0)
        prob.model.add_design_var(f"alpha_{i}", lower=-10.0, upper=15.0)
    prob.model.add_constraint("AS_point_1.wing_perf.failure", upper=0.0)
    if not wingbox:
        prob.model.add_constraint("AS_point_0.wing_perf.thickness_intersects", upper=0.0)
    if o["optimize"]:
        if o["design_twist"]:
            prob.model.add_design_var("wing.twist_cp", lower=-15.0, upper=15.0)
        if o["design_thickness"]:
            if wingbox:
                prob.model.add_design_var("wing.spar_thickness_cp", lower=o["min_thickness"], upper=0.1, scaler=1e2)
                prob.model.add_design_var("wing.skin_thickness_cp", lower=o["min_thickness"], upper=0.1, scaler=1e2)
            else:
                prob.model.add_design_var("wing.thickness_cp", lower=0.003, upper=0.1, scaler=1e2)
        obj = "AS_point_0.fuelburn" if o["objective"] == "fuel_burn" else "wing.structural_mass"
        prob.model.add_objective(obj, scaler=1e-3 if o["objective"] == "structural_mass" else 1e-4)
    else:
        prob.model.add_objective("AS_point_0.CD", scaler=1e2)
    prob.driver = om.ScipyOptimizeDriver(optimizer="SLSQP", tol=1e-8, maxiter=o["max_iter"], disp=False)
    prob.setup()
    return prob, pf, cond, {"cd0_other": cd0_other, "ct": ct, "w_cruise": w_cruise, "w_max": w_max, "sized_wing": sized_wing}


def _g(prob, name):
    return np.atleast_1d(np.real(prob.get_val(name)))


def run(p: dict, design: dict | None = None) -> dict:
    o = options(p)
    design = sized_design(p, design)
    prob, pf, cond, aux = build(p, design, o)
    prob.run_driver()
    cl, cd = float(_g(prob, "AS_point_0.CL")[0]), float(_g(prob, "AS_point_0.CD")[0])
    cd_ind = float(_g(prob, "AS_point_0.wing_perf.CDi")[0])
    cd_wave = float(_g(prob, "AS_point_0.wing_perf.CDw")[0])
    cd_visc = float(_g(prob, "AS_point_0.wing_perf.CDv")[0]) + aux["cd0_other"]
    e = cl * cl / (math.pi * pf["aspect_ratio"] * cd_ind) if cd_ind > 1e-8 else None
    k1 = 1.0 / (math.pi * pf["aspect_ratio"] * e) if e else None
    mesh0 = _g(prob, "wing.mesh")
    defl = _g(prob, "AS_point_0.coupled.wing.def_mesh").reshape(mesh0.shape)
    tip_cruise = float(np.max(np.abs(defl[..., 2] - mesh0.reshape(defl.shape)[..., 2])))
    defl1 = _g(prob, "AS_point_1.coupled.wing.def_mesh").reshape(mesh0.shape)
    tip_man = float(np.max(np.abs(defl1[..., 2] - mesh0.reshape(defl.shape)[..., 2])))
    mass = float(_g(prob, "wing.structural_mass")[0])
    wing_total = mass  # OAS: beam mass * wing_weight_ratio (secondary structure) for the whole wing
    fail = float(_g(prob, "AS_point_1.wing_perf.failure")[0])
    res = {
        "tool": "oas",
        "package": {"openaerostruct": _version("openaerostruct")},
        "options": {
            k: o[k] for k in ("material", "num_y", "num_x", "safety_factor", "max_load_factor", "optimize", "objective", "wing_weight_ratio", "structure")
        },
        "planform": pf,
        "condition": cond,
        "masses": {"cruise_kg": aux["w_cruise"], "manoeuvre_kg": aux["w_max"], "sized_wing_kg": aux["sized_wing"]},
        "cruise": {
            "alpha_deg": float(_g(prob, "alpha_0")[0]),
            "CL": cl,
            "CD": cd,
            "L_over_D": cl / cd,
            "CD_induced": cd_ind,
            "CD_viscous": cd_visc,
            "CD_wave": cd_wave,
            "span_efficiency": e,
            "k1": k1,
            "fuel_burn_kg": float(_g(prob, "AS_point_0.fuelburn")[0]),
            "max_deflection_m": tip_cruise,
        },
        "manoeuvre": {
            "load_factor": o["max_load_factor"],
            "alpha_deg": float(_g(prob, "alpha_1")[0]),
            "CL": float(_g(prob, "AS_point_1.CL")[0]),
            "failure": fail,
            "yield_margin": -fail,
            "max_deflection_m": tip_man,
        },
        "wing": {
            "structural_mass_kg": wing_total,
            "sized_mass_kg": aux["sized_wing"],
            "ratio_to_sized": wing_total / aux["sized_wing"] if aux["sized_wing"] else None,
            "mass_per_area": wing_total / pf["wing_area"],
            "structure": o["structure"],
            "twist_cp_deg": [float(x) for x in _g(prob, "wing.twist_cp")],
        },
        "suggest": {"aero.k1": k1, "masses.wing_mass_per_area": wing_total / pf["wing_area"]},
        "converged": bool(abs(float(_g(prob, "AS_point_0.L_equals_W")[0])) < 1e-4 and fail <= 1e-4),
    }
    if o["structure"] == "wingbox":
        res["wing"]["spar_thickness_cp_m"] = [float(x) for x in _g(prob, "wing.spar_thickness_cp")]
        res["wing"]["skin_thickness_cp_m"] = [float(x) for x in _g(prob, "wing.skin_thickness_cp")]
        res["wing"]["spar_thickness_m"] = [float(x) for x in _g(prob, "wing.spar_thickness").ravel()]
        res["wing"]["skin_thickness_m"] = [float(x) for x in _g(prob, "wing.skin_thickness").ravel()]
    else:
        res["wing"]["thickness_cp_m"] = [float(x) for x in _g(prob, "wing.thickness_cp")]
    return res


def _version(mod: str) -> str:
    import importlib.metadata as md

    try:
        return md.version(mod)
    except md.PackageNotFoundError:
        return "unknown"


def summary(r: dict) -> str:
    c, m, w, pf = r["cruise"], r["manoeuvre"], r["wing"], r["planform"]
    lines = [
        f"OpenAeroStruct {r['package']['openaerostruct']}: {r['options']['material']} {'wing-box' if r['options']['structure'] == 'wingbox' else 'tube-beam'} wing, {r['options']['num_y']} spanwise panels",
        f"  planform   S {pf['wing_area']:.2f} m2, AR {pf['aspect_ratio']:.2f}, taper {pf['taper']:.2f}, LE sweep {pf['sweep_le_deg']:.1f} deg, span {pf['span']:.2f} m",
        f"  cruise     M {r['condition']['mach']:.2f} at {r['condition']['altitude']:.0f} m, CL {c['CL']:.3f}, CD {c['CD']:.4f}, L/D {c['L_over_D']:.2f}, alpha {c['alpha_deg']:.2f} deg",
        f"  induced    e {c['span_efficiency']:.3f}, k1 {c['k1']:.4f} (sizing polar k1 is an input; compare)",
        f"  manoeuvre  n {m['load_factor']:.1f}, yield margin {m['yield_margin']:.3g}, max deflection {m['max_deflection_m']:.3f} m",
        f"  wing mass  {w['structural_mass_kg']:.1f} kg ({w['mass_per_area']:.1f} kg/m2); sizing used {w['sized_mass_kg']:.1f} kg",
        "  converged  " + ("yes" if r["converged"] else "NO (treat the numbers with care)"),
    ]
    return "\n".join(lines)
