//! Design studies tab: the four report-only studies that have no sizing effect, shown together.
//! `[carrier]` (catapult launch, arrested landing, deck and field roll), `[ir_signature]`
//! (band intensity and detection range), `[concepts]` (morphological matrix, Pugh and AHP
//! ranking) and `[qfd]` (house of quality).
//!
//! The reports are computed by the solver and read from the [`Solution`]; this tab only formats
//! them, so there is nothing to cache and no worker thread. Its edits are the one-click
//! starter tables of the empty state, removing a section and the collapsible Inputs area of the
//! carrier, IR, concepts and QFD cards (see `tab_studies_edit`, `tab_studies_edit_concepts` and
//! `tab_studies_edit_qfd`).
//!
//! Every starter table is parsed from the matching `examples/*.toml`, so the inputs are exactly
//! the documented example values (many of them PLACEHOLDERs, which the cards say so).

use crate::{controls, theme, Ctx};
use acd_core::carrier::{CarrierInputs, CarrierReport};
use acd_core::concepts::{ConceptsInputs, ConceptsReport};
use acd_core::ir_signature::{IrSignatureInputs, IrSignatureReport};
use acd_core::qfd::{QfdInputs, QfdReport};
use acd_core::stability::{Check, Status};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, RichText};
use egui_plot::{Bar, BarChart, Legend};

/// The four studies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Study {
    Carrier,
    IrSignature,
    Concepts,
    Qfd,
}

/// What the tab asks the app to change in the project.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    AddCarrier(Box<CarrierInputs>),
    AddIrSignature(Box<IrSignatureInputs>),
    AddConcepts(Box<ConceptsInputs>),
    AddQfd(Box<QfdInputs>),
    /// The Inputs area of the carrier card changed a value.
    EditCarrier(Box<CarrierInputs>),
    /// The Inputs area of the IR card changed a value (also adding or removing a band).
    EditIrSignature(Box<IrSignatureInputs>),
    /// The Inputs area of the concepts card changed something.
    EditConcepts(Box<ConceptsInputs>),
    /// The Inputs area of the QFD card changed something.
    EditQfd(Box<QfdInputs>),
    Remove(Study),
    Undo,
    Redo,
}

/// The four study tables, snapshotted for undo. Only these change, so undoing never touches
/// anything else the user edited on another tab.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    carrier: Option<CarrierInputs>,
    ir_signature: Option<IrSignatureInputs>,
    concepts: Option<ConceptsInputs>,
    qfd: Option<QfdInputs>,
}

impl Snapshot {
    pub fn of(p: &Project) -> Self {
        Snapshot {
            carrier: p.carrier.clone(),
            ir_signature: p.ir_signature.clone(),
            concepts: p.concepts.clone(),
            qfd: p.qfd.clone(),
        }
    }
    fn restore(self, p: &mut Project) {
        p.carrier = self.carrier;
        p.ir_signature = self.ir_signature;
        p.concepts = self.concepts;
        p.qfd = self.qfd;
    }
}

/// Bounded undo and redo of edits made on this tab.
#[derive(Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: f64,
}

const HISTORY_CAP: usize = 100;
/// Edits closer together than this (or made while dragging) form one undo step.
const COALESCE_S: f64 = 0.6;

impl History {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// Apply `action` to the project, recording the state before it for undo. `now` is the UI
    /// time in seconds and `dragging` is true while a pointer button is down.
    pub fn apply(
        &mut self,
        project: &mut Project,
        action: Action,
        now: f64,
        dragging: bool,
    ) -> String {
        match action {
            Action::Undo => match self.undo.pop() {
                Some(prev) => {
                    self.redo.push(Snapshot::of(project));
                    prev.restore(project);
                    self.last_edit = f64::NEG_INFINITY;
                    "Undid the last design-study edit.".into()
                }
                None => "Nothing to undo here.".into(),
            },
            Action::Redo => match self.redo.pop() {
                Some(next) => {
                    self.undo.push(Snapshot::of(project));
                    next.restore(project);
                    self.last_edit = f64::NEG_INFINITY;
                    "Redid the design-study edit.".into()
                }
                None => "Nothing to redo here.".into(),
            },
            other => {
                let is_edit = matches!(
                    other,
                    Action::EditCarrier(_)
                        | Action::EditIrSignature(_)
                        | Action::EditConcepts(_)
                        | Action::EditQfd(_)
                );
                let coalesce = is_edit
                    && (now - self.last_edit < COALESCE_S || dragging)
                    && !self.undo.is_empty();
                if !coalesce {
                    self.undo.push(Snapshot::of(project));
                    if self.undo.len() > HISTORY_CAP {
                        self.undo.remove(0);
                    }
                }
                self.redo.clear();
                self.last_edit = now;
                apply(project, other)
            }
        }
    }
}

