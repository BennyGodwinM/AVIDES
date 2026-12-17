//! The wing and its rotors for the FLOWUnsteady skeleton (`acd tools run flowunsteady`).
//!
//! The airframe is laid out like `acd oml` does (the `[oml]` table of the project applies, and
//! `[oml.rotorcraft]` supplies the rotor counts, radii, blade counts and tip speeds). Rotors that
//! take part are the tilting rotors and propellers whose hub is within the wing semi-span (a wing-tip
//! nacelle counts); lift rotors on booms and fuselage-mounted propellers are left out and named in
//! the notes. All taking part rotors must share one radius and blade count (one rotor system in
//! FLOWUnsteady's `blownwing.jl`); the first rotor's values are used and the others are listed.

use crate::model::{Rotor, RotorKind, Surface, SurfaceRole};
use acd_core::rotorcraft::{RotorRole, VtolProject};
use acd_tools::tools::flowunsteady::{FlowuCase, FlowuRotor};

/// Hover tip speed (m/s) of the rotorcraft group that built `r`, if the project has rotorcraft data.
fn group_tip_speed(r: &Rotor, rc: Option<&VtolProject>) -> Option<f64> {
    let rc = rc?;
    let by_role = |role: RotorRole| rc.rotors.iter().find(|g| g.role == role);
    let g = match r.kind {
        RotorKind::Tilting => by_role(RotorRole::Tilt),
        RotorKind::Propeller => rc
            .rotors
            .iter()
            .find(|g| g.role == RotorRole::Cruise && r.name.contains(&g.name))
            .or_else(|| by_role(RotorRole::Cruise)),
        _ => None,
    }?;
    Some(g.tip_speed)
}

fn wing_numbers(w: &Surface) -> (f64, f64, f64, f64, f64, f64) {
    let semi = w.semi_span().max(1e-9);
    let (a, b) = (&w.sections[0], w.sections.last().unwrap());
    let sweep = ((b.x_le - a.x_le) / semi).atan().to_degrees();
    let dihedral = ((b.z - a.z) / semi).atan().to_degrees();
    (a.chord, b.chord, sweep, dihedral, a.twist, b.twist)
}

/// Build the case from a laid-out airframe.
pub fn flowu_case(
    a: &crate::model::Airframe,
    rc: Option<&VtolProject>,
) -> Result<FlowuCase, String> {
    let w = a
        .surface(SurfaceRole::Wing)
        .ok_or("the airframe has no main wing for the FLOWUnsteady case")?;
    if w.sections.len() < 2 {
        return Err("the wing has fewer than two sections".into());
    }
    let (root_c, tip_c, sweep, dihedral, tw0, tw1) = wing_numbers(w);
    let semi = w.semi_span();
    let tan_l = sweep.to_radians().tan();
    let tan_g = dihedral.to_radians().tan();
    let mut notes = Vec::new();
    let mut rotors: Vec<FlowuRotor> = Vec::new();
    let mut left_out: Vec<String> = Vec::new();
    for r in &a.rotors {
        let on_wing = matches!(r.kind, RotorKind::Tilting | RotorKind::Propeller)
            && r.hub[1].abs() <= semi * 1.02
            && r.hub[1].abs() > 1e-6;
        if !on_wing {
            left_out.push(r.name.clone());
            continue;
        }
        let y = r.hub[1];
        let x_rel = r.hub[0] - w.root_le[0] - y.abs() * tan_l;
        let z_rel = r.hub[2] - w.root_le[2] - y.abs() * tan_g;
        let tip = group_tip_speed(r, rc);
        rotors.push(FlowuRotor {
            name: r.name.clone(),
            radius_m: r.radius,
            blades: r.blades,
            spanpos: y / semi,
            xpos: x_rel / tip_c,
            zpos: z_rel / tip_c,
            rpm: tip.map(|v| v / r.radius * 60.0 / (2.0 * std::f64::consts::PI)),
            tip_speed_ms: tip,
        });
    }
    if rotors.is_empty() {
        return Err("no wing-mounted tilting rotor or propeller in the layout: the FLOWUnsteady rotor-on-wing case needs [oml.rotorcraft] data with a tilt group (see examples/oml_rotorcraft_tiltrotor.toml)".into());
    }
    let (r0, b0) = (rotors[0].radius_m, rotors[0].blades);
    let (keep, odd): (Vec<_>, Vec<_>) = rotors
        .into_iter()
        .partition(|r| (r.radius_m - r0).abs() < 1e-6 && r.blades == b0);
    rotors = keep;
    rotors.sort_by(|a, b| a.spanpos.total_cmp(&b.spanpos));
    for r in odd {
        notes.push(format!(
            "rotor '{}' (radius {:.3} m, {} blades) differs from the first rotor and is not in the script",
            r.name, r.radius_m, r.blades
        ));
    }
    if !left_out.is_empty() {
        notes.push(format!(
            "not in the script (not wing-mounted tilt rotors or propellers): {}",
            left_out.join(", ")
        ));
    }
    if rotors.iter().any(|r| r.rpm.is_none()) {
        notes.push("the project has no rotorcraft tip speed for these rotors: set RPM".into());
    } else {
        notes.push("RPM is the hover tip speed over the radius; a tilt rotor usually turns slower in cruise".into());
    }
    notes.push("x and z are the hub position in the wing frame without the wing incidence; the example rotates them by it".into());
    Ok(FlowuCase {
        wing_span_m: w.span(),
        wing_area_m2: w.area(),
        root_chord_m: root_c,
        tip_chord_m: tip_c,
        sweep_le_deg: sweep,
        dihedral_deg: dihedral,
        incidence_deg: w.incidence_deg,
        twist_root_deg: tw0,
        twist_tip_deg: tw1,
        rotors,
        transition: false,
        notes,
    })
}

/// Lay out the airframe of a solved project like `acd oml` does and return its [`flowu_case`].
pub fn project_flowu_case(
    p: &acd_core::Project,
    sol: &acd_core::Solution,
) -> Result<FlowuCase, String> {
    let ov = crate::Overrides::from_project(p)?;
    let inp = crate::OmlInputs::from_solution(p, sol, ov).ok_or(
        "no feasible design point: cannot lay out an airframe for the FLOWUnsteady case (run `acd run` for details)",
    )?;
    let d = crate::design::design(&inp);
    flowu_case(&d.airframe, inp.overrides.rotorcraft.as_ref())
}
