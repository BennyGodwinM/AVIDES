//! Configuration builder tab: a component list, a live 3D view and 3-view, and an inspector with
//! the analysis numbers of the built geometry. The components are stored in the project's
//! `[configuration]` table and replace the automatic layout (see `acd_oml::config`).

use crate::controls::{self, Kind};
use crate::tab_oml_view::{self, Layer, ViewOpts};
use crate::view3d::{self, View3d};
use crate::{help, theme, Ctx};
use acd_core::units::{Dim, UnitSystem};
use acd_oml::config::{self, Configuration, Issue, Preset, RotorSpec, Spec, Summary, WingSegment};
use acd_oml::model::*;
use eframe::egui::{self, vec2, RichText};

/// What the analysis cards show; rebuilt after every edit.
struct Built {
    af: Airframe,
    sum: Summary,
    issues: Vec<Issue>,
    /// Neutral point x (m) and static margin at the reference CG.
    np: Option<(f64, f64)>,
    cd0: Option<f64>,
    /// Parasite drag per component (name, CD0 share).
    cd0_parts: Vec<(String, f64)>,
    /// The drag buildup in the project's `[aero_buildup]` form, for the sizing.
    spec: Option<acd_core::aero_buildup::AeroBuildupSpec>,
    /// Lift slope per radian, pitch stiffness per radian and sideslip derivatives per radian at the reference CG.
    derivs: Option<Derivs>,
    /// One row per sweep state when a wing swings (empty otherwise).
    sweep_rows: Vec<config::SweepRow>,
}

#[derive(Clone, Copy)]
struct Derivs {
    cl0: Option<f64>,
    cm0: Option<f64>,
    cl_alpha: f64,
    cm_alpha: f64,
    cn_beta: Option<f64>,
    cl_beta: Option<f64>,
}

/// What the tab changed in the project: its own table and, on request, the sizing's drag polar.
#[derive(Default)]
pub struct Output {
    /// `Some(new)` when the components changed (None inside removes the table).
    pub configuration: Option<Option<toml::Value>>,
    /// `Some(new)` when the user applied or removed the built drag in the sizing.
    pub aero_buildup: Option<Option<acd_core::aero_buildup::AeroBuildupSpec>>,
    /// Drag to add to (or, negative, take off) sizing constraints, by name: the sweep schedule.
    pub constraint_cdr: Option<Vec<(String, f64)>>,
}

/// Edit history of the builder: whole-configuration snapshots (they are small), a few hundred deep.
#[derive(Default)]
struct History {
    undo: Vec<Configuration>,
    redo: Vec<Configuration>,
    /// The configuration after the last edit (the state an undo returns to).
    last: Option<Configuration>,
    /// Time of the last pushed snapshot: edits closer than this are one step (a drag, typing).
    pushed_at: f64,
}

impl History {
    /// Note the configuration after a frame in which it was edited; `now` in seconds.
    fn record(&mut self, cur: &Configuration, now: f64) {
        if let Some(prev) = self.last.take() {
            if prev != *cur {
                if now - self.pushed_at > HISTORY_MERGE_S || self.undo.is_empty() {
                    self.undo.push(prev);
                    if self.undo.len() > HISTORY_DEPTH {
                        self.undo.remove(0);
                    }
                }
                self.pushed_at = now;
                self.redo.clear();
            }
        }
        self.last = Some(cur.clone());
    }

    /// The configuration an undo or redo goes to, moving `cur` to the other stack.
    /// Returns `cur` unchanged and `false` when there is nothing to go to.
    fn step(&mut self, req: HistReq, cur: Configuration) -> (Configuration, bool) {
        let (from, to) = match req {
            HistReq::Undo => (&mut self.undo, &mut self.redo),
            HistReq::Redo => (&mut self.redo, &mut self.undo),
        };
        let Some(prev) = from.pop() else {
            return (cur, false);
        };
        to.push(cur);
        self.last = Some(prev.clone());
        (prev, true)
    }
}

/// Differs between sessions, so a new component never gets the ID of one deleted earlier.
fn id_salt() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// The project's configuration for editing; components of older files get their IDs here.
fn load(project: &acd_core::Project) -> Option<Configuration> {
    let mut cfg = Configuration::from_project(project).ok().flatten()?;
    cfg.assign_ids(0);
    Some(cfg)
}

const HISTORY_DEPTH: usize = 200;
/// Edits within this many seconds of each other count as one undo step.
const HISTORY_MERGE_S: f64 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum HistReq {
    Undo,
    Redo,
}

/// Settings of the Pattern menu (lengths in metres).
struct PatternUi {
    circular: bool,
    n: f64,
    step: [f64; 3],
    axis: usize,
    centre: [f64; 3],
    total_deg: f64,
}

impl Default for PatternUi {
    fn default() -> Self {
        Self {
            circular: false,
            n: 3.0,
            step: [0.0, 2.0, 0.0],
            axis: 2,
            centre: [0.0; 3],
            total_deg: 360.0,
        }
    }
}

pub struct State {
    cfg: Option<Configuration>,
    /// The project's `[configuration]` as last read or written (None until the first frame).
    synced: Option<Option<toml::Value>>,
    sel: Option<usize>,
    view: View3d,
    rev: u64,
    built: Option<Built>,
    /// 0 = 3D and three-view, 1 = 3D only, 2 = three-view only.
    layout: usize,
    /// Reference CG as a fraction of the reference MAC, for the static margin read-out.
    cg_frac: f64,
    mach: f64,
    alt_m: f64,
    status: String,
    /// 0 = properties of the selected component, 1 = analysis of the whole configuration.
    right: usize,
    /// Undo and redo stacks of whole configurations, and the configuration as of the last edit.
    hist: History,
    /// A copied component, for Paste.
    clipboard: Option<config::Component>,
    /// Copy (`true`) or Paste (`false`) asked for by a button.
    clipboard_req: Option<bool>,
    /// Undo or redo asked for by a button (keys are read in `show`).
    hist_req: Option<HistReq>,
    /// Settings of the Pattern menu.
    pattern: PatternUi,
    /// "Airfoil file" was clicked for the root (`false`) or tip (`true`) of the selected wing.
    airfoil_req: Option<bool>,
    /// The wing and end an airfoil file picked in the browser is for.
    #[cfg(target_arch = "wasm32")]
    airfoil_target: Option<(usize, bool)>,
    #[cfg(target_arch = "wasm32")]
    inbox: crate::plat::web::Inbox,
}

impl Default for State {
    fn default() -> Self {
        State {
            cfg: None,
            synced: None,
            sel: None,
            view: View3d::default(),
            rev: 0,
            built: None,
            layout: 0,
            cg_frac: 0.25,
            mach: 0.3,
            alt_m: 0.0,
            status: String::new(),
            right: 0,
            hist: History::default(),
            clipboard: None,
            clipboard_req: None,
            hist_req: None,
            pattern: PatternUi::default(),
            airfoil_req: None,
            #[cfg(target_arch = "wasm32")]
            airfoil_target: None,
            #[cfg(target_arch = "wasm32")]
            inbox: Default::default(),
        }
    }
}

impl State {
    /// Use the text of an airfoil file as the root or tip airfoil of wing `idx`.
    #[cfg(any(windows, target_os = "macos", target_arch = "wasm32"))]
    fn set_airfoil_text(&mut self, idx: usize, tip: bool, text: &str) -> bool {
        let spec = match acd_oml::airfoil::Profile::from_dat(text) {
            Ok(p) => config::AirfoilSpec {
                name: p.name,
                coords: Some(text.to_string()),
            },
            Err(e) => {
                self.status = format!("Airfoil file not used: {e}");
                return false;
            }
        };
        let Some(Spec::Wing(w)) = self
            .cfg
            .as_mut()
            .and_then(|c| c.components.get_mut(idx))
            .map(|c| &mut c.spec)
        else {
            return false;
        };
        if tip {
            w.airfoil_tip = Some(spec);
            if w.airfoil.is_none() {
                w.airfoil = Some(config::AirfoilSpec::naca(&acd_oml::airfoil::designation(
                    w.tc,
                    w.camber,
                    w.camber_pos,
                )));
            }
        } else {
            w.airfoil = Some(spec);
        }
        self.status = "Airfoil loaded from the file".into();
        true
    }

    fn rebuild(&mut self) {
        self.rev += 1;
        let Some(cfg) = &self.cfg else {
            self.built = None;
            return;
        };
        let af = cfg.to_airframe();
        let sum = Summary::of(&af);
        let issues = cfg.validate();
        let np = if sum.s_ref > 0.0 {
            let x_cg = sum.x_ac_ref - 0.25 * sum.mac_ref + self.cg_frac * sum.mac_ref;
            config::neutral_point(&af, x_cg)
        } else {
            None
        };
        let spec = config::aero_buildup_with(&af, self.mach, self.alt_m, &cfg.drag);
        let (cd0, cd0_parts) = match &spec {
            Some(spec) => {
                let par = spec.buildup.parasite(1.0, spec.mach, spec.altitude_m, 0.0);
                (
                    Some(par.cd0),
                    par.components
                        .iter()
                        .map(|c| (c.name.clone(), c.cd0))
                        .collect(),
                )
            }
            None => (None, vec![]),
        };
        let x_cg = sum.x_ac_ref - 0.25 * sum.mac_ref + self.cg_frac * sum.mac_ref;
        let derivs = config::derivatives(&af, x_cg);
        let zero = config::zero_alpha(&af, x_cg);
        let sweep_rows = if cfg.sweep_states() > 1 {
            config::sweep_table(cfg, x_cg, self.mach, self.alt_m)
        } else {
            vec![]
        };
        self.built = Some(Built {
            sweep_rows,
            af,
            sum,
            issues,
            np,
            cd0,
            cd0_parts,
            spec,
            derivs: derivs.map(|d| Derivs {
                cl0: zero.map(|z| z.0),
                cm0: zero.map(|z| z.1),
                cl_alpha: d.0,
                cm_alpha: d.1,
                cn_beta: d.2,
                cl_beta: d.3,
            }),
        });
    }
}

/// The sweep state (row index) a sizing constraint flies in: the state whose Mach is nearest the
/// constraint's flight Mach; conditions without one (take-off, landing, stall) use the most
/// forward-swept state.
fn state_of(c: &acd_core::constraints::Constraint, rows: &[config::SweepRow]) -> usize {
    let key = |r: &config::SweepRow| r.sweep_deg.unwrap_or(0.0);
    match c.flight_condition() {
        Some((m, _)) => (0..rows.len())
            .min_by(|&a, &b| {
                (rows[a].mach - m)
                    .abs()
                    .total_cmp(&(rows[b].mach - m).abs())
            })
            .unwrap_or(0),
        None => (0..rows.len())
            .min_by(|&a, &b| key(&rows[a]).total_cmp(&key(&rows[b])))
            .unwrap_or(0),
    }
}

/// Drag each enabled constraint gets from the sweep schedule relative to the `reference` state
/// (the one in the project's `[aero_buildup]`): the zero-lift difference plus the induced-drag
/// difference at the constraint's own CL (`beta * ws / q`; zero-lift only when it has no flight
/// condition). `ws` is the takeoff wing loading in N/m2.
fn schedule_cdr(
    rows: &[config::SweepRow],
    reference: usize,
    constraints: &[acd_core::constraints::Constraint],
    ws: f64,
) -> Vec<(String, f64, usize)> {
    let Some(r) = rows.get(reference) else {
        return vec![];
    };
    let (Some(r0), Some(rk)) = (r.cd0, r.k1) else {
        return vec![];
    };
    constraints
        .iter()
        .filter(|c| c.enabled)
        .filter_map(|c| {
            let j = state_of(c, rows);
            let (cd0, k1) = (rows[j].cd0?, rows[j].k1?);
            let cl = c
                .flight_condition()
                .map_or(0.0, |(_, q)| c.beta * ws / q.max(1.0));
            Some((c.name.clone(), (cd0 - r0) + (k1 - rk) * cl * cl, j))
        })
        .collect()
}