fn example(text: &str) -> Project {
    Project::from_toml(text).expect("bundled example is valid")
}

/// Starter `[carrier]` table: the values of `examples/carrier_trainer.toml`.
pub fn starter_carrier() -> CarrierInputs {
    example(include_str!("../../../examples/carrier_trainer.toml"))
        .carrier
        .expect("example has [carrier]")
}

/// Starter `[ir_signature]` table: `examples/ir_signature_fighter.toml`.
pub fn starter_ir() -> IrSignatureInputs {
    example(include_str!("../../../examples/ir_signature_fighter.toml"))
        .ir_signature
        .expect("example has [ir_signature]")
}

/// Starter `[concepts]` table: `examples/concepts_light.toml`.
pub fn starter_concepts() -> ConceptsInputs {
    example(include_str!("../../../examples/concepts_light.toml"))
        .concepts
        .expect("example has [concepts]")
}

/// Starter `[qfd]` table: `examples/qfd_light.toml`.
pub fn starter_qfd() -> QfdInputs {
    example(include_str!("../../../examples/qfd_light.toml"))
        .qfd
        .expect("example has [qfd]")
}

/// Apply an [`Action`] to the project; returns the status line.
pub fn apply(project: &mut Project, action: Action) -> String {
    const KEEP: &str = "save the project to keep it";
    match action {
        Action::AddCarrier(s) => {
            project.carrier = Some(*s);
            format!("Added a starter [carrier] table ({KEEP}).")
        }
        Action::AddIrSignature(s) => {
            project.ir_signature = Some(*s);
            format!("Added a starter [ir_signature] table ({KEEP}).")
        }
        Action::AddConcepts(s) => {
            project.concepts = Some(*s);
            format!("Added a starter [concepts] table ({KEEP}).")
        }
        Action::AddQfd(s) => {
            project.qfd = Some(*s);
            format!("Added a starter [qfd] table ({KEEP}).")
        }
        Action::EditCarrier(s) => {
            project.carrier = Some(*s);
            format!("Edited the [carrier] inputs ({KEEP}).")
        }
        Action::EditIrSignature(s) => {
            project.ir_signature = Some(*s);
            format!("Edited the [ir_signature] inputs ({KEEP}).")
        }
        Action::EditConcepts(s) => {
            project.concepts = Some(*s);
            format!("Edited the [concepts] inputs ({KEEP}).")
        }
        Action::EditQfd(s) => {
            project.qfd = Some(*s);
            format!("Edited the [qfd] inputs ({KEEP}).")
        }
        Action::Undo | Action::Redo => String::new(),
        Action::Remove(which) => {
            let name = match which {
                Study::Carrier => {
                    project.carrier = None;
                    "[carrier]"
                }
                Study::IrSignature => {
                    project.ir_signature = None;
                    "[ir_signature]"
                }
                Study::Concepts => {
                    project.concepts = None;
                    "[concepts]"
                }
                Study::Qfd => {
                    project.qfd = None;
                    "[qfd]"
                }
            };
            format!("Removed the {name} table ({KEEP}).")
        }
    }
}

/// Limit text of a check: ">= lo", "<= hi", "lo to hi" or empty.
pub fn limit_text(lo: Option<f64>, hi: Option<f64>) -> String {
    match (lo, hi) {
        (Some(l), Some(h)) => format!("{l:.2} to {h:.2}"),
        (Some(l), None) => format!(">= {l:.2}"),
        (None, Some(h)) => format!("<= {h:.2}"),
        (None, None) => String::new(),
    }
}

/// Bar length as a fraction of the largest value, 0 to 1 (0 when nothing is positive).
pub fn fraction(v: f64, max: f64) -> f32 {
    if max > 0.0 && v.is_finite() {
        (v / max).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// The solver notes that say why a present table produced no report.
pub fn failure_notes<'a>(notes: &'a [String], prefix: &str) -> Vec<&'a str> {
    notes
        .iter()
        .filter(|n| n.starts_with(prefix))
        .map(String::as_str)
        .collect()
}

