//! Layout / OML tab: automatic or guided airframe layout from the sizing result, a live
//! three-view canvas, balance, fuel, gear and area-rule panels, and exports.
//!
//! The design runs on a background thread (`worker::OmlWorker`, latest request wins), so dragging
//! a slider never blocks the UI. Overrides are edited in this tab's state and written back to
//! the project's `[oml]` table (`Project.oml`), so they are saved with the project; loading a
//! project loads its overrides here.

use crate::tab_oml_view::{self as view, in_units, Layer, Paper, ViewOpts};
use crate::theme;
use crate::worker::{OmlRequest, OmlWorker};
use crate::{help, Ctx};
use acd_core::units::UnitSystem;
use acd_oml::export::meta::ExportMeta;
use acd_oml::export::{iges, step, stl, svg, vsp};
use acd_oml::inputs::{EngineMount, TailKind, WingPos};
use acd_oml::validity::MeshIssue;
use acd_oml::{Design, Overrides};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke};
use std::path::PathBuf;
use std::sync::mpsc;

pub const N_STAGES: usize = 8;

pub struct Stage {
    pub name: &'static str,
    pub topic: &'static str,
    /// Report line groups shown as this stage's results.
    pub groups: &'static [&'static str],
    /// Lower-case words that route a report note to this stage.
    pub keys: &'static [&'static str],
    /// First stage at which this stage's layer is drawn in guided mode.
    pub layer: Layer,
}

pub const STAGES: [Stage; N_STAGES] = [
    Stage {
        name: "Wing",
        topic: "oml.wing",
        groups: &["Wing"],
        keys: &["wing", "sweep", "taper", "airfoil", "korn"],
        layer: Layer::Wing,
    },
    Stage {
        name: "Tail",
        topic: "oml.tail",
        groups: &["Tail"],
        keys: &["tail", "canard", "fin"],
        layer: Layer::Tail,
    },
    Stage {
        name: "Fuselage",
        topic: "oml.fuselage",
        groups: &["Fuselage"],
        keys: &["fuselage", "payload", "cabin", "cockpit", "crew"],
        layer: Layer::Fuselage,
    },
    Stage {
        name: "Propulsion",
        topic: "oml.propulsion",
        groups: &["Rotors"],
        keys: &["engine", "nacelle", "inlet", "rotor", "propeller", "disk"],
        layer: Layer::Propulsion,
    },
    Stage {
        name: "Gear",
        topic: "oml.gear",
        groups: &["Gear"],
        keys: &["gear", "tipback", "overturn", "tail strike", "tire"],
        layer: Layer::Gear,
    },
    Stage {
        name: "Internal and CG",
        topic: "oml.balance",
        groups: &["Balance", "Fuel"],
        keys: &["cg", "fuel", "margin", "balance", "neutral"],
        layer: Layer::Internal,
    },
    Stage {
        name: "Area rule",
        topic: "oml.area_rule",
        groups: &[],
        keys: &["area rule", "area-rule", "waist"],
        layer: Layer::Internal,
    },
    Stage {
        name: "OML",
        topic: "oml.layout",
        groups: &[],
        keys: &[],
        layer: Layer::Internal,
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Automatic,
    Guided,
}

// ---------------------------------------------------------------------------------------------
// Exports: one table row per format. Merging another branch's exporter (STEP, IGES, ...) is one
// line here plus its `use`.
// ---------------------------------------------------------------------------------------------

pub struct ExportFmt {
    pub label: &'static str,
    pub ext: &'static str,
    pub hint: &'static str,
    pub build: fn(&Design, Paper, bool) -> Result<Vec<u8>, String>,
}

pub const EXPORTS: &[ExportFmt] = &[
    ExportFmt {
        label: "STL mesh",
        ext: "stl",
        hint: "binary triangle mesh of the whole airframe",
        build: |d, _, _| Ok(stl::binary(&d.airframe, true, true)),
    },
    ExportFmt {
        label: "STEP solid model",
        ext: "step",
        hint: "AP214 B-rep for CAD (fuselage, wing, tails, nacelles, gear)",
        build: |d, _, _| Ok(step::step(&d.airframe, true, true).into_bytes()),
    },
    ExportFmt {
        label: "IGES surfaces",
        ext: "igs",
        hint: "IGES 5.3 surface model for older CAD and CFD meshers",
        build: |d, _, _| Ok(iges::iges(&d.airframe, true, true).into_bytes()),
    },
    ExportFmt {
        label: "SVG three-view",
        ext: "svg",
        hint: "A3 drawing with CG, neutral point and dimensions",
        build: |d, paper, dark_app| {
            let dark = paper.is_dark(dark_app);
            let o = svg::Options {
                theme: if dark {
                    svg::Theme::Dark
                } else {
                    svg::Theme::Light
                },
                ..Default::default()
            };
            Ok(svg::drawing(d, &o).into_bytes())
        },
    },
    ExportFmt {
        label: "OpenVSP script",
        ext: "vspscript",
        hint: "rebuilds the airframe in OpenVSP (not run in CI)",
        build: |d, _, _| Ok(vsp::script(&d.airframe).into_bytes()),
    },
];

fn slug(s: &str) -> String {
    let mut o: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while o.contains("--") {
        o = o.replace("--", "-");
    }
    let o = o.trim_matches('-').to_string();
    if o.is_empty() {
        "airframe".into()
    } else {
        o
    }
}

/// Write the ticked formats into `dir`; returns the files written.
pub fn write_exports(
    d: &Design,
    sel: &[bool],
    dir: &std::path::Path,
    paper: Paper,
    dark_app: bool,
    meta: &ExportMeta,
) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let base = slug(&d.inputs.name);
    let mut out = Vec::new();
    for (f, on) in EXPORTS.iter().zip(sel) {
        if !*on {
            continue;
        }
        let bytes = (f.build)(d, paper, dark_app).map_err(|e| format!("{}: {e}", f.label))?;
        let bytes = meta.apply(f.ext, bytes);
        let p = dir.join(format!("{base}-oml.{}", f.ext));
        std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
        out.push(p);
    }
    let names: Vec<String> = out
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    let info = dir.join(format!("{base}-oml.export.json"));
    let text = meta.companion(&names, &acd_oml::validity::check(&d.airframe));
    std::fs::write(&info, text).map_err(|e| e.to_string())?;
    out.push(info);
    Ok(out)
}

type Outcome = Result<Vec<PathBuf>, String>;

struct Exporter {
    sel: Vec<bool>,
    dir: String,
    rx: Option<mpsc::Receiver<Outcome>>,
    outcome: Option<Outcome>,
}