/// The builder's mass items: where the CG comes from. Without any the CG (and the gear and balance
/// checks) use the automatic layout's masses.
/// Control power of the hinged controls, from their geometry.
fn controls_card(st: &State, ui: &mut egui::Ui) {
    let Some(b) = &st.built else { return };
    let rows = config::control_rows(&b.af);
    if rows.is_empty() {
        return;
    }
    theme::card(ui, "Control surfaces", |ui| {
        for r in &rows {
            ui.label(
                RichText::new(format!(
                    "{} on {} ({}): {:.0} % span, {:.0} % chord, {:.2} m², tau {:.2}",
                    r.name,
                    r.surface,
                    r.kind.label(),
                    r.span_frac * 100.0,
                    r.chord_frac * 100.0,
                    r.area,
                    r.tau
                ))
                .small(),
            );
            if let Some((what, v)) = r.effect {
                ui.label(RichText::new(format!("   {what}: {v:.3}")).small().weak());
            }
        }
        ui.label(
            RichText::new("Thin-airfoil tau and Helmbold lift slopes: first estimates, no viscous loss or hinge moments.")
                .small()
                .weak(),
        );
    });
}

fn masses_card(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx) -> bool {
    let u = ctx.units;
    let (lk, lu) = u.show(Dim::Length, 1.0);
    let (mk, mu) = u.show(Dim::Mass, 1.0);
    let p = theme::pal(ui.ctx());
    let mut changed = false;
    let mac = st.built.as_ref().map(|b| (b.sum.mac_ref, b.sum.x_ac_ref));
    let auto_masses = |ctx: &Ctx| -> Option<Vec<acd_oml::MassItem>> {
        let sol = ctx.solution?;
        let mut pr = ctx.project.clone();
        pr.configuration = None;
        let o = acd_oml::Overrides::from_project(&pr).unwrap_or_default();
        let inp = acd_oml::OmlInputs::from_solution(&pr, sol, o)?;
        Some(acd_oml::design(&inp).airframe.masses)
    };
    let Some(cfg) = st.cfg.as_mut() else {
        return false;
    };
    theme::card(ui, "Mass items and CG", |ui| {
        if cfg.masses.is_empty() {
            ui.label(
                RichText::new(
                    "No mass items of your own: the CG, the gear check and the balance use the automatic layout's masses, which stay where the automatic layout put them when you move parts.",
                )
                .small(),
            );
        } else {
            let total: f64 = cfg.masses.iter().map(|m| m.mass).sum();
            let cg = |f: fn(&acd_oml::MassItem) -> f64| {
                cfg.masses.iter().map(|m| m.mass * f(m)).sum::<f64>() / total.max(1e-9)
            };
            let (cx, cz) = (cg(|m| m.x), cg(|m| m.z));
            let pct = mac.map(|(m, x_ac)| (cx - (x_ac - 0.25 * m)) / m.max(1e-9) * 100.0);
            ui.label(
                RichText::new(format!(
                    "{} items, {:.1} {mu} total. CG x {:.2} {lu}{}, z {:.2} {lu}.",
                    cfg.masses.len(),
                    total * mk,
                    cx * lk,
                    pct.map_or(String::new(), |v| format!(" ({v:.0} % MAC)")),
                    cz * lk
                ))
                .small(),
            );
        }
        ui.add_space(4.0);
        let n = cfg.masses.len();
        let mut remove = None;
        for (i, m) in cfg.masses.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}  {:.1} {mu}", m.name, m.mass * mk))
                .id_salt(("builder-mass", i, n))
                .default_open(false)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        changed |= ui.text_edit_singleline(&mut m.name).changed();
                    });
                    changed |= row(ui, "Mass", &mut m.mass, mk, mu, 0.0, 1.0e7);
                    changed |= row(ui, "x", &mut m.x, lk, lu, -1000.0, 1000.0);
                    changed |= row(ui, "y", &mut m.y, lk, lu, -1000.0, 1000.0);
                    changed |= row(ui, "z", &mut m.z, lk, lu, -1000.0, 1000.0);
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
        }
        if let Some(i) = remove {
            cfg.masses.remove(i);
            changed = true;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add item").clicked() {
                let x = mac.map_or(0.0, |(m, x_ac)| x_ac - 0.25 * m);
                cfg.masses.push(acd_oml::MassItem {
                    name: format!("Item {}", cfg.masses.len() + 1),
                    group: "Other".into(),
                    mass: 100.0,
                    x,
                    y: 0.0,
                    z: 0.0,
                });
                changed = true;
            }
            let have = ctx.solution.is_some_and(|s| s.design.is_some());
            if ui
                .add_enabled(have, egui::Button::new("Copy from the automatic layout"))
                .on_hover_text("Replaces the items by the masses the automatic layout placed")
                .clicked()
            {
                if let Some(m) = auto_masses(ctx) {
                    cfg.masses = m;
                    changed = true;
                }
            }
            let cid = egui::Id::new("builder-weight-class");
            let mut class: config::WeightClass = ui.data_mut(|d| d.get_temp(cid)).unwrap_or_default();
            egui::ComboBox::from_id_salt(cid)
                .selected_text(class.label())
                .show_ui(ui, |ui| {
                    for c in config::WeightClass::ALL {
                        ui.selectable_value(&mut class, c, c.label());
                    }
                });
            ui.data_mut(|d| d.insert_temp(cid, class));
            if ui
                .button("Structure from geometry")
                .on_hover_text("Adds or refreshes wing, tail and fuselage structure items from the built areas with Raymer's Table 15.2 quick weights (a snapshot: press again after changing the geometry)")
                .clicked()
            {
                cfg.refresh_geometry_masses(class);
                changed = true;
            }
            if !cfg.masses.is_empty() && ui.button("Remove all").clicked() {
                cfg.masses.clear();
                changed = true;
            }
            help::tip(ui, "builder.masses");
        });
        ui.label(
            RichText::new("Structure from geometry adds its own items: remove the automatic layout's structure items first so the weight is not counted twice.")
                .small()
                .color(p.dim),
        );
        ui.label(
            RichText::new("Fuel volume comes from your wing, the gear is checked as placed in the Components list, and the allowed CG range keeps the automatic layout's width.")
                .small()
                .color(p.dim),
        );
    });
    changed
}

/// Draw the tab. `Output::configuration` is `Some(new_table)` when the user changed the components
/// (the caller stores it in `Project.configuration`; None removes the table, back to the automatic
/// layout); `Output::aero_buildup` carries an apply or remove of the built drag in the sizing.
pub fn show(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx) -> Output {
    let mut out = Output::default();
    if st.synced.as_ref() != Some(&ctx.project.configuration) {
        st.cfg = load(ctx.project);
        st.synced = Some(ctx.project.configuration.clone());
        // A configuration that came from outside (import, load, sync) starts a new history.
        st.hist = History {
            last: st.cfg.clone(),
            ..History::default()
        };
        // Screenshot aid: ACD_UI_BUILDER_SEL=<index> starts with that component selected.
        st.sel = std::env::var("ACD_UI_BUILDER_SEL")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|_| st.rev == 0);
        st.rebuild();
    }
    let mut edited = false;
    let mut remove = false;
    #[cfg(target_arch = "wasm32")]
    {
        let files: Vec<_> = st.inbox.lock().unwrap().drain(..).collect();
        for (_, bytes) in files {
            if let Some((i, tip)) = st.airfoil_target.take() {
                let t = String::from_utf8_lossy(&bytes).into_owned();
                edited |= st.set_airfoil_text(i, tip, &t);
            }
        }
    }
    if st.cfg.is_none() {
        let seeded = empty_state(st, ui, ctx);
        if !seeded {
            return out;
        }
        edited = true;
    } else {
        edited |= main(st, ui, ctx, &mut remove, &mut out);
    }
    let mut skip_push = false;
    if st.cfg.is_some() && !remove {
        edited |= keys_and_history(st, ui, &mut skip_push);
    }
    if remove {
        st.cfg = None;
        st.synced = Some(None);
        st.built = None;
        st.hist = History::default();
        out.configuration = Some(None);
        return out;
    }
    if edited {
        // A renamed component keeps its children attached.
        if let (Some(prev), Some(cur)) = (st.hist.last.as_ref(), st.cfg.as_mut()) {
            if prev.components.len() == cur.components.len() {
                let renames: Vec<(String, String)> = prev
                    .components
                    .iter()
                    .zip(&cur.components)
                    .filter(|(a, b)| a.name != b.name)
                    .map(|(a, b)| (a.name.clone(), b.name.clone()))
                    .collect();
                for (old, new) in renames {
                    cur.rename_refs(&old, &new);
                }
            }
        }
        if !skip_push {
            if let Some(cur) = st.cfg.as_mut() {
                cur.assign_ids(id_salt());
                st.hist.record(cur, ui.input(|i| i.time));
            }
        }
        st.rebuild();
        if let Some(c) = &st.cfg {
            if let Ok(v) = c.to_value() {
                st.synced = Some(Some(v.clone()));
                out.configuration = Some(Some(v));
            }
        }
    }
    out
}

/// Keyboard shortcuts of the builder (when no text box has the keyboard) and the undo, redo, copy
/// and paste buttons. Returns true when the configuration changed.
fn keys_and_history(st: &mut State, ui: &mut egui::Ui, skip_push: &mut bool) -> bool {
    let mut edited = false;
    let mut req = st.hist_req.take();
    let mut copy = false;
    let mut paste = false;
    let mut dup = false;
    let mut del = false;
    if !ui.ctx().wants_keyboard_input() {
        ui.input(|i| {
            // Read the modifiers each key event carries: a quick press and release can finish
            // inside one frame, after which `i.modifiers` is already empty.
            for e in &i.events {
                match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => match key {
                        egui::Key::Z if modifiers.command => {
                            req = Some(if modifiers.shift {
                                HistReq::Redo
                            } else {
                                HistReq::Undo
                            });
                        }
                        egui::Key::Y if modifiers.command => req = Some(HistReq::Redo),
                        egui::Key::D if modifiers.command => dup = true,
                        egui::Key::Delete => del = true,
                        _ => {}
                    },
                    egui::Event::Copy => copy = true,
                    egui::Event::Paste(_) => paste = true,
                    _ => {}
                }
            }
        });
    }
    if st.clipboard_req == Some(true) {
        copy = true;
    }
    if st.clipboard_req == Some(false) {
        paste = true;
    }
    st.clipboard_req = None;
    if let Some(r) = req {
        let sel_id = st
            .sel
            .and_then(|i| st.cfg.as_ref().and_then(|c| c.components.get(i)))
            .map(|c| c.id.clone());
        let swapped = st.cfg.take().is_some_and(|cur| {
            let (cfg, moved) = st.hist.step(r, cur);
            st.cfg = Some(cfg);
            moved
        });
        if swapped {
            *skip_push = true;
            edited = true;
            // Keep the selection on the same component when it still exists.
            st.sel = sel_id.and_then(|id| {
                st.cfg
                    .as_ref()
                    .and_then(|c| c.components.iter().position(|k| k.id == id))
            });
            st.status = match r {
                HistReq::Undo => "Undone".into(),
                HistReq::Redo => "Redone".into(),
            };
        }
    }
    let Some(cfg) = &mut st.cfg else {
        return edited;
    };
    if copy {
        if let Some(c) = st.sel.and_then(|i| cfg.components.get(i)) {
            st.clipboard = Some(c.clone());
            st.status = format!("Copied {}", c.name);
            // Also put the name on the system clipboard: Ctrl+V only reaches the app when there is
            // something to paste.
            ui.ctx().copy_text(c.name.clone());
        }
    }
    if paste {
        if let Some(mut c) = st.clipboard.clone() {
            c.name = cfg.unique_name(&c.name);
            c.id.clear();
            let at = st
                .sel
                .map_or(cfg.components.len(), |i| (i + 1).min(cfg.components.len()));
            cfg.components.insert(at, c);
            st.sel = Some(at);
            edited = true;
        }
    }
    if dup {
        if let Some(i) = st.sel.filter(|i| *i < cfg.components.len()) {
            let mut c = cfg.components[i].clone();
            c.name = cfg.unique_name(&c.name);
            c.id.clear();
            cfg.components.insert(i + 1, c);
            st.sel = Some(i + 1);
            edited = true;
        }
    }
    if del {
        if let Some(i) = st.sel.filter(|i| *i < cfg.components.len()) {
            cfg.remove_component(i);
            st.sel = None;
            edited = true;
        }
    }
    edited
}

