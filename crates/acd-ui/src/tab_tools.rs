//! Analysis tools tab: detect, configure and run external solvers (ASWING, DUST, MBDyn,
//! MYSTRAN, CalculiX) on the sizing result without ever blocking the UI.
//!
//! Detection and every run use their own threads (`acd_tools::JobManager` for runs, so several
//! tools can run at once). The receivers are drained with `try_recv` each frame and a repaint
//! is requested while anything is in flight. "Write deck only" is the safe default: it writes
//! the generated input files without running anything.

use crate::{controls, theme, Ctx};
use acd_core::units::{Dim, UnitSystem};
use acd_tools::jobs::JobEventKind;
use acd_tools::tool::Detection;
use acd_tools::{
    detect_all, tool_for, AircraftModel, JobEvent, JobHandle, JobManager, ToolId, ToolResult,
    ToolSettings, Verification,
};
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use web_time::Instant;

const GREEN: Color32 = Color32::from_rgb(70, 170, 90);
const RED: Color32 = Color32::from_rgb(225, 87, 89);
const AMBER: Color32 = Color32::from_rgb(230, 170, 60);
const GRAY: Color32 = Color32::from_rgb(120, 120, 120);
const MAX_LOG_LINES: usize = 3000;

/// (name, Young's modulus Pa, Poisson, density kg/m3)
const MATERIALS: [(&str, f64, f64, f64); 5] = [
    ("Aluminium 7075-T6", 71.7e9, 0.33, 2810.0),
    ("Aluminium 2024-T3", 73.1e9, 0.33, 2780.0),
    ("Titanium Ti-6Al-4V", 113.8e9, 0.342, 4430.0),
    ("Steel 4340", 205.0e9, 0.29, 7850.0),
    ("CFRP quasi-isotropic", 70.0e9, 0.30, 1600.0),
];

#[derive(Default)]
struct Job {
    handle: Option<JobHandle>,
    job_id: u64,
    step: String,
    workdir: Option<PathBuf>,
    log: Vec<String>,
    result: Option<Result<ToolResult, String>>,
    started: Option<Instant>,
    message: String,
}

impl Job {
    fn running(&self) -> bool {
        self.handle.is_some()
    }
}

pub struct State {
    settings: ToolSettings,
    /// The project's `[tools]` table as last loaded into `settings` (reloaded when it changes).
    loaded_tools: Option<String>,
    material: usize,
    /// Path override text per tool (same order as `ToolId::ALL`).
    paths: Vec<String>,
    detections: Vec<Detection>,
    detecting: bool,
    detect_tx: mpsc::Sender<Vec<Detection>>,
    detect_rx: mpsc::Receiver<Vec<Detection>>,
    manager: JobManager,
    jobs: Vec<Job>,
    job_tx: mpsc::Sender<JobEvent>,
    job_rx: mpsc::Receiver<JobEvent>,
    deck_dir: String,
    selected: usize,
    autorun_pending: bool,
    /// SU2 and OpenFOAM runs: apply the fitted polar to the project as soon as a run finishes.
    apply_on_finish: bool,
    /// A CFD polar waiting for the app to store it in the project (taken by `take_cfd_polar`).
    cfd_polar: Option<acd_core::aero_cfd::AeroCfd>,
    /// The `[tools.cfd]` options were edited and wait to be stored in the project (taken by `take_cfd_options`).
    cfd_edited: bool,
    /// The OpenMDAO analysis tools group (Python engine).
    analysis: crate::tab_analysis::State,
}

