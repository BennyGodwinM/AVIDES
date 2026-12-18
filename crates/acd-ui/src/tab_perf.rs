//! Performance tab: the report-only results that compare a design with itself under other
//! missions or sizes. Payload-range diagram and Ps map (`acd_core::performance`), the
//! multi-mission table (`[[alt_mission]]`) and the aircraft family (`[family]`).
//!
//! Everything is read from the [`Solution`] the solver already produced, so there is nothing to
//! cache and no worker thread. The only edits are the one-click starter tables of the empty
//! states (parsed from the documented `examples/*.toml`, so the inputs are the example values)
//! and removing a section.

use crate::{controls, theme, Ctx};
use acd_core::family::{Family, FamilyReport};
use acd_core::multimission::{AltMission, MultiMissionReport};
use acd_core::performance::{PayloadRange, PsMap};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, Plot, PlotPoint, PlotPoints, Points, Polygon, Text};

/// What the tab asks the app to change in the project.
#[derive(Clone, Debug)]
pub enum Action {
    AddMultiMission(Vec<AltMission>),
    AddFamily(Box<Family>),
    RemoveMultiMission,
    RemoveFamily,
}

fn example(text: &str) -> Project {
    Project::from_toml(text).expect("bundled example is valid")
}

/// Starter `[[alt_mission]]` list: `examples/multimission_trainer.toml`.
pub fn starter_multimission() -> Vec<AltMission> {
    example(include_str!("../../../examples/multimission_trainer.toml")).alt_mission
}

/// Starter `[family]` table: `examples/family_utility.toml`.
pub fn starter_family() -> Family {
    example(include_str!("../../../examples/family_utility.toml"))
        .family
        .expect("example has [family]")
}

/// Apply an [`Action`] to the project; returns the status line.
pub fn apply(project: &mut Project, action: Action) -> String {
    const KEEP: &str = "save the project to keep it";
    match action {
        Action::AddMultiMission(m) => {
            project.alt_mission = m;
            format!("Added starter [[alt_mission]] tables ({KEEP}).")
        }
        Action::AddFamily(f) => {
            project.family = Some(*f);
            format!("Added a starter [family] table ({KEEP}).")
        }
        Action::RemoveMultiMission => {
            project.alt_mission.clear();
            format!("Removed the [[alt_mission]] tables ({KEEP}).")
        }
        Action::RemoveFamily => {
            project.family = None;
            format!("Removed the [family] table ({KEEP}).")
        }
    }
}

fn shown(units: UnitSystem, dim: Dim, si: f64) -> f64 {
    units.show(dim, si).0
}

fn unit(units: UnitSystem, dim: Dim) -> &'static str {
    units.show(dim, 1.0).1
}

fn text(units: UnitSystem, dim: Dim, si: f64) -> String {
    let (v, u) = units.show(dim, si);
    format!("{v:.1} {u}")
}

fn opt(units: UnitSystem, dim: Dim, si: Option<f64>) -> String {
    si.map_or("n/a".into(), |v| text(units, dim, v))
}

fn pct(v: Option<f64>) -> String {
    v.map_or("n/a".into(), |x| format!("{:+.1} %", x * 100.0))
}

/// Notes the solver wrote about a table that produced no report (it starts with `prefix`).
pub fn failure_notes<'a>(notes: &'a [String], prefix: &str) -> Vec<&'a str> {
    notes
        .iter()
        .filter(|n| n.starts_with(prefix))
        .map(String::as_str)
        .collect()
}

fn absent(ui: &mut egui::Ui, text: &str, button: &str, starter: &str) -> bool {
    ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
    ui.add_space(6.0);
    let clicked = controls::button(ui, button, controls::Kind::Primary).clicked();
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(starter).small().weak()).wrap());
    clicked
}

fn remove_button(ui: &mut egui::Ui, a: Action, action: &mut Option<Action>) {
    ui.add_space(4.0);
    if controls::button(ui, "Remove section", controls::Kind::Danger)
        .on_hover_text("Deletes this table from the open project (save to keep the change).")
        .clicked()
    {
        *action = Some(a);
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
                "{what}: no report yet. Wait for the solve to finish."
            ))
            .color(p.dim),
        );
    }
    for w in why {
        ui.add(egui::Label::new(RichText::new(w).color(p.bad)).wrap());
    }
}