fn units_text(units: UnitSystem, dim: Dim, si: f64) -> String {
    let (v, u) = units.show(dim, si);
    format!("{v:.1} {u}")
}

fn opt_len(units: UnitSystem, v: Option<f64>) -> String {
    v.map_or("n/a".into(), |x| units_text(units, Dim::Length, x))
}

/// A study card. The body scrolls sideways when a result table is wider than the window (an iPad
/// split view or slide-over), instead of running out of the card.
fn card(ui: &mut egui::Ui, title: &str, f: impl FnOnce(&mut egui::Ui)) {
    theme::card(ui, title, |ui| {
        egui::ScrollArea::horizontal()
            .id_salt(("studies_card", title))
            .auto_shrink([false, true])
            .show(ui, f);
    });
}

fn help_line(ui: &mut egui::Ui, text: &str, topic: &str) {
    theme::caption(ui, text, topic);
}

fn caveats(ui: &mut egui::Ui, notes: &[String]) {
    for n in notes {
        ui.add(egui::Label::new(RichText::new(n).small().weak()).wrap());
    }
}

fn absent(ui: &mut egui::Ui, text: &str, button: &str, starter: &str) -> bool {
    ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
    ui.add_space(6.0);
    let clicked = controls::button(ui, button, controls::Kind::Primary).clicked();
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(starter).small().weak()).wrap());
    clicked
}

fn remove_button(ui: &mut egui::Ui, which: Study, action: &mut Option<Action>) {
    ui.add_space(4.0);
    if controls::button(ui, "Remove section", controls::Kind::Danger)
        .on_hover_text("Deletes this table from the open project (save to keep the change).")
        .clicked()
    {
        *action = Some(Action::Remove(which));
    }
}

fn missing_report(ui: &mut egui::Ui, c: &Ctx, prefix: &str, what: &str) {
    let p = theme::pal(ui.ctx());
    let why = c
        .solution
        .map_or_else(Vec::new, |s| failure_notes(&s.notes, prefix));
    if why.is_empty() {
        ui.label(
            RichText::new(format!(
                "{what} has no report yet; wait for the solve to finish."
            ))
            .color(p.dim),
        );
    }
    for w in why {
        ui.add(egui::Label::new(RichText::new(w).color(p.bad)).wrap());
    }
}

fn table(ui: &mut egui::Ui, id: &str, rows: &[(String, String)]) {
    egui::Grid::new(id)
        .num_columns(2)
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for (k, v) in rows {
                ui.label(RichText::new(k).weak());
                ui.label(v);
                ui.end_row();
            }
        });
}

/// Whether the project has the study's table.
pub fn present(p: &Project, s: Study) -> bool {
    match s {
        Study::Carrier => p.carrier.is_some(),
        Study::IrSignature => p.ir_signature.is_some(),
        Study::Concepts => p.concepts.is_some(),
        Study::Qfd => p.qfd.is_some(),
    }
}

/// Show the tab. Returns a project change the app should apply.
pub fn show(ui: &mut egui::Ui, c: &Ctx, hist: &History) -> Option<Action> {
    let mut action = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        help_line(
            ui,
            "Report-only design studies. None of them changes the sizing; each reads the sized design point (carrier, IR) or only its own table (concepts, QFD).",
            "studies.overview",
        );
        ui.horizontal(|ui| {
            if ui.add_enabled(hist.can_undo(), egui::Button::new("Undo")).on_hover_text("Undo the last edit made on this tab (Ctrl+Z)").clicked() {
                action = Some(Action::Undo);
            }
            if ui.add_enabled(hist.can_redo(), egui::Button::new("Redo")).on_hover_text("Redo (Ctrl+Y)").clicked() {
                action = Some(Action::Redo);
            }
        });
        ui.add_space(4.0);
        // Studies that have a table come first; the empty-state cards follow.
        let mut order = [Study::Carrier, Study::IrSignature, Study::Concepts, Study::Qfd];
        order.sort_by_key(|s| !present(c.project, *s));
        for (i, study) in order.into_iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
            }
            match study {
                Study::Carrier => carrier_card(ui, c, &mut action),
                Study::IrSignature => ir_card(ui, c, &mut action),
                Study::Concepts => concepts_card(ui, c, &mut action),
                Study::Qfd => qfd_card(ui, c, &mut action),
            }
        }
    });
    action
}

// ---- Carrier ----------------------------------------------------------------------------