impl Default for State {
    fn default() -> Self {
        let (detect_tx, detect_rx) = mpsc::channel();
        let (job_tx, job_rx) = mpsc::channel();
        State {
            settings: ToolSettings::default(),
            loaded_tools: None,
            material: 0,
            paths: vec![String::new(); ToolId::ALL.len()],
            detections: Vec::new(),
            detecting: false,
            detect_tx,
            detect_rx,
            manager: JobManager::new(),
            jobs: ToolId::ALL.iter().map(|_| Job::default()).collect(),
            job_tx,
            job_rx,
            deck_dir: (if crate::plat::WEB {
                std::path::PathBuf::from(".")
            } else {
                std::env::temp_dir()
            })
            .join("acd-decks")
            .display()
            .to_string(),
            selected: 0,
            autorun_pending: std::env::var_os("ACD_UI_AUTORUN").is_some(),
            apply_on_finish: true,
            cfd_polar: None,
            cfd_edited: false,
            analysis: Default::default(),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Pure logic

/// The fitted CFD polar of an SU2 or OpenFOAM result (`cd0` total and `k1`), when the run produced one.
pub fn cfd_polar_from(r: &ToolResult) -> Option<acd_core::aero_cfd::AeroCfd> {
    let cd0 = *r.extra.get("cd0")?;
    let k1 = *r.extra.get("k1")?;
    let c = acd_core::aero_cfd::AeroCfd {
        cd0,
        k1,
        cl_alpha_per_deg: r.extra.get("cl_alpha_per_deg").copied(),
        source: format!(
            "{} polar, {:.0} s run",
            if r.tool == ToolId::Openfoam {
                "OpenFOAM RANS CFD"
            } else if r.extra.contains_key("hybrid") {
                "SU2 hybrid (CFD lift and loading, buildup CD0)"
            } else {
                "SU2 CFD"
            },
            r.elapsed_s
        ),
        surrogate: None,
    };
    c.validate().ok()?;
    Some(c)
}

impl State {
    /// A project with analysis-tool suggestions applied, and the status message for it.
    pub fn take_suggested_project(&mut self) -> Option<(acd_core::Project, String)> {
        self.analysis.take_applied()
    }

    /// A polar the user asked to apply; the app stores it in the project.
    /// The project's `[tools]` table now holds the edited options: do not reload the other
    /// unsaved Tools tab settings (model inputs) from it.
    pub fn project_tools_stored(&mut self, project: &acd_core::project::Project) {
        self.loaded_tools = project.tools.as_ref().map(|v| v.to_string());
    }

    /// The edited `[tools.cfd]` options, once, so the app can store them in the project file.
    pub fn take_cfd_options(&mut self) -> Option<acd_tools::settings::CfdOptions> {
        std::mem::take(&mut self.cfd_edited).then(|| self.settings.cfd.clone())
    }

    pub fn take_cfd_polar(&mut self) -> Option<acd_core::aero_cfd::AeroCfd> {
        self.cfd_polar.take()
    }
}

const INSTALL_PAGE: &str = "https://bennygodwinm.github.io/AVIDES/external-tools/index.html";

/// Looking for tools only reads folders on this computer, so the same steps work with no network.
const NOT_FOUND: &str = "Looking for tools never downloads anything. On a computer with no \
                         network, install the program from your own copy, put its path in the \
                         box below and press Re-detect.";

fn index(id: ToolId) -> usize {
    ToolId::ALL.iter().position(|&t| t == id).unwrap_or(0)
}

fn title(id: ToolId) -> &'static str {
    match id {
        ToolId::Aswing => "ASWING (aeroelastic beam)",
        ToolId::Dust => "DUST (vortex-particle CFD)",
        ToolId::Mbdyn => "MBDyn (multibody dynamics)",
        ToolId::Mystran => "MYSTRAN (NASTRAN-style FE)",
        ToolId::Calculix => "CalculiX (FE)",
        ToolId::Su2 => "SU2 (CFD, Gmsh mesh)",
        ToolId::Openfoam => "OpenFOAM (RANS CFD, Gmsh mesh, screening)",
        ToolId::Avl => "AVL (vortex lattice, stability)",
        ToolId::Xfoil => "XFOIL (airfoil polar)",
        ToolId::Openvsp => "OpenVSP (geometry, wetted area)",
        ToolId::Aviary => "NASA Aviary (mission and weight cross-check)",
        ToolId::Pynastran => "pyNastran (reads the MYSTRAN deck)",
        ToolId::CodeAster => "Code_Aster (beam template, GPL)",
        ToolId::Ccblade => "CCBlade (propeller blade-element cross-check)",
        ToolId::Qblade => "QBlade (detection only, GPL)",
        ToolId::Tigl => "TiGL and TiXI (exact STEP and IGES)",
        ToolId::Cadquery => "CadQuery and OpenCASCADE (B-rep solids, STEP)",
        ToolId::Flowunsteady => "FLOWUnsteady (rotor-on-wing, Julia)",
        ToolId::Rcaide => "RCAIDE (mission cross-check, AGPL)",
    }
}

/// Rotor and propeller tools are listed only while the matching module is on.
fn tool_applies(id: ToolId, p: &acd_core::Project) -> bool {
    use acd_core::modules::{is_on, Module};
    match id {
        ToolId::Ccblade | ToolId::Qblade => {
            is_on(p, Module::Propeller) || is_on(p, Module::VerticalLift)
        }
        ToolId::Flowunsteady => is_on(p, Module::VerticalLift),
        _ => true,
    }
}

/// Badge text and colour for a verification level.
fn verification_badge(v: Verification) -> (&'static str, Color32) {
    match v {
        Verification::Documented => ("verified", GREEN),
        Verification::Partial => ("partly verified", AMBER),
        Verification::TemplateOnly => ("template only", RED),
    }
}

fn push_log(log: &mut Vec<String>, line: String) {
    log.push(line);
    if log.len() > MAX_LOG_LINES {
        let drop = log.len() - MAX_LOG_LINES;
        log.drain(..drop);
    }
}

fn apply_material(s: &mut ToolSettings, i: usize) {
    let (_, e, nu, rho) = MATERIALS[i.min(MATERIALS.len() - 1)];
    s.inputs.youngs_modulus_pa = e;
    s.inputs.poisson = nu;
    s.inputs.material_density = rho;
}

/// Label/value rows for the results table: only fields the tool really provided.
fn result_rows(r: &ToolResult, units: UnitSystem) -> Vec<(String, String)> {
    let mut v = Vec::new();
    let mut add = |k: &str, s: Option<String>| {
        if let Some(s) = s {
            v.push((k.to_string(), s));
        }
    };
    add(
        "Tip deflection",
        r.tip_deflection_m.map(|x| units.fmt(Dim::Length, x)),
    );
    add(
        "Peak von Mises",
        r.max_von_mises_pa.map(|p| format!("{:.2} MPa", p / 1e6)),
    );
    add(
        "Flutter speed",
        r.flutter_speed_ms.map(|x| units.fmt(Dim::Speed, x)),
    );
    add(
        "Divergence speed",
        r.divergence_speed_ms.map(|x| units.fmt(Dim::Speed, x)),
    );
    add("CL", r.cl.map(|x| format!("{x:.4}")));
    add("CD", r.cd.map(|x| format!("{x:.5}")));
    add(
        "Trim alpha",
        r.trim_alpha_deg.map(|x| format!("{x:.3} deg")),
    );
    add(
        "Mass",
        r.mass_properties
            .as_ref()
            .map(|m| units.fmt(Dim::Mass, m.mass_kg)),
    );
    add(
        "CG (x, y, z)",
        r.mass_properties
            .as_ref()
            .map(|m| format!("{:.3}, {:.3}, {:.3} m", m.cg_m[0], m.cg_m[1], m.cg_m[2])),
    );
    for (k, x) in &r.extra {
        // the CCBlade comparison is drawn as its own table (see `ccblade_table`)
        if r.tool == ToolId::Ccblade
            && ["avides_", "ccblade_", "point_"]
                .iter()
                .any(|p| k.starts_with(p))
        {
            continue;
        }
        add(k, Some(format!("{x:.6}")));
    }
    for (i, f) in r.frequencies_hz.iter().take(10).enumerate() {
        add(&format!("Frequency {}", i + 1), Some(format!("{f:.4} Hz")));
    }
    add("Run time", Some(format!("{:.1} s", r.elapsed_s)));
    v
}

/// The AVIDES against CCBlade comparison of a finished CCBlade run: one block per operating point,
/// with the difference in percent and, for thrust and power, AVIDES without the Du-Selig rotational
/// augmentation (the physics CCBlade has).
fn ccblade_table(ui: &mut egui::Ui, r: &ToolResult) {
    let pts = acd_tools::tools::ccblade::comparison_points(r);
    if pts.is_empty() {
        return;
    }
    egui::Grid::new("ccblade_cmp")
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for h in [
                "Point",
                "Quantity",
                "AVIDES",
                "CCBlade",
                "Diff %",
                "AVIDES, no augmentation",
                "Diff %",
            ] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for p in &pts {
                for (n, (label, unit, a, b, plain)) in p.rows.iter().enumerate() {
                    if n == 0 {
                        ui.label(format!(
                            "{} ({:.0} m/s, {:.0} rpm)",
                            p.name, p.speed_ms, p.rpm
                        ));
                    } else {
                        ui.label("");
                    }
                    ui.label(format!("{label} [{unit}]"));
                    ui.label(format!("{a:.4}"));
                    ui.label(format!("{b:.4}"));
                    ui.label(pct_text(*a, *b));
                    match plain {
                        Some(x) => {
                            ui.label(format!("{x:.4}"));
                            ui.label(pct_text(*x, *b));
                        }
                        None => {
                            ui.label("");
                            ui.label("");
                        }
                    }
                    ui.end_row();
                }
            }
        });
}