impl Default for Exporter {
    fn default() -> Self {
        let base = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Exporter {
            sel: vec![true; EXPORTS.len()],
            dir: base.join("acd-oml").display().to_string(),
            rx: None,
            outcome: None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Stage bookkeeping (pure, tested).
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Plan {
    pub mode: Mode,
    /// The project's unit system, refreshed each frame.
    pub units: UnitSystem,
    pub overrides: Overrides,
    pub stage: usize,
    pub approved: [bool; N_STAGES],
}

impl Default for Plan {
    fn default() -> Self {
        Plan {
            mode: Mode::Automatic,
            units: UnitSystem::Si,
            overrides: Overrides::default(),
            stage: 0,
            approved: [false; N_STAGES],
        }
    }
}

impl Plan {
    /// Index of the first stage not yet approved (the furthest the stepper may jump to).
    pub fn reached(&self) -> usize {
        self.approved
            .iter()
            .position(|a| !a)
            .unwrap_or(N_STAGES - 1)
    }
    pub fn approve(&mut self) {
        self.approved[self.stage] = true;
        self.stage = (self.stage + 1).min(N_STAGES - 1);
    }
    pub fn goto(&mut self, s: usize) {
        if s <= self.reached() {
            self.stage = s;
        }
    }
    /// Re-opening an earlier stage invalidates the approvals after it.
    pub fn reopen(&mut self, s: usize) {
        for a in self.approved.iter_mut().skip(s) {
            *a = false;
        }
        self.stage = s;
    }
    /// Layers drawn on the canvas: everything in automatic mode, up to the current stage in guided.
    pub fn visible(&self, layer: Layer) -> bool {
        match self.mode {
            Mode::Automatic => true,
            Mode::Guided => STAGES[..=self.stage].iter().any(|s| s.layer == layer),
        }
    }
}

/// Fingerprint of everything the design depends on; a change posts a new request.
pub fn fingerprint(ctx: &Ctx, o: &Overrides) -> Option<String> {
    let d = ctx.solution?.design.as_ref()?;
    Some(format!(
        "{}|{}|{:.6}|{:.6}|{:.6}|{}|{:?}|{}|{}",
        ctx.project.name,
        serde_json::to_string(o).unwrap_or_default(),
        d.sized.w0,
        d.wing_area,
        d.installed,
        ctx.project.layout.kind as u8,
        ctx.project.layout.lift_system,
        // The blades are read relative to the project folder.
        ctx.project_path
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        // The builder's components replace the automatic geometry.
        ctx.project
            .configuration
            .as_ref()
            .map(|c| c.to_string())
            .unwrap_or_default(),
    ))
}

pub struct State {
    plan: Plan,
    paper: Paper,
    opts: ViewOpts,
    worker: Option<OmlWorker>,
    generation: u64,
    fp: String,
    design: Option<Box<Design>>,
    issues: Vec<MeshIssue>,
    infeasible: bool,
    pending: bool,
    last_ms: f64,
    result_at: f64,
    exporter: Exporter,
    /// The project's `[oml]` value as last read or written (None until the first frame).
    synced: Option<Option<toml::Value>>,
    /// Encoded overrides at that point; a difference means the user edited them.
    baseline: Option<toml::Value>,
}

impl Default for State {
    fn default() -> Self {
        let mut plan = Plan::default();
        // Screenshot and test aids: ACD_OML_MODE=guided, ACD_OML_STAGE=<0..7>.
        if std::env::var("ACD_OML_MODE").as_deref() == Ok("guided") {
            plan.mode = Mode::Guided;
            if let Some(n) = std::env::var("ACD_OML_STAGE")
                .ok()
                .and_then(|s| s.parse::<usize>().ok())
            {
                let n = n.min(N_STAGES - 1);
                for a in plan.approved.iter_mut().take(n) {
                    *a = true;
                }
                plan.stage = n;
            }
        }
        let paper = match std::env::var("ACD_OML_PAPER").as_deref() {
            Ok("light") => Paper::Light,
            Ok("dark") => Paper::Dark,
            _ => Paper::Follow,
        };
        State {
            plan,
            paper,
            opts: ViewOpts::default(),
            worker: None,
            generation: 0,
            fp: String::new(),
            design: None,
            issues: Vec::new(),
            infeasible: false,
            pending: false,
            last_ms: 0.0,
            result_at: f64::NEG_INFINITY,
            exporter: Exporter::default(),
            synced: None,
            baseline: None,
        }
    }
}

impl State {
    fn poll(&mut self, now: f64) {
        let Some(w) = &self.worker else { return };
        while let Ok(r) = w.rx.try_recv() {
            if r.generation == self.generation {
                self.infeasible = r.design.is_none();
                self.design = r.design;
                self.issues = r.issues;
                self.last_ms = r.elapsed.as_secs_f64() * 1e3;
                self.pending = false;
                self.result_at = now;
            }
        }
        if let Some(rx) = &self.exporter.rx {
            match rx.try_recv() {
                Ok(o) => {
                    self.exporter.outcome = Some(o);
                    self.exporter.rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.exporter.outcome = Some(Err("export thread stopped unexpectedly".into()));
                    self.exporter.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    fn request(&mut self, ctx: &Ctx) {
        let (Some(fp), Some(sol)) = (fingerprint(ctx, &self.plan.overrides), ctx.solution) else {
            return;
        };
        if fp == self.fp {
            return;
        }
        let w = self
            .worker
            .get_or_insert_with(|| OmlWorker::spawn(ctx.egui.clone()));
        self.generation += 1;
        self.fp = fp;
        self.pending = true;
        w.post(OmlRequest {
            generation: self.generation,
            project: ctx.project.clone(),
            solution: sol.clone(),
            overrides: self.plan.overrides.clone(),
            base_dir: ctx
                .project_path
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf()),
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Report helpers.
// ---------------------------------------------------------------------------------------------

fn line_val(d: &Design, group: &str, name: &str) -> Option<f64> {
    d.report
        .lines
        .iter()
        .find(|l| l.group == group && l.name == name)
        .map(|l| l.value)
}

fn fmt_v(v: f64) -> String {
    if v.abs() >= 1000.0 {
        theme::group_thousands(&format!("{v:.0}"))
    } else if v.abs() >= 100.0 {
        format!("{v:.1}")
    } else if v.abs() >= 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

pub fn note_stage(note: &str) -> usize {
    let n = note.to_lowercase();
    STAGES
        .iter()
        .position(|s| s.keys.iter().any(|k| n.contains(k)))
        .unwrap_or(N_STAGES - 1)
}

fn summary(d: &Design, stage: usize, u: UnitSystem) -> String {
    let g = |grp: &str, n: &str| line_val(d, grp, n);
    match stage {
        0 => match (g("Wing", "Aspect ratio"), g("Wing", "Quarter-chord sweep")) {
            (Some(a), Some(s)) => format!("AR {a:.1}, sweep {s:.0} deg"),
            _ => String::new(),
        },
        1 => match (
            g("Tail", "Horizontal volume coefficient"),
            g("Tail", "Vertical volume coefficient"),
        ) {
            (Some(h), Some(v)) => format!("Cht {h:.2}, Cvt {v:.3}"),
            _ => String::new(),
        },
        2 => match (g("Fuselage", "Length"), g("Fuselage", "Max width")) {
            (Some(l), Some(w)) => {
                let (l, lu) = in_units(u, l, "m");
                let (w, wu) = in_units(u, w, "m");
                format!("{l:.1} {lu} long, {w:.2} {wu} wide")
            }
            _ => String::new(),
        },
        3 => {
            let n = d.inputs.n_engines();
            let r = d.airframe.rotors.len();
            if r > 0 {
                format!("{n} engine(s), {r} rotors")
            } else {
                format!("{n} engine(s)")
            }
        }
        4 => match (g("Gear", "Nose load (aft CG)"), g("Gear", "Tipback margin")) {
            (Some(n), Some(t)) => format!("nose {n:.0} %, tipback {t:.0} deg"),
            _ => String::new(),
        },
        5 => format!(
            "SM {:.1} % MAC, fuel {}",
            d.report.stability.margin_aft * 100.0,
            if d.report.fuel.ok { "fits" } else { "short" }
        ),
        6 => match &d.report.area_rule {
            Some(a) if a.applied => format!("waisted to {:.0} %", a.waist_min_scale * 100.0),
            Some(_) => "checked, no waisting".into(),
            None => "not applied".into(),
        },
        _ => {
            let e = d.report.extents;
            let (k, lu) = in_units(u, 1.0, "m");
            format!("{:.1} x {:.1} x {:.1} {lu}", e.0 * k, e.1 * k, e.2 * k)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Override editors.
// ---------------------------------------------------------------------------------------------

fn row_label(ui: &mut egui::Ui, label: &str) {
    ui.allocate_ui_with_layout(
        vec2(112.0, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| ui.add(egui::Label::new(label).truncate()),
    );
}

/// Optional numeric override: shows the automatic value until the user sets one.
#[allow(clippy::too_many_arguments)]
fn num_row(
    ui: &mut egui::Ui,
    label: &str,
    topic: &str,
    val: &mut Option<f64>,
    auto: Option<f64>,
    range: std::ops::RangeInclusive<f64>,
    scale: f64,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = 92.0;
        row_label(ui, label);
        help::tip(ui, topic);
        match val {
            Some(v) => {
                let mut shown = *v * scale;
                let (lo, hi) = (*range.start() * scale, *range.end() * scale);
                let r = ui.add(
                    egui::Slider::new(&mut shown, lo..=hi)
                        .suffix(suffix)
                        .clamping(egui::SliderClamping::Always),
                );
                if r.changed() {
                    *v = shown / scale;
                    changed = true;
                }
                if ui
                    .small_button("auto")
                    .on_hover_text("Go back to the automatic value")
                    .clicked()
                {
                    *val = None;
                    changed = true;
                }
            }
            None => {
                let a = auto.map_or("-".to_string(), |a| format!("{:.3}", a * scale));
                ui.label(RichText::new(format!("auto {a}{suffix}")).weak());
                if ui
                    .small_button("set")
                    .on_hover_text("Take the automatic value as a starting point and edit it")
                    .clicked()
                {
                    *val = Some(
                        auto.unwrap_or(*range.start())
                            .clamp(*range.start(), *range.end()),
                    );
                    changed = true;
                }
            }
        }
    });
    changed
}

fn count_row(
    ui: &mut egui::Ui,
    label: &str,
    topic: &str,
    val: &mut Option<u32>,
    auto: Option<f64>,
    range: std::ops::RangeInclusive<u32>,
) -> bool {
    let mut f = val.map(|v| v as f64);
    let ch = num_row(
        ui,
        label,
        topic,
        &mut f,
        auto,
        *range.start() as f64..=*range.end() as f64,
        1.0,
        "",
    );
    if ch {
        *val = f.map(|v| v.round() as u32);
    }
    ch
}

fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    topic: &str,
    val: &mut Option<T>,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        row_label(ui, label);
        help::tip(ui, topic);
        let cur = options
            .iter()
            .find(|(v, _)| Some(*v) == *val)
            .map_or("auto", |o| o.1);
        egui::ComboBox::from_id_salt(("oml-choice", label))
            .selected_text(cur)
            .width(120.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(val.is_none(), "auto").clicked() {
                    *val = None;
                    changed = true;
                }
                for (v, name) in options {
                    if ui.selectable_label(*val == Some(*v), *name).clicked() {
                        *val = Some(*v);
                        changed = true;
                    }
                }
            });
    });
    changed
}

fn stage_editor(
    ui: &mut egui::Ui,
    stage: usize,
    o: &mut Overrides,
    d: Option<&Design>,
    u: UnitSystem,
) -> bool {
    // Sliders hold SI values and are shown scaled into the project's units.
    let (len_k, len_u) = in_units(u, 1.0, "m");
    let len_u = format!(" {len_u}");
    let (den_k, den_u) = in_units(u, 1.0, "kg/m3");
    let den_u = format!(" {den_u}");
    let auto = |g: &str, n: &str| d.and_then(|d| line_val(d, g, n));
    let mut c = false;
    match stage {
        0 => {
            c |= num_row(
                ui,
                "Aspect ratio",
                "oml.aspect_ratio",
                &mut o.aspect_ratio,
                auto("Wing", "Aspect ratio"),
                2.0..=30.0,
                1.0,
                "",
            );
            c |= num_row(
                ui,
                "Taper ratio",
                "oml.taper",
                &mut o.taper,
                auto("Wing", "Taper ratio"),
                0.1..=1.0,
                1.0,
                "",
            );
            c |= num_row(
                ui,
                "Sweep (c/4)",
                "oml.sweep",
                &mut o.sweep_deg,
                auto("Wing", "Quarter-chord sweep"),
                -30.0..=70.0,
                1.0,
                " deg",
            );
            c |= num_row(
                ui,
                "Mean t/c",
                "oml.tc",
                &mut o.tc,
                auto("Wing", "Mean t/c"),
                0.03..=0.2,
                100.0,
                " %",
            );
            c |= num_row(
                ui,
                "Tip twist",
                "oml.twist",
                &mut o.twist_deg,
                auto("Wing", "Twist (tip)"),
                -8.0..=3.0,
                1.0,
                " deg",
            );
            c |= num_row(
                ui,
                "Dihedral",
                "oml.dihedral",
                &mut o.dihedral_deg,
                auto("Wing", "Dihedral"),
                -10.0..=15.0,
                1.0,
                " deg",
            );
            c |= choice_row(
                ui,
                "Wing position",
                "oml.wing_position",
                &mut o.wing_position,
                &[
                    (WingPos::High, "high"),
                    (WingPos::Mid, "mid"),
                    (WingPos::Low, "low"),
                ],
            );
        }
        1 => {
            c |= choice_row(
                ui,
                "Tail type",
                "oml.tail_type",
                &mut o.tail,
                &[
                    (TailKind::Conventional, "conventional"),
                    (TailKind::TTail, "T-tail"),
                    (TailKind::VTail, "V-tail"),
                    (TailKind::TwinFin, "twin fin"),
                    (TailKind::None, "none"),
                ],
            );
            c |= num_row(
                ui,
                "H-tail volume",
                "oml.tail_volume",
                &mut o.horizontal_tail_volume,
                auto("Tail", "Horizontal volume coefficient"),
                0.1..=1.5,
                1.0,
                "",
            );
            c |= num_row(
                ui,
                "V-tail volume",
                "oml.tail_volume",
                &mut o.vertical_tail_volume,
                auto("Tail", "Vertical volume coefficient"),
                0.01..=0.15,
                1.0,
                "",
            );
            c |= count_row(
                ui,
                "Vertical tails",
                "oml.tail_type",
                &mut o.n_vertical_tails,
                None,
                1..=2,
            );
        }
        2 => {
            c |= num_row(
                ui,
                "Length",
                "oml.fuselage_length",
                &mut o.fuselage_length,
                auto("Fuselage", "Length"),
                2.0..=80.0,
                len_k,
                &len_u,
            );
            c |= num_row(
                ui,
                "Fineness",
                "oml.fineness",
                &mut o.fineness,
                d.map(|d| d.inputs.class.fineness()),
                4.0..=14.0,
                1.0,
                "",
            );
            c |= count_row(ui, "Crew", "oml.crew", &mut o.crew, None, 0..=6);
            c |= count_row(
                ui,
                "Passengers",
                "oml.crew",
                &mut o.passengers,
                None,
                0..=400,
            );
            c |= num_row(
                ui,
                "Payload density",
                "oml.payload_density",
                &mut o.payload_density,
                None,
                50.0..=1500.0,
                den_k,
                &den_u,
            );
        }
        3 => {
            c |= choice_row(
                ui,
                "Engine mount",
                "oml.engine_mount",
                &mut o.engine_mount,
                &[
                    (EngineMount::Buried, "buried"),
                    (EngineMount::WingPods, "wing pods"),
                    (EngineMount::AftFuselage, "aft fuselage"),
                    (EngineMount::Nose, "nose tractor"),
                    (EngineMount::WingTractor, "wing tractor"),
                    (EngineMount::Pusher, "pusher"),
                ],
            );
            c |= count_row(
                ui,
                "Engines",
                "oml.engine_mount",
                &mut o.n_engines,
                d.map(|d| d.inputs.n_engines() as f64),
                1..=6,
            );
            c |= count_row(
                ui,
                "Rotors",
                "oml.propulsion",
                &mut o.n_rotors,
                d.map(|d| d.airframe.rotors.len() as f64),
                2..=12,
            );
        }
        4 => {
            c |= choice_row(
                ui,
                "Gear layout",
                "oml.gear",
                &mut o.taildragger,
                &[(false, "tricycle"), (true, "taildragger")],
            );
        }
        5 => {
            c |= num_row(
                ui,
                "Static margin",
                "oml.balance",
                &mut o.static_margin,
                auto("Balance", "Static margin (aft CG)").map(|v| v / 100.0),
                -0.05..=0.35,
                100.0,
                " % MAC",
            );
        }
        6 => {
            c |= choice_row(
                ui,
                "Area rule",
                "oml.area_rule",
                &mut o.area_rule,
                &[(true, "waist the fuselage"), (false, "off")],
            );
        }
        _ => {
            c |= num_row(
                ui,
                "Front wing share",
                "oml.layout",
                &mut o.front_area_fraction,
                None,
                0.05..=0.6,
                100.0,
                " %",
            );
        }
    }
    c
}

// ---------------------------------------------------------------------------------------------
// Left column: mode, stepper, stage bodies.
// ---------------------------------------------------------------------------------------------

fn stage_body(ui: &mut egui::Ui, plan: &mut Plan, s: usize, d: Option<&Design>) -> bool {
    let mut ch = false;
    let Some(dd) = d else {
        ui.label(RichText::new("Computing…").weak());
        return false;
    };
    // Results with their sources.
    let lines: Vec<_> = dd
        .report
        .lines
        .iter()
        .filter(|l| STAGES[s].groups.contains(&l.group.as_str()))
        .collect();
    if s == 3 {
        ui.label(RichText::new(format!(
            "{} engine(s), {} rotor disk(s)",
            dd.inputs.n_engines(),
            dd.airframe.rotors.len()
        )));
    }
    if s == 6 {
        match &dd.report.area_rule {
            Some(a) => {
                let (vol, vu) = in_units(plan.units, a.volume, "m3");
                let (len, lu) = in_units(plan.units, a.length, "m");
                ui.label(format!(
                    "Volume {vol:.2} {vu} over {len:.1} {lu}; area deviates {:.1} % of peak from the ideal.",
                    a.deviation * 100.0
                ));
                ui.label(
                    RichText::new(if a.applied {
                        format!(
                            "Fuselage waisted down to {:.0} % of its section.",
                            a.waist_min_scale * 100.0
                        )
                    } else {
                        "No waisting applied.".to_string()
                    })
                    .weak(),
                );
            }
            None => {
                ui.label(RichText::new("Not applied: subsonic design. Switch it on below to see the area distribution.").weak());
            }
        }
    }
    if !lines.is_empty() {
        // Name and value on one row, the source in small print under it.
        egui::Grid::new(("oml-lines", s))
            .num_columns(2)
            .spacing([8.0, 0.0])
            .min_col_width(150.0)
            .show(ui, |ui| {
                for l in lines {
                    let (v, unit) = in_units(plan.units, l.value, &l.unit);
                    ui.label(&l.name);
                    ui.label(RichText::new(format!("{} {unit}", fmt_v(v))).strong());
                    ui.end_row();
                    ui.label(
                        RichText::new(format!("source: {}", l.source))
                            .small()
                            .weak(),
                    );
                    ui.label("");
                    ui.end_row();
                }
            });
    }
    let notes: Vec<&String> = dd
        .report
        .notes
        .iter()
        .filter(|n| note_stage(n) == s)
        .collect();
    for n in notes {
        ui.label(RichText::new(n).small().color(theme::pal(ui.ctx()).warn));
    }
    ui.add_space(4.0);
    theme::card_title(ui, "Your choices");
    ch |= stage_editor(ui, s, &mut plan.overrides, d, plan.units);
    if plan.mode == Mode::Guided {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if s > 0 && ui.button("Back").clicked() {
                plan.reopen(s - 1);
            }
            let last = s == N_STAGES - 1;
            let label = if last {
                "Approve layout"
            } else {
                "Approve and continue"
            };
            if ui
                .add(
                    egui::Button::new(label).fill(theme::pal(ui.ctx()).accent.gamma_multiply(0.35)),
                )
                .clicked()
            {
                plan.approve();
            }
        });
    }
    ch
}

fn stage_header(ui: &mut egui::Ui, i: usize, plan: &Plan, d: Option<&Design>) -> egui::Response {
    let p = theme::pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let cur = plan.mode == Mode::Guided && plan.stage == i;
    let done = plan.mode == Mode::Guided && plan.approved[i];
    let hov = ui
        .ctx()
        .animate_bool_with_time(egui::Id::new(("oml-st-h", i)), resp.hovered(), 0.12);
    let cur_k = ui
        .ctx()
        .animate_bool_with_time(egui::Id::new(("oml-st-c", i)), cur, 0.18);
    let done_k = ui
        .ctx()
        .animate_bool_with_time(egui::Id::new(("oml-st-d", i)), done, 0.18);
    let pt = ui.painter();
    pt.rect_filled(
        rect,
        6.0,
        p.card_hover.gamma_multiply(hov * 0.8 + cur_k * 0.6),
    );
    let c = Pos2::new(rect.left() + 16.0, rect.center().y);
    let fill = p.border.lerp_to_gamma(p.accent, cur_k.max(done_k));
    pt.circle_filled(c, 9.0, fill);
    if done {
        let w = Stroke::new(1.8_f32, Color32::WHITE);
        pt.line_segment([c + vec2(-4.0, 0.0), c + vec2(-1.2, 3.2)], w);
        pt.line_segment([c + vec2(-1.2, 3.2), c + vec2(4.2, -3.2)], w);
    } else {
        pt.text(
            c,
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            FontId::proportional(11.0),
            if cur { Color32::WHITE } else { p.dim },
        );
    }
    pt.text(
        Pos2::new(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        STAGES[i].name,
        FontId::proportional(13.5),
        p.text,
    );
    if let Some(d) = d {
        let s = summary(d, i, plan.units);
        let g = pt.layout_no_wrap(s, FontId::proportional(11.0), p.dim);
        if g.size().x < rect.width() - 150.0 {
            pt.galley(
                Pos2::new(
                    rect.right() - g.size().x - 6.0,
                    rect.center().y - g.size().y / 2.0,
                ),
                g,
                p.dim,
            );
        }
    }
    resp
}

#[allow(clippy::needless_range_loop)]
fn left(ui: &mut egui::Ui, plan: &mut Plan, d: Option<&Design>) -> bool {
    let mut ch = false;
    let p = theme::pal(ui.ctx());
    ui.horizontal(|ui| {
        for (m, l) in [(Mode::Automatic, "Automatic"), (Mode::Guided, "Guided")] {
            let sel = plan.mode == m;
            if ui.selectable_label(sel, l).clicked() && !sel {
                plan.mode = m;
                if m == Mode::Guided {
                    plan.stage = plan.reached();
                }
            }
        }
        help::tip(ui, "oml.modes");
    });
    ui.label(
        RichText::new(match plan.mode {
            Mode::Automatic => "Everything is chosen from class tables and the sizing result. Open a stage to override a choice.",
            Mode::Guided => "Step through the layout. Each stage shows its result and sources; edit, then approve.",
        })
        .small()
        .weak(),
    );
    ui.horizontal(|ui| {
        ui.label("Class");
        let cur = plan
            .overrides
            .class
            .map_or("auto".to_string(), |c| c.label().to_string());
        egui::ComboBox::from_id_salt("oml-class")
            .selected_text(cur)
            .width(190.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(plan.overrides.class.is_none(), "auto")
                    .clicked()
                {
                    plan.overrides.class = None;
                    ch = true;
                }
                for c in acd_oml::AircraftClass::ALL {
                    if ui
                        .selectable_label(plan.overrides.class == Some(c), c.label())
                        .clicked()
                    {
                        plan.overrides.class = Some(c);
                        ch = true;
                    }
                }
            });
        help::tip(ui, "oml.class");
    });
    ui.add_space(4.0);
    for i in 0..N_STAGES {
        let open = match plan.mode {
            Mode::Guided => plan.stage == i,
            Mode::Automatic => ui
                .ctx()
                .data(|d| d.get_temp::<bool>(egui::Id::new(("oml-open", i))))
                .unwrap_or(false),
        };
        let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            egui::Id::new(("oml-stage", i)),
            false,
        );
        st.set_open(open);
        let resp = stage_header(ui, i, plan, d);
        if resp.clicked() {
            match plan.mode {
                Mode::Guided => {
                    if i <= plan.reached() {
                        plan.goto(i);
                    }
                }
                Mode::Automatic => ui
                    .ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new(("oml-open", i)), !open)),
            }
        }
        st.show_body_unindented(ui, |ui| {
            ui.indent(("oml-ind", i), |ui| {
                ui.horizontal(|ui| {
                    help::tip(ui, STAGES[i].topic);
                    ui.label(RichText::new("About this stage").small().weak());
                });
                ch |= stage_body(ui, plan, i, d);
                ui.add_space(6.0);
            });
        });
        st.store(ui.ctx());
    }
    let _ = p;
    if ui.small_button("Reset all overrides").clicked() {
        plan.overrides = Overrides::default();
        ch = true;
    }
    ch
}

// ---------------------------------------------------------------------------------------------
// Right/center: canvas and cards.
// ---------------------------------------------------------------------------------------------

fn chip(ui: &mut egui::Ui, label: &str, value: String, col: Option<Color32>) {
    let p = theme::pal(ui.ctx());
    // One widget drawn by hand: a Frame inside a wrapped row never wraps, so a chip squeezed against the
    // right edge used to break its text one character per line and stretch the whole row.
    let small = egui::TextStyle::Small.resolve(ui.style());
    let body = egui::TextStyle::Body.resolve(ui.style());
    let g1 = ui.painter().layout_no_wrap(label.to_string(), small, p.dim);
    let g2 = ui
        .painter()
        .layout_no_wrap(value, body, col.unwrap_or(p.text));
    let (w, h) = (
        16.0 + g1.size().x + 6.0 + g2.size().x,
        g1.size().y.max(g2.size().y) + 8.0,
    );
    let (r, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
    ui.painter().rect_filled(r, 6.0, p.card);
    ui.painter().rect_stroke(
        r,
        6.0,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    let y = r.center().y;
    ui.painter().galley(
        egui::pos2(r.left() + 8.0, y - g1.size().y / 2.0),
        g1.clone(),
        p.dim,
    );
    ui.painter().galley(
        egui::pos2(r.left() + 14.0 + g1.size().x, y - g2.size().y / 2.0),
        g2,
        p.text,
    );
}

fn card(ui: &mut egui::Ui, title: &str, topic: &str, body: impl FnOnce(&mut egui::Ui)) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, title);
            help::tip(ui, topic);
        });
        body(ui);
    });
    ui.add_space(8.0);
}

