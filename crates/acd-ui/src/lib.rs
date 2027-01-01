mod a11y;
mod advanced;
mod assistant;
mod assistant_app;
mod assistant_edit;
mod assistant_net;
mod assistant_store;
mod controls;
mod diagnostics;
mod draft_ui;
mod files;
mod focus;
mod gallery;
mod guide_link;
mod help;
mod history_ui;
mod inspector;
mod layout;
mod macmenu;
mod nav;
mod notation;
mod palette;
mod plat;
mod plotshell;
mod policy;
mod prefs;
mod recovery;
mod settings_ui;
mod sig;
mod stages;
mod start;
mod status;
mod study_ui;
mod surface3d;
#[cfg(not(target_arch = "wasm32"))]
mod sync_ui;
#[cfg(target_arch = "wasm32")]
#[path = "sync_ui_web.rs"]
mod sync_ui;
#[cfg(any(target_arch = "wasm32", test))]
mod sync_web_core;
mod tab_aerobuild;
mod tab_analysis;
mod tab_brief;
mod tab_builder;
mod tab_compare;
mod tab_detail;
mod tab_diagram;
mod tab_editor;
mod tab_energy;
mod tab_explain;
mod tab_fleet;
mod tab_learn;
mod tab_loads;
mod tab_mdo;
mod tab_oml;
mod tab_oml_view;
mod tab_overview;
mod tab_perf;
mod tab_propenv;
mod tab_structure;
mod tab_studies;
mod tab_studies_edit;
mod tab_studies_edit_concepts;
mod tab_studies_edit_qfd;
mod tab_surrogate;
mod tab_validation;
mod tab_vehicle;
mod tab_vlm;
mod unsaved;
mod view3d;
mod wizard;
/// Key under which the editor leaves the project as it was before a requirements import (see `editor::sections`).
pub(crate) const PRE_IMPORT: &str = "pre_requirements_import_project";
mod airfoil_ui;
mod report_baselines;
mod tab_pareto;
mod tab_prop;
mod tab_report;
mod tab_requirements;
mod tab_tools;
mod tab_trades;
mod tab_uncertainty;
mod tab_versions;
mod tab_vtol;
mod theme;
mod touch;
mod versions_history;
// Release-notes parser: the desktop uses the acd-update crate; the browser build (which cannot
// link its network code) compiles the same pure file directly.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use acd_update::notes;
#[cfg(target_arch = "wasm32")]
#[path = "../../acd-update/src/notes.rs"]
pub(crate) mod notes;
#[cfg(not(target_arch = "wasm32"))]
mod updater;
#[cfg(target_arch = "wasm32")]
#[path = "updater_web.rs"]
mod updater;
mod updater_view;
mod worker;

use acd_core::layout::Layout;
use acd_core::library::{self, Params};
use acd_core::methods::Method;
use acd_core::sizing::Objective;
use acd_core::units::{Dim, UnitSystem};
use acd_core::weights::{
    Adjust, FittedClass, RaymerClass, RoskamClass, TransportGeometry, WeightModel,
};
use acd_core::{Project, Solution};
use eframe::egui::{
    self, vec2, Align, Color32, CornerRadius, Id, Pos2, Rect, RichText, Sense, Stroke, UiBuilder,
};
use std::path::PathBuf;
use worker::{Request, Worker};

const EXAMPLE: &str = include_str!("../../../examples/fighter.toml");
const SIDEBAR_W_DESKTOP: f32 = 310.0;
const TAB_FADE_S: f64 = 0.14;

use layout::{SIDEBAR_MAX_W, SIDEBAR_MIN_W};

fn sidebar_w() -> f32 {
    if touch::is_touch() {
        360.0
    } else {
        let w = layout::sidebar_user_w();
        if w >= SIDEBAR_MIN_W {
            w.min(SIDEBAR_MAX_W)
        } else {
            SIDEBAR_W_DESKTOP
        }
    }
}

/// Read-only view of the application state handed to each tab.
pub struct Ctx<'a> {
    pub project: &'a Project,
    /// Result for the project's own method (None while the first solve runs).
    pub solution: Option<&'a Solution>,
    /// Primary result first, then overlay methods.
    pub results: &'a [(Method, Solution)],
    pub units: UnitSystem,
    pub egui: &'a egui::Context,
    /// Duration of the last completed solve (ms).
    pub solve_ms: f64,
    /// True while a solve is running in the worker.
    pub solving: bool,
    /// File the project was loaded from or saved to; None for a new or example project. Relative
    /// paths inside the project (the `[oml] propeller` file) resolve against its folder.
    pub project_path: Option<&'a std::path::Path>,
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Tab {
    Overview,
    Editor,
    Requirements,
    Learn,
    Diagram,
    Surface,
    Buildup,
    Loads,
    Structure,
    Performance,
    Energy,
    Vehicle,
    PropEnv,
    Studies,
    Pareto,
    Sensitivity,
    Uncertainty,
    Surrogate,
    Optimizer,
    Tools,
    Propeller,
    Vtol,
    Builder,
    Layout,
    Report,
    Fleet,
    Versions,
    Validation,
    Compare,
    Brief,
}

/// Tab-bar menu that lists the optional modules with a switch each, so one can be turned on (or
/// off) on purpose. A module the project implies is on without any choice being stored.
fn modules_menu(ui: &mut egui::Ui, p: &mut Project, dirty: &mut bool) {
    use acd_core::modules::{is_on, set, Module};
    ui.menu_button("Modules", |ui| {
        ui.set_min_width(300.0);
        ui.label(
            RichText::new("Show only what applies to this aircraft")
                .small()
                .weak(),
        );
        ui.add_space(4.0);
        for m in Module::ALL {
            let mut on = is_on(p, m);
            ui.horizontal(|ui| {
                if controls::switch(ui, &mut on).changed() {
                    set(p, m, on);
                    *dirty = true;
                }
                ui.label(RichText::new(m.label()).strong());
            });
            ui.label(RichText::new(m.blurb()).small().weak());
            ui.add_space(4.0);
        }
    });
}

/// Tabs that can be pinned in the side pane: read-only views that make sense beside an editor.
const PINNABLE: [(Tab, &str); 4] = [
    (Tab::Diagram, "the Constraint diagram"),
    (Tab::Overview, "the Overview"),
    (Tab::Buildup, "the Weight buildup"),
    (Tab::Surface, "the 3D surface"),
];

/// Palette entries drawn from the project's own content: parameters, help topics, recent projects
/// and constraints. Each says what it is, so a hit is never mistaken for a command.
fn palette_content(
    project: &Project,
    start: &start::State,
) -> Vec<(String, &'static str, palette::Action)> {
    use palette::Action as A;
    let mut v = Vec::new();
    for (i, s) in acd_core::symbols::SYMBOLS.iter().enumerate() {
        v.push((
            format!("{} {} ({})", s.key, s.name, s.unit),
            "Parameter",
            A::Param(i),
        ));
    }
    for (i, t) in help::content::TOPICS.iter().enumerate() {
        v.push((t.title.to_string(), "Help topic", A::Help(i)));
    }
    for (i, r) in start.recent_list().iter().enumerate() {
        v.push((format!("Open {}", r.name), "Recent project", A::Recent(i)));
    }
    for (i, c) in project.constraints.iter().enumerate() {
        v.push((
            format!("Constraint {}", c.name),
            "Requirement",
            A::Constraint(i),
        ));
    }
    v
}

/// The app tab a tutorial step points at.
fn goto_tab(g: tab_learn::Goto) -> Tab {
    use tab_learn::Goto;
    match g {
        Goto::Overview => Tab::Overview,
        Goto::Editor => Tab::Editor,
        Goto::Requirements => Tab::Requirements,
        Goto::Diagram => Tab::Diagram,
        Goto::Optimizer => Tab::Optimizer,
        Goto::Report => Tab::Report,
        Goto::Layout => Tab::Layout,
        Goto::Vtol => Tab::Vtol,
        Goto::Mission => Tab::Brief,
        Goto::Compare => Tab::Compare,
    }
}

