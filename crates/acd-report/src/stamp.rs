//! Run ID and document marking on every export (P-REP-01, P-REP-03).
//!
//! The run ID identifies the input, the build and the method (see [`acd_core::run_info::RunInfo`]);
//! the banner is the project's `[marking]` text. Each writer applies the same [`Stamp`].

use crate::pdfw::{fit, text_width, Doc, Font, Rgb};
use crate::ReportInput;
use acd_core::run_info::RunInfo;
use rust_xlsxwriter::Workbook;

#[derive(Clone, Debug, Default)]
pub struct Stamp {
    /// `Run <id> | AVIDES <version>`.
    pub run: String,
    /// The project's marking on one line, when it has one.
    pub banner: Option<String>,
}

/// The manifest of the result: the solver's own, or one built from the project for the live
/// solves that skip it.
pub fn run_info(r: &ReportInput) -> RunInfo {
    r.solution
        .run_info
        .clone()
        .unwrap_or_else(|| RunInfo::for_project(r.project, r.project.method))
}

impl Stamp {
    pub fn of(r: &ReportInput) -> Stamp {
        let i = run_info(r);
        Stamp {
            run: format!("Run {} | {} {}", i.run_id(), i.tool, i.version),
            banner: r.project.marking.as_ref().and_then(|m| m.line()),
        }
    }

    /// Banner at the top and bottom of every page, run ID at the bottom left.
    pub fn pdf(&self, doc: &mut Doc) {
        const SIZE: f64 = 8.0;
        let white = Rgb::hex(0xffffff);
        let black = Rgb::hex(0x000000);
        let muted = Rgb::hex(0x6b7280);
        for p in &mut doc.pages {
            let (w, h) = (p.w, p.h);
            p.text(14.0, h - 14.0, acd_core::NOTICE, Font::Regular, 6.0, muted);
            p.text(14.0, h - 7.0, &self.run, Font::Regular, 6.0, muted);
            let Some(b) = &self.banner else { continue };
            let b = fit(b, Font::Bold, SIZE, w - 260.0);
            let tw = text_width(&b, Font::Bold, SIZE);
            for y in [2.0, h - 12.0] {
                p.rect((w - tw) / 2.0 - 4.0, y, tw + 8.0, 11.0, Some(white), None);
                p.text_center(w / 2.0, y + 8.5, &b, Font::Bold, SIZE, black);
            }
        }
    }

    /// The same for a complete HTML document; also repeats on printed pages.
    pub fn html(&self, html: &str) -> String {
        let esc = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let banner = |edge: &str| {
            self.banner.as_ref().map_or(String::new(), |b| {
                format!(
                    "<div class='acd-mark acd-mark-{edge}' style='font:bold 13px sans-serif;text-align:center;padding:4px;border:1px solid #000;background:#fff;color:#000;margin:4px 0'>{}</div>",
                    esc(b)
                )
            })
        };
        let top = banner("top");
        let bottom = format!(
            "{}<div style='font:11px sans-serif;color:#6b7280;margin:8px 0'>{}<br>{}</div><style>@media print{{.acd-mark{{position:fixed;left:0;right:0}}.acd-mark-top{{top:0}}.acd-mark-bottom{{bottom:0}}}}</style>",
            banner("bottom"),
            esc(acd_core::NOTICE),
            esc(&self.run)
        );
        // After <body> when there is one, else before the first heading.
        let start = html
            .find("<body")
            .and_then(|i| html[i..].find('>').map(|j| i + j + 1))
            .or_else(|| html.find("<h1"))
            .unwrap_or(0);
        let mut out = format!("{}{top}{}", &html[..start], &html[start..]);
        match out.rfind("</body>") {
            Some(i) => out.insert_str(i, &bottom),
            None => out.push_str(&bottom),
        }
        out
    }

    /// Page header (banner) and footer (run ID) of every worksheet.
    pub fn sheets(&self, wb: &mut Workbook) {
        // `&` starts a control code in Excel headers, and the whole string is limited to 255.
        let esc = |s: &str| s.chars().take(120).collect::<String>().replace('&', "&&");
        for ws in wb.worksheets_mut() {
            // The notice goes under the run ID in the left footer.
            let left = format!("&L{}\n{}", esc(&self.run), esc(acd_core::NOTICE));
            if let Some(b) = &self.banner {
                ws.set_header(format!("&C{}", esc(b)));
                ws.set_footer(format!("{left}&RPage &P of &N"));
            } else {
                ws.set_footer(left);
            }
        }
    }

    /// LaTeX running head and foot, plus the title page.
    pub fn tex(&self, tex: &str, esc: impl Fn(&str) -> String) -> String {
        let mut head = format!(
            "\\fancyfoot[L]{{\\scriptsize {}}}\n\\fancyfoot[C]{{\\tiny {}}}\n",
            esc(&self.run),
            esc(acd_core::NOTICE)
        );
        let mut title = format!("{{\\small {}\\par}}", esc(&self.run));
        if let Some(b) = &self.banner {
            let b = esc(b);
            head += &format!(
                "\\fancyhead[C]{{\\scriptsize\\bfseries {b}}}\n\\fancyfoot[R]{{\\scriptsize\\bfseries {b}}}\n"
            );
            title = format!("{{\\bfseries {b}\\par}}{title}");
        }
        tex.replacen(
            "\\begin{document}",
            &format!("{head}\\begin{{document}}"),
            1,
        )
        .replacen(
            "\\begin{titlepage}\\centering",
            &format!("\\begin{{titlepage}}\\centering{title}"),
            1,
        )
    }

    /// Comment lines on a CSV file of a marked project; unmarked files are left as they are.
    pub fn csv(&self, csv: &str) -> String {
        match &self.banner {
            Some(b) => format!("# {b}\n# {}\n{csv}", self.run),
            None => csv.to_string(),
        }
    }
}

/// `run_info.json`, the sidecar that carries the manifest next to CSV, JSON and the reports.
pub fn sidecar(r: &ReportInput) -> Result<String, serde_json::Error> {
    let info = run_info(r);
    let warnings: Vec<&String> = r
        .solution
        .notes
        .iter()
        .filter(|n| n.starts_with("Range warning"))
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "run_id": info.run_id(),
        "run_info": info,
        "marking": r.project.marking,
        "warnings": warnings,
    }))
}
