//! Requirements tab: browse the bundled requirements library (`acd-requirements`) with every
//! requirement's wording, values, basis, source paragraph and page, the rules it follows, and the
//! constraint of the sizing model it maps to (with a marker when the open project has one).
//!
//! Nothing here changes the project; applying a set is done from the Editor ("Requirements sets").

use crate::Ctx;
use acd_core::constraints::{Constraint, ConstraintKind};
use acd_requirements::{Basis, Citation, Library, Param, Requirement};
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Requirements,
    Definitions,
    Typical,
    Sources,
}

pub struct State {
    lib: Option<Library>,
    load_error: Option<String>,
    class: String,
    filter: String,
    view: View,
}

impl Default for State {
    fn default() -> Self {
        let (lib, load_error) = match Library::bundled() {
            Ok(l) => (Some(l), None),
            Err(e) => (None, Some(e.to_string())),
        };
        State {
            lib,
            load_error,
            class: "fighter".into(),
            filter: String::new(),
            view: View::Requirements,
        }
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

pub fn show(state: &mut State, ui: &mut egui::Ui, ctx: &Ctx) {
    let Some(lib) = state.lib.as_ref() else {
        ui.label(
            RichText::new(format!(
                "The requirements library could not be loaded: {}",
                state.load_error.as_deref().unwrap_or("unknown error")
            ))
            .color(Color32::from_rgb(225, 87, 89)),
        );
        return;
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
            .map_or(state.class.as_str(), |c| c.label.as_str())
            .to_string();
        egui::ComboBox::from_id_salt("rq_class")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for c in &lib.classes {
                    ui.selectable_value(&mut state.class, c.id.clone(), &c.label);
                }
            });
        ui.separator();
        for (v, l) in [
            (View::Requirements, "Requirements"),
            (View::Definitions, "Definitions"),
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
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match state.view {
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
}
