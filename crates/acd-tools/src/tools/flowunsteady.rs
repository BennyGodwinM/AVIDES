//! FLOWUnsteady: rotor-on-wing interaction for tiltrotors and eVTOL (issue 204). TEMPLATE ONLY.
//!
//! FLOWUnsteady (<https://github.com/byuflowlab/FLOWUnsteady>, BYU FlowLab, E. J. Alvarez) is a
//! Julia package: an unsteady vortex-lattice wing and blade-element rotor model coupled to a
//! vortex-particle wake (FLOWVPM, FLOWVLM). Read from the public repository, commit 66d9866
//! (master, 2026-09-22):
//!
//! * Licence: `LICENSE` is the MIT License, "Copyright (c) 2017 BYU FLOW Lab"; every example
//!   header says `License : MIT`. MIT is permissive, so AVIDES may write input for it. It is still
//!   run as a separate program (`julia script.jl`); nothing is linked or bundled.
//! * Version: `Project.toml` says `version = "3.4.0"`, `julia = "1.6"`, FLOWVPM `4.0`.
//! * Registry: the package is NOT in the Julia General registry (its UUID
//!   `b491798d-ac6e-455f-a27c-49c10bb0a666` is absent from `Registry.toml`). The installation page
//!   (`docs/src/installation/general.md`) installs it, and its dependencies AirfoilPrep, FLOWVLM,
//!   FLOWNoise, BPM and FLOWVPM, with `Pkg.add(Pkg.PackageSpec(; url=...))` from
//!   `github.com/byuflowlab`. It also needs PyPlot (a Python with matplotlib).
//!
//! What was confirmed: the call sequence below is copied from `examples/blownwing/blownwing.jl`
//! (a swept wing with two propellers blowing on it, the same rotor-on-wing case): `import
//! FLOWUnsteady as uns`, `vlm.simpleWing`, `uns.generate_rotor`, `vlm.setcoordsystem`,
//! `vlm.WingSystem`/`vlm.addwing`, `uns.UVLMVehicle(system; vlm_system, rotor_systems,
//! wake_system)`, `uns.KinematicManeuver`, `uns.Simulation`, `uns.generate_calc_aerodynamicforce`,
//! `uns.generate_monitor_wing`, `uns.generate_monitor_rotors`, `uns.concatenate` and
//! `uns.run_simulation` with the keywords listed there. Tilting between hover and cruise is a
//! separate feature (`examples/vahana`, a `KinematicManeuver` with tilting-system angles) that
//! this skeleton does not write.
//!
//! What is NOT confirmed: the numerical settings are the blownwing example's mid-low fidelity
//! values, not a converged choice for your aircraft. The rotor blade geometry file, collective
//! pitch and the wing airfoil polar are unknown to AVIDES and are `__FILL__`; so is the rotor
//! speed when the project gives none. Nothing was run in this build (no Julia), so the script has
//! never been executed. Verification level: TemplateOnly, so `acd tools run flowunsteady` is
//! refused until you have replaced every marker.
//!
//! Geometry, from the AVIDES airframe laid out for the OML tab with `[oml.rotorcraft]` data
//! (built by `acd_oml::export::flowunsteady`): wing span, tip and root chord, leading-edge sweep,
//! dihedral, incidence and twist; per rotor radius, blade count, rotor speed (hover tip speed of
//! the rotorcraft group divided by the radius), and the hub position as the example's
//! `spanpos` (2 y / b), `xpos` (x / c_tip from the leading edge) and `zpos`; flight speed and
//! altitude (ISA) of the project.

use crate::error::ToolError;
use crate::result::ToolResult;
use crate::settings::ToolConfig;
use crate::tool::{Deck, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolId};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::path::Path;

pub struct Flowunsteady;
pub const DECK: &str = "flowunsteady_case.jl";

