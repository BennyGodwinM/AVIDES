use acd_core::project::Project;
use acd_oml::export::{svg, vsp};
use acd_oml::*;

fn run(file: &str) -> Design {
    let path = format!("{}/../../examples/{}", env!("CARGO_MANIFEST_DIR"), file);
    let p = Project::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let sol = acd_core::solve::solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).expect("feasible");
    design(&inp)
}

/// Minimal well-formedness check: balanced, properly nested tags; quoted attributes.
fn check_xml(s: &str) {
    let b = s.as_bytes();
    let (mut i, mut stack) = (0, Vec::<String>::new());
    let mut root_closed = false;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let end = s[i..].find('>').expect("unterminated tag") + i;
        let tag = &s[i + 1..end];
        assert!(!tag.contains('<'), "stray < in {tag}");
        assert_eq!(tag.matches('"').count() % 2, 0, "odd quotes in {tag}");
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(
                stack.pop().as_deref(),
                Some(name.trim()),
                "mismatched close"
            );
            root_closed = stack.is_empty();
        } else if !tag.starts_with('?') && !tag.starts_with('!') && !tag.ends_with('/') {
            assert!(!root_closed, "content after root");
            stack.push(tag.split_whitespace().next().unwrap().to_string());
        }
        i = end + 1;
    }
    assert!(stack.is_empty() && root_closed, "unclosed: {stack:?}");
}

const FILES: [&str; 5] = [
    "fighter.toml",
    "layout_vtol_tiltrotor.toml",
    "layout_canard.toml",
    "layout_twin_boom.toml",
    "tactical_airlifter.toml",
];

#[test]
fn svg_wellformed_with_all_views() {
    for f in FILES {
        let d = run(f);
        for theme in [svg::Theme::Light, svg::Theme::Dark] {
            let o = svg::Options {
                theme,
                ..Default::default()
            };
            for s in [svg::drawing(&d, &o), svg::png_ready(&d, &o, 1600)] {
                check_xml(&s);
                for v in ["TOP VIEW", "SIDE VIEW", "FRONT VIEW", "ISOMETRIC"] {
                    assert!(s.contains(v), "{f}: missing {v}");
                }
                assert!(s.contains("CG") && s.contains("MAC") && s.contains("NP"));
                assert!(!s.contains("NaN") && !s.contains("inf"), "{f}: non-finite");
            }
            assert!(svg::png_ready(&d, &o, 1600).contains("width=\"1600\" height=\"1131\""));
        }
    }
    let d = run("fighter.toml");
    let s = svg::drawing(
        &d,
        &svg::Options {
            isometric: false,
            ..Default::default()
        },
    );
    assert!(!s.contains("ISOMETRIC"));
}

#[test]
fn script_mentions_every_part() {
    for f in FILES {
        let d = run(f);
        let sc = vsp::script(&d.airframe);
        assert!(sc.contains("void main()") && sc.contains("WriteVSPFile"));
        for s in &d.airframe.surfaces {
            assert!(
                sc.contains(&format!(
                    "SetGeomName( g{}",
                    d.airframe
                        .surfaces
                        .iter()
                        .position(|x| x.name == s.name)
                        .unwrap()
                )),
                "{f}"
            );
            assert!(
                sc.contains(&s.name.replace(
                    |c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-' && c != ' ',
                    "_"
                )),
                "{f}: {}",
                s.name
            );
        }
        assert!(sc.matches("AddGeom( \"WING\"").count() == d.airframe.surfaces.len());
        assert!(sc.matches("AddGeom( \"FUSELAGE\"").count() == d.airframe.bodies.len());
        assert!(sc.matches("AddGeom( \"PROP\"").count() == d.airframe.rotors.len());
        assert!(!sc.contains("NaN"));
    }
}

#[test]
fn write_artifacts_when_asked() {
    let Ok(dir) = std::env::var("OML_EXPORT_DIR") else {
        return;
    };
    for f in FILES {
        let d = run(f);
        let stem = f.trim_end_matches(".toml");
        for (t, th) in [("light", svg::Theme::Light), ("dark", svg::Theme::Dark)] {
            let o = svg::Options {
                theme: th,
                ..Default::default()
            };
            std::fs::write(
                format!("{dir}/{stem}-{t}.svg"),
                svg::png_ready(&d, &o, 1680),
            )
            .unwrap();
        }
        std::fs::write(format!("{dir}/{stem}.vspscript"), vsp::script(&d.airframe)).unwrap();
    }
}