impl Tab {
    /// Live-tinkering tabs show the quick-controls sidebar; form-style tabs have their own editors and keep full width.
    fn uses_sidebar(self) -> bool {
        matches!(
            self,
            Tab::Overview | Tab::Diagram | Tab::Surface | Tab::Buildup | Tab::Pareto
        )
    }
    const ALL: &'static [(Tab, &'static str)] = &[
        (Tab::Overview, "Overview"),
        (Tab::Brief, "Mission"),
        (Tab::Editor, "Editor"),
        (Tab::Requirements, "Requirement sets"),
        (Tab::Learn, "Learn"),
        (Tab::Diagram, "Diagram"),
        (Tab::Surface, "3D surface"),
        (Tab::Buildup, "Buildup"),
        (Tab::Loads, "Loads"),
        (Tab::Structure, "Structural sizing"),
        (Tab::Performance, "Performance"),
        (Tab::Energy, "Energy"),
        (Tab::Vehicle, "Vehicle studies"),
        (Tab::PropEnv, "Propulsion"),
        (Tab::Studies, "Design studies"),
        (Tab::Pareto, "Trade study"),
        (Tab::Sensitivity, "Sensitivity"),
        (Tab::Uncertainty, "Uncertainty"),
        (Tab::Surrogate, "Surrogates"),
        (Tab::Optimizer, "OpenMDAO"),
        (Tab::Tools, "Tools"),
        (Tab::Propeller, "Propeller"),
        (Tab::Vtol, "Vertical lift"),
        (Tab::Builder, "Configuration builder"),
        (Tab::Layout, "Layout / OML"),
        (Tab::Report, "Reports"),
        (Tab::Fleet, "Aircraft database"),
        (Tab::Versions, "Versions"),
        (Tab::Validation, "Validation"),
        (Tab::Compare, "Compare"),
    ];

    /// Tabs that read the sized design (the others work on inputs, or do not need a result).
    fn needs_sizing(self) -> bool {
        !matches!(
            self,
            Tab::Editor
                | Tab::Requirements
                | Tab::Learn
                | Tab::Tools
                | Tab::Vtol
                | Tab::Fleet
                | Tab::Versions
                | Tab::Validation
                | Tab::Brief
        )
    }

    /// The optional module a tab belongs to; the tab is shown only while that module is on.
    fn module(self) -> Option<acd_core::modules::Module> {
        use acd_core::modules::Module;
        match self {
            Tab::Vtol => Some(Module::VerticalLift),
            Tab::Propeller => Some(Module::Propeller),
            Tab::Energy => Some(Module::Electric),
            _ => None,
        }
    }

    /// Whether the tab applies to this project (its module is on, or it has no module).
    fn visible(self, p: &Project) -> bool {
        self.module().is_none_or(|m| acd_core::modules::is_on(p, m))
    }

    /// Tabs shown in the tab bar. The external-tool tab starts other programs, which an iPad
    /// cannot do, so it is hidden there (see `touch::companion_note`). The optimizer tab stays: it
    /// uses the built-in Rust engine (`plat::native_only`).
    fn shown() -> Vec<(Tab, &'static str)> {
        Self::ALL
            .iter()
            .copied()
            .filter(|(t, _)| !(touch::forced() && matches!(t, Tab::Tools)))
            .collect()
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Family {
    Simple,
    Raymer,
    Roskam,
    Fitted,
    Transport,
}

fn family(w: &WeightModel) -> Family {
    match w {
        WeightModel::Simple => Family::Simple,
        WeightModel::Raymer { .. } | WeightModel::RaymerCustom { .. } => Family::Raymer,
        WeightModel::Fitted { .. } => Family::Fitted,
        WeightModel::TorenbeekTransport(_) => Family::Transport,
        _ => Family::Roskam,
    }
}

/// Full-width combo box with its caption above it (keeps long entries from pushing the label out of the sidebar).
fn combo(ui: &mut egui::Ui, label: &str) -> egui::ComboBox {
    ui.add_space(2.0);
    ui.label(RichText::new(label).small().weak());
    egui::ComboBox::from_id_salt(label)
        .width(ui.available_width() - 6.0)
        .truncate()
}

struct App {
    project: Project,
    results: Vec<(Method, Solution)>,
    /// Generation of the solve that produced `results`.
    results_gen: u64,
    explain: tab_explain::State,
    overlay: Vec<Method>,
    units: UnitSystem,
    tab: Tab,
    worker: Worker,
    generation: u64,
    /// The inputs changed since the last solve was started (not the same as unsaved edits).
    needs_solve: bool,
    solving: bool,
    /// Why the current inputs cannot be solved; the results on screen are then the last valid ones.
    invalid: Option<String>,
    last_solve_ms: f64,
    path_text: String,
    /// In-app project browser (iOS / `ACD_UI_TOUCH=1`), replacing the native file dialogs.
    browser: Option<files::Browser>,
    status: status::Status,
    /// Fingerprint of the project as last saved or loaded (see `unsaved`).
    saved_hash: u64,
    /// An action waiting for the user's answer to the unsaved-changes dialog.
    guard: Option<unsaved::Pending>,
    /// `unsaved()`, refreshed a few times a second; drives the title, the header chip and recovery copies.
    unsaved_now: bool,
    /// Tabs visited, for Alt+Left / Alt+Right.
    nav: nav::History<Tab>,
    /// A tab shown in a side pane next to the main one (not saved).
    pinned: Option<Tab>,
    /// Site policy (read-only mode, marking banner) from `policy.toml`.
    policy: policy::Policy,
    /// The project as loaded or last saved, restored when a read-only policy sees an edit.
    ro_base: Option<Project>,
    unsaved_at: f64,
    /// When the recovery copy was last written, and whether one may exist on disk.
    recovery_at: f64,
    recovery_dirty: bool,
    recovery_offer: Option<recovery::Offer>,
    title_set: String,
    #[cfg(target_arch = "wasm32")]
    unsaved_checked: f64,
    /// Set while a guarded action is being carried out after the user chose Save or Discard.
    skip_guard: bool,
    view: surface3d::View,
    surface_pick: Option<(f64, f64)>,
    pareto: tab_pareto::State,
    trades: tab_trades::State,
    fleet: tab_fleet::State,
    validation: tab_validation::State,
    surrogate: tab_surrogate::State,
    versions: tab_versions::State,
    compare: tab_compare::State,
    uncertainty: tab_uncertainty::State,
    mdo: tab_mdo::State,
    updater: updater::Updater,
    tools: tab_tools::State,
    prop: tab_prop::State,
    vtol: tab_vtol::State,
    report: tab_report::State,
    oml: tab_oml::State,
    builder: tab_builder::State,
    requirements: tab_requirements::State,
    loads: tab_loads::State,
    structure: tab_structure::State,
    vehicle: tab_vehicle::State,
    studies_hist: tab_studies::History,
    overview: tab_overview::State,
    editor: tab_editor::State,
    help: help::State,
    start: start::State,
    wizard: wizard::State,
    /// The project as JSON when the draft's assumed values were last compared (see `sync_draft`).
    draft_snapshot: serde_json::Value,
    learn: tab_learn::State,
    /// The Ask Claude assistant; created when first opened so no key is read at startup.
    assistant: Option<Box<assistant::State>>,
    /// `ACD_UI_ASSISTANT_ASK`: open the assistant and send this question once the first solve is done (QA, docs).
    assistant_ask: Option<String>,
    dark: bool,
    /// No saved or forced theme: track the system light/dark appearance.
    #[cfg(target_os = "macos")]
    menu: Option<macmenu::Menu>,
    sidebar_open: bool,
    inspector_open: bool,
    inspector_left: bool,
    inspector_w: f32,
    layout_saved: layout::Layout,
    /// Last frame's compact-layout state, to close the drawer when the window narrows.
    was_compact: Option<bool>,
    settings: settings_ui::State,
    /// Edit history of the open project (kept in the file as `[[history]]`).
    log: Vec<acd_core::history::HistoryEntry>,
    /// The project as of the last recorded edit (units included).
    logged: Project,
    /// An unrecorded edit is waiting for the user to pause.
    log_pending: Option<web_time::Instant>,
    /// Replaces the generated summary of the next entry (restores, reverts).
    log_label: Option<String>,
    hist_ui: history_ui::State,
    /// Last tab used in each stage, so a click on the rail returns to where you were.
    stage_last: [Option<Tab>; 8],
    /// Steps the user has accepted with the Next button (or by choosing a configuration).
    confirmed: [bool; 8],
    demo_edits: u8,
    sync: sync_ui::State,
    airfoil: airfoil_ui::State,
    palette: Option<palette::State>,
    gallery: Option<gallery::State>,
    tab_since: f64,
    solve_started: Option<web_time::Instant>,
    /// Browser build only: when to add the stability cross-check to the live results (it takes
    /// tens of ms and there is no worker thread, so it waits until the inputs stop changing).
    #[cfg(target_arch = "wasm32")]
    vlm_due: Option<web_time::Instant>,
    fps: Option<(web_time::Instant, u32)>,
    meter: diagnostics::Meter,
    /// Selftest idle probe (ACD_UI_IDLE_SECS): when it started (egui seconds) and the pass counter then.
    idle_probe: Option<(f64, u64)>,
    idle_done: bool,
    /// ACD_UI_SELFTEST=1: visit every tab for a few frames once results exist, then exit (CI smoke test).
    selftest: Option<u32>,
    #[cfg(target_arch = "wasm32")]
    inbox: plat::web::Inbox,
    /// ACD_UI_SHOT=<dir>: save a PNG of every tab into <dir>, then exit (design review).
    shot: Option<(std::path::PathBuf, u32)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut project = Project::from_toml(EXAMPLE).expect("bundled example is valid");
        // Screenshot and demo aid: ACD_UI_PROJECT=<file.toml> starts with that project. A file that
        // cannot be loaded is reported in the status bar (and on stderr), never silently ignored.
        let mut env_status: Option<status::Status> = None;
        match env_project(std::env::var_os("ACD_UI_PROJECT").as_deref()) {
            EnvProject::Unset => {}
            EnvProject::Loaded(loaded, msg) => {
                project = *loaded;
                env_status = Some(status::Status::info(msg));
            }
            EnvProject::Failed(msg) => {
                eprintln!("{msg}");
                env_status = Some(status::Status::error(msg));
            }
        }
        let mut tab = Tab::Overview;
        let mut path_text = String::new();
        let mut status =
            env_status.unwrap_or_else(|| status::Status::info("Example project loaded."));
        // Browser: pick up where the last visit left off.
        #[cfg(target_arch = "wasm32")]
        if let Some(p) =
            plat::web::local_get("avides.project").and_then(|t| Project::from_toml(&t).ok())
        {
            project = p;
            status = status::Status::info("Restored your last project from this browser.");
        }
        // The start screen opens on a plain launch; scripted starts (a file, a tab name, the self-test,
        // ACD_UI_PROJECT) go straight to the app. ACD_UI_START=1 forces it for screenshots.
        let show_start = std::env::var_os("ACD_UI_START").is_some()
            || (prefs::get().show_start
                && std::env::var_os("ACD_UI_SELFTEST").is_none()
                && std::env::var_os("ACD_UI_PROJECT").is_none()
                && std::env::args().nth(1).is_none_or(|a| a.is_empty()));
        // Behind a plain-launch start screen there is no finished aircraft: a blank project (the class
        // only supplies typical starting values, marked "default"). Opening or creating a project
        // replaces it; "Continue to the app" lands on the checklist for the missing inputs.
        if show_start
            && start::launch_enabled()
            && std::env::var_os("ACD_UI_PROJECT").is_none()
            && std::env::var_os("ACD_UI_START").is_none()
            && status.text.starts_with("Example project loaded")
        {
            if let Some(p) = startup_draft(&prefs::get()) {
                project = p;
                status =
                    status::Status::info("New project: set the required inputs to see results.");
            }
        }
        match startup_arg(std::env::args().nth(1).as_deref()) {
            StartArg::Tab(t) => tab = t,
            StartArg::Project(path) => match read_project(&path) {
                Ok(p) => {
                    project = p;
                    path_text = path.display().to_string();
                    status = status::Status::info(format!("Loaded {}", path.display()));
                }
                Err(e) => status = status::Status::error(format!("Could not load project: {e}")),
            },
            StartArg::None => {}
        }
        touch::init();
        let env_theme = std::env::var("ACD_THEME").ok();
        let saved = theme::load_pref();
        // The appearance is the user's setting only. The system appearance is read once here for
        // the first run on desktop; it is never followed afterwards (iPadOS flips it by itself at dusk).
        let system = cc.egui_ctx.system_theme().map(|t| t == egui::Theme::Dark);
        #[cfg(target_arch = "wasm32")]
        let dark = theme::load_access().scheme.is_dark();
        #[cfg(not(target_arch = "wasm32"))]
        let dark = theme::resolve_dark(env_theme.as_deref(), saved, system);
        #[cfg(target_arch = "wasm32")]
        let _ = (saved, system, &env_theme);
        let tab = if Tab::shown().iter().any(|(t, _)| *t == tab) {
            tab
        } else {
            Tab::Overview
        };
        theme::set_access(theme::load_access());
        let saved_layout = layout::load();
        layout::set_sidebar_user_w(saved_layout.sidebar_w);
        theme::install_bundled_fonts(&cc.egui_ctx);
        theme::install_fonts_from_env(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, dark);
        // Retina / HiDPI: egui scales by the window's backing factor; log it so CI output shows it.
        if std::env::var_os("ACD_UI_SELFTEST").is_some() {
            eprintln!(
                "ACD_UI_SELFTEST: pixels_per_point = {}",
                cc.egui_ctx.pixels_per_point()
            );
        }
        #[cfg(target_os = "macos")]
        let menu = {
            let names: Vec<&str> = Tab::ALL.iter().map(|t| t.1).collect();
            macmenu::Menu::install(&names, &cc.egui_ctx)
        };
        advanced::set(prefs::get().advanced || advanced::used_by(&project));
        #[allow(unused_mut)]
        let mut app = App {
            units: project.units,
            project,
            results: Vec::new(),
            results_gen: 0,
            explain: tab_explain::State::new(),
            overlay: Vec::new(),
            tab,
            worker: Worker::spawn(cc.egui_ctx.clone()),
            generation: 0,
            needs_solve: true,
            invalid: None,
            solving: false,
            last_solve_ms: 0.0,
            path_text,
            browser: files::docs_dir().map(|d| {
                files::seed(&d, EXAMPLE);
                let mut b = files::Browser::new(d);
                // Screenshot aid: ACD_UI_PROJECTS=1 starts with the browser open.
                b.open = std::env::var_os("ACD_UI_PROJECTS").is_some();
                b
            }),
            status,
            saved_hash: 0,
            guard: None,
            unsaved_now: false,
            nav: nav::History::new(tab),
            policy: policy::Policy::load(),
            ro_base: None,
            pinned: std::env::var("ACD_UI_PIN").ok().and_then(|v| {
                PINNABLE
                    .iter()
                    .find(|(t, _)| format!("{t:?}").eq_ignore_ascii_case(&v))
                    .map(|x| x.0)
            }),
            unsaved_at: f64::NEG_INFINITY,
            recovery_at: 0.0,
            recovery_dirty: false,
            recovery_offer: None,
            title_set: String::new(),
            #[cfg(target_arch = "wasm32")]
            unsaved_checked: f64::NEG_INFINITY,
            skip_guard: false,
            view: surface3d::View::default(),
            surface_pick: None,
            pareto: Default::default(),
            trades: Default::default(),
            fleet: Default::default(),
            validation: Default::default(),
            surrogate: Default::default(),
            versions: Default::default(),
            compare: Default::default(),
            uncertainty: Default::default(),
            mdo: Default::default(),
            updater: updater::Updater::start(
                std::env::var_os("ACD_UI_SELFTEST").is_some() || touch::forced(),
            ),
            tools: Default::default(),
            prop: Default::default(),
            vtol: Default::default(),
            report: Default::default(),
            oml: Default::default(),
            builder: Default::default(),
            requirements: Default::default(),
            loads: Default::default(),
            structure: Default::default(),
            vehicle: Default::default(),
            studies_hist: Default::default(),
            overview: Default::default(),
            editor: Default::default(),
            help: Default::default(),
            learn: Default::default(),
            assistant: None,
            assistant_ask: std::env::var("ACD_UI_ASSISTANT_ASK").ok(),
            start: start::State::new(show_start),
            draft_snapshot: serde_json::Value::Null,
            wizard: {
                // Screenshot aid: ACD_UI_WIZARD=1 opens the new-project wizard at launch.
                let mut w = wizard::State::default();
                if std::env::var_os("ACD_UI_WIZARD").is_some() {
                    w.start();
                }
                w
            },
            dark,
            #[cfg(target_os = "macos")]
            menu,
            // Screenshot aid: ACD_UI_SETTINGS=1..8 opens Settings on that page.
            settings: settings_ui::State::from_env(),
            log: Vec::new(),
            logged: Project::from_toml(EXAMPLE).expect("bundled example is valid"),
            log_pending: None,
            log_label: None,
            hist_ui: history_ui::State::default(),
            stage_last: [None; 8],
            confirmed: [false; 8],
            demo_edits: 0,
            sync: Default::default(),
            airfoil: Default::default(),
            palette: std::env::var("ACD_UI_PALETTE")
                .ok()
                .and_then(|q| palette::open_with(&q)),
            gallery: std::env::var_os("ACD_UI_SHEET").map(|_| gallery::State::default()),
            sidebar_open: std::env::var_os("ACD_NO_SIDEBAR").is_none(),
            inspector_open: saved_layout.inspector_open,
            inspector_left: saved_layout.inspector_left,
            inspector_w: saved_layout.inspector_w,
            layout_saved: saved_layout,
            was_compact: None,
            tab_since: f64::NEG_INFINITY,
            solve_started: None,
            #[cfg(target_arch = "wasm32")]
            vlm_due: None,
            selftest: std::env::var_os("ACD_UI_SELFTEST").map(|_| 0),
            #[cfg(target_arch = "wasm32")]
            inbox: Default::default(),
            shot: std::env::var_os("ACD_UI_SHOT").map(|d| (d.into(), 0)),
            meter: diagnostics::Meter::new(std::env::var_os("ACD_UI_DIAG").is_some()),
            idle_probe: None,
            idle_done: false,
            fps: std::env::var_os("ACD_UI_FPS").map(|_| (web_time::Instant::now(), 0)),
        };
        // A project given on the command line brings its own edit history; edits are logged against it.
        app.log = std::mem::take(&mut app.project.history);
        let embedded = std::mem::take(&mut app.project.snapshots);
        if !embedded.is_empty() {
            acd_versions::Store::open(tab_versions::dir_for(&app.path_text))
                .import_embedded(&embedded);
        }
        app.logged = app.project.clone();
        // Screenshot aid: ACD_UI_SYNC=1 opens the Sync page; ACD_UI_SYNC=status|pull|push also runs that job.
        if let Ok(v) = std::env::var("ACD_UI_SYNC") {
            if v == "status" || v == "pull" || v == "push" {
                app.sync.auto_run(&cc.egui_ctx, &v);
            } else {
                app.sync.open = true;
            }
        }
        // Double-clicking a .avides (or .acdx, .toml) project passes its path as the first argument.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(arg) = std::env::args_os().nth(1) {
            let path = PathBuf::from(arg);
            if path.is_file() {
                // Nothing is unsaved yet: without this the guard would ask before opening the file.
                app.mark_saved();
                app.load(path);
            }
        }
        let first = app.project.clone();
        app.vtol.adopt(&first);
        app.mark_saved();
        app.check_recovery();
        app
    }

    /// Build a starter project from an existing AVL, OpenVSP, XFLR5 or CPACS model on disk.
    #[cfg(not(target_arch = "wasm32"))]
    fn import_model(&mut self, path: PathBuf) {
        let text = std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned());
        let m = match text {
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
            Ok(t) if acd_oml::import::cpacs_model::is_cpacs_file(&path.to_string_lossy(), &t) => {
                acd_oml::import::cpacs_model::import_text_with_airframe(&path.to_string_lossy(), &t)
            }
            // read from disk so AVL AFILE / BFILE files next to the model are found
            Ok(_) => acd_tools::import::import_file(&path)
                .map(|m| (m, None))
                .map_err(|e| e.to_string()),
        };
        self.finish_import(m);
    }

    /// Ask for a model file to import: a native dialog on desktop, the browser's picker on the web.
    fn import_pick(&mut self, ctx: &egui::Context) {
        let _ = ctx;
        #[cfg(target_arch = "wasm32")]
        plat::web::pick(
            self.inbox.clone(),
            ctx.clone(),
            &["avl", "vsp3", "xml", "cpacs"],
        );
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Aircraft model", &["avl", "vsp3", "xml", "cpacs"])
            .pick_file()
        {
            self.import_model(p);
        }
        #[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
        {
            self.say("Type the model path in the sidebar and press Import.");
        }
    }

    /// Import a model picked in the browser (name and bytes).
    #[cfg(target_arch = "wasm32")]
    fn import_model_bytes(&mut self, name: &str, bytes: &[u8]) {
        let m = acd_oml::import::cpacs_model::import_text_with_airframe(
            name,
            &String::from_utf8_lossy(bytes),
        );
        self.finish_import(m);
    }

    fn finish_import(
        &mut self,
        m: Result<(acd_tools::import::ImportedModel, Option<acd_oml::Airframe>), String>,
    ) {
        let (m, exact) = match m {
            Ok(m) => m,
            Err(e) => {
                self.fail(format!("Could not import model: {e}"));
                return;
            }
        };
        match imported_project(&m, exact.as_ref()) {
            Ok((p, in_builder)) => {
                let note = if m.experimental {
                    " (experimental importer: check the geometry)"
                } else {
                    ""
                };
                self.set_project(
                    p,
                    format!(
                        "Imported {} model '{}'{note}. Sizing values are placeholders, edit them.{}",
                        m.format.label(),
                        m.name,
                        if in_builder {
                            " The geometry is in the Configuration builder."
                        } else {
                            ""
                        }
                    ),
                );
            }
            Err(e) => self.fail_help(
                format!("Imported model is not a valid project: {e}"),
                "errors.load",
            ),
        }
    }

    /// A value changed by any control (sidebar slider, editor, optimizer) is no longer an assumed
    /// starting value of a new project's draft.
    fn sync_draft(&mut self) {
        let Some(mut d) = self.project.draft.clone() else {
            self.draft_snapshot = serde_json::Value::Null;
            return;
        };
        let now = serde_json::to_value(&self.project).unwrap_or_default();
        for ptr in d
            .defaults
            .iter()
            .chain(&d.required)
            .cloned()
            .collect::<Vec<_>>()
        {
            if let Some(old) = self.draft_snapshot.pointer(&ptr) {
                if now.pointer(&ptr) != Some(old) {
                    d.mark_set(&ptr);
                }
            }
        }
        self.project.draft = Some(d);
        self.draft_snapshot = now;
    }

    /// Show a result or confirmation on the status line.
    fn say(&mut self, text: impl Into<String>) {
        self.status = status::Status::info(text);
    }

    /// A failure with a help link to the topic that explains it.
    fn fail_help(&mut self, text: impl Into<String>, topic: &'static str) {
        self.status = status::Status::error(text).with_help(topic);
    }

    /// Show a failure on the status line (drawn in red).
    fn fail(&mut self, text: impl Into<String>) {
        self.status = status::Status::error(text);
    }

    fn set_project(&mut self, mut p: Project, msg: String) {
        self.confirmed = [false; 8];
        self.report.forget_saved();
        advanced::set(prefs::get().advanced || advanced::used_by(&p));
        self.draft_snapshot = serde_json::to_value(&p).unwrap_or_default();
        self.studies_hist.clear();
        self.vtol.adopt(&p);
        self.units = p.units;
        // A project loaded from a file brings its own edit history.
        self.log = std::mem::take(&mut p.history);
        // Saved versions that came with the file join this project's version store.
        let embedded = std::mem::take(&mut p.snapshots);
        if !embedded.is_empty() {
            let st = acd_versions::Store::open(tab_versions::dir_for(&self.path_text));
            if st.import_embedded(&embedded) > 0 {
                self.versions.refresh();
            }
        }
        self.logged = p.clone();
        self.log_pending = None;
        self.log_label = None;
        self.project = p;
        self.say(msg);
        self.needs_solve = true;
        self.mark_saved();
    }

    /// Standard desktop shortcuts: Cmd on macOS, Ctrl elsewhere. O opens a project, S saves it, 1..9 and 0 pick a tab,
    /// B shows or hides the sidebar.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        // F1: help for the error on the status line if there is one, else for the tab.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            let key = self
                .status
                .help
                .filter(|_| self.status.level == status::Level::Error)
                .unwrap_or_else(|| help::topic_for_tab(self.tab));
            help::request(ctx, key);
        }
        // With the native menu installed its key equivalents own these shortcuts.
        #[cfg(target_os = "macos")]
        if self.menu.is_some() {
            return;
        }
        use egui::{Key, Modifiers};
        let cmd = Modifiers::COMMAND;
        let (open, save, side, stage, in_stage, cycle, back, fwd) = ctx.input_mut(|i| {
            let digits = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
                Key::Num9,
            ];
            // Ctrl+Alt+digit first, so Ctrl+digit does not also fire on the same key press.
            let in_stage = digits
                .iter()
                .position(|k| i.consume_key(cmd | Modifiers::ALT, *k));
            let stage = digits.iter().position(|k| i.consume_key(cmd, *k));
            let cycle = if i.consume_key(cmd | Modifiers::SHIFT, Key::Tab) {
                Some(false)
            } else if i.consume_key(cmd, Key::Tab) {
                Some(true)
            } else {
                None
            };
            let back = i.consume_key(Modifiers::ALT, Key::ArrowLeft)
                || i.pointer.button_pressed(egui::PointerButton::Extra1);
            let fwd = i.consume_key(Modifiers::ALT, Key::ArrowRight)
                || i.pointer.button_pressed(egui::PointerButton::Extra2);
            (
                i.consume_key(cmd, Key::O),
                i.consume_key(cmd, Key::S),
                i.consume_key(cmd, Key::B),
                stage,
                in_stage,
                cycle,
                back,
                fwd,
            )
        });
        // Ctrl+1 to 8: the steps, then Analyze and Help, in both the staged and the flat tab bar.
        if let Some(st) = stage.and_then(|k| stages::Stage::ALL.get(k)) {
            let i = stages::Stage::ALL.iter().position(|s| s == st).unwrap_or(0);
            if let Some(t) = self.stage_last[i]
                .filter(|t| t.visible(&self.project))
                .or_else(|| st.tabs().iter().copied().find(|t| t.visible(&self.project)))
            {
                self.tab = t;
            }
        }
        // The tabs of the stage that is showing, in strip order.
        let strip: Vec<Tab> = stages::Stage::of(self.tab)
            .tabs()
            .iter()
            .copied()
            .filter(|t| t.visible(&self.project))
            .collect();
        // Ctrl+Alt+1 to 9: the nth tab of the current stage.
        if let Some(t) = in_stage.and_then(|k| strip.get(k)) {
            self.tab = *t;
        }
        // Ctrl+Tab / Ctrl+Shift+Tab: the next / previous tab of the strip.
        if let Some(next) = cycle {
            if let Some(i) = strip.iter().position(|t| *t == self.tab) {
                let n = strip.len();
                self.tab = strip[if next { (i + 1) % n } else { (i + n - 1) % n }];
            }
        }
        if back {
            self.nav_back();
        }
        if fwd {
            self.nav_forward();
        }
        if side {
            self.sidebar_open = !self.sidebar_open;
        }
        if open {
            self.open_dialog(ctx);
        }
        if save {
            self.save_dialog(false);
        }
    }

    /// Choose a project file and load it (Windows and macOS only; elsewhere the path box is used).
    fn open_dialog(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        plat::web::pick(self.inbox.clone(), ctx.clone(), &["avides", "acdx", "toml"]);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = ctx;
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Project", &["avides", "acdx", "toml"])
            .pick_file()
        {
            self.load(p);
        }
    }

    /// Save to the current path, or ask for one (always asks when `as_new`).
    fn save_dialog(&mut self, as_new: bool) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = as_new;
            self.download_project();
        }
        #[cfg(any(windows, target_os = "macos"))]
        if !as_new && !self.path_text.is_empty() {
            self.save(PathBuf::from(self.path_text.clone()));
        } else if let Some(p) = rfd::FileDialog::new()
            .add_filter("Project (.avides)", &["avides"])
            .add_filter("TOML", &["toml"])
            .set_file_name("project.avides")
            .save_file()
        {
            self.path_text = p.display().to_string();
            self.save(p);
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = as_new;
    }

    /// Carry out a native-menu choice.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn menu_action(&mut self, ctx: &egui::Context, a: macmenu::Action) {
        use macmenu::Action as A;
        let now = ctx.input(|i| i.time);
        match a {
            A::CheckForUpdates => ctx.open_url(egui::OpenUrl::new_tab(
                "https://github.com/BennyGodwinM/Constraint-Optimization/releases/latest",
            )),
            A::Open => self.open_dialog(ctx),
            A::Save => self.save_dialog(false),
            A::SaveAs => self.save_dialog(true),
            A::ExportReport => self.goto(Tab::Report, now),
            A::Undo | A::Redo | A::SelectAll => {
                let key = if a == A::SelectAll {
                    egui::Key::A
                } else if a == A::Undo {
                    egui::Key::Z
                } else {
                    egui::Key::Y
                };
                ctx.input_mut(|i| {
                    i.events.push(egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::COMMAND,
                    })
                });
            }
            A::Cut => ctx.input_mut(|i| i.events.push(egui::Event::Cut)),
            A::Copy => ctx.input_mut(|i| i.events.push(egui::Event::Copy)),
            // eframe exposes no clipboard read, so the menu item cannot paste on its own.
            A::Paste => self.say("Press Cmd+V to paste into a text field."),
            A::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            A::ToggleTheme => self.set_dark(ctx, !self.dark),
            A::Tab(i) => {
                if let Some(t) = Tab::ALL.get(i) {
                    self.goto(t.0, now);
                }
            }
            A::OpenGuide => help::open(&mut self.help, "guide.quick_tour"),
        }
    }

    /// Browser sync: the open project as (name, file text).
    #[cfg(target_arch = "wasm32")]
    fn project_for_sync(&self) -> Option<(String, String)> {
        let name = if self.project.name.trim().is_empty() {
            "project".to_string()
        } else {
            self.project.name.clone()
        };
        // Includes the edit history, so it follows the project to other devices.
        self.project_toml().ok().map(|t| (name, t))
    }

    /// Browser: hand the project to the browser as a `.acdx` download.
    #[cfg(target_arch = "wasm32")]
    fn download_project(&mut self) {
        if self.refuse_invalid_save() {
            return;
        }
        let mut p = self.project.clone();
        p.units = self.units;
        match toml::to_string_pretty(&p) {
            Ok(t) => {
                self.remember_web(&p.name.clone(), &t);
                plat::web::download("project.avides", t.into_bytes());
                self.mark_saved();
                self.say("Project downloaded.");
            }
            Err(e) => self.fail_help(format!("Could not save project: {e}"), "errors.save"),
        }
    }

    /// Open a project file with the platform's file dialog (browser: upload).
    fn project_open(&mut self, ctx: &egui::Context) {
        let _ = ctx;
        #[cfg(target_arch = "wasm32")]
        plat::web::pick(self.inbox.clone(), ctx.clone(), &["avides", "acdx", "toml"]);
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Project", &["avides", "acdx", "toml"])
            .pick_file()
        {
            self.load(p);
        }
        #[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
        {
            let _ = ctx;
            if let Some(b) = &mut self.browser {
                b.open = true;
                b.refresh();
            } else {
                self.say("Type the project path in the sidebar and press Load.");
            }
        }
    }

    /// Save the project under a new name (browser: download).
    fn project_save_as(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.download_project();
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Project", &["avides", "toml"])
            .set_file_name("project.avides")
            .save_file()
        {
            self.save(p);
        }
        #[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
        if !self.path_text.is_empty() {
            self.save(PathBuf::from(self.path_text.clone()));
        } else {
            self.say("Type a path in the sidebar, then press Save.");
        }
    }

    /// Remember the project as it is now as the saved state.
    fn mark_saved(&mut self) {
        self.saved_hash = sig::project_hash(&self.project_now());
        self.unsaved_now = false;
        self.ro_base = self.policy.read_only.then(|| self.project.clone());
    }

    /// True when the project differs from what was last saved or loaded.
    fn unsaved(&self) -> bool {
        sig::project_hash(&self.project_now()) != self.saved_hash
    }

    /// True when a guarded action must wait for the user: there are unsaved edits and nobody is scripting the app.
    fn needs_confirm(&self) -> bool {
        !self.skip_guard && self.selftest.is_none() && self.shot.is_none() && self.unsaved()
    }

    /// Load a project file, asking first when the open project has unsaved edits.
    fn load(&mut self, path: PathBuf) {
        if self.needs_confirm() {
            self.guard = Some(unsaved::Pending::Load(path));
            return;
        }
        self.load_now(path);
    }

    fn load_now(&mut self, path: PathBuf) {
        match read_project(&path) {
            Ok(p) => {
                self.path_text = path.display().to_string();
                self.start.note(start::recent_from_path(&path));
                self.set_project(p, format!("Loaded {}", path.display()));
                self.check_recovery();
                self.close_start();
            }
            Err(e) => self.fail_help(format!("Could not load project: {e}"), "errors.load"),
        }
    }

    /// The project as TOML, exactly as the desktop app writes it.
    fn project_toml(&self) -> Result<String, String> {
        self.project_toml_with(true)
    }

    /// `snapshots`: also embed the saved versions (`[[snapshots]]`) so they travel with the file.
    fn project_toml_with(&self, snapshots: bool) -> Result<String, String> {
        let mut p = self.project.clone();
        p.units = self.units;
        p.history = self.log_with_pending();
        if snapshots {
            let st = acd_versions::Store::open(tab_versions::dir_for(&self.path_text));
            p.snapshots = st.export_embedded(10);
        }
        toml::to_string_pretty(&p).map_err(|e| e.to_string())
    }

    fn author(&self) -> String {
        prefs::get().author
    }

    /// The project with its units as the user sees them, for comparing against `logged`.
    fn project_now(&self) -> Project {
        let mut p = self.project.clone();
        p.units = self.units;
        p
    }

    /// The edit history including an edit made in the last moments and not yet recorded.
    fn log_with_pending(&self) -> Vec<acd_core::history::HistoryEntry> {
        let mut l = self.log.clone();
        if self.log_pending.is_some() {
            if let Some(mut e) = acd_versions::log::record(
                &self.logged,
                &self.project_now(),
                &self.author(),
                acd_versions::time::now_unix(),
                self.units,
            ) {
                if let Some(t) = &self.log_label {
                    e.summary = t.clone();
                }
                acd_versions::log::push(&mut l, e);
            }
        }
        l
    }

    /// Record the edit made since the last entry once the user has paused for a moment.
    fn record_edit(&mut self, ctx: &egui::Context) {
        let Some(t) = self.log_pending else {
            return;
        };
        let settle = std::time::Duration::from_millis(1200);
        if t.elapsed() < settle {
            ctx.request_repaint_after(settle - t.elapsed());
            return;
        }
        self.flush_log();
    }

    fn flush_log(&mut self) {
        if self.log_pending.take().is_none() {
            return;
        }
        let cur = self.project_now();
        if let Some(mut e) = acd_versions::log::record(
            &self.logged,
            &cur,
            &self.author(),
            acd_versions::time::now_unix(),
            self.units,
        ) {
            if let Some(label) = self.log_label.take() {
                e.summary = label;
            }
            acd_versions::log::push(&mut self.log, e);
            self.logged = cur;
        }
        self.log_label = None;
    }

    /// Put the project back as it was before history entry `i`; recorded as a new entry.
    fn revert_to_before(&mut self, i: usize) {
        self.flush_log();
        let cur = self.project_now();
        match acd_versions::log::revert_before(&cur, &self.log, i) {
            Ok(mut p) => {
                let what = self.log[i].summary.clone();
                p.history.clear();
                self.units = p.units;
                self.project = p;
                self.log_label = Some(format!("Restored to before: {what}"));
                self.log_pending = Some(web_time::Instant::now());
                self.needs_solve = true;
                self.say(format!("Restored to before: {what}"));
            }
            Err(e) => self.fail(format!("Could not restore: {e}")),
        }
    }

    fn browser_action(&mut self, a: files::Action) {
        let Some(dir) = self.browser.as_ref().map(|b| b.dir().to_path_buf()) else {
            return;
        };
        let made = match a {
            files::Action::Close => return,
            files::Action::Open(p) => Ok(p),
            files::Action::New(n) => files::create(&dir, &n, EXAMPLE),
            files::Action::SaveCurrent(n) => self
                .project_toml()
                .and_then(|t| files::create(&dir, &n, &t)),
        };
        match made {
            Ok(p) => {
                self.load(p);
                if let Some(b) = &mut self.browser {
                    b.message.clear();
                    b.open = false;
                    b.refresh();
                }
            }
            Err(e) => {
                if let Some(b) = &mut self.browser {
                    b.message = e;
                }
            }
        }
    }

    /// A project with an impossible input cannot be opened again, so it must not overwrite a file.
    fn refuse_invalid_save(&mut self) -> bool {
        let Some(why) = input_error(&self.project) else {
            return false;
        };
        self.fail_help(
            format!("Not saved: {why}. Correct it, then save."),
            "errors.save",
        );
        true
    }

    fn save(&mut self, path: PathBuf) {
        if self.policy.read_only {
            self.fail_help(
                "Saving is turned off by the site policy (read-only).",
                "errors.save",
            );
            return;
        }
        if self.refuse_invalid_save() {
            return;
        }
        match self
            .project_toml()
            .and_then(|t| std::fs::write(&path, t).map_err(|e| e.to_string()))
        {
            Ok(()) => {
                self.start.note(start::recent_from_path(&path));
                self.mark_saved();
                self.say(format!("Saved {}", path.display()));
            }
            Err(e) => self.fail_help(format!("Could not save project: {e}"), "errors.save"),
        }
    }

    fn poll_worker(&mut self) {
        while let Ok(r) = self.worker.rx.try_recv() {
            if r.generation == self.generation {
                self.results = r.results;
                self.results_gen = r.generation;
                if !r.completed {
                    self.last_solve_ms = r.elapsed.as_secs_f64() * 1e3;
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.vlm_due =
                            Some(web_time::Instant::now() + std::time::Duration::from_millis(400));
                    }
                }
                self.solving = false;
                self.solve_started = None;
            }
        }
    }

    /// Browser build: after the inputs have been still for a moment, run the vortex-lattice
    /// stability cross-check on the live results once (memoised per geometry). The desktop build
    /// does this in the solve worker instead.
    fn complete_stability_when_idle(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        if let Some(due) = self.vlm_due {
            let now = web_time::Instant::now();
            if self.solving {
                self.vlm_due = None;
            } else if now >= due {
                self.vlm_due = None;
                for (_, s) in &mut self.results {
                    s.complete_stability(&self.project);
                }
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = ctx;
    }

    /// Constraint diagram with the collapsible "Explain this design" panel underneath.
    fn diagram_tab(&mut self, ui: &mut egui::Ui) {
        let sel = self.explain.selected.clone();
        let avail = ui.available_height();
        let open = self.explain.open;
        let h = open.then(|| (avail * 0.52).max(260.0));
        let avail_w = ui.available_width();
        let out = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                tab_diagram::diagram(
                    ui,
                    &self.results,
                    self.units,
                    &mut self.fleet,
                    sel.as_deref(),
                    h,
                );
                ui.add_space(8.0);
                let r = egui::CollapsingHeader::new(RichText::new("Explain this design").strong())
                    .open(Some(open))
                    .show(ui, |ui| {
                        if let Some((_, s)) = self.results.first() {
                            tab_explain::show(
                                &mut self.explain,
                                ui,
                                self.results_gen,
                                &self.project,
                                s,
                                self.units,
                            );
                        }
                    });
                if r.header_response.clicked() {
                    self.explain.open = !open;
                }
            });
        note_overflow("Diagram", out.content_size.x, avail_w);
    }

    fn request_solve(&mut self) {
        self.log_pending.get_or_insert_with(web_time::Instant::now);
        // Browser: keep the latest project in localStorage so a reload or a return visit restores it.
        #[cfg(target_arch = "wasm32")]
        {
            if let Ok(t) = self.project_toml_with(false) {
                plat::web::local_set("avides.project", &t);
            }
        }
        self.generation += 1;
        self.invalid = input_error(&self.project);
        if self.invalid.is_some() {
            // Nothing is posted, so the new generation also drops any solve still in flight.
            self.solving = false;
            self.solve_started = None;
            self.needs_solve = false;
            return;
        }
        self.worker.post(Request {
            generation: self.generation,
            project: self.project.clone(),
            overlay: self.overlay.clone(),
        });
        self.solving = true;
        self.solve_started
            .get_or_insert_with(web_time::Instant::now);
        self.needs_solve = false;
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let mut ch = false;
        egui::CollapsingHeader::new("Project").default_open(false).show(ui, |ui| {
            ui.label(egui::RichText::new(&self.project.name).strong());
            ui.horizontal(|ui| {
                #[cfg(any(windows, target_os = "macos"))]
                {
                    if ui.button("Open…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Project", &["avides", "acdx", "toml"]).pick_file() {
                            self.load(p);
                        }
                    }
                    if ui
                        .button("Import model…")
                        .on_hover_text("Start from an AVL (.avl), OpenVSP (.vsp3), XFLR5 (.xml) or CPACS (.cpacs, .xml) model")
                        .clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Aircraft model", &["avl", "vsp3", "xml", "cpacs"])
                            .pick_file()
                        {
                            self.import_model(p);
                        }
                    }
                    if ui.button("Save as…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Project", &["avides", "acdx", "toml"]).set_file_name("project.toml").save_file() {
                            self.save(p);
                        }
                    }
                }
                #[cfg(target_arch = "wasm32")]
                {
                    if ui.button("Open…").on_hover_text("Open a .acdx or .toml project from this device").clicked() {
}
                    if ui.button("Open…").on_hover_text("Open an .avides (or older .acdx / .toml) project from this device").clicked() {
                        plat::web::pick(self.inbox.clone(), ui.ctx().clone(), &["avides", "acdx", "toml"]);
                    }
                    if ui.button("Import model…").on_hover_text("Start from an AVL (.avl), OpenVSP (.vsp3), XFLR5 (.xml) or CPACS (.cpacs, .xml) model from this device").clicked() {
                        plat::web::pick(self.inbox.clone(), ui.ctx().clone(), &["avl", "vsp3", "xml", "cpacs"]);
                    }
                    if ui.button("Save as…").on_hover_text("Download the project as an .avides file").clicked() {
                        self.download_project();
                    }
                }
                if ui.button("Reset").on_hover_text("Reload the bundled example").clicked() {
                    self.set_project(Project::from_toml(EXAMPLE).unwrap(), "Example project loaded.".into());
                }
            });
            if self.browser.is_some() {
                ui.horizontal(|ui| {
                    if ui.button("Projects…").clicked() {
                        if let Some(b) = &mut self.browser {
                            b.open = true;
                            b.refresh();
                        }
                    }
                    let can = !self.path_text.is_empty();
                    if ui.add_enabled(can, egui::Button::new("Save")).clicked() {
                        self.save(PathBuf::from(self.path_text.clone()));
                    }
                });
            } else if !plat::WEB {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.path_text).hint_text("path/to/project.avides").desired_width(if touch::is_touch() { ui.available_width() - 200.0 } else { 150.0 }));
                if ui.button("Load").clicked() && !self.path_text.is_empty() {
                    self.load(PathBuf::from(self.path_text.clone()));
                }
                if ui
                    .button("Import")
                    .on_hover_text("Start from the AVL, OpenVSP, XFLR5 or CPACS model at this path")
                    .clicked()
                    && !self.path_text.is_empty()
                {
                    #[cfg(not(target_arch = "wasm32"))]
                    self.import_model(PathBuf::from(self.path_text.clone()));
                }
                if ui.button("Save").clicked() && !self.path_text.is_empty() {
                    self.save(PathBuf::from(self.path_text.clone()));
                }
            });
            }
            combo(ui, "New from class").selected_text("choose…").show_ui(ui, |ui| {
                for &c in library::classes() {
                    if ui.selectable_label(false, c.label()).clicked() {
                        match library::instantiate(c, &Params::default()) {
                            Ok(mut p) => {
 p.units = if prefs::get().default_si { UnitSystem::Si } else { UnitSystem::Imperial };
 self.set_project(p, format!("New {} project (starting values are placeholders, edit them).", c.label()))
 }
                            Err(e) => self.fail(format!("Could not create project: {e}")),
                        }
                    }
                }
            });
        });
        egui::CollapsingHeader::new("Setup")
            .default_open(true)
            .show(ui, |ui| {
                combo(ui, "Units")
                    .selected_text(match self.units {
                        UnitSystem::Si => "SI".to_string(),
                        u => format!("{u:?}"),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.units, UnitSystem::Si, "SI");
                        ui.selectable_value(&mut self.units, UnitSystem::Imperial, "Imperial");
                    });
                let mut obj = self.project.objective;
                combo(ui, "Minimize")
                    .selected_text(obj.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut obj, Objective::TakeoffWeight, "takeoff weight");
                        ui.selectable_value(&mut obj, Objective::EmptyWeight, "empty weight");
                        ui.selectable_value(&mut obj, Objective::FuelWeight, "fuel weight");
                    });
                if obj != self.project.objective {
                    self.project.objective = obj;
                    ch = true;
                }
                let mut m = self.project.method;
                combo(ui, "Method")
                    .selected_text(m.label())
                    .show_ui(ui, |ui| {
                        for &x in Method::ALL.iter() {
                            ui.selectable_value(&mut m, x, x.label())
                                .on_hover_text(x.citation());
                        }
                    });
                if m != self.project.method {
                    self.project.method = m;
                    ch = true;
                }
                if advanced::on() {
                    ui.label("Overlay methods on the diagram:");
                }
                ui.horizontal_wrapped(|ui| {
                    if !advanced::on() {
                        return;
                    }
                    for &x in Method::ALL.iter() {
                        let mut on = self.overlay.contains(&x);
                        if ui.checkbox(&mut on, x.label()).changed() {
                            if on {
                                self.overlay.push(x);
                            } else {
                                self.overlay.retain(|y| *y != x);
                            }
                            ch = true;
                        }
                    }
                });
                let mut kind = self.project.layout.kind;
                combo(ui, "Layout")
                    .selected_text(kind.label())
                    .show_ui(ui, |ui| {
                        for &k in Layout::all() {
                            ui.selectable_value(&mut kind, k, k.label())
                                .on_hover_text(k.description());
                        }
                    });
                let mut lift = self.project.layout.lift_system;
                combo(ui, "Lift system")
                    .selected_text(lift.label())
                    .show_ui(ui, |ui| {
                        for &l in Layout::all_lift_systems() {
                            ui.selectable_value(&mut lift, l, l.label())
                                .on_hover_text(l.description());
                        }
                    });
                if kind != self.project.layout.kind || lift != self.project.layout.lift_system {
                    self.project.layout.kind = kind;
                    self.project.layout.lift_system = lift;
                    ch = true;
                }
                let fam = family(&self.project.weight_model);
                let mut new_fam = fam;
                if advanced::on() {
                    combo(ui, "Weight model")
                        .selected_text(self.project.weight_model.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut new_fam, Family::Simple, "Simple");
                            ui.selectable_value(&mut new_fam, Family::Raymer, "Raymer (Table 3.1)");
                            ui.selectable_value(&mut new_fam, Family::Roskam, "Roskam Part I");
                            ui.selectable_value(
                                &mut new_fam,
                                Family::Fitted,
                                "Fitted to aircraft data",
                            );
                            ui.selectable_value(
                                &mut new_fam,
                                Family::Transport,
                                "Jet transport buildup",
                            );
                        });
                }
                if new_fam != fam {
                    self.project.weight_model = match new_fam {
                        Family::Simple => WeightModel::Simple,
                        Family::Raymer => WeightModel::Raymer {
                            class: RaymerClass::all()[0],
                            composite: false,
                            variable_sweep: false,
                            adjust: Adjust::default(),
                        },
                        Family::Roskam => WeightModel::Roskam {
                            class: RoskamClass::all()[0],
                            adjust: Adjust::default(),
                        },
                        Family::Transport => {
                            WeightModel::TorenbeekTransport(TransportGeometry::default())
                        }
                        Family::Fitted => WeightModel::Fitted {
                            class: FittedClass::all()[0],
                            adjust: Adjust::default(),
                        },
                    };
                    ch = true;
                }
                match &mut self.project.weight_model {
                    WeightModel::Raymer {
                        class,
                        composite,
                        variable_sweep,
                        ..
                    } => {
                        let mut c = *class;
                        combo(ui, "Raymer class")
                            .selected_text(c.label())
                            .show_ui(ui, |ui| {
                                for &x in RaymerClass::all() {
                                    ui.selectable_value(&mut c, x, x.label());
                                }
                            });
                        ch |= c != *class;
                        *class = c;
                        ch |= ui.checkbox(composite, "Composite structure").changed();
                        ch |= ui.checkbox(variable_sweep, "Variable sweep").changed();
                    }
                    WeightModel::Fitted { class, .. } => {
                        let mut c = *class;
                        combo(ui, "Fitted class")
                            .selected_text(c.label())
                            .show_ui(ui, |ui| {
                                for &x in FittedClass::all() {
                                    ui.selectable_value(&mut c, x, x.label());
                                }
                            });
                        ch |= c != *class;
                        *class = c;
                    }
                    WeightModel::Roskam { class, .. } => {
                        let mut c = *class;
                        combo(ui, "Roskam class")
                            .selected_text(c.label())
                            .show_ui(ui, |ui| {
                                for &x in RoskamClass::all() {
                                    ui.selectable_value(&mut c, x, x.label());
                                }
                            });
                        ch |= c != *class;
                        *class = c;
                    }
                    _ => {}
                }
            });
        egui::CollapsingHeader::new("Aerodynamics")
            .default_open(true)
            .show(ui, |ui| {
                let a = &mut self.project.aero;
                ch |= lslider(ui, "CD0", &mut a.cd0, 0.008..=0.05);
                ch |= lslider(ui, "K1", &mut a.k1, 0.03..=0.25);
                ch |= lslider(ui, "CLmax clean", &mut a.cl_max_clean, 0.8..=2.2);
                ch |= lslider(ui, "CLmax takeoff", &mut a.cl_max_takeoff, 1.0..=3.0);
                ch |= lslider(ui, "CLmax landing", &mut a.cl_max_landing, 1.0..=3.5);
            });
        egui::CollapsingHeader::new("Weights")
            .default_open(true)
            .show(ui, |ui| {
                let propeller = self.project.propulsion.is_propeller();
                let m = &mut self.project.masses;
                let scale = self.units.show(Dim::Mass, 1.0).0;
                let unit = self.units.show(Dim::Mass, 1.0).1;
                let mut payload = m.payload.0 * scale;
                ui.label(format!("payload ({unit})"));
                if ui
                    .add_sized(
                        [ui.available_width(), touch::target_h(18.0)],
                        egui::Slider::new(&mut payload, 100.0 * scale..=60000.0 * scale)
                            .logarithmic(true)
                            .clamping(egui::SliderClamping::Never),
                    )
                    .changed()
                {
                    m.payload.0 = payload / scale;
                    ch = true;
                }
                ch |= lslider(ui, "fixed fraction", &mut m.fixed_fraction, 0.05..=0.45);
                let imperial = self.units == UnitSystem::Imperial;
                let (k, label) = if imperial {
                    (tab_diagram::LB_FT2_PER_KG_M2, "wing lb/ft²")
                } else {
                    (1.0, "wing kg/m²")
                };
                ch |= scaled_slider(ui, label, &mut m.wing_mass_per_area, k, 5.0..=80.0);
                // A propeller engine is rated by power per weight, a jet by thrust per weight.
                let (k, label, range) = match (propeller, imperial) {
                    (true, true) => (
                        tab_diagram::HP_PER_LBF_PER_W_PER_N,
                        "engine P/W (hp/lbf)",
                        30.0..=500.0,
                    ),
                    (true, false) => (1.0, "engine P/W (W/N)", 30.0..=500.0),
                    (false, _) => (1.0, "engine T/W", 2.0..=15.0),
                };
                ch |= scaled_slider(ui, label, &mut m.engine_specific, k, range);
            });
        if ch {
            self.needs_solve = true;
        }
    }
}