/// The wing and wing-mounted rotors as the FLOWUnsteady skeleton needs them. Built by
/// `acd_oml::export::flowunsteady`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FlowuCase {
    pub wing_span_m: f64,
    pub wing_area_m2: f64,
    pub root_chord_m: f64,
    pub tip_chord_m: f64,
    /// Leading-edge sweep (deg, aft positive) and dihedral (deg, up positive).
    pub sweep_le_deg: f64,
    pub dihedral_deg: f64,
    pub incidence_deg: f64,
    pub twist_root_deg: f64,
    pub twist_tip_deg: f64,
    pub rotors: Vec<FlowuRotor>,
    /// Write a hover-to-cruise transition (rotors tilted from vertical to forward while the
    /// vehicle accelerates from rest) instead of steady forward flight.
    #[serde(default)]
    pub transition: bool,
    /// Things the user should know (rotors left out, assumptions).
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FlowuRotor {
    pub name: String,
    pub radius_m: f64,
    pub blades: u32,
    /// Lateral hub position as 2 y / b (negative left, positive right).
    pub spanpos: f64,
    /// Hub x relative to the local leading edge in tip chords (negative: ahead of the wing).
    pub xpos: f64,
    /// Hub z relative to the local leading edge in tip chords (positive up).
    pub zpos: f64,
    /// Rotor speed (rpm) from the group's hover tip speed; `None` when the project has none.
    pub rpm: Option<f64>,
    pub tip_speed_ms: Option<f64>,
}

impl Tool for Flowunsteady {
    fn id(&self) -> ToolId {
        ToolId::Flowunsteady
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["julia", "julia.exe"]
    }
    /// One short `julia -e`: the Julia version, and whether `FLOWUnsteady` can be found in the
    /// active environment (`Base.find_package` does not load it, so it is fast; the version is read
    /// from the package's `Project.toml`). That the package really loads (`using FLOWUnsteady`
    /// precompiles for minutes the first time) is checked by the first line of the script.
    fn version_args(&self) -> Option<&'static [&'static str]> {
        Some(&[
            "--startup-file=no",
            "-e",
            "print(\"Julia \", VERSION); p = Base.find_package(\"FLOWUnsteady\"); if p === nothing; print(\", FLOWUnsteady not installed\"); else; m = try match(r\"(?m)^version\\s*=\\s*\\\"([^\\\"]+)\\\"\", read(joinpath(dirname(dirname(p)), \"Project.toml\"), String)) catch; nothing end; print(\", FLOWUnsteady \", m === nothing ? \"found\" : m.captures[1]); end",
        ])
    }
    fn verification(&self) -> Verification {
        Verification::TemplateOnly
    }

    fn build_deck(&self, m: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let deck = super::primary_input(m, cfg, || skeleton(m).unwrap_or_default())?;
        if deck.is_empty() {
            return Err(ToolError::Model(
                "the FLOWUnsteady skeleton needs the wing and its rotors (use `acd tools run flowunsteady project.toml` with an [oml.rotorcraft] table, which lays out the airframe like `acd oml`, or attach them with AircraftModel::flowunsteady)".into(),
            ));
        }
        Ok(Deck {
            files: vec![(DECK.into(), deck)],
            steps: vec![Step {
                label: "julia".into(),
                program: Program::Main,
                args: vec!["--startup-file=no".into(), DECK.into()],
                stdin: None,
            }],
        })
    }

    fn parse_results(
        &self,
        dir: &Path,
        _log: &[String],
        _m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        // No result is read: the run is refused while the template is incomplete, and what a
        // completed script writes (VTK/XMF files, monitor plots) is for the user to open.
        let mut r = ToolResult::new(ToolId::Flowunsteady);
        for ext in [".vtk", ".xmf", ".png", ".csv"] {
            r.artifacts.extend(super::find_ext(dir, ext));
        }
        r.notes.push(
            "FLOWUnsteady writes VTK and XMF files for ParaView and monitor plots; no number is read back".into(),
        );
        Ok(r)
    }
}

/// ISA temperature (K) up to 20 km.
fn isa_temperature(h: f64) -> f64 {
    let h = h.clamp(0.0, 20_000.0);
    if h <= 11_000.0 {
        288.15 - 0.0065 * h
    } else {
        216.65
    }
}