/// First-run screen. Returns true when a configuration was created.
fn empty_state(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx) -> bool {
    let mut made = false;
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.set_max_width(640.0);
        theme::card(ui, "Configuration builder", |ui| {
            ui.label(
                "Build the airframe component by component: wings with any number of sections, tails, canards, \
                 fuselage, nacelles, pods, booms, rotors, propellers and landing gear. The geometry you build \
                 drives the drag buildup, the neutral point, the tail volumes and every OML export.",
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Until you start one, the automatic layout from the Layout / OML tab is used.")
                    .weak(),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let have = ctx.solution.map(|s| s.design.is_some()).unwrap_or(false);
                ui.add_enabled_ui(have, |ui| {
                    if controls::button(ui, "Start from the automatic layout", Kind::Primary)
                        .on_hover_text("Copy the layout designed from your sizing results into editable components")
                        .on_disabled_hover_text("Needs a feasible design point first")
                        .clicked()
                    {
                        if let Some(c) = from_automatic(ctx) {
                            st.cfg = Some(c);
                            made = true;
                        } else {
                            st.status = "The automatic layout could not be built.".into();
                        }
                    }
                });
                if controls::button(ui, "Start from a small airplane", Kind::Secondary).clicked() {
                    st.cfg = Some(config::starter());
                    made = true;
                }
                if controls::button(ui, "Start from a swing-wing jet", Kind::Secondary)
                    .on_hover_text("A variable-sweep jet with take-off, cruise and dash sweep states")
                    .clicked()
                {
                    st.cfg = Some(config::swing_starter());
                    made = true;
                }
                if controls::button(ui, "Start empty", Kind::Secondary).clicked() {
                    st.cfg = Some(Configuration {
                        name: ctx.project.name.clone(),
                        ..Default::default()
                    });
                    made = true;
                }
            });
            if !st.status.is_empty() {
                ui.label(RichText::new(&st.status).color(theme::pal(ui.ctx()).bad));
            }
        });
    });
    if made {
        st.synced = None;
        st.sel = None;
    }
    made
}

fn from_automatic(ctx: &Ctx) -> Option<Configuration> {
    let sol = ctx.solution?;
    let mut p = ctx.project.clone();
    p.configuration = None;
    let o = acd_oml::Overrides::from_project(&p).unwrap_or_default();
    let inp = acd_oml::OmlInputs::from_solution(&p, sol, o)?;
    let d = acd_oml::design(&inp);
    let mut c = Configuration::from_airframe(&d.airframe);
    c.name = ctx.project.name.clone();
    Some(c)
}

fn main(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx, remove: &mut bool, out: &mut Output) -> bool {
    let mut edited = false;
    let full = ui.available_height();
    let u = ctx.units;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(250.0, full),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("builder_list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(236.0);
                        let (lk, lu) = u.show(Dim::Length, 1.0);
                        edited |= component_list(st, ui, remove, lk, lu);
                    });
            },
        );
        ui.separator();
        let right_w = 340.0f32;
        let mid_w = (ui.available_width() - right_w - 36.0).max(240.0);
        ui.allocate_ui_with_layout(
            vec2(mid_w, full),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("builder_center")
                    .auto_shrink([false, false])
                    .show(ui, |ui| edited |= center(st, ui, ctx));
            },
        );
        ui.separator();
        ui.allocate_ui_with_layout(
            vec2(right_w, full),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("builder_right")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(right_w - 34.0);
                        let mut r = st.right;
                        controls::segmented(ui, &mut r, &["Properties", "Analysis"]);
                        st.right = r;
                        ui.add_space(6.0);
                        if st.right == 0 {
                            edited |= inspector(st, ui, u);
                        } else {
                            edited |= analysis(st, ui, ctx, out);
                        }
                    });
            },
        );
    });
    edited
}

// ---------------------------------------------------------------------------------------------
// Component list
// ---------------------------------------------------------------------------------------------

fn component_list(st: &mut State, ui: &mut egui::Ui, remove: &mut bool, lk: f64, lu: &str) -> bool {
    let mut edited = false;
    let p = theme::pal(ui.ctx());
    ui.horizontal(|ui| {
        theme::card_title(ui, "Components");
        help::tip(ui, "builder.components");
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Add", |ui| {
            for pr in Preset::ALL {
                if ui.button(pr.label()).clicked() {
                    if let Some(cfg) = &mut st.cfg {
                        let mut c = cfg.new_component(pr);
                        c.name = cfg.unique_name(&c.name);
                        cfg.components.push(c);
                        st.sel = Some(cfg.components.len() - 1);
                        edited = true;
                    }
                    ui.close();
                }
            }
        });
        let has = st.sel.is_some();
        ui.add_enabled_ui(has, |ui| {
            if ui.button("Duplicate").clicked() {
                if let (Some(cfg), Some(i)) = (&mut st.cfg, st.sel) {
                    let mut c = cfg.components[i].clone();
                    c.name = cfg.unique_name(&c.name);
                    c.id.clear();
                    cfg.components.insert(i + 1, c);
                    st.sel = Some(i + 1);
                    edited = true;
                }
            }
            ui.menu_button("Pattern", |ui| {
                ui.set_min_width(210.0);
                let pt = &mut st.pattern;
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut pt.circular, false, "Linear");
                    ui.selectable_value(&mut pt.circular, true, "Circular");
                });
                row(ui, "Copies in all", &mut pt.n, 1.0, "", 2.0, 64.0);
                if pt.circular {
                    ui.horizontal(|ui| {
                        ui.label("About axis");
                        for (k, l) in ["x", "y", "z"].iter().enumerate() {
                            ui.selectable_value(&mut pt.axis, k, *l);
                        }
                    });
                    for (k, l) in ["Centre x", "Centre y", "Centre z"].iter().enumerate() {
                        row(ui, l, &mut pt.centre[k], lk, lu, -1000.0, 1000.0);
                    }
                    row(
                        ui,
                        "Total angle",
                        &mut pt.total_deg,
                        1.0,
                        "deg",
                        -360.0,
                        360.0,
                    );
                } else {
                    for (k, l) in ["Step x", "Step y", "Step z"].iter().enumerate() {
                        row(ui, l, &mut pt.step[k], lk, lu, -1000.0, 1000.0);
                    }
                }
                ui.label(
                    egui::RichText::new("Counts the original as copy 1.")
                        .small()
                        .weak(),
                );
                if ui.button("Make copies").clicked() {
                    if let (Some(cfg), Some(i)) = (&mut st.cfg, st.sel) {
                        let kind = if pt.circular {
                            config::Pattern::Circular {
                                axis: pt.axis,
                                centre: pt.centre,
                                total_deg: pt.total_deg,
                            }
                        } else {
                            config::Pattern::Linear { step: pt.step }
                        };
                        let copies = cfg.pattern_copies(i, pt.n.round() as usize, &kind);
                        if !copies.is_empty() {
                            let at = i + 1;
                            for (k, c) in copies.into_iter().enumerate() {
                                cfg.components.insert(at + k, c);
                            }
                            edited = true;
                        }
                    }
                    ui.close();
                }
            });
            if ui.button("Delete").clicked() {
                if let (Some(cfg), Some(i)) = (&mut st.cfg, st.sel) {
                    cfg.remove_component(i);
                    st.sel = None;
                    edited = true;
                }
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        let (u, r) = (!st.hist.undo.is_empty(), !st.hist.redo.is_empty());
        if ui
            .add_enabled(u, egui::Button::new("Undo"))
            .on_hover_text("Ctrl+Z")
            .clicked()
        {
            st.hist_req = Some(HistReq::Undo);
        }
        if ui
            .add_enabled(r, egui::Button::new("Redo"))
            .on_hover_text("Ctrl+Shift+Z or Ctrl+Y")
            .clicked()
        {
            st.hist_req = Some(HistReq::Redo);
        }
        if ui
            .add_enabled(st.sel.is_some(), egui::Button::new("Copy"))
            .on_hover_text("Ctrl+C")
            .clicked()
        {
            st.clipboard_req = Some(true);
        }
        if ui
            .add_enabled(st.clipboard.is_some(), egui::Button::new("Paste"))
            .on_hover_text("Ctrl+V")
            .clicked()
        {
            st.clipboard_req = Some(false);
        }
    });
    ui.add_space(6.0);
    let n = st.cfg.as_ref().map_or(0, |c| c.components.len());
    let mut swap: Option<(usize, usize)> = None;
    for i in 0..n {
        let Some(cfg) = &mut st.cfg else { break };
        let c = &mut cfg.components[i];
        let sel = st.sel == Some(i);
        let issue = st
            .built
            .as_ref()
            .and_then(|b| b.issues.iter().find(|x| x.component == c.name));
        ui.horizontal(|ui| {
            let mut vis = c.visible;
            if ui
                .checkbox(&mut vis, "")
                .on_hover_text(
                    "Show or hide (hidden parts stay in the file but are left out of the build)",
                )
                .changed()
            {
                c.visible = vis;
                edited = true;
            }
            let label = RichText::new(&c.name).color(if sel { p.accent } else { p.text });
            let r = ui.selectable_label(sel, label);
            if r.clicked() {
                st.sel = Some(i);
                st.right = 0;
            }
            ui.label(RichText::new(c.spec.type_label()).small().weak());
            if let Some(x) = issue {
                ui.label(
                    RichText::new(if x.error { "!" } else { "?" }).color(if x.error {
                        p.bad
                    } else {
                        p.warn
                    }),
                )
                .on_hover_text(&x.text);
            }
        });
        if sel {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                if ui.small_button("Up").clicked() && i > 0 {
                    swap = Some((i, i - 1));
                }
                if ui.small_button("Down").clicked() && i + 1 < n {
                    swap = Some((i, i + 1));
                }
            });
        }
    }
    if let (Some((a, b)), Some(cfg)) = (swap, &mut st.cfg) {
        cfg.components.swap(a, b);
        st.sel = Some(b);
        edited = true;
    }
    ui.add_space(10.0);
    ui.separator();
    ui.menu_button("More", |ui| {
        if ui
            .button("Remove the configuration (use the automatic layout)")
            .clicked()
        {
            *remove = true;
            ui.close();
        }
    });
    edited
}

// ---------------------------------------------------------------------------------------------
// Centre: 3D and three-view
// ---------------------------------------------------------------------------------------------

/// Returns true when the sweep state was switched (the configuration changed).
fn center(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx) -> bool {
    let mut switched = false;
    if let Some(cfg) = &mut st.cfg {
        let n = cfg.sweep_states();
        if n > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sweep state").small().weak());
                for i in 0..n {
                    let name = cfg.sweep_state_name(i).unwrap_or_default();
                    if ui
                        .selectable_label(cfg.sweep_state == i, name)
                        .on_hover_text("Shows and analyses the wing swung to this state")
                        .clicked()
                        && cfg.sweep_state != i
                    {
                        cfg.sweep_state = i;
                        switched = true;
                    }
                }
                help::tip(ui, "builder.sweep");
            });
            ui.add_space(2.0);
        }
    }
    if switched {
        st.rebuild();
    }
    let Some(b) = &st.built else { return switched };
    ui.horizontal_wrapped(|ui| {
        let mut l = st.layout;
        controls::segmented(ui, &mut l, &["3D and 3-view", "3D", "3-view"]);
        st.layout = l;
        ui.separator();
        for (i, name) in ["Iso", "Top", "Side", "Front"].iter().enumerate() {
            if ui.small_button(*name).clicked() {
                st.view.preset(i);
            }
        }
        ui.checkbox(&mut st.view.grid, "Grid");
        ui.checkbox(&mut st.view.wire, "Edges");
        ui.checkbox(&mut st.view.persp, "Perspective");
        help::tip(ui, "builder.view");
    });
    ui.add_space(4.0);
    let sel_name = st
        .sel
        .and_then(|i| st.cfg.as_ref()?.components.get(i).map(|c| c.name.clone()));
    let avail = ui.available_height().max(420.0);
    if st.layout != 2 {
        let h = if st.layout == 1 {
            avail - 12.0
        } else {
            (avail * 0.58).max(300.0)
        };
        let gizmo = st
            .sel
            .and_then(|i| st.cfg.as_ref()?.components.get(i).map(|c| c.origin));
        let out = view3d::show(
            ui,
            &mut st.view,
            &b.af,
            st.rev,
            sel_name.as_deref(),
            gizmo,
            h,
        );
        if let Some(name) = out.picked {
            if let Some(cfg) = &st.cfg {
                st.sel = cfg.components.iter().position(|c| c.name == name);
                st.right = 0;
            }
        }
        if let (Some(o), Some(i)) = (out.moved, st.sel) {
            if let Some(c) = st.cfg.as_mut().and_then(|c| c.components.get_mut(i)) {
                c.origin = o;
                switched = true;
            }
        }
        ui.add_space(6.0);
    }
    if st.layout != 1 {
        let dark = ui.visuals().dark_mode;
        let opts = ViewOpts {
            compartments: false,
            marks: false,
            dims: true,
            units: ctx.units,
        };
        let h = if st.layout == 2 {
            avail - 12.0
        } else {
            (avail * 0.38).max(240.0)
        };
        tab_oml_view::three_view_af(
            ui,
            &b.af,
            &acd_oml::design::Stability::default(),
            dark,
            &opts,
            1.0,
            &|_: Layer| 1.0,
            h,
        );
    }
    switched
}