impl App {
    /// Browser: keep a copy of a project the user opened or downloaded, so the start screen can list it.
    #[cfg(target_arch = "wasm32")]
    fn remember_web(&mut self, name: &str, text: &str) {
        let name = name
            .trim_end_matches(".avides")
            .trim_end_matches(".acdx")
            .trim_end_matches(".toml")
            .trim();
        let name = if name.is_empty() { "project" } else { name };
        plat::web::local_set(&start::web_key(name), text);
        self.start.note(start::Recent {
            name: name.to_string(),
            path: String::new(),
        });
    }

    /// Carry out a choice made on the start screen. Anything that loads a project closes the screen
    /// and lets the Quick tour (held back while it was up) appear.
    fn start_action(&mut self, ctx: &egui::Context, a: start::Action, now: f64) {
        use start::Action as A;
        let mut close = true;
        // Anything that replaces the open project waits for an answer when there are unsaved edits.
        if matches!(
            a,
            A::New | A::NewClass(_) | A::Recent(_) | A::Example(_) | A::Tutorial(_)
        ) && self.needs_confirm()
        {
            self.guard = Some(unsaved::Pending::Start(Box::new(a)));
            return;
        }
        match a {
            A::Continue => {}
            A::New => self.wizard.start(),
            A::NewClass(c) => match library::instantiate(c, &Params::default()) {
                Ok(p) => {
                    self.path_text.clear();
                    self.set_project(
                        p,
                        format!(
                            "New {} project (starting values are placeholders, edit them).",
                            c.label()
                        ),
                    );
                }
                Err(e) => self.fail(format!("Could not create project: {e}")),
            },
            A::Open => {
                // The screen stays up behind the dialog; loading the chosen file closes it (`close_start`).
                self.project_open(ctx);
                close = false;
            }
            A::Recent(r) => {
                if r.path.is_empty() {
                    #[cfg(target_arch = "wasm32")]
                    match plat::web::local_get(&start::web_key(&r.name))
                        .ok_or_else(|| "its saved copy is gone".to_string())
                        .and_then(|t| Project::from_toml(&t).map_err(|e| e.to_string()))
                    {
                        Ok(p) => {
                            self.path_text.clear();
                            self.set_project(p, format!("Opened {}", r.name));
                        }
                        Err(e) => {
                            self.fail_help(
                                format!("Could not open {}: {e}", r.name),
                                "errors.load",
                            );
                            self.start.forget(&r);
                            close = false;
                        }
                    }
                } else {
                    self.load(PathBuf::from(&r.path));
                    if self.status.level == status::Level::Error {
                        self.start.forget(&r);
                        close = false;
                    }
                }
            }
            A::Example(text) => match Project::from_toml(text) {
                Ok(p) => {
                    self.path_text.clear();
                    let name = p.name.clone();
                    self.set_project(p, format!("Opened example: {name}"));
                }
                Err(e) => {
                    self.fail(format!("Could not open the example: {e}"));
                    close = false;
                }
            },
            A::Tutorial(i) => {
                let act = self.learn.begin(i);
                self.learn_action(act, now);
            }
            A::Tour => {
                self.start.deferred_tour = Some(0);
            }
        }
        if close {
            self.close_start();
        }
    }

