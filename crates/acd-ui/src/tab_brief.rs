//! The Requirements step: the mission the aircraft must fly and the performance it must meet, on one
//! screen. Everything here is also in the Editor; this shows only what a first sizing depends on.

use crate::controls::{self, Kind};
use crate::tab_editor::editor::fields::{format_sig, parse_input, U};
use crate::theme;
use acd_core::constraints::{ConstraintKind, StallConfig};
use acd_core::mission::Segment;
use acd_core::units::{Dim, Qty, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, DragValue, RichText};

#[derive(Default)]
pub struct Output {
    /// A value on the screen changed, so the design needs solving again.
    pub changed: bool,
    pub open_editor: bool,
}

/// A number stored in SI, shown and typed in the app's units.
fn value(ui: &mut egui::Ui, sys: UnitSystem, unit: U, si: &mut f64) -> bool {
    let (f, label, _) = unit.conv(sys);
    let speed = if *si == 0.0 {
        0.01 / f
    } else {
        si.abs() * 0.004
    };
    let mut dv = DragValue::new(si)
        .speed(speed)
        .custom_formatter(move |x, _| format_sig(x * f))
        .custom_parser(move |s| parse_input(unit, sys, s).ok());
    if !label.is_empty() {
        dv = dv.suffix(format!(" {label}"));
    }
    let r = ui.add(dv);
    // Every change counts, zero and negative too (sea level is 0 ft): the solve says what is impossible.
    r.changed()
}

/// "needed" with "Use as is" on a required input, or "typical" on a class starting value.
fn mark(ui: &mut egui::Ui, p: &mut Project, ptr: &str, changed: &mut bool) {
    let warn = theme::pal(ui.ctx()).warn;
    let Some(d) = &mut p.draft else { return };
    if d.is_required(ptr) {
        controls::badge(ui, "needed", warn);
        if ui
            .small_button("Use as is")
            .on_hover_text("Accept the typical value for this class")
            .clicked()
        {
            d.mark_set(ptr);
            *changed = true;
        }
    } else if d.is_default(ptr) {
        ui.label(RichText::new("typical").small().weak())
            .on_hover_text("A starting value for this class. Change it if yours differs.");
    }
}

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(label);
    ui.horizontal(add);
    ui.end_row();
}

fn mission(ui: &mut egui::Ui, p: &mut Project, sys: UnitSystem, out: &mut Output) {
    egui::Grid::new("brief-mission")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            row(ui, "Payload and crew", |ui| {
                out.changed |= value(ui, sys, U::Dim(Dim::Mass), &mut p.masses.payload.0);
                mark(ui, p, "/masses/payload", &mut out.changed);
            });
            let mut mission = std::mem::take(&mut p.mission);
            let mut reserve_leg = false;
            for (i, seg) in mission.iter_mut().enumerate() {
                match seg {
                    Segment::Cruise {
                        name,
                        range,
                        altitude,
                        mach,
                        speed,
                        ..
                    } => {
                        ui.label(RichText::new(name.as_str()).strong());
                        ui.end_row();
                        row(ui, "Range", |ui| {
                            out.changed |= value(ui, sys, U::Range, &mut range.0);
                            mark(ui, p, &format!("/mission/{i}/range"), &mut out.changed);
                        });
                        if let Some(m) = mach {
                            row(ui, "Cruise Mach", |ui| {
                                out.changed |= value(ui, sys, U::None, m);
                                mark(ui, p, &format!("/mission/{i}/mach"), &mut out.changed);
                            });
                        } else if let Some(s) = speed {
                            row(ui, "Cruise speed", |ui| {
                                out.changed |= value(ui, sys, U::Dim(Dim::Speed), &mut s.0);
                                mark(ui, p, &format!("/mission/{i}/speed"), &mut out.changed);
                            });
                        }
                        row(ui, "Cruise altitude", |ui| {
                            out.changed |= value(ui, sys, U::Dim(Dim::Length), &mut altitude.0);
                            mark(ui, p, &format!("/mission/{i}/altitude"), &mut out.changed);
                        });
                    }
                    Segment::Loiter {
                        name, endurance, ..
                    } => {
                        reserve_leg = true;
                        row(ui, name, |ui| {
                            out.changed |= value(ui, sys, U::Dim(Dim::Time), &mut endurance.0);
                            mark(ui, p, &format!("/mission/{i}/endurance"), &mut out.changed);
                        });
                    }
                    Segment::Hover { name, duration, .. }
                    | Segment::Combat { name, duration, .. } => {
                        row(ui, name, |ui| {
                            let mut minutes = duration.0 / 60.0;
                            if value(ui, sys, U::Label("min"), &mut minutes) {
                                *duration = Qty(minutes * 60.0);
                                out.changed = true;
                            }
                        });
                    }
                    _ => {}
                }
            }
            p.mission = mission;
            if !reserve_leg || p.masses.fuel_reserve_factor > 1.0 {
                row(ui, "Extra fuel reserve", |ui| {
                    let mut pct = (p.masses.fuel_reserve_factor - 1.0) * 100.0;
                    let r = ui.add(
                        DragValue::new(&mut pct)
                            .speed(0.1)
                            .range(0.0..=100.0)
                            .custom_formatter(|v, _| format_sig(v))
                            .suffix(" %"),
                    );
                    if r.changed() {
                        p.masses.fuel_reserve_factor = 1.0 + pct / 100.0;
                        out.changed = true;
                    }
                    mark(ui, p, "/masses/fuel_reserve_factor", &mut out.changed);
                });
            }
        });
}