fn badge(ui: &mut egui::Ui, ok: bool, yes: &str, no: &str) {
    let p = theme::pal(ui.ctx());
    let col = if ok { p.good } else { p.bad };
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 4.5, col);
        ui.label(RichText::new(if ok { yes } else { no }).strong().color(col));
    });
}

fn sm_gauge(ui: &mut egui::Ui, d: &Design) {
    let p = theme::pal(ui.ctx());
    let s = &d.report.stability;
    let (aft, fwd, tgt) = (
        s.margin_aft * 100.0,
        s.margin_fwd * 100.0,
        s.target_margin * 100.0,
    );
    let (lo, hi) = (-5.0f32, 35.0f32);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
    let bar = Rect::from_min_max(
        Pos2::new(rect.left() + 4.0, rect.top() + 18.0),
        Pos2::new(rect.right() - 4.0, rect.top() + 30.0),
    );
    let x = |v: f32| bar.left() + (v.clamp(lo, hi) - lo) / (hi - lo) * bar.width();
    let pt = ui.painter();
    let zone = |a: f32, b: f32, c: Color32| {
        Rect::from_min_max(Pos2::new(x(a), bar.top()), Pos2::new(x(b), bar.bottom()))
            .pipe(|r| pt.rect_filled(r, 0.0, c.gamma_multiply(0.45)))
    };
    zone(lo, 0.0, p.bad);
    zone(0.0, tgt as f32, p.warn);
    zone(tgt as f32, hi, p.good);
    let ctx = ui.ctx().clone();
    let xa = ctx.animate_value_with_time(egui::Id::new("oml-sm-aft"), x(aft as f32), 0.25);
    let xf = ctx.animate_value_with_time(egui::Id::new("oml-sm-fwd"), x(fwd as f32), 0.25);
    pt.line_segment(
        [
            Pos2::new(x(tgt as f32), bar.top() - 4.0),
            Pos2::new(x(tgt as f32), bar.bottom() + 4.0),
        ],
        Stroke::new(1.5_f32, p.text),
    );
    pt.text(
        Pos2::new(x(tgt as f32), rect.top() + 8.0),
        Align2::CENTER_CENTER,
        format!("target {tgt:.0} %"),
        FontId::proportional(10.5),
        p.dim,
    );
    for (xx, lab, col) in [(xa, "aft", p.accent), (xf, "fwd", p.dim)] {
        theme::triangle(ui, Pos2::new(xx, bar.bottom() + 7.0), true, 6.0, col);
        pt.text(
            Pos2::new(xx, bar.bottom() + 17.0),
            Align2::CENTER_CENTER,
            lab,
            FontId::proportional(10.5),
            col,
        );
    }
    ui.horizontal(|ui| {
        ui.label(format!("Aft CG {aft:.1} % MAC, forward CG {fwd:.1} % MAC"));
    });
    let (txt, ok) = if aft < 0.0 {
        ("Unstable at aft CG", false)
    } else if aft + 0.5 < tgt {
        ("Below target margin", false)
    } else {
        ("Stable, meets the target", true)
    };
    badge(ui, ok, txt, txt);
}

trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for T {}

fn cg_table(ui: &mut egui::Ui, d: &Design, u: UnitSystem) {
    let (lk, lu) = in_units(u, 1.0, "m");
    let (mk, mu) = in_units(u, 1.0, "kg");
    let cases = &d.report.cg_cases;
    let xmin = cases.iter().map(|c| c.x_cg).fold(f64::MAX, f64::min);
    let xmax = cases.iter().map(|c| c.x_cg).fold(f64::MIN, f64::max);
    ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
    egui::Grid::new("oml-cg")
        .striped(true)
        .spacing([10.0, 2.0])
        .show(ui, |ui| {
            let (mass, x) = (format!("Mass {mu}"), format!("x {lu}"));
            for h in ["Case", mass.as_str(), x.as_str(), "% MAC", "SM %"] {
                ui.label(RichText::new(h).small().weak());
            }
            ui.end_row();
            for c in cases {
                let ext = (c.x_cg - xmin).abs() < 1e-9 || (c.x_cg - xmax).abs() < 1e-9;
                let t = |s: String| {
                    if ext {
                        RichText::new(s).strong()
                    } else {
                        RichText::new(s)
                    }
                };
                ui.label(t(c.name.clone()));
                ui.label(t(theme::group_thousands(&format!("{:.0}", c.mass * mk))));
                ui.label(t(format!("{:.2}", c.x_cg * lk)));
                ui.label(t(format!("{:.1}", c.pct_mac)));
                ui.label(t(format!("{:.1}", c.static_margin * 100.0)));
                ui.end_row();
            }
        });
    ui.label(
        RichText::new("Bold rows are the forward and aft limits.")
            .small()
            .weak(),
    );
}