fn carrier_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    card(ui, "Carrier and austere-field operations", |ui| {
        if c.project.carrier.is_none() {
            if absent(
                ui,
                "Catapult launch speed and wind over deck, arrested landing (approach, sink rate, stroke) and takeoff ground roll over a deck or an unprepared surface.",
                "Load example carrier values",
                "Example values: the trainer values of examples/carrier_trainer.toml (catapult end speed 110 kt, ship 25 kt, 10 kt headwind). Most are typical example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddCarrier(Box::new(starter_carrier())));
            }
            return;
        }
        if let Some(inp) = &c.project.carrier {
            if let Some(a) = crate::tab_studies_edit::carrier_inputs(ui, c.units, inp) {
                *action = Some(a);
            }
            ui.add_space(4.0);
        }
        match c.solution.and_then(|s| s.carrier.as_ref()) {
            Some(r) => carrier_body(ui, c.units, r),
            None => missing_report(ui, c, "Carrier operations", "[carrier]"),
        }
        remove_button(ui, Study::Carrier, action);
    });
}

/// Launch, landing and ground-roll rows of a carrier report, in the user's unit system.
pub fn carrier_rows(r: &CarrierReport, u: UnitSystem) -> [Vec<(String, String)>; 3] {
    let s = |v: f64| units_text(u, Dim::Speed, v);
    let mut launch = vec![
        ("Takeoff mass".into(), units_text(u, Dim::Mass, r.weight_kg)),
        ("Wind over deck".into(), s(r.wind_over_deck_ms)),
        ("Takeoff stall speed".into(), s(r.takeoff_stall_ms)),
        ("Required launch speed".into(), s(r.required_launch_ms)),
        ("Liftoff speed".into(), s(r.liftoff_ms)),
    ];
    if let Some(a) = r.launch_airspeed_ms {
        launch.push((
            "Catapult launch airspeed".into(),
            format!(
                "{} (margin {:.3})",
                s(a),
                r.launch_margin.unwrap_or(f64::NAN)
            ),
        ));
        launch.push(("End speed needed".into(), s(r.required_end_speed_ms)));
    }
    if let Some(w) = r.min_wind_over_deck_ms {
        launch.push(("Minimum wind over deck".into(), s(w)));
    }
    if let Some(w) = r.max_wing_loading_pa {
        launch.push((
            "Maximum wing loading".into(),
            units_text(u, Dim::WingLoading, w),
        ));
    }
    let landing = vec![
        (
            "Landing mass".into(),
            units_text(u, Dim::Mass, r.landing_mass_kg),
        ),
        ("Landing stall speed".into(), s(r.landing_stall_ms)),
        ("Approach speed".into(), s(r.approach_ms)),
        ("Arresting engaging speed".into(), s(r.engaging_ms)),
        (
            "Approach sink rate".into(),
            units_text(u, Dim::ClimbRate, r.sink_rate_ms),
        ),
        (
            "Vertical energy at touchdown".into(),
            format!("{:.1} kJ", r.vertical_energy_kj),
        ),
        (
            "Stroke rule".into(),
            units_text(u, Dim::Length, r.required_stroke_m),
        ),
    ];
    let mut roll = vec![
        ("Deck-run takeoff distance".into(), opt_len(u, r.deck_run_m)),
        (
            "Ground roll, unprepared surface".into(),
            opt_len(u, r.field_roll_m),
        ),
        (
            "Ground roll, hard surface".into(),
            opt_len(u, r.hard_roll_m),
        ),
    ];
    if let (Some(cp), Some(al)) = (r.contact_pressure_psi, r.allowable_pressure_psi) {
        roll.push((
            "Contact / allowable pressure".into(),
            format!("{cp:.0} / {al:.0} psi"),
        ));
    }
    if let Some(cbr) = r.required_cbr {
        roll.push(("Required CBR".into(), format!("{cbr:.1}")));
    }
    [launch, landing, roll]
}

fn carrier_body(ui: &mut egui::Ui, units: UnitSystem, r: &CarrierReport) {
    help_line(
        ui,
        "Launch, arrested landing and ground roll at the sized takeoff mass. Report only.",
        "studies.carrier",
    );
    let [launch, landing, roll] = carrier_rows(r, units);
    let sets = [
        ("Launch", "carrier_launch", launch),
        ("Landing", "carrier_landing", landing),
        ("Ground roll", "carrier_roll", roll),
    ];
    ui.columns(sets.len(), |cols| {
        for (col, (title, id, rows)) in cols.iter_mut().zip(sets.iter()) {
            theme::card_title(col, title);
            table(col, id, rows);
        }
    });
    ui.add_space(4.0);
    theme::card_title(ui, "Design checks");
    checks_list(ui, &r.checks);
    ui.add_space(4.0);
    caveats(ui, &r.notes);
}