fn pct_text(reference: f64, x: f64) -> String {
    if reference.abs() > 1e-12 {
        format!("{:+.1}", 100.0 * (x - reference) / reference)
    } else {
        "-".into()
    }
}

impl State {
    /// Take the model inputs and per-tool settings from the project's `[tools]` table (and
    /// again whenever that table changes), so the Tools tab runs the case the file describes
    /// instead of the built-in defaults.
    fn sync_project_tools(&mut self, project: &acd_core::project::Project) {
        let now = project.tools.as_ref().map(|v| v.to_string());
        if now == self.loaded_tools {
            return;
        }
        self.settings = project
            .tools
            .as_ref()
            .and_then(|v| ToolSettings::from_tools_value(v).ok())
            .unwrap_or_default();
        self.settings.trusted = trusted_tools();
        self.loaded_tools = now;
    }

    fn settings_with_paths(&self) -> ToolSettings {
        let mut s = self.settings.clone();
        for (i, id) in ToolId::ALL.iter().enumerate() {
            // An empty override box leaves the search to PATH: a project file's own `path` is never used.
            let t = self.paths[i].trim();
            if !t.is_empty() {
                s.config_mut(*id).path = Some(PathBuf::from(t));
            }
        }
        s
    }

    fn detection(&self, id: ToolId) -> Option<&Detection> {
        self.detections.iter().find(|d| d.tool == id)
    }

