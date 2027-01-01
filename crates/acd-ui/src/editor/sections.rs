//! The collapsible cards of the editor. Each function edits the project in place and returns
//! whether anything changed.

use super::fields::{
    count, mach_or_speed, num, opt_num, opt_num_note, row, Cx, Rule, Spec, AMBER, RED, U,
};
use crate::help;
use acd_core::constraints::{Constraint, ConstraintKind, StallConfig};
use acd_core::layout::{self, LayoutKind, LiftSystem};
use acd_core::mission::{fuel_fraction, Segment};
use acd_core::propulsion::{PropLapse, Propulsion};
use acd_core::units::{Dim, Qty};
use acd_core::weights::{FittedClass, RaymerClass, RoskamClass, TransportGeometry, WeightModel};
use acd_core::{Method, Project};
use eframe::egui::{self, Color32, RichText, Sense, TextEdit, Ui};

const LEN: U = U::Dim(Dim::Length);
const SPD: U = U::Dim(Dim::Speed);

fn spec(unit: U, rule: Rule) -> Spec {
    Spec::new(unit, rule)
}

/// Collapsible card with a one-line summary beside the title.
pub fn card(
    ui: &mut Ui,
    id: &str,
    title: &str,
    summary: &str,
    open: bool,
    add: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    let mut changed = false;
    // Screenshot aid: ACD_ED_OPEN=<card id> (for example sec_layout) starts that card open.
    let open = open || std::env::var("ACD_ED_OPEN").is_ok_and(|v| v == id);
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut job = egui::text::LayoutJob::default();
            job.append(
                title,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(15.0),
                    color: ui.visuals().strong_text_color(),
                    ..Default::default()
                },
            );
            if !summary.is_empty() {
                job.append(
                    &format!("    {summary}"),
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(12.0),
                        color: ui.visuals().weak_text_color(),
                        ..Default::default()
                    },
                );
            }
            let mut header = egui::CollapsingHeader::new(job)
                .id_salt(id)
                .default_open(open);
            // The palette asked for a field: open every section until its row is found.
            if crate::focus::searching(ui.ctx()) {
                header = header.open(Some(true));
            }
            let r = header.show(ui, |ui| {
                ui.add_space(2.0);
                add(ui)
            });
            changed = r.body_returned.unwrap_or(false);
        });
    ui.add_space(6.0);
    changed
}

fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([14.0, 5.0])
        .min_col_width(150.0)
        .show(ui, add);
}

fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text.into()).weak().small()).wrap());
}

/// Small enum picker; returns true when the selection changed.
fn pick<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    cur: &mut T,
    items: &[(T, &str)],
    width: f32,
) -> bool {
    let label = items
        .iter()
        .find(|(v, _)| v == cur)
        .map_or("?", |(_, l)| *l);
    let before = *cur;
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(label)
        .show_ui(ui, |ui| {
            for (v, l) in items {
                ui.selectable_value(cur, *v, *l);
            }
        });
    *cur != before
}

// ---------------------------------------------------------------- project

pub fn project_card(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut ch = false;
    card(ui, "sec_project", "Project", &p.name.clone(), true, |ui| {
        grid(ui, "g_project", |ui| {
            ch |= row(ui, "Name", "project.name", |ui| {
                crate::controls::underlined(ui, |ui| {
                    ui.add(
                        TextEdit::singleline(&mut p.name)
                            .desired_width(280.0)
                            .frame(false),
                    )
                })
                .changed()
            });
            ch |= row(ui, "Objective", "project.objective", |ui| {
                use acd_core::sizing::Objective::*;
                pick(
                    ui,
                    "obj",
                    &mut p.objective,
                    &[
                        (TakeoffWeight, "Takeoff weight"),
                        (EmptyWeight, "Empty weight"),
                        (FuelWeight, "Fuel weight"),
                    ],
                    160.0,
                )
            });
            ch |= row(ui, "Method", "project.method", |ui| {
                pick(
                    ui,
                    "meth",
                    &mut p.method,
                    &Method::ALL.map(|m| (m, m.label())),
                    160.0,
                )
            });
        });
        ui.add(egui::Label::new(RichText::new(p.method.citation()).weak().small()).wrap());
        ch |= target_rows(ui, cx, p);
        ch |= marking_rows(ui, p);
        ch
    });
    ch
}

/// The `[targets]` the tracked measures are judged against; the table is dropped when none is set.
fn target_rows(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut t = p.targets.clone().unwrap_or_default();
    let mut max_w0 = t.max_takeoff_mass.map(|x| x.0);
    let mut max_empty = t.max_empty_mass.map(|x| x.0);
    let mut min_range = t.min_range.map(|x| x.0);
    let mut max_cost = t.max_unit_cost;
    let mass = spec(U::Dim(Dim::Mass), Rule::Pos);
    let mut ch = false;
    ui.add_space(6.0);
    grid(ui, "g_targets", |ui| {
        for (label, path, v, default, s) in [
            (
                "Max takeoff mass",
                "/targets/max_takeoff_mass",
                &mut max_w0,
                10_000.0,
                mass,
            ),
            (
                "Max empty mass",
                "/targets/max_empty_mass",
                &mut max_empty,
                5_000.0,
                mass,
            ),
            (
                "Min cruise range",
                "/targets/min_range",
                &mut min_range,
                1_000_000.0,
                spec(U::Range, Rule::Pos),
            ),
            (
                "Max cost per aircraft",
                "/targets/max_unit_cost",
                &mut max_cost,
                10_000_000.0,
                spec(U::Label("USD"), Rule::Pos),
            ),
        ] {
            ch |= row(ui, label, "project.targets", |ui| {
                opt_num_note(ui, cx, path, v, default, s, Some("no target"))
            });
        }
    });
    if ch {
        t.max_takeoff_mass = max_w0.map(acd_core::units::Qty);
        t.max_empty_mass = max_empty.map(acd_core::units::Qty);
        t.min_range = min_range.map(acd_core::units::Qty);
        t.max_unit_cost = max_cost;
        p.targets = (t != Default::default()).then_some(t);
    }
    ch
}

/// The `[marking]` text printed on every exported report; the table is dropped when all are empty.
fn marking_rows(ui: &mut Ui, p: &mut Project) -> bool {
    let mut m = p.marking.clone().unwrap_or_default();
    let mut ch = false;
    ui.add_space(6.0);
    grid(ui, "g_marking", |ui| {
        for (label, text) in [
            ("Banner", &mut m.banner),
            ("Distribution", &mut m.distribution),
            ("Export control", &mut m.export_control),
        ] {
            ch |= row(ui, label, "project.marking", |ui| {
                crate::controls::underlined(ui, |ui| {
                    ui.add(TextEdit::singleline(text).desired_width(280.0).frame(false))
                })
                .changed()
            });
        }
    });
    if ch {
        p.marking = (m != Default::default()).then_some(m);
    }
    ch
}

// ------------------------------------------------------------------- aero

pub fn aero(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let a = &p.aero;
    let sum = format!(
        "CD0 {:.4} · K1 {:.3} · CLmax {:.2} / {:.2} / {:.2}",
        a.cd0, a.k1, a.cl_max_clean, a.cl_max_takeoff, a.cl_max_landing
    );
    card(ui, "sec_aero", "Aerodynamics", &sum, true, |ui| {
        let a = &mut p.aero;
        let mut ch = false;
        grid(ui, "g_aero", |ui| {
            ch |= row(ui, "CD0 (zero-lift drag)", "aero.cd0", |ui| {
                num(
                    ui,
                    cx,
                    "/aero/cd0",
                    &mut a.cd0,
                    spec(U::None, Rule::Pos).typ(0.005, 0.08),
                )
            });
            ch |= row(ui, "K1 (induced drag)", "aero.k1", |ui| {
                num(
                    ui,
                    cx,
                    "/aero/k1",
                    &mut a.k1,
                    spec(U::None, Rule::Pos).typ(0.02, 0.25),
                )
            });
            ch |= row(ui, "K2 (polar offset)", "aero.k2", |ui| {
                num(
                    ui,
                    cx,
                    "/aero/k2",
                    &mut a.k2,
                    spec(U::None, Rule::Any).typ(-0.05, 0.05),
                )
            });
            ch |= row(ui, "CLmax clean", "aero.cl_max_clean", |ui| {
                num(
                    ui,
                    cx,
                    "/aero/cl_max_clean",
                    &mut a.cl_max_clean,
                    spec(U::None, Rule::Pos).typ(0.8, 2.2),
                )
            });
            ch |= row(ui, "CLmax takeoff", "aero.cl_max_takeoff", |ui| {
                num(
                    ui,
                    cx,
                    "/aero/cl_max_takeoff",
                    &mut a.cl_max_takeoff,
                    spec(U::None, Rule::Pos).typ(1.0, 3.2),
                )
            });
            ch |= row(ui, "CLmax landing", "aero.cl_max_landing", |ui| {
                num(
                    ui,
                    cx,
                    "/aero/cl_max_landing",
                    &mut a.cl_max_landing,
                    spec(U::None, Rule::Pos).typ(1.2, 4.5),
                )
            });
            ch |= row(
                ui,
                "ΔCD0 takeoff (flaps, gear)",
                "aero.delta_cd0_takeoff",
                |ui| {
                    num(
                        ui,
                        cx,
                        "/aero/delta_cd0_takeoff",
                        &mut a.delta_cd0_takeoff,
                        spec(U::None, Rule::NonNeg).typ(0.0, 0.05),
                    )
                },
            );
        });
        if a.cd0 > 0.0 && a.k1 > 0.0 {
            let ld = 0.5 / (a.cd0 * a.k1).sqrt();
            let cl = (a.cd0 / a.k1).sqrt();
            hint(
                ui,
                format!(
                    "Derived: (L/D)max = {ld:.1} at CL = {cl:.2} (parabolic polar, K2 ignored)."
                ),
            );
        }
        if a.cl_max_takeoff < a.cl_max_clean || a.cl_max_landing < a.cl_max_takeoff {
            ui.label(
                RichText::new("Flaps usually raise CLmax: expect clean < takeoff < landing.")
                    .small()
                    .color(AMBER),
            );
        }
        ch
    })
}

// ------------------------------------------------------------- propulsion

fn prop_kind(p: &Propulsion) -> usize {
    match p {
        Propulsion::HighBypass { .. } => 0,
        Propulsion::LowBypassDry { .. } => 1,
        Propulsion::LowBypassMax { .. } => 2,
        Propulsion::Turbojet { .. } => 3,
        Propulsion::Propeller { .. } => 4,
    }
}
const PROP_KINDS: [&str; 5] = [
    "High-bypass turbofan",
    "Low-bypass turbofan, dry",
    "Low-bypass turbofan, afterburning",
    "Turbojet",
    "Propeller",
];

fn tr_of(p: &Propulsion) -> f64 {
    match p {
        Propulsion::HighBypass { throttle_ratio, .. }
        | Propulsion::LowBypassDry { throttle_ratio, .. }
        | Propulsion::LowBypassMax { throttle_ratio, .. }
        | Propulsion::Turbojet { throttle_ratio, .. } => *throttle_ratio,
        Propulsion::Propeller { .. } => 1.0,
    }
}

/// Catalog engine picker: report-only, shows the engines that suit the chosen engine type.
fn catalog_engine_picker(ui: &mut Ui, p: &mut Project) -> bool {
    let options = acd_core::engine_catalog::compatible(&p.propulsion);
    let current = p.propulsion.engine_id().map(str::to_string);
    let text = match &current {
        None => "None (rubber engine, no catalog match)".to_string(),
        Some(id) => acd_core::engine_catalog::find(id).map_or(id.clone(), |e| e.name.clone()),
    };
    let mut pick = current.clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        crate::help::labelled(ui, "Catalog engine", "propulsion.engine");
        egui::ComboBox::from_id_salt("catalog_engine")
            .width(260.0)
            .selected_text(text)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, None, "None (rubber engine, no catalog match)");
                for e in &options {
                    ui.selectable_value(&mut pick, Some(e.id.clone()), &e.name);
                }
            });
    });
    if pick != current {
        *p.propulsion.engine_mut() = pick;
        true
    } else {
        false
    }
}

pub fn propulsion(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let sum = format!(
        "{} · sizing axis {}",
        PROP_KINDS[prop_kind(&p.propulsion)],
        p.propulsion.axis_label()
    );
    card(ui, "sec_prop", "Propulsion", &sum, true, |ui| {
        let mut ch = false;
        grid(ui, "g_prop", |ui| {
            ch |= row(ui, "Engine type", "prop.kind", |ui| {
                let mut k = prop_kind(&p.propulsion);
                let before = k;
                egui::ComboBox::from_id_salt("pk")
                    .width(230.0)
                    .selected_text(PROP_KINDS[k])
                    .show_ui(ui, |ui| {
                        for (i, l) in PROP_KINDS.iter().enumerate() {
                            ui.selectable_value(&mut k, i, *l);
                        }
                    });
                if k != before {
                    let tr = tr_of(&p.propulsion);
                    p.propulsion = match k {
                        0 => Propulsion::HighBypass {
                            throttle_ratio: if before < 4 { tr } else { 1.07 },
                            engine: None,
                        },
                        1 => Propulsion::LowBypassDry {
                            throttle_ratio: if before < 4 { tr } else { 1.0 },
                            engine: None,
                        },
                        2 => Propulsion::LowBypassMax {
                            throttle_ratio: if before < 4 { tr } else { 1.0 },
                            engine: None,
                        },
                        3 => Propulsion::Turbojet {
                            throttle_ratio: if before < 4 { tr } else { 1.0 },
                            military: false,
                            engine: None,
                        },
                        _ => Propulsion::Propeller {
                            eta: 0.8,
                            lapse: PropLapse::Piston,
                            eta_curve: vec![],
                            engine: None,
                        },
                    };
                }
                k != before
            });
            match &mut p.propulsion {
                Propulsion::Propeller { eta, lapse, .. } => {
                    ch |= row(ui, "Propeller efficiency η", "prop.eta", |ui| {
                        num(
                            ui,
                            cx,
                            "/propulsion/eta",
                            eta,
                            spec(U::None, Rule::Frac).typ(0.5, 0.92),
                        )
                    });
                    ch |= row(ui, "Power lapse", "prop.lapse", |ui| {
                        pick(
                            ui,
                            "lapse",
                            lapse,
                            &[
                                (PropLapse::Piston, "Piston (naturally aspirated)"),
                                (PropLapse::PressureRatio, "Turboprop (pressure ratio)"),
                            ],
                            230.0,
                        )
                    });
                }
                Propulsion::Turbojet {
                    throttle_ratio,
                    military,
                    ..
                } => {
                    ch |= row(ui, "Throttle ratio", "prop.throttle_ratio", |ui| {
                        num(
                            ui,
                            cx,
                            "/propulsion/throttle_ratio",
                            throttle_ratio,
                            spec(U::None, Rule::Pos).typ(0.7, 1.4),
                        )
                    });
                    ch |= row(ui, "Military (dry) power", "prop.military", |ui| {
                        ui.checkbox(military, "dry thrust instead of afterburning")
                            .changed()
                    });
                }
                Propulsion::HighBypass { throttle_ratio, .. }
                | Propulsion::LowBypassDry { throttle_ratio, .. }
                | Propulsion::LowBypassMax { throttle_ratio, .. } => {
                    ch |= row(ui, "Throttle ratio", "prop.throttle_ratio", |ui| {
                        num(
                            ui,
                            cx,
                            "/propulsion/throttle_ratio",
                            throttle_ratio,
                            spec(U::None, Rule::Pos).typ(0.7, 1.4),
                        )
                    });
                }
            }
        });
        ch |= catalog_engine_picker(ui, p);
        hint(
            ui,
            format!("Lapse α (installed / sea-level static): {:.2} at SL static · {:.2} at 36 000 ft, M 0.8", p.propulsion.alpha(0.0, 0.0), p.propulsion.alpha(10_972.0, 0.8)),
        );
        ch
    })
}

// ----------------------------------------------------------------- masses

/// The unit of the loading axis: a power loading for propellers, the plain ratio T/W otherwise.
fn loading_unit(p: &Project) -> U {
    if p.propulsion.is_propeller() {
        U::PowerLoading
    } else {
        U::None
    }
}

pub fn masses(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let sum = format!("payload {}", cx.sys.fmt(Dim::Mass, p.masses.payload.0));
    let p_prop = p.propulsion.is_propeller();
    let engine_unit = match (p_prop, cx.sys) {
        (true, acd_core::units::UnitSystem::Si) => "W/N",
        (true, acd_core::units::UnitSystem::Imperial) => "hp/lbf",
        (false, _) => "T/W",
    };
    card(ui, "sec_masses", "Masses", &sum, true, |ui| {
        let m = &mut p.masses;
        let mut ch = false;
        grid(ui, "g_mass", |ui| {
            ch |= row(ui, "Payload + crew", "mass.payload", |ui| {
                num(
                    ui,
                    cx,
                    "/masses/payload",
                    &mut m.payload.0,
                    spec(U::Dim(Dim::Mass), Rule::NonNeg),
                )
            });
            ch |= row(ui, "Fixed fraction (of W0)", "mass.fixed_fraction", |ui| {
                num(
                    ui,
                    cx,
                    "/masses/fixed_fraction",
                    &mut m.fixed_fraction,
                    spec(U::None, Rule::NonNeg).typ(0.05, 0.45),
                )
            });
            ch |= row(ui, "Wing mass per area", "mass.wing_mass_per_area", |ui| {
                num(
                    ui,
                    cx,
                    "/masses/wing_mass_per_area",
                    &mut m.wing_mass_per_area,
                    spec(U::MassPerArea, Rule::NonNeg).typ(5.0, 120.0),
                )
            });
            ch |= row(
                ui,
                &format!("Engine specific ({engine_unit})"),
                "mass.engine_specific",
                |ui| {
                    num(
                        ui,
                        cx,
                        "/masses/engine_specific",
                        &mut m.engine_specific,
                        if p_prop {
                            spec(U::PowerLoading, Rule::Pos).typ(30.0, 500.0)
                        } else {
                            spec(U::None, Rule::Pos).typ(0.5, 30.0)
                        },
                    )
                },
            );
            ch |= row(
                ui,
                "Fuel reserve factor",
                "mass.fuel_reserve_factor",
                |ui| {
                    num(
                        ui,
                        cx,
                        "/masses/fuel_reserve_factor",
                        &mut m.fuel_reserve_factor,
                        spec(U::None, Rule::Min(1.0)).typ(1.0, 1.3),
                    )
                },
            );
        });
        ch
    })
}

// ---------------------------------------------------------------- mission

enum Act {
    Up(usize),
    Down(usize),
    Dup(usize),
    Del(usize),
    Move(usize, usize),
}

fn apply_act<T: Clone>(v: &mut Vec<T>, a: Act) -> bool {
    match a {
        Act::Up(i) if i > 0 => v.swap(i, i - 1),
        Act::Down(i) if i + 1 < v.len() => v.swap(i, i + 1),
        Act::Dup(i) => {
            let c = v[i].clone();
            v.insert(i + 1, c);
        }
        Act::Del(i) => {
            v.remove(i);
        }
        Act::Move(from, to) if from != to && from < v.len() && to < v.len() => {
            let x = v.remove(from);
            v.insert(to, x);
        }
        _ => return false,
    }
    true
}

fn row_buttons(ui: &mut Ui, i: usize, n: usize) -> Option<Act> {
    let mut act = None;
    if ui.small_button("Del").on_hover_text("Remove").clicked() {
        act = Some(Act::Del(i));
    }
    if ui.small_button("Dup").on_hover_text("Duplicate").clicked() {
        act = Some(Act::Dup(i));
    }
    if ui
        .add_enabled(i + 1 < n, egui::Button::new("Dn").small())
        .on_hover_text("Move down")
        .clicked()
    {
        act = Some(Act::Down(i));
    }
    if ui
        .add_enabled(i > 0, egui::Button::new("Up").small())
        .on_hover_text("Move up")
        .clicked()
    {
        act = Some(Act::Up(i));
    }
    act
}

fn seg_name(s: &mut Segment) -> &mut String {
    match s {
        Segment::Fixed { name, .. }
        | Segment::Cruise { name, .. }
        | Segment::Loiter { name, .. }
        | Segment::Climb { name, .. }
        | Segment::Combat { name, .. }
        | Segment::Hover { name, .. } => name,
    }
}