fn bar(ui: &mut egui::Ui, label: &str, used: f64, cap: f64, id: &str, u: UnitSystem) {
    let p = theme::pal(ui.ctx());
    let (k, vu) = in_units(u, 1.0, "m3");
    ui.label(RichText::new(format!("{label}: {:.2} of {:.2} {vu}", used * k, cap * k)).small());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    let f = if cap > 1e-9 {
        (used / cap).clamp(0.0, 1.2) as f32
    } else {
        0.0
    };
    let f = ui
        .ctx()
        .animate_value_with_time(egui::Id::new(("oml-bar", id)), f, 0.25);
    ui.painter().rect_filled(rect, 4.0, p.border);
    let w = rect.width() * (f / 1.2);
    ui.painter().rect_filled(
        Rect::from_min_size(rect.min, vec2(w, rect.height())),
        4.0,
        if f > 1.0 { p.bad } else { p.accent },
    );
    let xm = rect.left() + rect.width() / 1.2;
    ui.painter().line_segment(
        [
            Pos2::new(xm, rect.top() - 2.0),
            Pos2::new(xm, rect.bottom() + 2.0),
        ],
        Stroke::new(1.0_f32, p.text),
    );
}

fn fuel_card(ui: &mut egui::Ui, d: &Design, u: UnitSystem) {
    let f = &d.report.fuel;
    bar(ui, "Wing tanks", f.wing_m3, f.wing_capacity_m3, "w", u);
    if f.fuselage_capacity_m3 > 0.0 || f.fuselage_m3 > 0.0 {
        bar(
            ui,
            "Fuselage",
            f.fuselage_m3,
            f.fuselage_capacity_m3,
            "f",
            u,
        );
    }
    let (req, vu) = in_units(u, f.required_m3, "m3");
    ui.label(format!(
        "Required {req:.2} {vu} (mass over density, plus 3 %)"
    ));
    badge(ui, f.ok, "Fuel fits", "Fuel does not fit");
}