    fn start_detect(&mut self, ctx: &egui::Context) {
        if self.detecting {
            return;
        }
        self.detecting = true;
        let (settings, tx, ctx) = (
            self.settings_with_paths(),
            self.detect_tx.clone(),
            ctx.clone(),
        );
        crate::plat::spawn("tools-detect", move || {
            let _ = tx.send(detect_all(&settings, true));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(d) = self.detect_rx.try_recv() {
            self.detections = d;
            self.detecting = false;
        }
        while let Ok(e) = self.job_rx.try_recv() {
            let j = &mut self.jobs[index(e.tool)];
            if e.job != j.job_id {
                continue; // an older run of the same tool
            }
            match e.kind {
                JobEventKind::Started { workdir } => {
                    push_log(&mut j.log, format!("[work dir] {}", workdir.display()));
                    j.workdir = Some(workdir);
                }
                JobEventKind::Step(s) => {
                    push_log(&mut j.log, format!("[step] {s}"));
                    j.step = s;
                }
                JobEventKind::Log(_, l) => push_log(&mut j.log, l),
                JobEventKind::Finished(r) => {
                    j.handle = None;
                    j.step.clear();
                    match *r {
                        Ok(res) => {
                            push_log(
                                &mut j.log,
                                format!("[done] finished in {:.1} s", res.elapsed_s),
                            );
                            if matches!(e.tool, ToolId::Su2 | ToolId::Openfoam)
                                && self.apply_on_finish
                            {
                                if let Some(c) = cfd_polar_from(&res) {
                                    self.cfd_polar = Some(c);
                                }
                            }
                            j.result = Some(Ok(res));
                        }
                        Err(err) => {
                            push_log(&mut j.log, format!("[failed] {err}"));
                            j.result = Some(Err(err.to_string()));
                        }
                    }
                }
            }
        }
        if self.detecting || self.jobs.iter().any(Job::running) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn build_model(&self, ctx: &Ctx, id: ToolId) -> Result<AircraftModel, String> {
        let sol = ctx
            .solution
            .ok_or("The sizing solution is not ready yet.")?;
        let mut m = AircraftModel::from_project(ctx.project, sol, &self.settings.inputs)
            .map_err(|e| e.to_string())?;
        let prop_project = m.mission.as_ref().is_some_and(|x| x.propeller);
        if id == ToolId::Ccblade || (id == ToolId::Aviary && prop_project) {
            // the propeller of the project's [tools.propeller], designed and solved with acd-prop
            let mut s = self.settings.clone();
            if s.propeller.is_none() {
                s.propeller = ctx
                    .project
                    .tools
                    .clone()
                    .and_then(|t| ToolSettings::from_tools_value(&t).ok())
                    .and_then(|t| t.propeller);
            }
            m.attach_propeller(&s).map_err(|e| e.to_string())?;
        }
        if id == ToolId::Tigl {
            // the airframe AVIDES lays out for the OML tab, as a CPACS file for TiGL
            m.geometry = Some(acd_oml::export::cpacs::project_geometry_case(
                ctx.project,
                sol,
            )?);
        }
        if id == ToolId::Avl && ctx.project.configuration.is_some() {
            m.lattice = Some(acd_oml::export::avl::project_lattice_case(
                ctx.project,
                sol,
            )?);
        }
        if matches!(id, ToolId::Su2 | ToolId::Openfoam) && ctx.project.configuration.is_some() {
            acd_oml::export::cfd::project_builder_wing(&mut m, ctx.project, sol)?;
        }
        if id == ToolId::Cadquery {
            m.cad = Some(acd_oml::export::cadquery::project_cad_case(
                ctx.project,
                sol,
            )?);
        }
        if id == ToolId::Flowunsteady {
            let mut case = acd_oml::export::flowunsteady::project_flowu_case(ctx.project, sol)?;
            case.transition = self.settings.inputs.flowunsteady_transition;
            m.flowunsteady = Some(case);
        }
        Ok(m)
    }

    fn run(&mut self, id: ToolId, ctx: &Ctx) {
        let i = index(id);
        let model = match self.build_model(ctx, id) {
            Ok(m) => m,
            Err(e) => {
                self.jobs[i].message = e;
                return;
            }
        };
        let handle =
            self.manager
                .submit(id, model, self.settings_with_paths(), self.job_tx.clone());
        let j = &mut self.jobs[i];
        *j = Job {
            job_id: handle.id,
            handle: Some(handle),
            started: Some(Instant::now()),
            log: vec![format!("[start] {id}")],
            ..Job::default()
        };
        self.selected = i;
        let c = ctx.egui.clone();
        c.request_repaint();
    }

    fn write_deck(&mut self, id: ToolId, ctx: &Ctx) {
        let i = index(id);
        let msg = (|| -> Result<String, String> {
            let model = self.build_model(ctx, id)?;
            let settings = self.settings_with_paths();
            let deck = tool_for(id)
                .build_deck_with(&model, settings.config(id), &settings.cfd)
                .map_err(|e| e.to_string())?;
            let dir = PathBuf::from(self.deck_dir.trim()).join(id.name());
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            deck.write_to(&dir).map_err(|e| e.to_string())?;
            let names: Vec<&str> = deck.files.iter().map(|(n, _)| n.as_str()).collect();
            let todo = if deck.first_incomplete() {
                " Contains __FILL__ placeholders to complete before running."
            } else {
                ""
            };
            Ok(format!(
                "Wrote {} to {}.{todo}",
                names.join(", "),
                dir.display()
            ))
        })();
        self.jobs[i].message = msg.unwrap_or_else(|e| format!("Could not write deck: {e}"));
    }
}

// ---------------------------------------------------------------------------------------
// UI

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    if crate::plat::WEB {
        ui.add_space(12.0);
        ui.heading("Analysis tools");
        ui.label("SU2, OpenFOAM, AVL, XFOIL, OpenVSP, ASWING, DUST, MBDyn, MYSTRAN, CalculiX and the other external solvers are programs that run on your computer, so they are not available in the browser. Install the desktop app to use them.");
        ui.add_enabled(false, egui::Button::new("Run tool (desktop app only)"));
        return;
    }
    state.poll(ctx.egui);
    state.sync_project_tools(ctx.project);
    if state.detections.is_empty() && !state.detecting {
        state.start_detect(ctx.egui);
    }
    if state.autorun_pending && !state.detections.is_empty() && ctx.solution.is_some() {
        state.autorun_pending = false;
        for id in ToolId::ALL {
            state.write_deck(id, ctx);
            if state.detection(id).is_some_and(|d| d.found) {
                state.run(id, ctx);
            }
        }
    }
    egui::SidePanel::left("tools_inputs")
        .resizable(true)
        .default_width(290.0)
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| inputs_panel(state, ui, ctx));
        });
    egui::TopBottomPanel::bottom("tools_log")
        .resizable(true)
        .default_height(200.0)
        .show_inside(ui, |ui| log_panel(state, ui));
    egui::CentralPanel::default().show_inside(ui, |ui| {
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(y) = std::env::var("ACD_UI_SCROLL")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
        {
            area = area.vertical_scroll_offset(y); // screenshot aid, as on the OpenMDAO tab
        }
        area.show(ui, |ui| {
            crate::tab_analysis::show(&mut state.analysis, ui, ctx);
            ui.separator();
            ui.horizontal(|ui| {
                ui.heading("External analysis tools");
                if state.detecting {
                    ui.spinner();
                } else if ui.button("Re-detect").clicked() {
                    state.start_detect(ctx.egui);
                }
            });
            ui.label(RichText::new("Nothing runs automatically. Each tool uses the sizing result plus the model inputs on the left. Template-only decks are skeletons: write them, complete them, then run.").small());
            trust_prompt(state, ui);
            for id in ToolId::ALL {
                if tool_applies(id, ctx.project) {
                    tool_card(state, id, ui, ctx);
                }
            }
        });
    });
}

/// Project files can set arguments, commands and templates for the external programs. Show them
/// and keep those tools from running until the user allows exactly these settings.
fn trust_prompt(state: &mut State, ui: &mut egui::Ui) {
    let waiting: Vec<_> = ToolId::ALL
        .iter()
        .filter_map(|&id| state.settings.blocked(id).cloned())
        .collect();
    if waiting.is_empty() {
        return;
    }
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.label(RichText::new("This project wants to change how tools run").strong());
        ui.label(
            "These lines in the project file decide what an external program does. \
             Allow them only if you wrote the file or trust who did; until then those tools will not run.",
        );
        for r in &waiting {
            for line in &r.lines {
                ui.monospace(line);
            }
        }
        if controls::button(ui, "Allow these settings", controls::Kind::Primary).clicked() {
            for r in &waiting {
                state.settings.trusted.push(r.fingerprint());
            }
            save_trusted_tools(&state.settings.trusted);
        }
    });
}

/// Fingerprints of project tool settings the user has allowed, one per line, per user.
fn trusted_tools() -> Vec<String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(text) = crate::theme::config_sibling("trusted-tools.txt")
        .and_then(|f| std::fs::read_to_string(f).ok())
    {
        return text.lines().map(str::to_string).collect();
    }
    Vec::new()
}

fn save_trusted_tools(list: &[String]) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(f) = crate::theme::config_sibling("trusted-tools.txt") {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, list.join("\n"));
    }
    #[cfg(target_arch = "wasm32")]
    let _ = list;
}