// ---------------------------------------------------------------------------------------------
// Inspector
// ---------------------------------------------------------------------------------------------

/// A labelled number row in display units; returns true when the value changed.
fn row(ui: &mut egui::Ui, label: &str, v: &mut f64, k: f64, unit: &str, lo: f64, hi: f64) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(108.0, 18.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(108.0);
                ui.add(egui::Label::new(label).truncate())
            },
        );
        let mut shown = *v * k;
        let r = controls::num_field(ui, &mut shown, unit, lo * k..=hi * k);
        if r.changed() {
            *v = shown / k;
            changed = true;
        }
    });
    changed
}

fn lrow(ui: &mut egui::Ui, label: &str, v: &mut f64, lk: f64, lu: &str) -> bool {
    row(ui, label, v, lk, lu, -1000.0, 1000.0)
}

fn pos_row(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f64,
    lk: f64,
    lu: &str,
    lo: f64,
    hi: f64,
) -> bool {
    row(ui, label, v, lk, lu, lo, hi)
}

fn inspector(st: &mut State, ui: &mut egui::Ui, u: UnitSystem) -> bool {
    let mut edited = false;
    let (lk, lu) = u.show(Dim::Length, 1.0);
    let Some(cfg) = &mut st.cfg else { return false };
    ui.horizontal(|ui| {
        theme::card_title(ui, "Properties");
        help::tip(ui, "builder.properties");
    });
    ui.add_space(4.0);
    let Some(i) = st.sel.filter(|i| *i < cfg.components.len()) else {
        ui.label(
            RichText::new("Select a component in the list or click it in the 3D view.").weak(),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Name");
            controls::text_field(ui, &mut cfg.name, 160.0, controls::FieldState::Normal);
        });
        return edited;
    };
    // Possible parents: every other component that does not hang below this one.
    let me = cfg.components[i].name.clone();
    let below_me = |cfg: &config::Configuration, mut n: String| {
        for _ in 0..64 {
            if n == me {
                return true;
            }
            match cfg
                .components
                .iter()
                .find(|q| q.name == n)
                .and_then(|q| q.parent.clone())
            {
                Some(p) => n = p,
                None => return false,
            }
        }
        true
    };
    let parents: Vec<String> = cfg
        .components
        .iter()
        .map(|q| q.name.clone())
        .filter(|n| !below_me(cfg, n.clone()))
        .collect();
    let c = &mut cfg.components[i];
    ui.horizontal(|ui| {
        ui.label("Name");
        let r = controls::text_field(ui, &mut c.name, 170.0, controls::FieldState::Normal);
        if r.changed() {
            edited = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Attached to");
        let shown = c.parent.clone().unwrap_or_else(|| "(aircraft)".into());
        egui::ComboBox::from_id_salt(("builder-parent", i))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui.selectable_label(c.parent.is_none(), "(aircraft)").clicked() {
                    c.parent = None;
                    edited = true;
                }
                for n in &parents {
                    if ui
                        .selectable_label(c.parent.as_deref() == Some(n.as_str()), n)
                        .clicked()
                    {
                        c.parent = Some(n.clone());
                        edited = true;
                    }
                }
            })
            .response
            .on_hover_text(
                "The position below is then an offset in the parent's axes, and the yaw adds to its.",
            );
    });
    ui.add_space(2.0);
    ui.label(RichText::new("Position and rotation").small().weak());
    edited |= lrow(ui, "x (aft)", &mut c.origin[0], lk, lu);
    edited |= lrow(ui, "y (starboard)", &mut c.origin[1], lk, lu);
    edited |= lrow(ui, "z (up)", &mut c.origin[2], lk, lu);
    let is_wing = matches!(c.spec, Spec::Wing(_));
    let is_rotor = matches!(c.spec, Spec::Rotor(_));
    if is_wing {
        edited |= row(
            ui,
            "Roll (cant)",
            &mut c.roll_deg,
            1.0,
            "deg",
            -180.0,
            180.0,
        );
        edited |= row(ui, "Incidence", &mut c.pitch_deg, 1.0, "deg", -30.0, 30.0);
        edited |= row(ui, "Yaw", &mut c.yaw_deg, 1.0, "deg", -90.0, 90.0);
    } else if is_rotor {
        edited |= row(
            ui,
            "Axis pitch",
            &mut c.pitch_deg,
            1.0,
            "deg",
            -180.0,
            180.0,
        );
        edited |= row(ui, "Yaw", &mut c.yaw_deg, 1.0, "deg", -180.0, 180.0);
    }
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);
    match &mut c.spec {
        Spec::Wing(w) => {
            edited |= wing_editor(
                ui,
                w,
                lk,
                lu,
                st.built.as_ref(),
                &c.name,
                &mut st.airfoil_req,
            )
        }
        Spec::Body(b) => edited |= body_editor(ui, b, lk, lu),
        Spec::Rotor(r) => edited |= rotor_editor(ui, r, lk, lu),
        Spec::Gear(g) => {
            ui.label(RichText::new("Wheel").small().weak());
            edited |= lrow(ui, "Drop x", &mut g.wheel_offset[0], lk, lu);
            edited |= lrow(ui, "Drop y", &mut g.wheel_offset[1], lk, lu);
            edited |= lrow(ui, "Drop z", &mut g.wheel_offset[2], lk, lu);
            edited |= pos_row(ui, "Tire diameter", &mut g.tire_diameter, lk, lu, 0.02, 3.0);
            edited |= pos_row(ui, "Tire width", &mut g.tire_width, lk, lu, 0.0, 1.0);
            let mut w = g.wheels as f64;
            if row(ui, "Wheels", &mut w, 1.0, "", 1.0, 8.0) {
                g.wheels = w.round().max(1.0) as u32;
                edited = true;
            }
            edited |= ui
                .checkbox(&mut g.symmetric, "Mirrored about the centre line")
                .changed();
        }
    }
    if let Some(tip) = st.airfoil_req.take() {
        #[cfg(target_arch = "wasm32")]
        {
            st.airfoil_target = Some((i, tip));
            crate::plat::web::pick(st.inbox.clone(), ui.ctx().clone(), &["dat", "txt"]);
        }
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Airfoil coordinates", &["dat", "txt"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(t) => edited |= st.set_airfoil_text(i, tip, &t),
                Err(e) => st.status = format!("Could not read {}: {e}", path.display()),
            }
        }
        let _ = tip;
    }
    edited
}

fn wing_editor(
    ui: &mut egui::Ui,
    w: &mut config::WingSpec,
    lk: f64,
    lu: &str,
    built: Option<&Built>,
    name: &str,
    airfoil_req: &mut Option<bool>,
) -> bool {
    let mut edited = false;
    ui.label(RichText::new("Surface").small().weak());
    ui.horizontal(|ui| {
        ui.label("Role");
        egui::ComboBox::from_id_salt("builder-role")
            .selected_text(w.role.label())
            .show_ui(ui, |ui| {
                for r in [
                    SurfaceRole::Wing,
                    SurfaceRole::Canard,
                    SurfaceRole::HorizontalTail,
                    SurfaceRole::VerticalTail,
                    SurfaceRole::VTail,
                    SurfaceRole::RearWing,
                    SurfaceRole::Winglet,
                ] {
                    if ui.selectable_value(&mut w.role, r, r.label()).changed() {
                        edited = true;
                    }
                }
            });
    });
    edited |= ui
        .checkbox(&mut w.symmetric, "Mirrored about the centre line")
        .changed();
    // Read-out of the built planform.
    if let Some(s) = built.and_then(|b| b.af.surfaces.iter().find(|s| s.name == name)) {
        ui.label(
            RichText::new(format!(
                "Span {:.2} {lu}, area {:.2} m², AR {:.2}, taper {:.2}, c/4 sweep {:.1}°, MAC {:.2} {lu}",
                s.span() * lk,
                s.area(),
                s.aspect_ratio(),
                s.sections.last().map_or(1.0, |t| t.chord) / s.sections[0].chord.max(1e-9),
                s.sweep_deg_at(0.25),
                s.mac().0 * lk
            ))
            .small()
            .weak(),
        );
    }
    ui.add_space(4.0);
    edited |= planform_driver(ui, w, name, lk, lu);
    ui.add_space(4.0);
    ui.label(RichText::new("Root station").small().weak());
    edited |= pos_row(ui, "Root chord", &mut w.root_chord, lk, lu, 0.02, 100.0);
    edited |= airfoil_row(ui, "Airfoil", &mut w.airfoil, airfoil_req, false);
    if w.airfoil.is_some() {
        edited |= airfoil_row(ui, "Tip airfoil", &mut w.airfoil_tip, airfoil_req, true);
    } else {
        edited |= row(ui, "Thickness t/c", &mut w.tc, 100.0, "%", 0.02, 0.6);
        edited |= row(ui, "Camber", &mut w.camber, 100.0, "%", 0.0, 0.1);
        edited |= row(
            ui,
            "Camber position",
            &mut w.camber_pos,
            100.0,
            "%c",
            0.1,
            0.9,
        );
    }
    edited |= row(ui, "Twist", &mut w.root_twist_deg, 1.0, "deg", -20.0, 20.0);
    if w.role == SurfaceRole::Wing {
        edited |= pos_row(ui, "Body fillet", &mut w.fillet, lk, lu, 0.0, 5.0);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Segments").small().weak());
        help::tip(ui, "builder.segments");
    });
    let n = w.segments.len();
    let has_swing = w.swing.is_some();
    let mut remove: Option<usize> = None;
    for (i, s) in w.segments.iter_mut().enumerate() {
        egui::CollapsingHeader::new(format!("Segment {}", i + 1))
            .id_salt(("builder-seg", i, n))
            .default_open(n <= 2)
            .show(ui, |ui| {
                edited |= pos_row(ui, "Span", &mut s.span, lk, lu, 0.01, 200.0);
                edited |= pos_row(ui, "Tip chord", &mut s.tip_chord, lk, lu, 0.02, 100.0);
                edited |= row(ui, "Sweep", &mut s.sweep_deg, 1.0, "deg", -80.0, 80.0);
                edited |= row(ui, "Sweep at", &mut s.sweep_loc, 100.0, "%c", 0.0, 1.0);
                edited |= row(ui, "Dihedral", &mut s.dihedral_deg, 1.0, "deg", -80.0, 80.0);
                edited |= row(ui, "Tip twist", &mut s.twist_deg, 1.0, "deg", -20.0, 20.0);
                if i + 1 < n && !has_swing {
                    edited |= row(ui, "Blend to next", &mut s.blend, 100.0, "%", 0.0, 1.0);
                }
                let mut tc = s.tc.unwrap_or(w_tc_hint());
                if w.airfoil.is_none()
                    && (s.tc.is_some() || ui.small_button("Set tip thickness").clicked())
                {
                    if s.tc.is_none() {
                        s.tc = Some(0.12);
                        tc = 0.12;
                    }
                    if row(ui, "Tip t/c", &mut tc, 100.0, "%", 0.02, 0.6) {
                        s.tc = Some(tc);
                        edited = true;
                    }
                }
                if w.airfoil.is_some() {
                    ui.horizontal(|ui| {
                        ui.label("Tip airfoil");
                        let mut t = s
                            .airfoil
                            .as_ref()
                            .map(|a| a.name.clone())
                            .unwrap_or_default();
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut t)
                                .hint_text("blend")
                                .desired_width(100.0),
                        );
                        if r.changed() {
                            s.airfoil = if t.trim().is_empty() {
                                None
                            } else {
                                Some(config::AirfoilSpec::naca(&t))
                            };
                            edited = true;
                        }
                        edited |= library_menu(ui, ("seg-lib", i), &mut s.airfoil);
                        if s.airfoil.is_some() && ui.small_button("×").clicked() {
                            s.airfoil = None;
                            edited = true;
                        }
                    });
                    if let Some(Err(e)) = s.airfoil.as_ref().map(|a| a.profile()) {
                        ui.label(
                            RichText::new(format!("Not used yet: {e}"))
                                .small()
                                .color(theme::pal(ui.ctx()).warn),
                        );
                    }
                }
                if n > 1 && ui.small_button("Remove this segment").clicked() {
                    remove = Some(i);
                }
            });
    }
    if let Some(i) = remove {
        w.segments.remove(i);
        edited = true;
    }
    if ui.button("Add segment").clicked() {
        let last = w
            .segments
            .last()
            .cloned()
            .unwrap_or_else(|| WingSegment::new(1.0, 0.5));
        let mut s = WingSegment::new(0.25 * last.span.max(0.4), 0.7 * last.tip_chord);
        s.sweep_deg = last.sweep_deg;
        s.sweep_loc = last.sweep_loc;
        s.twist_deg = last.twist_deg;
        w.segments.push(s);
        edited = true;
    }
    edited |= controls_editor(ui, w);
    edited |= swing_editor(ui, w);
    edited
}

