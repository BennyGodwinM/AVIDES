//! Report generation for acd designs: PDF (one-page summary and multi-page buildup),
//! Excel workbook, HTML, JSON and CSV.  Pure Rust, no system libraries; output is
//! deterministic for identical input.
//!
//! ```no_run
//! # use acd_report::*;
//! # fn demo(p: &acd_core::Project, s: &acd_core::Solution) -> Result<(), ReportError> {
//! let input = ReportInput::new(p, s, p.units);
//! let paths = write_all(&input, &[Format::Pdf, Format::Xlsx], std::path::Path::new("out"))?;
//! # Ok(()) }
//! ```

pub mod full;
mod pdf;
mod pdfw;
mod review;
mod view;
mod xlsx;

pub use review::{review_markdown, write_review, ReviewKind, ReviewOptions};
pub use view::ReportInput;

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("excel export failed: {0}")]
    Xlsx(#[from] rust_xlsxwriter::XlsxError),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unknown format '{0}' (expected pdf, xlsx, html, json or csv)")]
    UnknownFormat(String),
}

/// Output formats understood by [`write_all`] and the CLI `--format` flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `design_summary.pdf` (one page) and `design_buildup.pdf` (full).
    Pdf,
    Xlsx,
    Html,
    Json,
    /// `curve.csv` and `surface.csv`.
    Csv,
    /// Full engineering design report: `design_report.html`, `.pdf`, `.tex` and `design_report_data.xlsx`.
    Full,
}

impl Format {
    pub const ALL: [Format; 6] = [
        Format::Pdf,
        Format::Xlsx,
        Format::Html,
        Format::Json,
        Format::Csv,
        Format::Full,
    ];

    pub fn parse(s: &str) -> Result<Format, ReportError> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pdf" => Ok(Format::Pdf),
            "xlsx" | "excel" => Ok(Format::Xlsx),
            "html" => Ok(Format::Html),
            "json" => Ok(Format::Json),
            "csv" => Ok(Format::Csv),
            "full" => Ok(Format::Full),
            other => Err(ReportError::UnknownFormat(other.to_string())),
        }
    }

    /// Parse a comma-separated list such as `"pdf,xlsx,html"`; `all` selects every format.
    pub fn parse_list(s: &str) -> Result<Vec<Format>, ReportError> {
        let mut out = Vec::new();
        for part in s.split(',').filter(|p| !p.trim().is_empty()) {
            if part.trim().eq_ignore_ascii_case("all") {
                return Ok(Format::ALL.to_vec());
            }
            let f = Format::parse(part)?;
            if !out.contains(&f) {
                out.push(f);
            }
        }
        Ok(out)
    }
}

/// One-page PDF design summary.
pub fn summary_pdf(r: &ReportInput) -> Vec<u8> {
    pdf::summary(r)
}

/// Full multi-page PDF buildup report.
pub fn buildup_pdf(r: &ReportInput) -> Vec<u8> {
    pdf::buildup(r)
}

/// Excel workbook (.xlsx) as bytes.
pub fn xlsx(r: &ReportInput) -> Result<Vec<u8>, ReportError> {
    xlsx::workbook(r)
}

/// Self-contained HTML report (wraps `acd_core::report::html`).
pub fn html(r: &ReportInput) -> String {
    acd_core::report::html(r.project, r.solution, r.units)
}

pub fn json(r: &ReportInput) -> Result<String, ReportError> {
    Ok(serde_json::to_string_pretty(r.solution)?)
}

pub fn curve_csv(r: &ReportInput) -> String {
    acd_core::report::curve_csv(r.solution)
}

pub fn surface_csv(r: &ReportInput) -> String {
    acd_core::report::surface_csv(r.solution)
}

/// Static stability rows and checks as CSV, or `None` when the project has no `[stability]`.
pub fn stability_csv(r: &ReportInput) -> Option<String> {
    let st = r.solution.stability.as_ref()?;
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from("item,value,range,result,note\n");
    for (k, v) in st.rows() {
        s += &format!("{},{},,,\n", q(&k), q(&v));
    }
    for c in &st.checks {
        s += &format!(
            "{},{:.4},{},{},{}\n",
            q(&c.name),
            c.value,
            q(&c.range_text()),
            c.status_text(),
            q(&c.note)
        );
    }
    Some(s)
}

/// Component weight buildup as CSV, or `None` when the project has no `[component_weights]`.
pub fn component_weights_csv(r: &ReportInput) -> Option<String> {
    let b = r.solution.component_weights.as_ref()?;
    let total = b.total_lb();
    let mut s = String::from("group,component,lb,percent_of_total,source\n");
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    for g in b.grouped() {
        for c in g.rows {
            s += &format!(
                "{},{},{:.3},{:.2},{}\n",
                g.label,
                q(&c.name),
                c.lb,
                if total > 0.0 {
                    100.0 * c.lb / total
                } else {
                    0.0
                },
                q(&c.source)
            );
        }
    }
    s += &format!("Total,,{total:.3},100.00,\n");
    Some(s)
}

/// Write the requested formats into `dir` (created if needed); returns the files written.
pub fn write_all(
    r: &ReportInput,
    formats: &[Format],
    dir: &Path,
) -> Result<Vec<PathBuf>, ReportError> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), ReportError> {
        let p = dir.join(name);
        std::fs::write(&p, bytes)?;
        written.push(p);
        Ok(())
    };
    for f in formats {
        match f {
            Format::Pdf => {
                put("design_summary.pdf", &summary_pdf(r))?;
                put("design_buildup.pdf", &buildup_pdf(r))?;
            }
            Format::Xlsx => put("report.xlsx", &xlsx(r)?)?,
            Format::Html => put("report.html", html(r).as_bytes())?,
            Format::Json => put("solution.json", json(r)?.as_bytes())?,
            Format::Full => {
                let (h, t, p, x) = full::all(r)?;
                put("design_report.html", h.as_bytes())?;
                put("design_report.tex", t.as_bytes())?;
                put("design_report.pdf", &p)?;
                put("design_report_data.xlsx", &x)?;
            }
            Format::Csv => {
                put("curve.csv", curve_csv(r).as_bytes())?;
                put("surface.csv", surface_csv(r).as_bytes())?;
                if let Some(c) = component_weights_csv(r) {
                    put("component_weights.csv", c.as_bytes())?;
                }
                if let Some(c) = stability_csv(r) {
                    put("stability.csv", c.as_bytes())?;
                }
                if let Some(perf) = &r.solution.performance {
                    if let Some(pr) = &perf.payload_range {
                        put("payload_range.csv", pr.csv().as_bytes())?;
                    }
                    if let Some(m) = &perf.ps_map {
                        put("ps_map.csv", m.csv().as_bytes())?;
                    }
                }
            }
        }
    }
    Ok(written)
}