fn inputs_panel(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    ui.heading("Model inputs");
    ui.label(
        RichText::new(format!(
            "Area, mass and component masses come from the solution of \"{}\".",
            ctx.project.name
        ))
        .small(),
    );
    let u = ctx.units;
    let (lk, lu) = u.show(Dim::Length, 1.0);
    let (sk, su) = u.show(Dim::Speed, 1.0);
    let i = &mut state.settings.inputs;
    egui::Grid::new("tool_inputs")
        .num_columns(2)
        .spacing([8.0, 5.0])
        .show(ui, |ui| {
            ui.label("Aspect ratio");
            ui.add(
                egui::DragValue::new(&mut i.aspect_ratio)
                    .speed(0.05)
                    .range(1.0..=40.0),
            );
            ui.end_row();
            ui.label("Taper ratio");
            ui.add(
                egui::DragValue::new(&mut i.taper)
                    .speed(0.01)
                    .range(0.05..=1.5),
            );
            ui.end_row();
            ui.label("LE sweep (deg)");
            ui.add(
                egui::DragValue::new(&mut i.sweep_le_deg)
                    .speed(0.5)
                    .range(-45.0..=75.0),
            );
            ui.end_row();
            ui.label("Thickness / chord");
            ui.add(
                egui::DragValue::new(&mut i.thickness_ratio)
                    .speed(0.002)
                    .range(0.02..=0.4),
            );
            ui.end_row();
            ui.label("Box width / chord");
            ui.add(
                egui::DragValue::new(&mut i.box_width_frac)
                    .speed(0.01)
                    .range(0.1..=1.0),
            );
            ui.end_row();
            ui.label("Elastic axis (x/c)");
            ui.add(
                egui::DragValue::new(&mut i.elastic_axis)
                    .speed(0.01)
                    .range(0.1..=0.9),
            );
            ui.end_row();
            ui.label("Load factor (g)");
            ui.add(
                egui::DragValue::new(&mut i.load_factor)
                    .speed(0.05)
                    .range(0.1..=12.0),
            );
            ui.end_row();
            ui.label(format!("Speed ({su})"));
            let mut v = i.speed_ms * sk;
            if ui
                .add(egui::DragValue::new(&mut v).speed(1.0).range(1.0..=1000.0))
                .changed()
            {
                i.speed_ms = v / sk;
            }
            ui.end_row();
            ui.label(format!("Altitude ({lu})"));
            let mut a = i.altitude_m * lk;
            if ui
                .add(
                    egui::DragValue::new(&mut a)
                        .speed(100.0)
                        .range(0.0..=80000.0),
                )
                .changed()
            {
                i.altitude_m = a / lk;
            }
            ui.end_row();
            ui.label("Beam stations");
            ui.add(egui::DragValue::new(&mut i.n_elements).range(2..=200));
            ui.end_row();
            if acd_core::modules::is_on(ctx.project, acd_core::modules::Module::VerticalLift) {
                ui.label("FLOWUnsteady transition");
                crate::controls::switch(ui, &mut i.flowunsteady_transition).on_hover_text(
                    "On: the FLOWUnsteady case flies hover to cruise (rotors tilt from vertical to forward, wind ramps from rest). Off: steady forward flight.",
                );
                ui.end_row();
            }
        });
    ui.separator();
    ui.label(RichText::new("Material").strong());
    let before = state.material;
    egui::ComboBox::from_id_salt("material")
        .selected_text(MATERIALS[state.material].0)
        .show_ui(ui, |ui| {
            for (k, m) in MATERIALS.iter().enumerate() {
                ui.selectable_value(&mut state.material, k, m.0);
            }
        });
    if before != state.material {
        apply_material(&mut state.settings, state.material);
    }
    let i = &mut state.settings.inputs;
    egui::Grid::new("tool_material")
        .num_columns(2)
        .spacing([8.0, 5.0])
        .show(ui, |ui| {
            ui.label("Young's modulus (GPa)");
            let mut e = i.youngs_modulus_pa / 1e9;
            if ui
                .add(egui::DragValue::new(&mut e).speed(0.5).range(1.0..=500.0))
                .changed()
            {
                i.youngs_modulus_pa = e * 1e9;
            }
            ui.end_row();
            ui.label("Poisson ratio");
            ui.add(
                egui::DragValue::new(&mut i.poisson)
                    .speed(0.005)
                    .range(0.0..=0.49),
            );
            ui.end_row();
            ui.label("Density (kg/m3)");
            ui.add(
                egui::DragValue::new(&mut i.material_density)
                    .speed(10.0)
                    .range(100.0..=20000.0),
            );
            ui.end_row();
            ui.label("Stiffness factor");
            ui.add(
                egui::DragValue::new(&mut i.stiffness_factor)
                    .speed(0.01)
                    .range(0.05..=5.0),
            )
            .on_hover_text(
                "Multiplier on E for the equivalent solid rectangular beam (crude idealisation).",
            );
            ui.end_row();
        });
    ui.separator();
    ui.label(RichText::new("Deck output folder").strong());
    ui.add(egui::TextEdit::singleline(&mut state.deck_dir).desired_width(f32::INFINITY));
    #[cfg(any(windows, target_os = "macos"))]
    if ui.button("Browse...").clicked() {
        if let Some(p) = rfd::FileDialog::new().pick_folder() {
            state.deck_dir = p.display().to_string();
        }
    }
    ui.label(RichText::new("Run directories are created under the system temp folder.").small());
    match state.build_model(ctx, ToolId::Aswing) {
        Ok(m) => {
            ui.separator();
            ui.label(RichText::new("Derived geometry").strong());
            ui.label(format!(
                "span {}, root chord {}, tip chord {}, MAC {}\nmass {}",
                u.fmt(Dim::Length, m.span),
                u.fmt(Dim::Length, m.root_chord),
                u.fmt(Dim::Length, m.tip_chord),
                u.fmt(Dim::Length, m.mac),
                u.fmt(Dim::Mass, m.mass_total)
            ));
        }
        Err(e) => {
            ui.colored_label(AMBER, e);
        }
    }
}