/// The variable-sweep section: pivot after segment N and the named sweep states.
/// Hinged trailing-edge controls of a wing: name, kind, span range, chord fraction, deflection.
fn controls_editor(ui: &mut egui::Ui, w: &mut config::WingSpec) -> bool {
    let mut edited = false;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Control surfaces").small().weak());
        help::tip(ui, "builder.controls");
    });
    let mut remove: Option<usize> = None;
    let role = w.role;
    for (i, k) in w.controls.iter_mut().enumerate() {
        egui::CollapsingHeader::new(format!("{} ({})", k.name, k.kind.label()))
            .id_salt(("builder-ctl", i))
            .default_open(w.segments.len() <= 2)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    edited |=
                        controls::text_field(ui, &mut k.name, 120.0, controls::FieldState::Normal)
                            .changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Kind");
                    egui::ComboBox::from_id_salt(("builder-ctl-kind", i))
                        .selected_text(k.kind.label())
                        .show_ui(ui, |ui| {
                            for kind in ControlKind::ALL {
                                edited |= ui
                                    .selectable_value(&mut k.kind, kind, kind.label())
                                    .changed();
                            }
                        });
                });
                edited |= row(ui, "Inboard", &mut k.y0, 100.0, "% span", 0.0, 0.98);
                edited |= row(ui, "Outboard", &mut k.y1, 100.0, "% span", 0.02, 1.0);
                edited |= row(ui, "Chord", &mut k.chord_frac, 100.0, "% chord", 0.05, 0.6);
                edited |= row(
                    ui,
                    "Deflection",
                    &mut k.deflection_deg,
                    1.0,
                    "deg",
                    -45.0,
                    45.0,
                );
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
            });
    }
    if let Some(i) = remove {
        w.controls.remove(i);
        edited = true;
    }
    ui.horizontal_wrapped(|ui| {
        let presets: &[(ControlKind, &str, f64, f64, f64)] = match role {
            SurfaceRole::VerticalTail => &[(ControlKind::Rudder, "Rudder", 0.05, 0.95, 0.3)],
            SurfaceRole::HorizontalTail | SurfaceRole::Canard => {
                &[(ControlKind::Elevator, "Elevator", 0.05, 0.95, 0.3)]
            }
            _ => &[
                (ControlKind::Aileron, "Aileron", 0.6, 0.95, 0.25),
                (ControlKind::Flap, "Flap", 0.1, 0.55, 0.25),
                (ControlKind::Elevon, "Elevon", 0.1, 0.95, 0.25),
            ],
        };
        for (kind, name, y0, y1, cf) in presets {
            if ui.small_button(format!("Add {}", kind.label())).clicked() {
                w.controls.push(Control {
                    name: name.to_string(),
                    kind: *kind,
                    y0: *y0,
                    y1: *y1,
                    chord_frac: *cf,
                    deflection_deg: 0.0,
                });
                edited = true;
            }
        }
    });
    edited
}

/// Root or tip airfoil: a NACA 4- or 5-digit designation typed in, or an airfoil file.
/// A menu of the bundled airfoils; picking one fills `slot` with its name.
fn library_menu(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    slot: &mut Option<config::AirfoilSpec>,
) -> bool {
    let mut edited = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text("Library")
        .width(48.0)
        .show_ui(ui, |ui| {
            for (name, _) in acd_oml::airfoil::LIBRARY {
                if ui.selectable_label(false, *name).clicked() {
                    *slot = Some(config::AirfoilSpec::naca(name));
                    edited = true;
                }
            }
        })
        .response
        .on_hover_text(
            "Bundled airfoils (UIUC coordinate database). NACA sections: type the designation.",
        );
    edited
}

fn airfoil_row(
    ui: &mut egui::Ui,
    label: &str,
    slot: &mut Option<config::AirfoilSpec>,
    req: &mut Option<bool>,
    tip: bool,
) -> bool {
    let mut edited = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let from_file = slot.as_ref().is_some_and(|a| a.coords.is_some());
        if from_file {
            ui.label(RichText::new(slot.as_ref().map_or("", |a| a.name.as_str())).small());
        } else {
            let mut t = slot.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            let r = ui.add(
                egui::TextEdit::singleline(&mut t)
                    .hint_text(if tip { "same as root" } else { "NACA 23012" })
                    .desired_width(88.0),
            );
            if r.changed() {
                *slot = if t.trim().is_empty() {
                    None
                } else {
                    Some(config::AirfoilSpec::naca(&t))
                };
                edited = true;
            }
        }
        edited |= library_menu(ui, ("root-lib", tip), slot);
        if ui.small_button("File…").clicked() {
            *req = Some(tip);
        }
        if slot.is_some() && ui.small_button("×").on_hover_text("Clear").clicked() {
            *slot = None;
            edited = true;
        }
    });
    if let Some(a) = slot.as_ref() {
        match a.profile() {
            Ok(p) => {
                let (m, xm) = p.camber();
                ui.label(
                    RichText::new(format!(
                        "t/c {:.1} %, camber {:.1} % at {:.0} % chord",
                        p.thickness() * 100.0,
                        if m.abs() < 5e-4 { 0.0 } else { m * 100.0 },
                        xm * 100.0
                    ))
                    .small()
                    .weak(),
                );
            }
            Err(e) => {
                ui.label(
                    RichText::new(format!("Not used yet: {e}"))
                        .small()
                        .color(theme::pal(ui.ctx()).warn),
                );
            }
        }
    }
    edited
}

fn swing_editor(ui: &mut egui::Ui, w: &mut config::WingSpec) -> bool {
    let mut edited = false;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let mut on = w.swing.is_some();
        let can = w.symmetric && w.role != acd_oml::SurfaceRole::VerticalTail && w.segments.len() > 1;
        if ui
            .add_enabled(can || on, egui::Checkbox::new(&mut on, "Variable sweep"))
            .on_hover_text("Swing wing: the panels outboard of the pivot rotate between named sweep states. Needs at least two segments; the pivot sits at a segment boundary")
            .on_disabled_hover_text("Add a segment first, on a mirrored wing")
            .changed()
        {
            w.swing = if on { Some(w.default_swing()) } else { None };
            edited = true;
        }
        help::tip(ui, "builder.sweep");
    });
    let n_seg = w.segments.len();
    let drawn = w.drawn_swing_sweep();
    if let Some(sw) = &mut w.swing {
        let mut fixed = sw.fixed_segments as f64;
        if row(
            ui,
            "Fixed segments",
            &mut fixed,
            1.0,
            "",
            1.0,
            (n_seg - 1).max(1) as f64,
        ) {
            sw.fixed_segments = (fixed.round() as usize).clamp(1, n_seg.saturating_sub(1).max(1));
            edited = true;
        }
        if let Some(d) = drawn {
            ui.label(
                RichText::new(format!(
                    "The drawn segments are the reference: the swinging panel is at {d:.1}° c/4 there. Each state sets an absolute c/4 sweep."
                ))
                .small()
                .weak(),
            );
        }
        let mut remove = None;
        let n = sw.states.len();
        for (i, st) in sw.states.iter_mut().enumerate() {
            egui::CollapsingHeader::new(st.name.clone())
                .id_salt(("builder-sweep-state", i, n))
                .default_open(true)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        edited |= ui.text_edit_singleline(&mut st.name).changed();
                    });
                    edited |= row(ui, "Sweep (c/4)", &mut st.sweep_deg, 1.0, "deg", 0.0, 85.0);
                    let mut m = st.mach.unwrap_or(0.3);
                    let mut has = st.mach.is_some();
                    if ui.checkbox(&mut has, "Mach for the drag").changed() {
                        st.mach = has.then_some(m);
                        edited = true;
                    }
                    if has && row(ui, "Mach", &mut m, 1.0, "", 0.05, 4.0) {
                        st.mach = Some(m);
                        edited = true;
                    }
                    if n > 1 && ui.small_button("Remove this state").clicked() {
                        remove = Some(i);
                    }
                });
        }
        if let Some(i) = remove {
            sw.states.remove(i);
            edited = true;
        }
        if ui.button("Add sweep state").clicked() {
            let last = sw.states.last().map_or(30.0, |s| s.sweep_deg);
            sw.states.push(config::SweepState {
                name: format!("State {}", sw.states.len() + 1),
                sweep_deg: (last + 10.0).min(75.0),
                mach: None,
            });
            edited = true;
        }
    }
    edited
}

fn w_tc_hint() -> f64 {
    0.12
}

fn body_editor(ui: &mut egui::Ui, b: &mut config::BodySpec, lk: f64, lu: &str) -> bool {
    let mut edited = false;
    ui.horizontal(|ui| {
        ui.label("Kind");
        egui::ComboBox::from_id_salt("builder-body-role")
            .selected_text(format!("{:?}", b.role))
            .show_ui(ui, |ui| {
                for r in [
                    BodyRole::Fuselage,
                    BodyRole::Nacelle,
                    BodyRole::Boom,
                    BodyRole::Pylon,
                    BodyRole::Pod,
                ] {
                    if ui
                        .selectable_value(&mut b.role, r, format!("{r:?}"))
                        .changed()
                    {
                        edited = true;
                    }
                }
            });
    });
    edited |= ui
        .checkbox(&mut b.symmetric, "Mirrored about the centre line")
        .on_hover_text("Applies when the component sits off the centre line")
        .changed();
    edited |= inlet_editor(ui, b, lk, lu);
    edited |= canopy_editor(ui, b, lk, lu);
    if !b.stations.is_empty() {
        edited |= stations_editor(ui, b, lk, lu);
        return edited;
    }
    edited |= pos_row(ui, "Length", &mut b.length, lk, lu, 0.05, 200.0);
    edited |= pos_row(ui, "Width", &mut b.width, lk, lu, 0.02, 50.0);
    edited |= pos_row(ui, "Height", &mut b.height, lk, lu, 0.02, 50.0);
    edited |= shape_row(
        ui,
        "Section shape",
        &mut b.section_exp,
        "builder-sect-shape",
    );
    ui.add_space(4.0);
    ui.label(RichText::new("Nose").small().weak());
    edited |= pos_row(ui, "Nose length", &mut b.nose_length, lk, lu, 0.0, 200.0);
    edited |= row(ui, "Nose tip size", &mut b.nose_end, 100.0, "%", 0.0, 1.0);
    edited |= row(ui, "Nose profile", &mut b.nose_exp, 1.0, "", 1.0, 6.0);
    ui.label(RichText::new("Tail").small().weak());
    edited |= pos_row(ui, "Tail length", &mut b.tail_length, lk, lu, 0.0, 200.0);
    edited |= row(ui, "Tail tip size", &mut b.tail_end, 100.0, "%", 0.0, 1.0);
    edited |= row(ui, "Tail profile", &mut b.tail_exp, 1.0, "", 1.0, 6.0);
    edited |= lrow(ui, "Tail rise", &mut b.tail_rise, lk, lu);
    ui.add_space(4.0);
    if ui
        .button("Edit stations")
        .on_hover_text(
            "Turn the shaping above into a table of cross-sections you can edit one by one",
        )
        .clicked()
    {
        b.stations = Configuration::explicit_stations(b);
        b.canopy = None; // already part of the stations
        edited = true;
    }
    edited
}

