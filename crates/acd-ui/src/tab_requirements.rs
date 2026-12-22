//! Requirements tab: browse the bundled requirements library (`acd-requirements`) with every
//! requirement's wording, values, basis, source paragraph and page, the rules it follows, and the
//! constraint of the sizing model it maps to (with a marker when the open project has one).
//!
//! Nothing here changes the project; applying a set is done from the Editor ("Requirements sets").

use crate::Ctx;
use acd_core::compliance::{self, Quantity, Status};
use acd_core::constraints::{Constraint, ConstraintKind};
use acd_core::library::AircraftClass;
use acd_core::units::Dim;
use acd_requirements::{Basis, Citation, Library, Param, Requirement};
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Compliance,
    Requirements,
    Definitions,
    Profiles,
    Program,
    Typical,
    Sources,
}

/// Which rows of the compliance table are listed.
#[derive(Clone, PartialEq, Eq)]
enum Chip {
    All,
    Sizing,
    Fail,
    /// One basis: spec, regulation, program or user.
    Basis(&'static str),
}

/// Editable program magnitudes (feet, Mach) with a switch for each optional case.
#[derive(Clone)]
struct ProgForm {
    takeoff: bool,
    takeoff_ft: f64,
    field_ft: f64,
    hot_day: bool,
    landing: bool,
    landing_ft: f64,
    landing_beta: f64,
    antiskid: bool,
    service: bool,
    service_pt: [f64; 2],
    cruise: bool,
    cruise_pt: [f64; 2],
    combat: bool,
    combat_pt: [f64; 2],
    vmax: bool,
    vmax_pt: [f64; 2],
    turn: bool,
    turn_pt: [f64; 2],
    turn_n: f64,
}

impl Default for ProgForm {
    fn default() -> Self {
        ProgForm {
            takeoff: true,
            takeoff_ft: 2000.0,
            field_ft: 0.0,
            hot_day: false,
            landing: true,
            landing_ft: 1800.0,
            landing_beta: 0.8,
            antiskid: true,
            service: true,
            service_pt: [50000.0, 0.9],
            cruise: false,
            cruise_pt: [35000.0, 0.85],
            combat: false,
            combat_pt: [30000.0, 0.9],
            vmax: true,
            vmax_pt: [36000.0, 1.6],
            turn: true,
            turn_pt: [15000.0, 0.9],
            turn_n: 4.0,
        }
    }
}

impl ProgForm {
    fn program(&self) -> acd_core::requirements::Program {
        use acd_core::requirements::{Point, Program};
        let pt = |on: bool, v: [f64; 2]| {
            on.then_some(Point {
                altitude_ft: v[0],
                mach: v[1],
            })
        };
        Program {
            takeoff_distance_ft: self.takeoff.then_some(self.takeoff_ft),
            field_elevation_ft: self.field_ft,
            hot_day: self.hot_day,
            landing_roll_ft: self.landing.then_some(self.landing_ft),
            landing_beta: self.landing.then_some(self.landing_beta),
            antiskid: self.antiskid,
            service_ceiling: pt(self.service, self.service_pt),
            cruise_ceiling: pt(self.cruise, self.cruise_pt),
            combat_ceiling: pt(self.combat, self.combat_pt),
            max_speed: pt(self.vmax, self.vmax_pt),
            sustained_turn: self
                .turn
                .then(|| (pt(true, self.turn_pt).unwrap(), self.turn_n)),
        }
    }
}

impl State {
    /// The program-case set to add to the project, if the user pressed the button.
    pub fn take_pending(&mut self) -> Option<(String, acd_core::requirements::Program)> {
        self.pending.take()
    }
}

pub struct State {
    chip: Chip,
    /// List the tightest margin first.
    sort_margin: bool,
    lib: Option<Library>,
    load_error: Option<String>,
    class: String,
    /// The project class last copied into the selector, so a later choice by hand sticks.
    project_class: Option<String>,
    filter: String,
    view: View,
    form: ProgForm,
    /// A program-case set the user asked to add to the project; the app takes it after drawing.
    pending: Option<(String, acd_core::requirements::Program)>,
}

impl Default for State {
    fn default() -> Self {
        let (lib, load_error) = match Library::bundled() {
            Ok(l) => (Some(l), None),
            Err(e) => (None, Some(e.to_string())),
        };
        State {
            chip: Chip::All,
            sort_margin: false,
            lib,
            load_error,
            class: "fighter".into(),
            project_class: None,
            filter: String::new(),
            // ACD_UI_REQ_VIEW=profiles|program|definitions|requirements: screenshot and QA aid
            view: match std::env::var("ACD_UI_REQ_VIEW").as_deref() {
                Ok("profiles") => View::Profiles,
                Ok("program") => View::Program,
                Ok("definitions") => View::Definitions,
                Ok("requirements") => View::Requirements,
                _ => View::Compliance,
            },
            form: ProgForm::default(),
            pending: None,
        }
    }
}

impl State {
    /// Select the project's aircraft class when it changes.
    fn follow(&mut self, class: Option<&str>) {
        if self.project_class.as_deref() == class {
            return;
        }
        self.project_class = class.map(str::to_string);
        if let Some(c) = class {
            self.class = c.to_string();
        }
    }
}

/// The class the project started from. A file without a draft (the bundled examples) says it through
/// its tail-volume class, where that names one aircraft class; UAS files borrow others, so they do not.
fn project_class(p: &acd_core::Project) -> Option<&str> {
    use acd_core::stability::TailClass;
    if let Some(d) = &p.draft {
        return Some(&d.class);
    }
    match p.stability.as_ref()?.class {
        TailClass::GaSingle | TailClass::GaTwin => Some("light"),
        TailClass::JetTrainer => Some("trainer"),
        TailClass::JetFighter => Some("fighter"),
        TailClass::JetTransport => Some("transport"),
        _ => None,
    }
}

/// How a requirement id maps to the sizing model: a description and a matcher for the project's
/// own constraints. `None` means the requirement is not a constraint (mission and fuel rules).
type Matcher = fn(&Constraint) -> bool;

fn mapping(id: &str) -> (&'static str, Option<Matcher>) {
    match id {
        "takeoff_total_distance" => (
            "Takeoff roll constraint with a 50 ft obstacle (transition and climb over the obstacle, hot-day case optional).",
            Some(|c| matches!(&c.kind, ConstraintKind::TakeoffRoll { obstacle_height: Some(_), .. })),
        ),
        "liftoff_speed" => (
            "Liftoff speed factor of the takeoff roll constraint (1.10 Vs, flown at 1.15 Vs in transition).",
            Some(|c| matches!(c.kind, ConstraintKind::TakeoffRoll { .. })),
        ),
        "landing_distance" => (
            "Landing roll constraint (Mattingly model: touchdown speed factor, braking friction). Limits wing loading.",
            Some(|c| matches!(c.kind, ConstraintKind::LandingRoll { .. })),
        ),
        "service_ceiling" | "cruise_ceiling" | "combat_ceiling" | "level_max_speed" => (
            "Specific excess power constraint: the rate of climb the definition names, at the altitude and Mach number the program gives.",
            Some(|c| matches!(c.kind, ConstraintKind::SpecificExcessPower { .. })),
        ),
        "sustained_turn" => (
            "Turn constraint at the load factor, Ps = 0.",
            Some(|c| matches!(c.kind, ConstraintKind::Turn { .. })),
        ),
        "oei_takeoff_climb_gradient" | "go_around_gradient" | "carrier_approach_oei" => (
            "Climb gradient constraint (one-engine-out cases use the engine count).",
            Some(|c| matches!(c.kind, ConstraintKind::ClimbGradient { .. })),
        ),
        "critical_field_length" => (
            "Balanced field length constraint (continued takeoff with one engine out).",
            Some(|c| matches!(c.kind, ConstraintKind::BalancedField { .. })),
        ),
        "catapult_end_speed" => (
            "Not modelled yet: catapult launch is not part of the takeoff constraint.",
            None,
        ),
        _ => (
            "Mission and fuel allowance, not a constraint: apply it through the mission segments and the fuel reserve factor.",
            None,
        ),
    }
}

fn basis_badge(b: Basis) -> (&'static str, Color32, &'static str) {
    match b {
        Basis::Spec => (
            "SPEC",
            Color32::from_rgb(70, 170, 90),
            "The numbers are stated in the cited public specification.",
        ),
        Basis::Textbook => (
            "BOOK",
            Color32::from_rgb(80, 140, 220),
            "The numbers are stated in the cited textbook.",
        ),
        Basis::Derived => (
            "DERIVED",
            Color32::from_rgb(160, 110, 210),
            "Computed or restated from specification values; the citation names the inputs.",
        ),
        Basis::Typical => (
            "PROGRAM",
            Color32::from_rgb(230, 170, 60),
            "Program-defined: a typical default you should set. The citation shows where the quantity is defined, not that the number is required.",
        ),
    }
}

fn param_text(p: &Param) -> String {
    match p {
        Param::Num(v) => crate::theme::fmt_num(*v),
        Param::Qty(q) => format!("{} {}", crate::theme::fmt_num(q.value), q.unit),
        Param::Text(t) => t.strip_prefix("text: ").unwrap_or(t).to_string(),
    }
}

fn pretty_key(k: &str) -> String {
    k.replace('_', " ")
}

fn matches_filter(filter: &str, haystack: &[&str]) -> bool {
    let f = filter.trim().to_lowercase();
    f.is_empty() || haystack.iter().any(|h| h.to_lowercase().contains(&f))
}

fn badge(ui: &mut egui::Ui, b: Basis) {
    let (label, col, tip) = basis_badge(b);
    ui.label(RichText::new(label).small().strong().color(col))
        .on_hover_text(tip);
}

fn values_grid(ui: &mut egui::Ui, id: &str, values: &BTreeMap<String, Param>) {
    if values.is_empty() {
        return;
    }
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([14.0, 2.0])
        .show(ui, |ui| {
            for (k, v) in values {
                ui.label(RichText::new(pretty_key(k)).weak());
                ui.label(param_text(v));
                ui.end_row();
            }
        });
}

fn citations(ui: &mut egui::Ui, lib: &Library, cites: &[Citation]) {
    for c in cites {
        let doc = lib
            .source(&c.doc)
            .map_or(c.doc.as_str(), |s| s.number.as_str());
        let page = if c.pdf_page > 0 {
            format!(", PDF p. {}", c.pdf_page)
        } else {
            String::new()
        };
        ui.add(
            egui::Label::new(
                RichText::new(format!("{doc}  \u{a7} {}{page}", c.para))
                    .small()
                    .strong(),
            )
            .wrap(),
        );
        if !c.quote.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(format!("\u{201c}{}\u{201d}", c.quote))
                        .small()
                        .weak(),
                )
                .wrap(),
            );
        }
    }
}

