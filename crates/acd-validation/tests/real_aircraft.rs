//! Real-aircraft comparison of the statistical empty-weight models against published figures.
//!
//! Every aircraft figure is taken from Roskam, *Airplane Design Part I*, Chapter 2 weight-data tables
//! (Table 2.4 single-engine propeller airplanes, Table 2.9 transport jets, Table 2.10 military
//! trainers, Table 2.11 fighters), in pounds as printed there. Roskam's tables carry typical airline
//! operating weight empty for transports.
//!
//! Independence: the Roskam Table 2.15 regression is a fit to these same tables, so its residuals
//! show how well the regression follows the data it was built from. Raymer's Table 3.1 comes from a
//! different data set, so its residuals are an external check. Types with no matching Roskam class
//! in the app are compared with Raymer only. The figures, sources and residual bands are the
//! `weight_*` cases of `dossier/cases.toml`; this test checks them and prints the table, and the
//! residual table in docs/about/validation.md reproduces its output.

use acd_validation::dossier::{check, textbook_cases};

#[test]
fn empty_weight_models_against_published_aircraft() {
    let cases = textbook_cases().unwrap();
    let mut table = String::from(
        "| Aircraft | Source | MTOW (lb) | Empty (lb) | Model | Computed (lb) | Residual |\n|---|---|---|---|---|---|---|\n",
    );
    let mut n = 0;
    for c in cases.iter().filter(|c| c.output == "empty_weight") {
        n += 1;
        let r = check(c).unwrap();
        assert!(r.pass, "{}: {:+.1}%", c.id, r.error_percent);
        table += &format!(
            "| {} | {} | {} | {:.0} | {} | {:.0} | {:+.1}% |\n",
            c.title,
            c.locator,
            c.inputs["mtow_lb"],
            c.published,
            c.inputs["model"].as_str().unwrap_or(""),
            r.computed,
            r.error_percent
        );
    }
    // Six aircraft against Raymer, three of them also against Roskam.
    assert_eq!(n, 9);
    println!("{table}");
}