fn checks_list(ui: &mut egui::Ui, checks: &[Check]) {
    let p = theme::pal(ui.ctx());
    if checks.is_empty() {
        ui.label(RichText::new("No checks.").weak());
        return;
    }
    egui::Grid::new(ui.next_auto_id())
        .num_columns(4)
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for ck in checks {
                let (mark, col) = match ck.status {
                    Status::Ok => ("ok", p.good),
                    Status::Warn => ("warn", p.warn),
                    Status::Fail => ("FAIL", p.bad),
                };
                controls::badge(ui, mark, col);
                ui.label(&ck.name).on_hover_text(&ck.note);
                ui.label(format!("{:.2}", ck.value));
                ui.label(RichText::new(limit_text(ck.lo, ck.hi)).weak());
                ui.end_row();
            }
        });
}

// ---- IR signature -------------------------------------------------------------------------

fn ir_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    card(ui, "Infrared signature", |ui| {
        if c.project.ir_signature.is_none() {
            if absent(
                ui,
                "Band intensity of the plume, hot tailpipe and heated skin, and the range at which a detector sees it, with and without atmospheric absorption.",
                "Load example IR signature values",
                "Example values: the lightweight-fighter values of examples/ir_signature_fighter.toml (900 K exhaust, MWIR and LWIR bands). Most are typical example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddIrSignature(Box::new(starter_ir())));
            }
            return;
        }
        if let Some(inp) = &c.project.ir_signature {
            if let Some(a) = crate::tab_studies_edit::ir_inputs(ui, c.units, inp) {
                *action = Some(a);
            }
            ui.add_space(4.0);
        }
        match c.solution.and_then(|s| s.ir_signature.as_ref()) {
            Some(r) => ir_body(ui, r),
            None => missing_report(ui, c, "Infrared signature", "[ir_signature]"),
        }
        remove_button(ui, Study::IrSignature, action);
    });
}

/// Per-band rows: (name, plume, tailpipe, skin, total W/sr, range km, vacuum range km).
pub fn ir_band_rows(r: &IrSignatureReport) -> Vec<(String, [f64; 3], f64, f64, f64)> {
    r.bands
        .iter()
        .map(|b| {
            (
                format!(
                    "{} ({:.1} to {:.1} um)",
                    b.name, b.lambda_min_um, b.lambda_max_um
                ),
                [b.plume_w_sr, b.tailpipe_w_sr, b.skin_w_sr],
                b.total_w_sr,
                b.detection_range_km,
                b.detection_range_vacuum_km,
            )
        })
        .collect()
}