const SEG_COLORS: [Color32; 6] = [
    Color32::from_rgb(120, 130, 150),
    Color32::from_rgb(70, 150, 220),
    Color32::from_rgb(230, 150, 60),
    Color32::from_rgb(90, 180, 120),
    Color32::from_rgb(220, 80, 80),
    Color32::from_rgb(170, 110, 210),
];

fn seg_kind(s: &Segment) -> (&'static str, usize) {
    match s {
        Segment::Fixed { .. } => ("fixed", 0),
        Segment::Cruise { .. } => ("cruise", 1),
        Segment::Loiter { .. } => ("loiter", 2),
        Segment::Climb { .. } => ("climb", 3),
        Segment::Combat { .. } => ("combat", 4),
        Segment::Hover { .. } => ("hover", 5),
    }
}

/// Palette presets: (label, segment). Fixed fractions follow Raymer Eqs. 6.8 and Table 6.1.
fn seg_presets() -> Vec<(&'static str, Segment)> {
    let sfc = |x: f64| Qty(x / 3600.0);
    vec![
        (
            "Takeoff",
            Segment::Fixed {
                name: "Warm-up, taxi, takeoff".into(),
                fraction: 0.97,
            },
        ),
        (
            "Climb",
            Segment::Climb {
                name: "Climb and accelerate".into(),
                mach: 0.8,
            },
        ),
        (
            "Cruise",
            Segment::Cruise {
                name: "Cruise".into(),
                range: Qty(500_000.0),
                altitude: Qty(10_000.0),
                mach: Some(0.8),
                speed: None,
                sfc: sfc(0.6),
            },
        ),
        (
            "Loiter",
            Segment::Loiter {
                name: "Loiter".into(),
                endurance: Qty(1800.0),
                sfc: sfc(0.6),
                propeller: None,
            },
        ),
        (
            "Combat",
            Segment::Combat {
                name: "Combat".into(),
                duration: Qty(120.0),
                thrust_ratio: 0.8,
                sfc: sfc(1.8),
            },
        ),
        (
            "Hover",
            Segment::Hover {
                name: "Hover".into(),
                duration: Qty(60.0),
                thrust_ratio: 1.0,
                sfc: sfc(0.5),
            },
        ),
        (
            "Descent",
            Segment::Fixed {
                name: "Descent".into(),
                fraction: 0.99,
            },
        ),
        (
            "Landing",
            Segment::Fixed {
                name: "Landing, taxi, shutdown".into(),
                fraction: 0.995,
            },
        ),
    ]
}

/// Schematic altitude-versus-segment profile: each segment gets equal width, cruise and loiter
/// set the altitude, climb ramps to the next level, descent and landing ramp down.
fn profile_plot(ui: &mut Ui, segs: &[Segment]) {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
    if segs.is_empty() {
        return;
    }
    let alts: Vec<Option<f64>> = segs
        .iter()
        .map(|s| match s {
            Segment::Cruise { altitude, .. } => Some(altitude.0),
            _ => None,
        })
        .collect();
    let top = alts.iter().flatten().cloned().fold(1000.0_f64, f64::max);
    let w = rect.width() / segs.len() as f32;
    let y = |a: f64| rect.bottom() - 6.0 - (rect.height() - 14.0) * (a / top) as f32;
    let mut cur = 0.0;
    let hover = resp.hover_pos();
    let mut tip = None;
    for (i, s) in segs.iter().enumerate() {
        let next_alt = alts[i + 1..]
            .iter()
            .flatten()
            .next()
            .copied()
            .unwrap_or(cur);
        let (a0, a1) = match s {
            Segment::Climb { .. } => (cur, next_alt),
            Segment::Cruise { altitude, .. } => (altitude.0, altitude.0),
            Segment::Fixed { name, .. } => {
                let n = name.to_lowercase();
                if n.contains("descent") {
                    (cur, 0.0)
                } else if n.contains("landing") {
                    (0.0, 0.0)
                } else {
                    (cur, cur)
                }
            }
            _ => (cur, cur),
        };
        cur = a1;
        let k = seg_kind(s).1;
        let r = egui::Rect::from_min_max(
            egui::pos2(rect.left() + w * i as f32, rect.top()),
            egui::pos2(rect.left() + w * (i + 1) as f32, rect.bottom()),
        );
        painter.line_segment(
            [egui::pos2(r.left(), y(a0)), egui::pos2(r.right(), y(a1))],
            egui::Stroke::new(3.0_f32, SEG_COLORS[k]),
        );
        if hover.is_some_and(|h| r.contains(h)) {
            painter.rect_filled(r, 0.0, SEG_COLORS[k].gamma_multiply(0.15));
            let mut n = s.clone();
            tip = Some(format!("{} ({})", seg_name(&mut n), seg_kind(s).0));
        }
    }
    if let Some(t) = tip {
        resp.on_hover_text(t);
    }
}

pub fn mission(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    // Evaluate at the sweep midpoint: the editor does not know the solved design point.
    let aero = p.layout.resolve(&p.propulsion).apply_aero(&p.aero);
    let ws = 0.5 * (p.sweep.ws_min.0 + p.sweep.ws_max.0);
    let res = fuel_fraction(&p.mission, &aero, ws, p.masses.fuel_reserve_factor);
    let sum = format!(
        "{} segments · fuel fraction {:.3}",
        p.mission.len(),
        res.fuel_fraction
    );
    card(ui, "sec_mission", "Mission", &sum, true, |ui| {
        let mut ch = false;
        let mut act = None;
        let n = p.mission.len();
        let sys = cx.sys;
        for (i, s) in p.mission.iter_mut().enumerate() {
            ui.push_id(("seg", i), |ui| {
                let (_, dropped) = ui.dnd_drop_zone::<usize, _>(
                    egui::Frame::new()
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .corner_radius(4.0)
                        .inner_margin(6.0),
                    |ui| {
                        let bi = cx
                            .base
                            .get("mission")
                            .and_then(|m| m.as_array())
                            .and_then(|a| {
                                a.iter().position(|o| {
                                    o.get("name").and_then(|n| n.as_str())
                                        == Some(seg_name(s).as_str())
                                })
                            })
                            .unwrap_or(usize::MAX);
                        let pfx = format!("/mission/{bi}");
                        ui.horizontal(|ui| {
                            let (tag, k) = seg_kind(s);
                            let handle = ui
                                .dnd_drag_source(egui::Id::new(("seg_drag", i)), i, |ui| {
                                    ui.label(RichText::new("::").monospace().strong())
                                })
                                .response;
                            handle.on_hover_text("Drag to reorder");
                            ui.label(
                                RichText::new(format!("{}  {tag}", i + 1))
                                    .color(SEG_COLORS[k])
                                    .strong(),
                            );
                            ch |= ui
                                .add(TextEdit::singleline(seg_name(s)).desired_width(170.0))
                                .changed();
                            if let Some(r) = res.segments.get(i) {
                                let ld = r
                                    .l_over_d
                                    .map(|l| format!(" · L/D {l:.1}"))
                                    .unwrap_or_default();
                                ui.label(
                                    RichText::new(format!("W ratio {:.4}{ld}", r.fraction))
                                        .weak()
                                        .small(),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| act = act.take().or(row_buttons(ui, i, n)),
                            );
                        });
                        ui.horizontal_wrapped(|ui| match s {
                            Segment::Fixed { fraction, .. } => {
                                help::labelled(ui, "W_end/W_start", "mission.fixed_fraction");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/fraction"),
                                    fraction,
                                    spec(U::None, Rule::Frac).typ(0.9, 1.0),
                                );
                            }
                            Segment::Cruise {
                                range,
                                altitude,
                                mach,
                                speed,
                                sfc,
                                ..
                            } => {
                                help::labelled(ui, "Range", "mission.range");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/range"),
                                    &mut range.0,
                                    spec(U::Range, Rule::NonNeg),
                                );
                                help::labelled(ui, "Altitude", "mission.altitude");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/altitude"),
                                    &mut altitude.0,
                                    spec(LEN, Rule::Any),
                                );
                                ch |= mach_or_speed(ui, cx, &pfx, altitude.0, mach, speed);
                                help::labelled(ui, "SFC", "mission.sfc");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/sfc"),
                                    &mut sfc.0,
                                    spec(U::Dim(Dim::Sfc), Rule::NonNeg)
                                        .typ(0.01 / 3600.0, 2.0 / 3600.0),
                                );
                            }
                            Segment::Climb { mach, .. } => {
                                help::labelled(ui, "Final Mach", "mission.climb");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/mach"),
                                    mach,
                                    spec(U::None, Rule::Pos).typ(0.3, 2.0),
                                );
                            }
                            Segment::Combat {
                                duration,
                                thrust_ratio,
                                sfc,
                                ..
                            }
                            | Segment::Hover {
                                duration,
                                thrust_ratio,
                                sfc,
                                ..
                            } => {
                                help::labelled(ui, "Duration", "mission.combat");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/duration"),
                                    &mut duration.0,
                                    spec(U::Dim(Dim::Time), Rule::NonNeg),
                                );
                                help::labelled(ui, "T/W", "mission.combat");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/thrust_ratio"),
                                    thrust_ratio,
                                    spec(U::None, Rule::Pos).typ(0.3, 1.5),
                                );
                                help::labelled(ui, "SFC", "mission.sfc");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/sfc"),
                                    &mut sfc.0,
                                    spec(U::Dim(Dim::Sfc), Rule::NonNeg)
                                        .typ(0.01 / 3600.0, 2.0 / 3600.0),
                                );
                            }
                            Segment::Loiter { endurance, sfc, .. } => {
                                help::labelled(ui, "Endurance", "mission.endurance");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/endurance"),
                                    &mut endurance.0,
                                    spec(U::Dim(Dim::Time), Rule::NonNeg),
                                );
                                help::labelled(ui, "SFC", "mission.sfc");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("{pfx}/sfc"),
                                    &mut sfc.0,
                                    spec(U::Dim(Dim::Sfc), Rule::NonNeg)
                                        .typ(0.01 / 3600.0, 2.0 / 3600.0),
                                );
                            }
                        });
                    },
                );
                if let Some(from) = dropped {
                    act = act.take().or(Some(Act::Move(*from, i)));
                }
            });
            ui.add_space(3.0);
        }
        if let Some(a) = act {
            ch |= apply_act(&mut p.mission, a);
        }
        ui.horizontal(|ui| {
            ui.label("Add segment:");
            for (label, mut seg) in seg_presets() {
                let c = SEG_COLORS[seg_kind(&seg).1];
                if ui
                    .add(egui::Button::new(RichText::new(label).color(c)).small())
                    .clicked()
                {
                    if let Segment::Loiter { propeller, .. } = &mut seg {
                        // A propeller loiter flies at 0.866 (L/D)max (Raymer p. 41).
                        *propeller = Some(p.propulsion.is_propeller());
                    }
                    p.mission.push(seg);
                    ch = true;
                }
            }
            help::tip(ui, "mission.segments");
        });
        // Live totals and a bar showing where the fuel goes.
        ui.add_space(4.0);
        profile_plot(ui, &p.mission);
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!(
                "Fuel fraction {:.3} (burn {:.3} × reserve {:.2}) · end/start weight {:.3} · evaluated at W/S = {}",
                res.fuel_fraction,
                1.0 - res.end_fraction,
                p.masses.fuel_reserve_factor,
                res.end_fraction,
                cx.sys.fmt(Dim::WingLoading, ws)
            ))
            .strong(),
        );
        fuel_bar(ui, &res, sys);
        ch
    })
}

fn fuel_bar(
    ui: &mut Ui,
    res: &acd_core::mission::MissionResult,
    _sys: acd_core::units::UnitSystem,
) {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), Sense::hover());
    let total = (1.0 - res.end_fraction).max(1e-9);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
    let mut beta = 1.0;
    let mut x = rect.left();
    let hover = resp.hover_pos();
    let mut tip = None;
    for (i, s) in res.segments.iter().enumerate() {
        let burn = beta * (1.0 - s.fraction);
        beta *= s.fraction;
        if burn <= 0.0 {
            continue;
        }
        let w = rect.width() * (burn / total) as f32;
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height()));
        let shade = [0.8, 1.0][i % 2];
        let c = SEG_COLORS[if s.l_over_d.is_none() {
            0
        } else if s.name.to_lowercase().contains("loiter") {
            2
        } else {
            1
        }]
        .gamma_multiply(shade);
        painter.rect_filled(r.shrink2(egui::vec2(0.5, 0.0)), 0.0, c);
        if hover.is_some_and(|h| r.contains(h)) {
            tip = Some(format!(
                "{}: {:.1}% of the fuel",
                s.name,
                100.0 * burn / total
            ));
        }
        x += w;
    }
    if let Some(t) = tip {
        resp.on_hover_text(t);
    }
}

// ------------------------------------------------------------ constraints

const KINDS: [(&str, &str); 10] = [
    ("Cruise", "constraint.cruise"),
    ("Turn", "constraint.turn"),
    ("Climb", "constraint.climb"),
    ("Specific excess power", "constraint.ps"),
    ("Takeoff roll", "constraint.takeoff_roll"),
    ("Landing roll", "constraint.landing_roll"),
    ("Stall speed", "constraint.stall"),
    ("Climb gradient (FAR)", "constraint.climb_gradient"),
    ("Balanced field (FAR)", "constraint.balanced_field"),
    ("", ""),
];

fn kind_index(k: &ConstraintKind) -> usize {
    match k {
        ConstraintKind::Cruise { .. } => 0,
        ConstraintKind::Turn { .. } => 1,
        ConstraintKind::Climb { .. } => 2,
        ConstraintKind::SpecificExcessPower { .. } => 3,
        ConstraintKind::TakeoffRoll { .. } => 4,
        ConstraintKind::LandingRoll { .. } => 5,
        ConstraintKind::Stall { .. } => 6,
        ConstraintKind::ClimbGradient { .. } => 7,
        ConstraintKind::BalancedField { .. } => 8,
    }
}

pub fn new_constraint(kind: usize, n: usize) -> Constraint {
    let k = match kind {
        0 => ConstraintKind::Cruise {
            altitude: Qty(10_000.0),
            mach: Some(0.8),
            speed: None,
        },
        1 => ConstraintKind::Turn {
            altitude: Qty(3_000.0),
            mach: Some(0.7),
            speed: None,
            n: 3.0,
        },
        2 => ConstraintKind::Climb {
            altitude: Qty(0.0),
            mach: None,
            speed: Some(Qty(100.0)),
            rate: Qty(5.08),
        },
        3 => ConstraintKind::SpecificExcessPower {
            altitude: Qty(3_000.0),
            mach: Some(0.9),
            speed: None,
            n: 1.0,
            ps: Qty(30.0),
        },
        4 => ConstraintKind::TakeoffRoll {
            altitude: Qty(0.0),
            distance: Qty(1_500.0),
            mu: 0.04,
            liftoff_speed_factor: 1.2,
            rotation_time: 3.0,
            obstacle_height: None,
        },
        5 => ConstraintKind::LandingRoll {
            altitude: Qty(0.0),
            distance: Qty(1_200.0),
            decel_g: 0.4,
            touchdown_speed_factor: 1.15,
            model: Default::default(),
            free_roll_time: 3.0,
            braking_mu: 0.4,
            reverse_thrust: 0.0,
            chute_cd: 0.0,
        },
        6 => ConstraintKind::Stall {
            altitude: Qty(0.0),
            speed: Qty(55.0),
            configuration: StallConfig::Landing,
        },
        7 => ConstraintKind::ClimbGradient {
            altitude: Qty(0.0),
            gradient: 0.024,
            speed_factor: 1.2,
            configuration: StallConfig::Takeoff,
            stall_rate_coefficient: None,
        },
        _ => ConstraintKind::BalancedField {
            altitude: Qty(0.0),
            distance: Qty(2_500.0),
            engines: 2,
            v2_speed_factor: 1.2,
            run_factor: 0.85,
        },
    };
    Constraint {
        name: format!("{} {}", KINDS[kind].0, n + 1),
        kind: k,
        beta: 1.0,
        cdr: 0.0,
        delta_isa: 0.0,
        enabled: true,
        thrust_factor: 1.0,
        engines_total: None,
    }
}

fn summary(c: &Constraint, cx: &Cx) -> String {
    let s = cx.sys;
    let alt = |a: f64| s.fmt(Dim::Length, a).replace(".0 ", " ");
    let ms = |_a: f64, m: &Option<f64>, v: &Option<acd_core::units::Speed>| match (m, v) {
        (Some(m), _) => format!("M {m:.2}"),
        (None, Some(v)) => s.fmt(Dim::Speed, v.0),
        _ => String::new(),
    };
    match &c.kind {
        ConstraintKind::Cruise {
            altitude,
            mach,
            speed,
        } => format!("{} · {}", alt(altitude.0), ms(altitude.0, mach, speed)),
        ConstraintKind::Turn {
            altitude,
            mach,
            speed,
            n,
        } => format!(
            "{} · {} · n {n}",
            alt(altitude.0),
            ms(altitude.0, mach, speed)
        ),
        ConstraintKind::Climb {
            altitude,
            mach,
            speed,
            rate,
        } => {
            format!(
                "{} · {} · {} {}",
                alt(altitude.0),
                ms(altitude.0, mach, speed),
                super::fields::format_sig(super::fields::to_display(U::Rate, s, rate.0)),
                U::Rate.conv(s).1
            )
        }
        ConstraintKind::SpecificExcessPower {
            altitude,
            mach,
            speed,
            n,
            ps,
        } => {
            format!(
                "{} · {} · n {n} · Ps {}",
                alt(altitude.0),
                ms(altitude.0, mach, speed),
                super::fields::format_sig(super::fields::to_display(U::Rate, s, ps.0))
            )
        }
        ConstraintKind::TakeoffRoll { distance, .. } => format!("roll {}", alt(distance.0)),
        ConstraintKind::LandingRoll { distance, .. } => format!("roll {}", alt(distance.0)),
        ConstraintKind::Stall {
            speed,
            configuration,
            ..
        } => format!("{} · {configuration:?}", s.fmt(Dim::Speed, speed.0)),
        ConstraintKind::ClimbGradient {
            gradient,
            speed_factor,
            configuration,
            ..
        } => format!(
            "{:.1} % at {speed_factor} Vs · {configuration:?}",
            gradient * 100.0
        ),
        ConstraintKind::BalancedField {
            distance, engines, ..
        } => format!("BFL {} · {engines} engines", alt(distance.0)),
    }
}