    /// Close the start screen; a Quick tour step held back while it was up comes back now.
    fn close_start(&mut self) {
        self.start.open = false;
        if let Some(s) = self.start.deferred_tour.take() {
            help::set_tour(&mut self.help, Some(s));
        }
    }

    fn learn_action(&mut self, a: tab_learn::Action, now: f64) {
        use tab_learn::Action;
        match a {
            Action::Goto(g) => {
                let t = goto_tab(g);
                self.goto(t, now);
            }
            Action::Begin(start, title, first) => {
                let ok = match start {
                    tab_learn::Start::Blank => {
                        match library::instantiate(
                            library::AircraftClass::Light,
                            &Params::default(),
                        ) {
                            Ok(mut p) => {
                                p.name = "Four-seat light aircraft".into();
                                p.units = if prefs::get().default_si {
                                    UnitSystem::Si
                                } else {
                                    UnitSystem::Imperial
                                };
                                p.draft = Some(acd_core::draft::Draft::from_class(
                                    library::AircraftClass::Light,
                                    &p,
                                ));
                                self.path_text.clear();
                                self.set_project(p, format!("Tutorial project: {title}"));
                                Ok(())
                            }
                            Err(e) => Err(e.to_string()),
                        }
                    }
                    tab_learn::Start::Sizing(text) => match Project::from_toml(text) {
                        Ok(p) => {
                            self.path_text.clear();
                            self.set_project(p, format!("Tutorial project: {title}"));
                            Ok(())
                        }
                        Err(e) => Err(e.to_string()),
                    },
                    tab_learn::Start::Vertical(text) => self.vtol.load_text(text, title),
                };
                match ok {
                    Ok(()) => {
                        let t = goto_tab(first);
                        self.goto(t, now);
                    }
                    Err(m) => self.fail(format!("Could not open the tutorial project: {m}")),
                }
            }
            Action::Open(id) => match acd_core::learn::find(&id).map(|e| (e.load_project(), e)) {
                Some((Ok(p), e)) => {
                    self.path_text.clear();
                    self.set_project(p, format!("Opened worked example: {}", e.title));
                    self.goto(Tab::Diagram, now);
                }
                Some((Err(m), _)) => self.fail(format!("Could not open example: {m}")),
                None => self.fail(format!("Unknown example {id}")),
            },
        }
    }

    /// Save the panel layout once it changes and no drag is in progress.
    fn persist_layout(&mut self, ctx: &egui::Context) {
        let cur = layout::Layout {
            sidebar_w: layout::sidebar_user_w(),
            inspector_w: self.inspector_w,
            inspector_left: self.inspector_left,
            inspector_open: self.inspector_open,
        };
        if cur != self.layout_saved && !ctx.input(|i| i.pointer.any_down()) {
            layout::save(&cur);
            self.layout_saved = cur;
        }
    }

    /// Step back through the tabs visited (Alt+Left, mouse back button, palette).
    fn nav_back(&mut self) {
        if let Some(t) = self.nav.back() {
            self.tab = t;
        }
    }