/// A class's starting requirement is named for its starting value ("Takeoff 1500 ft
/// (typical, no source)"), which goes stale once the value changes; show the words before the number.
fn title(name: &str) -> &str {
    if !name.contains("(typical, no source)") {
        return name;
    }
    let words = name
        .split(|c: char| c.is_ascii_digit() || c == '(')
        .next()
        .unwrap_or(name)
        .trim();
    if words.is_empty() {
        name
    } else {
        words
    }
}

/// What a requirement asks for, as a short lead-in to its number.
fn asks(kind: &ConstraintKind) -> &'static str {
    match kind {
        ConstraintKind::Cruise { .. } => "cruise at",
        ConstraintKind::Turn { .. } => "hold a turn of",
        ConstraintKind::Climb { .. } => "climb at least",
        ConstraintKind::SpecificExcessPower { .. } => "excess power at least",
        ConstraintKind::ClimbGradient { .. } => "climb gradient at least",
        ConstraintKind::BalancedField { .. } => "balanced field within",
        ConstraintKind::TakeoffRoll { .. } => "takeoff run within",
        ConstraintKind::LandingRoll { .. } => "landing run within",
        ConstraintKind::Stall { configuration, .. } => match configuration {
            StallConfig::Clean => "stall no faster than (clean)",
            StallConfig::Takeoff => "stall no faster than (takeoff flaps)",
            StallConfig::Landing => "stall no faster than (landing flaps)",
        },
    }
}

