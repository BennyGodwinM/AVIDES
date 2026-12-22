//! Project and preset editor tab.
//!
//! Unlike the other tabs it edits the project, so it receives `&mut Project` and returns whether
//! anything changed (the shell then re-solves). The shell is only told about a change when the
//! project is valid (`Project::validate` plus the field rules); invalid edits stay visible in the
//! editor with an inline message and are forwarded as soon as they are fixed.
//!
//! Help topic keys used (for the help developer):
//! project.name project.objective project.method
//! aero.cd0 aero.k1 aero.k2 aero.cl_max_clean aero.cl_max_takeoff aero.cl_max_landing aero.delta_cd0_takeoff
//! propulsion.engine prop.kind prop.throttle_ratio prop.military prop.eta prop.lapse
//! mass.payload mass.fixed_fraction mass.wing_mass_per_area mass.engine_specific mass.fuel_reserve_factor
//! mission.segments mission.fixed_fraction mission.range mission.altitude mission.sfc mission.endurance
//! constraint.add constraint.cruise constraint.turn constraint.climb constraint.ps constraint.takeoff_roll
//! constraint.landing_roll constraint.stall constraint.altitude constraint.mach constraint.n constraint.rate
//! constraint.distance constraint.mu constraint.liftoff_factor constraint.rotation_time constraint.decel
//! constraint.touchdown_factor constraint.stall_speed constraint.stall_config constraint.beta constraint.cdr
//! sweep.ws_min sweep.ws_max sweep.n_ws sweep.loading_max sweep.n_loading
//! layout.kind layout.lift_system layout.stol_distance layout.hover_margin layout.disk_loading
//! layout.figure_of_merit layout.lift_power_specific layout.cd0_factor layout.k1_factor layout.cl_max_factor
//! layout.delta_cd0 layout.mass_factor layout.lift_system_fraction
//! weights.model weights.class weights.options weights.raymer_custom weights.roskam_custom
//! weights.technology
//! weights.reference_loading weights.reference_wing_loading
//! presets.picker presets.user presets.diff presets.import_export

#[path = "editor/mod.rs"]
pub(crate) mod editor;
#[path = "presets.rs"]
mod presets;

use crate::help;
use acd_core::units::UnitSystem;
use acd_core::Project;
use editor::fields::{Cx, RED};
use editor::{diff, history, sections};
use eframe::egui::{self, Key, Modifiers, RichText};
use presets::{BuiltIn, Group, Preset, UserPreset};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
enum Sel {
    Builtin(usize),
    User(usize),
}

pub struct State {
    /// Project as of the end of the previous frame (for undo and external-change detection).
    last: Option<Project>,
    history: history::History,
    /// The preset/project the session started from, for revert and diff.
    base: Option<Project>,
    base_json: Value,
    base_label: String,
    base_class: Option<String>,
    diff: Vec<diff::Change>,
    pending: bool,
    last_edit: f64,
    dragging: bool,
    invalid: Option<String>,
    status: Option<(String, bool)>,
    catalog: Vec<BuiltIn>,
    user: Vec<UserPreset>,
    user_dir: Option<PathBuf>,
    user_errors: Vec<String>,
    sel: Option<Sel>,
    sel_preset: Option<Preset>,
    new_name: String,
    new_desc: String,
    rename_to: String,
    confirm_delete: bool,
    path_text: String,
    /// iPad: a project written to a temporary file that the Files "save" sheet should offer.
    #[cfg(target_os = "ios")]
    share_after: Option<PathBuf>,
}

impl Default for State {
    fn default() -> Self {
        let user_dir = presets::user_dir();
        let (user, user_errors) = user_dir.as_deref().map(presets::list).unwrap_or_default();
        State {
            last: None,
            history: Default::default(),
            base: None,
            base_json: Value::Null,
            base_label: "loaded project".into(),
            base_class: None,
            diff: Vec::new(),
            pending: false,
            last_edit: -10.0,
            dragging: false,
            invalid: None,
            status: None,
            catalog: presets::builtins(),
            user,
            user_dir,
            user_errors,
            sel: None,
            sel_preset: None,
            new_name: String::new(),
            new_desc: String::new(),
            rename_to: String::new(),
            confirm_delete: false,
            path_text: String::new(),
            #[cfg(target_os = "ios")]
            share_after: None,
        }
    }
}