fn skeleton(m: &AircraftModel) -> Option<String> {
    let c = m.flowunsteady.as_ref()?;
    let fill = super::fill();
    let t = isa_temperature(m.altitude_m);
    let mu = 1.458e-6 * t.powf(1.5) / (t + 110.4); // Sutherland
    let a = (1.4_f64 * 287.053 * t).sqrt();
    let r0 = c.rotors.first()?;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "#=##############################################################################"
    );
    let _ = writeln!(
        s,
        "# {} - FLOWUnsteady rotor-on-wing skeleton generated by acd-tools",
        m.name
    );
    let _ = writeln!(
        s,
        "# TEMPLATE ONLY: never run. The call sequence follows examples/blownwing/blownwing.jl of"
    );
    let _ = writeln!(
        s,
        "# FLOWUnsteady 3.4.0 (MIT). Numerical settings are that example's mid-low fidelity values,"
    );
    let _ = writeln!(
        s,
        "# not a converged choice for this aircraft. Replace every {fill} before running."
    );
    let _ = writeln!(
        s,
        "# Install: FLOWUnsteady is not in the Julia General registry; see its docs, installation,"
    );
    let _ = writeln!(
        s,
        "# 'Add FLOWUnsteady' (Pkg.add with PackageSpec urls from github.com/byuflowlab)."
    );
    let _ = writeln!(
        s,
        "# Tilting between hover and cruise is not written here: see examples/vahana."
    );
    let _ = writeln!(
        s,
        "=###############################################################################"
    );
    let _ = writeln!(s);
    let _ = writeln!(s, "import FLOWUnsteady as uns");
    let _ = writeln!(s, "import FLOWVLM as vlm");
    let _ = writeln!(s, "import FLOWVPM as vpm");
    let _ = writeln!(s);
    let _ = writeln!(s, "run_name        = \"acd-flowunsteady\"");
    let _ = writeln!(s, "save_path       = run_name");
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "# ----------------- GEOMETRY FROM AVIDES ----------------------"
    );
    let _ = writeln!(
        s,
        "# Wing (AVIDES: span {:.4} m, area {:.4} m2; root chord {:.4} m)",
        c.wing_span_m, c.wing_area_m2, c.root_chord_m
    );
    let _ = writeln!(s, "b               = {:.6}   # (m) span", c.wing_span_m);
    let _ = writeln!(
        s,
        "c_tip           = {:.6}   # (m) tip chord",
        c.tip_chord_m
    );
    let _ = writeln!(
        s,
        "ar              = b/c_tip # simpleWing aspect ratio is b/c_tip (comment in blownwing.jl)"
    );
    let _ = writeln!(
        s,
        "tr              = {:.6}   # taper ratio c_tip/c_root",
        c.tip_chord_m / c.root_chord_m
    );
    let _ = writeln!(s, "twist_root      = {:.4}   # (deg)", c.twist_root_deg);
    let _ = writeln!(s, "twist_tip       = {:.4}   # (deg)", c.twist_tip_deg);
    let _ = writeln!(
        s,
        "lambda          = {:.4}   # (deg) leading-edge sweep",
        c.sweep_le_deg
    );
    let _ = writeln!(
        s,
        "gamma           = {:.4}   # (deg) dihedral",
        c.dihedral_deg
    );
    let _ = writeln!(
        s,
        "AOAwing         = {:.4}   # (deg) wing incidence",
        c.incidence_deg
    );
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "# Rotors mounted on the wing (all share one radius and blade count, as in the example)"
    );
    let _ = writeln!(
        s,
        "R               = {:.6}   # (m) rotor radius",
        r0.radius_m
    );
    let _ = writeln!(
        s,
        "Rhub            = 0.075*R # (m) hub radius: example value, AVIDES has none"
    );
    let _ = writeln!(s, "B               = {}        # blades", r0.blades);
    let _ = writeln!(
        s,
        "blade_file      = \"{fill}\"   # blade geometry CSV in the FLOWUnsteady rotor database format"
    );
    let _ = writeln!(s, "data_path       = uns.def_data_path");
    let _ = writeln!(s, "pitch           = \"{fill}\"   # (deg) collective pitch");
    let _ = writeln!(
        s,
        "xfoil           = true    # run XFOIL for the blade polars (example value)"
    );
    let _ = writeln!(s, "ncrit           = 9");
    let list =
        |f: &dyn Fn(&FlowuRotor) -> String| c.rotors.iter().map(f).collect::<Vec<_>>().join(", ");
    let _ = writeln!(
        s,
        "spanpos         = [{}]   # 2y/b of each rotor",
        list(&|r| format!("{:.5}", r.spanpos))
    );
    let _ = writeln!(
        s,
        "xpos            = [{}]   # x/c_tip from the leading edge",
        list(&|r| format!("{:.5}", r.xpos))
    );
    let _ = writeln!(
        s,
        "zpos            = [{}]   # z/c_tip from the leading edge",
        list(&|r| format!("{:.5}", r.zpos))
    );
    let cws = c
        .rotors
        .iter()
        .map(|r| if r.spanpos < 0.0 { "false" } else { "true" })
        .collect::<Vec<_>>()
        .join(", ");
    let _ = writeln!(
        s,
        "CWs             = [{cws}]   # clockwise: PLACEHOLDER (left false, right true as in the example); set from your drive"
    );
    if c.transition {
        let _ = writeln!(s, "nrotors         = length(spanpos)");
    } else {
        let _ = writeln!(
            s,
            "add_wing        = true    # false: the first rotor alone, no wing (isolated-rotor reference run)"
        );
        let _ = writeln!(s, "nrotors         = add_wing ? length(spanpos) : 1");
    }
    let _ = writeln!(
        s,
        "@assert length(spanpos)==length(xpos)==length(zpos)==length(CWs)"
    );
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "# ----------------- FLIGHT CONDITION FROM AVIDES ----------------------"
    );
    let _ = writeln!(s, "magVvehicle     = {:.4}   # (m/s) speed", m.speed_ms);
    let _ = writeln!(
        s,
        "rho             = {:.5}  # (kg/m^3) ISA density at {:.0} m",
        m.air_density, m.altitude_m
    );
    let _ = writeln!(
        s,
        "mu              = {mu:.5e}  # (kg/ms) Sutherland viscosity at ISA {t:.2} K"
    );
    let _ = writeln!(s, "speedofsound    = {a:.3}  # (m/s) ISA");
    let _ = writeln!(s, "magVinf         = 1e-8");
    if c.transition {
        // the vehicle is held in place and the wind ramps up (see the maneuver); the Vinf(t) is
        // defined with the maneuver below because it needs ttot
        let _ = writeln!(s, "# Vinf(X, t) is defined in the maneuver section");
    } else {
        let _ = writeln!(
            s,
            "Vinf(X, t)      = t==0 ? magVvehicle*[1,0,0] : magVinf*[1,0,0]"
        );
    }
    match r0.rpm {
        Some(rpm) => {
            let _ = writeln!(
                s,
                "RPM             = {rpm:.2}   # from the rotorcraft group hover tip speed {:.1} m/s over R; set the cruise rpm of your design",
                r0.tip_speed_ms.unwrap_or(0.0)
            );
        }
        None => {
            let _ = writeln!(s, "RPM             = \"{fill}\"   # rotor speed");
        }
    }
    let _ = writeln!(s, "J               = magVvehicle/(RPM/60*2*R)");
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "# ----------------- SOLVER SETTINGS (blownwing.jl, mid-low fidelity) ----------"
    );
    let _ = writeln!(s, "n_wing = 50; r_wing = 2.0; n_rotor = 15; r_rotor = 1/10");
    if c.transition {
        let _ = writeln!(
            s,
            "t_transition = 10.0   # (s) duration of the transition: replace with your schedule"
        );
        let _ = writeln!(
            s,
            "nrevs = ceil(Int, t_transition*RPM/60); nsteps_per_rev = 36; p_per_step = 4"
        );
    } else {
        let _ = writeln!(s, "nrevs = 15; nsteps_per_rev = 36; p_per_step = 4");
    }
    let _ = writeln!(s, "nsteps          = nrevs*nsteps_per_rev");
    let _ = writeln!(s, "ttot            = nsteps/nsteps_per_rev / (RPM/60)");
    let _ = writeln!(s, "vpm_integration = vpm.rungekutta3");
    let _ = writeln!(s, "vpm_viscous     = vpm.Inviscid()");
    let _ = writeln!(s, "vpm_SFS         = vpm.SFS_none");
    let _ = writeln!(s, "vlm_rlx         = 0.5");
    let _ = writeln!(s, "hubtiploss_correction = vlm.hubtiploss_nocorrection");
    let _ = writeln!(s, "sigma_vlm_surf  = b/100");
    let _ = writeln!(s, "sigma_rotor_surf= R/50");
    let _ = writeln!(s, "lambda_vpm      = 2.125");
    let _ = writeln!(
        s,
        "sigma_vpm_overwrite = lambda_vpm * 2*pi*R/(nsteps_per_rev*p_per_step)"
    );
    let _ = writeln!(s, "sigmafactor_vpmonvlm = 1");
    let _ = writeln!(
        s,
        "max_particles   = nrotors*((2*n_rotor+1)*B)*nsteps*p_per_step + 1"
    );
    let _ = writeln!(
        s,
        "max_particles  += {}(nsteps+1)*(2*n_wing*(p_per_step+1) + p_per_step)",
        if c.transition { "" } else { "add_wing*" }
    );
    let _ = writeln!(s);
    let _ = writeln!(s, "# ----------------- 1) VEHICLE ----------------------");
    let _ = writeln!(
        s,
        "wing = vlm.simpleWing(b, ar, tr, twist_root, lambda, gamma; twist_tip=twist_tip, n=n_wing, r=r_wing)"
    );
    let _ = writeln!(
        s,
        "vlm.setcoordsystem(wing, [0.0, 0.0, 0.0], uns.gt.rotation_matrix2(0, -AOAwing, 0))"
    );
    let _ = writeln!(s, "rotors = vlm.Rotor[]");
    if c.transition {
        let _ = writeln!(s, "tilts = vlm.WingSystem[]");
        let _ = writeln!(
            s,
            "tilt_hover_deg = 90.0   # (deg) rotor axis vertical in hover, 0 forward in cruise"
        );
        let _ = writeln!(
            s,
            "tilt_hover_sign = -1    # sign of the pivot rotation that points the rotor up (FLOWVLM axes are rows: the vahana example uses -90)"
        );
    }
    let _ = writeln!(s, "for ri in 1:nrotors");
    let _ = writeln!(
        s,
        "    rotor = uns.generate_rotor(R, Rhub, B, blade_file; pitch=pitch, n=n_rotor, CW=CWs[ri],"
    );
    let _ = writeln!(
        s,
        "                               blade_r=r_rotor, altReD=[RPM, J, mu/rho], xfoil=xfoil,"
    );
    let _ = writeln!(
        s,
        "                               ncrit=ncrit, data_path=data_path, verbose=true,"
    );
    let _ = writeln!(
        s,
        "                               verbose_xfoil=false, plot_disc=false)"
    );
    if !c.transition {
        let _ = writeln!(s, "    if !add_wing");
        let _ = writeln!(
            s,
            "        vlm.setcoordsystem(rotor, [0.0, 0.0, 0.0], uns.gt.rotation_matrix2(0, 0, 180))"
        );
        let _ = writeln!(s, "        push!(rotors, rotor)");
        let _ = writeln!(s, "        break");
        let _ = writeln!(s, "    end");
    }
    let _ = writeln!(s, "    y = spanpos[ri]*b/2");
    let _ = writeln!(s, "    x = abs(y)*tand(lambda) + xpos[ri]*c_tip");
    let _ = writeln!(s, "    z = abs(y)*tand(gamma) + zpos[ri]*c_tip");
    // hub position in the pitched wing frame: the same rotation the wing gets. (blownwing.jl moves
    // the hub along the chord line by the length of (x, z), which is right only for zpos near 0.)
    let _ = writeln!(
        s,
        "    hub = uns.gt.rotation_matrix2(0, -AOAwing, 0)*[x, y, z]"
    );
    if c.transition {
        // each rotor sits in its own tilting system whose origin is the hub, so it pivots about
        // the hub (examples/vahana: a tilting system holds the rotor, its angle is a maneuver input)
        let _ = writeln!(
            s,
            "    vlm.setcoordsystem(rotor, [0.0, 0.0, 0.0], uns.gt.rotation_matrix2(0, 0, 180))"
        );
        let _ = writeln!(s, "    tilt = vlm.WingSystem()");
        let _ = writeln!(s, "    vlm.addwing(tilt, \"Rotor\", rotor)");
        let _ = writeln!(
            s,
            "    vlm.setcoordsystem(tilt, hub, uns.gt.rotation_matrix(0, tilt_hover_sign*tilt_hover_deg, 0))"
        );
        let _ = writeln!(s, "    push!(tilts, tilt)");
    } else {
        let _ = writeln!(
            s,
            "    vlm.setcoordsystem(rotor, hub, uns.gt.rotation_matrix2(0, 0, 180))"
        );
    }
    let _ = writeln!(s, "    push!(rotors, rotor)");
    let _ = writeln!(s, "end");
    let _ = writeln!(s);
    let _ = writeln!(s, "system = vlm.WingSystem()");
    let guard = if c.transition { "" } else { "add_wing && " };
    let _ = writeln!(s, "{guard}vlm.addwing(system, \"Wing\", wing)");
    if c.transition {
        let _ = writeln!(
            s,
            "for (ri, tilt) in enumerate(tilts); vlm.addwing(system, \"Tilt$(ri)\", tilt); end"
        );
    } else {
        let _ = writeln!(
            s,
            "for (ri, rotor) in enumerate(rotors); vlm.addwing(system, \"Rotor$(ri)\", rotor); end"
        );
    }
    let _ = writeln!(s, "vlm_system = vlm.WingSystem()");
    let _ = writeln!(s, "{guard}vlm.addwing(vlm_system, \"Wing\", wing)");
    let _ = writeln!(s, "rotor_systems = (rotors, )");
    let _ = writeln!(s, "wake_system = vlm.WingSystem()");
    let _ = writeln!(s, "{guard}vlm.addwing(wake_system, \"Wing\", wing)");
    // the wake system holds the Rotor objects themselves (as in examples/vahana), also when they
    // sit inside tilting systems
    let _ = writeln!(
        s,
        "for (ri, rotor) in enumerate(rotors); vlm.addwing(wake_system, \"Rotor$(ri)\", rotor); end"
    );
    if c.transition {
        let _ = writeln!(
            s,
            "vehicle = uns.UVLMVehicle(system; tilting_systems=Tuple(tilts), vlm_system=vlm_system, rotor_systems=rotor_systems, wake_system=wake_system)"
        );
    } else {
        let _ = writeln!(
            s,
            "vehicle = uns.UVLMVehicle(system; vlm_system=vlm_system, rotor_systems=rotor_systems, wake_system=wake_system)"
        );
    }
    let _ = writeln!(s);
    if c.transition {
        let _ = writeln!(
            s,
            "# ----------------- 2) MANEUVER (hover to cruise, accelerating along -x) ----------------------"
        );
        let _ = writeln!(
            s,
            "# t is the time over ttot, 0 to 1. ILLUSTRATIVE schedule, not an optimised corridor: replace it."
        );
        let _ = writeln!(s, "smooth(u) = (u = clamp(u, 0.0, 1.0); u*u*(3 - 2*u))");
        let _ = writeln!(
            s,
            "# The vehicle is HELD IN PLACE and the wind ramps from 0 to the cruise speed along +x, which is the"
        );
        let _ = writeln!(
            s,
            "# vehicle accelerating along -x seen from the vehicle: vortex transport is invariant to a uniform"
        );
        let _ = writeln!(
            s,
            "# frame velocity, and FLOWUnsteady's tilting systems misplace the rotors when the vehicle translates."
        );
        let _ = writeln!(
            s,
            "Vinf(X, t)      = magVvehicle*smooth(t/(0.9*ttot))*[1,0,0]"
        );
        let _ = writeln!(s, "Vvehicle(t)     = [0, 0, 0]");
        let _ = writeln!(s, "anglevehicle(t) = zeros(3)");
        let _ = writeln!(
            s,
            "tilt_angle(t)   = [0, -tilt_hover_sign*tilt_hover_deg*(1 - smooth((t - 0.1)/0.8)), 0]   # tilt from hover to cruise between 10% and 90% of the time"
        );
        let _ = writeln!(
            s,
            "rpm_cruise_ratio = 0.85   # cruise rpm over hover rpm: ILLUSTRATIVE, set your own"
        );
        let _ = writeln!(
            s,
            "RPMcontrol(t)   = 1 - (1 - rpm_cruise_ratio)*smooth((t - 0.1)/0.8)   # rpm follows the tilt"
        );
        let _ = writeln!(
            s,
            "maneuver = uns.KinematicManeuver(Tuple(tilt_angle for _ in tilts), (RPMcontrol, ), Vvehicle, anglevehicle)"
        );
    } else {
        let _ = writeln!(
            s,
            "# ----------------- 2) MANEUVER (steady forward flight, -x) ----------------------"
        );
        let _ = writeln!(s, "Vvehicle(t)     = [-1, 0, 0]");
        let _ = writeln!(s, "anglevehicle(t) = zeros(3)");
        let _ = writeln!(s, "RPMcontrol(t)   = 1.0");
        let _ = writeln!(
            s,
            "maneuver = uns.KinematicManeuver((), (RPMcontrol, ), Vvehicle, anglevehicle)"
        );
    }
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "# ----------------- 3) SIMULATION ----------------------"
    );
    let _ = writeln!(s, "Vref = magVvehicle; RPMref = RPM");
    let _ = writeln!(s, "Vinit = Vref*Vvehicle(0)");
    let _ = writeln!(
        s,
        "Winit = pi/180*(anglevehicle(1e-6) - anglevehicle(0))/(1e-6*ttot)"
    );
    let _ = writeln!(
        s,
        "simulation = uns.Simulation(vehicle, maneuver, Vref, RPMref, ttot; Vinit=Vinit, Winit=Winit)"
    );
    let _ = writeln!(s);
    let _ = writeln!(s, "# ----------------- 4) MONITORS ----------------------");
    let _ = writeln!(s, "qinf = 0.5*rho*magVvehicle^2");
    let _ = writeln!(
        s,
        "calc_aerodynamicforce_fun = uns.generate_calc_aerodynamicforce(; add_parasiticdrag=true, add_skinfriction=true, airfoilpolar=\"{fill}\")"
    );
    let _ = writeln!(
        s,
        "monitor_wing = {}uns.generate_monitor_wing(wing, Vinf, b, ar, rho, qinf, nsteps;",
        if c.transition {
            ""
        } else {
            "!add_wing ? nothing : "
        }
    );
    let _ = writeln!(
        s,
        "        calc_aerodynamicforce_fun=calc_aerodynamicforce_fun, L_dir=t->[0,0,1], D_dir=t->[1,0,0],"
    );
    let _ = writeln!(
        s,
        "        save_path=save_path, run_name=run_name*\"-wing\", figname=\"wing monitor\")"
    );
    let _ = writeln!(
        s,
        "monitor_rotors = uns.generate_monitor_rotors(rotors, J, rho, RPM, nsteps; t_scale=RPM/60,"
    );
    let _ = writeln!(
        s,
        "        t_lbl=\"Revolutions\", save_path=save_path, run_name=run_name*\"-rotors\", figname=\"rotors monitor\")"
    );
    let _ = writeln!(
        s,
        "monitors = {}",
        if c.transition {
            "uns.concatenate(monitor_wing, monitor_rotors)"
        } else {
            "add_wing ? uns.concatenate(monitor_wing, monitor_rotors) : monitor_rotors"
        }
    );
    let _ = writeln!(s);
    let _ = writeln!(s, "# ----------------- 5) RUN ----------------------");
    let _ = writeln!(s, "uns.run_simulation(simulation, nsteps;");
    let _ = writeln!(
        s,
        "        Vinf=Vinf, rho=rho, mu=mu, sound_spd=speedofsound,"
    );
    let _ = writeln!(
        s,
        "        p_per_step=p_per_step, max_particles=max_particles, vpm_integration=vpm_integration,"
    );
    let _ = writeln!(
        s,
        "        vpm_viscous=vpm_viscous, vpm_SFS=vpm_SFS, sigma_vlm_surf=sigma_vlm_surf,"
    );
    let _ = writeln!(
        s,
        "        sigma_rotor_surf=sigma_rotor_surf, sigma_vpm_overwrite=sigma_vpm_overwrite,"
    );
    let _ = writeln!(
        s,
        "        sigmafactor_vpmonvlm=sigmafactor_vpmonvlm, vlm_rlx=vlm_rlx,"
    );
    let _ = writeln!(
        s,
        "        hubtiploss_correction=hubtiploss_correction, shed_starting=true, shed_unsteady=true,"
    );
    let _ = writeln!(
        s,
        "        unsteady_shedcrit=0.001, extra_runtime_function=monitors,"
    );
    let _ = writeln!(
        s,
        "        save_path=save_path, run_name=run_name, save_code=@__FILE__)"
    );
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "# Output: {{run_name}}_pfield...xmf and the *_loft...vtk files for ParaView (see blownwing.jl step 6)."
    );
    for n in &c.notes {
        let _ = writeln!(s, "# NOTE: {n}");
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn case() -> FlowuCase {
        FlowuCase {
            wing_span_m: 15.0,
            wing_area_m2: 30.0,
            root_chord_m: 2.4,
            tip_chord_m: 1.6,
            sweep_le_deg: 2.0,
            dihedral_deg: 0.0,
            incidence_deg: 1.0,
            twist_root_deg: 0.0,
            twist_tip_deg: -2.0,
            rotors: vec![
                FlowuRotor {
                    name: "Tilt rotor L".into(),
                    radius_m: 2.0,
                    blades: 3,
                    spanpos: -0.9,
                    xpos: -1.2,
                    zpos: 0.1,
                    rpm: Some(1000.0),
                    tip_speed_ms: Some(209.4),
                },
                FlowuRotor {
                    name: "Tilt rotor R".into(),
                    radius_m: 2.0,
                    blades: 3,
                    spanpos: 0.9,
                    xpos: -1.2,
                    zpos: 0.1,
                    rpm: Some(1000.0),
                    tip_speed_ms: Some(209.4),
                },
            ],
            transition: false,
            notes: vec![],
        }
    }

    #[test]
    fn transition_mode_tilts_each_rotor_about_its_hub() {
        let mut m = crate::model::tests::sample();
        let mut c = case();
        c.transition = true;
        m.flowunsteady = Some(c);
        let d = Flowunsteady.build_deck(&m, &ToolConfig::default()).unwrap();
        let t = &d.files[0].1;
        assert!(t.contains("tilting_systems=Tuple(tilts)"));
        assert!(t.contains("vlm.setcoordsystem(tilt, hub"));
        assert!(t.contains("tilt_angle(t)"));
        assert!(t.contains("t_transition"));
        assert!(t.contains("Vinf(X, t)      = magVvehicle*smooth(t/(0.9*ttot))*[1,0,0]"));
        assert!(t.contains("uns.KinematicManeuver(Tuple(tilt_angle for _ in tilts)"));
        // steady mode has none of it
        let mut m = crate::model::tests::sample();
        m.flowunsteady = Some(case());
        let d = Flowunsteady.build_deck(&m, &ToolConfig::default()).unwrap();
        assert!(!d.files[0].1.contains("tilting_systems"));
    }

    #[test]
    fn skeleton_is_incomplete_and_uses_the_case() {
        let mut m = crate::model::tests::sample();
        m.flowunsteady = Some(case());
        let d = Flowunsteady.build_deck(&m, &ToolConfig::default()).unwrap();
        assert!(d.first_incomplete());
        let t = &d.files[0].1;
        assert!(t.contains("import FLOWUnsteady as uns"));
        assert!(t.contains("spanpos         = [-0.90000, 0.90000]"));
        assert!(t.contains("uns.UVLMVehicle(system;"));
        assert!(t.contains("RPM             = 1000.00"));
        assert!(t.contains("pitch           = \"__FILL__\""));
    }

    #[test]
    fn missing_case_is_an_error() {
        let m = crate::model::tests::sample();
        assert!(Flowunsteady.build_deck(&m, &ToolConfig::default()).is_err());
    }

    #[test]
    fn unknown_rpm_is_a_fill_marker() {
        let mut m = crate::model::tests::sample();
        let mut c = case();
        c.rotors[0].rpm = None;
        m.flowunsteady = Some(c);
        let d = Flowunsteady.build_deck(&m, &ToolConfig::default()).unwrap();
        assert!(d.files[0].1.contains("RPM             = \"__FILL__\""));
    }
}