fn gear_card(ui: &mut egui::Ui, d: &Design, u: UnitSystem) {
    let g = &d.report.gear;
    ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
    let p = theme::pal(ui.ctx());
    egui::Grid::new("oml-gear")
        .striped(true)
        .spacing([8.0, 2.0])
        .show(ui, |ui| {
            for h in ["Check", "Value", "Limit", "Margin", "", "Source"] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for i in &g.items {
                ui.label(&i.item);
                let (value, unit) = in_units(u, i.value, &i.unit);
                let (limit, _) = in_units(u, i.limit, &i.unit);
                let (margin, _) = in_units(u, i.margin, &i.unit);
                ui.label(RichText::new(format!("{value:.2} {unit}")).strong());
                ui.label(format!("{} {limit:.2}", i.sense));
                ui.label(format!("{margin:+.2}"));
                ui.label(
                    RichText::new(if i.pass {
                        "ok"
                    } else if i.infeasible {
                        "infeasible"
                    } else {
                        "FAIL"
                    })
                    .strong()
                    .color(if i.pass {
                        p.good
                    } else if i.infeasible {
                        p.warn
                    } else {
                        p.bad
                    }),
                );
                let src = if i.rule_of_thumb && !i.source.contains("rule of thumb") {
                    format!("{} (rule of thumb)", i.source)
                } else {
                    i.source.clone()
                };
                ui.label(RichText::new(src).small().weak());
                ui.end_row();
            }
        });
    let (k, lu) = in_units(u, 1.0, "m");
    ui.label(
        RichText::new(format!(
            "Wheelbase {:.2} {lu}, track {:.2} {lu}, strut {:.2} {lu}, bank angle {:.0} deg",
            g.wheelbase * k,
            g.track * k,
            g.height * k,
            g.bank_deg
        ))
        .small()
        .weak(),
    );
    for f in &g.fixes {
        let (from, unit) = in_units(u, f.from, &f.unit);
        let (to, _) = in_units(u, f.to, &f.unit);
        ui.label(
            RichText::new(format!(
                "Fixed: {} {:.2} to {:.2} {} ({})",
                f.change.to_lowercase(),
                from,
                to,
                unit,
                f.reason
            ))
            .small()
            .weak(),
        );
    }
    badge(ui, g.ok, "Gear checks pass", "Gear check failed");
}

fn area_card(ui: &mut egui::Ui, d: &Design, u: UnitSystem) {
    let Some(a) = &d.report.area_rule else {
        ui.label(RichText::new("Not applied (design Mach below 0.95). Turn it on in the Area rule stage to see the distribution.").weak());
        return;
    };
    use egui_plot::{Legend, Line, PlotPoints};
    let (lk, lu) = in_units(u, 1.0, "m");
    let (ak, au) = in_units(u, 1.0, "m2");
    let pts = |y: &Vec<f64>| -> PlotPoints<'_> {
        a.x.iter().zip(y).map(|(x, y)| [x * lk, y * ak]).collect()
    };
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("oml-area")
            .height(150.0)
            .legend(Legend::default())
            .x_axis_label(format!("x ({lu})"))
            .y_axis_label(format!("A ({au})"))
            .include_y(0.0)
            .allow_scroll(false)
            .allow_zoom(false)
            .show(ui, |pu| {
                pu.line(
                    Line::new("total", pts(&a.total))
                        .color(theme::series_color(0))
                        .width(2.0_f32),
                );
                pu.line(
                    Line::new("ideal (Sears-Haack)", pts(&a.ideal))
                        .color(theme::series_color(1))
                        .style(egui_plot::LineStyle::dashed_loose()),
                );
                pu.line(Line::new("fuselage", pts(&a.fuselage)).color(theme::series_color(2)));
            });
    });
    ui.label(
        RichText::new(format!(
            "Deviation {:.1} % of peak; ideal wave drag CDw {:.4}; {}",
            a.deviation * 100.0,
            a.ideal_cdw,
            if a.applied {
                format!("waisted to {:.0} %", a.waist_min_scale * 100.0)
            } else {
                "no waisting".into()
            }
        ))
        .small()
        .weak(),
    );
}