/// Planform driver: pick which two of span, area and aspect ratio are the independent ones; the
/// third is derived and shown but not editable. An edit scales every panel's span and chord
/// together (taper, sweep, dihedral and twist stay).
fn planform_driver(
    ui: &mut egui::Ui,
    w: &mut config::WingSpec,
    name: &str,
    lk: f64,
    lu: &str,
) -> bool {
    use config::{PlanformDriver, PlanformVar};
    let mut edited = false;
    let id = egui::Id::new(("builder-planform-driver", name));
    let mut drv: PlanformDriver = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    ui.label(RichText::new("Planform driver").small().weak());
    ui.horizontal(|ui| {
        ui.label("Independent");
        egui::ComboBox::from_id_salt(id)
            .selected_text(drv.label())
            .show_ui(ui, |ui| {
                for d in PlanformDriver::ALL {
                    ui.selectable_value(&mut drv, d, d.label());
                }
            });
    });
    ui.data_mut(|d| d.insert_temp(id, drv));
    let (b, s, ar) = w.planform_numbers();
    let rows = [
        (PlanformVar::Span, "Span", b * lk, lu.to_string()),
        (
            PlanformVar::Area,
            "Area",
            s * lk * lk,
            format!("{lu}\u{b2}"),
        ),
        (PlanformVar::AspectRatio, "Aspect ratio", ar, String::new()),
    ];
    for (var, label, shown, unit) in rows {
        if var == drv.derived() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{label} (derived)")).weak());
                ui.label(format!("{shown:.3} {unit}"));
            });
        } else {
            let mut v = shown;
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(108.0, 18.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| ui.add(egui::Label::new(label).truncate()),
                );
                if controls::num_field(ui, &mut v, &unit, 0.0..=1.0e6).changed() {
                    // Back to metres (area in square metres).
                    let si = match var {
                        PlanformVar::Span => v / lk,
                        PlanformVar::Area => v / (lk * lk),
                        PlanformVar::AspectRatio => v,
                    };
                    edited |= w.set_planform(drv, var, si);
                }
            });
        }
    }
    ui.label(
        RichText::new(
            "An edit scales every panel's span and chord together; taper and sweep stay.",
        )
        .small()
        .weak(),
    );
    edited
}

/// A canopy bump on a fuselage: start, length and rise above the top line.
fn canopy_editor(ui: &mut egui::Ui, b: &mut config::BodySpec, lk: f64, lu: &str) -> bool {
    if b.role != BodyRole::Fuselage {
        return false;
    }
    let mut edited = false;
    let mut on = b.canopy.is_some();
    if ui
        .checkbox(&mut on, "Canopy")
        .on_hover_text("Raises the top line over a length (sin\u{b2} bump); it changes the fuselage's area distribution, volume and wetted area")
        .changed()
    {
        edited = true;
        b.canopy = on.then(|| {
            let l = b.local_stations().last().map_or(b.length, |q| q.x);
            config::CanopySpec {
                start: 0.2 * l,
                length: 0.2 * l,
                height: 0.25 * b.height.max(0.1),
            }
        });
    }
    if let Some(c) = &mut b.canopy {
        edited |= row(ui, "Starts at", &mut c.start, lk, lu, 0.0, 200.0);
        edited |= row(ui, "Length", &mut c.length, lk, lu, 0.01, 200.0);
        edited |= row(ui, "Rise", &mut c.height, lk, lu, -10.0, 10.0);
    }
    edited
}

/// Engine inlet of a nacelle or fuselage: capture, throat and engine-face areas.
fn inlet_editor(ui: &mut egui::Ui, b: &mut config::BodySpec, lk: f64, lu: &str) -> bool {
    let mut edited = false;
    ui.add_space(4.0);
    let mut on = b.inlet.is_some();
    if ui
        .checkbox(&mut on, "Engine inlet")
        .on_hover_text("Capture, throat and engine-face areas, checked against Raymer's 70 to 80 % throat-to-face guide")
        .changed()
    {
        edited = true;
        b.inlet = on.then(|| {
            let a = std::f64::consts::FRAC_PI_4 * b.width * b.height * 0.8;
            config::InletSpec {
                capture_m2: a,
                throat_m2: a * 0.75,
                face_m2: a,
            }
        });
    }
    if let Some(i) = &mut b.inlet {
        let (ak, au) = (lk * lk, format!("{lu}\u{b2}"));
        edited |= row(ui, "Capture area", &mut i.capture_m2, ak, &au, 0.0, 100.0);
        edited |= row(ui, "Throat area", &mut i.throat_m2, ak, &au, 0.0, 100.0);
        edited |= row(ui, "Engine face area", &mut i.face_m2, ak, &au, 0.0, 100.0);
        ui.label(
            RichText::new(format!(
                "Throat / face {:.0} %, capture / throat {:.2}",
                i.throat_to_face() * 100.0,
                i.contraction()
            ))
            .small()
            .weak(),
        );
    }
    edited
}

/// Cross-section shapes by superellipse exponent `n` (|y/a|^n + |z/b|^n = 1).
const SECTION_SHAPES: [(&str, f64); 4] = [
    ("Diamond", 1.0),
    ("Ellipse", 2.0),
    ("Rounded box", 4.0),
    ("Box", 8.0),
];

/// A number field for the exponent plus a menu of named shapes.
fn shape_row(ui: &mut egui::Ui, label: &str, n: &mut f64, id: &str) -> bool {
    let mut edited = row(ui, label, n, 1.0, "", 1.0, 12.0);
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let name = SECTION_SHAPES
            .iter()
            .find(|(_, v)| (*v - *n).abs() < 1e-9)
            .map_or("Custom", |(s, _)| *s);
        egui::ComboBox::from_id_salt(id)
            .selected_text(name)
            .show_ui(ui, |ui| {
                for (s, v) in SECTION_SHAPES {
                    if ui.selectable_label((*n - v).abs() < 1e-9, s).clicked() {
                        *n = v;
                        edited = true;
                    }
                }
            });
    });
    edited
}

/// Table of a body's cross-sections: position from the nose, width, height, centre height and
/// shape exponent, with insert and delete. Positions are kept increasing.
fn stations_editor(ui: &mut egui::Ui, b: &mut config::BodySpec, lk: f64, lu: &str) -> bool {
    let mut edited = false;
    ui.label(
        RichText::new(format!("{} cross-sections", b.stations.len()))
            .small()
            .weak(),
    );
    let n = b.stations.len();
    let mut insert: Option<usize> = None;
    let mut delete: Option<usize> = None;
    egui::Grid::new("builder-stations")
        .num_columns(6)
        .spacing([3.0, 3.0])
        .show(ui, |ui| {
            for h in ["x", "width", "height", "z", "shape", ""] {
                ui.label(RichText::new(h).small().weak());
            }
            ui.end_row();
            for i in 0..n {
                let lo = if i > 0 {
                    b.stations[i - 1].x + 1e-3
                } else {
                    0.0
                };
                let hi = if i + 1 < n {
                    b.stations[i + 1].x - 1e-3
                } else {
                    f64::INFINITY
                };
                let q = &mut b.stations[i];
                let mut drag = |ui: &mut egui::Ui, v: &mut f64, lo: f64, hi: f64| {
                    let mut d = *v * lk;
                    let r = ui.add(
                        egui::DragValue::new(&mut d)
                            .speed(0.02)
                            .range(lo * lk..=hi * lk)
                            .max_decimals(3),
                    );
                    if r.changed() {
                        *v = d / lk;
                        edited = true;
                    }
                };
                if i == 0 {
                    ui.label("0");
                } else {
                    drag(ui, &mut q.x, lo, hi);
                }
                drag(ui, &mut q.width, 0.0, f64::INFINITY);
                drag(ui, &mut q.height, 0.0, f64::INFINITY);
                drag(ui, &mut q.zc, f64::NEG_INFINITY, f64::INFINITY);
                let r = ui.add(
                    egui::DragValue::new(&mut q.n)
                        .speed(0.05)
                        .range(1.0..=12.0)
                        .max_decimals(2),
                );
                edited |= r.changed();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui
                        .small_button("+")
                        .on_hover_text("Insert a station after this one")
                        .clicked()
                    {
                        insert = Some(i);
                    }
                    if n > 2
                        && ui
                            .small_button("−")
                            .on_hover_text("Delete this station")
                            .clicked()
                    {
                        delete = Some(i);
                    }
                });
                ui.end_row();
            }
        });
    ui.label(
        RichText::new(format!(
            "x, width, height and z in {lu}; shape 2 = ellipse, larger = boxier"
        ))
        .small()
        .weak(),
    );
    if let Some(i) = insert {
        let a = b.stations[i].clone();
        let mut q = if let Some(c) = b.stations.get(i + 1) {
            BodySection {
                x: 0.5 * (a.x + c.x),
                width: 0.5 * (a.width + c.width),
                height: 0.5 * (a.height + c.height),
                zc: 0.5 * (a.zc + c.zc),
                n: 0.5 * (a.n + c.n),
            }
        } else {
            a.clone()
        };
        if i + 1 == b.stations.len() {
            let step = if i > 0 {
                a.x - b.stations[i - 1].x
            } else {
                0.1 * b.length
            };
            q.x = a.x + step.max(0.05);
        }
        b.stations.insert(i + 1, q);
        edited = true;
    }
    if let Some(i) = delete {
        b.stations.remove(i);
        edited = true;
    }
    if edited {
        b.length = b.stations.last().map_or(b.length, |q| q.x);
    }
    ui.horizontal(|ui| {
        if ui
            .button("Back to parametric")
            .on_hover_text("Replace the stations by length, section and nose and tail shaping")
            .clicked()
        {
            let l = b.length.max(1e-3);
            b.nose_length = 0.25 * l;
            b.tail_length = 0.3 * l;
            b.nose_end = 0.0;
            b.tail_end = 0.1;
            b.stations.clear();
            edited = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("All shapes");
        let mut n = b.stations.first().map_or(2.0, |q| q.n);
        if shape_row_menu(ui, &mut n) {
            for q in &mut b.stations {
                q.n = n;
            }
            edited = true;
        }
    });
    edited
}

fn shape_row_menu(ui: &mut egui::Ui, n: &mut f64) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt("builder-all-shapes")
        .selected_text("Set all…")
        .show_ui(ui, |ui| {
            for (s, v) in SECTION_SHAPES {
                if ui.selectable_label(false, s).clicked() {
                    *n = v;
                    changed = true;
                }
            }
        });
    changed
}