fn constraint_form(ui: &mut Ui, cx: &Cx, pfx: &str, c: &mut Constraint) -> bool {
    let mut ch = false;
    let alt = spec(LEN, Rule::Any).typ(-500.0, 25_000.0);
    let nspec = spec(U::None, Rule::Pos).typ(1.0, 9.0);
    let dist = spec(LEN, Rule::Pos);
    let ps_ = |p: &str| format!("{pfx}/{p}");
    grid(ui, "g_con", |ui| {
        match &mut c.kind {
            ConstraintKind::Cruise {
                altitude,
                mach,
                speed,
            } => {
                ch |= row(ui, "Altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(ui, "Speed", "constraint.mach", |ui| {
                    mach_or_speed(ui, cx, pfx, altitude.0, mach, speed)
                });
            }
            ConstraintKind::Turn {
                altitude,
                mach,
                speed,
                n,
            } => {
                ch |= row(ui, "Altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(ui, "Speed", "constraint.mach", |ui| {
                    mach_or_speed(ui, cx, pfx, altitude.0, mach, speed)
                });
                ch |= row(ui, "Load factor n", "constraint.n", |ui| {
                    num(ui, cx, &ps_("n"), n, nspec)
                });
            }
            ConstraintKind::Climb {
                altitude,
                mach,
                speed,
                rate,
            } => {
                ch |= row(ui, "Altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(ui, "Speed", "constraint.mach", |ui| {
                    mach_or_speed(ui, cx, pfx, altitude.0, mach, speed)
                });
                ch |= row(ui, "Rate of climb", "constraint.rate", |ui| {
                    num(ui, cx, &ps_("rate"), &mut rate.0, spec(U::Rate, Rule::Any))
                });
            }
            ConstraintKind::SpecificExcessPower {
                altitude,
                mach,
                speed,
                n,
                ps,
            } => {
                ch |= row(ui, "Altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(ui, "Speed", "constraint.mach", |ui| {
                    mach_or_speed(ui, cx, pfx, altitude.0, mach, speed)
                });
                ch |= row(ui, "Load factor n", "constraint.n", |ui| {
                    num(ui, cx, &ps_("n"), n, nspec)
                });
                ch |= row(ui, "Specific excess power Ps", "constraint.ps", |ui| {
                    num(ui, cx, &ps_("ps"), &mut ps.0, spec(U::Rate, Rule::Any))
                });
            }
            ConstraintKind::TakeoffRoll {
                altitude,
                distance,
                mu,
                liftoff_speed_factor,
                rotation_time,
                ..
            } => {
                ch |= row(ui, "Field altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(ui, "Takeoff distance", "constraint.distance", |ui| {
                    num(ui, cx, &ps_("distance"), &mut distance.0, dist)
                });
                ch |= row(ui, "Rolling friction μ", "constraint.mu", |ui| {
                    num(
                        ui,
                        cx,
                        &ps_("mu"),
                        mu,
                        spec(U::None, Rule::NonNeg).typ(0.01, 0.1),
                    )
                });
                ch |= row(
                    ui,
                    "Liftoff speed / stall speed",
                    "constraint.liftoff_factor",
                    |ui| {
                        num(
                            ui,
                            cx,
                            &ps_("liftoff_speed_factor"),
                            liftoff_speed_factor,
                            spec(U::None, Rule::Pos).typ(1.05, 1.4),
                        )
                    },
                );
                ch |= row(ui, "Rotation time", "constraint.rotation_time", |ui| {
                    num(
                        ui,
                        cx,
                        &ps_("rotation_time"),
                        rotation_time,
                        spec(U::Label("s"), Rule::NonNeg).typ(0.0, 6.0),
                    )
                });
            }
            ConstraintKind::LandingRoll {
                altitude,
                distance,
                decel_g,
                touchdown_speed_factor,
                ..
            } => {
                ch |= row(ui, "Field altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(ui, "Landing distance", "constraint.distance", |ui| {
                    num(ui, cx, &ps_("distance"), &mut distance.0, dist)
                });
                ch |= row(ui, "Average deceleration", "constraint.decel", |ui| {
                    num(
                        ui,
                        cx,
                        &ps_("decel_g"),
                        decel_g,
                        spec(U::Label("g"), Rule::Pos).typ(0.1, 1.0),
                    )
                });
                ch |= row(
                    ui,
                    "Touchdown / stall speed",
                    "constraint.touchdown_factor",
                    |ui| {
                        num(
                            ui,
                            cx,
                            &ps_("touchdown_speed_factor"),
                            touchdown_speed_factor,
                            spec(U::None, Rule::Pos).typ(1.05, 1.4),
                        )
                    },
                );
            }
            ConstraintKind::ClimbGradient {
                altitude,
                gradient,
                speed_factor,
                configuration,
                stall_rate_coefficient,
            } => {
                ch |= row(ui, "Altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(
                    ui,
                    "Rate = c Vso² (FAR 23.67)",
                    "constraint.climb_gradient",
                    |ui| {
                        opt_num_note(
                            ui,
                            cx,
                            &ps_("stall_rate_coefficient"),
                            stall_rate_coefficient,
                            0.027,
                            spec(U::None, Rule::Pos).typ(0.01, 0.05),
                            Some("fixed gradient below"),
                        )
                    },
                );
                if stall_rate_coefficient.is_none() {
                    ch |= row(ui, "Climb gradient", "constraint.climb_gradient", |ui| {
                        num(
                            ui,
                            cx,
                            &ps_("gradient"),
                            gradient,
                            spec(U::None, Rule::Pos).typ(0.0, 0.1),
                        )
                    });
                }
                ch |= row(
                    ui,
                    "Speed / stall speed",
                    "constraint.climb_gradient",
                    |ui| {
                        num(
                            ui,
                            cx,
                            &ps_("speed_factor"),
                            speed_factor,
                            spec(U::None, Rule::Pos).typ(1.1, 1.5),
                        )
                    },
                );
                ch |= row(ui, "Configuration", "constraint.stall_config", |ui| {
                    pick(
                        ui,
                        "cgcfg",
                        configuration,
                        &[
                            (StallConfig::Clean, "Clean"),
                            (StallConfig::Takeoff, "Takeoff flaps"),
                            (StallConfig::Landing, "Landing flaps"),
                        ],
                        150.0,
                    )
                });
            }
            ConstraintKind::BalancedField {
                altitude,
                distance,
                engines,
                v2_speed_factor,
                run_factor,
            } => {
                ch |= row(ui, "Altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(
                    ui,
                    "Balanced field length",
                    "constraint.balanced_field",
                    |ui| num(ui, cx, &ps_("distance"), &mut distance.0, dist),
                );
                ch |= row(ui, "Installed engines", "constraint.balanced_field", |ui| {
                    let mut n = *engines as usize;
                    let c = count(ui, cx, &ps_("engines"), &mut n, 2, 8);
                    *engines = n as u32;
                    c
                });
                ch |= row(ui, "V2 / stall speed", "constraint.balanced_field", |ui| {
                    num(
                        ui,
                        cx,
                        &ps_("v2_speed_factor"),
                        v2_speed_factor,
                        spec(U::None, Rule::Pos).typ(1.15, 1.4),
                    )
                });
                ch |= row(ui, "Run allowance kT", "constraint.balanced_field", |ui| {
                    num(
                        ui,
                        cx,
                        &ps_("run_factor"),
                        run_factor,
                        spec(U::None, Rule::Pos).typ(0.7, 1.0),
                    )
                });
            }
            ConstraintKind::Stall {
                altitude,
                speed,
                configuration,
            } => {
                ch |= row(ui, "Altitude", "constraint.altitude", |ui| {
                    num(ui, cx, &ps_("altitude"), &mut altitude.0, alt)
                });
                ch |= row(ui, "Stall speed", "constraint.stall_speed", |ui| {
                    num(ui, cx, &ps_("speed"), &mut speed.0, spec(SPD, Rule::Pos))
                });
                ch |= row(ui, "Configuration", "constraint.stall_config", |ui| {
                    pick(
                        ui,
                        "stcfg",
                        configuration,
                        &[
                            (StallConfig::Clean, "Clean"),
                            (StallConfig::Takeoff, "Takeoff flaps"),
                            (StallConfig::Landing, "Landing flaps"),
                        ],
                        150.0,
                    )
                });
            }
        }
        ch |= row(ui, "Weight fraction β", "constraint.beta", |ui| {
            num(
                ui,
                cx,
                &ps_("beta"),
                &mut c.beta,
                spec(U::None, Rule::Beta).typ(0.5, 1.0),
            )
        });
        ch |= row(ui, "Extra drag ΔCD (CDR)", "constraint.cdr", |ui| {
            num(
                ui,
                cx,
                &ps_("cdr"),
                &mut c.cdr,
                spec(U::None, Rule::Range(-0.2, 0.2)).typ(0.0, 0.05),
            )
        });
    });
    ch
}

/// How long (seconds) a constraint row stays highlighted after the Compliance view jumps to it.
const FOCUS_SECS: f64 = 2.0;

fn focus_id() -> egui::Id {
    egui::Id::new("editor_focus_constraint")
}

/// Ask the Editor to scroll to the named constraint, expand it and flash its row.
pub fn focus_constraint(ctx: &egui::Context, name: &str) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(focus_id(), (name.to_string(), now)));
    ctx.request_repaint();
}

/// Highlight strength (0 to 1) of the pending focus request for `name`, if it is for this row.
fn focus_strength(ctx: &egui::Context, name: &str) -> Option<(f32, bool)> {
    let (target, t0) = ctx.data(|d| d.get_temp::<(String, f64)>(focus_id()))?;
    if target != name {
        return None;
    }
    let age = ctx.input(|i| i.time) - t0;
    if age > FOCUS_SECS {
        ctx.data_mut(|d| d.remove::<(String, f64)>(focus_id()));
        return None;
    }
    ctx.request_repaint();
    Some((((1.0 - age / FOCUS_SECS) as f32).clamp(0.0, 1.0), age < 0.5))
}

pub fn constraints(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let on = p.constraints.iter().filter(|c| c.enabled).count();
    let sum = format!("{on} of {} enabled", p.constraints.len());
    card(ui, "sec_cons", "Constraints", &sum, true, |ui| {
        let mut ch = false;
        let mut act = None;
        let n = p.constraints.len();
        for (i, c) in p.constraints.iter_mut().enumerate() {
            let bi = cx
                .base
                .get("constraints")
                .and_then(|m| m.as_array())
                .and_then(|a| {
                    a.iter().position(|o| {
                        o.get("name").and_then(|n| n.as_str()) == Some(c.name.as_str())
                    })
                })
                .unwrap_or(usize::MAX);
            let pfx = format!("/constraints/{bi}");
            let id = ui.make_persistent_id(("con", i));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            );
            let focus = focus_strength(ui.ctx(), &c.name);
            if matches!(focus, Some((_, true))) {
                state.set_open(true);
            }
            let row_top = ui.cursor().min.y;
            let kidx = kind_index(&c.kind);
            let sm = summary(c, cx);
            state
                .show_header(ui, |ui| {
                    if ui
                        .checkbox(&mut c.enabled, "")
                        .on_hover_text(
                            "Enabled: disabled constraints are kept but ignored by the solver",
                        )
                        .changed()
                    {
                        ch = true;
                    }
                    let w = (ui.available_width() * 0.35).clamp(120.0, 220.0);
                    ch |= ui
                        .add(
                            TextEdit::singleline(&mut c.name)
                                .desired_width(w)
                                .text_color_opt(if c.enabled {
                                    None
                                } else {
                                    Some(ui.visuals().weak_text_color())
                                }),
                        )
                        .changed();
                    ui.label(RichText::new(KINDS[kidx].0).strong().color(if c.enabled {
                        ui.visuals().text_color()
                    } else {
                        ui.visuals().weak_text_color()
                    }));
                    help::tip(ui, KINDS[kidx].1);
                    if ui.available_width() > 340.0 {
                        ui.label(RichText::new(sm).weak().small());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        act = act.take().or(row_buttons(ui, i, n))
                    });
                })
                .body(|ui| {
                    ch |= constraint_form(ui, cx, &pfx, c);
                });
            if let Some((k, first)) = focus {
                let area = ui.max_rect();
                let rect = egui::Rect::from_min_max(
                    egui::pos2(area.left(), row_top),
                    egui::pos2(area.right(), ui.min_rect().bottom()),
                );
                if first {
                    ui.scroll_to_rect(rect, Some(egui::Align::Center));
                }
                let col = ui.visuals().selection.bg_fill;
                ui.painter()
                    .rect_filled(rect, 4.0, col.gamma_multiply(0.6 * k));
            }
            ui.add_space(2.0);
        }
        if let Some(a) = act {
            ch |= apply_act(&mut p.constraints, a);
        }
        ui.horizontal(|ui| {
            ui.menu_button("+ Add constraint", |ui| {
                for (k, (label, topic)) in KINDS.iter().enumerate().take(9) {
                    ui.horizontal(|ui| {
                        if ui.button(*label).clicked() {
                            let c = new_constraint(k, p.constraints.len());
                            p.constraints.push(c);
                            ch = true;
                            ui.close();
                        }
                        help::tip(ui, topic);
                    });
                }
            });
            help::tip(ui, "constraint.add");
            let warn_id = egui::Id::new("req_warn");
            ui.menu_button("Requirements sets", |ui| {
                ui.label(RichText::new("Replaces matching cases (takeoff, landing, ceiling, max speed, turn) by the specification's definitions, keeping your magnitudes.").weak().small());
                for class in acd_core::requirements::available_classes() {
                    if ui.button(&class).clicked() {
                        let mut q = p.clone();
                        let msg = match acd_core::requirements::apply_mil3013(&mut q, &class) {
                            Ok(a) => {
                                stash_before_import(ui, p);
*p = q;
                                ch = true;
                                a.warning.unwrap_or_else(|| format!("Applied: {} case(s) replaced or added.", a.added.len()))
                            }
                            Err(e) => e.to_string(),
                        };
                        ui.ctx().data_mut(|d| d.insert_temp(warn_id, msg));
                        ui.close();
                    }
                }
                ui.separator();
                ui.label(RichText::new("Add FAR 25 climb cases (Roskam Part I, Sec. 3.4.6):").weak().small());
                ui.horizontal(|ui| {
                    for n in 2..=4u32 {
                        if ui.button(format!("{n} engines")).clicked() {
                            let mut q = p.clone();
                            let msg = match acd_core::requirements::apply_far25(&mut q, n) {
                                Ok(a) => {
                                    stash_before_import(ui, p);
*p = q;
                                    ch = true;
                                    a.warning.unwrap_or_else(|| format!("Added {} FAR 25 climb cases.", a.added.len()))
                                }
                                Err(e) => e.to_string(),
                            };
                            ui.ctx().data_mut(|d| d.insert_temp(warn_id, msg));
                            ui.close();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("FAR 23 climb cases:").weak().small());
                    for (label, turbine, twin) in [
                        ("piston", false, false),
                        ("twin piston", false, true),
                        ("turbine", true, false),
                    ] {
                        if ui.button(label).clicked() {
                            let mut q = p.clone();
                            let msg = match acd_core::requirements::apply_far23(&mut q, turbine, twin) {
                                Ok(a) => {
                                    stash_before_import(ui, p);
*p = q;
                                    ch = true;
                                    a.warning.unwrap_or_else(|| format!("Added {} FAR 23 climb cases.", a.added.len()))
                                }
                                Err(e) => e.to_string(),
                            };
                            ui.ctx().data_mut(|d| d.insert_temp(warn_id, msg));
                            ui.close();
                        }
                    }
                });
            });
            help::tip(ui, "constraint.requirements");
            if let Some(msg) = ui.ctx().data(|d| d.get_temp::<String>(warn_id)) {
                ui.label(RichText::new(msg).small().color(AMBER));
            }
            if on == 0 {
                ui.label(RichText::new("At least one constraint must be enabled.").color(RED));
            }
        });
        ch
    })
}

// ------------------------------------------------------------------ sweep

pub fn sweep(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let sum = format!(
        "W/S {} to {} · grid {} × {}",
        cx.sys.fmt(Dim::WingLoading, p.sweep.ws_min.0),
        cx.sys.fmt(Dim::WingLoading, p.sweep.ws_max.0),
        p.sweep.n_ws,
        p.sweep.n_loading
    );
    let axis = loading_unit(p);
    card(ui, "sec_sweep", "Sweep and grid", &sum, false, |ui| {
        let s = &mut p.sweep;
        let mut ch = false;
        grid(ui, "g_sweep", |ui| {
            ch |= row(ui, "Wing loading min", "sweep.ws_min", |ui| {
                num(
                    ui,
                    cx,
                    "/sweep/ws_min",
                    &mut s.ws_min.0,
                    spec(U::Dim(Dim::WingLoading), Rule::Pos),
                )
            });
            ch |= row(ui, "Wing loading max", "sweep.ws_max", |ui| {
                let c = num(
                    ui,
                    cx,
                    "/sweep/ws_max",
                    &mut s.ws_max.0,
                    spec(U::Dim(Dim::WingLoading), Rule::Pos),
                );
                if s.ws_max.0 <= s.ws_min.0 {
                    cx.errors.set(cx.errors.get() + 1);
                    ui.label(RichText::new("must exceed the minimum").small().color(RED));
                }
                c
            });
            ch |= row(ui, "Wing-loading points", "sweep.n_ws", |ui| {
                count(ui, cx, "/sweep/n_ws", &mut s.n_ws, 5, 5000)
            });
            ch |= row(ui, "Loading axis maximum", "sweep.loading_max", |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/sweep/loading_max",
                    &mut s.loading_max,
                    1.0,
                    spec(axis, Rule::Pos),
                    Some("1.4 × largest requirement"),
                )
            });
            ch |= row(ui, "Loading points", "sweep.n_loading", |ui| {
                count(ui, cx, "/sweep/n_loading", &mut s.n_loading, 5, 2000)
            });
        });
        hint(ui, "Larger grids give smoother surfaces but solve slower (cost grows with points × points).");
        ch
    })
}

// -------------------------------------------------------------------- CFD polar

/// `[aero_cfd]`: drag polar from the SU2 tool that replaces `aero.cd0` and `aero.k1`.
pub fn aero_cfd(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let sum = match &p.aero_cfd {
        Some(c) => format!("CD0 {:.4} · K1 {:.3} (replaces Aerodynamics)", c.cd0, c.k1),
        None => "off".to_string(),
    };
    card(ui, "sec_aero_cfd", "CFD drag polar", &sum, false, |ui| {
        let mut ch = false;
        if p.aero_cfd.is_none() {
            hint(
                ui,
                "Run SU2 on the Tools tab and press Apply, or add a polar by hand. When present it replaces CD0 and K1 above.",
            );
            if ui.button("Add CFD polar from current CD0 and K1").clicked() {
                p.aero_cfd = Some(acd_core::aero_cfd::AeroCfd {
                    cd0: p.aero.cd0,
                    k1: p.aero.k1,
                    cl_alpha_per_deg: None,
                    source: "entered by hand".into(),
                    surrogate: None,
                });
                ch = true;
            }
            return ch;
        }
        let mut remove = false;
        if let Some(c) = p.aero_cfd.as_mut() {
            grid(ui, "g_aero_cfd", |ui| {
                ch |= row(ui, "CD0 (CFD)", "", |ui| {
                    num(
                        ui,
                        cx,
                        "/aero_cfd/cd0",
                        &mut c.cd0,
                        spec(U::None, Rule::Pos).typ(0.005, 0.08),
                    )
                });
                ch |= row(ui, "K1 (CFD)", "", |ui| {
                    num(
                        ui,
                        cx,
                        "/aero_cfd/k1",
                        &mut c.k1,
                        spec(U::None, Rule::Pos).typ(0.02, 0.25),
                    )
                });
                ch |= row(ui, "Source note", "", |ui| {
                    crate::controls::underlined(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut c.source)
                                .desired_width(260.0)
                                .frame(false),
                        )
                    })
                    .changed()
                });
            });
            if let Some(a) = c.cl_alpha_per_deg {
                hint(
                    ui,
                    format!("CL-alpha from the run: {a:.4} per degree (reference only)."),
                );
            }
            remove = ui.button("Remove CFD polar").clicked();
        }
        if remove {
            p.aero_cfd = None;
            ch = true;
        }
        hint(
            ui,
            "Lift limits, K2 and the takeoff flap drag still come from Aerodynamics.",
        );
        ch
    })
}

// -------------------------------------------------------------------- high lift