fn ir_body(ui: &mut egui::Ui, r: &IrSignatureReport) {
    help_line(
        ui,
        "Radiant intensity of each source in each detector band, and the detection range where intensity times transmission over range squared reaches the detector threshold.",
        "studies.ir",
    );
    table(
        ui,
        "ir_cond",
        &[
            (
                "Flight condition".into(),
                format!(
                    "{:.0} m, Mach {:.2} ({})",
                    r.altitude_m, r.mach, r.flight_source
                ),
            ),
            (
                "Ambient / stagnation / skin".into(),
                format!(
                    "{:.0} / {:.0} / {:.0} K",
                    r.ambient_k, r.stagnation_k, r.skin_recovery_k
                ),
            ),
            (
                "Tailpipe / plume".into(),
                format!("{:.0} / {:.0} K", r.tailpipe_k, r.plume_k),
            ),
            (
                "Engines, nozzle diameter".into(),
                format!("{:.0}, {:.3} m", r.engines, r.nozzle_diameter_m),
            ),
        ],
    );
    ui.add_space(6.0);
    let rows = ir_band_rows(r);
    theme::card_title(ui, "Band intensity and detection range");
    egui::Grid::new("ir_bands")
        .num_columns(7)
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for h in [
                "Band",
                "Plume (W/sr)",
                "Tailpipe (W/sr)",
                "Skin (W/sr)",
                "Total (W/sr)",
                "Range (km)",
                "No atmosphere (km)",
            ] {
                ui.label(RichText::new(h).small().strong().weak());
            }
            ui.end_row();
            for (name, [pl, tp, sk], total, rng, vac) in &rows {
                ui.label(name);
                ui.label(format!("{pl:.1}"));
                ui.label(format!("{tp:.1}"));
                ui.label(format!("{sk:.1}"));
                ui.label(RichText::new(format!("{total:.1}")).strong());
                ui.label(format!("{rng:.1}"));
                ui.label(format!("{vac:.1}"));
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    ir_chart(ui, &rows);
    ui.add_space(4.0);
    theme::card_title(ui, "Design checks");
    checks_list(ui, &r.checks);
    ui.add_space(4.0);
    caveats(ui, &r.notes);
}

fn ir_chart(ui: &mut egui::Ui, rows: &[(String, [f64; 3], f64, f64, f64)]) {
    if rows.is_empty() {
        return;
    }
    let names: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    let parts = ["Plume", "Tailpipe", "Skin"];
    let mut below = vec![0.0_f64; rows.len()];
    let mut charts: Vec<BarChart> = Vec::new();
    for (k, label) in parts.iter().enumerate() {
        let bars: Vec<Bar> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                Bar::new(i as f64, r.1[k])
                    .base_offset(below[i])
                    .width(0.35)
                    .name(&names[i])
            })
            .collect();
        for (i, r) in rows.iter().enumerate() {
            below[i] += r.1[k];
        }
        charts.push(BarChart::new(*label, bars).color(theme::series_color(k)));
    }
    theme::plot_scope(ui, |ui| {
        let names2 = names.clone();
        crate::theme::gplot("studies_ir_bars")
            .height(170.0)
            .legend(Legend::default())
            .y_axis_label("Intensity (W/sr)")
            .include_y(0.0)
            .allow_scroll(false)
            .x_axis_formatter(move |m, _| {
                let i = m.value.round();
                if (m.value - i).abs() < 0.01 && i >= 0.0 {
                    names2
                        .get(i as usize)
                        .and_then(|n| n.split(' ').next())
                        .unwrap_or("")
                        .to_string()
                } else {
                    String::new()
                }
            })
            .label_formatter(|name, pt| format!("{name}\n{:.1} W/sr", pt.y))
            .show(ui, |pu| {
                for ch in charts {
                    pu.bar_chart(ch);
                }
            });
    });
}

// ---- Concepts -----------------------------------------------------------------------------

fn concepts_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    card(ui, "Concept down-select", |ui| {
        if c.project.concepts.is_none() {
            if absent(
                ui,
                "Morphological matrix of the configuration options, Pugh scoring against a datum and AHP criterion weights, ranked into a short list.",
                "Load example concepts values",
                "Example values: the four functions (wing, tail, engine, gear) and four criteria of examples/concepts_light.toml. The option scores are example judgments, replace them with yours.",
            ) {
                *action = Some(Action::AddConcepts(Box::new(starter_concepts())));
            }
            return;
        }
        if let Some(inp) = &c.project.concepts {
            if let Some(a) = crate::tab_studies_edit_concepts::concepts_inputs(ui, c.units, inp) {
                *action = Some(a);
            }
            ui.add_space(4.0);
        }
        match c.solution.and_then(|s| s.concepts.as_ref()) {
            Some(r) => concepts_body(ui, r),
            None => missing_report(ui, c, "Concept down-select", "[concepts]"),
        }
        remove_button(ui, Study::Concepts, action);
    });
}

/// Number of ranked concepts shown.
pub const TOP_CONCEPTS: usize = 8;