/// Show the tab. Returns a project change the app should apply.
pub fn show(ui: &mut egui::Ui, c: &Ctx) -> Option<Action> {
    let mut action = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        theme::caption(
            ui,
            "What the sized design can do beyond its design mission: how far it flies with less payload, where it can climb, and how it changes under other missions or as a family. Report only; none of it changes the sizing.",
            "buildup.performance",
        );
        ui.add_space(4.0);
        let perf = c.solution.and_then(|s| s.performance.as_ref());
        match perf {
            Some(p) => {
                if let Some(pr) = &p.payload_range {
                    theme::card(ui, "Payload-range", |ui| payload_range(ui, c.units, pr));
                    ui.add_space(8.0);
                }
                if let Some(ps) = &p.ps_map {
                    theme::card(ui, "Specific excess power", |ui| ps_map(ui, c.units, ps));
                    ui.add_space(8.0);
                }
            }
            None => {
                theme::card(ui, "Payload-range and Ps map", |ui| {
                    missing_report(ui, c, "Performance", "Performance charts");
                });
                ui.add_space(8.0);
            }
        }
        multimission_card(ui, c, &mut action);
        ui.add_space(8.0);
        family_card(ui, c, &mut action);
    });
    action
}

// ---- Payload-range ----------------------------------------------------------------------

fn payload_range(ui: &mut egui::Ui, u: UnitSystem, pr: &PayloadRange) {
    let p = theme::pal(ui.ctx());
    let ru = unit(u, Dim::Range);
    let mu = unit(u, Dim::Mass);
    let pts: Vec<[f64; 2]> = pr
        .points
        .iter()
        .map(|q| {
            [
                shown(u, Dim::Range, q.range_m),
                shown(u, Dim::Mass, q.payload_kg),
            ]
        })
        .collect();
    let line = pts.clone();
    let labels: Vec<String> = pr.points.iter().map(|q| q.label.clone()).collect();
    let line_pts = line.clone();
    Plot::new("perf_payload_range")
        .height(280.0)
        .x_axis_label(format!("Range ({ru})"))
        .y_axis_label(format!("Payload ({mu})"))
        .include_x(0.0)
        .include_y(0.0)
        .allow_scroll(false)
        .label_formatter(move |name, pt| {
            let head = if name.is_empty() {
                String::new()
            } else {
                format!("{name}\n")
            };
            format!("{head}range = {:.0} {ru}\npayload = {:.0} {mu}", pt.x, pt.y)
        })
        .show(ui, |pu| {
            pu.line(
                Line::new("payload-range", PlotPoints::from(line_pts))
                    .color(p.accent)
                    .width(2.0_f32),
            );
            for (i, pt) in pts.iter().enumerate() {
                pu.points(
                    Points::new(labels[i].clone(), PlotPoints::from(vec![*pt]))
                        .color(theme::series_color(i + 1))
                        .radius(5.0_f32),
                );
                pu.text(
                    Text::new(
                        "",
                        PlotPoint::new(pt[0], pt[1]),
                        RichText::new(format!("  {}", labels[i])).small(),
                    )
                    .anchor(egui::Align2::LEFT_BOTTOM),
                );
            }
        });
    ui.add_space(6.0);
    egui::Grid::new("perf_pr_table")
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for h in ["Point", "Range", "Payload", "Fuel", "Takeoff mass"] {
                ui.label(RichText::new(h).weak());
            }
            ui.end_row();
            for q in &pr.points {
                ui.label(&q.label);
                ui.label(text(u, Dim::Range, q.range_m));
                ui.label(text(u, Dim::Mass, q.payload_kg));
                ui.label(text(u, Dim::Mass, q.fuel_kg));
                ui.label(text(u, Dim::Mass, q.takeoff_kg));
                ui.end_row();
            }
        });
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "Cruise at {} and {}, empty mass {}. The max-fuel and ferry points assume the tanks hold more than the sized fuel (set [performance] tank_capacity to use your own volume).",
                text(u, Dim::Length, pr.altitude_m),
                text(u, Dim::Speed, pr.speed_ms),
                text(u, Dim::Mass, pr.empty_kg),
            ))
            .small()
            .weak(),
        )
        .wrap(),
    );
}

// ---- Ps map -----------------------------------------------------------------------------