/// `[high_lift]`: flap and slat CLmax buildup and flap drag (Raymer Ch. 12); with `from_high_lift` it feeds the constraints.
pub fn high_lift(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::high_lift::{FlapType, LeDevice};
    let sum = match &p.high_lift {
        Some(h) => {
            let b = h.buildup(p.aero.cl_max_clean);
            format!(
                "CLmax TO {:.2} · L {:.2} · flap dCD0 {:.4}{}",
                b.cl_max_takeoff,
                b.cl_max_landing,
                b.flap_cd0_takeoff,
                if h.from_high_lift { "" } else { " (not used)" }
            )
        }
        None => "off".to_string(),
    };
    card(ui, "sec_high_lift", "High-lift system", &sum, false, |ui| {
        let mut ch = false;
        if p.high_lift.is_none() {
            hint(
                ui,
                "Estimate the flap and slat CLmax increments and flap drag (Raymer Ch. 12) instead of typing CLmax.",
            );
            if ui.button("Add high-lift buildup").clicked() {
                p.high_lift = Some(Default::default());
                ch = true;
            }
            return ch;
        }
        let mut remove = false;
        if let Some(h) = p.high_lift.as_mut() {
            grid(ui, "g_high_lift", |ui| {
                ch |= row(ui, "Use in sizing", "aero.high_lift", |ui| {
                    ui.checkbox(
                        &mut h.from_high_lift,
                        "replace CLmax takeoff and landing, add flap drag",
                    )
                    .changed()
                });
                ch |= row(ui, "Flap type", "aero.flap_type", |ui| {
                    pick(
                        ui,
                        "hl_flap",
                        &mut h.flap_type,
                        &[
                            (FlapType::None, "none"),
                            (FlapType::Plain, "plain"),
                            (FlapType::Split, "split"),
                            (FlapType::Slotted, "slotted"),
                            (FlapType::Fowler, "Fowler"),
                            (FlapType::DoubleSlotted, "double slotted"),
                            (FlapType::TripleSlotted, "triple slotted"),
                        ],
                        150.0,
                    )
                });
                ch |= row(ui, "Flap chord ratio cf/c", "aero.flap_geometry", |ui| {
                    num(
                        ui,
                        cx,
                        "/high_lift/flap_chord_ratio",
                        &mut h.flap_chord_ratio,
                        spec(U::None, Rule::Frac).typ(0.15, 0.35),
                    )
                });
                ch |= row(ui, "Flap span fraction", "aero.flap_geometry", |ui| {
                    num(
                        ui,
                        cx,
                        "/high_lift/flap_span_fraction",
                        &mut h.flap_span_fraction,
                        spec(U::None, Rule::Frac).typ(0.4, 0.8),
                    )
                });
                ch |= row(ui, "Flapped area fraction", "aero.flap_geometry", |ui| {
                    let d = h.flap_span_fraction;
                    opt_num_note(
                        ui,
                        cx,
                        "/high_lift/flapped_area_fraction",
                        &mut h.flapped_area_fraction,
                        d,
                        spec(U::None, Rule::Frac),
                        Some("= span fraction"),
                    )
                });
                ch |= row(
                    ui,
                    "Deflection, takeoff (deg)",
                    "aero.flap_geometry",
                    |ui| {
                        num(
                            ui,
                            cx,
                            "/high_lift/deflection_takeoff_deg",
                            &mut h.deflection_takeoff_deg,
                            spec(U::Label("deg"), Rule::NonNeg).typ(10.0, 30.0),
                        )
                    },
                );
                ch |= row(
                    ui,
                    "Deflection, landing (deg)",
                    "aero.flap_geometry",
                    |ui| {
                        num(
                            ui,
                            cx,
                            "/high_lift/deflection_landing_deg",
                            &mut h.deflection_landing_deg,
                            spec(U::Label("deg"), Rule::NonNeg).typ(30.0, 60.0),
                        )
                    },
                );
                ch |= row(ui, "Extended chord c'/c", "aero.flap_geometry", |ui| {
                    num(
                        ui,
                        cx,
                        "/high_lift/extended_chord_ratio",
                        &mut h.extended_chord_ratio,
                        spec(U::None, Rule::Min(1.0)).typ(1.1, 1.4),
                    )
                });
                ch |= row(ui, "Leading-edge device", "aero.le_device", |ui| {
                    pick(
                        ui,
                        "hl_le",
                        &mut h.le_device,
                        &[
                            (LeDevice::None, "none"),
                            (LeDevice::FixedSlot, "fixed slot"),
                            (LeDevice::LeFlap, "LE flap"),
                            (LeDevice::Kruger, "Kruger flap"),
                            (LeDevice::Slat, "slat"),
                        ],
                        150.0,
                    )
                });
                ch |= row(ui, "LE span fraction", "aero.le_device", |ui| {
                    let d = h.area_fraction();
                    opt_num_note(
                        ui,
                        cx,
                        "/high_lift/le_span_fraction",
                        &mut h.le_span_fraction,
                        d,
                        spec(U::None, Rule::Frac),
                        Some("= flapped area"),
                    )
                });
                ch |= row(ui, "Quarter-chord sweep (deg)", "aero.flap_sweep", |ui| {
                    num(
                        ui,
                        cx,
                        "/high_lift/sweep_deg",
                        &mut h.sweep_deg,
                        spec(U::Label("deg"), Rule::Any).typ(0.0, 45.0),
                    )
                });
                ch |= row(ui, "Hinge-line sweep (deg)", "aero.flap_sweep", |ui| {
                    let d = h.sweep_deg;
                    opt_num_note(
                        ui,
                        cx,
                        "/high_lift/hinge_sweep_deg",
                        &mut h.hinge_sweep_deg,
                        d,
                        spec(U::Label("deg"), Rule::Any),
                        Some("= quarter-chord sweep"),
                    )
                });
                ch |= row(ui, "Section CLmax", "aero.flap_sweep", |ui| {
                    opt_num_note(
                        ui,
                        cx,
                        "/high_lift/cl_max_section",
                        &mut h.cl_max_section,
                        1.6,
                        spec(U::None, Rule::Pos).typ(1.2, 2.0),
                        Some("use CLmax clean from Aerodynamics"),
                    )
                });
            });
            let b = h.buildup(p.aero.cl_max_clean);
            hint(
                ui,
                format!(
                    "Buildup: clean {:.2} + flap {:.2} / {:.2} + LE {:.2} gives CLmax takeoff {:.2}, landing {:.2}. Flap drag dCD0 {:.4} (takeoff), {:.4} (landing).",
                    b.cl_max_clean,
                    b.flap_dcl_max_takeoff,
                    b.flap_dcl_max_landing,
                    b.le_dcl_max,
                    b.cl_max_takeoff,
                    b.cl_max_landing,
                    b.flap_cd0_takeoff,
                    b.flap_cd0_landing
                ),
            );
            remove = ui.button("Remove high-lift buildup").clicked();
        }
        if remove {
            p.high_lift = None;
            ch = true;
        }
        hint(
            ui,
            "With 'Use in sizing' on, Aerodynamics delta CD0 takeoff should hold gear and other drag only: the flap drag is added.",
        );
        ch
    })
}

// --------------------------------------------------------------- stability

/// `[stability]`: tail sizing, CG, control surfaces and the engine-out rudder case.
pub fn stability(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::stability::EngineOutType;
    let sum = match &p.stability {
        Some(s) => format!(
            "CG {:.0}% MAC{}",
            100.0 * s.cg_mac,
            if s.engine_out_thrust_n > 0.0 {
                " · engine-out check"
            } else {
                ""
            }
        ),
        None => "off".to_string(),
    };
    card(
        ui,
        "sec_stability",
        "Stability and control",
        &sum,
        false,
        |ui| {
            let mut ch = false;
            if p.stability.is_none() {
                hint(
                ui,
                "Size the tails and control surfaces and check static margin, roll and rudder power (Raymer Ch. 6 and 16). Report only.",
            );
                if ui.button("Add stability and control").clicked() {
                    p.stability = Some(Default::default());
                    ch = true;
                }
                return ch;
            }
            let mut remove = false;
            if let Some(s) = p.stability.as_mut() {
                grid(ui, "g_stability", |ui| {
                    ch |= row(ui, "CG (fraction of MAC)", "buildup.stability", |ui| {
                        num(
                            ui,
                            cx,
                            "/stability/cg_mac",
                            &mut s.cg_mac,
                            spec(U::None, Rule::Frac).typ(0.15, 0.40),
                        )
                    });
                    ch |= row(
                        ui,
                        "Wing aero. centre from VLM",
                        "buildup.stability",
                        |ui| {
                            ui.checkbox(
                                &mut s.wing_ac_from_vlm,
                                "use the lattice value (swept, low AR)",
                            )
                            .changed()
                        },
                    );
                    ch |= row(ui, "Aileron chord ratio", "buildup.stability", |ui| {
                        num(
                            ui,
                            cx,
                            "/stability/aileron_chord_ratio",
                            &mut s.aileron_chord_ratio,
                            spec(U::None, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Elevator chord ratio", "buildup.stability", |ui| {
                        num(
                            ui,
                            cx,
                            "/stability/elevator_chord_ratio",
                            &mut s.elevator_chord_ratio,
                            spec(U::None, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Rudder chord ratio", "buildup.stability", |ui| {
                        num(
                            ui,
                            cx,
                            "/stability/rudder_chord_ratio",
                            &mut s.rudder_chord_ratio,
                            spec(U::None, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Engine-out thrust", "buildup.stability", |ui| {
                        num(
                            ui,
                            cx,
                            "/stability/engine_out_thrust_n",
                            &mut s.engine_out_thrust_n,
                            spec(U::Label("N"), Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Engine arm", "buildup.stability", |ui| {
                        num(
                            ui,
                            cx,
                            "/stability/engine_out_arm_m",
                            &mut s.engine_out_arm_m,
                            spec(U::Label("m"), Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Check speed", "buildup.stability", |ui| {
                        num(
                            ui,
                            cx,
                            "/stability/engine_out_speed_ms",
                            &mut s.engine_out_speed_ms,
                            spec(U::Label("m/s"), Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Failed engine", "buildup.stability", |ui| {
                        pick(
                            ui,
                            "st_eo",
                            &mut s.engine_out_type,
                            &[
                                (EngineOutType::FixedPitchProp, "fixed-pitch propeller"),
                                (EngineOutType::VariablePitchProp, "variable-pitch propeller"),
                                (EngineOutType::JetLowBypass, "jet, low bypass"),
                                (EngineOutType::JetHighBypass, "jet, high bypass"),
                            ],
                            170.0,
                        )
                    });
                });
                hint(
                ui,
                "Chord ratios of 0 take the class value (Raymer Table 6.5). Engine-out check: thrust, arm and speed above 0 turn it on (Raymer Sec. 16.5; speed 1.1 times stall).",
            );
                remove = ui.button("Remove stability and control").clicked();
            }
            if remove {
                p.stability = None;
                ch = true;
            }
            ch
        },
    )
}

// -------------------------------------------------------------------- cost

/// `[mdo.cost]`: inputs of the Raymer DAPCA IV program-cost estimate (Ch. 18).
pub fn cost(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut c = match p.cost_inputs() {
        Ok(c) => c,
        Err(e) => {
            return card(ui, "sec_cost", "Program cost", "invalid", false, |ui| {
                ui.label(RichText::new(e.to_string()).color(RED));
                false
            });
        }
    };
    let sum = format!(
        "{} aircraft · {} flight-test",
        c.quantity.round(),
        c.flight_test_aircraft.round()
    );
    let before = c.clone();
    card(ui, "sec_cost", "Program cost", &sum, false, |ui| {
        let ch = &mut false;
        let none = U::None;
        let usd = U::Label("USD");
        grid(ui, "g_cost", |ui| {
            *ch |= row(ui, "Production quantity", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/quantity",
                    &mut c.quantity,
                    spec(none, Rule::Pos),
                )
            });
            *ch |= row(ui, "Flight-test aircraft", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/flight_test_aircraft",
                    &mut c.flight_test_aircraft,
                    spec(none, Rule::NonNeg).typ(2.0, 6.0),
                )
            });
            *ch |= row(ui, "Engines per aircraft", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/engines",
                    &mut c.engines,
                    spec(none, Rule::Pos),
                )
            });
            *ch |= row(ui, "Maximum speed", "mdo.cost", |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/mdo/cost/max_speed_kt",
                    &mut c.max_speed_kt,
                    400.0,
                    spec(U::Label("kt"), Rule::Pos),
                    Some("fastest enabled constraint"),
                )
            });
            *ch |= row(ui, "Cargo airplane", "mdo.cost", |ui| {
                ui.checkbox(&mut c.cargo, "quality-control factor 0.076")
                    .changed()
            });
            *ch |= row(ui, "Material factor", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/material_factor",
                    &mut c.material_factor,
                    spec(none, Rule::Pos).typ(1.0, 2.0),
                )
            });
            *ch |= row(ui, "Modern-design factor", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/modern_factor",
                    &mut c.modern_factor,
                    spec(none, Rule::Pos).typ(1.0, 1.5),
                )
            });
            let w = &mut c.wrap_rates;
            *ch |= row(ui, "Engineering wrap rate", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/wrap_rates/engineering",
                    &mut w.engineering,
                    spec(U::Label("USD/h"), Rule::Pos),
                )
            });
            *ch |= row(ui, "Tooling wrap rate", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/wrap_rates/tooling",
                    &mut w.tooling,
                    spec(U::Label("USD/h"), Rule::Pos),
                )
            });
            *ch |= row(ui, "Quality wrap rate", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/wrap_rates/quality",
                    &mut w.quality,
                    spec(U::Label("USD/h"), Rule::Pos),
                )
            });
            *ch |= row(ui, "Manufacturing wrap rate", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/wrap_rates/manufacturing",
                    &mut w.manufacturing,
                    spec(U::Label("USD/h"), Rule::Pos),
                )
            });
            *ch |= row(ui, "Engine unit cost", "mdo.cost", |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/mdo/cost/engine_unit_cost",
                    &mut c.engine_unit_cost,
                    2.0e6,
                    spec(usd, Rule::Pos),
                    Some("Raymer jet equation, 150 USD/kW for propellers"),
                )
            });
            *ch |= row(ui, "Turbine inlet temperature", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/turbine_inlet_k",
                    &mut c.turbine_inlet_k,
                    spec(U::Label("K"), Rule::Pos),
                )
            });
            *ch |= row(ui, "Avionics per aircraft", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/avionics_cost",
                    &mut c.avionics_cost,
                    spec(usd, Rule::NonNeg),
                )
            });
            *ch |= row(ui, "Escalation from 2012", "mdo.cost", |ui| {
                num(
                    ui,
                    cx,
                    "/mdo/cost/escalation",
                    &mut c.escalation,
                    spec(none, Rule::Pos),
                )
            });
        });
        hint(
            ui,
            "Used by the cost objective and the report. Raymer Ch. 18 (DAPCA IV), 2012 dollars. Stored as [mdo.cost], read by the OpenMDAO engine too.",
        );
        *ch
    });
    if c != before {
        let _ = p.set_cost_inputs(&c);
        return true;
    }
    false
}

// ------------------------------------------------------------- technology

/// `[technology]`: component mass multipliers and the weight-growth margin (Raymer sec. 15.3).
pub fn technology(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut t = p.technology.unwrap_or_default();
    let before = t;
    let sum = if t.is_identity() {
        "none".to_string()
    } else {
        format!(
            "structure x{:.2} · growth {:.1} %",
            t.structure_factor,
            100.0 * t.growth_margin
        )
    };
    card(
        ui,
        "sec_technology",
        "Technology and weight margin",
        &sum,
        false,
        |ui| {
            let ch = &mut false;
            let none = U::None;
            grid(ui, "g_technology", |ui| {
                *ch |= row(ui, "Structure factor", "weights.technology", |ui| {
                    num(
                        ui,
                        cx,
                        "/technology/structure_factor",
                        &mut t.structure_factor,
                        spec(none, Rule::Pos).typ(0.8, 1.2),
                    )
                });
                *ch |= row(ui, "Propulsion factor", "weights.technology", |ui| {
                    num(
                        ui,
                        cx,
                        "/technology/propulsion_factor",
                        &mut t.propulsion_factor,
                        spec(none, Rule::Pos).typ(0.8, 1.2),
                    )
                });
                *ch |= row(ui, "Systems factor", "weights.technology", |ui| {
                    num(
                        ui,
                        cx,
                        "/technology/systems_factor",
                        &mut t.systems_factor,
                        spec(none, Rule::Pos).typ(0.8, 1.2),
                    )
                });
                *ch |= row(ui, "Growth margin", "weights.technology", |ui| {
                    num(
                        ui,
                        cx,
                        "/technology/growth_margin",
                        &mut t.growth_margin,
                        spec(none, Rule::NonNeg).typ(0.03, 0.15),
                    )
                });
            });
            hint(
            ui,
            "Factors scale the wing, engine and fixed-fraction masses of the simple weight model; the margin is a fraction of empty weight added in every model. Raymer sec. 15.3 and Table 15.4. Stored as [technology].",
        );
            *ch
        },
    );
    if t != before {
        p.technology = if t.is_identity() { None } else { Some(t) };
        return true;
    }
    false
}

// ----------------------------------------------------------- layout/weights

fn overrides_ui(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let d = p.layout.resolve(&p.propulsion);
    let (dl, fr) = (d.deltas, d.lift_system_fraction);
    let o = &mut p.layout.overrides;
    let mut ch = false;
    let f = spec(U::None, Rule::Pos);
    grid(ui, "g_ovr", |ui| {
        ch |= row(ui, "CD0 factor", "layout.cd0_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/cd0_factor",
                &mut o.cd0_factor,
                dl.cd0_factor,
                f,
            )
        });
        ch |= row(ui, "K1 factor", "layout.k1_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/k1_factor",
                &mut o.k1_factor,
                dl.k1_factor,
                f,
            )
        });
        ch |= row(ui, "CLmax clean factor", "layout.cl_max_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/cl_max_clean_factor",
                &mut o.cl_max_clean_factor,
                dl.cl_max_clean_factor,
                f,
            )
        });
        ch |= row(ui, "CLmax takeoff factor", "layout.cl_max_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/cl_max_takeoff_factor",
                &mut o.cl_max_takeoff_factor,
                dl.cl_max_takeoff_factor,
                f,
            )
        });
        ch |= row(ui, "CLmax landing factor", "layout.cl_max_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/cl_max_landing_factor",
                &mut o.cl_max_landing_factor,
                dl.cl_max_landing_factor,
                f,
            )
        });
        ch |= row(ui, "Added CD0", "layout.delta_cd0", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/delta_cd0",
                &mut o.delta_cd0,
                dl.delta_cd0,
                spec(U::None, Rule::Any),
            )
        });
        ch |= row(ui, "Fixed fraction factor", "layout.mass_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/fixed_fraction_factor",
                &mut o.fixed_fraction_factor,
                dl.fixed_fraction_factor,
                f,
            )
        });
        ch |= row(ui, "Wing mass factor", "layout.mass_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/wing_mass_factor",
                &mut o.wing_mass_factor,
                dl.wing_mass_factor,
                f,
            )
        });
        ch |= row(ui, "Empty weight factor", "layout.mass_factor", |ui| {
            opt_num(
                ui,
                cx,
                "/layout/empty_weight_factor",
                &mut o.empty_weight_factor,
                dl.empty_weight_factor,
                f,
            )
        });
        ch |= row(
            ui,
            "Lift-system mass fraction",
            "layout.lift_system_fraction",
            |ui| {
                opt_num(
                    ui,
                    cx,
                    "/layout/lift_system_fraction",
                    &mut o.lift_system_fraction,
                    fr,
                    spec(U::None, Rule::NonNeg),
                )
            },
        );
    });
    ch
}

/// Wing position, tail, engine mount and engine count: the `[oml]` choices that shape the
/// airframe geometry (3-view, Layout / OML tab, area rule, gear). Left on "Automatic", the class
/// tables choose. They do not change the sizing, which follows the airframe layout above.
fn placement_rows(ui: &mut Ui, p: &mut Project) -> bool {
    use acd_oml::inputs::{EngineMount as M, TailKind as T, WingPos as W};
    let mut o = acd_oml::Overrides::from_project(p).unwrap_or_default();
    let before = (o.wing_position, o.tail, o.engine_mount, o.n_engines);
    grid(ui, "g_place", |ui| {
        row(ui, "Wing position", "layout.placement", |ui| {
            pick(
                ui,
                "wp",
                &mut o.wing_position,
                &[
                    (None, "Automatic (by class)"),
                    (Some(W::High), "High wing"),
                    (Some(W::Mid), "Mid wing"),
                    (Some(W::Low), "Low wing"),
                    (Some(W::Shoulder), "Shoulder wing"),
                    (Some(W::Parasol), "Parasol wing"),
                ],
                260.0,
            )
        });
        row(ui, "Tail", "layout.placement", |ui| {
            pick(
                ui,
                "tl",
                &mut o.tail,
                &[
                    (None, "Automatic (by class)"),
                    (Some(T::Conventional), "Conventional aft tail"),
                    (Some(T::TTail), "T-tail"),
                    (Some(T::VTail), "V-tail"),
                    (Some(T::Cruciform), "Cruciform tail"),
                    (Some(T::TwinFin), "Twin fins / H-tail"),
                    (Some(T::None), "No horizontal tail"),
                ],
                260.0,
            )
        });
        row(ui, "Engine mount", "layout.placement", |ui| {
            pick(
                ui,
                "em",
                &mut o.engine_mount,
                &[
                    (None, "Automatic (by class)"),
                    (Some(M::Buried), "Buried in the fuselage"),
                    (Some(M::WingPods), "Under-wing nacelles"),
                    (Some(M::AftFuselage), "Aft-fuselage pods"),
                    (Some(M::Nose), "Nose tractor propeller"),
                    (Some(M::WingTractor), "Wing tractor propellers"),
                    (Some(M::Pusher), "Pusher propeller"),
                ],
                260.0,
            )
        });
        row(ui, "Engines", "layout.placement", |ui| {
            pick(
                ui,
                "ne",
                &mut o.n_engines,
                &[
                    (None, "Automatic (by class)"),
                    (Some(1), "1"),
                    (Some(2), "2"),
                    (Some(3), "3"),
                    (Some(4), "4"),
                    (Some(6), "6"),
                ],
                260.0,
            )
        });
    });
    hint(
        ui,
        "Wing position and tail type shape the 3-view and OML (Layout / OML tab) and feed the sizing and stability checks: a high, shoulder or parasol wing is 20 % heavier than a low wing (Sadraey Sec. 5.3.1); a T-tail trims the tail volumes 5 % and sees the free stream (Raymer Sec. 6.4, Sadraey Eq. 6.28). Engine mount only shapes the geometry.",
    );
    if before != (o.wing_position, o.tail, o.engine_mount, o.n_engines) {
        p.oml = crate::tab_oml::encode_overrides(&o);
        true
    } else {
        false
    }
}