    /// The pinned side pane. Returns a tab to jump to when the pane's content asks for one.
    fn pinned_pane(&mut self, ctx: &egui::Context) -> Option<Tab> {
        let t = self.pinned?;
        let room =
            ctx.content_rect().width() >= 1100.0 && !touch::is_touch() && !touch::compact(ctx);
        if t == self.tab
            || !room
            || self.results.is_empty()
            || self.gallery.is_some()
            || (draft_ui::pending(&self.project) && self.tab.needs_sizing())
        {
            return None;
        }
        let p = theme::pal(ctx);
        let label = PINNABLE
            .iter()
            .find(|(x, _)| *x == t)
            .map_or("Pinned", |x| x.1);
        let mut jump = None;
        let mut close = false;
        egui::SidePanel::right("pinned_pane")
            .resizable(true)
            .default_width(480.0)
            .min_width(280.0)
            .max_width((ctx.content_rect().width() * 0.6).max(300.0))
            .frame(
                egui::Frame::NONE
                    .fill(p.bg)
                    .inner_margin(egui::Margin::same(12))
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Pinned: {label}")).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if controls::button(ui, "Unpin", controls::Kind::Ghost)
                            .on_hover_text("Close this pane")
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.separator();
                match t {
                    Tab::Diagram => self.diagram_tab(ui),
                    Tab::Buildup => {
                        tab_diagram::buildup(ui, &self.results, self.units, &mut self.fleet)
                    }
                    Tab::Surface => {
                        let s = &self.results[0].1;
                        surface3d::show(ui, s, self.units, &mut self.view, &mut self.surface_pick);
                    }
                    Tab::Overview => {
                        let c = Ctx {
                            project: &self.project,
                            solution: self.results.first().map(|r| &r.1),
                            results: &self.results,
                            units: self.units,
                            egui: ctx,
                            solve_ms: self.last_solve_ms,
                            solving: self.solving,
                            project_path: (!self.path_text.is_empty())
                                .then(|| std::path::Path::new(&self.path_text)),
                        };
                        jump = tab_overview::show(&mut self.overview, ui, &c).map(|r| match r {
                            tab_overview::TabRequest::Diagram => Tab::Diagram,
                            tab_overview::TabRequest::Surface => Tab::Surface,
                            tab_overview::TabRequest::Buildup => Tab::Buildup,
                        });
                    }
                    _ => {}
                }
            });
        if close {
            self.pinned = None;
        }
        jump
    }

    fn nav_forward(&mut self) {
        if let Some(t) = self.nav.forward() {
            self.tab = t;
        }
    }

    fn goto(&mut self, t: Tab, now: f64) {
        // Going to a module's tab on purpose (palette, tutorial, tour) turns that module on.
        if let Some(m) = t.module() {
            if !acd_core::modules::is_on(&self.project, m) {
                acd_core::modules::set(&mut self.project, m, true);
            }
        }
        if t != self.tab {
            self.tab = t;
            self.tab_since = now;
        }
    }

    /// Dropped project files and, without a saved choice, live changes of the system appearance.
    fn system_events(&mut self, ctx: &egui::Context) {
        if let Some(p) = ctx
            .input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>()
            })
            .into_iter()
            .find(|p| is_project_path(p))
        {
            self.load(p);
        }
    }

    fn run_action(&mut self, ctx: &egui::Context, a: palette::Action, now: f64) {
        use palette::Action as A;
        self.gallery = None;
        match a {
            A::Goto(i) => {
                if let Some((t, _)) = Tab::ALL.get(i) {
                    self.goto(*t, now);
                }
            }
            A::Optimize => {
                self.mdo.request_run();
                self.tab = Tab::Optimizer;
            }
            A::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            A::ToggleInspector => self.inspector_open = !self.inspector_open,
            A::DockInspector(left) => {
                self.inspector_left = left;
                self.inspector_open = true;
            }
            A::Guide => self.help.open = true,
            A::StartScreen => self.start.open = true,
            A::Accessibility => self.settings.show(settings_ui::Page::Accessibility),
            A::Settings => self.settings.show(settings_ui::Page::General),
            A::Diagnostics => self.meter.open = true,
            A::Sync => self.sync.open = true,
            A::AskClaude => self.assistant_open(None),
            A::Airfoil => self.airfoil.open = true,
            A::Gallery => self.gallery = Some(gallery::State::default()),
            A::Scheme(sc) => {
                let mut a = theme::access();
                a.scheme = sc;
                self.commit_appearance(ctx, a);
            }
            A::Density(d) => {
                let mut a = theme::access();
                a.density = d;
                self.commit_appearance(ctx, a);
            }
            A::Units(si) => {
                self.units = if si {
                    UnitSystem::Si
                } else {
                    UnitSystem::Imperial
                };
            }
            A::Back => self.nav_back(),
            A::Forward => self.nav_forward(),
            A::Pin(i) => {
                if let Some((t, label)) = PINNABLE.get(i) {
                    self.pinned = Some(*t);
                    self.say(format!(
                        "{label} is pinned at the right. Close it from its header or the command palette."
                    ));
                }
            }
            A::Unpin => self.pinned = None,
            A::Param(i) => {
                if let Some(sym) = acd_core::symbols::SYMBOLS.get(i) {
                    self.goto(Tab::Editor, now);
                    focus::request(ctx, sym.key);
                }
            }
            A::Help(i) => {
                if let Some(t) = help::content::TOPICS.get(i) {
                    help::open(&mut self.help, t.key);
                }
            }
            A::Recent(i) => {
                if let Some(r) = self.start.recent_list().get(i).cloned() {
                    self.start_action(ctx, start::Action::Recent(r), now);
                }
            }
            A::Constraint(i) => {
                let _ = i;
                self.goto(Tab::Requirements, now);
            }
            A::ResetExample if self.needs_confirm() => {
                self.guard = Some(unsaved::Pending::ResetExample);
            }
            A::ResetExample => {
                self.set_project(
                    Project::from_toml(EXAMPLE).unwrap(),
                    "Example project loaded.".into(),
                );
            }
        }
    }

    /// The ONLY way the appearance changes while the app runs: a choice by the user (theme button,
    /// palette, Settings). It updates the saved setting, `self.dark` and egui's style together.
    /// Nothing else may touch egui's theme or visuals; `tests/theme_owner.rs` enforces that.
    pub(crate) fn commit_appearance(&mut self, ctx: &egui::Context, a: theme::Access) {
        self.dark = a.scheme.is_dark();
        theme::save_pref(self.dark);
        theme::set_access(a);
        theme::save_access(&a);
        theme::apply(ctx, self.dark);
    }

    fn set_dark(&mut self, ctx: &egui::Context, dark: bool) {
        let mut a = theme::access();
        a.scheme = if dark {
            theme::Scheme::Graphite
        } else {
            theme::Scheme::Paper
        };
        self.commit_appearance(ctx, a);
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        let p = theme::pal(ctx);
        let compact = touch::compact(ctx);
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .inner_margin(egui::Margin::symmetric(12, 0))
            .stroke(Stroke::new(1.0_f32, p.border));
        egui::TopBottomPanel::top("top")
            .exact_height(touch::target_h(50.0) + if touch::is_touch() { 8.0 } else { 0.0 })
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                // VS Code-style command bar, centred in the header.
                let full = ui.max_rect();
                // Only when there is room beside the title and buttons; Ctrl/Cmd+K and a search
                // button in the right-hand group still open the palette on narrow windows.
                let wide_bar = full.width() >= 1000.0;
                let w = 360.0_f32.min(full.width() * 0.34);
                let bar = if wide_bar {
                    Rect::from_center_size(full.center(), vec2(w, 28.0))
                } else {
                    Rect::NOTHING
                };
                let resp = ui.interact(bar, Id::new("cmd-bar"), Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        "Search or run a command",
                    )
                });
                let hv = ctx.animate_bool_with_time(Id::new("cmd-bar-h"), resp.hovered(), 0.12);
                if wide_bar {
                    ui.painter().rect(
                        bar,
                        CornerRadius::same(theme::RADIUS - 2),
                        p.card.lerp_to_gamma(p.card_hover, hv),
                        Stroke::new(1.0_f32, p.border.lerp_to_gamma(p.dim, hv)),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        bar.left_center() + vec2(10.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        "Search or run a command…",
                        egui::FontId::proportional(13.0),
                        p.dim,
                    );
                    ui.painter().text(
                        bar.right_center() - vec2(10.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        if cfg!(target_os = "macos") {
                            "⌘K"
                        } else {
                            "Ctrl K"
                        },
                        egui::FontId::monospace(11.0),
                        p.dim,
                    );
                }
                if resp.clicked() {
                    self.palette = palette::open();
                }
                resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.horizontal_centered(|ui| {
                    if theme::icon_button(ui, "menu", "Show or hide the sidebar", |pt, r, c, _| {
                        theme::paint_menu(pt, r, c)
                    })
                    .clicked()
                    {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    // Logo: the real app icon (Pareto front), uploaded once as a texture.
                    let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    let tex = ui.ctx().data_mut(|d| {
                        d.get_temp::<egui::TextureHandle>(egui::Id::new("avides_logo"))
                    });
                    let tex = tex.unwrap_or_else(|| {
                        let img = egui::ColorImage::from_rgba_unmultiplied(
                            [256, 256],
                            include_bytes!("../../../assets/icons/icon-256.rgba"),
                        );
                        let h = ui.ctx().load_texture("avides_logo", img, Default::default());
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(egui::Id::new("avides_logo"), h.clone()));
                        h
                    });
                    ui.painter().image(
                        tex.id(),
                        r,
                        egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    if !compact {
                        ui.label(RichText::new("AVIDES").strong().size(15.0));
                        ui.add_space(6.0);
                    }
                    // Project menu: always visible, including on touch and compact layouts.
                    ui.menu_button(
                        RichText::new(if ui.available_width() > 560.0 {
                            "Project"
                        } else {
                            "File"
                        })
                        .strong(),
                        |ui| {
                            ui.set_min_width(210.0);
                            if ui.button("New project").clicked() {
                                self.wizard.start();
                                ui.close();
                            }
                            ui.menu_button("New from class", |ui| {
                                for &c in library::classes() {
                                    if ui.button(c.label()).clicked() {
                                        match library::instantiate(c, &Params::default()) {
                                            Ok(mut p) => {
 p.units = if prefs::get().default_si { UnitSystem::Si } else { UnitSystem::Imperial };
 self.set_project(p, format!("New {} project (starting values are placeholders, edit them).", c.label()))
 },
                                            Err(e) => self.fail(format!("Could not create project: {e}")),
                                        }
                                        ui.close();
                                    }
                                }
                            });
                            if ui.button("Open…").clicked() {
                                self.project_open(ctx);
                                ui.close();
                            }
                            if ui.button("Import model…").on_hover_text("Start from an AVL, OpenVSP, XFLR5 or CPACS model").clicked() {
                                self.import_pick(ctx);
                                ui.close();
                            }
                            if ui.button("Save as…").clicked() {
                                self.project_save_as();
                                ui.close();
                            }
                            if ui.button("Airfoil design…").clicked() {
                                self.airfoil.open = true;
                                ui.close();
                            }
                            if ui.button("Sync settings…").clicked() {
                                self.sync.open = true;
                                ui.close();
                            }
                            if ui.button("Start screen").on_hover_text("Recent projects, examples and tutorials").clicked() {
                                self.start.open = true;
                                ui.close();
                            }
                        },
                    );
                    ui.menu_button(RichText::new("Settings").strong(), |ui| {
                        ui.set_min_width(220.0);
                        if ui.button("Preferences…  (Ctrl+,)").clicked() {
                            self.settings.show(settings_ui::Page::General);
                            ui.close();
                        }
                        if ui.button("Appearance and theme").clicked() {
                            self.settings.show(settings_ui::Page::Appearance);
                            ui.close();
                        }
                        if ui.button("Accessibility").clicked() {
                            self.settings.show(settings_ui::Page::Accessibility);
                            ui.close();
                        }
                        if ui.button("Units and number format").clicked() {
                            self.settings.show(settings_ui::Page::Numbers);
                            ui.close();
                        }
                        if ui.button("Autosave and files").clicked() {
                            self.settings.show(settings_ui::Page::Files);
                            ui.close();
                        }
                        if ui.button("Keyboard shortcuts").clicked() {
                            self.settings.show(settings_ui::Page::Shortcuts);
                            ui.close();
                        }
                    });
                    // Next to the Project menu, not among the right-hand buttons, so those keep their positions.
                    if advanced::on() {
                        let ask = egui::Button::new(
                            RichText::new(if compact { "Ask" } else { "Ask Claude" }).strong(),
                        )
                        .corner_radius(CornerRadius::same(14))
                        .min_size(vec2(0.0, touch::target_h(26.0)));
                        if ui
                            .add(ask)
                            .on_hover_text("Ask Claude: help, explanations and changes, using your own API key")
                            .clicked()
                        {
                            self.assistant_toggle();
                        }
                    }
                    // Leave room for the buttons on the right; drop the name on very narrow screens.
                    // With the command bar showing, the name stops short of it instead of running underneath.
                    let name_w = if wide_bar {
                        bar.left() - ui.cursor().left() - 10.0
                    } else {
                        // Keep clear of the buttons on the right (Sync, Aa, Guide, Optimize, search, theme).
                        ui.available_width() - 480.0
                    };
                    if ui.available_width() > 420.0 && name_w > 60.0 {
                        ui.scope(|ui| {
                            ui.set_max_width(name_w);
                            ui.add(
                                egui::Label::new(RichText::new(&self.project.name).color(p.dim))
                                    .truncate(),
                            );
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        // The optimizer runs on the built-in Rust engine where Python is unavailable (iPad).
                        {
                            let running = self.mdo.is_running();
                            let label = if running {
                                "Optimizing…"
                            } else {
                                "▶ Optimize"
                            };
                            let label = if compact && !running { "▶" } else { label };
                            let opt = egui::Button::new(
                                RichText::new(label).strong().color(Color32::WHITE),
                            )
                            .fill(p.accent)
                            .corner_radius(CornerRadius::same(14))
                            .min_size(vec2(0.0, touch::target_h(26.0)));
                            if ui
                                .add_enabled(!running, opt)
                                .on_hover_text(
                                    "Run the OpenMDAO optimizer on this project in the background",
                                )
                                .on_disabled_hover_text(
                                    "An optimizer run is in progress; see the Optimizer tab",
                                )
                                .clicked()
                            {
                                self.mdo.request_run();
                                self.tab = Tab::Optimizer;
                            }
                        }
                        let guide = egui::Button::new(
                            RichText::new(if compact { "?" } else { "? Guide" }).strong(),
                        )
                        .corner_radius(CornerRadius::same(14))
                        .min_size(vec2(0.0, touch::target_h(26.0)));
                        if ui
                            .add(guide)
                            .on_hover_text("Open the searchable guide")
                            .clicked()
                        {
                            self.help.open = !self.help.open;
                        }
                        if ui
                            .add(egui::Button::new("Aa").min_size(vec2(26.0, 26.0)))
                            .on_hover_text(
                                "Accessibility: colour-blind palettes, contrast, text size",
                            )
                            .clicked()
                        {
                            self.settings.show(settings_ui::Page::Appearance);
                        }
                        if !compact
                            && advanced::on()
                            && ui
                                .add(egui::Button::new("Sync").min_size(vec2(26.0, 26.0)))
                                .on_hover_text("Sync settings: keep projects in step across devices (off by default)")
                                .clicked()
                        {
                            self.sync.open = !self.sync.open;
                        }
                        if !wide_bar
                            && theme::icon_button(
                                ui,
                                "search",
                                "Search or run a command",
                                |pt, r, c, _| {
                                    let ctr = r.center() - vec2(1.5, 1.5);
                                    pt.circle_stroke(ctr, 5.5, Stroke::new(1.6_f32, c));
                                    pt.line_segment(
                                        [ctr + vec2(4.0, 4.0), ctr + vec2(8.5, 8.5)],
                                        Stroke::new(1.8_f32, c),
                                    );
                                },
                            )
                            .clicked()
                        {
                            self.palette = palette::open();
                        }
                        let dark = self.dark;
                        let tip = if dark {
                            "Switch to the light theme"
                        } else {
                            "Switch to the dark theme"
                        };
                        if theme::icon_button(ui, "theme", tip, |pt, r, c, bg| {
                            theme::paint_theme(pt, r, c, bg, dark)
                        })
                        .clicked()
                        {
                            self.set_dark(ctx, !dark);
                        }
                    });
                });
            });
    }

    /// Whether the work of a step is done, which ticks it on the step bar and opens Next.
    fn step_done(&self, st: stages::Stage) -> bool {
        use stages::Stage;
        let pending = draft_ui::pending(&self.project);
        let feasible = self.results.first().is_some_and(|r| r.1.design.is_some());
        // With an impossible input the results on screen are from earlier inputs.
        let valid = self.invalid.is_none();
        match st {
            Stage::Requirements => !pending && valid,
            Stage::Size => !pending && valid && feasible,
            Stage::Optimize => self.mdo.freshness(&self.project_now()) == Some(true),
            Stage::Report => self.report.saved(),
            Stage::Configuration | Stage::Shape => !pending && self.confirmed[st.index()],
            Stage::Analyze | Stage::Learn => false,
        }
    }

    /// The step bar: the six numbered steps, then Analyze and Help. Returns the tab to open when
    /// one is clicked.
    fn stage_rail(&mut self, ctx: &egui::Context, current: stages::Stage) -> Option<Tab> {
        let p = theme::pal(ctx);
        let frame = egui::Frame::NONE
            .fill(p.bg)
            .inner_margin(egui::Margin::symmetric(10, 0))
            .stroke(Stroke::new(1.0_f32, p.border));
        let h = touch::target_h(34.0);
        let mut out = None;
        egui::TopBottomPanel::top("stages")
            .exact_height(h)
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                egui::ScrollArea::horizontal()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (n, st) in stages::Stage::ALL.into_iter().enumerate() {
                                if st == stages::Stage::Analyze && !advanced::on() && current != st
                                {
                                    continue;
                                }
                                let step = n < stages::Stage::STEPS;
                                if step && n > 0 {
                                    ui.label(RichText::new("›").color(p.dim));
                                }
                                if n == stages::Stage::STEPS {
                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.add_space(8.0);
                                }
                                let sel = st == current;
                                let done = self.step_done(st);
                                let dot = self.stage_dot(&p, st);
                                let base = if sel { Color32::WHITE } else { p.dim };
                                let font = egui::FontId::proportional(13.0);
                                let mut job = egui::text::LayoutJob::default();
                                if step {
                                    // A warning (infeasible, stale optimizer) beats the number.
                                    let (mark, colour) = match &dot {
                                        _ if done => ("✓".to_string(), p.good),
                                        Some((c, glyph, _)) if *glyph != "✓" => {
                                            (glyph.to_string(), *c)
                                        }
                                        _ => ((n + 1).to_string(), p.dim),
                                    };
                                    job.append(
                                        &format!("{mark}  "),
                                        0.0,
                                        egui::TextFormat::simple(
                                            font.clone(),
                                            if sel { Color32::WHITE } else { colour },
                                        ),
                                    );
                                }
                                job.append(st.label(), 0.0, egui::TextFormat::simple(font, base));
                                let b = egui::Button::new(job)
                                    .fill(if sel { p.accent } else { Color32::TRANSPARENT })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(14))
                                    .min_size(vec2(0.0, h - 10.0));
                                let tip = match &dot {
                                    Some((_, _, t)) => format!("{}\n{}", st.hint(), t),
                                    None => st.hint().to_string(),
                                };
                                if ui.add(b).on_hover_text(tip).clicked() {
                                    let listed = |t: &Tab| {
                                        t.visible(&self.project) && advanced::lists(*t, self.tab)
                                    };
                                    let first_visible = st.tabs().iter().copied().find(listed);
                                    let last = self.stage_last[n].filter(listed);
                                    out = last.or(first_visible);
                                }
                            }
                            ui.add_space(16.0);
                            let mut adv = advanced::on();
                            let hover = "Show every tool: the full editor, trade studies, sensitivity, detailed analyses and more";
                            let switched = controls::switch(ui, &mut adv)
                                .on_hover_text(hover)
                                .changed();
                            ui.label(RichText::new("Advanced").color(p.dim))
                                .on_hover_text(hover);
                            if switched {
                                advanced::set(adv);
                                let mut pr = prefs::get();
                                pr.advanced = adv;
                                prefs::set(pr);
                            }
                        });
                    });
            });
        out
    }

    /// Tab strip with an animated selection underline. Returns the clicked tab and the strip's rect.
    fn tab_strip(&mut self, ctx: &egui::Context) -> (Option<Tab>, Rect) {
        let p = theme::pal(ctx);
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .inner_margin(egui::Margin::symmetric(10, 0))
            .stroke(Stroke::new(1.0_f32, p.border));
        let mut clicked = None;
        let tab_h = touch::target_h(36.0) + if touch::is_touch() { 4.0 } else { 0.0 };
        let rail_on = !prefs::get().flat_tabs;
        let stage = stages::Stage::of(self.tab);
        if let Some(i) = stages::Stage::ALL.iter().position(|s| *s == stage) {
            self.stage_last[i] = Some(self.tab);
        }
        if rail_on {
            if let Some(t) = self.stage_rail(ctx, stage) {
                clicked = Some(t);
            }
        }
        let out = egui::TopBottomPanel::top("tabs")
            .exact_height(tab_h)
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                let mut sel = Rect::NOTHING;
                egui::ScrollArea::horizontal()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        let pill_idx = ui.painter().add(egui::Shape::Noop);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if advanced::on() {
                                modules_menu(ui, &mut self.project, &mut self.needs_solve);
                                ui.add_space(4.0);
                            }
                            let shown = Tab::shown();
                            let in_order: Vec<(Tab, &'static str)> = if rail_on {
                                stage
                                    .tabs()
                                    .iter()
                                    .filter_map(|t| shown.iter().copied().find(|(x, _)| x == t))
                                    .collect()
                            } else {
                                shown
                            };
                            for (t, label) in in_order.into_iter().filter(|(t, _)| {
                                t.visible(&self.project) && advanced::lists(*t, self.tab)
                            }) {
                                let selected = t == self.tab;
                                let font = egui::FontId::proportional(13.5);
                                let galley = ui.painter().layout_no_wrap(
                                    label.to_string(),
                                    font.clone(),
                                    p.text,
                                );
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(
                                        galley.size().x
                                            + if touch::is_touch() { 36.0 } else { 26.0 },
                                        tab_h,
                                    ),
                                    Sense::click(),
                                );
                                resp.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::WidgetType::SelectableLabel,
                                        true,
                                        selected,
                                        label.to_string(),
                                    )
                                });
                                let h = ctx.animate_bool_with_time(
                                    Id::new(("tab-h", label)),
                                    resp.hovered() && !selected,
                                    0.12,
                                );
                                let bg = rect.shrink2(vec2(0.0, 5.0));
                                ui.painter().rect_filled(
                                    bg,
                                    CornerRadius::same(6),
                                    p.card_hover.gamma_multiply(h),
                                );
                                let col = if selected {
                                    p.text
                                } else {
                                    p.dim.lerp_to_gamma(p.text, h)
                                };
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    label,
                                    font,
                                    col,
                                );
                                if selected {
                                    sel = rect;
                                }
                                if resp.clicked() {
                                    clicked = Some(t);
                                }
                            }
                        });
                        // Selected tab: a soft pill that glides between tabs (animated edges, no layout change).
                        let l = ctx.animate_value_with_time(Id::new("ul-l"), sel.left(), 0.16);
                        let r = ctx.animate_value_with_time(Id::new("ul-r"), sel.right(), 0.16);
                        let pill = Rect::from_min_max(
                            Pos2::new(l, sel.top() + 5.0),
                            Pos2::new(r.max(l + 1.0), sel.bottom() - 5.0),
                        );
                        ui.painter().set(
                            pill_idx,
                            egui::Shape::rect_filled(pill, CornerRadius::same(6), p.card_hover),
                        );
                    });
            });
        (clicked, out.response.rect)
    }

    /// Colour and hover text of the status dot on a stage of the rail.
    fn stage_dot(
        &self,
        p: &theme::Pal,
        st: stages::Stage,
    ) -> Option<(Color32, &'static str, String)> {
        match st {
            stages::Stage::Size if draft_ui::pending(&self.project) => None,
            stages::Stage::Size => match self.results.first() {
                Some((_, sol)) if sol.design.is_some() => {
                    Some((p.good, "✓", "A feasible design point exists".into()))
                }
                Some(_) => Some((
                    p.bad,
                    "×",
                    "No design point satisfies every requirement".into(),
                )),
                None => None,
            },
            stages::Stage::Optimize => match self.mdo.freshness(&self.project_now()) {
                Some(true) => Some((
                    p.good,
                    "✓",
                    "The optimizer result matches the current project".into(),
                )),
                Some(false) => Some((
                    p.warn,
                    "!",
                    "You changed the project after the last optimizer run".into(),
                )),
                None => None,
            },
            _ => None,
        }
    }

    /// The step's instruction and its one Next button, grey until the step is done.
    fn next_bar(&mut self, ctx: &egui::Context, now: f64) {
        use stages::Stage;
        // A vertical-lift project is sized on its own screen, so the step instructions do not apply.
        if !prefs::get().next_bar || self.start.open || self.tab == Tab::Vtol {
            return;
        }
        let here = Stage::of(self.tab);
        let pending = draft_ui::pending(&self.project);
        let feasible = self.results.first().map(|(_, s)| s.design.is_some());
        let done = self.step_done(here);
        let mut run_offer = false;
        // (instruction, button label, target tab, button enabled)
        let (msg, label, target, enabled): (&str, &str, Tab, bool) = match here {
            Stage::Learn => return,
            Stage::Requirements => (
                if self.invalid.is_some() {
                    "Step 1 of 6. An input is impossible. Correct the one named above."
                } else if pending {
                    "Step 1 of 6. Enter your payload and range, then check the typical values."
                } else {
                    "Step 1 of 6. Check the mission and the performance your aircraft must meet."
                },
                "Next: Size",
                Tab::Diagram,
                done,
            ),
            Stage::Size if self.invalid.is_some() => (
                "Step 2 of 6. An input is impossible, so the design is not sized. Correct the input named above.",
                "Open the Editor",
                Tab::Editor,
                true,
            ),
            Stage::Size if pending => (
                "Step 2 of 6. Enter your payload and range first, so the aircraft can be sized.",
                "Go to Requirements",
                Tab::Brief,
                true,
            ),
            Stage::Size if feasible == Some(false) => (
                "Step 2 of 6. No design point meets every requirement. Relax the one that binds.",
                "Go to Requirements",
                Tab::Brief,
                true,
            ),
            Stage::Size => (
                "Step 2 of 6. This is the aircraft your requirements size. The diagram shows which ones drive it.",
                "Next: Configuration",
                Tab::Compare,
                done,
            ),
            Stage::Configuration => (
                "Step 3 of 6. Compare the arrangements, then use one or keep the one you have.",
                "Keep this and continue",
                Tab::Optimizer,
                !pending,
            ),
            Stage::Optimize => {
                run_offer = !done && !pending;
                (
                    if done {
                        "Step 4 of 6. The optimized result matches your current design."
                    } else {
                        "Step 4 of 6. Run the optimizer to find the best point under your requirements."
                    },
                    "Next: Shape",
                    Tab::Layout,
                    done,
                )
            }
            Stage::Shape => (
                "Step 5 of 6. Check that the three views match what you chose.",
                "Next: Report",
                Tab::Report,
                !pending,
            ),
            Stage::Report if done => (
                "Step 6 of 6. Your report is saved. That is all six steps.",
                "See saved versions",
                Tab::Versions,
                true,
            ),
            Stage::Report => (
                "Step 6 of 6. Choose a format and save your report.",
                "",
                Tab::Report,
                false,
            ),
            Stage::Analyze => (
                "Detailed studies of the sized design. They are optional.",
                "Go to Report",
                Tab::Report,
                true,
            ),
        };
        let p = theme::pal(ctx);
        let frame = egui::Frame::NONE
            .fill(p.card)
            .inner_margin(egui::Margin {
                left: 12,
                right: 20,
                top: 0,
                bottom: 0,
            })
            .stroke(Stroke::new(1.0_f32, p.border));
        let mut go = false;
        let mut run = false;
        egui::TopBottomPanel::bottom("next-step")
            .exact_height(touch::target_h(34.0))
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                // Button first (right-aligned), then the message in what is left, so a long message
                // is cut short instead of pushing the button off the window.
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if !label.is_empty() {
                        ui.add_enabled_ui(enabled, |ui| {
                            if controls::button(ui, label, controls::Kind::Primary).clicked() {
                                go = true;
                            }
                        });
                    }
                    if run_offer
                        && controls::button(ui, "Run the optimizer", controls::Kind::Secondary)
                            .clicked()
                    {
                        run = true;
                    }
                    ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(msg).color(p.dim)).truncate());
                    });
                });
            });
        if go {
            if matches!(here, Stage::Configuration | Stage::Shape) {
                self.confirmed[here.index()] = true;
            }
            self.goto(target, now);
        }
        if run {
            self.goto(Tab::Optimizer, now);
            self.mdo.request_run();
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context, busy: bool) {
        let p = theme::pal(ctx);
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .inner_margin(egui::Margin::symmetric(12, 0))
            .stroke(Stroke::new(1.0_f32, p.border));
        egui::TopBottomPanel::bottom("status")
            .exact_height(touch::target_h(28.0).min(32.0))
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(k) = self.status.help {
                        help::link(ui, k, "What does this mean?");
                    }
                    let msg =
                        RichText::new(&self.status.text)
                            .small()
                            .color(match self.status.level {
                                status::Level::Error => p.bad,
                                status::Level::Warn => p.warn,
                                status::Level::Info => p.dim,
                            });
                    // A message that says something went wrong is red, not dim, and the full text
                    // is on hover when the line is too short for it.
                    ui.add(egui::Label::new(msg).truncate())
                        .on_hover_text(&self.status.text);
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let threads = crate::plat::threads();
                        let (chip, col) = if self.unsaved_now {
                            ("\u{25cf} Unsaved edits", p.warn)
                        } else if self.path_text.is_empty() {
                            ("New project", p.dim)
                        } else {
                            ("\u{2713} Saved", p.good)
                        };
                        let state = if self.solving {
                            "solving".to_string()
                        } else {
                            format!("solved in {:.1} ms", self.last_solve_ms)
                        };
                        ui.label(
                            RichText::new(format!("{state} · {threads} threads"))
                                .small()
                                .color(p.dim),
                        );
                        if ctx.animate_bool_with_time(Id::new("busy-ind"), busy, 0.15) > 0.01 {
                            ui.add(egui::Spinner::new().size(12.0).color(p.accent));
                        }
                        ui.label(RichText::new(chip).small().color(col)).on_hover_text(
                            "Whether the open project matches the file on disk (the window title shows a dot while it does not).",
                        );
                    });
                });
            });
        help::show_tour(ctx, &mut self.help);
    }

    /// Thin indeterminate bar along the top of the tab strip while a slow solve runs.
    fn busy_line(&self, ctx: &egui::Context, strip: Rect, busy: bool) {
        let a = ctx.animate_bool_with_time(Id::new("busy-line"), busy, 0.2);
        if a <= 0.01 {
            return;
        }
        let p = theme::pal(ctx);
        let t = ctx.input(|i| i.time);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::new("busy-layer"),
        ));
        let w = strip.width();
        let seg = w * 0.28;
        let x = strip.left() + ((t * 0.9) % 1.0) as f32 * (w + seg) - seg;
        let r = Rect::from_min_max(
            Pos2::new(x.max(strip.left()), strip.top()),
            Pos2::new((x + seg).min(strip.right()), strip.top() + 2.0),
        );
        painter.rect_filled(r, 0.0, p.accent.gamma_multiply(a));
        ctx.request_repaint();
    }

    /// Narrow windows (iPad split view, Slide Over): the controls slide over the content as a
    /// drawer with a scrim instead of taking 310 px permanently.
    fn drawer(&mut self, ctx: &egui::Context) {
        if !self.sidebar_open {
            return;
        }
        let p = theme::pal(ctx);
        let area = ctx.available_rect();
        let w = (area.width() - 44.0).clamp(240.0, sidebar_w() + 20.0);
        let scrim = egui::Area::new(Id::new("drawer-scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(area.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, 0.0, Color32::from_black_alpha(110));
                resp
            });
        egui::Area::new(Id::new("drawer"))
            .order(egui::Order::Middle)
            .fixed_pos(area.min)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(p.panel)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 0,
                        top: 8,
                        bottom: 0,
                    })
                    .shadow(ctx.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(w - 8.0);
                        ui.set_height(area.height() - 8.0);
                        // Both directions, so anything wider than the drawer can be dragged into view.
                        egui::ScrollArea::both()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(w - 30.0);
                                self.controls(ui);
                                ui.add_space(12.0);
                            });
                    });
            });
        // Tap on the scrim (outside the drawer) closes it.
        if scrim.inner.clicked() {
            self.sidebar_open = false;
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let compact = touch::compact(ctx);
        if self.was_compact != Some(compact) {
            // Entering a narrow window starts with the drawer closed; widening restores the sidebar.
            self.sidebar_open = !compact && std::env::var_os("ACD_NO_SIDEBAR").is_none();
            if compact && self.was_compact.is_none() && std::env::var_os("ACD_UI_DRAWER").is_some()
            {
                self.sidebar_open = true;
            }
            self.was_compact = Some(compact);
        }
        if compact {
            return self.drawer(ctx);
        }
        let p = theme::pal(ctx);
        let w = ctx.animate_value_with_time(
            Id::new("sidebar-w"),
            if self.sidebar_open && self.tab.uses_sidebar() {
                sidebar_w()
            } else {
                0.0
            },
            0.18,
        );
        if w < 2.0 {
            return;
        }
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .inner_margin(egui::Margin {
                left: 8,
                right: 0,
                top: 8,
                bottom: 0,
            })
            .stroke(Stroke::new(1.0_f32, p.border));
        egui::SidePanel::left("controls")
            .exact_width(w)
            .resizable(false)
            .show_separator_line(false)
            .frame(frame)
            .show(ctx, |ui| {
                // Lay the content out at its full width and let the panel clip it while it slides.
                let full = Rect::from_min_size(
                    ui.max_rect().min,
                    vec2(sidebar_w() - 8.0, ui.max_rect().height()),
                );
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(full)
                        .layout(egui::Layout::top_down(Align::Min)),
                );
                child.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                child.set_opacity((w / sidebar_w()).clamp(0.0, 1.0));
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut child, |ui| {
                        ui.set_max_width(sidebar_w() - 26.0);
                        self.controls(ui);
                        ui.add_space(12.0);
                    });
                // Drag the right edge to resize (double-click resets).
                if !touch::is_touch() && w >= sidebar_w() - 1.0 {
                    let r = ui.max_rect();
                    let edge = Rect::from_min_max(
                        Pos2::new(r.right() - 2.0, r.top()),
                        Pos2::new(r.right() + 4.0, r.bottom()),
                    );
                    let h = ui
                        .interact(edge, Id::new("sidebar-resize"), Sense::click_and_drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    h.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Slider,
                            true,
                            "Sidebar width (drag the edge)",
                        )
                    });
                    let h = h.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    if h.dragged() {
                        let nw =
                            (sidebar_w() + h.drag_delta().x).clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                        layout::set_sidebar_user_w(nw);
                        ctx.animate_value_with_time(Id::new("sidebar-w"), nw, 0.0);
                    }
                    if h.double_clicked() {
                        layout::set_sidebar_user_w(0.0);
                    }
                }
            });
    }
}