fn tool_card(state: &mut State, id: ToolId, ui: &mut egui::Ui, ctx: &Ctx) {
    let i = index(id);
    let t = tool_for(id);
    let (badge, color) = verification_badge(t.verification());
    ui.add_space(6.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(title(id)).strong().size(15.0));
            ui.label(
                RichText::new(format!(" {badge} "))
                    .color(Color32::WHITE)
                    .background_color(color),
            );
            if let Some(d) = state.detection(id) {
                if d.found {
                    ui.colored_label(
                        GREEN,
                        format!(
                            "found: {}",
                            d.path
                                .as_ref()
                                .map_or(String::new(), |p| p.display().to_string())
                        ),
                    );
                    if let Some(v) = &d.version {
                        ui.label(RichText::new(v.lines().next().unwrap_or("")).small());
                    }
                } else {
                    ui.colored_label(GRAY, "not installed");
                    crate::help::tip(ui, "errors.tool");
                    ui.hyperlink_to("How to install", INSTALL_PAGE)
                        .on_hover_text(NOT_FOUND);
                }
            } else {
                ui.spinner();
            }
        });
        if matches!(id, ToolId::Su2 | ToolId::Openfoam) {
            cfd_options(state, ui, id);
        }
        if id == ToolId::Openfoam {
            let lines: [&str; 2] = if state.settings.cfd.boundary_layer {
                [
                    "Screening: steady RANS with snappyHexMesh prism layers on the full wing; edges and tip get few layers.",
                    "Check the reported median y+ and layer coverage. Needs OpenFOAM (ESI, GPL-3, separate program) and Gmsh.",
                ]
            } else {
                [
                    "Screening only: steady RANS on the Gmsh tetrahedral mesh, which has no boundary layer.",
                    "Turn on prism layers above for a controlled y+. Needs OpenFOAM (ESI, GPL-3, separate program) and Gmsh.",
                ]
            };
            for line in lines {
                ui.label(RichText::new(line).small().color(AMBER));
            }
        }
        ui.horizontal(|ui| {
            ui.label("Path override");
            let r = ui.add(
                egui::TextEdit::singleline(&mut state.paths[i])
                    .hint_text(if id == ToolId::Tigl {
                        "python of the tigl3 conda env (blank: search PATH)".to_string()
                    } else if id == ToolId::Flowunsteady {
                        "julia executable or folder (blank: search PATH)".to_string()
                    } else if id == ToolId::Rcaide {
                        "python with RCAIDE_LEADS installed (blank: search PATH)".to_string()
                    } else if id == ToolId::Cadquery {
                        "python with cadquery installed (blank: search PATH)".to_string()
                    } else {
                        format!("{} executable or folder (blank: search PATH)", id.name())
                    })
                    .desired_width(380.0),
            );
            if r.lost_focus() && r.changed() {
                state.start_detect(ctx.egui);
            }
        });
        let found = state.detection(id).is_some_and(|d| d.found);
        let running = state.jobs[i].running();
        ui.horizontal(|ui| {
            let can_run =
                found && !running && ctx.solution.is_some() && id != ToolId::Qblade;
            let hover = if id == ToolId::Qblade {
                "QBlade is GPL software that runs as its own program; AVIDES only detects it."
            } else if !found {
                "The tool is not installed; set the path override or add it to PATH."
            } else {
                "A run is in progress"
            };
            if ui
                .add_enabled(can_run, egui::Button::new("Run"))
                .on_disabled_hover_text(hover)
                .clicked()
            {
                state.run(id, ctx);
            }
            if ui
                .add_enabled(running, egui::Button::new("Cancel"))
                .clicked()
            {
                if let Some(h) = &state.jobs[i].handle {
                    h.cancel();
                }
            }
            if ui
                .button("Write deck only")
                .on_hover_text(
                    "Write the generated input files to the deck folder without running anything",
                )
                .clicked()
            {
                state.write_deck(id, ctx);
            }
            if ui.button("Show log").clicked() {
                state.selected = i;
            }
            let j = &state.jobs[i];
            if running {
                ui.spinner();
                ui.label(format!(
                    "{} {:.0} s",
                    if j.step.is_empty() {
                        "starting"
                    } else {
                        &j.step
                    },
                    j.started.map_or(0.0, |t| t.elapsed().as_secs_f64())
                ));
            }
        });
        let j = &state.jobs[i];
        if !j.message.is_empty() {
            ui.label(RichText::new(&j.message).small());
        }
        match &j.result {
            Some(Err(e)) => {
                ui.colored_label(
                    RED,
                    RichText::new(e.lines().next().unwrap_or("failed")).strong(),
                );
            }
            Some(Ok(r)) => {
                ui.colored_label(GREEN, "Completed");
                if r.tool == ToolId::Ccblade {
                    ccblade_table(ui, r);
                }
                egui::Grid::new(("tool_res", i))
                    .striped(true)
                    .spacing([20.0, 3.0])
                    .show(ui, |ui| {
                        for (k, v) in result_rows(r, ctx.units) {
                            ui.label(k);
                            ui.label(v);
                            ui.end_row();
                        }
                    });
                for n in &r.notes {
                    ui.label(RichText::new(format!("note: {n}")).small());
                }
                if let Some(p) = &r.provenance {
                    provenance_panel(ui, id, p);
                }
                ui.label(RichText::new(format!("Work dir: {}", r.workdir.display())).small());
            }
            None => {}
        }
        if matches!(id, ToolId::Su2 | ToolId::Openfoam) {
            ui.horizontal(|ui| {
                ui.checkbox(&mut state.apply_on_finish, "Apply the fitted polar to the project when a run finishes")
                    .on_hover_text("Stores CD0 and K1 as the project's [aero_cfd] section, which replaces the Aerodynamics values in every tab");
                let polar = match &state.jobs[i].result {
                    Some(Ok(r)) => cfd_polar_from(r),
                    _ => None,
                };
                if ui
                    .add_enabled(polar.is_some(), egui::Button::new("Apply to project now"))
                    .on_disabled_hover_text("Run this CFD tool with 2 or more angles of attack first")
                    .clicked()
                {
                    state.cfd_polar = polar;
                }
            });
        }
    });
}

/// What the last run executed, with a button to copy it.
fn provenance_panel(ui: &mut egui::Ui, id: ToolId, p: &acd_tools::Provenance) {
    egui::CollapsingHeader::new("What was run")
        .id_salt(("tool_provenance", id))
        .show(ui, |ui| {
            let lines = p.lines();
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(lines.join("\n"));
            }
            for l in &lines {
                ui.label(RichText::new(l).monospace().size(12.0));
            }
        });
}