pub fn layout(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let sum = format!(
        "{} · {}",
        p.layout.kind.label(),
        match p.layout.lift_system {
            LiftSystem::None => "no lift system",
            l => l.label(),
        }
    );
    card(
        ui,
        "sec_layout",
        "Layout and lift system",
        &sum,
        false,
        |ui| {
            let mut ch = false;
            grid(ui, "g_layout", |ui| {
                ch |= row(ui, "Airframe layout", "layout.kind", |ui| {
                    pick(
                        ui,
                        "lk",
                        &mut p.layout.kind,
                        &LayoutKind::all()
                            .iter()
                            .map(|k| (*k, k.label()))
                            .collect::<Vec<_>>(),
                        260.0,
                    )
                });
                ch |= row(ui, "Lift system", "layout.lift_system", |ui| {
                    pick(
                        ui,
                        "ls",
                        &mut p.layout.lift_system,
                        &LiftSystem::all()
                            .iter()
                            .map(|k| (*k, k.label()))
                            .collect::<Vec<_>>(),
                        260.0,
                    )
                });
            });
            ch |= placement_rows(ui, p);
            hint(ui, p.layout.kind.description());
            hint(ui, format!("Source: {}", p.layout.kind.sources()));
            hint(ui, p.layout.lift_system.description());
            ui.add_space(4.0);
            let ls = p.layout.lift_system;
            if ls != LiftSystem::None {
                let l = &mut p.layout.lift;
                grid(ui, "g_lift", |ui| {
                    if ls == LiftSystem::Stol {
                        ch |= row(ui, "STOL field length", "layout.stol_distance", |ui| {
                            opt_num(
                                ui,
                                cx,
                                "/layout/stol_distance",
                                &mut l.stol_distance,
                                layout::DEFAULT_STOL_DISTANCE,
                                spec(LEN, Rule::Pos),
                            )
                        });
                    }
                    ch |= row(ui, "Hover thrust margin", "layout.hover_margin", |ui| {
                        opt_num(
                            ui,
                            cx,
                            "/layout/hover_margin",
                            &mut l.hover_margin,
                            layout::DEFAULT_HOVER_MARGIN,
                            spec(U::None, Rule::Pos),
                        )
                    });
                    if matches!(ls, LiftSystem::LiftPlusCruise | LiftSystem::Tiltrotor) {
                        ch |= row(ui, "Disk loading", "layout.disk_loading", |ui| {
                            opt_num(
                                ui,
                                cx,
                                "/layout/disk_loading",
                                &mut l.disk_loading,
                                layout::DEFAULT_DISK_LOADING,
                                spec(U::Dim(Dim::WingLoading), Rule::Pos),
                            )
                        });
                        ch |= row(ui, "Figure of merit", "layout.figure_of_merit", |ui| {
                            opt_num(
                                ui,
                                cx,
                                "/layout/figure_of_merit",
                                &mut l.figure_of_merit,
                                layout::DEFAULT_FIGURE_OF_MERIT,
                                spec(U::None, Rule::Frac),
                            )
                        });
                    }
                    if ls == LiftSystem::LiftPlusCruise {
                        ch |= row(
                            ui,
                            "Lift unit specific power",
                            "layout.lift_power_specific",
                            |ui| {
                                opt_num(
                                    ui,
                                    cx,
                                    "/layout/lift_power_specific",
                                    &mut l.lift_power_specific,
                                    layout::DEFAULT_LIFT_POWER_SPECIFIC,
                                    spec(U::Label("W/kg"), Rule::Pos),
                                )
                            },
                        );
                    }
                });
            }
            egui::CollapsingHeader::new("Advanced: override the layout factors").id_salt("ovr").show(ui, |ui| {
            hint(ui, "Enable a row to replace the layout's built-in value (shown as the default). Factors multiply the conventional baseline.");
            ch |= overrides_ui(ui, cx, p);
        });
            ch
        },
    )
}

/// Configuration inputs of the jet transport buildup.
fn transport_rows(ui: &mut Ui, cx: &Cx, g: &mut TransportGeometry) -> bool {
    let mut ch = false;
    let fields: [(&str, &str, &mut f64); 6] = [
        ("Aspect ratio", "aspect_ratio", &mut g.aspect_ratio),
        ("Taper ratio", "taper", &mut g.taper),
        ("Wing t/c", "thickness_ratio", &mut g.thickness_ratio),
        ("Quarter-chord sweep, deg", "sweep_deg", &mut g.sweep_deg),
        (
            "Fuselage length, m",
            "fuselage_length_m",
            &mut g.fuselage_length_m,
        ),
        (
            "Fuselage diameter, m",
            "fuselage_diameter_m",
            &mut g.fuselage_diameter_m,
        ),
    ];
    for (label, key, value) in fields {
        ch |= row(ui, label, "weights.transport", |ui| {
            let path = format!("/weight_model/{key}");
            num(ui, cx, &path, value, spec(U::None, Rule::Any))
        });
    }
    for (label, value) in [
        ("Passenger seats", &mut g.seats),
        ("Engines", &mut g.engines),
        ("Cabin decks", &mut g.decks),
    ] {
        ch |= row(ui, label, "weights.transport", |ui| {
            ui.add(egui::DragValue::new(value).range(0..=1000))
                .changed()
        });
    }
    ch
}

fn wm_kind(w: &WeightModel) -> usize {
    match w {
        WeightModel::Simple => 0,
        WeightModel::Raymer { .. } => 1,
        WeightModel::RaymerCustom { .. } => 2,
        WeightModel::Roskam { .. } => 3,
        WeightModel::RoskamCustom { .. } => 4,
        WeightModel::Fitted { .. } => 5,
        WeightModel::TorenbeekTransport(_) => 6,
    }
}
const WM_KINDS: [&str; 7] = [
    "Simple (fractions and specific masses)",
    "Raymer, by class (Table 3.1)",
    "Raymer, custom A and C",
    "Roskam Class I, by class",
    "Roskam, custom A and B",
    "Fitted to the aircraft database",
    "Jet transport buildup (Torenbeek)",
];

pub fn weights(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    card(
        ui,
        "sec_weights",
        "Weight model",
        WM_KINDS[wm_kind(&p.weight_model)],
        false,
        |ui| {
            let mut ch = false;
            grid(ui, "g_wm", |ui| {
                ch |= row(ui, "Model", "weights.model", |ui| {
                    let before = wm_kind(&p.weight_model);
                    let mut k = before;
                    egui::ComboBox::from_id_salt("wmk")
                        .width(260.0)
                        .selected_text(WM_KINDS[k])
                        .show_ui(ui, |ui| {
                            for (i, l) in WM_KINDS.iter().enumerate() {
                                ui.selectable_value(&mut k, i, *l);
                            }
                        });
                    if k != before {
                        let adj = p.weight_model.adjust();
                        p.weight_model = match k {
                            0 => WeightModel::Simple,
                            1 => WeightModel::Raymer {
                                class: RaymerClass::all()[0],
                                composite: false,
                                variable_sweep: false,
                                adjust: adj,
                            },
                            2 => WeightModel::RaymerCustom {
                                a: 0.97,
                                c: -0.06,
                                composite: false,
                                variable_sweep: false,
                                adjust: adj,
                            },
                            3 => WeightModel::Roskam {
                                class: RoskamClass::all()[0],
                                adjust: adj,
                            },
                            4 => WeightModel::RoskamCustom {
                                a: 0.2,
                                b: 0.95,
                                adjust: adj,
                            },
                            5 => WeightModel::Fitted {
                                class: FittedClass::all()[0],
                                adjust: adj,
                            },
                            _ => WeightModel::TorenbeekTransport(TransportGeometry::default()),
                        };
                    }
                    k != before
                });
                match &mut p.weight_model {
                    WeightModel::Simple => {}
                    WeightModel::Raymer {
                        class,
                        composite,
                        variable_sweep,
                        ..
                    } => {
                        ch |= row(ui, "Aircraft class", "weights.class", |ui| {
                            pick(
                                ui,
                                "rc",
                                class,
                                &RaymerClass::all()
                                    .iter()
                                    .map(|c| (*c, c.label()))
                                    .collect::<Vec<_>>(),
                                260.0,
                            )
                        });
                        ch |= row(ui, "Options", "weights.options", |ui| {
                            let a = ui
                                .checkbox(composite, "composite structure (×0.95)")
                                .changed();
                            a | ui
                                .checkbox(variable_sweep, "variable sweep (×1.04)")
                                .changed()
                        });
                    }
                    WeightModel::RaymerCustom {
                        a,
                        c,
                        composite,
                        variable_sweep,
                        ..
                    } => {
                        ch |= row(
                            ui,
                            "A (We/W0 = A·W0^C, W0 in kg)",
                            "weights.raymer_custom",
                            |ui| num(ui, cx, "/weight_model/a", a, spec(U::None, Rule::Pos)),
                        );
                        ch |= row(ui, "C (negative)", "weights.raymer_custom", |ui| {
                            num(
                                ui,
                                cx,
                                "/weight_model/c",
                                c,
                                spec(U::None, Rule::Any).typ(-0.3, 0.0),
                            )
                        });
                        ch |= row(ui, "Options", "weights.options", |ui| {
                            let x = ui
                                .checkbox(composite, "composite structure (×0.95)")
                                .changed();
                            x | ui
                                .checkbox(variable_sweep, "variable sweep (×1.04)")
                                .changed()
                        });
                    }
                    WeightModel::Roskam { class, .. } => {
                        ch |= row(ui, "Aircraft class", "weights.class", |ui| {
                            pick(
                                ui,
                                "rk",
                                class,
                                &RoskamClass::all()
                                    .iter()
                                    .map(|c| (*c, c.label()))
                                    .collect::<Vec<_>>(),
                                260.0,
                            )
                        });
                    }
                    WeightModel::Fitted { class, .. } => {
                        ch |= row(ui, "Aircraft class", "weights.class", |ui| {
                            pick(
                                ui,
                                "fc",
                                class,
                                &FittedClass::all()
                                    .iter()
                                    .map(|c| (*c, c.label()))
                                    .collect::<Vec<_>>(),
                                260.0,
                            )
                        });
                        let r = class.row();
                        ui.label("");
                        ui.label(format!(
                            "{} aircraft, {:.0} % rms scatter, {:.0} to {:.0} kg",
                            r.n,
                            100.0 * r.rms,
                            r.w0_min,
                            r.w0_max
                        ));
                        ui.end_row();
                    }
                    WeightModel::TorenbeekTransport(g) => {
                        ch |= transport_rows(ui, cx, g);
                    }
                    WeightModel::RoskamCustom { a, b, .. } => {
                        ch |= row(
                            ui,
                            "A (log10 We = (log10 W0 - A)/B, lb)",
                            "weights.roskam_custom",
                            |ui| num(ui, cx, "/weight_model/a", a, spec(U::None, Rule::Any)),
                        );
                        ch |= row(ui, "B", "weights.roskam_custom", |ui| {
                            num(
                                ui,
                                cx,
                                "/weight_model/b",
                                b,
                                spec(U::None, Rule::Pos).typ(0.7, 1.2),
                            )
                        });
                    }
                }
                // The buildup already depends on W/S and T/W, so it takes no reference point.
                if !p.weight_model.is_simple()
                    && !matches!(p.weight_model, WeightModel::TorenbeekTransport(_))
                {
                    let axis = loading_unit(p);
                    let adj = match &mut p.weight_model {
                        WeightModel::Raymer { adjust, .. }
                        | WeightModel::RaymerCustom { adjust, .. }
                        | WeightModel::Fitted { adjust, .. }
                        | WeightModel::Roskam { adjust, .. }
                        | WeightModel::RoskamCustom { adjust, .. } => adjust,
                        WeightModel::Simple | WeightModel::TorenbeekTransport(_) => unreachable!(),
                    };
                    ch |= row(
                        ui,
                        "Reference T/W (or P/W)",
                        "weights.reference_loading",
                        |ui| {
                            opt_num(
                                ui,
                                cx,
                                "/weight_model/reference_loading",
                                &mut adj.reference_loading,
                                0.5,
                                spec(axis, Rule::Pos),
                            )
                        },
                    );
                    ch |= row(
                        ui,
                        "Reference wing loading",
                        "weights.reference_wing_loading",
                        |ui| {
                            opt_num(
                                ui,
                                cx,
                                "/weight_model/reference_wing_loading",
                                &mut adj.reference_wing_loading,
                                3000.0,
                                spec(U::Dim(Dim::WingLoading), Rule::Pos),
                            )
                        },
                    );
                }
            });
            if p.weight_model.is_simple() {
                hint(ui, "The simple model uses the Masses card: fixed fraction, wing mass per area and engine specific mass.");
            } else {
                for (n, d) in WeightModel::all() {
                    if p.weight_model.label().to_lowercase().contains(n) {
                        hint(ui, d);
                    }
                }
                if let Some(f) = p.weight_model.empty_fraction(10_000.0) {
                    hint(
                        ui,
                        format!("Empty-weight fraction at W0 = 10 000 kg: {f:.3}"),
                    );
                }
                ui.horizontal(|ui| {
                    hint(
                        ui,
                        if matches!(p.weight_model, WeightModel::TorenbeekTransport(_)) {
                            "Error band: 8 percent (rms) on the empty weight of 54 airliners."
                        } else {
                            "Error band: benchmark empty weights came out 2 to 39 percent low, never high."
                        },
                    );
                    ui.label(RichText::new("?").weak().small()).on_hover_text(
                        "In the real-aircraft benchmarks the statistical fits came out 2 to 39 percent below the published empty weight, never above. Fits applied to the class they were built from (Roskam 737-800, Raymer F-16) were within 6 percent; mismatched classes or extrapolation (Raymer jet transport on a 737 or 777, a pressurized single turboprop on the Roskam regional turboprop row) were 20 to 40 percent low. Check the class against your aircraft; see the Benchmarks page of the user guide.",
                    );
                });
            }
            ch
        },
    )
}

// -------------------------------------------------------------------- survivability

fn check(ui: &mut Ui, v: &mut bool, label: &str) -> bool {
    ui.checkbox(v, label).changed()
}

/// `[survivability]`: first-look RCS and IR (report only; does not feed sizing).
pub fn survivability(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::survivability::{IrBand, Survivability};
    let est = p.survivability_estimate();
    let sum = match (&p.survivability, &est) {
        (Some(_), Some(e)) => {
            let nose = e.summaries.first();
            let peak = e.summaries.last();
            format!(
                "nose {:.1} dBsm · peak {:.1} dBsm (report only)",
                nose.map_or(0.0, |r| r.dbsm),
                peak.map_or(0.0, |r| r.dbsm)
            )
        }
        _ => "off".to_string(),
    };
    card(
        ui,
        "sec_surv",
        "Survivability (radar and IR)",
        &sum,
        false,
        |ui| {
            let mut ch = false;
            if p.survivability.is_none() {
                hint(
                ui,
                "A rough radar cross section from simple shapes and the detection range it implies. Report only: it does not change sizing or the optimizer.",
            );
                if ui.button("Add survivability first look").clicked() {
                    p.survivability = Some(Survivability {
                        frequency_ghz: 10.0,
                        fuselage_length: Qty(12.0),
                        fuselage_diameter: Qty(1.2),
                        fin_count: 2,
                        fin_area_m2: 1.5,
                        fin_cant_deg: 0.0,
                        edge_length: Qty(4.0),
                        edge_sweep_deg: 40.0,
                        inlet_area_m2: 0.3,
                        inlet_exposure: 1.0,
                        dihedral_count: 0,
                        dihedral_side: Qty(0.0),
                        sphere_diameter: Qty(0.0),
                        include_external_stores: true,
                        shaping_reduction_db: 0.0,
                        ram_reduction_db: 0.0,
                        lobe_width_deg: 5.0,
                        reference_rcs_m2: 1.0,
                        reference_range_km: 100.0,
                        ir: None,
                    });
                    ch = true;
                }
                return ch;
            }
            let mut remove = false;
            if let Some(s) = p.survivability.as_mut() {
                let len = U::Dim(Dim::Length);
                grid(ui, "g_surv", |ui| {
                    ch |= row(ui, "Radar frequency (GHz)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/frequency_ghz",
                            &mut s.frequency_ghz,
                            spec(U::None, Rule::Pos).typ(1.0, 40.0),
                        )
                    });
                    ch |= row(ui, "Fuselage length", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/fuselage_length",
                            &mut s.fuselage_length.0,
                            spec(len, Rule::Pos).typ(2.0, 60.0),
                        )
                    });
                    ch |= row(ui, "Fuselage diameter", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/fuselage_diameter",
                            &mut s.fuselage_diameter.0,
                            spec(len, Rule::Pos).typ(0.3, 8.0),
                        )
                    });
                    ch |= row(ui, "Vertical tails", "mil.survivability", |ui| {
                        let mut n = s.fin_count as usize;
                        let c = count(ui, cx, "/survivability/fin_count", &mut n, 0, 8);
                        s.fin_count = n as u32;
                        c
                    });
                    ch |= row(ui, "Area of each tail (m2)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/fin_area_m2",
                            &mut s.fin_area_m2,
                            spec(U::None, Rule::NonNeg).typ(0.0, 30.0),
                        )
                    });
                    ch |= row(ui, "Tail cant (deg)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/fin_cant_deg",
                            &mut s.fin_cant_deg,
                            spec(U::None, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Aligned edge length", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/edge_length",
                            &mut s.edge_length.0,
                            spec(len, Rule::NonNeg).typ(0.0, 30.0),
                        )
                    });
                    ch |= row(ui, "Edge sweep (deg)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/edge_sweep_deg",
                            &mut s.edge_sweep_deg,
                            spec(U::None, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Inlet face area (m2)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/inlet_area_m2",
                            &mut s.inlet_area_m2,
                            spec(U::None, Rule::NonNeg).typ(0.0, 4.0),
                        )
                    });
                    ch |= row(ui, "Inlet exposure (0 to 1)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/inlet_exposure",
                            &mut s.inlet_exposure,
                            spec(U::None, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Dihedral corners", "mil.survivability", |ui| {
                        let mut n = s.dihedral_count as usize;
                        let c = count(ui, cx, "/survivability/dihedral_count", &mut n, 0, 16);
                        s.dihedral_count = n as u32;
                        c
                    });
                    ch |= row(ui, "Dihedral plate side", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/dihedral_side",
                            &mut s.dihedral_side.0,
                            spec(len, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Radome sphere diameter", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/sphere_diameter",
                            &mut s.sphere_diameter.0,
                            spec(len, Rule::NonNeg),
                        )
                    });
                    ch |= row(ui, "Shaping credit (dB)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/shaping_reduction_db",
                            &mut s.shaping_reduction_db,
                            spec(U::None, Rule::NonNeg).typ(0.0, 30.0),
                        )
                    });
                    ch |= row(ui, "RAM credit (dB)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/ram_reduction_db",
                            &mut s.ram_reduction_db,
                            spec(U::None, Rule::NonNeg).typ(0.0, 20.0),
                        )
                    });
                    ch |= row(ui, "Lobe half-width (deg)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/lobe_width_deg",
                            &mut s.lobe_width_deg,
                            spec(U::None, Rule::Min(0.5)).typ(1.0, 15.0),
                        )
                    });
                    ch |= row(ui, "Reference RCS (m2)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/reference_rcs_m2",
                            &mut s.reference_rcs_m2,
                            spec(U::None, Rule::Pos),
                        )
                    });
                    ch |= row(ui, "Reference range (km)", "mil.survivability", |ui| {
                        num(
                            ui,
                            cx,
                            "/survivability/reference_range_km",
                            &mut s.reference_range_km,
                            spec(U::None, Rule::Pos),
                        )
                    });
                });
                ch |= check(
                    ui,
                    &mut s.include_external_stores,
                    "Add external stores as cylinders",
                );
                ui.separator();
                let mut ir_on = s.ir.is_some();
                if ui
                    .checkbox(&mut ir_on, "Infrared first look (nozzle and plume)")
                    .changed()
                {
                    s.ir = ir_on.then_some(acd_core::survivability::Ir {
                        band: IrBand::Mwir,
                        nozzle_temp_k: 900.0,
                        nozzle_area_m2: 0.3,
                        nozzle_emissivity: 0.9,
                        plume_temp_k: 750.0,
                        plume_area_m2: 1.0,
                        plume_emissivity: 0.1,
                        reference_intensity_w_sr: 1000.0,
                        reference_range_km: 20.0,
                    });
                    ch = true;
                }
                if let Some(ir) = s.ir.as_mut() {
                    grid(ui, "g_surv_ir", |ui| {
                        ch |= row(ui, "Band", "mil.survivability", |ui| {
                            pick(
                                ui,
                                "ir_band",
                                &mut ir.band,
                                &[
                                    (IrBand::Mwir, "MWIR 3 to 5 um"),
                                    (IrBand::Lwir, "LWIR 8 to 12 um"),
                                ],
                                150.0,
                            )
                        });
                        ch |= row(ui, "Nozzle temperature (K)", "mil.survivability", |ui| {
                            num(
                                ui,
                                cx,
                                "/survivability/ir/nozzle_temp_k",
                                &mut ir.nozzle_temp_k,
                                spec(U::None, Rule::Pos).typ(300.0, 2000.0),
                            )
                        });
                        ch |= row(ui, "Nozzle area (m2)", "mil.survivability", |ui| {
                            num(
                                ui,
                                cx,
                                "/survivability/ir/nozzle_area_m2",
                                &mut ir.nozzle_area_m2,
                                spec(U::None, Rule::NonNeg),
                            )
                        });
                        ch |= row(ui, "Plume temperature (K)", "mil.survivability", |ui| {
                            num(
                                ui,
                                cx,
                                "/survivability/ir/plume_temp_k",
                                &mut ir.plume_temp_k,
                                spec(U::None, Rule::NonNeg),
                            )
                        });
                        ch |= row(ui, "Plume area (m2)", "mil.survivability", |ui| {
                            num(
                                ui,
                                cx,
                                "/survivability/ir/plume_area_m2",
                                &mut ir.plume_area_m2,
                                spec(U::None, Rule::NonNeg),
                            )
                        });
                        ch |= row(
                            ui,
                            "Reference intensity (W/sr)",
                            "mil.survivability",
                            |ui| {
                                num(
                                    ui,
                                    cx,
                                    "/survivability/ir/reference_intensity_w_sr",
                                    &mut ir.reference_intensity_w_sr,
                                    spec(U::None, Rule::Pos),
                                )
                            },
                        );
                        ch |= row(ui, "Reference range (km)", "mil.survivability", |ui| {
                            num(
                                ui,
                                cx,
                                "/survivability/ir/reference_range_km",
                                &mut ir.reference_range_km,
                                spec(U::None, Rule::Pos),
                            )
                        });
                    });
                }
                if let Some(e) = &est {
                    ui.separator();
                    for c in &e.contributors {
                        hint(ui, format!("{}: peak {:.1} dBsm", c.name, c.peak_dbsm));
                    }
                    for r in &e.summaries {
                        ui.label(
                            RichText::new(format!(
                                "{}: {:.1} dBsm, detected at {:.0} km",
                                r.label, r.dbsm, r.detection_range_km
                            ))
                            .small(),
                        );
                    }
                    if let Some(i) = &e.ir {
                        ui.label(
                            RichText::new(format!(
                                "IR {}: {:.0} W/sr, detected at {:.1} km",
                                i.band, i.total_w_sr, i.detection_range_km
                            ))
                            .small(),
                        );
                    }
                }
                remove = ui.button("Remove survivability").clicked();
            }
            if remove {
                p.survivability = None;
                ch = true;
            }
            hint(ui, "Report only. A rough shape-sum estimate; it never feeds the sizing or the optimizer.");
            ch
        },
    )
}