/// "MIL-STD-3013 3.2.8, 3.2.4, A.3.1.2": one entry per document with its distinct paragraphs.
fn short_sources(lib: &Library, cites: &[Citation]) -> String {
    let mut by_doc: Vec<(String, Vec<&str>)> = Vec::new();
    for c in cites {
        let doc = lib
            .source(&c.doc)
            .map_or(c.doc.clone(), |s| s.number.clone());
        match by_doc.iter_mut().find(|(d, _)| *d == doc) {
            Some((_, paras)) => {
                if !paras.contains(&c.para.as_str()) {
                    paras.push(&c.para);
                }
            }
            None => by_doc.push((doc, vec![&c.para])),
        }
    }
    by_doc
        .iter()
        .map(|(d, p)| format!("{d} \u{a7} {}", p.join(", ")))
        .collect::<Vec<_>>()
        .join("; ")
}

fn requirement_card(ui: &mut egui::Ui, lib: &Library, ctx: &Ctx, class: &str, r: &Requirement) {
    let (map_text, matcher) = mapping(&r.id);
    crate::theme::card_frame(ctx.egui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(&r.title).strong().size(15.0));
            badge(ui, r.basis);
            ui.label(RichText::new(&r.category).small().weak());
        });
        ui.add(egui::Label::new(&r.statement).wrap());
        ui.add_space(2.0);
        values_grid(ui, &format!("rq_vals_{class}_{}", r.id), &r.values);
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Maps to").small().weak());
            ui.label(RichText::new(map_text).small());
        });
        if let Some(m) = matcher {
            let names: Vec<&str> = ctx
                .project
                .constraints
                .iter()
                .filter(|c| m(c))
                .map(|c| c.name.as_str())
                .collect();
            let (txt, col) = if names.is_empty() {
                (
                    "Not in the open project. Add it from Editor, Requirements sets.".to_string(),
                    Color32::from_rgb(230, 170, 60),
                )
            } else {
                (
                    format!("In the open project: {}", names.join("; ")),
                    Color32::from_rgb(70, 170, 90),
                )
            };
            ui.add(egui::Label::new(RichText::new(txt).small().color(col)).wrap());
        }
        ui.add(
            egui::Label::new(
                RichText::new(format!("Source: {}", short_sources(lib, &r.source))).small(),
            )
            .wrap(),
        );
        egui::CollapsingHeader::new(RichText::new("Quotes and pages").small())
            .id_salt(format!("rq_src_{class}_{}", r.id))
            .show(ui, |ui| citations(ui, lib, &r.source));
        if !r.rule_refs.is_empty() {
            egui::CollapsingHeader::new(
                RichText::new(format!("Definitions followed ({})", r.rule_refs.len())).small(),
            )
            .id_salt(format!("rq_rules_{class}_{}", r.id))
            .show(ui, |ui| {
                for id in &r.rule_refs {
                    match lib.rule(id) {
                        Some(rule) => {
                            ui.label(RichText::new(&rule.title).small().strong());
                            ui.add(egui::Label::new(RichText::new(&rule.statement).small()).wrap());
                            ui.add_space(4.0);
                        }
                        None => {
                            ui.label(RichText::new(format!("{id} (missing)")).small());
                        }
                    }
                }
            });
        }
    });
    ui.add_space(6.0);
}