/// Tabs whose content went past the window edge during the self-test.
static OVERFLOWS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Self-test layout check: a tab whose content is wider than the space it was given runs off the window
/// edge (the Diagram tab did at 1024x768 because a legend row never wrapped). Counted and reported.
fn note_overflow(tab: &str, content_w: f32, avail_w: f32) {
    if std::env::var_os("ACD_UI_SELFTEST").is_some() && content_w > avail_w + 1.0 {
        eprintln!(
            "ACD_UI_SELFTEST: LAYOUT OVERFLOW on {tab}: content {content_w:.0} px wide in {avail_w:.0} px"
        );
        OVERFLOWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // A normal exit (including a deliberate discard) leaves no recovery copy behind.
        if self.selftest.is_none() && self.shot.is_none() {
            recovery::clear(&self.path_text);
        }
    }

    /// Test aid: ACD_UI_HOVER=x,y keeps the pointer at that point (screenshots of hover states).
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(pos) = std::env::var("ACD_UI_HOVER").ok().and_then(|s| {
            let (x, y) = s.split_once(',')?;
            Some(Pos2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
        }) {
            raw.events.push(egui::Event::PointerMoved(pos));
            ctx.request_repaint();
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = theme::palette(self.dark).bg;
        egui::Rgba::from(c).to_array()
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // eframe reports the CPU time of the previous frame; reading it asks for no extra repaint.
        self.meter.push(frame.info().cpu_usage);
        self.nav.observe(self.tab);
        if let Some(m) = plotshell::poll(ctx) {
            if m.starts_with("Cannot") {
                self.fail(m);
            } else {
                self.say(m);
            }
        }
        if touch::note_input(ctx) {
            theme::apply(ctx, self.dark);
        }
        self.guard_ui(ctx);
        self.meter
            .show(ctx, self.last_solve_ms, crate::plat::threads());
        self.recovery_ui(ctx);
        self.recovery_tick(ctx);
        #[cfg(target_arch = "wasm32")]
        {
            // The browser asks before closing the tab while there are unsaved edits; checked twice a second.
            let t = ctx.input(|i| i.time);
            if t - self.unsaved_checked > 0.5 {
                self.unsaved_checked = t;
                plat::web::set_unsaved(self.unsaved());
            }
        }
        self.mdo.tick(ctx);
        self.updater.show(ctx);
        if let Some((t0, n)) = &mut self.fps {
            *n += 1;
            let dt = t0.elapsed().as_secs_f64();
            if dt >= 1.0 {
                eprintln!(
                    "ACD_UI_FPS: {n} frames in {dt:.2} s = {:.1} fps",
                    *n as f64 / dt
                );
                *t0 = web_time::Instant::now();
                *n = 0;
            }
        }
        save_screenshots(ctx);
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.menu {
            for a in menu.poll() {
                self.menu_action(ctx, a);
            }
        }
        self.system_events(ctx);
        // Ctrl+Shift+S (quick snapshot) must be read before Ctrl+S, which also matches it with Shift held.
        let quick_snapshot = tab_versions::shortcut_pressed(ctx);
        self.shortcuts(ctx);
        let now = ctx.input(|i| i.time);
        self.poll_worker();
        self.complete_stability_when_idle(ctx);
        #[cfg(target_arch = "wasm32")]
        {
            let files: Vec<_> = self.inbox.lock().unwrap().drain(..).collect();
            for (name, bytes) in files {
                let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                if matches!(ext.as_str(), "avl" | "vsp3" | "xml" | "cpacs") {
                    self.import_model_bytes(&name, &bytes);
                    continue;
                }
                match Project::from_toml(&String::from_utf8_lossy(&bytes)) {
                    Ok(p) => {
                        self.remember_web(&name, &String::from_utf8_lossy(&bytes));
                        self.set_project(p, format!("Loaded {name}"));
                        self.close_start();
                    }
                    Err(e) => self.fail_help(format!("Could not load {name}: {e}"), "errors.load"),
                }
            }
        }
        if let Some(n) = &mut self.selftest {
            if !self.results.is_empty() {
                *n += 1;
                let step = (*n / 8) as usize;
                if let Some((t, label)) = Tab::shown().get(step) {
                    self.tab = *t;
                    // ACD_UI_SHOT_DIR=<dir>: save a PNG of every tab (CI screenshots, docs).
                    if *n % 8 == 6 && std::env::var_os("ACD_UI_SHOT_DIR").is_some() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                            egui::UserData::new(label.to_lowercase().replace([' ', '/'], "-")),
                        ));
                    }
                    ctx.request_repaint();
                } else if step == Tab::shown().len() {
                    // One more step: draw the Sync page (off by default, no network).
                    self.sync.open = true;
                    ctx.request_repaint();
                } else if step == Tab::shown().len() + 1 {
                    // The Airfoil design window as first opened.
                    self.sync.open = false;
                    self.airfoil.open = true;
                    if *n % 8 == 6 && std::env::var_os("ACD_UI_SHOT_DIR").is_some() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                            egui::UserData::new("airfoil-before".to_string()),
                        ));
                    }
                    ctx.request_repaint();
                } else if step == Tab::shown().len() + 2 {
                    // Then after a design run (hold here until the worker has finished).
                    if !self.airfoil.has_result() {
                        if !self.airfoil.is_running() {
                            // ACD_UI_AIRFOIL_SCR=1: screenshot the sweep (docs, QA)
                            self.airfoil.form.scr =
                                std::env::var_os("ACD_UI_AIRFOIL_SCR").is_some();
                            // ACD_UI_AIRFOIL_INVERSE=1: the inverse mode with a NACA 4412 target
                            if std::env::var_os("ACD_UI_AIRFOIL_INVERSE").is_some() {
                                self.airfoil.form.inverse = true;
                                self.airfoil.form.inv_target = airfoil_ui::demo_target_text(
                                    "4412",
                                    self.airfoil.form.inv_alpha,
                                )
                                .unwrap_or_default();
                            }
                            self.airfoil.start(ctx);
                        }
                        *n = ((Tab::shown().len() + 2) * 8) as u32;
                    } else if *n % 8 == 6 && std::env::var_os("ACD_UI_SHOT_DIR").is_some() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                            egui::UserData::new("airfoil-after".to_string()),
                        ));
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                } else {
                    self.airfoil.open = false;
                    // ACD_UI_IDLE_SECS=10: stay idle that long and count the passes egui draws, so a
                    // timer that keeps repainting shows up as a number (ACD_UI_IDLE_MAX=N fails above N).
                    if let Some(secs) = std::env::var("ACD_UI_IDLE_SECS")
                        .ok()
                        .and_then(|v| v.parse::<f64>().ok())
                        .filter(|_| !self.idle_done)
                    {
                        let now = ctx.input(|i| i.time);
                        match self.idle_probe {
                            None => {
                                self.idle_probe = Some((now, ctx.cumulative_pass_nr()));
                                ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                                    secs + 0.5,
                                ));
                                return;
                            }
                            Some((t0, _)) if now - t0 < secs => {
                                ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                                    secs + 0.5 - (now - t0),
                                ));
                                return;
                            }
                            Some((t0, p0)) => {
                                self.idle_done = true;
                                // The pass that woke us is not idle work.
                                let passes = ctx.cumulative_pass_nr().saturating_sub(p0 + 1);
                                eprintln!(
                                    "ACD_UI_SELFTEST: idle passes in {:.1} s: {passes}",
                                    now - t0
                                );
                                if std::env::var("ACD_UI_IDLE_MAX")
                                    .ok()
                                    .and_then(|v| v.parse::<u64>().ok())
                                    .is_some_and(|m| passes > m)
                                {
                                    eprintln!(
                                        "ACD_UI_SELFTEST: idle repaint count above ACD_UI_IDLE_MAX"
                                    );
                                    std::process::exit(1);
                                }
                            }
                        }
                    }
                    eprintln!(
                        "ACD_UI_SELFTEST: visited {} tabs without a panic",
                        Tab::shown().len()
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    if OVERFLOWS.load(std::sync::atomic::Ordering::Relaxed) > 0
                        && std::env::var_os("ACD_UI_STRICT_LAYOUT").is_some()
                    {
                        std::process::exit(1);
                    }
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
        if let Some((dir, n)) = &mut self.shot {
            if !self.results.is_empty() {
                *n += 1;
                let (step, ph) = ((*n / 24) as usize, *n % 24);
                let limit = if self.gallery.is_some() {
                    1
                } else {
                    Tab::ALL.len()
                };
                if let Some((t, name)) = Tab::ALL.get(step).filter(|_| step < limit) {
                    let name = if self.gallery.is_some() {
                        &"gallery"
                    } else {
                        name
                    };
                    // Tabs whose module is off are not in the tab bar, so they are not shot.
                    let shown = self.gallery.is_some() || t.visible(&self.project);
                    if ph == 1 && shown {
                        self.tab = *t;
                        self.tab_since = f64::NEG_INFINITY;
                    }
                    if ph == 20 && shown {
                        ctx.send_viewport_cmd(
                            egui::ViewportCommand::Screenshot(Default::default()),
                        );
                    }
                    let shots: Vec<_> = ctx.input(|i| {
                        i.events
                            .iter()
                            .filter_map(|e| match e {
                                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                                _ => None,
                            })
                            .collect()
                    });
                    for img in shots {
                        let [w, h] = img.size;
                        let _ = std::fs::create_dir_all(&*dir);
                        let f = dir.join(format!(
                            "{}.png",
                            name.to_lowercase().replace([' ', '/'], "-")
                        ));
                        let _ = image::save_buffer(
                            f,
                            img.as_raw(),
                            w as u32,
                            h as u32,
                            image::ColorType::Rgba8,
                        );
                    }
                    ctx.request_repaint();
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
        if self.needs_solve {
            self.sync_draft();
            self.request_solve();
        }
        // Only show the busy indicators for solves that take noticeable time, so fast ones do not flicker.
        let busy = self
            .solve_started
            .is_some_and(|t| t.elapsed().as_millis() > 120);
        if quick_snapshot {
            self.status = status::Status::info(self.versions.quick_snapshot(
                &self.project,
                self.units,
                &self.path_text,
            ));
        }
        if self.solving && !busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(130));
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.palette = if self.palette.is_some() {
                None
            } else {
                palette::open()
            };
        }
        let labels: Vec<&str> = Tab::ALL.iter().map(|(_, l)| *l).collect();
        let content = || palette_content(&self.project, &self.start);
        if let Some(a) = palette::show(ctx, &mut self.palette, &labels, &content) {
            self.run_action(ctx, a, now);
        }
        // Screenshot aid: ACD_UI_DEMO_EDIT=1 makes two edits a few seconds apart.
        if std::env::var_os("ACD_UI_DEMO_EDIT").is_some() {
            let t = ctx.input(|i| i.time);
            if (t > 1.0 && self.demo_edits == 0) || (t > 3.0 && self.demo_edits == 1) {
                self.demo_edits += 1;
                if self.demo_edits == 1 {
                    self.project.aero.cd0 *= 1.1;
                } else {
                    self.project.aero.k1 *= 1.05;
                    self.project.aero.cl_max_clean += 0.1;
                }
                self.needs_solve = true;
            }
            if t > 5.5
                && self.demo_edits == 2
                && std::env::var("ACD_UI_DEMO_EDIT").as_deref() == Ok("revert")
            {
                self.demo_edits += 1;
                self.revert_to_before(0);
            }
            ctx.request_repaint();
        }
        self.record_edit(ctx);
        self.settings_window(ctx);
        self.autosave_tick(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        sync_ui::show(ctx, &mut self.sync);
        #[cfg(target_arch = "wasm32")]
        if self.sync.open {
            let cur = self.project_for_sync();
            sync_ui::show(ctx, &mut self.sync, &|| cur.clone(), &self.inbox);
        }
        airfoil_ui::show(ctx, &mut self.airfoil);
        if !self.results.is_empty() {
            if let Some(q) = self.assistant_ask.take() {
                self.assistant_open(Some(q));
            }
        }
        self.assistant_frame(ctx);
        // Hold the first-run tour back while the start screen or the new-project wizard is up.
        if self.start.open || self.wizard.open {
            if let Some(t) = help::take_tour(&mut self.help) {
                self.start.deferred_tour = Some(t);
            }
        } else if let Some(t) = self.start.deferred_tour.take() {
            help::set_tour(&mut self.help, Some(t));
        }
        help::show_guide(ctx, &mut self.help);
        policy::banner(ctx, &self.policy, true);
        policy::banner(ctx, &self.policy, false);
        self.top_bar(ctx);
        let (clicked, strip) = self.tab_strip(ctx);
        if let Some(t) = clicked {
            self.goto(t, now);
        }
        self.busy_line(ctx, strip, busy);
        self.status_bar(ctx, busy);
        self.next_bar(ctx, now);
        let at = stages::Stage::of(self.tab);
        let done: Vec<bool> = stages::Stage::ALL
            .into_iter()
            .map(|st| self.step_done(st))
            .collect();
        if self.learn.follow(|st| done[st.index()], at) {
            self.say("Tutorial finished. All six steps are done.");
        }
        let here = match self.tab {
            Tab::Overview => Some(tab_learn::Goto::Overview),
            Tab::Editor => Some(tab_learn::Goto::Editor),
            Tab::Requirements => Some(tab_learn::Goto::Requirements),
            Tab::Diagram => Some(tab_learn::Goto::Diagram),
            Tab::Optimizer => Some(tab_learn::Goto::Optimizer),
            Tab::Report => Some(tab_learn::Goto::Report),
            Tab::Layout => Some(tab_learn::Goto::Layout),
            Tab::Vtol => Some(tab_learn::Goto::Vtol),
            Tab::Brief => Some(tab_learn::Goto::Mission),
            Tab::Compare => Some(tab_learn::Goto::Compare),
            _ => None,
        };
        if let Some(a) = tab_learn::show_tutorial(ctx, &mut self.learn, here) {
            self.learn_action(a, now);
        }
        self.sidebar(ctx);
        if self.inspector_open
            && self.learn.active.is_none()
            && self.sidebar_open
            && self.tab.uses_sidebar()
            && !touch::compact(ctx)
            && !touch::is_touch()
            && ctx.content_rect().width() >= 1100.0
        {
            self.inspector_w = inspector::panel(ctx, self.inspector_left, self.inspector_w);
        }
        let pin_jump = self.pinned_pane(ctx);
        self.persist_layout(ctx);
        if let Some(b) = &mut self.browser {
            let cur = (!self.path_text.is_empty()).then(|| PathBuf::from(&self.path_text));
            if let Some(a) = b.show(ctx, cur.as_deref()) {
                self.browser_action(a);
            }
        }

        let p = theme::pal(ctx);
        let mut jump = None;
        let mut learn_req = None;
        let mut cfd_apply: Option<acd_core::aero_cfd::AeroCfd> = None;
        let mut cfd_options: Option<acd_tools::settings::CfdOptions> = None;
        let mut oml_apply: Option<Option<toml::Value>> = None;
        let mut builder_apply = tab_builder::Output::default();
        let mut suggested: Option<(Project, String)> = None;
        let mut eta_apply: Option<(f64, Vec<[f64; 2]>)> = None;
        let mut loads_action: Option<tab_loads::Action> = None;
        let mut structure_action: Option<tab_structure::Action> = None;
        let mut perf_action: Option<tab_perf::Action> = None;
        let mut energy_action: Option<tab_energy::Action> = None;
        let mut vehicle_action: Option<tab_vehicle::Action> = None;
        let mut propenv_action: Option<tab_propenv::Action> = None;
        let mut studies_action: Option<tab_studies::Action> = None;
        let mut versions_action: Option<tab_versions::Action> = None;
        let mut compare_action: Option<tab_compare::Apply> = None;
        let mut hist_revert: Option<history_ui::Revert> = None;
        let mut unc_action = None;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::same(16))).show(ctx, |ui| {
            // Quick fade-in on tab change; opacity only, so nothing moves.
            let k = ((now - self.tab_since) / TAB_FADE_S).clamp(0.0, 1.0);
            if k < 1.0 {
                ui.set_opacity((0.25 + 0.75 * theme::ease_out_cubic(k)) as f32);
                ctx.request_repaint();
            }
            if let Some(why) = &self.invalid {
                ui.colored_label(
                    p.bad,
                    format!("⚠ {why}. The results shown are from the last valid inputs."),
                );
                ui.add_space(8.0);
            }
            if self.results.is_empty()
                && !matches!(self.tab, Tab::Overview | Tab::Brief | Tab::Learn | Tab::Validation) {
                let w = ui.available_width();
                theme::skeleton(ui, vec2(w, 40.0));
                theme::skeleton(ui, vec2(w, (ui.available_height() - 20.0).max(80.0)));
                return;
            }
            if let Some(g) = &mut self.gallery {
                gallery::show(ui, g);
                return;
            }
            // A new project without its required inputs shows a checklist instead of results.
            if draft_ui::pending(&self.project) && self.tab.needs_sizing() {
                if draft_ui::show(ui, &self.project) {
                    jump = Some(Tab::Brief);
                }
                return;
            }
            match self.tab {
                Tab::Overview => {
                    let c = Ctx {
                        project: &self.project,
                        solution: self.results.first().map(|r| &r.1),
                        results: &self.results,
                        units: self.units,
                        egui: ctx,
                        solve_ms: self.last_solve_ms,
                        solving: self.solving,
                        project_path: (!self.path_text.is_empty())
                            .then(|| std::path::Path::new(&self.path_text)),
                    };
                    jump = tab_overview::show(&mut self.overview, ui, &c).map(|r| match r {
                        tab_overview::TabRequest::Diagram => Tab::Diagram,
                        tab_overview::TabRequest::Surface => Tab::Surface,
                        tab_overview::TabRequest::Buildup => Tab::Buildup,
                    });
                }
                Tab::Editor => {
                    let read_only = self.policy.read_only;
                    let edited = ui
                        .add_enabled_ui(!read_only, |ui| {
                            tab_editor::show(&mut self.editor, ui, &mut self.project, self.units)
                        })
                        .inner;
                    if edited {
                        self.needs_solve = true;
                    }
                    let id = egui::Id::new(PRE_IMPORT);
                    if let Some(before) = ui
                        .ctx()
                        .data_mut(|d| d.remove_temp::<Option<Project>>(id))
                        .flatten()
                    {
                        self.versions.auto_snapshot(
                            &before,
                            self.units,
                            &self.path_text,
                            acd_versions::AutoReason::ImportRequirements,
                        );
                    }
                }
                Tab::Brief => {
                    let out = tab_brief::show(ui, &mut self.project, self.units, self.policy.read_only);
                    if out.changed {
                        self.needs_solve = true;
                    }
                    if out.open_editor {
                        jump = Some(Tab::Editor);
                    }
                }
                Tab::Validation => tab_validation::show(&mut self.validation, ui),
                Tab::Learn => {
                    learn_req = tab_learn::show(&mut self.learn, ui);
                }
                Tab::Diagram => self.diagram_tab(ui),
                Tab::Surface => {
                    theme::caption(ui, if touch::is_touch() { "Height and colour show the objective over wing loading and thrust or power loading; only feasible designs are drawn. Drag to rotate, pinch to zoom, tap to pick a design." } else { "Height and colour show the objective over wing loading and thrust or power loading; only feasible designs are drawn. Drag to rotate, scroll to zoom." }, "surface.reading");
                    let s = &self.results[0].1;
                    surface3d::show(ui, s, self.units, &mut self.view, &mut self.surface_pick);
                }
                Tab::Buildup => tab_diagram::buildup(ui, &self.results, self.units, &mut self.fleet),
                _ => {
                    let c = Ctx {
                        project: &self.project,
                        solution: self.results.first().map(|r| &r.1),
                        results: &self.results,
                        units: self.units,
                        egui: ctx,
                        solve_ms: self.last_solve_ms,
                        solving: self.solving,
                        project_path: (!self.path_text.is_empty())
                            .then(|| std::path::Path::new(&self.path_text)),
                    };
                    match self.tab {
                        Tab::Pareto => tab_pareto::show(&mut self.pareto, ui, &c),
                        Tab::Sensitivity => tab_trades::show(&mut self.trades, ui, &c),
                        Tab::Fleet => tab_fleet::show(&mut self.fleet, ui, &c),
                        Tab::Uncertainty => unc_action = tab_uncertainty::show(&mut self.uncertainty, ui, &c),
                        Tab::Surrogate => tab_surrogate::show(&mut self.surrogate, ui, &c),
                        Tab::Optimizer => tab_mdo::show(&mut self.mdo, ui, &c),
                        Tab::Tools => {
                            tab_tools::show(&mut self.tools, ui, &c);
                            if let Some(polar) = self.tools.take_cfd_polar() {
                                cfd_apply = Some(polar);
                            }
                            cfd_options = self.tools.take_cfd_options();
                            if let Some(a) = self.tools.take_suggested_project() {
                                suggested = Some(a);
                            }
                        }
                        Tab::Propeller => {
                            tab_prop::show(&mut self.prop, ui, &c);
                            if self.prop.take_airfoil_request() {
                                self.airfoil.open = true;
                            }
                            if let Some(e) = self.prop.take_eta() {
                                eta_apply = Some(e);
                            }
                        }
                        Tab::Vtol => {
                            self.vtol.sync(&self.project);
                            tab_vtol::show(&mut self.vtol, ui);
                            if let Some(v) = self.vtol.take_edit() {
                                self.project.vtol = Some(v);
                            }
                        }
                        Tab::Compare => {
                            compare_action =
                                tab_compare::show(&mut self.compare, ui, &self.project, self.units);
                        }
                        Tab::Layout => oml_apply = tab_oml::show(&mut self.oml, ui, &c),
                        Tab::Builder => builder_apply = tab_builder::show(&mut self.builder, ui, &c),
                        Tab::Report => tab_report::show(&mut self.report, ui, &c),
                        Tab::Versions => {
                            let sol = self.results.first().map(|r| &r.1);
                            egui::TopBottomPanel::top("edit_history")
                                .show_separator_line(true)
                                .show_inside(ui, |ui| {
                                    ui.add_space(4.0);
                                    hist_revert = history_ui::show(ui, &mut self.hist_ui, &mut self.log);
                                    ui.add_space(4.0);
                                });
                            versions_action = tab_versions::show(&mut self.versions, ui, &self.project, sol, self.units, &self.path_text);
                        }
                        Tab::Loads => loads_action = tab_loads::show(&mut self.loads, ui, &c),
                        Tab::Structure => {
                            structure_action = tab_structure::show(&mut self.structure, ui, &c)
                        }
                        Tab::Performance => perf_action = tab_perf::show(ui, &c),
                        Tab::Energy => energy_action = tab_energy::show(ui, &c),
                        Tab::Vehicle => vehicle_action = tab_vehicle::show(&mut self.vehicle, ui, &c),
                        Tab::PropEnv => propenv_action = tab_propenv::show(ui, &c),
                        Tab::Studies => studies_action = tab_studies::show(ui, &c, &self.studies_hist),
                        Tab::Requirements => {
                            if let Some(name) = tab_requirements::show(&mut self.requirements, ui, &c) {
                                self.say(format!("Constraint '{name}' is in the Editor under Constraints."));
                                tab_editor::focus_constraint(ui.ctx(), &name);
                                jump = Some(Tab::Editor);
                            }
                        }
                        _ => {}
                    }
                }
            }
        });
        if let Some(t) = jump.or(pin_jump) {
            self.goto(t, now);
        }
        if let Some(a) = learn_req {
            self.learn_action(a, now);
        }
        if let Some(history_ui::Revert(i)) = hist_revert {
            self.revert_to_before(i);
        }
        if let Some(a) = compare_action {
            self.versions.auto_snapshot(
                &self.project,
                self.units,
                &self.path_text,
                acd_versions::AutoReason::BulkEdit,
            );
            self.project = *a.project;
            self.needs_solve = true;
            self.confirmed[stages::Stage::Configuration.index()] = true;
            self.say(format!(
                "Now using {}. The previous design is in Versions. {}",
                a.label,
                a.notes.join(" ")
            ));
        }
        if let Some(tab_versions::Action::Restore { project, label }) = versions_action {
            let keep = self.log_with_pending();
            let before = self.project_now();
            self.set_project(*project, format!("Restored version \"{label}\""));
            self.log = keep;
            self.logged = before;
            self.log_label = Some(format!("Restored version \"{label}\""));
            self.log_pending = Some(web_time::Instant::now());
        }
        if let Some(tab_uncertainty::Action::SetSpec(spec)) = unc_action {
            if spec.write_to(&mut self.project).is_ok() {
                self.say("Uncertainty inputs stored in the project.");
            }
        }
        if let Some(a) = loads_action {
            self.status = status::Status::info(tab_loads::apply(&mut self.project, a));
        }
        if let Some(a) = structure_action {
            self.status = status::Status::info(tab_structure::apply(&mut self.project, a));
            self.needs_solve = true;
        }
        if let Some(a) = propenv_action {
            self.status = status::Status::info(tab_propenv::apply(&mut self.project, a));
            self.needs_solve = true;
        }
        if let Some(a) = vehicle_action {
            self.status = status::Status::info(tab_vehicle::apply(&mut self.project, a));
            self.needs_solve = true;
        }
        if let Some(a) = energy_action {
            self.status = status::Status::info(tab_energy::apply(&mut self.project, a));
            self.needs_solve = true;
        }
        if let Some(a) = perf_action {
            self.status = status::Status::info(tab_perf::apply(&mut self.project, a));
            // The cards read the solved report, so re-solve to show (or drop) the new section.
            self.needs_solve = true;
        }
        if studies_action.is_none() && self.tab == Tab::Studies && !ctx.wants_keyboard_input() {
            use egui::{Key, Modifiers};
            let (undo, redo) = ctx.input_mut(|i| {
                let redo = i.consume_key(Modifiers::COMMAND, Key::Y)
                    || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
                (i.consume_key(Modifiers::COMMAND, Key::Z), redo)
            });
            if redo {
                studies_action = Some(tab_studies::Action::Redo);
            } else if undo {
                studies_action = Some(tab_studies::Action::Undo);
            }
        }
        if let Some(a) = studies_action {
            let (now, dragging) = ctx.input(|i| (i.time, i.pointer.any_down()));
            self.status =
                status::Status::info(self.studies_hist.apply(&mut self.project, a, now, dragging));
            // The cards read the solved report, so re-solve to show (or drop) the new section.
            self.needs_solve = true;
        }
        if let Some((p, msg)) = suggested {
            self.project = p;
            self.say(msg);
            self.needs_solve = true;
        }
        if let Some((e, curve)) = eta_apply {
            if let acd_core::propulsion::Propulsion::Propeller { eta, eta_curve, .. } =
                &mut self.project.propulsion
            {
                if curve.is_empty() {
                    *eta = (e * 1000.0).round() / 1000.0;
                    self.status = status::Status::info(format!(
                        "Propeller efficiency set to {:.3} from the propeller design",
                        *eta
                    ));
                } else {
                    self.status = status::Status::info(format!(
                        "Propeller efficiency curve set ({} points) from the propeller design",
                        curve.len()
                    ));
                    *eta_curve = curve;
                }
                self.needs_solve = true;
            }
        }
        if let Some((class, prog)) = self.requirements.take_pending() {
            self.versions.auto_snapshot(
                &self.project,
                self.units,
                &self.path_text,
                acd_versions::AutoReason::BulkEdit,
            );
            let mut q = self.project.clone();
            match acd_core::requirements::apply_program(&mut q, &class, &prog) {
                Ok(a) => {
                    self.project = q;
                    self.needs_solve = true;
                    match a.warning {
                        Some(w) => self.status = status::Status::warn(w),
                        None => self.say(format!(
                            "Added {} program case(s) for {class}; see Editor, Constraints.",
                            a.added.len()
                        )),
                    }
                }
                Err(e) => self.fail(e.to_string()),
            }
        }
        if let Some(oml) = oml_apply {
            self.project.oml = oml;
            self.needs_solve = true;
        }
        if let Some(cfg) = builder_apply.configuration {
            self.project.configuration = cfg;
            self.needs_solve = true;
        }
        if let Some(ab) = builder_apply.aero_buildup {
            self.versions.auto_snapshot(
                &self.project,
                self.units,
                &self.path_text,
                acd_versions::AutoReason::BulkEdit,
            );
            let msg: String = match &ab {
                Some(a) => {
                    let p = a.polar();
                    format!(
                        "Built drag applied to the sizing: CD0 {:.4}, K1 {:.3}",
                        p.cd0, p.k1
                    )
                }
                None => "The sizing uses the typed CD0 and K1 again.".into(),
            };
            self.say(msg);
            self.project.aero_buildup = ab;
            self.needs_solve = true;
        }
        if let Some(deltas) = builder_apply.constraint_cdr {
            for (name, d) in deltas {
                if let Some(c) = self.project.constraints.iter_mut().find(|c| c.name == name) {
                    c.cdr += d;
                }
            }
            self.needs_solve = true;
        }
        if let Some(c) = cfd_options {
            // Keep the Tools tab's mesh and solver options in the project's `[tools.cfd]` table.
            if let Ok(v) = toml::Value::try_from(&c) {
                let mut tools = self
                    .project
                    .tools
                    .take()
                    .and_then(|t| t.as_table().cloned())
                    .unwrap_or_default();
                tools.insert("cfd".into(), v);
                self.project.tools = Some(toml::Value::Table(tools));
                self.tools.project_tools_stored(&self.project);
                self.needs_solve = true;
            }
        }
        if let Some(polar) = cfd_apply {
            self.versions.auto_snapshot(
                &self.project,
                self.units,
                &self.path_text,
                acd_versions::AutoReason::BulkEdit,
            );
            self.say(format!(
                "CFD polar applied: CD0 {:.4}, K1 {:.3}",
                polar.cd0, polar.k1
            ));
            self.project.aero_cfd = Some(polar);
            self.needs_solve = true;
        }
        // The start screen draws last, over everything, and is the only thing that reacts while up.
        if let Some(a) = start::show(ctx, &mut self.start) {
            self.start_action(ctx, a, now);
        }
        if let Some(Some(done)) = wizard::show(ctx, &mut self.wizard) {
            match library::instantiate(done.class, &Params::default()) {
                Ok(mut p) => {
                    p.name = done.name.clone();
                    p.programme = done.programme.clone();
                    p.marking = done.marking.clone();
                    p.units = if prefs::get().default_si {
                        UnitSystem::Si
                    } else {
                        UnitSystem::Imperial
                    };
                    p.draft = Some(acd_core::draft::Draft::from_class(done.class, &p));
                    // The class preset's builder geometry is a conventional airframe; drop it
                    // so that a chosen arrangement, wing, tail or engine is what gets drawn.
                    if done.layout != p.layout.kind || done.oml.is_some() {
                        p.configuration = None;
                    }
                    p.layout.kind = done.layout;
                    if done.oml.is_some() {
                        p.oml = done.oml.clone();
                    }
                    for m in &done.modules.enabled {
                        acd_core::modules::set(&mut p, *m, true);
                    }
                    for m in &done.modules.disabled {
                        acd_core::modules::set(&mut p, *m, false);
                    }
                    self.path_text.clear();
                    self.set_project(
                        p,
                        format!(
                            "New {} project (starting values are placeholders, edit them).",
                            done.class.label()
                        ),
                    );
                    self.tab = Tab::Brief;
                }
                Err(e) => self.fail(format!("Could not create project: {e}")),
            }
        }
        // A project that does not use the open tab's module falls back to the Overview.
        if !self.tab.visible(&self.project) {
            self.tab = Tab::Overview;
        }
    }
}

