//! Reports tab: choose formats and a folder, write on a background thread, show results.

use crate::tab_pareto;
use crate::Ctx;
use acd_core::units::Dim;
use acd_report::{Format, ReportInput};
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// Which outputs are ticked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Selection {
    pub pdf_summary: bool,
    pub pdf_full: bool,
    pub xlsx: bool,
    pub html: bool,
    pub json: bool,
    pub csv: bool,
    /// Full engineering design report (HTML, PDF, LaTeX source, Excel data appendices).
    pub full: bool,
}

impl Default for Selection {
    fn default() -> Self {
        Selection {
            pdf_summary: true,
            pdf_full: true,
            xlsx: true,
            html: true,
            json: false,
            csv: false,
            full: true,
        }
    }
}

impl Selection {
    /// Only the full engineering design report.
    pub fn only_full() -> Self {
        Selection {
            pdf_summary: false,
            pdf_full: false,
            xlsx: false,
            html: false,
            json: false,
            csv: false,
            full: true,
        }
    }

    pub fn any(&self) -> bool {
        self.pdf_summary
            || self.pdf_full
            || self.xlsx
            || self.html
            || self.json
            || self.csv
            || self.full
    }

    /// Formats to hand to `write_all`. PDF is only included when both PDFs are wanted;
    /// a single PDF is written separately (see `single_pdf`).
    pub fn formats(&self) -> Vec<Format> {
        let mut v = Vec::new();
        if self.pdf_summary && self.pdf_full {
            v.push(Format::Pdf);
        }
        if self.xlsx {
            v.push(Format::Xlsx);
        }
        if self.html {
            v.push(Format::Html);
        }
        if self.json {
            v.push(Format::Json);
        }
        if self.csv {
            v.push(Format::Csv);
        }
        if self.full {
            v.push(Format::Full);
        }
        v
    }

    /// `Some(true)` when only the summary PDF is wanted, `Some(false)` for only the full one.
    pub fn single_pdf(&self) -> Option<bool> {
        match (self.pdf_summary, self.pdf_full) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }
}

type Outcome = Result<Vec<PathBuf>, String>;

pub struct State {
    sel: Selection,
    dir: String,
    rx: Option<mpsc::Receiver<Outcome>>,
    outcome: Option<Outcome>,
    baselines: crate::report_baselines::State,
    /// A report of this project was written or downloaded.
    saved: bool,
}

impl Default for State {
    fn default() -> Self {
        if let Some(d) = crate::files::docs_dir() {
            // iPad: reports sit next to the projects, so the Files app shows both.
            return State {
                sel: Selection::default(),
                dir: d.join("Reports").display().to_string(),
                rx: None,
                outcome: None,
                baselines: Default::default(),
                saved: false,
            };
        }
        let base = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        State {
            sel: Selection::default(),
            dir: base.join("acd-reports").display().to_string(),
            rx: None,
            outcome: None,
            baselines: Default::default(),
            saved: false,
        }
    }
}

fn open_folder(dir: &Path) {
    let prog = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(prog).arg(dir).spawn();
}

fn write(
    project: acd_core::Project,
    sol: acd_core::Solution,
    units: acd_core::units::UnitSystem,
    sel: Selection,
    dir: PathBuf,
) -> Outcome {
    let pareto = tab_pareto::last_result();
    let mut input = ReportInput::new(&project, &sol, units);
    if let Some(p) = pareto.as_deref() {
        input = input.with_pareto(p);
    }
    let (tor, gro) = crate::tab_trades::last_results();
    if let Some(t) = tor.as_deref() {
        input = input.with_trades(t, gro.as_deref());
    }
    let mut files =
        acd_report::write_all(&input, &sel.formats(), &dir).map_err(|e| e.to_string())?;
    if let Some(summary) = sel.single_pdf() {
        let (name, bytes) = if summary {
            ("design_summary.pdf", acd_report::summary_pdf(&input))
        } else {
            ("design_buildup.pdf", acd_report::buildup_pdf(&input))
        };
        let p = dir.join(name);
        std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
        files.insert(0, p);
    }
    Ok(files)
}

/// Write a PDR or CDR review package into `dir/review_pdr` or `dir/review_cdr`.
fn write_review_package(
    project: acd_core::Project,
    sol: acd_core::Solution,
    units: acd_core::units::UnitSystem,
    kind: acd_report::ReviewKind,
    dir: PathBuf,
) -> Outcome {
    let pareto = tab_pareto::last_result();
    let mut input = ReportInput::new(&project, &sol, units);
    if let Some(p) = pareto.as_deref() {
        input = input.with_pareto(p);
    }
    let sub = dir.join(format!("review_{}", kind.short().to_lowercase()));
    acd_report::write_review(&input, &acd_report::ReviewOptions::new(kind), &sub)
        .map_err(|e| e.to_string())
}