// -------------------------------------------------------------------- stores

/// `[[stores]]` and `[store_options]`: bay sizing, external drag and total store mass (report only).
pub fn stores(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::stores::{self, Carriage, StoreOptions};
    let opts = p.store_opts();
    let r = stores::size(&p.stores, &opts);
    let sum = if p.stores.is_empty() {
        "none".to_string()
    } else {
        format!(
            "{:.0} kg · bay {:.2} m3 · D/q {:.3} m2 (report only)",
            r.total_mass, r.bay_volume, r.external_drag_area
        )
    };
    card(
        ui,
        "sec_stores",
        "Stores and weapons bay",
        &sum,
        false,
        |ui| {
            let mut ch = false;
            let mut act = None;
            let n = p.stores.len();
            for (i, s) in p.stores.iter_mut().enumerate() {
                ui.push_id(("store", i), |ui| {
                    egui::Frame::new()
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .corner_radius(4.0)
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ch |= ui
                                    .add(TextEdit::singleline(&mut s.name).desired_width(150.0))
                                    .changed();
                                ch |= pick(
                                    ui,
                                    "carr",
                                    &mut s.carriage,
                                    &[
                                        (Carriage::Internal, "internal"),
                                        (Carriage::External, "external"),
                                    ],
                                    90.0,
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        act = act.take().or(row_buttons(ui, i, n));
                                    },
                                );
                            });
                            ui.horizontal_wrapped(|ui| {
                                let mut c = s.count as usize;
                                ui.label("count");
                                ch |= count(ui, cx, &format!("/stores/{i}/count"), &mut c, 1, 500);
                                s.count = c as u32;
                                ui.label("mass each");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("/stores/{i}/mass"),
                                    &mut s.mass.0,
                                    spec(U::Dim(Dim::Mass), Rule::Pos),
                                );
                                ui.label("length");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("/stores/{i}/length"),
                                    &mut s.length.0,
                                    spec(U::Dim(Dim::Length), Rule::Pos),
                                );
                                ui.label("diameter");
                                ch |= num(
                                    ui,
                                    cx,
                                    &format!("/stores/{i}/diameter"),
                                    &mut s.diameter.0,
                                    spec(U::Dim(Dim::Length), Rule::Pos),
                                );
                            });
                        });
                });
            }
            match act {
                Some(Act::Move(from, to)) => {
                    if from != to && from < p.stores.len() && to < p.stores.len() {
                        let x = p.stores.remove(from);
                        p.stores.insert(to, x);
                        ch = true;
                    }
                }
                Some(Act::Del(i)) => {
                    p.stores.remove(i);
                    ch = true;
                }
                Some(Act::Dup(i)) => {
                    let c = p.stores[i].clone();
                    p.stores.insert(i + 1, c);
                    ch = true;
                }
                Some(Act::Up(i)) => {
                    p.stores.swap(i, i - 1);
                    ch = true;
                }
                Some(Act::Down(i)) => {
                    p.stores.swap(i, i + 1);
                    ch = true;
                }
                None => {}
            }
            ui.horizontal(|ui| {
                ui.label("Add from the public table:");
                egui::ComboBox::from_id_salt("store_add")
                    .selected_text("choose a store")
                    .show_ui(ui, |ui| {
                        for k in stores::KNOWN_STORES {
                            if ui
                                .selectable_label(false, k.name)
                                .on_hover_text(k.source)
                                .clicked()
                            {
                                let carriage = if k.diameter_m < 0.2 {
                                    Carriage::Internal
                                } else {
                                    Carriage::External
                                };
                                p.stores.push(k.to_store(1, carriage));
                                ch = true;
                            }
                        }
                    });
                if ui.button("Add blank").clicked() {
                    p.stores.push(stores::Store {
                        name: "store".into(),
                        count: 1,
                        mass: Qty(100.0),
                        length: Qty(2.0),
                        diameter: Qty(0.25),
                        carriage: Carriage::External,
                    });
                    ch = true;
                }
            });
            let mut o = opts.clone();
            grid(ui, "g_store_opt", |ui| {
                ch |= row(ui, "Bay columns abreast", "mil.stores", |ui| {
                    let mut a = o.abreast as usize;
                    let c = count(ui, cx, "/store_options/abreast", &mut a, 1, 8);
                    o.abreast = a as u32;
                    c
                });
                ch |= row(ui, "Bay clearance (fraction)", "mil.stores", |ui| {
                    num(
                        ui,
                        cx,
                        "/store_options/clearance",
                        &mut o.clearance,
                        spec(U::None, Rule::NonNeg).typ(0.0, 0.3),
                    )
                });
                ch |= row(ui, "Store drag on frontal area", "mil.stores", |ui| {
                    num(
                        ui,
                        cx,
                        "/store_options/cd_frontal",
                        &mut o.cd_frontal,
                        spec(U::None, Rule::Pos).typ(0.1, 0.6),
                    )
                });
                ch |= row(ui, "Pylon drag area (m2)", "mil.stores", |ui| {
                    num(
                        ui,
                        cx,
                        "/store_options/pylon_drag_area",
                        &mut o.pylon_drag_area,
                        spec(U::None, Rule::NonNeg),
                    )
                });
                ch |= row(ui, "Interference factor", "mil.stores", |ui| {
                    num(
                        ui,
                        cx,
                        "/store_options/interference",
                        &mut o.interference,
                        spec(U::None, Rule::Min(1.0)).typ(1.0, 1.5),
                    )
                });
            });
            if o != opts {
                p.store_options = if o == StoreOptions::default() {
                    None
                } else {
                    Some(o)
                };
            }
            if !p.stores.is_empty() {
                let r = stores::size(&p.stores, &p.store_opts());
                hint(
                ui,
                format!(
                    "Total {:.0} kg (internal {:.0}, external {:.0}) against masses.payload {:.0} kg.",
                    r.total_mass, r.internal_mass, r.external_mass, p.masses.payload.0
                ),
            );
                if r.internal_count > 0 {
                    hint(
                        ui,
                        format!(
                            "Internal bay {:.2} m long x {:.2} m wide x {:.2} m high = {:.2} m3.",
                            r.bay_length, r.bay_width, r.bay_height, r.bay_volume
                        ),
                    );
                }
                if r.external_count > 0 {
                    hint(ui, format!("External drag area D/q {:.3} m2: add D/q divided by the wing area to CD0 if you want it in the polar.", r.external_drag_area));
                }
            }
            hint(
                ui,
                "Report only: sizing still uses masses.payload and the Aerodynamics polar.",
            );
            ch
        },
    )
}

/// Remember the project as it was before a requirements set was imported. The app takes it after the
/// editor returns and saves an automatic snapshot, so the import can be undone from the Versions tab.
fn stash_before_import(ui: &Ui, p: &Project) {
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(crate::PRE_IMPORT), Some(p.clone())));
}

// ----------------------------------------------------------- solar and powertrain

/// One numeric row of a form grid (label with help tip, then the field).
fn nrow(ui: &mut Ui, cx: &Cx, topic: &str, label: &str, path: &str, v: &mut f64, s: Spec) -> bool {
    row(ui, label, topic, |ui| num(ui, cx, path, v, s))
}

/// An `Option<Qty>` row: a checkbox plus a field, in SI inside the project.
#[allow(clippy::too_many_arguments)]
fn qrow<const D: u8>(
    ui: &mut Ui,
    cx: &Cx,
    topic: &str,
    label: &str,
    path: &str,
    v: &mut Option<Qty<D>>,
    default: f64,
    s: Spec,
    note: &str,
) -> bool {
    let mut o = v.map(|q| q.0);
    let c = row(ui, label, topic, |ui| {
        opt_num_note(ui, cx, path, &mut o, default, s, Some(note))
    });
    *v = o.map(Qty);
    c
}

/// `[solar]`: the solar-electric energy balance (HALE and solar UAVs).
pub fn solar(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut on = p.solar.is_some();
    let mut s = p.solar.clone().unwrap_or_default();
    let before = s.clone();
    let sum = if on {
        format!(
            "lat {:.0} deg, day {}, battery {:.0} Wh/kg",
            s.latitude_deg, s.day_of_year, s.battery_specific_energy
        )
    } else {
        "off".to_string()
    };
    let mut toggled = false;
    card(ui, "sec_solar", "Solar energy balance", &sum, false, |ui| {
        let ch = &mut false;
        let t = "buildup.solar";
        if ui
            .checkbox(&mut on, "Include a solar study ([solar])")
            .changed()
        {
            toggled = true;
            *ch = true;
        }
        if !on {
            hint(
                    ui,
                    "Day-night energy balance of a solar-electric aircraft: array output, night battery, required array and seasonal margin. Report only; it does not change the sizing.",
                );
            return *ch;
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Sun and flight").strong());
        grid(ui, "g_solar_sun", |ui| {
            *ch |= nrow(
                ui,
                cx,
                t,
                "Latitude (deg N)",
                "/solar/latitude_deg",
                &mut s.latitude_deg,
                spec(U::Label("deg"), Rule::Min(-90.0)),
            );
            *ch |= row(ui, "Day of year", t, |ui| {
                let mut d = s.day_of_year as usize;
                let c = count(ui, cx, "/solar/day_of_year", &mut d, 1, 365);
                s.day_of_year = d as u32;
                c
            });
            let mut alt = s.altitude.0;
            *ch |= nrow(
                ui,
                cx,
                t,
                "Cruise altitude",
                "/solar/altitude",
                &mut alt,
                spec(LEN, Rule::NonNeg),
            );
            s.altitude = Qty(alt);
            let mut v = s.speed.0;
            *ch |= nrow(
                ui,
                cx,
                t,
                "Cruise speed",
                "/solar/speed",
                &mut v,
                spec(SPD, Rule::NonNeg),
            );
            s.speed = Qty(v);
            *ch |= qrow(
                ui,
                cx,
                t,
                "Night speed",
                "/solar/night_speed",
                &mut s.night_speed,
                15.0,
                spec(SPD, Rule::Pos),
                "same as by day",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Night descent",
                "/solar/night_descent",
                &mut s.night_descent,
                5000.0,
                spec(LEN, Rule::Pos),
                "holds altitude",
            );
            *ch |= row(ui, "Wing area", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/solar/wing_area_m2",
                    &mut s.wing_area_m2,
                    20.0,
                    spec(U::Dim(Dim::Area), Rule::Pos),
                    Some("the sized wing area"),
                )
            });
            *ch |= qrow(
                ui,
                cx,
                t,
                "Mass at cruise",
                "/solar/mass",
                &mut s.mass,
                500.0,
                spec(U::Dim(Dim::Mass), Rule::Pos),
                "the sized takeoff mass",
            );
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Array").strong());
        grid(ui, "g_solar_array", |ui| {
            let f = Rule::Frac;
            *ch |= nrow(
                ui,
                cx,
                t,
                "Cell coverage",
                "/solar/cell_coverage",
                &mut s.cell_coverage,
                spec(U::None, f).typ(0.5, 0.9),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Cell efficiency",
                "/solar/cell_efficiency",
                &mut s.cell_efficiency,
                spec(U::None, f).typ(0.18, 0.30),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Array efficiency",
                "/solar/array_efficiency",
                &mut s.array_efficiency,
                spec(U::None, f).typ(0.85, 0.97),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Clear-sky transmittance",
                "/solar/clear_sky_transmittance",
                &mut s.clear_sky_transmittance,
                spec(U::None, f).typ(0.7, 0.8),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Array mass per area",
                "/solar/array_mass_per_area",
                &mut s.array_mass_per_area,
                spec(U::Label("kg/m2"), Rule::NonNeg).typ(0.3, 0.8),
            );
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Battery and drive").strong());
        grid(ui, "g_solar_batt", |ui| {
            *ch |= nrow(
                ui,
                cx,
                t,
                "Battery specific energy",
                "/solar/battery_specific_energy",
                &mut s.battery_specific_energy,
                spec(U::Label("Wh/kg"), Rule::Pos).typ(100.0, 400.0),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Round-trip efficiency",
                "/solar/battery_round_trip",
                &mut s.battery_round_trip,
                spec(U::None, Rule::Frac).typ(0.85, 0.97),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Usable fraction",
                "/solar/battery_usable_fraction",
                &mut s.battery_usable_fraction,
                spec(U::None, Rule::Frac).typ(0.8, 0.95),
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Battery mass",
                "/solar/battery_mass",
                &mut s.battery_mass,
                100.0,
                spec(U::Dim(Dim::Mass), Rule::Pos),
                "sized for the night",
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Drive efficiency",
                "/solar/drive_efficiency",
                &mut s.drive_efficiency,
                spec(U::None, Rule::Frac).typ(0.6, 0.8),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Payload power",
                "/solar/payload_power_w",
                &mut s.payload_power_w,
                spec(U::Label("W"), Rule::NonNeg),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Avionics power",
                "/solar/avionics_power_w",
                &mut s.avionics_power_w,
                spec(U::Label("W"), Rule::NonNeg),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Required margin",
                "/solar/required_margin",
                &mut s.required_margin,
                spec(U::None, Rule::Pos).typ(1.0, 1.2),
            );
        });
        hint(
                ui,
                "Most values are placeholders until you replace them. Stored as [solar]; results are on the Energy tab.",
            );
        *ch
    });
    if toggled || (on && s != before) {
        p.solar = on.then_some(s);
        return true;
    }
    false
}

/// `[powertrain]`: all-electric and hybrid architectures re-sized against the fuel baseline.
pub fn powertrain(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut on = p.powertrain.is_some();
    let mut s = p.powertrain.clone().unwrap_or_default();
    let before = s.clone();
    let sum = if on {
        format!("battery {:.0} Wh/kg", s.battery_specific_energy)
    } else {
        "off".to_string()
    };
    let mut toggled = false;
    card(
        ui,
        "sec_powertrain",
        "Electric and hybrid powertrain",
        &sum,
        false,
        |ui| {
            let ch = &mut false;
            let t = "buildup.powertrain";
            if ui
                .checkbox(&mut on, "Include a powertrain study ([powertrain])")
                .changed()
            {
                toggled = true;
                *ch = true;
            }
            if !on {
                hint(
                    ui,
                    "Re-sizes the design as all-electric, series hybrid and parallel hybrid and compares it with the fuel baseline. Report only; it does not change the sizing.",
                );
                return *ch;
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Battery").strong());
            grid(ui, "g_pt_batt", |ui| {
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Specific energy",
                    "/powertrain/battery_specific_energy",
                    &mut s.battery_specific_energy,
                    spec(U::Label("Wh/kg"), Rule::Pos).typ(100.0, 300.0),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Specific power",
                    "/powertrain/battery_specific_power",
                    &mut s.battery_specific_power,
                    spec(U::Label("W/kg"), Rule::Pos).typ(500.0, 3000.0),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Usable fraction",
                    "/powertrain/battery_usable_fraction",
                    &mut s.battery_usable_fraction,
                    spec(U::None, Rule::Frac).typ(0.8, 0.95),
                );
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Machines").strong());
            grid(ui, "g_pt_mach", |ui| {
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Motor specific power",
                    "/powertrain/motor_specific_power",
                    &mut s.motor_specific_power,
                    spec(U::Label("kW/kg"), Rule::Pos).typ(2.0, 10.0),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Inverter specific power",
                    "/powertrain/inverter_specific_power",
                    &mut s.inverter_specific_power,
                    spec(U::Label("kW/kg"), Rule::Pos).typ(5.0, 20.0),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Generator specific power",
                    "/powertrain/generator_specific_power",
                    &mut s.generator_specific_power,
                    spec(U::Label("kW/kg"), Rule::Pos).typ(2.0, 10.0),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Cooling mass per kW lost",
                    "/powertrain/cooling_mass_per_kw",
                    &mut s.cooling_mass_per_kw,
                    spec(U::Label("kg/kW"), Rule::NonNeg).typ(0.05, 0.2),
                );
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Efficiencies").strong());
            grid(ui, "g_pt_eff", |ui| {
                let f = Rule::Frac;
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Inverter",
                    "/powertrain/inverter_efficiency",
                    &mut s.inverter_efficiency,
                    spec(U::None, f).typ(0.95, 0.99),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Motor",
                    "/powertrain/motor_efficiency",
                    &mut s.motor_efficiency,
                    spec(U::None, f).typ(0.9, 0.97),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Gearbox",
                    "/powertrain/gearbox_efficiency",
                    &mut s.gearbox_efficiency,
                    spec(U::None, f).typ(0.95, 0.99),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Generator and rectifier",
                    "/powertrain/generator_efficiency",
                    &mut s.generator_efficiency,
                    spec(U::None, f).typ(0.9, 0.96),
                );
                *ch |= row(ui, "Propeller", t, |ui| {
                    opt_num_note(
                        ui,
                        cx,
                        "/powertrain/propeller_efficiency",
                        &mut s.propeller_efficiency,
                        0.8,
                        spec(U::None, f).typ(0.6, 0.9),
                        Some("from [propulsion] eta"),
                    )
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Hybrid engine").strong());
            grid(ui, "g_pt_hyb", |ui| {
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Engine thermal efficiency",
                    "/powertrain/engine_thermal_efficiency",
                    &mut s.engine_thermal_efficiency,
                    spec(U::None, Rule::Frac).typ(0.25, 0.40),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Fuel specific energy",
                    "/powertrain/fuel_specific_energy",
                    &mut s.fuel_specific_energy,
                    spec(U::Label("Wh/kg"), Rule::Pos).typ(11_000.0, 12_500.0),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Battery energy share",
                    "/powertrain/battery_energy_fraction",
                    &mut s.battery_energy_fraction,
                    spec(U::None, Rule::NonNeg).typ(0.1, 0.5),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Battery power share",
                    "/powertrain/battery_power_fraction",
                    &mut s.battery_power_fraction,
                    spec(U::None, Rule::NonNeg).typ(0.1, 0.5),
                );
            });
            hint(
                ui,
                "Most values are placeholders until you replace them (Raymer sec. 20.10 for the efficiencies). Stored as [powertrain]; results are on the Energy tab.",
            );
            *ch
        },
    );
    if toggled || (on && s != before) {
        p.powertrain = on.then_some(s);
        return true;
    }
    false
}

/// `[aeroelastics]`: wing divergence and flutter-speed margin against VD (first look).
pub fn aeroelastics(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut on = p.aeroelastics.is_some();
    let mut s = p
        .aeroelastics
        .clone()
        .unwrap_or_else(crate::tab_loads::starter_aeroelastics);
    let before = s.clone();
    let sum = if on {
        format!(
            "torsion {:.1} Hz, AR {:.1}",
            s.torsion_frequency_hz, s.aspect_ratio
        )
    } else {
        "off".to_string()
    };
    let mut toggled = false;
    card(ui, "sec_aeroelastics", "Aeroelastics", &sum, false, |ui| {
        let ch = &mut false;
        let t = "loads.aeroelastics";
        if ui
            .checkbox(&mut on, "Include an aeroelastics check ([aeroelastics])")
            .changed()
        {
            toggled = true;
            *ch = true;
        }
        if !on {
            hint(
                ui,
                "Wing divergence speed and flutter-speed margin against 1.15 x VD from the first torsion frequency. Report only; it does not change the sizing. Shown on the Loads tab.",
            );
            return *ch;
        }
        grid(ui, "g_aeroelastics", |ui| {
            let hz = U::Label("Hz");
            *ch |= nrow(
                ui,
                cx,
                t,
                "Torsion frequency",
                "/aeroelastics/torsion_frequency_hz",
                &mut s.torsion_frequency_hz,
                spec(hz, Rule::Pos),
            );
            *ch |= row(ui, "Bending frequency", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/aeroelastics/bending_frequency_hz",
                    &mut s.bending_frequency_hz,
                    6.0,
                    spec(hz, Rule::Pos),
                    Some("not given"),
                )
            });
            *ch |= nrow(
                ui,
                cx,
                t,
                "Aspect ratio",
                "/aeroelastics/aspect_ratio",
                &mut s.aspect_ratio,
                spec(U::None, Rule::Pos).typ(5.0, 12.0),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Taper ratio",
                "/aeroelastics/taper_ratio",
                &mut s.taper_ratio,
                spec(U::None, Rule::Frac).typ(0.3, 1.0),
            );
            *ch |= row(ui, "Wing mass", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/aeroelastics/wing_mass_kg",
                    &mut s.wing_mass_kg,
                    300.0,
                    spec(U::Dim(Dim::Mass), Rule::Pos),
                    Some("use the fraction"),
                )
            });
            *ch |= row(ui, "Wing mass fraction", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/aeroelastics/wing_mass_fraction",
                    &mut s.wing_mass_fraction,
                    0.09,
                    spec(U::None, Rule::Frac).typ(0.05, 0.15),
                    Some("use the mass"),
                )
            });
            *ch |= row(ui, "Elastic axis offset (e/c)", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/aeroelastics/ea_offset_chords",
                    &mut s.ea_offset_chords,
                    0.1,
                    spec(U::None, Rule::Any).typ(0.0, 0.25),
                    Some("no divergence check"),
                )
            });
            *ch |= row(ui, "Radius of gyration (chords)", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/aeroelastics/radius_of_gyration_chords",
                    &mut s.radius_of_gyration_chords,
                    0.25,
                    spec(U::None, Rule::Pos).typ(0.2, 0.35),
                    Some("no divergence check"),
                )
            });
            *ch |= nrow(
                ui,
                cx,
                t,
                "Lift-curve slope (per rad)",
                "/aeroelastics/cl_alpha_per_rad",
                &mut s.cl_alpha_per_rad,
                spec(U::None, Rule::Pos).typ(4.0, 6.0),
            );
            *ch |= row(ui, "Flutter speed index", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/aeroelastics/flutter_speed_index",
                    &mut s.flutter_speed_index,
                    0.5,
                    spec(U::None, Rule::Pos),
                    Some("no flutter check"),
                )
            });
            *ch |= row(ui, "Dive speed VD", t, |ui| {
                opt_num_note(
                    ui,
                    cx,
                    "/aeroelastics/vd_eas_ms",
                    &mut s.vd_eas_ms,
                    100.0,
                    spec(SPD, Rule::Pos),
                    Some("from [loads]"),
                )
            });
            *ch |= nrow(
                ui,
                cx,
                t,
                "Required factor on VD",
                "/aeroelastics/margin_factor",
                &mut s.margin_factor,
                spec(U::None, Rule::Pos).typ(1.0, 1.3),
            );
        });
        hint(
            ui,
            "Every value is a placeholder until you take it from a ground vibration test or a finite-element model. Stored as [aeroelastics].",
        );
        *ch
    });
    if toggled || (on && s != before) {
        p.aeroelastics = on.then_some(s);
        return true;
    }
    false
}