/// Returns the name of a constraint the user clicked in the compliance matrix, so the shell can
/// open the Editor.
pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) -> Option<String> {
    state.follow(project_class(ctx.project));
    let Some(lib) = state.lib.as_ref() else {
        ui.label(
            RichText::new(format!(
                "The requirements library could not be loaded: {}",
                state.load_error.as_deref().unwrap_or("unknown error")
            ))
            .color(Color32::from_rgb(225, 87, 89)),
        );
        return None;
    };
    ui.add_space(6.0);
    crate::theme::caption(
        ui,
        "Every requirement with its source paragraph, value and basis, and the constraint it maps to in the sizing model.",
        "constraint.requirements_browser",
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("Class");
        let label = lib
            .class(&state.class)
            .map(|c| c.label.clone())
            .or_else(|| AircraftClass::from_id(&state.class).map(|c| c.label().to_string()))
            .unwrap_or_else(|| state.class.clone());
        egui::ComboBox::from_id_salt("rq_class")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for c in &lib.classes {
                    ui.selectable_value(&mut state.class, c.id.clone(), &c.label);
                }
            });
        ui.separator();
        for (v, l) in [
            (View::Compliance, "Compliance"),
            (View::Requirements, "Requirements"),
            (View::Definitions, "Definitions"),
            (View::Profiles, "Mission profiles"),
            (View::Program, "Program cases"),
            (View::Typical, "Typical values"),
            (View::Sources, "Sources"),
        ] {
            ui.selectable_value(&mut state.view, v, l);
        }
        ui.separator();
        crate::controls::underlined(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut state.filter)
                    .hint_text("Filter")
                    .desired_width(160.0)
                    .frame(false),
            )
        });
    });
    ui.add_space(4.0);
    let mut jump = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match state.view {
            View::Compliance => {
                jump = compliance_panel(ui, ctx, &state.filter, &mut state.chip, &mut state.sort_margin)
            }
            View::Requirements => {
                let Some(class) = lib.class(&state.class) else {
                    ui.label("No requirement set for this class.");
                    return;
                };
                ui.add(egui::Label::new(RichText::new(&class.summary).weak()).wrap());
                ui.add_space(6.0);
                let mut shown = 0;
                let mut last_cat = String::new();
                for r in &class.requirement {
                    if !matches_filter(
                        &state.filter,
                        &[&r.title, &r.statement, &r.category, &r.id],
                    ) {
                        continue;
                    }
                    if r.category != last_cat {
                        last_cat = r.category.clone();
                        ui.add_space(4.0);
                        ui.label(RichText::new(last_cat.to_uppercase()).small().weak());
                    }
                    requirement_card(ui, lib, ctx, &class.id, r);
                    shown += 1;
                }
                if shown == 0 {
                    ui.label("Nothing matches the filter.");
                }
            }
            View::Definitions => {
                let mut shown = 0;
                for rule in &lib.rules {
                    let applies = rule.classes.iter().any(|c| c == "all" || *c == state.class);
                    if !applies
                        || !matches_filter(&state.filter, &[&rule.title, &rule.statement, &rule.id])
                    {
                        continue;
                    }
                    crate::theme::card_frame(ctx.egui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&rule.title).strong());
                            badge(ui, rule.basis);
                            ui.label(RichText::new(&rule.id).small().weak());
                        });
                        ui.add(egui::Label::new(&rule.statement).wrap());
                        values_grid(ui, &format!("rq_rv_{}", rule.id), &rule.values);
                        egui::CollapsingHeader::new(
                            RichText::new(format!("Source ({})", rule.source.len())).small(),
                        )
                        .id_salt(format!("rq_rs_{}", rule.id))
                        .show(ui, |ui| citations(ui, lib, &rule.source));
                    });
                    ui.add_space(6.0);
                    shown += 1;
                }
                if shown == 0 {
                    ui.label("Nothing matches the filter.");
                }
            }
            View::Profiles => {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "MIL-STD-3013 Appendix B mission profiles that apply to this class, segment by segment, with the figure each one was transcribed from.",
                        )
                        .weak(),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                let mut shown = 0;
                for p in &lib.profiles {
                    let applies = p.classes.is_empty() || p.classes.iter().any(|c| c == "all" || *c == state.class);
                    if !applies
                        || !matches_filter(&state.filter, &[&p.name, &p.category, &p.summary, &p.id])
                    {
                        continue;
                    }
                    crate::theme::card_frame(ctx.egui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&p.name).strong());
                            badge(ui, p.basis);
                            ui.label(RichText::new(&p.category).small().weak());
                        });
                        ui.add(egui::Label::new(&p.summary).wrap());
                        egui::CollapsingHeader::new(
                            RichText::new(format!("Segments ({})", p.segments.len())).small(),
                        )
                        .id_salt(format!("rq_ps_{}", p.id))
                        .show(ui, |ui| {
                            for seg in &p.segments {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(format!("{}.", seg.id)).weak());
                                    ui.label(RichText::new(&seg.name).strong());
                                    ui.label(RichText::new(pretty_key(&seg.kind)).small().weak());
                                });
                                values_grid(ui, &format!("rq_pv_{}_{}", p.id, seg.id), &seg.values);
                                if !seg.note.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(&seg.note).small().weak()).wrap());
                                }
                                ui.add_space(2.0);
                            }
                            for n in &p.notes {
                                ui.add(egui::Label::new(RichText::new(format!("Note: {n}")).small()).wrap());
                            }
                        });
                        egui::CollapsingHeader::new(
                            RichText::new(format!("Source ({})", p.source.len())).small(),
                        )
                        .id_salt(format!("rq_pc_{}", p.id))
                        .show(ui, |ui| citations(ui, lib, &p.source));
                    });
                    ui.add_space(6.0);
                    shown += 1;
                }
                if shown == 0 {
                    ui.label("No mission profiles for this class (or nothing matches the filter).");
                }
            }
            View::Program => {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "The specification fixes how each case is defined (50 ft obstacle, 1.10 Vs liftoff, rate of climb at the ceilings, braking friction). You supply the magnitudes. Switch a case on, enter its numbers and add the cases to the project; existing takeoff and landing cases are replaced; other cases are replaced only if they have the same name.",
                        )
                        .weak(),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                let f = &mut state.form;
                let row = |ui: &mut egui::Ui, on: &mut bool, label: &str| {
                    ui.horizontal(|ui| {
                        crate::controls::switch(ui, on);
                        ui.label(RichText::new(label).strong());
                    });
                };
                crate::theme::card_frame(ctx.egui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    row(ui, &mut f.takeoff, "Takeoff over a 50 ft obstacle");
                    if f.takeoff {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Total distance");
                            crate::controls::num_field(ui, &mut f.takeoff_ft, "ft", 100.0..=30000.0);
                            ui.label("Field elevation");
                            crate::controls::num_field(ui, &mut f.field_ft, "ft", -1000.0..=15000.0);
                            ui.label("Also hot day");
                            crate::controls::switch(ui, &mut f.hot_day);
                        });
                    }
                    ui.add_space(4.0);
                    row(ui, &mut f.landing, "Landing ground roll");
                    if f.landing {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Roll");
                            crate::controls::num_field(ui, &mut f.landing_ft, "ft", 100.0..=30000.0);
                            ui.label("Landing weight / takeoff weight");
                            crate::controls::num_field(ui, &mut f.landing_beta, "", 0.3..=1.0);
                            ui.label("Anti-skid brakes");
                            crate::controls::switch(ui, &mut f.antiskid);
                        });
                    }
                    for (on, pt, label) in [
                        (&mut f.service, &mut f.service_pt, "Service ceiling"),
                        (&mut f.cruise, &mut f.cruise_pt, "Cruise ceiling"),
                        (&mut f.combat, &mut f.combat_pt, "Combat ceiling"),
                        (&mut f.vmax, &mut f.vmax_pt, "Maximum speed"),
                    ] {
                        ui.add_space(4.0);
                        row(ui, on, label);
                        if *on {
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Altitude");
                                crate::controls::num_field(ui, &mut pt[0], "ft", 0.0..=100000.0);
                                ui.label("Mach");
                                crate::controls::num_field(ui, &mut pt[1], "", 0.05..=5.0);
                            });
                        }
                    }
                    ui.add_space(4.0);
                    row(ui, &mut f.turn, "Sustained turn");
                    if f.turn {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Altitude");
                            crate::controls::num_field(ui, &mut f.turn_pt[0], "ft", 0.0..=100000.0);
                            ui.label("Mach");
                            crate::controls::num_field(ui, &mut f.turn_pt[1], "", 0.05..=5.0);
                            ui.label("Load factor");
                            crate::controls::num_field(ui, &mut f.turn_n, "g", 1.0..=12.0);
                        });
                    }
                });
                ui.add_space(6.0);
                let prog = f.program();
                match lib.constraints_for(&state.class, &prog) {
                    Ok(text) => {
                        let names: Vec<&str> = text
                            .lines()
                            .filter_map(|l| l.strip_prefix("name = \""))
                            .map(|l| l.trim_end_matches('"'))
                            .collect();
                        ui.label(
                            RichText::new(format!(
                                "{} case(s) for {}:",
                                names.len(),
                                state.class
                            ))
                            .strong(),
                        );
                        for n in &names {
                            ui.label(RichText::new(format!("\u{2022} {n}")).small());
                        }
                        if names.is_empty() {
                            ui.label(
                                RichText::new("This class has no requirement for the cases switched on.")
                                    .weak(),
                            );
                        } else if crate::controls::button(
                            ui,
                            "Add cases to the project",
                            crate::controls::Kind::Primary,
                        )
                        .clicked()
                        {
                            state.pending = Some((state.class.clone(), prog));
                        }
                    }
                    Err(e) => {
                        ui.label(RichText::new(e.to_string()).color(Color32::from_rgb(225, 87, 89)));
                    }
                }
            }
            View::Typical => {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Typical values quoted from reference books. They are starting points, never specification requirements.",
                        )
                        .weak(),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                let mut shown = 0;
                for t in lib.typical_for(&state.class) {
                    if !matches_filter(&state.filter, &[&t.title, &t.category, &t.id]) {
                        continue;
                    }
                    crate::theme::card_frame(ctx.egui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&t.title).strong());
                            badge(ui, t.basis);
                            ui.label(RichText::new(&t.category).small().weak());
                        });
                        values_grid(ui, &format!("rq_tv_{}", t.id), &t.values);
                        egui::CollapsingHeader::new(
                            RichText::new(format!("Source ({})", t.source.len())).small(),
                        )
                        .id_salt(format!("rq_ts_{}", t.id))
                        .show(ui, |ui| citations(ui, lib, &t.source));
                    });
                    ui.add_space(6.0);
                    shown += 1;
                }
                if shown == 0 {
                    ui.label("No typical values for this class (or nothing matches the filter).");
                }
            }
            View::Sources => {
                for s in &lib.sources {
                    if !matches_filter(&state.filter, &[&s.title, &s.number, &s.notes]) {
                        continue;
                    }
                    crate::theme::card_frame(ctx.egui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(&s.number).strong());
                        ui.add(egui::Label::new(&s.title).wrap());
                        let meta = [s.revision.as_str(), s.date.as_str(), s.kind.as_str()]
                            .iter()
                            .filter(|x| !x.is_empty())
                            .copied()
                            .collect::<Vec<_>>()
                            .join(" \u{b7} ");
                        ui.label(RichText::new(meta).small().weak());
                        if !s.notes.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&s.notes).small()).wrap());
                        }
                        if s.url.starts_with("http") {
                            ui.hyperlink_to(RichText::new(&s.url).small(), &s.url);
                        } else {
                            ui.label(RichText::new(&s.url).small().weak());
                        }
                    });
                    ui.add_space(6.0);
                }
            }
        });
    jump
}