fn performance(ui: &mut egui::Ui, p: &mut Project, sys: UnitSystem, out: &mut Output) {
    let mut list = std::mem::take(&mut p.constraints);
    for (i, c) in list.iter_mut().enumerate() {
        if i > 0 {
            ui.separator();
        }
        ui.horizontal(|ui| {
            out.changed |= ui
                .checkbox(&mut c.enabled, "")
                .on_hover_text("Untick to leave this requirement out of the sizing")
                .changed();
            ui.label(RichText::new(title(&c.name)).strong());
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(24.0);
            ui.label(RichText::new(asks(&c.kind)).weak());
            let base = format!("/constraints/{i}");
            let mut field =
                |ui: &mut egui::Ui, p: &mut Project, key: &str, unit: U, si: &mut f64| {
                    out.changed |= value(ui, sys, unit, si);
                    mark(ui, p, &format!("{base}/{key}"), &mut out.changed);
                };
            let altitude = match &mut c.kind {
                ConstraintKind::Cruise {
                    altitude,
                    mach,
                    speed,
                } => {
                    if let Some(m) = mach {
                        ui.label("Mach");
                        field(ui, p, "mach", U::None, m);
                    } else if let Some(s) = speed {
                        field(ui, p, "speed", U::Dim(Dim::Speed), &mut s.0);
                    }
                    altitude
                }
                ConstraintKind::Turn { altitude, n, .. } => {
                    field(ui, p, "n", U::Label("g"), n);
                    altitude
                }
                ConstraintKind::Climb { altitude, rate, .. } => {
                    field(ui, p, "rate", U::Rate, &mut rate.0);
                    altitude
                }
                ConstraintKind::SpecificExcessPower { altitude, ps, .. } => {
                    field(ui, p, "ps", U::Rate, &mut ps.0);
                    altitude
                }
                ConstraintKind::ClimbGradient {
                    altitude,
                    gradient,
                    stall_rate_coefficient,
                    ..
                } => {
                    if stall_rate_coefficient.is_some() {
                        ui.label("set by the stall speed (FAR 23.67)");
                    } else {
                        let mut pct = *gradient * 100.0;
                        field(ui, p, "gradient", U::Label("%"), &mut pct);
                        *gradient = pct / 100.0;
                    }
                    altitude
                }
                ConstraintKind::BalancedField {
                    altitude, distance, ..
                }
                | ConstraintKind::TakeoffRoll {
                    altitude, distance, ..
                }
                | ConstraintKind::LandingRoll {
                    altitude, distance, ..
                } => {
                    field(ui, p, "distance", U::Dim(Dim::Length), &mut distance.0);
                    altitude
                }
                ConstraintKind::Stall {
                    altitude, speed, ..
                } => {
                    field(ui, p, "speed", U::Dim(Dim::Speed), &mut speed.0);
                    altitude
                }
            };
            ui.label(RichText::new("at").weak());
            field(ui, p, "altitude", U::Dim(Dim::Length), &mut altitude.0);
        });
    }
    p.constraints = list;
}

pub fn show(ui: &mut egui::Ui, p: &mut Project, sys: UnitSystem, read_only: bool) -> Output {
    let mut out = Output::default();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let wide = ui.available_width() >= 900.0;
            let left = |ui: &mut egui::Ui, p: &mut Project, out: &mut Output| {
                theme::card(ui, "Mission", |ui| {
                    ui.add_enabled_ui(!read_only, |ui| mission(ui, p, sys, out));
                    ui.add_space(8.0);
                    if controls::button(ui, "+ Add a mission leg", Kind::Ghost).clicked() {
                        out.open_editor = true;
                    }
                });
            };
            let right = |ui: &mut egui::Ui, p: &mut Project, out: &mut Output| {
                theme::card(ui, "Performance it must meet", |ui| {
                    ui.add_enabled_ui(!read_only, |ui| performance(ui, p, sys, out));
                    ui.add_space(8.0);
                    if controls::button(
                        ui,
                        "+ Add a requirement, or load a FAR / MIL set",
                        Kind::Ghost,
                    )
                    .clicked()
                    {
                        out.open_editor = true;
                    }
                });
            };
            if wide {
                ui.columns(2, |cols| {
                    left(&mut cols[0], p, &mut out);
                    right(&mut cols[1], p, &mut out);
                });
            } else {
                left(ui, p, &mut out);
                ui.add_space(12.0);
                right(ui, p, &mut out);
            }
            ui.add_space(12.0);
            programme_card(ui, p, read_only, &mut out);
        });
    out
}

/// Who the design is for, and the marking on its exports. Closed until something is filled in.
fn programme_card(ui: &mut egui::Ui, p: &mut Project, read_only: bool, out: &mut Output) {
    let set = p.programme.is_some() || p.marking.is_some();
    let mut programme = p.programme.clone().unwrap_or_default();
    let mut marking = p.marking.clone().unwrap_or_default();
    let mut changed = false;
    egui::CollapsingHeader::new("Programme and marking")
        .default_open(set)
        .show(ui, |ui| {
            ui.add_enabled_ui(!read_only, |ui| {
                changed = crate::wizard::programme_fields(ui, &mut programme, &mut marking);
            });
        });
    if changed {
        p.programme = (!programme.is_empty()).then_some(programme);
        p.marking = (marking != Default::default()).then_some(marking);
        out.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::title;

    #[test]
    fn starting_names_lose_their_stale_value() {
        assert_eq!(title("Takeoff 1500 ft (typical, no source)"), "Takeoff");
        assert_eq!(
            title("Service ceiling 15 kft (typical, no source)"),
            "Service ceiling"
        );
        assert_eq!(title("FAR 23 stall 61 kt"), "FAR 23 stall 61 kt");
    }
}
