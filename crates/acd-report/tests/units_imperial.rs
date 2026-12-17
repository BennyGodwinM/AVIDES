//! The full design report must follow the chosen unit system in every table (issue #7).
//!
//! Generates the report in Imperial for two examples and checks that no table header or cell
//! carries an SI-only unit, outside a short allow-list of text that is SI on purpose.

use acd_core::units::UnitSystem;
use acd_core::{solve, Project};
use acd_report::full::{document, model::Block, model::Section};
use acd_report::ReportInput;

/// SI-only unit tokens that must not appear in an Imperial table.
const SI_TOKENS: [&str; 6] = ["(kg)", "(m/s)", "(km)", "(kN)", "(m)", "(N)"];

/// Tables whose SI text is intentional. Matched on the table caption.
///
/// - Nomenclature: the Unit column lists the SI unit of each symbol.
/// - All project inputs: the raw project data, headed "Value (SI)".
const ALLOWED_TABLES: [&str; 2] = ["Nomenclature", "All project inputs"];

/// Value suffixes of the depth tables ("15885 N", "28.3 m/s EAS") that are SI-only.
const SI_SUFFIXES: [&str; 14] = [
    " N", " kN", " kg", " m", " m/s", " m/s EAS", " km", " m2", " cm2", " N/m2", " Pa", " kg/s",
    " mm", " m3",
];

fn bad_cell(s: &str) -> bool {
    SI_TOKENS.iter().any(|t| s.contains(t))
        || SI_SUFFIXES.iter().any(|x| s.ends_with(x))
        || s.contains(" m / ")
        || s.contains(" kg / ")
        // Bare SI unit cells of a Unit column.
        || ["kg", "m", "m/s", "km", "kN", "N/m2", "m2", "kg/m3", "Pa"].contains(&s)
}

fn walk(s: &Section, bad: &mut Vec<String>, heads: &mut Vec<String>) {
    for b in &s.blocks {
        match b {
            Block::Table(t) if !ALLOWED_TABLES.contains(&t.caption.as_str()) => {
                for h in &t.header {
                    heads.push(h.clone());
                    if SI_TOKENS.iter().any(|k| h.contains(k)) {
                        bad.push(format!("{} / header {h}", t.caption));
                    }
                }
                for r in &t.rows {
                    // Skip the first column: it holds requirement names typed by the user.
                    for c in r.iter().skip(1) {
                        if bad_cell(c) {
                            bad.push(format!("{} / cell {c}", t.caption));
                        }
                    }
                }
            }
            Block::Fig(f) => {
                for l in [&f.x_label, &f.y_label] {
                    if SI_TOKENS.iter().any(|k| l.contains(k)) {
                        bad.push(format!("{} / axis {l}", f.caption));
                    }
                }
            }
            _ => {}
        }
    }
    for t in &s.subs {
        walk(t, bad, heads);
    }
}

fn leftovers(toml: &str, units: UnitSystem) -> (Vec<String>, Vec<String>) {
    let p = Project::from_toml(toml).unwrap();
    let s = solve(&p);
    let r = ReportInput::new(&p, &s, units);
    let d = document(&r);
    let (mut bad, mut heads) = (vec![], vec![]);
    for s in d.sections.iter().chain(d.appendices.iter()) {
        walk(s, &mut bad, &mut heads);
    }
    (bad, heads)
}

#[test]
fn imperial_full_report_has_no_si_only_units() {
    for (i, toml) in [
        include_str!("../../../examples/class_transport.toml"),
        include_str!("../../../examples/class_fighter.toml"),
        // Depth tables: loads and aeroelastics, and the propulsion installation.
        include_str!("../../../examples/aeroelastics_light.toml"),
        include_str!("../../../examples/engine_catalog_transport.toml"),
    ]
    .into_iter()
    .enumerate()
    {
        let (bad, heads) = leftovers(toml, UnitSystem::Imperial);
        assert!(bad.is_empty(), "SI units in the Imperial report: {bad:#?}");
        if i == 0 {
            for t in [
                "Altitude (ft)",
                "Max ROC (ft/min)",
                "Speed (kt)",
                "(lb)",
                "(psf)",
            ] {
                assert!(heads.iter().any(|h| h.contains(t)), "missing header {t}");
            }
        }
    }
}

#[test]
fn the_scan_catches_si_text() {
    // Guards the check above against passing vacuously.
    let mut sec = Section::new("x");
    sec.table(
        "Demo",
        &["Mass (kg)", "Speed (m/s)"],
        vec![vec!["a".into(), "15885 N".into()]],
        "",
    );
    let (mut bad, mut heads) = (vec![], vec![]);
    walk(&sec, &mut bad, &mut heads);
    // The first column is skipped, the second cell is an SI value, both headers are SI.
    assert_eq!(bad.len(), 3, "{bad:?}");
}
