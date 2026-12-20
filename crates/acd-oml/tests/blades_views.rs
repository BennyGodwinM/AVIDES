//! Propeller blades in the 2D outputs: 3-view SVG and OpenVSP script / .vsp3.

use acd_core::project::Project;
use acd_oml::export::{svg, vsp, vsp3};
use acd_oml::*;

fn read(rel: &str) -> String {
    std::fs::read_to_string(format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), rel)).unwrap()
}

/// The tilt rotor with pivots comes from rotorcraft data; the other files use plain layout rules.
fn run(file: &str) -> Design {
    let mut p = Project::from_toml(&read(&format!("examples/{file}"))).unwrap();
    // These tests are about the automatic layout (and the rotorcraft data given below), not the
    // example's seeded [configuration].
    p.configuration = None;
    let sol = acd_core::solve::solve(&p);
    let mut ov = Overrides::default();
    if file == "layout_vtol_tiltrotor.toml" {
        ov.rotorcraft = Some(
            acd_core::rotorcraft::VtolProject::from_toml(&read("examples-vtol/tiltrotor.toml"))
                .unwrap(),
        );
    }
    let inp = OmlInputs::from_solution(&p, &sol, ov).expect("feasible");
    design(&inp)
}

fn test_blades(radius: f64) -> blades::BladeSet {
    let n = 6;
    let hub = 0.15 * radius;
    let sections = (0..n)
        .map(|i| {
            let f = i as f64 / (n - 1) as f64;
            blades::BladeSection {
                r: hub + f * (radius - hub),
                chord: radius * (0.16 - 0.09 * f),
                beta_deg: 45.0 - 30.0 * f,
                t_c: 0.20 - 0.12 * f,
            }
        })
        .collect();
    blades::BladeSet {
        radius,
        hub_radius: hub,
        n_blades: 2,
        sections,
    }
}

fn paths(s: &str) -> usize {
    s.matches("<path ").count()
}

fn with_blades(file: &str) -> (Design, Design) {
    let plain = run(file);
    let mut d = plain.clone();
    let r = d.airframe.rotors[0].radius;
    let n = d.set_propeller(test_blades(r)).unwrap();
    assert!(n > 0, "{file} has no propeller or tilting rotor");
    (plain, d)
}

#[test]
fn planform_is_a_closed_outline_of_blade_width() {
    let (_, d) = with_blades("layout_vtol_tiltrotor.toml");
    let r = &d.airframe.rotors[0];
    let set = d.airframe.blades.as_ref().unwrap();
    let pts = blades::planform(r, set, 0);
    assert_eq!(pts.len(), 2 * set.sections.len());
    // Tip lands on the rotor radius from the hub, no point beyond it.
    let dist = |p: &[f64; 3]| {
        ((p[0] - r.hub[0]).powi(2) + (p[1] - r.hub[1]).powi(2) + (p[2] - r.hub[2]).powi(2)).sqrt()
    };
    let far = pts.iter().map(dist).fold(0.0, f64::max);
    assert!(far <= r.radius * 1.02 && far > 0.9 * r.radius, "{far}");
    // Blades are distinct (rotated about the axis).
    assert_ne!(pts, blades::planform(r, set, 1));
}

#[test]
fn svg_draws_blades_and_pivot_markers() {
    for theme in [svg::Theme::Light, svg::Theme::Dark] {
        let o = svg::Options {
            theme,
            isometric: true,
            ..Default::default()
        };
        let (plain, d) = with_blades("layout_vtol_tiltrotor.toml");
        let (a, b) = (svg::drawing(&plain, &o), svg::drawing(&d, &o));
        assert!(!b.contains("NaN"));
        // Each rotor: one more path per blade than the single disc path, in 3 views and the
        // isometric, plus dashed swept disc edges.
        let rotors = d.airframe.rotors.len();
        let blades_n: usize = d.airframe.rotors.iter().map(|r| r.blades as usize).sum();
        assert!(
            paths(&b) >= paths(&a) + 4 * blades_n - 4 * rotors,
            "{} vs {}",
            paths(&b),
            paths(&a)
        );
        assert!(
            b.contains("stroke-dasharray=\"1.4 1.0\""),
            "swept disc edge"
        );
        assert!(b.contains("Rotor disk or blades"));
        // Pivot markers: tilt rotors with a pivot get a circle + cross in each view.
        let pivots = d
            .airframe
            .rotors
            .iter()
            .filter(|r| r.pivot.is_some())
            .count();
        assert!(pivots > 0);
        let mut np = d.clone();
        for r in np.airframe.rotors.iter_mut() {
            r.pivot = None;
        }
        // Three views and the isometric: one circle per pivot in each.
        assert_eq!(
            b.matches("<circle").count(),
            svg::drawing(&np, &o).matches("<circle").count() + 4 * pivots
        );
        // Without blade data the drawing is unchanged by the pivot-free path.
        let mut nb = d.clone();
        nb.airframe.blades = None;
        assert_eq!(paths(&svg::drawing(&nb, &o)), paths(&a));
    }
}

#[test]
fn svg_propeller_airframe_gets_blades_too() {
    let o = svg::Options::default();
    let (plain, d) = with_blades("layout_stol.toml");
    assert!(paths(&svg::drawing(&d, &o)) > paths(&svg::drawing(&plain, &o)));
}

#[test]
fn vsp_script_carries_blade_distributions() {
    let (plain, d) = with_blades("layout_vtol_tiltrotor.toml");
    let sc = vsp::script(&d.airframe);
    let props = d.airframe.rotors.len();
    assert_eq!(sc.matches("SetPCurve( r").count(), 3 * props);
    for k in ["PROP_CHORD", "PROP_TWIST", "PROP_THICKNESS"] {
        assert!(sc.contains(k), "{k}");
    }
    assert!(sc.contains("blade stations from the propeller design"));
    assert!(sc.contains("tilt pivot"));
    assert!(!sc.contains("NaN"));
    // Last r/R is 1 and the first chord/R is the root chord over the tip radius.
    let set = d.airframe.blades.as_ref().unwrap();
    let t = set.nondimensional();
    assert!((t.last().unwrap().0 - 1.0).abs() < 1e-12);
    assert!(sc.contains("r0_r = { "));
    // No blade data: no curves, same PROP count.
    let sp = vsp::script(&plain.airframe);
    assert!(!sp.contains("SetPCurve"));
    assert_eq!(sp.matches("AddGeom( \"PROP\"").count(), props);
}

#[test]
fn vsp3_carries_blade_comments_and_stays_wellformed() {
    let (plain, d) = with_blades("layout_vtol_tiltrotor.toml");
    let x = vsp3::vsp3(&d.airframe);
    assert!(x.contains("<!-- blade r/R, chord/R, twist_deg, t/c (6 stations"));
    assert!(x.contains("<!-- tilt pivot"));
    assert!(!x.contains("--->") && !x.contains("NaN"));
    let doc = roxmltree::Document::parse(&x).expect("well-formed");
    // Comments hold no double hyphen apart from the delimiters.
    for n in doc.descendants().filter(|n| n.is_comment()) {
        assert!(!n.text().unwrap().contains("--"));
    }
    assert!(!vsp3::vsp3(&plain.airframe).contains("blade r/R"));
}