impl State {
    fn set_base(&mut self, p: &Project, label: String, class: Option<String>) {
        self.base = Some(p.clone());
        self.base_json = diff::to_json(p);
        self.base_label = label;
        self.base_class = class;
        self.diff.clear();
    }

    fn refresh_diff(&mut self, p: &Project) {
        self.diff = diff::diff(&self.base_json, &diff::to_json(p));
    }

    /// Replace the project (undoable).
    fn replace(&mut self, project: &mut Project, new: Project) {
        if let Some(l) = self.last.take() {
            self.history.push(l);
        }
        *project = new;
        self.last = Some(project.clone());
        self.pending = true;
        self.refresh_diff(project);
    }

    fn load_preset(&mut self, project: &mut Project, pr: &Preset, units: UnitSystem) {
        let mut p = pr.project.clone();
        p.units = units;
        self.set_base(&p, pr.name.clone(), pr.class.clone());
        self.replace(project, p);
        self.status = Some((format!("Loaded preset '{}'.", pr.name), true));
    }

    fn reload_user(&mut self) {
        if let Some(d) = &self.user_dir {
            let (u, e) = presets::list(d);
            self.user = u;
            self.user_errors = e;
        }
    }

    fn ensure_sel_loaded(&mut self) {
        self.sel_preset = match self.sel {
            Some(Sel::Builtin(i)) => self.catalog.get(i).and_then(|b| b.load().ok()),
            Some(Sel::User(i)) => self.user.get(i).map(|u| u.preset.clone()),
            None => None,
        };
        self.rename_to = self
            .sel_preset
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.confirm_delete = false;
    }
}

/// Scroll the Editor to the named constraint and flash its row (used by the Compliance view).
pub fn focus_constraint(ctx: &egui::Context, name: &str) {
    editor::sections::focus_constraint(ctx, name);
}

