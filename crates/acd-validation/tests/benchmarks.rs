//! End-to-end benchmarks: each real aircraft redesigned from its public requirements lands within
//! the documented tolerance of the published figures, except for the misses listed per case. The same cases run under `acd benchmark`.

use acd_validation::benchmark::{run, CASES};

#[test]
fn every_benchmark_matches_its_documented_result() {
    // Every miss must be documented in `Case::known_misses` (and on docs/about/benchmarks.md);
    // a documented miss that starts to pass must be removed from the list.
    let mut failures = Vec::new();
    for c in CASES {
        let r = run(c).unwrap();
        println!("{}", r.text());
        for s in r.surprises() {
            failures.push(format!("{}: {s}", c.id));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn project_files_hold_requirements_only() {
    // No published figure may be an input: the project files must not state them.
    for c in CASES {
        for banned in [
            "mtow",
            "oew",
            "empty_weight",
            "wing_area",
            "takeoff_weight =",
        ] {
            assert!(
                !c.project
                    .lines()
                    .any(|l| l.trim_start().starts_with(banned)),
                "{}: project file sets {banned}",
                c.id
            );
        }
    }
}

#[test]
fn every_published_figure_names_a_source() {
    for c in CASES {
        for p in c.published {
            assert!(!p.source.is_empty(), "{}", c.id);
        }
    }
}

#[test]
fn every_figure_from_the_library_names_book_table_and_page() {
    // Figures taken from the Nicolai and Carichner case studies must carry a table and a page.
    for c in CASES
        .iter()
        .filter(|c| c.id.starts_with("b777") || c.id == "t46a")
    {
        for p in c.published {
            let s = p.source;
            assert!(
                s.starts_with("same") || s.contains("p. ") || s.starts_with("derived"),
                "{}: {s}",
                c.id
            );
        }
    }
}