/// Mesh and solver options of the CFD tools (`[tools.cfd]`): shared by SU2 and OpenFOAM, plus the
/// OpenFOAM prism-layer settings.
fn cfd_options(state: &mut State, ui: &mut egui::Ui, id: ToolId) {
    let running = state.jobs[index(id)].running();
    let before = state.settings.cfd.clone();
    ui.add_enabled_ui(!running, |ui| {
        egui::CollapsingHeader::new("Mesh and solver options")
            .default_open(id == ToolId::Openfoam)
            .id_salt(("cfd_opts", id.name()))
            .show(ui, |ui| {
                let c = &mut state.settings.cfd;
                egui::Grid::new(("cfd_grid", id.name()))
                    .num_columns(2)
                    .spacing([8.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("Iterations per angle");
                        ui.add(egui::DragValue::new(&mut c.iterations).speed(10.0).range(1..=20000))
                            .on_hover_text("Solver iteration limit; a few hundred are needed away from zero angle of attack");
                        ui.end_row();
                        ui.label("Chord elements");
                        ui.add(egui::DragValue::new(&mut c.chord_elements).range(6..=400))
                            .on_hover_text("Surface elements along the mean chord (mesh fineness); the layered OpenFOAM mesh rounds this to a power-of-two refinement level");
                        ui.end_row();
                        ui.label("Farfield (chords)");
                        ui.add(egui::DragValue::new(&mut c.farfield_chords).speed(0.5).range(2.0..=100.0));
                        ui.end_row();
                        if id == ToolId::Openfoam {
                            ui.label("Prism layers");
                            ui.checkbox(&mut c.boundary_layer, "snappyHexMesh layers on the full wing")
                                .on_hover_text("Off: Gmsh tetrahedra on a half wing, y+ is whatever the mesh gives. On: a hex-dominant mesh whose first cell is sized for the target y+");
                            ui.end_row();
                            ui.add_enabled_ui(c.boundary_layer, |ui| {
                                ui.label("Target wall y+");
                            });
                            ui.add_enabled(
                                c.boundary_layer,
                                egui::DragValue::new(&mut c.target_y_plus).speed(1.0).range(0.5..=300.0),
                            )
                            .on_hover_text("30 suits wall functions; about 1 resolves the wall but needs many more layers");
                            ui.end_row();
                            ui.add_enabled_ui(c.boundary_layer, |ui| {
                                ui.label("Edge refinement levels");
                            });
                            ui.add_enabled(
                                c.boundary_layer,
                                egui::DragValue::new(&mut c.curvature_levels).range(0..=4),
                            )
                            .on_hover_text("Extra halvings of the cell size on the leading edge and feature edges; each level multiplies the cell count");
                            ui.end_row();
                        }
                    });
            });
    });
    if state.settings.cfd != before {
        state.cfd_edited = true;
    }
}