/// Start writing the reports the tab is set up for (formats and folder as selected there).
/// Used by the assistant; the browser build offers downloads instead and cannot write a folder.
pub fn start_write(
    state: &mut State,
    ctx: &egui::Context,
    project: &acd_core::Project,
    sol: &acd_core::Solution,
    units: acd_core::units::UnitSystem,
) -> Result<(), String> {
    if cfg!(target_arch = "wasm32") {
        return Err("The browser version cannot write a folder. Ask the user to open the Report tab and use its download buttons.".into());
    }
    if state.rx.is_some() {
        return Err("A report is already being written.".into());
    }
    if !state.sel.any() || state.dir.trim().is_empty() {
        return Err("No report formats are ticked or no folder is set on the Report tab.".into());
    }
    let (tx, rx) = mpsc::channel();
    state.rx = Some(rx);
    state.outcome = None;
    let (p, s, sel, dir) = (
        project.clone(),
        sol.clone(),
        state.sel,
        PathBuf::from(state.dir.trim()),
    );
    let egui = ctx.clone();
    crate::plat::spawn("report", move || {
        let _ = tx.send(write(p, s, units, sel, dir));
        egui.request_repaint();
    });
    Ok(())
}

/// Take the result of a report started with [`start_write`], once it has finished.
pub fn poll(state: &mut State) -> Option<Result<Vec<PathBuf>, String>> {
    if let Some(rx) = &state.rx {
        match rx.try_recv() {
            Ok(o) => {
                state.rx = None;
                return Some(o);
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                state.rx = None;
                return Some(Err("report thread stopped unexpectedly".into()));
            }
            Err(mpsc::TryRecvError::Empty) => return None,
        }
    }
    // Finished before this call (the tab consumed it): hand back what it stored.
    state.outcome.take()
}

impl State {
    /// A report of the open project was saved in this session.
    pub fn saved(&self) -> bool {
        self.saved
    }