/// `[performance]`: the usable tank capacity behind the payload-range diagram.
pub fn performance(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    let mut s = p.performance.unwrap_or_default();
    let before = s;
    let sum = match s.tank_capacity {
        Some(t) => {
            let (v, u) = cx.sys.show(Dim::Mass, t.0);
            format!("tank {v:.0} {u}")
        }
        None => "tank: placeholder".to_string(),
    };
    card(
        ui,
        "sec_performance",
        "Payload-range tank",
        &sum,
        false,
        |ui| {
            let ch = &mut false;
            grid(ui, "g_performance", |ui| {
                *ch |= qrow(
                    ui,
                    cx,
                    "buildup.performance",
                    "Usable tank capacity",
                    "/performance/tank_capacity",
                    &mut s.tank_capacity,
                    500.0,
                    spec(U::Dim(Dim::Mass), Rule::Pos),
                    "1.3 x the sized fuel (placeholder)",
                );
            });
            hint(
            ui,
            "Sets the max-fuel and ferry points of the payload-range diagram on the Performance tab. Without it the diagram assumes tanks 30 % larger than the sized fuel load. Stored as [performance].",
        );
            *ch
        },
    );
    if s != before {
        p.performance = if s.tank_capacity.is_none() {
            None
        } else {
            Some(s)
        };
        return true;
    }
    false
}

// ------------------------------------------------- materials and environment