fn concepts_body(ui: &mut egui::Ui, r: &ConceptsReport) {
    help_line(
        ui,
        "Concepts are every combination of one option per function, scored against the datum on each criterion (+2 good to -2 poor) and weighted.",
        "studies.concepts",
    );
    ui.label(format!(
        "{} functions, {} combinations ({} excluded), {} ranked. Datum: {}.",
        r.functions.len(),
        r.total_combinations,
        r.excluded,
        r.concepts.len(),
        r.datum.join(" / ")
    ));
    ui.add_space(4.0);
    theme::card_title(
        ui,
        &format!("Top {} concepts", TOP_CONCEPTS.min(r.concepts.len())),
    );
    egui::Grid::new("concept_rank")
        .num_columns(5)
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for h in [
                "Rank",
                "Options",
                "Weighted score",
                "+ / - / =",
                "Unweighted",
            ] {
                ui.label(RichText::new(h).small().strong().weak());
            }
            ui.end_row();
            for row in r.concepts.iter().take(TOP_CONCEPTS) {
                ui.label(row.rank.to_string());
                let name = row.options.join(", ");
                let text = if row.is_datum {
                    format!("{name} (datum)")
                } else {
                    name
                };
                ui.label(text);
                ui.label(RichText::new(format!("{:+.2}", row.weighted_total)).strong());
                ui.label(format!("{} / {} / {}", row.plus, row.minus, row.same));
                ui.label(format!("{:+}", row.total));
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    theme::card_title(ui, "Criterion weights (AHP)");
    let p = theme::pal(ui.ctx());
    let max_w = r.criteria.iter().map(|c| c.weight).fold(0.0, f64::max);
    egui::Grid::new("concept_weights")
        .num_columns(3)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for cr in &r.criteria {
                ui.label(&cr.name);
                ui.label(format!("{:.1} %", 100.0 * cr.weight));
                ui.add(
                    egui::ProgressBar::new(fraction(cr.weight, max_w))
                        .desired_width(160.0)
                        .fill(p.accent),
                );
                ui.end_row();
            }
        });
    if let Some(a) = &r.ahp {
        let (text, col) = if a.consistent {
            ("acceptable", p.good)
        } else {
            ("above 0.10, revisit the comparisons", p.warn)
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "Consistency ratio {:.3} (CI {:.3}, lambda_max {:.3}):",
                a.consistency_ratio, a.consistency_index, a.lambda_max
            ));
            ui.label(RichText::new(text).color(col));
        });
    }
    if r.truncated {
        ui.label(RichText::new("The concept list was capped at max_concepts.").color(p.warn));
    }
    ui.add_space(4.0);
    caveats(ui, &r.notes);
}

// ---- QFD ----------------------------------------------------------------------------------

fn qfd_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    card(ui, "Requirements derivation (QFD)", |ui| {
        if c.project.qfd.is_none() {
            if absent(
                ui,
                "House of quality: customer needs with importance weights related to engineering characteristics (0, 1, 3, 9), ranked by relative importance.",
                "Load example requirements (QFD) values",
                "Example values: the five needs and five characteristics of examples/qfd_light.toml. Weights and targets are example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddQfd(Box::new(starter_qfd())));
            }
            return;
        }
        if let Some(inp) = &c.project.qfd {
            if let Some(a) = crate::tab_studies_edit_qfd::qfd_inputs(ui, c.units, inp) {
                *action = Some(a);
            }
            ui.add_space(4.0);
        }
        match c.solution.and_then(|s| s.qfd.as_ref()) {
            Some(r) => qfd_body(ui, r),
            None => missing_report(ui, c, "QFD derivation", "[qfd]"),
        }
        remove_button(ui, Study::Qfd, action);
    });
}