/// Chip colour of a compliance status.
fn status_color(p: &crate::theme::Pal, s: Status) -> Color32 {
    match s {
        Status::Pass => p.good,
        Status::Active => p.warn,
        Status::Fail => p.bad,
        Status::NoDesign => p.dim,
    }
}

/// Diverging margin bar: centre is zero margin, right (green) is spare, left (red) is a shortfall,
/// full scale is +/-50 percent.
fn margin_bar(ui: &mut egui::Ui, margin: Option<f64>, col: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(110.0, 12.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
    if let Some(m) = margin {
        let half = rect.width() / 2.0;
        let w = (m.abs() / 0.5).min(1.0) as f32 * half;
        let (x0, x1) = if m >= 0.0 {
            (rect.center().x, rect.center().x + w)
        } else {
            (rect.center().x - w, rect.center().x)
        };
        let bar = egui::Rect::from_min_max(
            egui::pos2(x0, rect.top() + 1.0),
            egui::pos2(x1.max(x0 + 1.0), rect.bottom() - 1.0),
        );
        p.rect_filled(bar, 2.0, col);
    }
    let c = rect.center().x;
    p.line_segment(
        [egui::pos2(c, rect.top()), egui::pos2(c, rect.bottom())],
        egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
    );
}

/// Required or provided value of a row in the display units.
fn quantity_text(ctx: &Ctx, q: Quantity, v: Option<f64>) -> String {
    let Some(v) = v else { return "-".into() };
    match q {
        Quantity::WingLoading => ctx.units.fmt(Dim::WingLoading, v),
        Quantity::Loading => {
            let (n, u) = crate::tab_overview::kpi_text(
                2,
                ctx.units,
                ctx.project.propulsion.is_propeller(),
                v,
            );
            if u.is_empty() {
                n
            } else {
                format!("{n} {u}")
            }
        }
    }
}

/// The live compliance matrix of the open project. Returns the constraint whose row was clicked.
fn compliance_panel(
    ui: &mut egui::Ui,
    ctx: &Ctx,
    filter: &str,
    chip: &mut Chip,
    sort_margin: &mut bool,
) -> Option<String> {
    let Some(sol) = ctx.solution else {
        ui.label("Solving...");
        return None;
    };
    let mut rows = compliance::matrix(ctx.project, sol);
    let (met, total) = compliance::tally(&rows);
    if *sort_margin {
        compliance::sort_by_margin(&mut rows);
    }
    let pal = crate::theme::pal(ctx.egui);
    ui.horizontal(|ui| {
        let all = total > 0 && met == total;
        ui.label(
            RichText::new(format!("{met} of {total} met"))
                .heading()
                .color(if all {
                    pal.good
                } else if total == 0 {
                    pal.dim
                } else {
                    pal.bad
                }),
        );
        crate::help::tip(ui, "constraint.compliance_matrix");
    });
    ui.label(
        RichText::new(
            "Each requirement at the solved design point. Click a row to open the constraint in the Editor.",
        )
        .small()
        .weak(),
    );
    ui.add_space(6.0);
    if rows.is_empty() {
        ui.label("The project has no enabled constraints.");
        return None;
    }
    ui.horizontal_wrapped(|ui| {
        let mut chips = vec![
            (Chip::All, "All".to_string()),
            (Chip::Sizing, "Sizing".to_string()),
            (Chip::Fail, "Fail".to_string()),
        ];
        for b in compliance::BASES {
            let n = rows.iter().filter(|r| r.basis == b).count();
            chips.push((Chip::Basis(b), format!("{b} ({n})")));
        }
        for (c, label) in chips {
            ui.selectable_value(chip, c, label);
        }
        ui.separator();
        ui.checkbox(sort_margin, "Tightest margin first")
            .on_hover_text("Sort by margin, lowest (failing or sizing) at the top.");
    });
    ui.add_space(4.0);
    let mut jump = None;
    egui::Grid::new("compliance_grid")
        .striped(true)
        .spacing([14.0, 6.0])
        .show(ui, |ui| {
            for h in [
                "Requirement",
                "Source",
                "Basis",
                "Required",
                "Provided",
                "Margin",
                "",
                "Status",
            ] {
                ui.label(RichText::new(h).small().strong());
            }
            ui.end_row();
            for r in &rows {
                let title = if r.requirement.is_empty() {
                    r.constraint.as_str()
                } else {
                    r.requirement.as_str()
                };
                let keep = match chip {
                    Chip::All => true,
                    Chip::Sizing => r.status == Status::Active,
                    Chip::Fail => r.status == Status::Fail,
                    Chip::Basis(b) => r.basis == *b,
                };
                if !keep
                    || !matches_filter(
                        filter,
                        &[title, &r.constraint, &r.source, &r.basis, r.status.label()],
                    )
                {
                    continue;
                }
                let col = status_color(&pal, r.status);
                let mut clicked = ui
                    .add(
                        egui::Label::new(RichText::new(title).strong()).sense(egui::Sense::click()),
                    )
                    .on_hover_text(format!(
                        "Constraint '{}'. Click to open in the Editor.",
                        r.constraint
                    ))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked();
                clicked |= ui
                    .add(
                        egui::Label::new(RichText::new(&r.source).small())
                            .sense(egui::Sense::click()),
                    )
                    .clicked();
                ui.label(RichText::new(&r.basis).small().weak());
                ui.label(quantity_text(ctx, r.quantity, r.required));
                ui.label(quantity_text(ctx, r.quantity, r.provided));
                ui.label(compliance::margin_text(r.margin));
                margin_bar(ui, r.margin, col);
                egui::Frame::new()
                    .fill(col.gamma_multiply(0.22))
                    .stroke(egui::Stroke::new(1.0_f32, col))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(RichText::new(r.status.label()).small().strong().color(col));
                    });
                ui.end_row();
                if clicked {
                    jump = Some(r.constraint.clone());
                }
            }
        });
    jump
}

#[cfg(test)]
mod class_tests {
    #[test]
    fn an_example_without_a_draft_still_names_its_class() {
        let p = acd_core::Project::from_toml(include_str!("../../../examples/class_light.toml"))
            .unwrap();
        assert!(p.draft.is_none());
        assert_eq!(super::project_class(&p), Some("light"));
    }
}