fn ps_map(ui: &mut egui::Ui, u: UnitSystem, m: &PsMap) {
    let p = theme::pal(ui.ctx());
    let nm = m.machs.len();
    let na = m.altitudes_m.len();
    let max_ps =
        m.ps.iter()
            .flatten()
            .cloned()
            .fold(0.0_f64, f64::max)
            .max(1e-6);
    let min_ps = m.ps.iter().flatten().cloned().fold(0.0_f64, f64::min);
    let au = unit(u, Dim::Length);
    let pu_unit = unit(u, Dim::ClimbRate);
    let half_m = if nm > 1 {
        (m.machs[1] - m.machs[0]) / 2.0
    } else {
        0.05
    };
    let half_a = if na > 1 {
        shown(u, Dim::Length, (m.altitudes_m[1] - m.altitudes_m[0]) / 2.0)
    } else {
        100.0
    };
    // Cell colour: surplus runs from the neutral card colour to the accent, deficit toward the warning colour.
    let colour_of = |v: f64| -> Color32 {
        if v >= 0.0 {
            lerp(p.card_hover, p.accent, (v / max_ps).clamp(0.0, 1.0) as f32)
        } else {
            lerp(
                p.card_hover,
                p.warn,
                (v / min_ps.min(-1e-6)).clamp(0.0, 1.0) as f32,
            )
        }
    };
    let machs = m.machs.clone();
    let alts = m.altitudes_m.clone();
    let ps = m.ps.clone();
    let hover_ps = m.ps.clone();
    let hover_m = m.machs.clone();
    let hover_a: Vec<f64> = m
        .altitudes_m
        .iter()
        .map(|a| shown(u, Dim::Length, *a))
        .collect();
    Plot::new("perf_ps_map")
        .height(300.0)
        .x_axis_label("Mach")
        .y_axis_label(format!("Altitude ({au})"))
        .allow_scroll(false)
        .allow_zoom(false)
        .allow_drag(false)
        .label_formatter(move |_, pt| {
            // Nearest cell to the pointer.
            let j = hover_m
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - pt.x).abs().total_cmp(&(b.1 - pt.x).abs()))
                .map(|x| x.0);
            let i = hover_a
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - pt.y).abs().total_cmp(&(b.1 - pt.y).abs()))
                .map(|x| x.0);
            match (i, j) {
                (Some(i), Some(j)) => match hover_ps[i * hover_m.len() + j] {
                    Some(v) => format!(
                        "Mach {:.2}, {:.0} {au}\nPs = {:.1} {pu_unit}",
                        hover_m[j],
                        hover_a[i],
                        shown(u, Dim::ClimbRate, v)
                    ),
                    None => format!(
                        "Mach {:.2}, {:.0} {au}\nabove the lift limit",
                        hover_m[j], hover_a[i]
                    ),
                },
                _ => String::new(),
            }
        })
        .show(ui, |pl| {
            for (i, a) in alts.iter().enumerate() {
                let y = shown(u, Dim::Length, *a);
                for (j, mach) in machs.iter().enumerate() {
                    let Some(v) = ps[i * nm + j] else { continue };
                    let cell = vec![
                        [mach - half_m, y - half_a],
                        [mach + half_m, y - half_a],
                        [mach + half_m, y + half_a],
                        [mach - half_m, y + half_a],
                    ];
                    pl.polygon(
                        Polygon::new("", PlotPoints::from(cell))
                            .fill_color(colour_of(v))
                            .stroke(egui::Stroke::NONE),
                    );
                }
            }
        });
    ui.add_space(4.0);
    let mut line = format!(
        "Takeoff mass {}, load factor {:.1}. Blue cells have surplus power (brighter is more), amber cells need more than the engine gives, blank cells are above the lift limit.",
        text(u, Dim::Mass, m.weight_kg),
        m.load_factor
    );
    if let Some((h, mach, v)) = m.peak {
        line.push_str(&format!(
            " Peak Ps {} at Mach {:.2}, {}.",
            text(u, Dim::ClimbRate, v),
            mach,
            text(u, Dim::Length, h)
        ));
    }
    if let Some(h) = m.ps0_altitude_m {
        line.push_str(&format!(
            " Ps stays positive up to {}.",
            text(u, Dim::Length, h)
        ));
    }
    ui.add(egui::Label::new(RichText::new(line).small().weak()).wrap());
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

// ---- Multi-mission ----------------------------------------------------------------------

fn multimission_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Multiple missions", |ui| {
        if c.project.alt_mission.is_empty() {
            if absent(
                ui,
                "Size the same aircraft for several missions (ferry, strike, training sortie) and see which one sets the takeoff weight and by how much the others fall short of it.",
                "Add starter [[alt_mission]] tables",
                "Starter: the two extra missions of examples/multimission_trainer.toml (ferry and light strike). Payloads and legs are PLACEHOLDERs.",
            ) {
                *action = Some(Action::AddMultiMission(starter_multimission()));
            }
            return;
        }
        match c.solution.and_then(|s| s.multimission.as_ref()) {
            Some(r) => multimission_body(ui, c.units, r),
            None => missing_report(ui, c, "Multi-mission", "[[alt_mission]]"),
        }
        remove_button(ui, Action::RemoveMultiMission, action);
    });
}