fn qfd_body(ui: &mut egui::Ui, r: &QfdReport) {
    help_line(
        ui,
        "Absolute importance of a characteristic is the sum over needs of need weight times relationship value; relative importance is its share of the total.",
        "studies.qfd",
    );
    let p = theme::pal(ui.ctx());
    let max = r
        .characteristics
        .iter()
        .map(|c| c.relative)
        .fold(0.0, f64::max);
    egui::Grid::new("qfd_rank")
        .num_columns(6)
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for h in [
                "Rank",
                "Characteristic",
                "Direction",
                "Relative importance",
                "",
                "Maps to",
            ] {
                ui.label(RichText::new(h).small().strong().weak());
            }
            ui.end_row();
            for ch in r.ranked_rows() {
                ui.label(ch.rank.to_string());
                ui.label(&ch.name);
                let dir = if ch.unit.is_empty() {
                    ch.direction.text().to_string()
                } else {
                    format!("{} ({})", ch.direction.text(), ch.unit)
                };
                ui.label(dir);
                ui.add(
                    egui::ProgressBar::new(fraction(ch.relative, max))
                        .desired_width(140.0)
                        .fill(p.accent),
                );
                ui.label(format!("{:.1} %", 100.0 * ch.relative));
                ui.label(RichText::new(&ch.maps_to).small().weak());
                ui.end_row();
            }
        });
    let conflicts: Vec<_> = r.correlations.iter().filter(|c| c.conflict).collect();
    if !conflicts.is_empty() {
        ui.add_space(4.0);
        theme::card_title(ui, "Trade-off conflicts (roof)");
        for k in conflicts {
            ui.label(format!("{} vs {}: {}", k.a, k.b, k.label));
        }
    }
    ui.add_space(4.0);
    caveats(ui, &r.notes);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solved(text: &str) -> (Project, acd_core::solve::Solution) {
        let p = Project::from_toml(text).unwrap();
        let s = acd_core::solve(&p);
        (p, s)
    }

    #[test]
    fn starters_parse_and_check() {
        starter_carrier().check().unwrap();
        starter_ir().check().unwrap();
        starter_concepts().check().unwrap();
        starter_qfd().check().unwrap();
    }

    #[test]
    fn add_and_remove_round_trip() {
        let (mut p, _) = solved(include_str!("../../../examples/light_twin_far23.toml"));
        assert!(p.qfd.is_none());
        let msg = apply(&mut p, Action::AddQfd(Box::new(starter_qfd())));
        assert!(msg.contains("[qfd]") && p.qfd.is_some());
        let sol = acd_core::solve(&p);
        assert!(sol.qfd.is_some());
        let msg = apply(&mut p, Action::Remove(Study::Qfd));
        assert!(msg.contains("Removed") && p.qfd.is_none());
    }

    #[test]
    fn reports_expose_rows() {
        let (_, s) = solved(include_str!("../../../examples/carrier_trainer.toml"));
        let r = s.carrier.expect("carrier report");
        let [l, a, g] = carrier_rows(&r, UnitSystem::Si);
        assert!(l.len() >= 5 && a.len() == 7 && g.len() >= 3);
        assert!(!r.checks.is_empty());
        let (_, s) = solved(include_str!("../../../examples/ir_signature_fighter.toml"));
        let ir = s.ir_signature.expect("ir report");
        let rows = ir_band_rows(&ir);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.4 >= r.3));
        let (_, s) = solved(include_str!("../../../examples/concepts_light.toml"));
        assert!(!s.concepts.expect("concepts").concepts.is_empty());
    }

    #[test]
    fn helpers() {
        assert_eq!(limit_text(Some(1.0), None), ">= 1.00");
        assert_eq!(limit_text(None, Some(2.0)), "<= 2.00");
        assert_eq!(limit_text(Some(1.0), Some(2.0)), "1.00 to 2.00");
        assert_eq!(limit_text(None, None), "");
        assert_eq!(fraction(5.0, 10.0), 0.5);
        assert_eq!(fraction(5.0, 0.0), 0.0);
        assert_eq!(fraction(f64::NAN, 1.0), 0.0);
        let notes = vec![
            "Carrier operations check failed: x".to_string(),
            "other".into(),
        ];
        assert_eq!(failure_notes(&notes, "Carrier operations").len(), 1);
    }

    #[test]
    fn undo_and_redo_restore_only_the_study_tables() {
        let mut p = example(include_str!("../../../examples/carrier_trainer.toml"));
        let mut h = History::default();
        assert!(!h.can_undo());
        let before = p.carrier.clone();
        let mut edited = before.clone().unwrap();
        edited.wind_over_deck = None;
        let name = p.name.clone();
        h.apply(
            &mut p,
            Action::EditCarrier(Box::new(edited.clone())),
            10.0,
            false,
        );
        p.name = "changed elsewhere".into();
        assert_eq!(p.carrier, Some(edited.clone()));
        h.apply(&mut p, Action::Undo, 11.0, false);
        assert_eq!(p.carrier, before);
        assert_eq!(
            p.name, "changed elsewhere",
            "undo must not touch other fields"
        );
        assert_ne!(p.name, name);
        h.apply(&mut p, Action::Redo, 12.0, false);
        assert_eq!(p.carrier, Some(edited));
        assert!(!h.can_redo());
    }

    #[test]
    fn rapid_edits_coalesce_into_one_step_and_remove_is_undoable() {
        let mut p = example(include_str!("../../../examples/carrier_trainer.toml"));
        let orig = p.carrier.clone();
        let mut h = History::default();
        let mut c = orig.clone().unwrap();
        for k in 0..5 {
            c.headwind.0 = 10.0 + k as f64;
            h.apply(
                &mut p,
                Action::EditCarrier(Box::new(c.clone())),
                1.0 + 0.1 * k as f64,
                false,
            );
        }
        h.apply(&mut p, Action::Undo, 5.0, false);
        assert_eq!(p.carrier, orig, "one undo reverts the whole burst");
        h.apply(&mut p, Action::Remove(Study::Carrier), 6.0, false);
        assert!(p.carrier.is_none());
        h.apply(&mut p, Action::Undo, 7.0, false);
        assert_eq!(p.carrier, orig);
    }
}