fn export_card(
    ex: &mut Exporter,
    ui: &mut egui::Ui,
    d: &Design,
    issues: &[MeshIssue],
    paper: Paper,
    dark_app: bool,
    project: &acd_core::Project,
) {
    let ctx = ui.ctx().clone();
    geometry_check(ui, issues);
    for (f, on) in EXPORTS.iter().zip(ex.sel.iter_mut()) {
        ui.checkbox(on, f.label).on_hover_text(f.hint);
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Output folder").small().weak());
    ui.add(egui::TextEdit::singleline(&mut ex.dir).desired_width(ui.available_width() - 80.0));
    #[cfg(windows)]
    if ui.button("Browse…").clicked() {
        if let Some(p) = rfd::FileDialog::new().pick_folder() {
            ex.dir = p.display().to_string();
        }
    }
    let busy = ex.rx.is_some();
    ui.horizontal(|ui| {
        let ok = ex.sel.iter().any(|s| *s) && !ex.dir.trim().is_empty() && !busy;
        if ui.add_enabled(ok, egui::Button::new("Export")).clicked() {
            let (tx, rx) = mpsc::channel();
            ex.rx = Some(rx);
            ex.outcome = None;
            let (dd, sel, dir) = (d.clone(), ex.sel.clone(), PathBuf::from(ex.dir.trim()));
            let meta = ExportMeta::of(project);
            crate::plat::spawn("oml-export", move || {
                let _ = tx.send(write_exports(&dd, &sel, &dir, paper, dark_app, &meta));
                ctx.request_repaint();
            });
        }
        if busy {
            ui.spinner();
        }
    });
    let p = theme::pal(ui.ctx());
    match &ex.outcome {
        Some(Ok(files)) => {
            ui.colored_label(p.good, format!("Wrote {} file(s):", files.len()));
            for f in files {
                ui.label(RichText::new(f.display().to_string()).monospace().small());
            }
        }
        Some(Err(e)) => {
            ui.colored_label(p.bad, format!("Error: {e}"));
        }
        None => {}
    }
}

/// The result of the geometry check, above the format ticks.
fn geometry_check(ui: &mut egui::Ui, issues: &[MeshIssue]) {
    let p = theme::pal(ui.ctx());
    if issues.is_empty() {
        ui.colored_label(
            p.good,
            "Geometry check passed: every part is a closed solid.",
        );
    } else {
        ui.colored_label(
            p.bad,
            format!("Geometry check found {} problem(s):", issues.len()),
        );
        for i in issues.iter().take(6) {
            ui.label(RichText::new(i.to_string()).small());
        }
        if issues.len() > 6 {
            let rest = format!(
                "{} more are listed in the .export.json file.",
                issues.len() - 6
            );
            ui.label(RichText::new(rest).small().weak());
        }
        ui.label(
            RichText::new("You can still export; CAD or CFD tools may reject these parts.")
                .small()
                .weak(),
        );
    }
    ui.add_space(4.0);
}

fn center(st: &mut State, ui: &mut egui::Ui, dark_app: bool, project: &acd_core::Project) {
    let p = theme::pal(ui.ctx());
    let now = ui.input(|i| i.time);
    let Some(d) = st.design.as_deref() else {
        if st.infeasible {
            ui.label("No feasible design point, so there is nothing to lay out.");
        } else {
            let w = ui.available_width();
            theme::skeleton(ui, vec2(w, 40.0));
            theme::skeleton(ui, vec2(w, 300.0));
        }
        return;
    };
    let guided = st.plan.mode == Mode::Guided;
    egui::ScrollArea::vertical()
        .id_salt("oml_center")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Key numbers.
            let e = d.report.extents;
            let s = &d.report.stability;
            ui.horizontal_wrapped(|ui| {
                let (k, lu) = in_units(st.plan.units, 1.0, "m");
                chip(ui, "Length", format!("{:.1} {lu}", e.0 * k), None);
                chip(ui, "Span", format!("{:.1} {lu}", e.1 * k), None);
                chip(ui, "Height", format!("{:.1} {lu}", e.2 * k), None);
                if let Some(a) = line_val(d, "Wing", "Aspect ratio") {
                    chip(ui, "Wing AR", format!("{a:.1}"), None);
                }
                chip(
                    ui,
                    "Takeoff mass",
                    {
                        let (w0, mu) = in_units(st.plan.units, d.inputs.w0, "kg");
                        format!("{} {mu}", theme::group_thousands(&format!("{w0:.0}")))
                    },
                    None,
                );
                let col = if s.margin_aft < 0.0 {
                    p.bad
                } else if s.margin_aft + 0.005 < s.target_margin {
                    p.warn
                } else {
                    p.good
                };
                chip(
                    ui,
                    "Static margin",
                    format!("{:.1} % MAC", s.margin_aft * 100.0),
                    Some(col),
                );
                chip(ui, "Airfoil", d.report.wing_airfoil.clone(), None);
            });
            ui.add_space(4.0);
            // Canvas controls.
            ui.horizontal_wrapped(|ui| {
                theme::card_title(ui, "Three-view");
                help::tip(ui, "oml.canvas");
                ui.separator();
                let lbl = match st.paper {
                    Paper::Follow => "Paper: app theme",
                    Paper::Light => "Paper: light",
                    Paper::Dark => "Paper: dark",
                };
                if ui
                    .button(lbl)
                    .on_hover_text("Theme of the drawing and of the SVG export")
                    .clicked()
                {
                    st.paper = st.paper.next();
                }
                ui.checkbox(&mut st.opts.compartments, "Compartments");
                ui.checkbox(&mut st.opts.marks, "CG and neutral point");
                ui.checkbox(&mut st.opts.dims, "Dimensions");
                if st.pending {
                    ui.spinner();
                } else {
                    ui.label(
                        RichText::new(format!("{:.0} ms", st.last_ms))
                            .small()
                            .weak(),
                    );
                }
            });
            let h = (ui.available_width() / 1.75).clamp(260.0, 470.0);
            let fresh = theme::ease_out_cubic((now - st.result_at) / 0.25) as f32;
            if fresh < 1.0 {
                ui.ctx().request_repaint();
            }
            let plan = &st.plan;
            view::three_view(
                ui,
                d,
                st.paper.is_dark(dark_app),
                &st.opts,
                0.55 + 0.45 * fresh,
                &|layer| {
                    if guided {
                        if plan.visible(layer) {
                            1.0
                        } else if layer == Layer::Fuselage {
                            0.18
                        } else {
                            0.0
                        }
                    } else {
                        1.0
                    }
                },
                h,
            );
            ui.add_space(8.0);
            // Cards, spread over columns that are at least ~300 px wide.
            let stage = st.plan.stage;
            let show = |min: usize| !guided || stage >= min;
            type Card = (usize, &'static str, &'static str, usize);
            let cards: Vec<Card> = vec![
                (0, "Static margin", "oml.balance", 5),
                (1, "CG envelope", "oml.cg_envelope", 5),
                (2, "Fuel volume", "oml.fuel", 5),
                (3, "Landing gear", "oml.gear", 4),
                (4, "Area rule", "oml.area_rule", 6),
                (5, "Export", "oml.exports", 7),
            ];
            let visible: Vec<Card> = cards.into_iter().filter(|c| show(c.3)).collect();
            // The landing gear table is far wider than a column, so it gets a full-width row
            // under the others instead of spilling over its neighbours.
            let gear = visible.iter().any(|c| c.0 == 3);
            let visible: Vec<Card> = visible.into_iter().filter(|c| c.0 != 3).collect();
            let n = ((ui.available_width() / 310.0) as usize).clamp(1, 3);
            let ex = &mut st.exporter;
            let paper = st.paper;
            ui.columns(n, |cols| {
                for (k, c) in visible.iter().enumerate() {
                    let ui = &mut cols[k % n];
                    let a = ui.ctx().animate_bool_with_time(
                        egui::Id::new(("oml-card", c.0)),
                        true,
                        0.2,
                    );
                    ui.set_opacity(a);
                    card(ui, c.1, c.2, |ui| match c.0 {
                        0 => sm_gauge(ui, d),
                        1 => cg_table(ui, d, st.plan.units),
                        2 => fuel_card(ui, d, st.plan.units),
                        4 => area_card(ui, d, st.plan.units),
                        _ => export_card(ex, ui, d, &st.issues, paper, dark_app, project),
                    });
                }
            });
            if gear {
                card(ui, "Landing gear", "oml.gear", |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("oml-gear-scroll")
                        .show(ui, |ui| gear_card(ui, d, st.plan.units));
                });
            }
            if guided && stage < N_STAGES - 1 {
                ui.label(
                    RichText::new("More panels appear as you approve stages.")
                        .small()
                        .weak(),
                );
            }
        });
}

