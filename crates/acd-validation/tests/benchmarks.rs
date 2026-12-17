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

#[test]
fn mq9_power_and_weight_are_set_by_the_ceiling_requirement() {
    // The documented root cause of the MQ-9 power miss: the published ceiling (50000 or 45000 ft)
    // is the active constraint, and lowering it lowers the sized power and weight.
    use acd_core::{solve::solve, Project};
    let c = acd_validation::benchmark::find("mq9").unwrap();
    let size = |toml: &str| {
        let d = solve(&Project::from_toml(toml).unwrap()).design.unwrap();
        (d.active.join(","), d.installed, d.sized.w0)
    };
    let (a50, p50, w50) = size(c.project);
    let (a45, p45, w45) = size(&c.project.replace("50000 ft", "45000 ft"));
    assert!(
        a50.contains("Ceiling") && a45.contains("Ceiling"),
        "{a50} / {a45}"
    );
    assert!(
        p45 < 0.7 * p50 && w45 < 0.85 * w50,
        "{p45} {p50} {w45} {w50}"
    );
}

#[test]
fn no_figure_is_recalled_from_memory() {
    // Every requirement and published figure is a book/web citation, a labelled assumption or a
    // flagged unverified figure with no pretended source. "(recalled)" is not a citation.
    for c in CASES {
        let srcs = c
            .requirements
            .iter()
            .map(|r| r.source)
            .chain(c.published.iter().map(|p| p.source));
        for s in srcs {
            assert!(!s.contains("recalled"), "{}: {s}", c.id);
        }
        let unverified = c
            .requirements
            .iter()
            .filter(|r| r.status == acd_validation::benchmark::Status::Unverified)
            .count()
            + c.published
                .iter()
                .filter(|p| p.status == acd_validation::benchmark::Status::Unverified)
                .count();
        // The only figure left without a public source is the 737 landing stall speed.
        assert!(
            unverified == 0 || c.id.starts_with("b737"),
            "{}: {unverified} unverified",
            c.id
        );
    }
}