pub fn show(
    state: &mut State,
    ui: &mut egui::Ui,
    project: &mut Project,
    units: UnitSystem,
) -> bool {
    // Project replaced by the shell (open file, reset, applied optimum): restart history.
    if state
        .last
        .as_ref()
        .is_none_or(|l| !history::project_eq(l, project))
    {
        let mut p = project.clone();
        p.units = units;
        state.set_base(&p, "loaded project".into(), None);
        state.history.clear();
        state.last = Some(project.clone());
        state.pending = false;
    }
    let mut changed_now = false;

    // Undo / redo shortcuts (not while typing in a text field).
    if !ui.ctx().wants_keyboard_input() {
        let (undo, redo) = ui.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND, Key::Y)
                || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            let undo = i.consume_key(Modifiers::COMMAND, Key::Z);
            (undo, redo)
        });
        changed_now |= do_undo_redo(state, project, undo, redo);
    }

    let mut action = SideAction::None;
    if ui.available_width() < 980.0 {
        // Narrow window (iPad split view, Slide Over): a side panel would squeeze the editor to a
        // sliver, so presets, import/export and history sit in a collapsed section on top.
        egui::TopBottomPanel::top("editor_side_narrow").show_inside(ui, |ui| {
            egui::CollapsingHeader::new("Presets, import/export and history")
                .default_open(false)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            action = side_panel(state, ui, units);
                        });
                });
        });
    } else {
        egui::SidePanel::right("editor_side")
            .default_width(310.0)
            .min_width(260.0)
            .show_inside(ui, |ui| {
                action = side_panel(state, ui, units);
            });
    }
    #[cfg(target_os = "ios")]
    match crate::plat::ios::take() {
        Some(crate::plat::ios::Picked::Open(Some(p))) => action = SideAction::Import(p),
        Some(crate::plat::ios::Picked::Saved(saved)) => {
            state.status = Some(match saved {
                Some(_) => ("Saved to Files.".into(), true),
                None => ("Save cancelled.".into(), true),
            });
        }
        _ => {}
    }
    match action {
        SideAction::None => {}
        SideAction::Undo => changed_now |= do_undo_redo(state, project, true, false),
        SideAction::Redo => changed_now |= do_undo_redo(state, project, false, true),
        SideAction::Revert => {
            if let Some(b) = state.base.clone() {
                state.replace(project, b);
                state.status = Some((format!("Reverted to '{}'.", state.base_label), true));
                changed_now = true;
            }
        }
        SideAction::Load(pr) => {
            state.load_preset(project, &pr, units);
            changed_now = true;
        }
        SideAction::Import(p) => {
            state.status = Some(match presets::import_project(&p) {
                Ok(mut np) => {
                    np.units = units;
                    let label = p
                        .file_name()
                        .map_or("imported".into(), |n| n.to_string_lossy().to_string());
                    state.set_base(&np, label.clone(), None);
                    state.replace(project, np);
                    changed_now = true;
                    (format!("Imported {label}."), true)
                }
                Err(e) => (format!("Import failed: {e}"), false),
            });
        }
        SideAction::SaveCurrent { replace } => {
            let name = if state.new_name.trim().is_empty() {
                format!("{} (mine)", project.name)
            } else {
                state.new_name.trim().to_string()
            };
            let pr = Preset {
                name: name.clone(),
                description: state.new_desc.trim().to_string(),
                class: state.base_class.clone(),
                project: project.clone(),
            };
            save_user(state, pr, replace, &name);
        }
        SideAction::SaveSelected => {
            if let Some(mut pr) = state.sel_preset.clone() {
                pr.name = if state.new_name.trim().is_empty() {
                    format!("{} (copy)", pr.name)
                } else {
                    state.new_name.trim().to_string()
                };
                let n = pr.name.clone();
                save_user(state, pr, None, &n);
            }
        }
        SideAction::Rename => {
            if let (Some(Sel::User(i)), Some(d)) = (state.sel, state.user_dir.clone()) {
                if let Some(u) = state.user.get(i).cloned() {
                    state.status = Some(match presets::rename(&d, &u.path, &state.rename_to) {
                        Ok(_) => ("Renamed.".into(), true),
                        Err(e) => (format!("Rename failed: {e}"), false),
                    });
                    state.reload_user();
                    state.sel = None;
                    state.sel_preset = None;
                }
            }
        }
        SideAction::Delete => {
            if let Some(Sel::User(i)) = state.sel {
                if let Some(u) = state.user.get(i).cloned() {
                    state.status = Some(match presets::delete(&u.path) {
                        Ok(()) => (format!("Deleted '{}'.", u.preset.name), true),
                        Err(e) => (format!("Delete failed: {e}"), false),
                    });
                    state.reload_user();
                    state.sel = None;
                    state.sel_preset = None;
                }
            }
        }
        SideAction::Export(p) => {
            let mut q = project.clone();
            q.units = units;
            state.status = Some(match presets::export_project(&p, &q) {
                Ok(()) => {
                    #[cfg(target_os = "ios")]
                    if state.share_after.as_deref() == Some(p.as_path()) {
                        state.share_after = None;
                        crate::plat::ios::export_file(ui.ctx(), &p);
                    }
                    (format!("Exported to {}", p.display()), true)
                }
                Err(e) => (format!("Export failed: {e}"), false),
            });
        }
    }

    let mut edited = false;
    egui::CentralPanel::default().show_inside(ui, |ui| {
        let base_json = std::mem::take(&mut state.base_json);
        let cx = Cx {
            sys: units,
            base: &base_json,
            errors: Cell::new(0),
            parse_err: RefCell::new(None),
            draft: project.draft.clone(),
            touched: RefCell::new(Vec::new()),
        };
        toolbar(state, ui);
        let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]);
        // Screenshot aid: ACD_ED_SCROLL=<pixels> starts scrolled.
        if ui.ctx().cumulative_pass_nr() < 40 {
            if let Some(y) = std::env::var("ACD_ED_SCROLL")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
            {
                sa = sa.vertical_scroll_offset(y);
            }
        }
        sa.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            edited |= sections::project_card(ui, &cx, project);
            edited |= sections::aero(ui, &cx, project);
            edited |= sections::aero_cfd(ui, &cx, project);
            edited |= sections::high_lift(ui, &cx, project);
            edited |= sections::stability(ui, &cx, project);
            edited |= sections::propulsion(ui, &cx, project);
            edited |= sections::masses(ui, &cx, project);
            edited |= sections::mission(ui, &cx, project);
            edited |= sections::constraints(ui, &cx, project);
            edited |= sections::sweep(ui, &cx, project);
            edited |= sections::layout(ui, &cx, project);
            edited |= sections::weights(ui, &cx, project);
            edited |= sections::technology(ui, &cx, project);
            edited |= sections::cost(ui, &cx, project);
            edited |= sections::survivability(ui, &cx, project);
            edited |= sections::stores(ui, &cx, project);
            if acd_core::modules::is_on(project, acd_core::modules::Module::Electric) {
                edited |= sections::solar(ui, &cx, project);
            }
            if acd_core::modules::is_on(project, acd_core::modules::Module::Electric) {
                edited |= sections::powertrain(ui, &cx, project);
            }
            edited |= sections::aeroelastics(ui, &cx, project);
            edited |= sections::performance(ui, &cx, project);
            edited |= sections::landing_gear(ui, &cx, project);
            if acd_core::modules::is_on(project, acd_core::modules::Module::Supersonic) {
                edited |= sections::supersonic(ui, &cx, project);
            }
            edited |= sections::installation(ui, &cx, project);
            edited |= sections::materials(ui, &cx, project);
            edited |= sections::environment(ui, &cx, project);
            ui.add_space(20.0);
        });
        if let Some(e) = cx.parse_err.borrow_mut().take() {
            state.status = Some((format!("Could not read {e}"), false));
        }
        state.invalid = match (cx.errors.get(), project.validate()) {
            (_, Err(e)) => Some(e.to_string()),
            (0, Ok(())) => None,
            (n, Ok(())) => Some(format!("{n} field(s) need attention (marked in red)")),
        };
        let touched = std::mem::take(&mut *cx.touched.borrow_mut());
        drop(cx);
        if !touched.is_empty() {
            if let Some(d) = &mut project.draft {
                for t in &touched {
                    d.mark_set(t);
                }
                edited = true;
            }
        }
        state.base_json = base_json;
    });

    if edited {
        let now = ui.input(|i| i.time);
        let down = ui.input(|i| i.pointer.any_down());
        let coalesce = now - state.last_edit < 0.6 || (down && state.dragging);
        if !coalesce {
            if let Some(l) = state.last.take() {
                state.history.push(l);
            }
        }
        state.last_edit = now;
        state.last = Some(project.clone());
        state.pending = true;
        state.refresh_diff(project);
        state.status = None;
    }
    state.dragging = ui.input(|i| i.pointer.any_down());

    if (changed_now || state.pending) && state.invalid.is_none() {
        state.pending = false;
        return true;
    }
    if changed_now {
        state.pending = true;
    }
    false
}