/// Overrides as the project's `[oml]` table (None when nothing is overridden).
pub fn encode_overrides(o: &Overrides) -> Option<toml::Value> {
    match toml::Value::try_from(o) {
        Ok(toml::Value::Table(t)) if !t.is_empty() => Some(toml::Value::Table(t)),
        _ => None,
    }
}

/// Draw the tab. Returns `Some(new_oml)` when the user changed the overrides; the caller stores
/// it in `Project.oml` (None clears the table).
pub fn show(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx) -> Option<Option<toml::Value>> {
    if st.synced.as_ref() != Some(&ctx.project.oml) {
        // First frame or a different project was loaded: take its overrides.
        st.plan.overrides = Overrides::from_project(ctx.project).unwrap_or_default();
        st.baseline = encode_overrides(&st.plan.overrides);
        st.synced = Some(ctx.project.oml.clone());
    }
    show_inner(st, ui, ctx);
    let now_enc = encode_overrides(&st.plan.overrides);
    if now_enc != st.baseline {
        st.baseline = now_enc.clone();
        st.synced = Some(now_enc.clone());
        return Some(now_enc);
    }
    None
}

fn show_inner(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    st.plan.units = ctx.units;
    st.opts.units = ctx.units;
    let now = ui.input(|i| i.time);
    st.poll(now);
    let Some(sol) = ctx.solution else {
        ui.label("Waiting for the first solve.");
        return;
    };
    if sol.design.is_none() {
        ui.label(
            "No feasible design point, so there is nothing to lay out. Fix the constraints first.",
        );
        return;
    }
    st.request(ctx);
    if st.pending {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    let dark_app = ui.visuals().dark_mode;
    let full = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(338.0, full),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("oml_left")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(320.0);
                        left(ui, &mut st.plan, st.design.as_deref());
                    });
            },
        );
        ui.separator();
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(w, full),
            egui::Layout::top_down(egui::Align::Min),
            |ui| center(st, ui, dark_app, ctx.project),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use acd_oml::OmlInputs;

    fn fighter() -> Design {
        let p =
            acd_core::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let sol = acd_core::solve(&p);
        let inp = OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap();
        acd_oml::design(&inp)
    }

    #[test]
    fn stepper_approves_in_order_and_reopens() {
        let mut p = Plan::default();
        assert_eq!(p.reached(), 0);
        p.goto(3);
        assert_eq!(p.stage, 0, "cannot skip ahead");
        p.approve();
        p.approve();
        assert_eq!((p.stage, p.reached()), (2, 2));
        p.goto(1);
        assert_eq!(p.stage, 1);
        p.reopen(1);
        assert_eq!(p.reached(), 1);
        assert!(p.approved[0] && !p.approved[1]);
        for _ in 0..N_STAGES + 2 {
            p.approve();
        }
        assert_eq!(p.stage, N_STAGES - 1);
    }

    #[test]
    fn guided_visibility_follows_stage() {
        let mut p = Plan::default();
        assert!(p.visible(Layer::Gear), "automatic shows everything");
        p.mode = Mode::Guided;
        assert!(p.visible(Layer::Wing) && !p.visible(Layer::Tail));
        p.approve();
        assert!(p.visible(Layer::Tail) && !p.visible(Layer::Fuselage));
    }

    #[test]
    fn every_report_group_belongs_to_a_stage() {
        let d = fighter();
        // Groups routed elsewhere on purpose: none; the propulsion stage shows engine data from the inputs.
        for l in &d.report.lines {
            assert!(
                STAGES.iter().any(|s| s.groups.contains(&l.group.as_str())),
                "report group {} has no stage",
                l.group
            );
        }
        for n in &d.report.notes {
            assert!(note_stage(n) < N_STAGES);
        }
    }

    #[test]
    fn overrides_round_trip_through_the_project_table() {
        assert!(encode_overrides(&Overrides::default()).is_none());
        let o = Overrides {
            sweep_deg: Some(35.0),
            n_engines: Some(2),
            ..Default::default()
        };
        let mut p =
            acd_core::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        p.oml = encode_overrides(&o);
        let text = toml::to_string(&p).unwrap();
        let back = acd_core::Project::from_toml(&text).unwrap();
        let o2 = Overrides::from_project(&back).unwrap();
        assert_eq!(o2.sweep_deg, Some(35.0));
        assert_eq!(o2.n_engines, Some(2));
    }

    #[test]
    fn step_and_iges_rows_write_files() {
        let d = fighter();
        let dir = std::env::temp_dir().join("acd-oml-ui-test-cad");
        let files = write_exports(
            &d,
            &vec![true; EXPORTS.len()],
            &dir,
            Paper::Follow,
            false,
            &ExportMeta::default(),
        )
        .unwrap();
        for ext in ["step", "igs"] {
            assert!(files
                .iter()
                .any(|f| f.extension().is_some_and(|e| e == ext)));
        }
    }

    #[test]
    fn overrides_change_the_design() {
        let mut p =
            acd_core::Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        // A [configuration] draws its own wing, whatever the stage choices say.
        p.configuration = None;
        let sol = acd_core::solve(&p);
        let base = OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap();
        let o = Overrides {
            aspect_ratio: Some(6.0),
            ..Default::default()
        };
        let a = acd_oml::design(&base);
        let b = acd_oml::design(&OmlInputs::from_solution(&p, &sol, o).unwrap());
        let ar = |d: &Design| line_val(d, "Wing", "Aspect ratio").unwrap();
        assert!((ar(&b) - 6.0).abs() < 0.05 && (ar(&a) - 6.0).abs() > 0.5);
    }

    #[test]
    fn exports_write_every_ticked_format() {
        let d = fighter();
        let dir = std::env::temp_dir().join(format!("acd-ui-oml-test-{}", std::process::id()));
        let mut sel = vec![true; EXPORTS.len()];
        let files =
            write_exports(&d, &sel, &dir, Paper::Light, true, &ExportMeta::default()).unwrap();
        // The model files and their companion.
        assert_eq!(files.len(), EXPORTS.len() + 1);
        for f in &files {
            assert!(std::fs::metadata(f).unwrap().len() > 100, "{f:?}");
        }
        let svg = files.iter().find(|f| f.extension().unwrap() == "svg");
        assert!(std::fs::read_to_string(svg.unwrap())
            .unwrap()
            .contains("<svg"));
        sel[0] = false;
        let again =
            write_exports(&d, &sel, &dir, Paper::Dark, false, &ExportMeta::default()).unwrap();
        assert_eq!(again.len(), EXPORTS.len());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn slug_is_filename_safe() {
        assert_eq!(
            slug("Tactical airlifter (example)"),
            "tactical-airlifter-example"
        );
        assert_eq!(slug("///"), "airframe");
    }

    #[test]
    fn summaries_exist_for_every_stage() {
        let d = fighter();
        for i in 0..N_STAGES {
            assert!(!summary(&d, i, UnitSystem::Si).is_empty(), "stage {i}");
        }
    }
}