/// Write screenshots requested with `ViewportCommand::Screenshot` to `$ACD_UI_SHOT_DIR/<name>.png`.
fn save_screenshots(ctx: &egui::Context) {
    let Some(dir) = std::env::var_os("ACD_UI_SHOT_DIR") else {
        return;
    };
    let shots: Vec<(String, std::sync::Arc<egui::ColorImage>)> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Screenshot {
                    image, user_data, ..
                } => {
                    let name = user_data
                        .data
                        .as_ref()
                        .and_then(|d| d.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "shot".into());
                    Some((name, image.clone()))
                }
                _ => None,
            })
            .collect()
    });
    for (name, img) in shots {
        let dir = PathBuf::from(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        if let Ok(f) = std::fs::File::create(dir.join(format!("{name}.png"))) {
            let mut enc = png::Encoder::new(
                std::io::BufWriter::new(f),
                img.width() as u32,
                img.height() as u32,
            );
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            if let Ok(mut w) = enc.write_header() {
                let _ = w.write_image_data(&rgba);
            }
        }
    }
}

/// What the first command-line argument asks for.
#[derive(Debug, PartialEq)]
enum StartArg {
    None,
    Tab(Tab),
    Project(PathBuf),
}

/// The blank project behind the start screen: the class set in Settings (light aircraft if the
/// saved id is unknown) and the preferred units.
fn startup_draft(prefs: &prefs::Prefs) -> Option<Project> {
    let class = library::AircraftClass::from_id(&prefs.default_class)
        .unwrap_or(library::AircraftClass::Light);
    let mut p = library::instantiate(class, &Params::default()).ok()?;
    p.name = "New project".into();
    p.units = if prefs.default_si {
        UnitSystem::Si
    } else {
        UnitSystem::Imperial
    };
    p.draft = Some(acd_core::draft::Draft::from_class(class, &p));
    Some(p)
}

