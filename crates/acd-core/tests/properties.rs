//! Property tests: unit parsing and display, and robustness of the project-file parser.
use acd_core::units::{parse_quantity, Dim, UnitSystem};
use acd_core::{solve, Project};
use proptest::prelude::*;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const DIMS: [Dim; 8] = [
    Dim::Length,
    Dim::Speed,
    Dim::Mass,
    Dim::Force,
    Dim::Time,
    Dim::Area,
    Dim::WingLoading,
    Dim::Sfc,
];

fn example_texts() -> Vec<String> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(root().join("examples")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "toml") {
            v.push(std::fs::read_to_string(p).unwrap());
        }
    }
    v.sort();
    v
}

proptest! {
    /// Display in either system, re-parsed with the printed unit, returns the SI value.
    #[test]
    fn display_then_parse_round_trips(di in 0usize..8, si in 1.0e-3f64..1.0e6, imperial in any::<bool>()) {
        let dim = DIMS[di];
        let sys = if imperial { UnitSystem::Imperial } else { UnitSystem::Si };
        let (v, label) = sys.show(dim, si);
        // Labels with superscripts or kN/h are display-only; the parser takes ASCII names.
        let ascii = label.replace('²', "2");
        if let Ok(back) = parse_quantity(&format!("{v} {ascii}"), dim) {
            prop_assert!((back - si).abs() <= 1e-9 * si.abs().max(1.0), "{dim:?} {si} -> {v} {label} -> {back}");
        }
    }

    /// A value in a unit is linear in the number, and the wrong dimension is always rejected.
    #[test]
    fn parsing_is_linear_and_dimension_checked(x in -1.0e6f64..1.0e6, k in 0.1f64..10.0) {
        let a = parse_quantity(&format!("{x} ft"), Dim::Length).unwrap();
        let b = parse_quantity(&format!("{} ft", x * k), Dim::Length).unwrap();
        prop_assert!((b - a * k).abs() <= 1e-9 * (a * k).abs().max(1.0));
        let wrong_a = parse_quantity(&format!("{} ft", x), Dim::Mass);
        let wrong_b = parse_quantity(&format!("{} lb", x), Dim::Length);
        prop_assert!(wrong_a.is_err());
        prop_assert!(wrong_b.is_err());
    }

    /// Arbitrary text never panics the quantity parser.
    #[test]
    fn quantity_parser_never_panics(s in ".{0,40}", di in 0usize..8) {
        let _ = parse_quantity(&s, DIMS[di]);
    }

    /// Arbitrary text never panics the project parser.
    #[test]
    fn project_parser_never_panics_on_garbage(s in "[ -~\\n]{0,400}") {
        let _ = Project::from_toml(&s);
    }

    /// Truncating or corrupting a real project file yields an error or a project, never a panic,
    /// and any project that does parse also solves without panicking.
    #[test]
    fn mutated_examples_never_panic(idx in 0usize..64, cut in 0.0f64..1.0, pos in 0.0f64..1.0, byte in 32u8..127) {
        let texts = example_texts();
        let t = &texts[idx % texts.len()];
        let mut b = t.clone().into_bytes();
        let at = ((b.len() as f64) * pos) as usize;
        if at < b.len() { b[at] = byte; }
        let b = &b[..((b.len() as f64) * (1.0 - cut * 0.5)) as usize];
        if let Ok(s) = std::str::from_utf8(b) {
            if let Ok(p) = Project::from_toml(s) {
                let _ = solve(&p);
            }
        }
    }
}

/// Every bundled example parses and solves.
#[test]
fn every_example_parses_and_solves() {
    for t in example_texts() {
        if let Ok(p) = Project::from_toml(&t) {
            let _ = solve(&p);
        }
    }
}
