//! Blended wing body, joined wing and box wing layouts (src/layouts.rs).
use acd_core::project::Project;
use acd_oml::*;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let mut p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    p.configuration = None;
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

/// Static margin met (the wing is placed with the area-rule waist already applied), finite
/// meshes, no fallback note.
fn common(d: &Design) {
    let s = &d.report.stability;
    assert!(s.margin_aft.is_finite());
    assert!(
        (s.margin_aft - s.target_margin).abs() < 0.003,
        "static margin {} vs target {}",
        s.margin_aft,
        s.target_margin
    );
    assert!(
        d.report.notes.iter().all(|n| !n.contains("Static margin")),
        "{:?}",
        d.report.notes
    );
    assert!(d
        .report
        .notes
        .iter()
        .all(|n| !n.contains("closest simpler arrangement")));
    let parts = mesh::airframe_parts(&d.airframe, true, true);
    assert!(!parts.is_empty());
    assert!(parts
        .iter()
        .all(|p| !p.mesh.v.is_empty() && p.mesh.v.iter().all(|v| v.iter().all(|c| c.is_finite()))));
}

fn lifting_area(d: &Design) -> f64 {
    d.airframe
        .surfaces
        .iter()
        .filter(|s| matches!(s.role, SurfaceRole::Wing | SurfaceRole::RearWing))
        .map(|s| s.area())
        .sum()
}

fn tip(s: &Surface) -> [f64; 3] {
    let t = s.sections.last().unwrap();
    [s.root_le[0] + t.x_le, t.y, s.root_le[2] + t.z]
}

#[test]
fn blended_wing_body() {
    let d = run("layout_blended_wing_body.toml");
    common(&d);
    let s_wing = d.inputs.wing_area;
    assert!((lifting_area(&d) - s_wing).abs() < 1e-6 * s_wing);
    let w = &d.airframe.surfaces[0];
    assert_eq!(w.role, SurfaceRole::Wing);
    assert_eq!(w.sections.len(), 3);
    // Thick lofted centre body: 15 to 18 % at the centreline, thinner outboard.
    let tc0 = w.sections[0].tc;
    assert!((0.15..=0.18).contains(&tc0), "{tc0}");
    assert!(w.sections[2].tc < w.sections[1].tc && w.sections[1].tc < tc0);
    // Large root chord: tapered centre body, a third of the span or more of the semi-span wide.
    let (c0, c1) = (w.sections[0].chord, w.sections[1].chord);
    assert!(c0 > 2.0 * c1 && c0 > 0.25 * w.span());
    // The bay is inside the centre body and below the airfoil thickness.
    let fus = d.airframe.fuselage().unwrap();
    assert!(fus.max_width() <= 2.0 * w.sections[1].y + 1e-9);
    assert!(fus.max_height() <= tc0 * c0 + 1e-9);
    // The cabin and bay volume fits the centre body (no "too narrow" note), the gear checks hold.
    assert!(
        d.report.notes.iter().all(|n| !n.contains("too narrow")),
        "{:?}",
        d.report.notes
    );
    // The shaped fuselage holds about three quarters of the gross prism the plan fits.
    assert!(fus.volume() > 230.0, "{}", fus.volume());
    let g = &d.report.gear;
    assert!(g.overturn_deg <= 63.0 && g.tipback_deg >= 15.0, "{g:?}");
    // Raymer's window is 5 % to 20 %. The CG range is too wide for it, so the gear is placed for the
    // smallest forward load (the aft-CG load sits near its 5 % limit) and the forward row is infeasible.
    assert!(
        g.nose_load_aft_cg > 0.05 && g.nose_load_aft_cg < 0.20,
        "{g:?}"
    );
    // Fins at the tips.
    let fins = d
        .airframe
        .surfaces
        .iter()
        .filter(|s| s.role == SurfaceRole::VerticalTail)
        .count();
    assert_eq!(fins, 2);
    assert!(d
        .report
        .notes
        .iter()
        .any(|n| n.contains("Blended wing body")));
}

#[test]
fn joined_wing() {
    let d = run("layout_joined_wing.toml");
    common(&d);
    let s_wing = d.inputs.wing_area;
    assert!((lifting_area(&d) - s_wing).abs() < 1e-6 * s_wing);
    let f = &d.airframe.surfaces[0];
    let r = &d.airframe.surfaces[1];
    assert_eq!(f.role, SurfaceRole::Wing);
    assert_eq!(r.role, SurfaceRole::RearWing);
    // Front wing low and swept back, rear wing high and swept forward.
    assert!(r.root_le[2] > f.root_le[2] + 0.1);
    assert!(f.sweep_deg_at(0.25) > 5.0);
    assert!(r.sweep_deg_at(0.25) < -5.0);
    assert!(r.root_le[0] > f.root_le[0]);
    // Tips meet: same span station and height, aft tip just behind the front trailing edge.
    let (tf, tr) = (tip(f), tip(r));
    assert!((tf[1] - tr[1]).abs() < 1e-9);
    assert!((tf[2] - tr[2]).abs() < 1e-9);
    let te_front = tf[0] + f.sections.last().unwrap().chord;
    assert!(tr[0] >= te_front - 1e-9 && tr[0] < te_front + 0.1);
    // Rear root sits on a fin.
    let fin = d
        .airframe
        .surfaces
        .iter()
        .find(|s| s.role == SurfaceRole::VerticalTail)
        .unwrap();
    assert!((fin.root_le[2] + fin.semi_span() - r.root_le[2]).abs() < 1e-6);
    // Gap/span 0.15 to 0.20.
    let gap = r.root_le[2] - f.root_le[2];
    let ratio = gap / f.span();
    assert!((0.15..=0.20).contains(&ratio), "{ratio}");
}

#[test]
fn box_wing() {
    let d = run("layout_box_wing.toml");
    common(&d);
    let s_wing = d.inputs.wing_area;
    assert!((lifting_area(&d) - s_wing).abs() < 1e-6 * s_wing);
    let f = &d.airframe.surfaces[0];
    let r = &d.airframe.surfaces[1];
    assert_eq!(r.role, SurfaceRole::RearWing);
    // Planar wings, equal span, gap/span 0.15 to 0.20 and a positive stagger.
    assert!(f.sections.iter().all(|s| s.z == 0.0) && r.sections.iter().all(|s| s.z == 0.0));
    assert!((f.span() - r.span()).abs() < 1e-9);
    let gap = r.root_le[2] - f.root_le[2];
    let ratio = gap / f.span();
    assert!((0.15..=0.20).contains(&ratio), "{ratio}");
    assert!(r.root_le[0] - f.root_le[0] > 0.0);
    assert!(f.sweep_deg_at(0.25) > 0.0 && r.sweep_deg_at(0.25) < 0.0);
    // Vertical tip connectors run from the front tip to the rear tip.
    let conns: Vec<&Surface> = d
        .airframe
        .surfaces
        .iter()
        .filter(|s| s.vertical && s.role == SurfaceRole::VerticalTail)
        .collect();
    assert_eq!(conns.len(), 2);
    for c in conns {
        let (tf, tr) = (tip(f), tip(r));
        assert!((c.root_le[1].abs() - tf[1]).abs() < 1e-9);
        assert!((c.root_le[2] - tf[2]).abs() < 1e-9);
        assert!((c.root_le[2] + c.semi_span() - tr[2]).abs() < 1e-9);
        let top = c.root_le[0] + c.sections.last().unwrap().x_le;
        assert!((c.root_le[0] - tf[0]).abs() < 1e-9 && (top - tr[0]).abs() < 1e-9);
    }
}