/// A tab name (used by the docs screenshots) or the path of a project file.
fn startup_arg(arg: Option<&str>) -> StartArg {
    let Some(a) = arg.filter(|a| !a.is_empty()) else {
        return StartArg::None;
    };
    match a {
        "overview" => StartArg::Tab(Tab::Overview),
        "surface" => StartArg::Tab(Tab::Surface),
        "buildup" => StartArg::Tab(Tab::Buildup),
        "loads" => StartArg::Tab(Tab::Loads),
        "structure" => StartArg::Tab(Tab::Structure),
        "performance" => StartArg::Tab(Tab::Performance),
        "energy" => StartArg::Tab(Tab::Energy),
        "vehicle" => StartArg::Tab(Tab::Vehicle),
        "propulsion" => StartArg::Tab(Tab::PropEnv),
        "studies" => StartArg::Tab(Tab::Studies),
        "pareto" => StartArg::Tab(Tab::Pareto),
        "sensitivity" | "trades" => StartArg::Tab(Tab::Sensitivity),
        "fleet" => StartArg::Tab(Tab::Fleet),
        "versions" => StartArg::Tab(Tab::Versions),
        "validation" => StartArg::Tab(Tab::Validation),
        "compare" => StartArg::Tab(Tab::Compare),
        "mission" => StartArg::Tab(Tab::Brief),
        "uncertainty" => StartArg::Tab(Tab::Uncertainty),
        "surrogate" | "surrogates" => StartArg::Tab(Tab::Surrogate),
        "mdo" => StartArg::Tab(Tab::Optimizer),
        "tools" => StartArg::Tab(Tab::Tools),
        "propeller" => StartArg::Tab(Tab::Propeller),
        "vtol" => StartArg::Tab(Tab::Vtol),
        "report" => StartArg::Tab(Tab::Report),
        "oml" | "layout" => StartArg::Tab(Tab::Layout),
        "builder" | "configuration" => StartArg::Tab(Tab::Builder),
        "editor" => StartArg::Tab(Tab::Editor),
        "requirements" => StartArg::Tab(Tab::Requirements),
        "diagram" => StartArg::Tab(Tab::Diagram),
        "learn" => StartArg::Tab(Tab::Learn),
        p => StartArg::Project(PathBuf::from(p)),
    }
}

fn is_project_path(p: &std::path::Path) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}

/// Outcome of the `ACD_UI_PROJECT` environment variable at startup.
#[derive(Debug)]
enum EnvProject {
    Unset,
    /// The project and a status-bar message.
    Loaded(Box<Project>, String),
    /// Why the file could not be used; the bundled example stays loaded.
    Failed(String),
}

fn env_project(path: Option<&std::ffi::OsStr>) -> EnvProject {
    let Some(path) = path else {
        return EnvProject::Unset;
    };
    let p = std::path::Path::new(path);
    match read_project(p) {
        Ok(project) => EnvProject::Loaded(
            Box::new(project),
            format!("Loaded {} (ACD_UI_PROJECT)", p.display()),
        ),
        Err(e) => EnvProject::Failed(format!(
            "ACD_UI_PROJECT {} could not be loaded, showing the bundled example instead: {}",
            p.display(),
            e.replace('\n', " ")
        )),
    }
}

fn read_project(path: &std::path::Path) -> Result<Project, String> {
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| Project::from_toml(&t).map_err(|e| e.to_string()))
}

/// Desktop entry point (Windows, Linux, macOS).
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native() -> eframe::Result {
    touch::init();
    let size = std::env::var("ACD_UI_SIZE")
        .ok()
        .and_then(|s| {
            s.split_once('x')
                .and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))
        })
        .unwrap_or([1360.0, 820.0]);
    let options = |acceleration: eframe::HardwareAcceleration| eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size(if touch::forced() {
                [320.0, 400.0]
            } else {
                [900.0, 600.0]
            })
            .with_title("AVIDES")
            .with_icon(app_icon()),
        hardware_acceleration: acceleration,
        ..Default::default()
    };
    let launch = |acceleration| {
        // A machine with no usable GPU makes the renderer fail with an error or, for wgpu, a panic.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            eframe::run_native(
                "acd-ui",
                options(acceleration),
                Box::new(|cc| Ok(Box::new(App::new(cc)))),
            )
        }))
    };
    match launch(eframe::HardwareAcceleration::Preferred) {
        Ok(Ok(())) => Ok(()),
        first => {
            eprintln!(
                "AVIDES: the GPU renderer could not start ({}); retrying with software rendering.",
                match &first {
                    Ok(Err(e)) => e.to_string(),
                    _ => "panic".into(),
                }
            );
            // Mesa's software rasteriser (llvmpipe) for Linux; harmless elsewhere.
            std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
            match launch(eframe::HardwareAcceleration::Off) {
                Ok(r) => r,
                Err(_) => Err(eframe::Error::AppCreation(
                    "no usable graphics device (GPU or software renderer)".into(),
                )),
            }
        }
    }
}

/// Browser entry point: start the app on the `#acd_canvas` element of the host page.
#[cfg(target_arch = "wasm32")]
pub fn run_web() {
    use eframe::wasm_bindgen::JsCast as _;
    touch::init();
    // Version snapshots are files in the desktop app; in the browser they are kept in localStorage.
    acd_versions::vfs::set_persist(
        || plat::web::local_get("avides.versions"),
        |t| plat::web::local_set("avides.versions", t),
    );
    let window = web_sys::window().expect("window");
    let canvas = window
        .document()
        .and_then(|d| d.get_element_by_id("acd_canvas"))
        .and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .expect("canvas #acd_canvas");
    wasm_bindgen_futures::spawn_local(async move {
        let r = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(App::new(cc)))),
            )
            .await;
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("acd_loading"))
        {
            el.set_inner_html(&match r {
                Ok(()) => String::new(),
                Err(e) => format!("Could not start: {e:?}"),
            });
        }
    });
}

#[cfg(feature = "touch")]
/// Entry point for touch platforms (iPad): full-screen, no minimum window size.
pub fn run_touch() -> eframe::Result {
    run_touch_logged(|_| {})
}

#[cfg(feature = "touch")]
/// Like [`run_touch`], reporting start-up milestones to `log` (the iPad build writes them to a file).
pub fn run_touch_logged(log: impl Fn(&str) + 'static) -> eframe::Result {
    log("run_touch: creating native options");
    let opts = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "acd-ui",
        opts,
        Box::new(move |cc| {
            log("eframe creator called (window and Metal surface exist)");
            let app = App::new(cc);
            log("App::new finished");
            Ok(Box::new(app))
        }),
    )
}

/// A slider with its full label on its own line above a full-width track, so labels never truncate.
fn lslider(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
) -> bool {
    notation::label(ui, label);
    let r = ui.add_sized(
        [ui.available_width(), touch::target_h(18.0)],
        egui::Slider::new(v, range.clone()).clamping(egui::SliderClamping::Never),
    );
    if r.hovered() || r.dragged() || r.has_focus() {
        inspector::note(ui.ctx(), label, *v, &range);
    }
    r.changed()
}

/// A slider that shows `v * k` (the display unit) and keeps `v` itself in SI. `range` is SI.
fn scaled_slider(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f64,
    k: f64,
    range: std::ops::RangeInclusive<f64>,
) -> bool {
    let mut x = *v * k;
    let changed = lslider(ui, label, &mut x, range.start() * k..=range.end() * k);
    if changed {
        *v = x / k;
    }
    changed
}

/// Why `p` cannot be solved, by the same rules a project file is loaded with.
fn input_error(p: &Project) -> Option<String> {
    let stability = |p: &Project| p.stability.as_ref().and_then(|s| s.check().err());
    p.validate()
        .err()
        .map(|e| e.to_string())
        .or_else(|| stability(p))
}

/// Window icon (256 px RGBA from `assets/icons`).
#[cfg(not(target_arch = "wasm32"))]
fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../../../assets/icons/icon-256.rgba").to_vec(),
        width: 256,
        height: 256,
    }
}

/// The starter project of an imported model. The imported surfaces and bodies also become editable
/// components in the Configuration builder; the flag says whether any geometry was found.
/// `exact` is the airframe a CPACS file carries; the other formats are rebuilt from the model.
fn imported_project(
    m: &acd_tools::import::ImportedModel,
    exact: Option<&acd_oml::Airframe>,
) -> Result<(Project, bool), String> {
    let mut p =
        Project::from_toml(&acd_tools::import::to_project_toml(m)).map_err(|e| e.to_string())?;
    let af = match exact {
        Some(af) => af.clone(),
        None => acd_oml::import::model::airframe(m).0,
    };
    let found = !(af.surfaces.is_empty() && af.bodies.is_empty());
    if found {
        p.configuration = acd_oml::config::Configuration::from_airframe(&af)
            .to_value()
            .ok();
    }
    Ok((p, found))
}

#[cfg(test)]
mod start_tests {
    use super::*;

    #[test]
    fn an_imported_model_lands_in_the_builder() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../acd-tools/tests/data/plane.vsp3");
        let m = acd_tools::import::import_file(&path).unwrap();
        let (p, found) = imported_project(&m, None).unwrap();
        assert!(found);
        let cfg = acd_oml::config::Configuration::from_project(&p)
            .unwrap()
            .expect("configuration table");
        assert!(cfg
            .components
            .iter()
            .any(|c| c.name.to_lowercase().contains("wing")));
        assert!(cfg.validate().iter().all(|i| !i.error));
        // The table survives a save and reload.
        let again = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(again.configuration, p.configuration);
    }

    #[test]
    fn a_cpacs_file_lands_in_the_builder() {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let sol = acd_core::solve(&p);
        let inp = acd_oml::OmlInputs::from_solution(&p, &sol, acd_oml::Overrides::default())
            .expect("feasible");
        let d = acd_oml::design(&inp);
        let xml = acd_oml::export::cpacs::cpacs(&d.airframe, "2026-01-01T00:00:00Z");
        let (m, exact) =
            acd_oml::import::cpacs_model::import_text_with_airframe("fighter.cpacs", &xml).unwrap();
        let (proj, found) = imported_project(&m, exact.as_ref()).unwrap();
        assert!(found, "CPACS geometry must reach the builder");
        let cfg = acd_oml::config::Configuration::from_project(&proj)
            .unwrap()
            .expect("configuration table");
        assert_eq!(cfg.to_airframe().surfaces.len(), d.airframe.surfaces.len());
        assert!(cfg.validate().iter().all(|i| !i.error));
    }

    #[test]
    fn bad_ui_project_is_reported_not_swallowed() {
        let dir = std::env::temp_dir().join(format!("acd-ui-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A fragment with only [loads] lacks the required tables (aero, propulsion, ...).
        let frag = dir.join("fragment.toml");
        std::fs::write(&frag, "name = \"x\"\n[loads]\nvc_eas_ms = 60.0\n").unwrap();
        match env_project(Some(frag.as_os_str())) {
            EnvProject::Failed(m) => {
                assert!(
                    m.contains("ACD_UI_PROJECT") && m.contains("fragment.toml"),
                    "{m}"
                );
                assert!(m.contains("missing field `aero`"), "{m}");
                assert!(m.contains("bundled example"), "{m}");
            }
            o => panic!("expected failure, got {o:?}"),
        }
        match env_project(Some(dir.join("nope.toml").as_os_str())) {
            EnvProject::Failed(m) => assert!(m.contains("nope.toml"), "{m}"),
            o => panic!("expected failure, got {o:?}"),
        }
        let ok = dir.join("ok.toml");
        std::fs::write(&ok, include_str!("../../../examples/loads_light.toml")).unwrap();
        match env_project(Some(ok.as_os_str())) {
            EnvProject::Loaded(p, m) => {
                assert!(p.loads.is_some());
                assert!(m.starts_with("Loaded "), "{m}");
            }
            o => panic!("expected load, got {o:?}"),
        }
        assert!(matches!(env_project(None), EnvProject::Unset));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn argv_is_tab_or_path() {
        assert_eq!(startup_arg(None), StartArg::None);
        assert_eq!(startup_arg(Some("")), StartArg::None);
        assert_eq!(startup_arg(Some("surface")), StartArg::Tab(Tab::Surface));
        assert_eq!(startup_arg(Some("studies")), StartArg::Tab(Tab::Studies));
        assert_eq!(
            startup_arg(Some("/tmp/a.toml")),
            StartArg::Project(PathBuf::from("/tmp/a.toml"))
        );
    }

    #[test]
    fn only_toml_files_are_projects() {
        assert!(is_project_path(std::path::Path::new("x/Fighter.TOML")));
        assert!(!is_project_path(std::path::Path::new("x/notes.txt")));
        assert!(!is_project_path(std::path::Path::new("x/toml")));
    }

    #[test]
    fn bundled_example_reads() {
        let d = std::env::temp_dir().join("acd_start_test.toml");
        std::fs::write(&d, EXAMPLE).unwrap();
        assert!(read_project(&d).is_ok());
        assert!(read_project(std::path::Path::new("/no/such.toml")).is_err());
    }
}

#[cfg(test)]
mod palette_content_tests {
    use super::*;

    #[test]
    fn content_search_finds_parameters_and_topics() {
        let start = start::State::new(false);
        let v = palette_content(
            &Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap(),
            &start,
        );
        assert!(v
            .iter()
            .any(|(l, g, _)| *g == "Parameter" && l.to_lowercase().contains("cd0")));
        assert!(v.iter().any(|(_, g, _)| *g == "Help topic"));
    }
}

#[cfg(test)]
mod input_error_tests {
    use super::*;

    #[test]
    fn a_project_that_would_not_reopen_is_reported() {
        let mut p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        assert_eq!(input_error(&p), None);
        if let acd_core::mission::Segment::Cruise { range, .. } = p
            .mission
            .iter_mut()
            .find(|s| matches!(s, acd_core::mission::Segment::Cruise { .. }))
            .unwrap()
        {
            range.0 = -1.0;
        }
        assert!(input_error(&p).unwrap().contains("range"));
    }
}

#[cfg(test)]
mod startup_draft_tests {
    use super::*;

    #[test]
    fn the_startup_project_follows_the_settings() {
        let mut s = prefs::Prefs::default();
        let p = startup_draft(&s).unwrap();
        assert_eq!(
            p.draft.as_ref().unwrap().class_label(),
            "Light aircraft / utility"
        );
        assert_eq!(p.units, UnitSystem::Imperial);
        s.default_class = "transport".into();
        s.default_si = true;
        let p = startup_draft(&s).unwrap();
        assert_eq!(
            p.draft.as_ref().unwrap().class_label(),
            library::AircraftClass::Transport.label()
        );
        assert_eq!(p.units, UnitSystem::Si);
        s.default_class = "no-such-class".into();
        assert!(startup_draft(&s).is_some());
    }
}