fn save_user(state: &mut State, pr: Preset, replace: Option<PathBuf>, name: &str) {
    state.status = Some(match &state.user_dir {
        None => ("No per-user folder available on this system.".into(), false),
        Some(d) => match presets::save(d, &pr, replace.as_deref()) {
            Ok(_) => (format!("Saved '{name}' to my presets."), true),
            Err(e) => (format!("Save failed: {e}"), false),
        },
    });
    state.reload_user();
}

fn do_undo_redo(state: &mut State, project: &mut Project, undo: bool, redo: bool) -> bool {
    let cur = project.clone();
    let prev = if undo {
        state.history.undo(cur)
    } else if redo {
        state.history.redo(cur)
    } else {
        None
    };
    match prev {
        Some(p) => {
            *project = p;
            state.last = Some(project.clone());
            state.pending = true;
            state.refresh_diff(project);
            true
        }
        None => false,
    }
}

fn toolbar(state: &mut State, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let _ = state;
        match &state.invalid {
            None => {
                ui.label(RichText::new("✔ valid").color(egui::Color32::from_rgb(90, 190, 110)));
            }
            Some(e) => {
                ui.label(RichText::new(format!("⚠ {e}")).color(RED));
            }
        }
        if let Some((m, ok)) = &state.status {
            ui.separator();
            ui.label(RichText::new(m).color(if *ok { ui.visuals().text_color() } else { RED }));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} undo steps · Ctrl+Z / Ctrl+Y",
                    state.history.len()
                ))
                .weak()
                .small(),
            );
        });
    });
    ui.add_space(2.0);
}