    /// Another project was opened.
    pub fn forget_saved(&mut self) {
        self.saved = false;
    }
}

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    if let Some(rx) = &state.rx {
        match rx.try_recv() {
            Ok(o) => {
                state.saved |= o.is_ok();
                state.outcome = Some(o);
                state.rx = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                state.outcome = Some(Err("report thread stopped unexpectedly".into()));
                state.rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
    let Some(sol) = ctx.solution else {
        ui.label("Waiting for the first solve.");
        return;
    };
    #[cfg(target_arch = "wasm32")]
    {
        web_downloads(state, ui, ctx, sol);
        ui.add_space(10.0);
        crate::report_baselines::card(&mut state.baselines, ui, ctx, "");
        return;
    }
    #[allow(unreachable_code)]
    let busy = state.rx.is_some();
    let u = ctx.units;
    let pareto = tab_pareto::last_result();

    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        // The result of the last write goes first, so it is seen without scrolling.
        match &state.outcome {
            Some(Ok(files)) => {
                ui.add_space(6.0);
                ui.colored_label(
                    Color32::from_rgb(89, 161, 79),
                    format!("Wrote {} files:", files.len()),
                );
                for f in files {
                    ui.monospace(f.display().to_string());
                }
                if crate::touch::forced() {
                    ui.weak("Find the files in the Files app under On My iPad > Aircraft Designer > Reports.");
                } else if ui.button("Open folder").clicked() {
                    open_folder(Path::new(state.dir.trim()));
                }
            }
            Some(Err(e)) => {
                ui.add_space(6.0);
                ui.colored_label(Color32::from_rgb(225, 87, 89), format!("Error: {e}"));
            }
            None => {}
        }
        crate::theme::card(ui, "Full design report", |ui| {
            ui.label("The complete NASA-style conceptual design report: requirements, sizing, aero, propulsion, weights, stability, performance, cost, trades, risks and references (HTML, PDF, LaTeX and Excel data).");
            ui.add_space(4.0);
            let ok = !state.dir.trim().is_empty() && !busy;
            if ui
                .add_enabled(ok, egui::Button::new(RichText::new("Write full design report").strong()))
                .on_hover_text("Writes only the full report into the output folder below. Same as `acd run --full`.")
                .clicked()
            {
                let (tx, rx) = mpsc::channel();
                state.rx = Some(rx);
                state.outcome = None;
                let (p, s, dir) = (ctx.project.clone(), sol.clone(), PathBuf::from(state.dir.trim()));
                let egui = ctx.egui.clone();
                crate::plat::spawn("report", move || {
                    let _ = tx.send(write(p, s, u, Selection::only_full(), dir));
                    egui.request_repaint();
                });
            }
        });
        if crate::advanced::on() {
        ui.add_space(10.0);
        crate::theme::card(ui, "Other formats", |ui| {
        ui.checkbox(&mut state.sel.pdf_summary, "PDF summary (one page)");
        ui.checkbox(&mut state.sel.pdf_full, "PDF full buildup");
        ui.checkbox(&mut state.sel.xlsx, "Excel workbook");
        ui.checkbox(&mut state.sel.html, "HTML");
        ui.checkbox(&mut state.sel.json, "JSON");
        ui.checkbox(&mut state.sel.csv, "CSV (curve and surface)");
        ui.checkbox(&mut state.sel.full, "Full engineering design report (HTML, PDF, LaTeX, Excel data)")
            .on_hover_text("NASA-style conceptual design report: requirements, mission, constraint derivations, sizing, aero, propulsion, weights, stability, performance, loads, geometry, cost, MDO, trades, risk, references and appendices.");
        });
        }
        ui.add_space(10.0);
        crate::theme::card(ui, "Output", |ui| {
        ui.horizontal(|ui| {
            let w = ui.available_width() - 100.0;
            crate::controls::text_field(ui, &mut state.dir, w, crate::controls::FieldState::Normal);
        #[cfg(any(windows, target_os = "macos"))]
        if ui.button("Browse…").clicked() {
            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                state.dir = p.display().to_string();
            }
        }
        });
        ui.add_space(6.0);
        match &pareto {
            Some(p) => ui.label(format!(
                "Trade study included: {} front points over {} candidates.",
                p.front.len(),
                p.candidates_evaluated
            )),
            None => ui
                .weak("No trade study computed yet; run one on the Trade study tab to include it."),
        };
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if crate::advanced::on() {
            let ok = state.sel.any() && !state.dir.trim().is_empty() && !busy;
            if ui
                .add_enabled(ok, egui::Button::new(RichText::new("Write reports").strong()))
                .clicked()
            {
                let (tx, rx) = mpsc::channel();
                state.rx = Some(rx);
                state.outcome = None;
                let (p, s, sel, dir) = (
                    ctx.project.clone(),
                    sol.clone(),
                    state.sel,
                    PathBuf::from(state.dir.trim()),
                );
                let egui = ctx.egui.clone();
                crate::plat::spawn("report", move || {
                        let _ = tx.send(write(p, s, u, sel, dir));
                        egui.request_repaint();
                    });
            }
            for kind in [acd_report::ReviewKind::Pdr, acd_report::ReviewKind::Cdr] {
                let ok = !state.dir.trim().is_empty() && !busy;
                if ui
                    .add_enabled(ok, egui::Button::new(format!("Write {} package", kind.short())))
                    .on_hover_text("Review package (Markdown, HTML, PDF) with requirements, sizing, mass, risks and entry/exit checklist. Use `acd review --class` to also trace a requirements class.")
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    state.rx = Some(rx);
                    state.outcome = None;
                    let (p, s, dir) = (ctx.project.clone(), sol.clone(), PathBuf::from(state.dir.trim()));
                    let egui = ctx.egui.clone();
                    crate::plat::spawn("review", move || {
                            let _ = tx.send(write_review_package(p, s, u, kind, dir));
                            egui.request_repaint();
                        });
                }
            }
            }
            if busy {
                ui.spinner();
                ui.label("writing…");
            }
        });
        });

        ui.add_space(10.0);
        crate::report_baselines::card(&mut state.baselines, ui, ctx, &state.dir);

        crate::touch::companion_note(ui);

        // Live preview.
        let ui = &mut cols[1];
        crate::theme::card(ui, "Preview of headline numbers", |ui| {
        ui.label(format!(
            "{} ({}, {})",
            ctx.project.name,
            ctx.project.method.label(),
            if u == acd_core::units::UnitSystem::Si {
                "SI"
            } else {
                "Imperial"
            }
        ));
        for n in &sol.notes {
            ui.colored_label(Color32::from_rgb(230, 170, 60), n);
        }
        match &sol.design {
            None => {
                ui.label("No feasible design point; reports will contain the diagram data only.");
            }
            Some(d) => {
                let prop = ctx.project.propulsion.is_propeller();
                egui::Grid::new("report_preview")
                    .striped(true)
                    .num_columns(2)
                    .show(ui, |ui| {
                        let mut row = |a: &str, b: String| {
                            ui.label(a);
                            ui.label(b);
                            ui.end_row();
                        };
                        row(
                            &format!("Minimum {}", sol.objective_label),
                            u.fmt(Dim::Mass, d.objective),
                        );
                        row("Takeoff weight", u.fmt(Dim::Mass, d.sized.w0));
                        row("Empty weight", u.fmt(Dim::Mass, d.sized.empty));
                        row("Fuel weight", u.fmt(Dim::Mass, d.sized.fuel));
                        row("Wing loading W/S", u.fmt(Dim::WingLoading, d.ws));
                        let k = crate::tab_diagram::loading_factor(&sol.axis_label, u);
                        if k == 1.0 {
                            row(&sol.axis_label, format!("{:.3}", d.loading));
                        } else {
                            row("P/W (hp/lbf)", format!("{:.4}", d.loading * k));
                        }
                        row("Wing area", u.fmt(Dim::Area, d.wing_area));
                        let (v, unit) =
                            acd_core::pareto::Metric::InstalledPower.display(u, prop, d.installed);
                        row(
                            if prop {
                                "Installed power"
                            } else {
                                "Installed thrust"
                            },
                            format!("{v:.1} {unit}"),
                        );
                        row("Active constraints", d.active.join(", "));
                    });
            }
        }
        });
    });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_maps_to_formats() {
        let mut s = Selection::default();
        assert_eq!(
            s.formats(),
            vec![Format::Pdf, Format::Xlsx, Format::Html, Format::Full]
        );
        assert_eq!(s.single_pdf(), None);
        s.pdf_full = false;
        assert!(!s.formats().contains(&Format::Pdf));
        assert_eq!(s.single_pdf(), Some(true));
        s = Selection {
            pdf_summary: false,
            pdf_full: false,
            xlsx: false,
            html: false,
            json: false,
            csv: false,
            full: false,
        };
        assert!(!s.any());
        assert!(s.formats().is_empty());
    }

    #[test]
    fn writes_selected_files() {
        let p =
            acd_core::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let sol = acd_core::solve(&p);
        let dir = std::env::temp_dir().join(format!("acd-ui-report-test-{}", std::process::id()));
        let sel = Selection {
            pdf_summary: true,
            pdf_full: false,
            xlsx: false,
            html: false,
            json: true,
            csv: false,
            full: false,
        };
        let files = write(p.clone(), sol, p.units, sel, dir.clone()).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["design_summary.pdf", "solution.json", "run_info.json"]
        );
        assert!(files.iter().all(|f| f.exists()));
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Browser build: each selected format is generated in memory and downloaded by the browser.
#[cfg(target_arch = "wasm32")]
fn web_downloads(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx, sol: &acd_core::Solution) {
    let mut sent = false;
    let mut download = |name: &str, bytes: Vec<u8>| {
        crate::plat::web::download(name, bytes);
        sent = true;
    };
    let input = ReportInput::new(ctx.project, sol, ctx.units);
    let stem = "design";
    ui.label(RichText::new("Download a report").strong());
    ui.label("Reports are built in your browser and saved through its download dialog.");
    ui.add_space(6.0);
    if crate::advanced::on() {
        ui.horizontal_wrapped(|ui| {
            if ui.button("PDF summary").clicked() {
                download(
                    &format!("{stem}_summary.pdf"),
                    acd_report::summary_pdf(&input),
                );
            }
            if ui.button("PDF full buildup").clicked() {
                download(
                    &format!("{stem}_buildup.pdf"),
                    acd_report::buildup_pdf(&input),
                );
            }
            if ui.button("Excel workbook").clicked() {
                match acd_report::xlsx(&input) {
                    Ok(b) => download(&format!("{stem}.xlsx"), b),
                    Err(e) => state.outcome = Some(Err(e.to_string())),
                }
            }
            if ui.button("HTML").clicked() {
                download(
                    &format!("{stem}.html"),
                    acd_report::html(&input).into_bytes(),
                );
            }
            if ui.button("JSON").clicked() {
                match acd_report::json(&input) {
                    Ok(t) => download(&format!("{stem}.json"), t.into_bytes()),
                    Err(e) => state.outcome = Some(Err(e.to_string())),
                }
            }
            if ui.button("CSV (curve)").clicked() {
                download(
                    &format!("{stem}_curve.csv"),
                    acd_report::stamp::Stamp::of(&input)
                        .csv(&acd_report::curve_csv(&input))
                        .into_bytes(),
                );
            }
            if ui.button("Run manifest").clicked() {
                match acd_report::stamp::sidecar(&input) {
                    Ok(t) => download("run_info.json", t.into_bytes()),
                    Err(e) => state.outcome = Some(Err(e.to_string())),
                }
            }
        });
        ui.add_space(10.0);
    }
    ui.label(RichText::new("Full design report").strong());
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(RichText::new("Full design report (PDF)").strong())
            .clicked()
        {
            download("design_report.pdf", acd_report::full::pdf(&input));
        }
        if ui.button("Full design report (HTML)").clicked() {
            download(
                "design_report.html",
                acd_report::full::html(&input).into_bytes(),
            );
        }
    });
    state.saved |= sent;
    if let Some(Err(e)) = &state.outcome {
        ui.colored_label(Color32::from_rgb(225, 87, 89), e.as_str());
    }
}