fn log_panel(state: &mut State, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Log").strong());
        for (k, id) in ToolId::ALL.iter().enumerate() {
            let busy = state.jobs[k].running();
            ui.selectable_value(
                &mut state.selected,
                k,
                if busy {
                    format!("{id} ...")
                } else {
                    id.name().to_string()
                },
            );
        }
        if ui.small_button("Clear").clicked() {
            state.jobs[state.selected].log.clear();
        }
    });
    let log = &state.jobs[state.selected].log;
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if log.is_empty() {
                ui.label(RichText::new("No output yet.").italics());
            }
            for l in log {
                ui.label(RichText::new(l).monospace().size(12.0));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_path_box_keeps_the_project_tool_path() {
        let mut st = State::default();
        st.settings.config_mut(ToolId::Su2).path = Some(PathBuf::from("/opt/su2/SU2_CFD"));
        let i = ToolId::ALL.iter().position(|t| *t == ToolId::Su2).unwrap();
        assert_eq!(
            st.settings_with_paths().config(ToolId::Su2).path,
            Some(PathBuf::from("/opt/su2/SU2_CFD"))
        );
        st.paths[i] = "/usr/bin/su2".into();
        assert_eq!(
            st.settings_with_paths().config(ToolId::Su2).path,
            Some(PathBuf::from("/usr/bin/su2"))
        );
    }

    #[test]
    fn model_inputs_follow_the_project_tools_table() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/class_transport_rcaide.toml"
        ))
        .unwrap();
        let p = acd_core::project::Project::from_toml(&text).unwrap();
        let mut st = State::default();
        let defaults = st.settings.inputs.aspect_ratio;
        st.sync_project_tools(&p);
        let want = ToolSettings::from_project_toml(&text).unwrap().inputs;
        assert_eq!(st.settings.inputs.aspect_ratio, want.aspect_ratio);
        assert_eq!(st.settings.inputs.sweep_le_deg, want.sweep_le_deg);
        assert_ne!(
            st.settings.inputs.aspect_ratio, defaults,
            "the example sets a non-default aspect ratio"
        );
        // unchanged table: user edits in the panel are kept
        st.settings.inputs.aspect_ratio = 7.5;
        st.sync_project_tools(&p);
        assert_eq!(st.settings.inputs.aspect_ratio, 7.5);
    }

    #[test]
    fn transition_switch_writes_the_transition_case() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/oml_rotorcraft_tiltrotor.toml"
        ))
        .unwrap();
        let p = acd_core::project::Project::from_toml(&text).unwrap();
        let sol = acd_core::solve::solve(&p);
        let egui = egui::Context::default();
        let ctx = Ctx {
            project: &p,
            solution: Some(&sol),
            results: &[],
            units: UnitSystem::default(),
            egui: &egui,
            solve_ms: 0.0,
            solving: false,
            project_path: None,
        };
        let mut st = State::default();
        let deck = |st: &State| {
            let m = st.build_model(&ctx, ToolId::Flowunsteady).unwrap();
            acd_tools::tool_for(ToolId::Flowunsteady)
                .build_deck(&m, st.settings.config(ToolId::Flowunsteady))
                .unwrap()
                .files[0]
                .1
                .clone()
        };
        assert!(!deck(&st).contains("tilting_systems"), "off: steady flight");
        st.settings.inputs.flowunsteady_transition = true; // what the switch sets
        let d = deck(&st);
        assert!(d.contains("tilting_systems=Tuple(tilts)") && d.contains("rpm_cruise_ratio"));
    }

    #[test]
    fn index_matches_all() {
        for (k, id) in ToolId::ALL.iter().enumerate() {
            assert_eq!(index(*id), k);
        }
    }

    #[test]
    fn log_is_capped() {
        let mut l = Vec::new();
        for k in 0..MAX_LOG_LINES + 50 {
            push_log(&mut l, k.to_string());
        }
        assert_eq!(l.len(), MAX_LOG_LINES);
        assert_eq!(l[0], "50");
    }

    #[test]
    fn material_presets_apply() {
        let mut s = ToolSettings::default();
        apply_material(&mut s, 3);
        assert_eq!(s.inputs.youngs_modulus_pa, 205.0e9);
        assert_eq!(s.inputs.material_density, 7850.0);
    }

    #[test]
    fn badges_cover_every_level() {
        assert_eq!(verification_badge(Verification::Documented).0, "verified");
        assert_eq!(
            verification_badge(Verification::TemplateOnly).0,
            "template only"
        );
        assert_eq!(
            verification_badge(Verification::Partial).0,
            "partly verified"
        );
    }

    #[test]
    fn cfd_polar_comes_from_cd0_and_k1() {
        let mut r = ToolResult::new(ToolId::Su2);
        assert!(cfd_polar_from(&r).is_none());
        r.extra.insert("cd0".into(), 0.021);
        r.extra.insert("k1".into(), 0.07);
        r.extra.insert("cl_alpha_per_deg".into(), 0.09);
        let c = cfd_polar_from(&r).unwrap();
        assert_eq!((c.cd0, c.k1, c.cl_alpha_per_deg), (0.021, 0.07, Some(0.09)));
        r.extra.insert("k1".into(), -1.0);
        assert!(cfd_polar_from(&r).is_none());
    }

    #[test]
    fn result_rows_only_show_provided_fields() {
        let mut r = ToolResult::new(ToolId::Calculix);
        r.tip_deflection_m = Some(0.5);
        r.max_von_mises_pa = Some(250e6);
        r.extra.insert("foo".into(), 1.0);
        r.elapsed_s = 2.0;
        let rows = result_rows(&r, UnitSystem::Si);
        let keys: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(
            keys,
            ["Tip deflection", "Peak von Mises", "foo", "Run time"]
        );
        assert_eq!(rows[1].1, "250.00 MPa");
    }

    #[test]
    fn path_overrides_flow_into_settings() {
        let mut s = State::default();
        s.paths[index(ToolId::Mbdyn)] = "  /opt/mbdyn  ".into();
        let t = s.settings_with_paths();
        assert_eq!(
            t.mbdyn.path.as_deref(),
            Some(std::path::Path::new("/opt/mbdyn"))
        );
        assert!(t.dust.path.is_none());
    }

    #[test]
    fn edited_cfd_options_are_handed_over_once() {
        let mut s = State::default();
        assert!(s.take_cfd_options().is_none());
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |c| {
            egui::CentralPanel::default().show(c, |ui| cfd_options(&mut s, ui, ToolId::Su2));
        });
        assert!(
            s.take_cfd_options().is_none(),
            "drawing alone is not an edit"
        );
        s.settings.cfd.iterations = 123;
        s.cfd_edited = true;
        assert_eq!(s.take_cfd_options().unwrap().iterations, 123);
        assert!(s.take_cfd_options().is_none());
        // The stored table round-trips into the settings the Tools tab reads back.
        let mut p = acd_core::project::Project::from_toml(include_str!(
            "../../../examples/class_light.toml"
        ))
        .unwrap();
        let mut tools = toml::map::Map::new();
        s.settings.cfd.boundary_layer = true;
        tools.insert(
            "cfd".into(),
            toml::Value::try_from(&s.settings.cfd).unwrap(),
        );
        p.tools = Some(toml::Value::Table(tools));
        // ... and survive saving and reopening the project file.
        let reopened =
            acd_core::project::Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        let mut t = State::default();
        t.sync_project_tools(&reopened);
        assert!(t.settings.cfd.boundary_layer && t.settings.cfd.iterations == 123);
    }

    #[test]
    fn cfd_options_reach_the_openfoam_deck() {
        let mut s = State::default();
        s.settings.cfd.boundary_layer = true;
        s.settings.cfd.target_y_plus = 60.0;
        s.settings.cfd.curvature_levels = 3;
        let t = s.settings_with_paths();
        let m = AircraftModel::new(
            "ui",
            16.0,
            1100.0,
            &acd_tools::settings::ModelInputs::default(),
        )
        .unwrap();
        let d = tool_for(ToolId::Openfoam)
            .build_deck_with(&m, t.config(ToolId::Openfoam), &t.cfd)
            .unwrap();
        assert!(d.files.iter().any(|(n, _)| n == "wing_stl.geo"));
        // Egui draws the option block without panicking, enabled and while a job runs.
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |c| {
                egui::CentralPanel::default()
                    .show(c, |ui| cfd_options(&mut s, ui, ToolId::Openfoam));
            });
        }
    }

    #[test]
    fn finished_events_update_job_and_ignore_stale_ids() {
        let ctx = egui::Context::default();
        let mut s = State::default();
        let i = index(ToolId::Dust);
        s.jobs[i].job_id = 7;
        s.job_tx
            .send(JobEvent {
                job: 6,
                tool: ToolId::Dust,
                kind: JobEventKind::Step("old".into()),
            })
            .unwrap();
        s.job_tx
            .send(JobEvent {
                job: 7,
                tool: ToolId::Dust,
                kind: JobEventKind::Log(acd_tools::Stream::Stdout, "hello".into()),
            })
            .unwrap();
        s.job_tx
            .send(JobEvent {
                job: 7,
                tool: ToolId::Dust,
                kind: JobEventKind::Finished(Box::new(Err(acd_tools::ToolError::NotFound(
                    ToolId::Dust,
                )))),
            })
            .unwrap();
        s.poll(&ctx);
        assert!(s.jobs[i].step.is_empty());
        assert_eq!(s.jobs[i].log[0], "hello");
        assert!(matches!(s.jobs[i].result, Some(Err(_))));
    }
}
