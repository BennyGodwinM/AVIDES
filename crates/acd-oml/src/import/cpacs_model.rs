//! `acd import model.cpacs.xml`: read a CPACS file's wings and fuselages (through `acd_oml`) and
//! reduce the main wing, tails and balance to the format-neutral model the other importers
//! (.avl, .vsp3, XFLR5) produce, so the same starter project is written.
use crate::{airfoil, Airframe, Surface, SurfaceRole};
use acd_tools::import::{ImportedModel, ModelFormat, WingSection};

/// True when `text` looks like a CPACS file (a `<cpacs` root near the top), whatever its extension.
pub fn is_cpacs(text: &str) -> bool {
    text.chars()
        .take(4096)
        .collect::<String>()
        .contains("<cpacs")
}

pub fn read(text: &str) -> Result<(Airframe, ImportedModel), String> {
    let af = super::cpacs::airframe(text)?;
    let m = model(&af)?;
    Ok((af, m))
}

fn model(af: &Airframe) -> Result<ImportedModel, String> {
    let w: &Surface = af
        .surface(SurfaceRole::Wing)
        .or_else(|| af.surfaces.iter().find(|s| !s.vertical))
        .ok_or("the CPACS file has no wing to take the reference geometry from")?;
    let mut notes = vec![format!(
        "read {} wing(s) and {} fuselage(s) from CPACS; masses, mission and propulsion are not taken from a CPACS file here",
        af.surfaces.len(),
        af.bodies.len()
    )];
    let first = &w.sections[0];
    let last = &w.sections[w.sections.len() - 1];
    let (mac, _, xle_mac) = w.mac();
    let dy = (last.y - first.y).max(1e-9);
    let tail = |role: SurfaceRole| af.surface(role);
    let h = tail(SurfaceRole::HorizontalTail);
    let v = tail(SurfaceRole::VerticalTail);
    if af.surfaces.iter().any(|s| s.role == SurfaceRole::VTail) {
        notes.push("a V-tail was found and is not counted as a horizontal or vertical tail".into());
    }
    let cg = (af.total_mass() > 0.0).then(|| af.cg());
    let mac_le_x = w.root_le[0] + xle_mac;
    Ok(ImportedModel {
        name: af.name.clone(),
        format: ModelFormat::Cpacs,
        experimental: true,
        total_mass_kg: (af.total_mass() > 0.0).then(|| af.total_mass()),
        ref_area: w.area(),
        ref_span: w.span(),
        ref_mac: mac,
        wing_sections: w
            .sections
            .iter()
            .map(|s| WingSection {
                y: s.y,
                chord: s.chord,
                x_le: s.x_le,
                z: s.z,
                airfoil: Some(airfoil::designation(s.tc, s.camber, s.camber_pos)),
                twist: s.twist,
                foil: Some([s.tc, s.camber, s.camber_pos]),
            })
            .collect(),
        aspect_ratio: w.aspect_ratio(),
        taper: last.chord / first.chord.max(1e-9),
        sweep_le_deg: ((last.x_le - first.x_le) / dy).atan().to_degrees(),
        dihedral_deg: ((last.z - first.z) / dy).atan().to_degrees() + w.cant_deg,
        htail_area: h.map(|s| s.area()),
        vtail_area: v.map(|s| s.area()),
        htail_aspect_ratio: h.map(|s| s.aspect_ratio()),
        vtail_aspect_ratio: v.map(|s| s.aspect_ratio()),
        tail_arm: h.or(v).map(|s| s.x_ac() - w.x_ac()),
        surfaces: Vec::new(),
        bodies: Vec::new(),
        wing_tc: None,
        wing_twist_deg: 0.0,
        cg_x: cg.map(|c| c[0]),
        cg_frac_mac: cg.map(|c| (c[0] - mac_le_x) / mac.max(1e-9)),
        notes: {
            notes.push("EXPERIMENTAL: checked against files written by this program, not against other tools' CPACS output".into());
            notes
        },
    })
}

/// Import any supported model from its text: CPACS (`.cpacs`, or `.xml` with a `<cpacs>` root) through the
/// airframe reader, everything else through `acd_tools::import` (AVL, OpenVSP, XFLR5). Used by the
/// desktop and web UI, which have no disk folder to resolve AVL airfoil files from.
pub fn import_text(file_name: &str, text: &str) -> Result<ImportedModel, String> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".cpacs") || (lower.ends_with(".xml") && is_cpacs(text)) {
        read(text).map(|(_, m)| m)
    } else {
        acd_tools::import::import_text(file_name, text).map_err(|e| e.to_string())
    }
}

/// [`import_text`] that also returns the exact airframe of a CPACS file (every wing and fuselage
/// with its sections and any mass items), so the Configuration builder can start from the real
/// geometry instead of the reference-wing summary in the model. `None` for the other formats, whose
/// surfaces and bodies are already in the model.
pub fn import_text_with_airframe(
    file_name: &str,
    text: &str,
) -> Result<(ImportedModel, Option<Airframe>), String> {
    if is_cpacs_file(file_name, text) {
        read(text).map(|(af, m)| (m, Some(af)))
    } else {
        import_text(file_name, text).map(|m| (m, None))
    }
}

/// True when the file name and content are a CPACS model.
pub fn is_cpacs_file(file_name: &str, text: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    lower.ends_with(".cpacs") || (lower.ends_with(".xml") && is_cpacs(text))
}