fn multimission_body(ui: &mut egui::Ui, u: UnitSystem, r: &MultiMissionReport) {
    let p = theme::pal(ui.ctx());
    egui::Grid::new("perf_mm")
        .striped(true)
        .spacing([16.0, 3.0])
        .show(ui, |ui| {
            for h in [
                "Mission",
                "Takeoff mass",
                "Fuel",
                "Payload",
                "Empty",
                "vs envelope",
            ] {
                ui.label(RichText::new(h).weak());
            }
            ui.end_row();
            for row in &r.rows {
                let mut name = row.name.clone();
                if row.primary {
                    name.push_str(" (primary)");
                }
                if row.drives {
                    name.push_str(" (sets the design)");
                }
                let mut t = RichText::new(name);
                if row.drives {
                    t = t.color(p.accent).strong();
                }
                ui.label(t);
                ui.label(opt(u, Dim::Mass, row.w0));
                ui.label(opt(u, Dim::Mass, row.fuel));
                ui.label(text(u, Dim::Mass, row.payload));
                ui.label(opt(u, Dim::Mass, row.empty));
                ui.label(
                    row.w0_ratio
                        .map_or("does not close".into(), |x| format!("{:.1} %", x * 100.0)),
                );
                ui.end_row();
            }
        });
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "{} sets the design. Envelope takeoff mass {} ({} over the primary mission), wing area {}.",
                r.driver,
                text(u, Dim::Mass, r.w0),
                pct(Some(r.growth_over_primary - 1.0)),
                text(u, Dim::Area, r.wing_area),
            ))
            .small()
            .weak(),
        )
        .wrap(),
    );
}

// ---- Family -----------------------------------------------------------------------------

fn family_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Aircraft family", |ui| {
        if c.project.family.is_none() {
            if absent(
                ui,
                "Stretch or shrink the fuselage, share the wing between variants and see the weight and fuel cost of commonality against a dedicated design for each.",
                "Add starter [family] table",
                "Starter: examples/family_utility.toml (stretch variants with new and shared wing). The stretch, sharing and payload-per-seat numbers are PLACEHOLDERs.",
            ) {
                *action = Some(Action::AddFamily(Box::new(starter_family())));
            }
            return;
        }
        match c.solution.and_then(|s| s.family.as_ref()) {
            Some(r) => family_body(ui, c.units, r),
            None => missing_report(ui, c, "Family", "[family]"),
        }
        remove_button(ui, Action::RemoveFamily, action);
    });
}

fn family_body(ui: &mut egui::Ui, u: UnitSystem, r: &FamilyReport) {
    let p = theme::pal(ui.ctx());
    ui.label(
        RichText::new(format!(
            "Base: takeoff mass {}, payload {}, fuel {}, wing area {}.",
            text(u, Dim::Mass, r.base_w0),
            text(u, Dim::Mass, r.base_payload),
            text(u, Dim::Mass, r.base_fuel),
            text(u, Dim::Area, r.base_wing_area),
        ))
        .small()
        .weak(),
    );
    ui.add_space(4.0);
    egui::ScrollArea::horizontal().show(ui, |ui| {
        egui::Grid::new("perf_family")
            .striped(true)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "Variant",
                    "Stretch",
                    "Payload",
                    "Takeoff mass",
                    "Fuel",
                    "Wing area",
                    "Commonality",
                    "Mass vs dedicated",
                    "Fuel vs dedicated",
                    "Checks",
                ] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for v in &r.rows {
                    let name = if v.shared_wing {
                        format!("{} (shared wing)", v.name)
                    } else {
                        v.name.clone()
                    };
                    ui.label(name);
                    ui.label(text(u, Dim::Length, v.stretch));
                    ui.label(text(u, Dim::Mass, v.payload));
                    ui.label(opt(u, Dim::Mass, v.w0));
                    ui.label(opt(u, Dim::Mass, v.fuel));
                    ui.label(opt(u, Dim::Area, v.wing_area));
                    ui.label(
                        v.commonality
                            .map_or("n/a".into(), |x| format!("{:.0} %", x * 100.0)),
                    );
                    ui.label(pct(v.w0_penalty));
                    ui.label(pct(v.fuel_penalty));
                    if v.w0.is_none() {
                        ui.label(RichText::new("does not close").color(p.bad));
                    } else if v.ws_ok && v.thrust_ok {
                        ui.label(RichText::new("ok").color(p.good));
                    } else {
                        let why = match (v.ws_ok, v.thrust_ok) {
                            (false, false) => "wing loading and thrust",
                            (false, true) => "wing loading",
                            _ => "thrust",
                        };
                        ui.label(RichText::new(why).color(p.warn));
                    }
                    ui.end_row();
                }
            });
    });
    if let Some(m) = r.mean_commonality {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Mean commonality {:.0} %.", m * 100.0))
                .small()
                .weak(),
        );
    }
}