enum SideAction {
    None,
    Undo,
    Redo,
    Revert,
    Load(Box<Preset>),
    Import(PathBuf),
    Export(PathBuf),
    SaveCurrent { replace: Option<PathBuf> },
    SaveSelected,
    Rename,
    Delete,
}

fn side_panel(state: &mut State, ui: &mut egui::Ui, _units: UnitSystem) -> SideAction {
    let mut act = SideAction::None;
    egui::ScrollArea::vertical()
        .id_salt("side_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(state.history.can_undo(), egui::Button::new("Undo"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    act = SideAction::Undo;
                }
                if ui
                    .add_enabled(state.history.can_redo(), egui::Button::new("Redo"))
                    .on_hover_text("Ctrl+Y")
                    .clicked()
                {
                    act = SideAction::Redo;
                }
                if ui
                    .add_enabled(
                        !state.diff.is_empty(),
                        egui::Button::new("Revert to preset"),
                    )
                    .on_hover_text(format!("Discard all changes since '{}'", state.base_label))
                    .clicked()
                {
                    act = SideAction::Revert;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("Presets");
                help::tip(ui, "presets.picker");
            });
            ui.label(RichText::new(format!("Started from: {}", state.base_label)).weak());

            // Picker
            let before = state.sel;
            let text = match state.sel {
                Some(Sel::Builtin(i)) => state.catalog[i].name.clone(),
                Some(Sel::User(i)) => state
                    .user
                    .get(i)
                    .map_or("?".into(), |u| format!("★ {}", u.preset.name)),
                None => "Choose a preset…".into(),
            };
            egui::ComboBox::from_id_salt("preset_pick")
                .width(ui.available_width() - 8.0)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    ui.label(RichText::new("Aircraft classes").strong());
                    for (i, b) in state
                        .catalog
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.group == Group::Class)
                    {
                        ui.selectable_value(&mut state.sel, Some(Sel::Builtin(i)), &b.name);
                    }
                    ui.label(RichText::new("Example projects").strong());
                    for (i, b) in state
                        .catalog
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| b.group == Group::Example)
                    {
                        ui.selectable_value(&mut state.sel, Some(Sel::Builtin(i)), &b.name);
                    }
                    if !state.user.is_empty() {
                        ui.label(RichText::new("My presets").strong());
                        for (i, u) in state.user.iter().enumerate() {
                            ui.selectable_value(
                                &mut state.sel,
                                Some(Sel::User(i)),
                                format!("★ {}", u.preset.name),
                            );
                        }
                    }
                });
            if state.sel != before {
                state.ensure_sel_loaded();
            }
            if let Some(pr) = state.sel_preset.clone() {
                ui.label(RichText::new(&pr.description).small());
                if let Some(c) = &pr.class {
                    ui.label(
                        RichText::new(format!("Derives from class: {c}"))
                            .weak()
                            .small(),
                    );
                }
                ui.horizontal(|ui| {
                    if ui
                        .button("Load preset")
                        .on_hover_text("Replaces the project (undoable)")
                        .clicked()
                    {
                        act = SideAction::Load(Box::new(pr.clone()));
                    }
                    if !matches!(state.sel, Some(Sel::User(_)))
                        && ui
                            .button("Duplicate to my presets")
                            .on_hover_text("Copy into your own presets so you can tinker with it")
                            .clicked()
                    {
                        act = SideAction::SaveSelected;
                    }
                });
                if let Some(Sel::User(_)) = state.sel {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.rename_to).desired_width(150.0),
                        );
                        if ui.button("Rename").clicked() {
                            act = SideAction::Rename;
                        }
                    });
                    ui.horizontal(|ui| {
                        if let Some(Sel::User(i)) = state.sel {
                            if ui
                                .button("Update with current project")
                                .on_hover_text(
                                    "Overwrite this preset with the project as edited now",
                                )
                                .clicked()
                            {
                                act = SideAction::SaveCurrent {
                                    replace: state.user.get(i).map(|u| u.path.clone()),
                                };
                            }
                        }
                        if state.confirm_delete {
                            if ui
                                .button(RichText::new("Really delete").color(RED))
                                .clicked()
                            {
                                act = SideAction::Delete;
                            }
                        } else if ui.button("Delete").clicked() {
                            state.confirm_delete = true;
                        }
                    });
                }
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Save current project as a preset").strong());
                help::tip(ui, "presets.user");
            });
            ui.add(
                egui::TextEdit::singleline(&mut state.new_name)
                    .hint_text("Preset name")
                    .desired_width(ui.available_width() - 8.0),
            );
            ui.add(
                egui::TextEdit::multiline(&mut state.new_desc)
                    .hint_text("Description (optional)")
                    .desired_rows(2)
                    .desired_width(ui.available_width() - 8.0),
            );
            if ui.button("Save to my presets").clicked() {
                act = SideAction::SaveCurrent { replace: None };
            }
            match &state.user_dir {
                Some(d) => ui.label(
                    RichText::new(format!("Folder: {}", d.display()))
                        .weak()
                        .small(),
                ),
                None => ui.label(RichText::new("No per-user folder found.").weak().small()),
            };
            for e in &state.user_errors {
                ui.label(RichText::new(format!("Skipped: {e}")).color(RED).small());
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Import / export a project file").strong());
                help::tip(ui, "presets.import_export");
            });
            ui.add(
                egui::TextEdit::singleline(&mut state.path_text)
                    .hint_text("path/to/project.avides")
                    .desired_width(ui.available_width() - 8.0),
            );
            ui.horizontal(|ui| {
                let path = PathBuf::from(state.path_text.trim());
                let has = !state.path_text.trim().is_empty();
                if ui.add_enabled(has, egui::Button::new("Import")).clicked() {
                    act = SideAction::Import(path.clone());
                }
                if ui.add_enabled(has, egui::Button::new("Export")).clicked() {
                    act = SideAction::Export(path);
                }
                #[cfg(target_os = "ios")]
                {
                    if ui.button("Open from Files…").clicked() {
                        crate::plat::ios::pick_file(ui.ctx());
                    }
                    if ui.button("Save to Files…").clicked() {
                        let tmp = std::env::temp_dir().join("project.avides");
                        state.share_after = Some(tmp.clone());
                        act = SideAction::Export(tmp);
                    }
                }
                #[cfg(any(windows, target_os = "macos"))]
                {
                    if ui.button("Browse…").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Project", &["avides", "acdx", "toml"])
                            .pick_file()
                        {
                            state.path_text = p.display().to_string();
                        }
                    }
                }
            });

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.heading(format!("Changes ({})", state.diff.len()));
                help::tip(ui, "presets.diff");
            });
            ui.label(
                RichText::new(format!("vs '{}', values in SI", state.base_label))
                    .weak()
                    .small(),
            );
            if state.diff.is_empty() {
                ui.label(RichText::new("No differences.").weak());
            }
            for c in state.diff.iter().take(200) {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(&c.path).monospace().small());
                    ui.label(RichText::new(&c.old).small().weak());
                    ui.label("→");
                    ui.label(RichText::new(&c.new).small().strong());
                });
            }
            if state.diff.len() > 200 {
                ui.label(RichText::new(format!("... and {} more", state.diff.len() - 200)).weak());
            }
        });
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use acd_core::constraints::ConstraintKind;

    fn base() -> Project {
        Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap()
    }

    /// Edit the way the editor does (mutate fields, add constraints and segments, disable one)
    /// and check the project still validates and solves.
    #[test]
    fn edited_project_validates_and_solves() {
        let mut p = base();
        let before = acd_core::solve(&p).design.unwrap().loading;
        p.aero.cd0 *= 1.2;
        p.masses.payload.0 += 200.0;
        p.sweep.n_ws = 60;
        p.sweep.n_loading = 30;
        for k in 0..7 {
            let mut c = editor::sections::new_constraint(k, p.constraints.len());
            c.enabled = k % 2 == 0;
            p.constraints.push(c);
        }
        p.constraints[0].enabled = false;
        p.mission.push(acd_core::mission::Segment::Loiter {
            name: "extra".into(),
            endurance: acd_core::units::Qty(900.0),
            sfc: acd_core::units::Qty(0.8 / 3600.0),
            propeller: None,
        });
        p.validate().unwrap();
        let s = acd_core::solve(&p);
        assert!(s.design.is_some());
        assert_ne!(s.design.unwrap().loading, before);
        // And it survives a TOML round trip, including the disabled flag.
        let back = Project::from_toml(&toml::to_string_pretty(&p).unwrap()).unwrap();
        assert!(!back.constraints[0].enabled);
        assert_eq!(back.constraints.len(), p.constraints.len());
        assert!(back
            .constraints
            .iter()
            .any(|c| matches!(c.kind, ConstraintKind::Stall { .. })));
    }

    #[test]
    fn undo_redo_restore_the_project_and_report_a_change() {
        let mut st = State::default();
        let mut p = base();
        st.last = Some(p.clone());
        let mut edited = p.clone();
        edited.aero.cd0 = 0.05;
        st.replace(&mut p, edited);
        assert_eq!(p.aero.cd0, 0.05);
        assert!(!st.diff.is_empty() || st.base.is_none());
        assert!(do_undo_redo(&mut st, &mut p, true, false));
        assert_eq!(p.aero.cd0, base().aero.cd0);
        assert!(history::project_eq(st.last.as_ref().unwrap(), &p));
        assert!(do_undo_redo(&mut st, &mut p, false, true));
        assert_eq!(p.aero.cd0, 0.05);
        assert!(!do_undo_redo(&mut st, &mut p, false, true));
    }

    #[test]
    fn diff_tracks_changes_against_the_loaded_preset() {
        let mut st = State::default();
        let mut p = base();
        st.set_base(&p, "fighter".into(), None);
        let mut e = p.clone();
        e.masses.payload.0 = 2500.0;
        e.constraints[1].enabled = false;
        st.replace(&mut p, e);
        let paths: Vec<_> = st.diff.iter().map(|c| c.path.as_str()).collect();
        assert!(paths.contains(&"masses.payload"), "{paths:?}");
        assert_eq!(st.diff.len(), 2, "{paths:?}");
        // Revert to the preset empties the diff.
        let b = st.base.clone().unwrap();
        st.replace(&mut p, b);
        assert!(st.diff.is_empty());
    }

    #[test]
    fn new_constraints_of_every_kind_solve() {
        for k in 0..7 {
            let mut p = base();
            p.constraints = vec![editor::sections::new_constraint(k, 0)];
            if p.validate().is_ok() {
                let _ = acd_core::solve(&p);
            }
        }
    }
}