fn rotor_editor(ui: &mut egui::Ui, r: &mut RotorSpec, lk: f64, lu: &str) -> bool {
    let mut edited = false;
    ui.horizontal(|ui| {
        ui.label("Kind");
        egui::ComboBox::from_id_salt("builder-rotor-kind")
            .selected_text(Spec::Rotor(r.clone()).type_label())
            .show_ui(ui, |ui| {
                for k in [
                    RotorKind::Propeller,
                    RotorKind::Lift,
                    RotorKind::Tilting,
                    RotorKind::Main,
                    RotorKind::Tail,
                ] {
                    let l = Spec::Rotor(RotorSpec {
                        kind: k,
                        ..r.clone()
                    })
                    .type_label();
                    if ui.selectable_value(&mut r.kind, k, l).changed() {
                        edited = true;
                    }
                }
            });
    });
    edited |= pos_row(ui, "Radius", &mut r.radius, lk, lu, 0.02, 30.0);
    let mut nb = r.blades as f64;
    if row(ui, "Blades", &mut nb, 1.0, "", 2.0, 12.0) {
        r.blades = nb.round().max(2.0) as u32;
        edited = true;
    }
    edited |= row(
        ui,
        "Hover axis",
        &mut r.axis_hover_deg,
        1.0,
        "deg",
        -360.0,
        360.0,
    );
    edited |= row(
        ui,
        "Cruise axis",
        &mut r.axis_cruise_deg,
        1.0,
        "deg",
        -360.0,
        360.0,
    );
    ui.label(
        RichText::new("Axis angle in the x-z plane: 90 up, 180 forward (a tractor), 0 aft.")
            .small()
            .weak(),
    );
    edited |= row(ui, "Tilt", &mut r.tilt_deg, 1.0, "deg", 0.0, 90.0);
    edited |= ui
        .checkbox(&mut r.stowed_in_cruise, "Stowed in cruise")
        .changed();
    edited |= ui
        .checkbox(&mut r.symmetric, "Mirrored about the centre line")
        .changed();
    edited |= tilt_pivot_editor(ui, r, lk, lu);
    edited
}

/// Tilt pivot of a tilting rotor: pivot offset from the hub, tilt axis and the corridor range.
fn tilt_pivot_editor(ui: &mut egui::Ui, r: &mut RotorSpec, lk: f64, lu: &str) -> bool {
    let mut edited = false;
    let mut on = r.pivot_offset.is_some() || r.tilt_axis.is_some() || r.tilt_range_deg.is_some();
    if ui
        .checkbox(&mut on, "Tilt pivot and corridor")
        .on_hover_text("Pivot offset from the hub, tilt axis and range: keeps the conversion-corridor markers and checks.")
        .changed()
    {
        edited = true;
        if on {
            r.pivot_offset = Some([0.0; 3]);
            r.tilt_axis = Some([0.0, 1.0, 0.0]);
            r.tilt_range_deg = Some([0.0, 90.0]);
        } else {
            r.pivot_offset = None;
            r.tilt_axis = None;
            r.tilt_range_deg = None;
        }
    }
    if !on {
        return edited;
    }
    let mut piv = r.pivot_offset.unwrap_or([0.0; 3]);
    for (i, n) in ["Pivot x", "Pivot y", "Pivot z"].iter().enumerate() {
        if row(ui, n, &mut piv[i], lk, lu, -50.0, 50.0) {
            edited = true;
        }
    }
    r.pivot_offset = Some(piv);
    let mut ax = r.tilt_axis.unwrap_or([0.0, 1.0, 0.0]);
    for (i, n) in ["Axis x", "Axis y", "Axis z"].iter().enumerate() {
        if row(ui, n, &mut ax[i], 1.0, "", -1.0, 1.0) {
            edited = true;
        }
    }
    if ax.iter().all(|v| v.abs() < 1e-9) {
        ax = [0.0, 1.0, 0.0];
    }
    r.tilt_axis = Some(ax);
    let mut rg = r.tilt_range_deg.unwrap_or([0.0, 90.0]);
    edited |= row(ui, "Tilt from", &mut rg[0], 1.0, "deg", -180.0, 180.0);
    edited |= row(ui, "Tilt to", &mut rg[1], 1.0, "deg", -180.0, 180.0);
    r.tilt_range_deg = Some(rg);
    edited
}

// ---------------------------------------------------------------------------------------------
// Analysis from the built geometry
// ---------------------------------------------------------------------------------------------

/// Label and value rows in a two-column grid, so long labels never wrap letter by letter.
fn kv_grid(ui: &mut egui::Ui, id: &str, rows: &[(&str, String, Option<egui::Color32>)]) {
    let p = theme::pal(ui.ctx());
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (l, v, col) in rows.iter().filter(|r| !r.0.is_empty()) {
                ui.label(RichText::new(*l).small().color(p.dim));
                ui.label(RichText::new(v).strong().color(col.unwrap_or(p.text)));
                ui.end_row();
            }
        });
}

fn analysis(st: &mut State, ui: &mut egui::Ui, ctx: &Ctx, out: &mut Output) -> bool {
    let u = ctx.units;
    let mut changed = false;
    let Some(b) = &st.built else { return false };
    let (lk, lu) = u.show(Dim::Length, 1.0);
    let (ak, au) = u.show(Dim::Area, 1.0);
    let p = theme::pal(ui.ctx());
    theme::card(ui, "Analysis of the built geometry", |ui| {
        let s = &b.sum;
        let mut rows: Vec<(&str, String, Option<egui::Color32>)> = vec![
            ("Length", format!("{:.2} {lu}", s.extents.0 * lk), None),
            ("Span", format!("{:.2} {lu}", s.extents.1 * lk), None),
            ("Height", format!("{:.2} {lu}", s.extents.2 * lk), None),
            (
                "Wetted area",
                format!("{:.1} {au}", s.total_wetted * ak),
                None,
            ),
        ];
        if s.s_ref > 0.0 {
            rows.push(("Wing area", format!("{:.2} {au}", s.s_ref * ak), None));
            rows.push(("Aspect ratio", format!("{:.2}", s.aspect_ratio), None));
            rows.push(("MAC", format!("{:.2} {lu}", s.mac_ref * lk), None));
        }
        if let Some(t) = s.tail {
            if t.horizontal > 0.0 {
                rows.push(("Horiz. tail volume", format!("{:.3}", t.horizontal), None));
            }
            if t.vertical > 0.0 {
                rows.push(("Vert. tail volume", format!("{:.3}", t.vertical), None));
            }
            if t.canard > 0.0 {
                rows.push(("Canard volume", format!("{:.3}", t.canard), None));
            }
        }
        if let Some((x_np, sm)) = b.np {
            let mac_le = s.x_ac_ref - 0.25 * s.mac_ref;
            let np_frac = (x_np - mac_le) / s.mac_ref.max(1e-9);
            let col = if sm < 0.0 {
                p.bad
            } else if sm < 0.05 {
                p.warn
            } else {
                p.good
            };
            rows.push((
                "Neutral point",
                format!("{:.0} % MAC", np_frac * 100.0),
                None,
            ));
            rows.push((
                "Static margin",
                format!("{:.1} % MAC", sm * 100.0),
                Some(col),
            ));
        }
        if let Some(cd0) = b.cd0 {
            rows.push(("Parasite drag CD0", format!("{cd0:.4}"), None));
        }
        if let Some(d) = b.derivs {
            if let Some(v) = d.cl0 {
                rows.push(("CL at alpha 0", format!("{v:.3}"), None));
            }
            if let Some(v) = d.cm0 {
                rows.push(("Cm at alpha 0", format!("{v:.3}"), None));
            }
            rows.push(("CL alpha", format!("{:.2} /rad", d.cl_alpha), None));
            rows.push(("Cm alpha", format!("{:.2} /rad", d.cm_alpha), None));
            if let Some(v) = d.cn_beta {
                rows.push(("Cn beta", format!("{v:.3} /rad"), None));
            }
            if let Some(v) = d.cl_beta {
                rows.push(("Cl beta", format!("{v:.3} /rad"), None));
            }
        }
        kv_grid(ui, "builder-kv", &rows);
        ui.add_space(6.0);
        if b.np.is_some() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Reference CG").small().color(p.dim));
                let mut f = st.cg_frac * 100.0;
                let r = controls::num_field(ui, &mut f, "% MAC", 0.0..=100.0);
                if r.changed() {
                    st.cg_frac = f / 100.0;
                    changed = true;
                }
                help::tip(ui, "builder.stability");
            });
        } else if s.s_ref > 0.0 {
            ui.label(
                RichText::new(
                    "Neutral point unavailable (the vortex-lattice solver rejected the geometry).",
                )
                .weak(),
            );
        }
        if b.cd0.is_some() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Drag at").small().color(p.dim));
                let r1 = controls::num_field(ui, &mut st.mach, "M", 0.0..=3.0);
                let mut h = st.alt_m * lk;
                let r2 = controls::num_field(ui, &mut h, lu, 0.0..=25000.0 * lk);
                if r2.changed() {
                    st.alt_m = h / lk;
                }
                if r1.changed() || r2.changed() {
                    changed = true;
                }
                help::tip(ui, "builder.drag");
            });
        }
    });
    // Mass items and the CG they give.
    ui.add_space(8.0);
    changed |= masses_card(st, ui, ctx);
    controls_card(st, ui);
    let Some(b) = &st.built else { return changed };
    // Sweep states of a variable-sweep wing, and the schedule in the sizing.
    if b.sweep_rows.len() > 1 {
        ui.add_space(8.0);
        theme::card(ui, "Sweep states", |ui| {
            ui.label(
                RichText::new(format!(
                    "Neutral point and margin are about the fixed CG of the {} state. Drag is at each state's own Mach.",
                    st.cfg
                        .as_ref()
                        .and_then(|c| c.sweep_state_name(c.sweep_state))
                        .unwrap_or_default()
                ))
                .small()
                .weak(),
            );
            let n = b.sweep_rows.len();
            egui::Grid::new("builder-sweep-table")
                .num_columns(n + 1)
                .spacing([12.0, 3.0])
                .show(ui, |ui| {
                    ui.label("");
                    for r in &b.sweep_rows {
                        ui.label(RichText::new(&r.name).small().color(p.dim));
                    }
                    ui.end_row();
                    let line =
                        |ui: &mut egui::Ui,
                         label: String,
                         f: &dyn Fn(&config::SweepRow) -> String| {
                            ui.label(RichText::new(label).small().color(p.dim));
                            for r in &b.sweep_rows {
                                ui.label(f(r));
                            }
                            ui.end_row();
                        };
                    line(ui, "Sweep".into(), &|r| {
                        r.sweep_deg.map_or("-".into(), |v| format!("{v:.0}°"))
                    });
                    line(ui, format!("Span {lu}"), &|r| format!("{:.2}", r.span * lk));
                    line(ui, "Aspect ratio".into(), &|r| {
                        format!("{:.2}", r.aspect_ratio)
                    });
                    line(ui, "Mach".into(), &|r| format!("{:.2}", r.mach));
                    line(ui, format!("Neutral pt {lu}"), &|r| {
                        r.x_np.map_or("-".into(), |v| format!("{:.2}", v * lk))
                    });
                    line(ui, "Static margin".into(), &|r| {
                        r.static_margin
                            .map_or("-".into(), |v| format!("{:.1} %", v * 100.0))
                    });
                    line(ui, "CD0".into(), &|r| {
                        r.cd0.map_or("-".into(), |v| format!("{v:.4}"))
                    });
                    line(ui, "K1".into(), &|r| {
                        r.k1.map_or("-".into(), |v| format!("{v:.3}"))
                    });
                });
        });
        if let (Some(cfg), Some(sol)) = (&st.cfg, ctx.solution) {
            if let Some(d) = &sol.design {
                let reference = cfg.sweep_state.min(b.sweep_rows.len() - 1);
                let plan = schedule_cdr(&b.sweep_rows, reference, &ctx.project.constraints, d.ws);
                ui.add_space(8.0);
                theme::card(ui, "Sweep schedule in the sizing", |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Each constraint flies the state whose Mach is nearest (take-off and landing use the most forward state). The {} state's buildup is the sizing's CD0 and K1; the other states add their difference as extra drag on their constraints.",
                            b.sweep_rows[reference].name
                        ))
                        .small(),
                    );
                    egui::Grid::new("builder-sweep-plan")
                        .num_columns(3)
                        .spacing([10.0, 3.0])
                        .show(ui, |ui| {
                            for h in ["Constraint", "State", "Extra drag"] {
                                ui.label(RichText::new(h).small().color(p.dim));
                            }
                            ui.end_row();
                            for (name, cdr, j) in &plan {
                                ui.label(name);
                                ui.label(&b.sweep_rows[*j].name);
                                ui.label(format!("{cdr:+.4}"));
                                ui.end_row();
                            }
                        });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if controls::button(ui, "Use the schedule in the sizing", Kind::Primary)
                            .on_hover_text("Writes [aero_buildup] from the active state and adds the other states' drag to their constraints; the design re-solves")
                            .clicked()
                        {
                            if let (Some(spec), Some(cfg)) = (&b.spec, st.cfg.as_mut()) {
                                let old = std::mem::take(&mut cfg.sweep_cdr);
                                let mut deltas: Vec<(String, f64)> = vec![];
                                for (n, cdr, _) in &plan {
                                    let prev = old.get(n).copied().unwrap_or(0.0);
                                    if (cdr - prev).abs() > 1e-12 {
                                        deltas.push((n.clone(), cdr - prev));
                                    }
                                    cfg.sweep_cdr.insert(n.clone(), *cdr);
                                }
                                for (n, prev) in &old {
                                    if !plan.iter().any(|p| &p.0 == n) {
                                        deltas.push((n.clone(), -prev));
                                    }
                                }
                                out.aero_buildup = Some(Some(spec.clone()));
                                out.constraint_cdr = Some(deltas);
                                changed = true;
                            }
                        }
                        help::tip(ui, "builder.sweep");
                    });
                });
            }
        }
    }
    // Hand the built drag to the sizing.
    if let Some(spec) = &b.spec {
        ui.add_space(8.0);
        theme::card(ui, "Drag in the sizing", |ui| {
            let used = ctx.project.aero_buildup.as_ref();
            let same = used.is_some_and(|u| {
                let (a, b) = (u.polar(), spec.polar());
                (a.cd0 - b.cd0).abs() < 1e-9 && (a.k1 - b.k1).abs() < 1e-9
            });
            let text = match (used, same) {
                (Some(_), true) => "The sizing uses this drag buildup.",
                (Some(_), false) => "The sizing uses a different drag buildup (from an earlier build or typed by hand).",
                (None, _) => "The sizing uses the CD0 and K1 typed in the Editor.",
            };
            ui.label(RichText::new(text).small());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if !same
                    && controls::button(ui, "Use in the sizing", Kind::Primary)
                        .on_hover_text("Writes [aero_buildup] from this geometry: CD0 and K1 replace the typed values and the design re-solves")
                        .clicked()
                {
                    out.aero_buildup = Some(Some(spec.clone()));
                }
                if used.is_some()
                    && controls::button(ui, "Stop using it", Kind::Secondary).clicked()
                {
                    out.aero_buildup = Some(None);
                    if let Some(cfg) = st.cfg.as_mut() {
                        if !cfg.sweep_cdr.is_empty() {
                            out.constraint_cdr = Some(
                                std::mem::take(&mut cfg.sweep_cdr)
                                    .into_iter()
                                    .map(|(n, v)| (n, -v))
                                    .collect(),
                            );
                            changed = true;
                        }
                    }
                }
                help::tip(ui, "builder.sizing");
            });
        });
    }
    // Per-component table.
    ui.add_space(8.0);
    let cd0_of = |name: &str| b.cd0_parts.iter().find(|c| c.0 == name).map(|c| c.1);
    theme::card(ui, "Components", |ui| {
        egui::Grid::new("builder-table")
            .num_columns(5)
            .spacing([10.0, 3.0])
            .show(ui, |ui| {
                for h in ["Part", "Planform", "Wetted", "Volume", "CD0"] {
                    ui.label(RichText::new(h).small().color(p.dim));
                }
                ui.end_row();
                for c in &b.sum.components {
                    ui.label(&c.name);
                    ui.label(if c.planform_m2 > 0.0 {
                        format!("{:.2}", c.planform_m2 * ak)
                    } else {
                        "-".into()
                    });
                    ui.label(format!("{:.2}", c.wetted_m2 * ak));
                    ui.label(format!("{:.2}", u.show(Dim::Volume, c.volume_m3).0));
                    ui.label(cd0_of(&c.name).map_or("-".into(), |v| format!("{v:.5}")));
                    ui.end_row();
                }
            });
        ui.label(
            RichText::new(format!(
                "Areas in {au}, volumes in {}.",
                u.show(Dim::Volume, 1.0).1
            ))
            .small()
            .weak(),
        );
    });
    if let Some(cfg) = st.cfg.as_mut() {
        ui.add_space(8.0);
        changed |= drag_inputs_card(ui, cfg, b.spec.as_ref(), ak, au, p.dim);
    }
    if !b.issues.is_empty() || !b.sum.notes.is_empty() {
        ui.add_space(8.0);
        theme::card(ui, "Checks", |ui| {
            for i in &b.issues {
                let col = if i.error { p.bad } else { p.warn };
                let who = if i.component.is_empty() {
                    String::new()
                } else {
                    format!("{}: ", i.component)
                };
                ui.label(RichText::new(format!("{who}{}", i.text)).color(col));
            }
            for n in &b.sum.notes {
                ui.label(RichText::new(n).weak());
            }
        });
    }
    changed
}