/// `[materials]`: structural material trade (metal against composite).
pub fn materials(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::materials::{table, MaterialsInputs};
    let mut on = p.materials.is_some();
    let mut s = p.materials.clone().unwrap_or_default();
    let before = s.clone();
    let sum = if on {
        format!("baseline {}", s.baseline)
    } else {
        "off".to_string()
    };
    let mut toggled = false;
    card(
        ui,
        "sec_materials",
        "Structural materials",
        &sum,
        false,
        |ui| {
            let ch = &mut false;
            let t = "buildup.materials";
            if ui
                .checkbox(&mut on, "Include a materials trade ([materials])")
                .changed()
            {
                toggled = true;
                *ch = true;
            }
            if !on {
                hint(
                ui,
                "Compare metals and composites on structure mass, takeoff-mass growth and cost against a baseline. Report only; it does not change the sizing. Results are on the Vehicle studies tab.",
            );
                return *ch;
            }
            let all = table();
            grid(ui, "g_materials", |ui| {
                *ch |= row(ui, "Baseline material", t, |ui| {
                    let label = all
                        .iter()
                        .find(|m| m.key == s.baseline)
                        .map_or(s.baseline.clone(), |m| m.label.clone());
                    let before = s.baseline.clone();
                    egui::ComboBox::from_id_salt("materials_baseline")
                        .width(240.0)
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for m in &all {
                                ui.selectable_value(&mut s.baseline, m.key.clone(), &m.label);
                            }
                        });
                    s.baseline != before
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Baseline cost (per kg)",
                    "/materials/baseline_cost_per_kg",
                    &mut s.baseline_cost_per_kg,
                    spec(U::None, Rule::NonNeg),
                );
                *ch |= row(ui, "Growth factor W0 / Wpayload", t, |ui| {
                    let mut o = s.growth_factor;
                    let c = opt_num_note(
                        ui,
                        cx,
                        "/materials/growth_factor",
                        &mut o,
                        4.0,
                        spec(U::None, Rule::Pos),
                        Some("from the sizing"),
                    );
                    s.growth_factor = o;
                    c
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Materials compared").strong());
            hint(
            ui,
            "None ticked compares the whole built-in table. Tick some to restrict the comparison.",
        );
            ui.horizontal_wrapped(|ui| {
                for m in &all {
                    let mut inc = s.only.contains(&m.key);
                    if ui.checkbox(&mut inc, &m.label).changed() {
                        if inc {
                            s.only.push(m.key.clone());
                        } else {
                            s.only.retain(|k| k != &m.key);
                        }
                        *ch = true;
                    }
                }
            });
            if !s.custom.is_empty() {
                hint(
                ui,
                format!(
                    "{} custom material(s) are defined in the project file ([[materials.custom]]); edit them there.",
                    s.custom.len()
                ),
            );
            }
            *ch
        },
    );
    if toggled {
        p.materials = on.then(MaterialsInputs::default);
        return true;
    }
    if on && s != before {
        p.materials = Some(s);
        return true;
    }
    false
}

/// `[environment]`: fuel, emissions and community noise inputs.
pub fn environment(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::environment::{EngineClass, EnvironmentInputs, FuelType};
    let mut on = p.environment.is_some();
    let mut s = p.environment.clone().unwrap_or_default();
    let before = s.clone();
    let sum = if on {
        format!("{:?}, {} engine(s)", s.fuel, s.engines)
    } else {
        "off (defaults used)".to_string()
    };
    let mut toggled = false;
    card(
        ui,
        "sec_environment",
        "Emissions and noise",
        &sum,
        false,
        |ui| {
            let ch = &mut false;
            let t = "propenv.overview";
            if ui
                .checkbox(&mut on, "Record emissions and noise inputs ([environment])")
                .changed()
            {
                toggled = true;
                *ch = true;
            }
            if !on {
                hint(
                    ui,
                    "Without this table the Propulsion tab uses defaults (jet fuel, ICAO reference cycle). Record it to set the fuel, engine class and the databank values behind NOx and noise.",
                );
                return *ch;
            }
            grid(ui, "g_environment", |ui| {
                *ch |= row(ui, "Fuel", t, |ui| {
                    pick(
                        ui,
                        "env_fuel",
                        &mut s.fuel,
                        &[
                            (FuelType::JetA, "Jet A"),
                            (FuelType::Avgas, "Avgas"),
                            (FuelType::Electric, "Electric"),
                        ],
                        110.0,
                    )
                });
                *ch |= row(ui, "CO2 per kg fuel", t, |ui| {
                    opt_num_note(
                        ui,
                        cx,
                        "/environment/co2_kg_per_kg_fuel",
                        &mut s.co2_kg_per_kg_fuel,
                        3.16,
                        spec(U::Label("kg/kg"), Rule::Pos),
                        Some("3.16 for jet fuel; required for avgas"),
                    )
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Grid CO2 (kg per kWh)",
                    "/environment/grid_kg_co2_per_kwh",
                    &mut s.grid_kg_co2_per_kwh,
                    spec(U::Label("kg/kWh"), Rule::NonNeg),
                );
                *ch |= row(ui, "Battery energy used", t, |ui| {
                    opt_num_note(
                        ui,
                        cx,
                        "/environment/energy_kwh",
                        &mut s.energy_kwh,
                        100.0,
                        spec(U::Label("kWh"), Rule::Pos),
                        Some("required for electric"),
                    )
                });
                *ch |= row(ui, "Engines", t, |ui| {
                    let mut n = s.engines as usize;
                    let c = count(ui, cx, "/environment/engines", &mut n, 1, 8);
                    s.engines = n as u32;
                    c
                });
                *ch |= row(ui, "Engine class", t, |ui| {
                    pick(
                        ui,
                        "env_class",
                        &mut s.engine_class,
                        &[
                            (EngineClass::Turbofan, "Turbofan"),
                            (EngineClass::Turbojet, "Turbojet"),
                            (EngineClass::Turboprop, "Turboprop"),
                        ],
                        110.0,
                    )
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Observer distance",
                    "/environment/observer_distance_m",
                    &mut s.observer_distance_m,
                    spec(U::Dim(Dim::Length), Rule::Pos),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Air temperature (C)",
                    "/environment/temperature_c",
                    &mut s.temperature_c,
                    spec(U::Label("C"), Rule::Range(-60.0, 60.0)),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Relative humidity (%)",
                    "/environment/rel_humidity_pct",
                    &mut s.rel_humidity_pct,
                    spec(U::Label("%"), Rule::Range(0.0, 100.0)),
                );
                *ch |= row(ui, "Jet exit velocity", t, |ui| {
                    opt_num_note(
                        ui,
                        cx,
                        "/environment/jet_velocity_ms",
                        &mut s.jet_velocity_ms,
                        250.0,
                        spec(U::Dim(Dim::Speed), Rule::Pos),
                        Some("required for the noise estimate"),
                    )
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Lighthill constant K",
                    "/environment/jet_k",
                    &mut s.jet_k,
                    spec(U::None, Rule::Pos),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Directivity (dB)",
                    "/environment/directivity_db",
                    &mut s.directivity_db,
                    spec(U::Label("dB"), Rule::Any),
                );
            });
            ui.add_space(4.0);
            ui.label(RichText::new("ICAO databank, per engine").strong());
            hint(
                ui,
                "Four values: take-off, climb-out, approach, idle. Both are needed for LTO NOx.",
            );
            *ch |= four_values(
                ui,
                cx,
                "Fuel flow (kg/s)",
                "/environment/lto_fuel_flow_kg_s",
                &mut s.lto_fuel_flow_kg_s,
                [1.0, 0.8, 0.3, 0.1],
                "kg/s",
            );
            *ch |= four_values(
                ui,
                cx,
                "NOx index (g/kg)",
                "/environment/nox_ei",
                &mut s.nox_ei,
                [30.0, 25.0, 10.0, 5.0],
                "g/kg",
            );
            *ch
        },
    );
    if toggled {
        p.environment = on.then(EnvironmentInputs::default);
        return true;
    }
    if on && s != before {
        p.environment = Some(s);
        return true;
    }
    false
}

/// An optional row of four numbers (take-off, climb-out, approach, idle).
fn four_values(
    ui: &mut Ui,
    cx: &Cx,
    label: &str,
    path: &str,
    v: &mut Option<[f64; 4]>,
    default: [f64; 4],
    unit: &'static str,
) -> bool {
    let mut ch = false;
    ui.horizontal(|ui| {
        let mut on = v.is_some();
        if ui.checkbox(&mut on, label).changed() {
            *v = on.then_some(default);
            ch = true;
        }
        if let Some(a) = v {
            for (i, x) in a.iter_mut().enumerate() {
                ch |= num(
                    ui,
                    cx,
                    &format!("{path}/{i}"),
                    x,
                    spec(U::Label(unit), Rule::NonNeg),
                );
            }
        }
    });
    ch
}

// ------------------------------------------------------------------ landing gear

/// `[landing_gear]`: gear layout, loads, tires and clearance angles.
pub fn landing_gear(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::landing_gear::{GearConfig, Surface, TireClass};
    let mut on = p.landing_gear.is_some();
    let mut s = p.landing_gear.clone().unwrap_or_default();
    let before = s.clone();
    let sum = if on {
        format!(
            "{}, {} main wheel(s) per strut",
            if s.config == GearConfig::Tricycle {
                "tricycle"
            } else {
                "taildragger"
            },
            s.main_wheels_per_strut
        )
    } else {
        "off".to_string()
    };
    let mut toggled = false;
    card(ui, "sec_landing_gear", "Landing gear", &sum, false, |ui| {
        let ch = &mut false;
        let t = "buildup.landing_gear";
        if ui
            .checkbox(&mut on, "Include a landing gear study ([landing_gear])")
            .changed()
        {
            toggled = true;
            *ch = true;
        }
        if !on {
            hint(
                ui,
                "Wheel loads over the CG range, tire sizes and the tip-back, tail-strike, overturn and wing-tip clearance angles. Report only; results are on the Vehicle studies tab. Stations use the same datum as the balance table.",
            );
            return *ch;
        }
        ui.label(RichText::new("Layout").strong());
        grid(ui, "g_gear_layout", |ui| {
            *ch |= row(ui, "Configuration", t, |ui| {
                pick(
                    ui,
                    "gear_config",
                    &mut s.config,
                    &[
                        (GearConfig::Tricycle, "Tricycle"),
                        (GearConfig::Taildragger, "Taildragger"),
                    ],
                    130.0,
                )
            });
            *ch |= qrow(
                ui,
                cx,
                t,
                "Main gear station",
                "/landing_gear/main_station",
                &mut s.main_station,
                5.0,
                spec(U::Dim(Dim::Length), Rule::Any),
                "required",
            );
            if s.config == GearConfig::Tricycle {
                *ch |= qrow(
                    ui,
                    cx,
                    t,
                    "Nose gear station",
                    "/landing_gear/nose_station",
                    &mut s.nose_station,
                    1.0,
                    spec(U::Dim(Dim::Length), Rule::Any),
                    "required",
                );
            } else {
                *ch |= qrow(
                    ui,
                    cx,
                    t,
                    "Tail wheel station",
                    "/landing_gear/tail_station",
                    &mut s.tail_station,
                    9.0,
                    spec(U::Dim(Dim::Length), Rule::Any),
                    "required",
                );
            }
            *ch |= qrow(
                ui,
                cx,
                t,
                "Track (main wheels)",
                "/landing_gear/track",
                &mut s.track,
                2.0,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "required",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "CG height (static)",
                "/landing_gear/cg_height",
                &mut s.cg_height,
                1.0,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "required",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Forward CG station",
                "/landing_gear/cg_forward_station",
                &mut s.cg_forward_station,
                3.0,
                spec(U::Dim(Dim::Length), Rule::Any),
                "from the balance table",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Aft CG station",
                "/landing_gear/cg_aft_station",
                &mut s.cg_aft_station,
                3.2,
                spec(U::Dim(Dim::Length), Rule::Any),
                "from the balance table",
            );
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Wheels and tires").strong());
        grid(ui, "g_gear_tires", |ui| {
            *ch |= row(ui, "Wheels per main strut", t, |ui| {
                let mut n = s.main_wheels_per_strut as usize;
                let c = count(ui, cx, "/landing_gear/main_wheels_per_strut", &mut n, 1, 8);
                s.main_wheels_per_strut = n as u32;
                c
            });
            *ch |= row(ui, "Wheels on the nose or tail strut", t, |ui| {
                let mut n = s.nose_wheels as usize;
                let c = count(ui, cx, "/landing_gear/nose_wheels", &mut n, 1, 4);
                s.nose_wheels = n as u32;
                c
            });
            *ch |= row(ui, "Tire class", t, |ui| {
                pick(
                    ui,
                    "gear_tire_class",
                    &mut s.tire_class,
                    &[
                        (TireClass::GeneralAviation, "General aviation"),
                        (TireClass::BusinessTwin, "Business twin"),
                        (TireClass::Transport, "Transport"),
                        (TireClass::Fighter, "Fighter"),
                    ],
                    170.0,
                )
            });
            *ch |= row(ui, "Rough field", t, |ui| {
                ui.checkbox(&mut s.rough_field, "tires +30 %, 50 deg overturn limit")
                    .changed()
            });
            *ch |= row(ui, "FAR 25 wheel-load margin", t, |ui| {
                ui.checkbox(&mut s.far25_margin, "add 7 %").changed()
            });
            *ch |= nrow(
                ui,
                cx,
                t,
                "Growth margin on wheel loads",
                "/landing_gear/growth_margin",
                &mut s.growth_margin,
                spec(U::None, Rule::NonNeg),
            );
            *ch |= row(ui, "Flotation surface", t, |ui| {
                let mut v = s.surface;
                let c = pick(
                    ui,
                    "gear_surface",
                    &mut v,
                    &[
                        (None, "none"),
                        (Some(Surface::SoftSand), "soft loose desert sand"),
                        (Some(Surface::WetGrass), "wet boggy grass"),
                        (Some(Surface::HardSand), "hard desert sand"),
                        (Some(Surface::HardGrass), "hard grass"),
                        (
                            Some(Surface::SmallTarmacPoor),
                            "small tarmac, poor foundation",
                        ),
                        (
                            Some(Surface::SmallTarmacGood),
                            "small tarmac, good foundation",
                        ),
                        (Some(Surface::LargeConcrete), "large concrete runway"),
                    ],
                    260.0,
                );
                s.surface = v;
                c
            });
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Clearance angles").strong());
        grid(ui, "g_gear_angles", |ui| {
            *ch |= nrow(
                ui,
                cx,
                t,
                "Rotation or landing attitude (deg)",
                "/landing_gear/rotation_angle_deg",
                &mut s.rotation_angle_deg,
                spec(U::Label("deg"), Rule::Range(0.0, 45.0)),
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Tail strike point station",
                "/landing_gear/tail_strike_station",
                &mut s.tail_strike_station,
                8.0,
                spec(U::Dim(Dim::Length), Rule::Any),
                "not checked",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Tail strike point height",
                "/landing_gear/tail_strike_height",
                &mut s.tail_strike_height,
                0.8,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "not checked",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Wingtip height",
                "/landing_gear/wingtip_height",
                &mut s.wingtip_height,
                1.5,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "not checked",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Wing span",
                "/landing_gear/wing_span",
                &mut s.wing_span,
                10.0,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "from the stability table",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Main strut stroke",
                "/landing_gear/strut_stroke",
                &mut s.strut_stroke,
                0.2,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "not checked",
            );
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Selected main tire (optional)").strong());
        grid(ui, "g_gear_tire", |ui| {
            *ch |= qrow(
                ui,
                cx,
                t,
                "Outside diameter",
                "/landing_gear/main_tire_diameter",
                &mut s.main_tire_diameter,
                0.6,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "statistical sizing",
            );
            *ch |= qrow(
                ui,
                cx,
                t,
                "Width",
                "/landing_gear/main_tire_width",
                &mut s.main_tire_width,
                0.2,
                spec(U::Dim(Dim::Length), Rule::Pos),
                "statistical sizing",
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Rated load (kg)",
                "/landing_gear/main_tire_rated_load_kg",
                &mut s.main_tire_rated_load_kg,
                spec(U::Label("kg"), Rule::NonNeg),
            );
            *ch |= nrow(
                ui,
                cx,
                t,
                "Inflation pressure (kPa)",
                "/landing_gear/main_tire_pressure_kpa",
                &mut s.main_tire_pressure_kpa,
                spec(U::Label("kPa"), Rule::NonNeg),
            );
        });
        hint(ui, "A rated load of 0 skips the rating check. Missing required values show as a note on the Vehicle studies tab.");
        *ch
    });
    if toggled {
        p.landing_gear = on.then(crate::tab_vehicle::starter_gear);
        return true;
    }
    if on && s != before {
        p.landing_gear = Some(s);
        return true;
    }
    false
}

// ------------------------------------------------------- supersonic and installation

/// A small text-field row for a name inside a list table.
fn name_field(ui: &mut Ui, v: &mut String, width: f32) -> bool {
    crate::controls::underlined(ui, |ui| {
        ui.add(TextEdit::singleline(v).desired_width(width).frame(false))
    })
    .changed()
}

/// `[supersonic]`: area rule inputs and the Mach-dependent wave-drag table.
pub fn supersonic(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::supersonic::{OptimizeInputs, Section};
    let mut on = p.supersonic.is_some();
    let mut s = p.supersonic.clone().unwrap_or_default();
    let before = s.clone();
    let sum = if on {
        format!("{} stations, E_WD {:.2}", s.section.len(), s.ewd)
    } else {
        "off".to_string()
    };
    let mut toggled = false;
    card(
        ui,
        "sec_supersonic",
        "Supersonic area rule",
        &sum,
        false,
        |ui| {
            let ch = &mut false;
            let t = "buildup.supersonic";
            if ui
                .checkbox(&mut on, "Include a supersonic study ([supersonic])")
                .changed()
            {
                toggled = true;
                *ch = true;
            }
            if !on {
                hint(
                ui,
                "Cross-section area distribution against a Sears-Haack body, wave drag by Mach number and an optional area redistribution. Results are on the Vehicle studies tab.",
            );
                return *ch;
            }
            grid(ui, "g_supersonic", |ui| {
                *ch |= row(ui, "Wing leading-edge sweep (deg)", t, |ui| {
                    let mut o = s.sweep_le_deg;
                    let c = opt_num_note(
                        ui,
                        cx,
                        "/supersonic/sweep_le_deg",
                        &mut o,
                        45.0,
                        spec(U::Label("deg"), Rule::Range(0.0, 85.0)),
                        Some("required"),
                    );
                    s.sweep_le_deg = o;
                    c
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Wave-drag efficiency E_WD",
                    "/supersonic/ewd",
                    &mut s.ewd,
                    spec(U::None, Rule::Pos),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Decay coefficient",
                    "/supersonic/decay_coeff",
                    &mut s.decay_coeff,
                    spec(U::None, Rule::Pos),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Drag-divergence Mach",
                    "/supersonic/mach_dd",
                    &mut s.mach_dd,
                    spec(U::None, Rule::Range(0.5, 1.2)),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Skin friction sum(Cf Swet)/Sref",
                    "/supersonic/cd_friction",
                    &mut s.cd_friction,
                    spec(U::None, Rule::NonNeg),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Miscellaneous drag",
                    "/supersonic/cd_misc",
                    &mut s.cd_misc,
                    spec(U::None, Rule::NonNeg),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Leaks and protuberances",
                    "/supersonic/cd_leaks_protuberances",
                    &mut s.cd_leaks_protuberances,
                    spec(U::None, Rule::NonNeg),
                );
                *ch |= row(ui, "Inlet capture area", t, |ui| {
                    num(
                        ui,
                        cx,
                        "/supersonic/inlet_capture_area",
                        &mut s.inlet_capture_area.0,
                        spec(U::Dim(Dim::Area), Rule::NonNeg),
                    )
                });
                *ch |= qrow(
                    ui,
                    cx,
                    t,
                    "Reference area",
                    "/supersonic/ref_area",
                    &mut s.ref_area,
                    30.0,
                    spec(U::Dim(Dim::Area), Rule::Pos),
                    "the sized wing area",
                );
                *ch |= row(ui, "Feed the constraints", t, |ui| {
                    ui.checkbox(&mut s.feed_constraints, "add this wave drag to every cruise, turn, climb and Ps constraint (changes the sizing)")
                    .changed()
                });
                if s.feed_constraints {
                    *ch |= row(ui, "Use the optimized body", t, |ui| {
                        ui.checkbox(&mut s.feed_optimized, "E_WD of the optimized body")
                            .changed()
                    });
                }
                *ch |= row(ui, "Area-rule optimization", t, |ui| {
                    let mut run = s.optimize.is_some();
                    let mut c = ui.checkbox(&mut run, "run").changed();
                    if c {
                        s.optimize = run.then(OptimizeInputs::default);
                    }
                    if let Some(o) = &mut s.optimize {
                        ui.label("Fourier terms");
                        c |= count(ui, cx, "/supersonic/optimize/terms", &mut o.terms, 4, 24);
                    }
                    c
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Cross-section stations (nose to tail)").strong());
            let mut del = None;
            egui::Grid::new("g_supersonic_sections")
                .spacing([10.0, 3.0])
                .show(ui, |ui| {
                    for h in [
                        "Station",
                        "Total area",
                        "Wing, tails, nacelles",
                        "Minimum body area",
                        "",
                    ] {
                        ui.label(RichText::new(h).weak());
                    }
                    ui.end_row();
                    for (i, sec) in s.section.iter_mut().enumerate() {
                        let b = format!("/supersonic/section/{i}");
                        *ch |= num(
                            ui,
                            cx,
                            &format!("{b}/station"),
                            &mut sec.station.0,
                            spec(U::Dim(Dim::Length), Rule::Any),
                        );
                        *ch |= num(
                            ui,
                            cx,
                            &format!("{b}/area"),
                            &mut sec.area.0,
                            spec(U::Dim(Dim::Area), Rule::NonNeg),
                        );
                        *ch |= num(
                            ui,
                            cx,
                            &format!("{b}/wing"),
                            &mut sec.wing.0,
                            spec(U::Dim(Dim::Area), Rule::NonNeg),
                        );
                        *ch |= num(
                            ui,
                            cx,
                            &format!("{b}/min_body"),
                            &mut sec.min_body.0,
                            spec(U::Dim(Dim::Area), Rule::NonNeg),
                        );
                        if crate::controls::button(ui, "Remove", crate::controls::Kind::Danger)
                            .clicked()
                        {
                            del = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if let Some(i) = del {
                s.section.remove(i);
                *ch = true;
            }
            if crate::controls::button(ui, "Add station", crate::controls::Kind::Secondary)
                .clicked()
            {
                let last = s.section.last().copied().unwrap_or_default();
                s.section.push(Section {
                    station: acd_core::units::Qty(last.station.0 + 1.0),
                    ..last
                });
                *ch = true;
            }
            hint(
            ui,
            "At least 5 stations, increasing aft. Wing area is the part the optimization keeps fixed. The Mach numbers of the drag table stay in the project file ([supersonic] mach); empty uses 0.8 to 2.2.",
        );
            *ch
        },
    );
    if toggled {
        p.supersonic = on.then(crate::tab_vehicle::starter_supersonic);
        return true;
    }
    if on && s != before {
        p.supersonic = Some(s);
        return true;
    }
    false
}

/// `[installation]`: inlet, bleed, power extraction, nozzle, rubber engine and conditions.
pub fn installation(ui: &mut Ui, cx: &Cx, p: &mut Project) -> bool {
    use acd_core::propulsion_install::{Condition, Installation, RubberEngine};
    let mut on = p.installation.is_some();
    let mut s = p.installation.clone().unwrap_or_default();
    let before = s.clone();
    let sum = if on {
        format!(
            "{} engine(s), {} condition(s)",
            s.engines,
            s.conditions.len()
        )
    } else {
        "off".to_string()
    };
    let mut toggled = false;
    card(
        ui,
        "sec_installation",
        "Propulsion installation",
        &sum,
        false,
        |ui| {
            let ch = &mut false;
            let t = "propenv.overview";
            if ui
                .checkbox(&mut on, "Include an installation study ([installation])")
                .changed()
            {
                toggled = true;
                *ch = true;
            }
            if !on {
                hint(
                ui,
                "Installed thrust losses, inlet and nozzle sizing and rubber-engine scaling for jet engines. Report only; results are on the Propulsion tab.",
            );
                return *ch;
            }
            grid(ui, "g_install", |ui| {
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Engines",
                    "/installation/engines",
                    &mut s.engines,
                    spec(U::None, Rule::Pos),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Bleed (fraction of flow)",
                    "/installation/bleed_fraction",
                    &mut s.bleed_fraction,
                    spec(U::None, Rule::Range(0.0, 0.2)),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Bleed correction C_bleed",
                    "/installation/c_bleed",
                    &mut s.c_bleed,
                    spec(U::None, Rule::Pos),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Power extraction (fraction)",
                    "/installation/power_extraction_fraction",
                    &mut s.power_extraction_fraction,
                    spec(U::None, Rule::Range(0.0, 0.3)),
                );
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Inlet").strong());
            grid(ui, "g_install_inlet", |ui| {
                let i = &mut s.inlet;
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Duct recovery",
                    "/installation/inlet/duct_recovery",
                    &mut i.duct_recovery,
                    spec(U::None, Rule::Frac),
                );
                *ch |= row(ui, "Shock-system recovery", t, |ui| {
                    let mut o = i.shock_recovery;
                    let c = opt_num_note(
                        ui,
                        cx,
                        "/installation/inlet/shock_recovery",
                        &mut o,
                        0.95,
                        spec(U::None, Rule::Frac),
                        Some("MIL-E-5008B reference"),
                    );
                    i.shock_recovery = o;
                    c
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Design Mach",
                    "/installation/inlet/design_mach",
                    &mut i.design_mach,
                    spec(U::None, Rule::Pos),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Design altitude",
                    "/installation/inlet/design_altitude_m",
                    &mut i.design_altitude_m,
                    spec(U::Dim(Dim::Length), Rule::Any),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Engine-face Mach",
                    "/installation/inlet/face_mach",
                    &mut i.face_mach,
                    spec(U::None, Rule::Frac),
                );
                *ch |= row(ui, "Engine air mass flow (kg/s)", t, |ui| {
                    let mut o = i.mass_flow_kg_s;
                    let c = opt_num_note(
                        ui,
                        cx,
                        "/installation/inlet/mass_flow_kg_s",
                        &mut o,
                        50.0,
                        spec(U::Label("kg/s"), Rule::Pos),
                        Some("scaled from the engine"),
                    );
                    i.mass_flow_kg_s = o;
                    c
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Mass-flow margin",
                    "/installation/inlet/mass_flow_margin",
                    &mut i.mass_flow_margin,
                    spec(U::None, Rule::NonNeg),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Secondary air (fraction)",
                    "/installation/inlet/secondary_flow_fraction",
                    &mut i.secondary_flow_fraction,
                    spec(U::None, Rule::NonNeg),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Boundary-layer bleed area",
                    "/installation/inlet/bleed_area_fraction",
                    &mut i.bleed_area_fraction,
                    spec(U::None, Rule::NonNeg),
                );
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Nozzle").strong());
            grid(ui, "g_install_nozzle", |ui| {
                let n = &mut s.nozzle;
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Thrust loss (fraction)",
                    "/installation/nozzle/thrust_loss_fraction",
                    &mut n.thrust_loss_fraction,
                    spec(U::None, Rule::Range(0.0, 0.2)),
                );
                *ch |= row(ui, "Area ratio exit/throat", t, |ui| {
                    let mut o = n.area_ratio;
                    let c = opt_num_note(
                        ui,
                        cx,
                        "/installation/nozzle/area_ratio",
                        &mut o,
                        1.2,
                        spec(U::None, Rule::Pos),
                        Some("from the pressure ratio"),
                    );
                    n.area_ratio = o;
                    c
                });
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Nozzle drag coefficient",
                    "/installation/nozzle/drag_cd",
                    &mut n.drag_cd,
                    spec(U::None, Rule::NonNeg),
                );
                *ch |= nrow(
                    ui,
                    cx,
                    t,
                    "Drag reference area",
                    "/installation/nozzle/drag_ref_area_m2",
                    &mut n.drag_ref_area_m2,
                    spec(U::Dim(Dim::Area), Rule::NonNeg),
                );
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Reference engine (rubber-engine scaling)").strong());
            let mut has = s.engine.is_some();
            if ui.checkbox(&mut has, "scale a reference engine").changed() {
                s.engine = has.then(|| RubberEngine {
                    name: "Reference engine".into(),
                    thrust_kn: 100.0,
                    mass_kg: 1500.0,
                    length_m: 3.5,
                    diameter_m: 1.2,
                    sfc_mg_per_ns: 17.0,
                    mass_flow_kg_s: None,
                    weight_factor: 1.0,
                    sfc_factor: 1.0,
                });
                *ch = true;
            }
            if let Some(e) = &mut s.engine {
                grid(ui, "g_install_engine", |ui| {
                    *ch |= row(ui, "Name", t, |ui| name_field(ui, &mut e.name, 200.0));
                    *ch |= nrow(
                        ui,
                        cx,
                        t,
                        "Sea-level static thrust (kN)",
                        "/installation/engine/thrust_kn",
                        &mut e.thrust_kn,
                        spec(U::Label("kN"), Rule::Pos),
                    );
                    *ch |= nrow(
                        ui,
                        cx,
                        t,
                        "Mass",
                        "/installation/engine/mass_kg",
                        &mut e.mass_kg,
                        spec(U::Dim(Dim::Mass), Rule::Pos),
                    );
                    *ch |= nrow(
                        ui,
                        cx,
                        t,
                        "Length",
                        "/installation/engine/length_m",
                        &mut e.length_m,
                        spec(U::Dim(Dim::Length), Rule::Pos),
                    );
                    *ch |= nrow(
                        ui,
                        cx,
                        t,
                        "Maximum diameter",
                        "/installation/engine/diameter_m",
                        &mut e.diameter_m,
                        spec(U::Dim(Dim::Length), Rule::Pos),
                    );
                    *ch |= nrow(
                        ui,
                        cx,
                        t,
                        "SFC (mg/N s)",
                        "/installation/engine/sfc_mg_per_ns",
                        &mut e.sfc_mg_per_ns,
                        spec(U::Label("mg/N s"), Rule::Pos),
                    );
                    *ch |= row(ui, "Air mass flow (kg/s)", t, |ui| {
                        let mut o = e.mass_flow_kg_s;
                        let c = opt_num_note(
                            ui,
                            cx,
                            "/installation/engine/mass_flow_kg_s",
                            &mut o,
                            40.0,
                            spec(U::Label("kg/s"), Rule::Pos),
                            Some("from the front face"),
                        );
                        e.mass_flow_kg_s = o;
                        c
                    });
                    *ch |= nrow(
                        ui,
                        cx,
                        t,
                        "Weight factor",
                        "/installation/engine/weight_factor",
                        &mut e.weight_factor,
                        spec(U::None, Rule::Pos),
                    );
                    *ch |= nrow(
                        ui,
                        cx,
                        t,
                        "SFC factor",
                        "/installation/engine/sfc_factor",
                        &mut e.sfc_factor,
                        spec(U::None, Rule::Pos),
                    );
                });
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Flight conditions").strong());
            hint(ui, "None listed: sea-level static and Mach 0.8 at 11 km.");
            let mut del = None;
            egui::Grid::new("g_install_conditions")
                .spacing([10.0, 3.0])
                .show(ui, |ui| {
                    for h in ["Name", "Altitude", "Mach", ""] {
                        ui.label(RichText::new(h).weak());
                    }
                    ui.end_row();
                    for (i, c) in s.conditions.iter_mut().enumerate() {
                        *ch |= name_field(ui, &mut c.name, 140.0);
                        *ch |= num(
                            ui,
                            cx,
                            &format!("/installation/conditions/{i}/altitude_m"),
                            &mut c.altitude_m,
                            spec(U::Dim(Dim::Length), Rule::Any),
                        );
                        *ch |= num(
                            ui,
                            cx,
                            &format!("/installation/conditions/{i}/mach"),
                            &mut c.mach,
                            spec(U::None, Rule::Range(0.0, 5.0)),
                        );
                        if crate::controls::button(ui, "Remove", crate::controls::Kind::Danger)
                            .clicked()
                        {
                            del = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if let Some(i) = del {
                s.conditions.remove(i);
                *ch = true;
            }
            if crate::controls::button(ui, "Add condition", crate::controls::Kind::Secondary)
                .clicked()
            {
                s.conditions.push(Condition {
                    name: format!("Condition {}", s.conditions.len() + 1),
                    altitude_m: 0.0,
                    mach: 0.3,
                });
                *ch = true;
            }
            *ch
        },
    );
    if toggled {
        p.installation = on.then(Installation::default);
        return true;
    }
    if on && s != before {
        p.installation = Some(s);
        return true;
    }
    false
}

#[cfg(test)]
mod table_editor_tests {

    #[test]
    fn materials_default_has_a_known_baseline() {
        let d = acd_core::materials::MaterialsInputs::default();
        assert!(acd_core::materials::table()
            .iter()
            .any(|m| m.key == d.baseline));
    }

    #[test]
    fn environment_default_roundtrips() {
        let d = acd_core::environment::EnvironmentInputs::default();
        assert!(d.validate().is_ok());
    }

    #[test]
    fn landing_gear_starter_passes_its_own_check() {
        assert!(crate::tab_vehicle::starter_gear().check().is_ok());
    }

    #[test]
    fn supersonic_starter_passes_its_own_check() {
        assert!(crate::tab_vehicle::starter_supersonic().check().is_ok());
    }
}
