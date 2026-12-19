//! Full engineering design report: HTML with TOC, LaTeX source, flowed PDF and Excel data appendices.

mod aero;
mod build;
mod data;
mod html;
pub mod model;
pub(crate) mod pdf;
mod post;
mod tex;
mod views;

use crate::view::ReportInput;
use crate::ReportError;

/// Build the document model once; every renderer consumes it.
pub fn document(r: &ReportInput) -> model::Report {
    let mut d = build::build(r);
    post::apply(&mut d);
    d
}

pub fn html(r: &ReportInput) -> String {
    html::render(&document(r))
}
pub fn latex(r: &ReportInput) -> String {
    tex::render(&document(r))
}
pub fn pdf(r: &ReportInput) -> Vec<u8> {
    pdf::render(&document(r))
}
pub fn xlsx(r: &ReportInput) -> Result<Vec<u8>, ReportError> {
    data::workbook(&document(r))
}

/// All four artefacts from one build: (html, tex, pdf, xlsx).
pub fn all(r: &ReportInput) -> Result<(String, String, Vec<u8>, Vec<u8>), ReportError> {
    let d = document(r);
    Ok((
        html::render(&d),
        tex::render(&d),
        pdf::render(&d),
        data::workbook(&d)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use acd_core::{solve, Project};

    fn example(toml: &str) -> (Project, acd_core::Solution) {
        let p = Project::from_toml(toml).unwrap();
        let s = solve(&p);
        (p, s)
    }

    #[test]
    fn full_report_is_substantial_for_every_example() {
        for toml in [
            include_str!("../../../../examples/fighter.toml"),
            include_str!("../../../../examples/class_transport.toml"),
            include_str!("../../../../examples/male_uav.toml"),
            include_str!("../../../../examples/light_twin_far23.toml"),
        ] {
            let (p, s) = example(toml);
            let r = ReportInput::new(&p, &s, p.units);
            let d = document(&r);
            assert!(d.data_items() > 1000, "{}: {}", p.name, d.data_items());
            assert!(d.tables().len() >= 30 && d.figures().len() >= 10);
            let (h, t, pdf, x) = all(&r).unwrap();
            assert!(h.contains("Executive summary") && h.contains("Compliance matrix"));
            assert!(t.contains("\\begin{document}") && t.contains("\\bibitem"));
            assert!(pdf.starts_with(b"%PDF") && pdf.len() > 50_000);
            assert!(x.starts_with(b"PK"));
        }
    }

    #[test]
    fn infeasible_project_still_renders() {
        let (mut p, _) = example(include_str!("../../../../examples/fighter.toml"));
        p.masses.fixed_fraction = 0.98;
        let s = solve(&p);
        assert!(s.design.is_none());
        let r = ReportInput::new(&p, &s, p.units);
        assert!(html(&r).contains("No feasible design point"));
        assert!(pdf(&r).starts_with(b"%PDF"));
    }
}