/// What the geometry cannot say about drag: leakage, extra drag area (gear, stores, excrescences),
/// skin roughness, and Q and laminar fraction per part. Empty fields keep the computed values.
fn drag_inputs_card(
    ui: &mut egui::Ui,
    cfg: &mut Configuration,
    spec: Option<&acd_core::aero_buildup::AeroBuildupSpec>,
    ak: f64,
    au: &str,
    dim: egui::Color32,
) -> bool {
    let mut changed = false;
    theme::card(ui, "Drag inputs", |ui| {
        let d = &mut cfg.drag;
        let mut leak = d.leakage_fraction.unwrap_or(0.03) * 100.0;
        if row(ui, "Leakage", &mut leak, 1.0, "%", 0.0, 20.0) {
            d.leakage_fraction = Some(leak / 100.0);
            changed = true;
        }
        changed |= row(
            ui,
            "Extra drag area",
            &mut d.extra_d_over_q,
            ak,
            au,
            0.0,
            100.0,
        );
        let mut k = d.roughness_m.unwrap_or(0.0) * 1e6;
        if row(ui, "Skin roughness", &mut k, 1.0, "um", 0.0, 500.0) {
            d.roughness_m = (k > 0.0).then_some(k * 1e-6);
            changed = true;
        }
        ui.label(
            RichText::new(
                "Extra drag area D/q is for landing gear, stores and excrescences, which have no geometry here. Roughness 0 = smooth.",
            )
            .small()
            .weak(),
        );
        if let Some(spec) = spec {
            ui.add_space(4.0);
            egui::Grid::new("builder-drag-parts")
                .num_columns(3)
                .spacing([10.0, 3.0])
                .show(ui, |ui| {
                    for h in ["Part", "Q", "Laminar %"] {
                        ui.label(RichText::new(h).small().color(dim));
                    }
                    ui.end_row();
                    let names: Vec<(String, f64)> = spec
                        .buildup
                        .components
                        .iter()
                        .map(|c| (c.name.clone(), c.q))
                        .collect();
                    for (name, q_now) in names {
                        ui.label(&name);
                        let mut q = q_now;
                        if controls::num_field(ui, &mut q, "", 0.5..=3.0).changed() {
                            d.part_mut(&name).q = Some(q);
                            changed = true;
                        }
                        let mut lam = d.part(&name).and_then(|p| p.laminar).unwrap_or(0.0) * 100.0;
                        if controls::num_field(ui, &mut lam, "", 0.0..=100.0).changed() {
                            d.part_mut(&name).laminar = Some(lam / 100.0);
                            changed = true;
                        }
                        ui.end_row();
                    }
                });
            d.tidy();
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(c: &Configuration) -> String {
        toml::to_string_pretty(&c.to_value().unwrap()).unwrap()
    }

    #[test]
    fn three_edits_then_three_undos_restore_the_same_bytes() {
        let mut cfg = config::starter();
        cfg.assign_ids(0);
        let start = bytes(&cfg);
        let mut h = History {
            last: Some(cfg.clone()),
            ..History::default()
        };
        // Rename, reorder, move: each more than the merge time after the one before.
        cfg.components[0].name = "Hull".into();
        h.record(&cfg, 10.0);
        cfg.components.swap(0, 1);
        h.record(&cfg, 20.0);
        cfg.components[0].origin[0] += 0.5;
        h.record(&cfg, 30.0);
        let edited = bytes(&cfg);
        for _ in 0..3 {
            cfg = h.step(HistReq::Undo, cfg).0;
        }
        assert_eq!(bytes(&cfg), start);
        assert!(!h.step(HistReq::Undo, cfg.clone()).1);
        for _ in 0..3 {
            cfg = h.step(HistReq::Redo, cfg).0;
        }
        assert_eq!(bytes(&cfg), edited);
    }

    #[test]
    fn rebuild_computes_the_analysis() {
        let mut st = State {
            cfg: Some(config::starter()),
            ..Default::default()
        };
        st.rebuild();
        let b = st.built.as_ref().unwrap();
        assert!(b.sum.s_ref > 10.0);
        assert!(b.np.is_some());
        assert!(b.cd0.unwrap() > 0.005);
        assert!(!b.cd0_parts.is_empty());
        let r = st.rev;
        st.rebuild();
        assert_eq!(st.rev, r + 1);
    }

    #[test]
    fn editing_a_component_changes_the_drag() {
        let mut st = State {
            cfg: Some(config::starter()),
            ..Default::default()
        };
        st.rebuild();
        let a = st.built.as_ref().unwrap().cd0.unwrap();
        if let Some(Spec::Body(bd)) = st.cfg.as_mut().map(|c| &mut c.components[0].spec) {
            bd.length *= 1.5;
        }
        st.rebuild();
        assert!(st.built.as_ref().unwrap().cd0.unwrap() > a);
    }

    #[test]
    fn derivatives_have_the_right_signs() {
        let mut st = State {
            cfg: Some(config::starter()),
            ..Default::default()
        };
        st.rebuild();
        let d = st.built.as_ref().unwrap().derivs.expect("derivatives");
        assert!(d.cl_alpha > 3.0 && d.cl_alpha < 7.0, "{}", d.cl_alpha);
        assert!(d.cm_alpha < 0.0, "stable in pitch: {}", d.cm_alpha);
        assert!(d.cn_beta.unwrap() > 0.0, "weathercock: {:?}", d.cn_beta);
    }

    #[test]
    fn built_drag_changes_the_sizing() {
        let text = include_str!("../../../examples/class_light.toml");
        let mut p = acd_core::Project::from_toml(text).unwrap();
        let base = acd_core::solve(&p);
        let mut st = State {
            cfg: Some(config::starter()),
            ..Default::default()
        };
        st.rebuild();
        p.aero_buildup = st.built.as_ref().unwrap().spec.clone();
        assert!(p.aero_buildup.is_some());
        // The project file still loads and the sizing now reads CD0 and K1 from the buildup.
        let again = acd_core::Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        let sized = acd_core::solve(&again);
        let (a, b) = (
            base.design.as_ref().unwrap().sized.w0,
            sized.design.as_ref().unwrap().sized.w0,
        );
        assert!((a - b).abs() > 1e-6 * a, "weights equal: {a} {b}");
    }

    #[test]
    fn the_sweep_schedule_adds_drag_to_the_constraints_of_other_states() {
        let text = include_str!("../../../examples/fighter.toml");
        let p = acd_core::Project::from_toml(text).unwrap();
        let sol = acd_core::solve(&p);
        let ws = sol.design.as_ref().unwrap().ws;
        let mut st = State {
            cfg: Some(config::swing_starter()),
            ..Default::default()
        };
        st.rebuild();
        let rows = &st.built.as_ref().unwrap().sweep_rows;
        assert_eq!(rows.len(), 3);
        // Reference = the cruise state (index 1): its own constraints get nothing extra.
        let plan = schedule_cdr(rows, 1, &p.constraints, ws);
        assert!(!plan.is_empty());
        for (name, cdr, j) in &plan {
            if *j == 1 {
                assert!(cdr.abs() < 1e-12, "{name}");
            }
            assert!(cdr.is_finite());
        }
        // Constraints with no flight Mach (take-off, landing) use the most forward state.
        let fwd = rows
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.sweep_deg.partial_cmp(&b.1.sweep_deg).unwrap())
            .unwrap()
            .0;
        for c in p.constraints.iter().filter(|c| c.enabled) {
            if c.flight_condition().is_none() {
                assert_eq!(state_of(c, rows), fwd, "{}", c.name);
            }
        }
        // A state with a different Mach gets a different state than cruise somewhere.
        assert!(plan.iter().any(|(_, _, j)| *j != 1));
    }
}
