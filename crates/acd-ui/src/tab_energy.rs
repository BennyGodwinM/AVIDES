//! Energy tab: the two report-only energy studies. `[solar]` (day-night energy balance of a
//! solar-electric aircraft: array output, night battery, required array, seasonal margin) and
//! `[powertrain]` (all-electric and hybrid architectures re-sized against the fuel baseline,
//! per-leg power, drop-in battery swap).
//!
//! The reports come from the solver (read from the [`Solution`]); this tab only formats them.
//! The inputs are edited in the Editor tab; the empty states offer a one-click starter table
//! parsed from the documented `examples/*.toml`, and each present table has Remove section.

use crate::study_ui::{absent, checks_list, missing_report, remove_button, table};
use crate::{theme, Ctx};
use acd_core::powertrain::{CaseReport, PowertrainInputs, PowertrainReport};
use acd_core::solar::{SolarInputs, SolarReport};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, RichText};
use egui_plot::{Bar, BarChart, Legend, Line, PlotPoints};

/// What the tab asks the app to change in the project.
#[derive(Clone, Debug)]
pub enum Action {
    AddSolar(Box<SolarInputs>),
    AddPowertrain(Box<PowertrainInputs>),
    RemoveSolar,
    RemovePowertrain,
}

fn example(text: &str) -> Project {
    Project::from_toml(text).expect("bundled example is valid")
}

/// Starter `[solar]` table: `examples/solar_hale_uav.toml`.
pub fn starter_solar() -> SolarInputs {
    example(include_str!("../../../examples/solar_hale_uav.toml"))
        .solar
        .expect("example has [solar]")
}

/// Starter `[powertrain]` table: `examples/powertrain_trainer.toml`.
pub fn starter_powertrain() -> PowertrainInputs {
    example(include_str!("../../../examples/powertrain_trainer.toml"))
        .powertrain
        .expect("example has [powertrain]")
}

/// Apply an [`Action`] to the project; returns the status line.
pub fn apply(project: &mut Project, action: Action) -> String {
    const KEEP: &str = "save the project to keep it";
    match action {
        Action::AddSolar(s) => {
            project.solar = Some(*s);
            format!("Added a starter [solar] table ({KEEP}).")
        }
        Action::AddPowertrain(s) => {
            project.powertrain = Some(*s);
            format!("Added a starter [powertrain] table ({KEEP}).")
        }
        Action::RemoveSolar => {
            project.solar = None;
            format!("Removed the [solar] table ({KEEP}).")
        }
        Action::RemovePowertrain => {
            project.powertrain = None;
            format!("Removed the [powertrain] table ({KEEP}).")
        }
    }
}

fn text(u: UnitSystem, dim: Dim, si: f64) -> String {
    let (v, un) = u.show(dim, si);
    format!("{v:.1} {un}")
}

/// Show the tab. Returns a project change the app should apply.
pub fn show(ui: &mut egui::Ui, c: &Ctx) -> Option<Action> {
    let mut action = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        theme::caption(
            ui,
            "Energy studies. Solar balances the day's array output against the 24 hour load and the night battery; the powertrain study re-sizes the design with batteries and machines. Report only; neither changes the sizing. Edit the inputs in the Editor tab.",
            "buildup.solar",
        );
        ui.add_space(4.0);
        // The study with a table comes first.
        let solar_first = c.project.solar.is_some() || c.project.powertrain.is_none();
        for i in 0..2 {
            if i > 0 {
                ui.add_space(8.0);
            }
            if (i == 0) == solar_first {
                solar_card(ui, c, &mut action);
            } else {
                powertrain_card(ui, c, &mut action);
            }
        }
    });
    action
}

// ---- Solar ------------------------------------------------------------------------------

fn solar_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Solar energy balance", |ui| {
        if c.project.solar.is_none() {
            if absent(
                ui,
                "Whether the array can charge enough battery during the day to fly the night: energy balance, battery mass, the array that just closes it and the margin through the seasons.",
                "Load example [solar] values",
                "Example values: the HALE values of examples/solar_hale_uav.toml. Most are typical example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddSolar(Box::new(starter_solar())));
            }
            return;
        }
        if !c.project.propulsion.is_propeller() {
            let p = theme::pal(ui.ctx());
            ui.add(
                egui::Label::new(
                    RichText::new("This project is a jet design. The solar study assumes a slow electric propeller aircraft (the starter is a HALE UAV), so the numbers below are not meaningful for it.")
                        .small()
                        .color(p.warn),
                )
                .wrap(),
            );
            ui.add_space(4.0);
        }
        match c.solution.and_then(|s| s.solar.as_ref()) {
            Some(r) => solar_body(
                ui,
                c.units,
                r,
                c.project.solar.as_ref().map_or(1.0, |x| x.required_margin),
            ),
            None => missing_report(ui, c, "Solar", "[solar]"),
        }
        remove_button(ui, Action::RemoveSolar, action);
    });
}

/// Watts, switching to kW and MW so a mismatched project does not print eight digits.
fn power_text(w: f64) -> String {
    let a = w.abs();
    if a >= 1.0e6 {
        format!("{:.2} MW", w / 1.0e6)
    } else if a >= 1.0e4 {
        format!("{:.1} kW", w / 1.0e3)
    } else {
        format!("{w:.0} W")
    }
}

fn solar_body(ui: &mut egui::Ui, u: UnitSystem, r: &SolarReport, need: f64) {
    let p = theme::pal(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        if r.closes {
            crate::controls::badge(ui, "energy balance closes", p.good);
        } else {
            crate::controls::badge(ui, "does not close", p.bad);
        }
        ui.label(
            RichText::new(format!(
                "margin {:.2} · day {:.1} h, night {:.1} h",
                r.margin, r.day_length_h, r.night_length_h
            ))
            .weak(),
        );
    });
    ui.add_space(6.0);
    energy_chart(ui, r);
    ui.add_space(6.0);
    let rows = vec![
        ("Sun".to_string(), format!(
            "latitude {:.1} deg, day {}, declination {:.1} deg; noon irradiance {:.0} W/m2, {:.1} kWh/m2 a day",
            r.latitude_deg, r.day_of_year, r.declination_deg, r.noon_irradiance, r.daily_insolation_kwh_m2
        )),
        ("Flight".to_string(), format!(
            "{} at {}, {}, CL {:.2}, L/D {:.1}",
            text(u, Dim::Length, r.altitude_m),
            text(u, Dim::Speed, r.speed_ms),
            text(u, Dim::Mass, r.mass_kg),
            r.cl_cruise,
            r.l_over_d
        )),
        ("Array".to_string(), format!(
            "{} covered of {} wing, rated {:.1} kW, {}",
            text(u, Dim::Area, r.array_area),
            text(u, Dim::Area, r.wing_area),
            r.array_rated_w / 1000.0,
            text(u, Dim::Mass, r.array_mass)
        )),
        ("Power".to_string(), format!(
            "aerodynamic {}, total load {}",
            power_text(r.aero_power_w), power_text(r.load_w)
        )),
        ("Night battery".to_string(), format!(
            "needed {}, fitted {}; carries the load {:.1} h",
            text(u, Dim::Mass, r.battery_mass_needed),
            text(u, Dim::Mass, r.battery_mass_used),
            r.night_endurance_h
        )),
        ("Energy system".to_string(), format!(
            "{} against a budget of {}",
            text(u, Dim::Mass, r.energy_system_mass),
            text(u, Dim::Mass, r.mass_budget)
        )),
        ("Array that closes".to_string(), match (r.required_array_area, r.required_coverage) {
            (Some(a), Some(cov)) => format!("{} ({:.0} % coverage)", text(u, Dim::Area, a), cov * 100.0),
            _ => "not possible at this latitude and day".into(),
        }),
    ];
    table(ui, "energy_solar_rows", &rows);
    if !r.seasonal.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("Through the year").weak());
        seasonal_chart(ui, r, need);
    }
    ui.add_space(6.0);
    checks_list(ui, "energy_solar_checks", &r.checks);
    for n in &r.notes {
        ui.add(egui::Label::new(RichText::new(n).small().weak()).wrap());
    }
}

fn energy_chart(ui: &mut egui::Ui, r: &SolarReport) {
    let items = [
        ("Array output", r.solar_wh),
        ("Load (24 h)", r.load_24h_wh),
        ("Used directly", r.direct_wh),
        ("Surplus to battery", r.surplus_wh),
        ("Battery discharge", r.discharge_wh),
    ];
    let names: Vec<String> = items.iter().map(|i| i.0.to_string()).collect();
    theme::plot_scope(ui, |ui| {
        let names2 = names.clone();
        crate::theme::gplot("energy_solar_bars")
            .height(190.0)
            .y_axis_label("Energy (kWh)")
            .include_y(0.0)
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_drag(false)
            .x_axis_formatter(move |m, _| {
                let i = m.value.round();
                if (m.value - i).abs() < 0.01 && i >= 0.0 {
                    names2.get(i as usize).cloned().unwrap_or_default()
                } else {
                    String::new()
                }
            })
            .label_formatter(|name, pt| format!("{name}\n{:.1} kWh", pt.y))
            .show(ui, |pu| {
                for (i, (n, v)) in items.iter().enumerate() {
                    pu.bar_chart(
                        BarChart::new(
                            *n,
                            vec![Bar::new(i as f64, v / 1000.0).width(0.55).name(*n)],
                        )
                        .color(theme::series_color(i)),
                    );
                }
            });
    });
}

fn seasonal_chart(ui: &mut egui::Ui, r: &SolarReport, need: f64) {
    let p = theme::pal(ui.ctx());
    let margin: Vec<[f64; 2]> = r
        .seasonal
        .iter()
        .map(|s| [s.day_of_year as f64, s.margin.min(10.0)])
        .collect();
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("energy_solar_season")
            .height(140.0)
            .legend(Legend::default())
            .x_axis_label("Day of year")
            .y_axis_label("Energy margin")
            .include_y(0.0)
            .allow_scroll(false)
            .label_formatter(|_, pt| format!("day {:.0}\nmargin {:.2}", pt.x, pt.y))
            .show(ui, |pu| {
                pu.line(
                    Line::new("margin", PlotPoints::from(margin))
                        .color(p.accent)
                        .width(2.0_f32),
                );
                pu.hline(
                    egui_plot::HLine::new("required margin", need)
                        .color(p.warn)
                        .style(egui_plot::LineStyle::dashed_dense()),
                );
            });
    });
}

// ---- Powertrain -------------------------------------------------------------------------

fn powertrain_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Electric and hybrid powertrain", |ui| {
        if c.project.powertrain.is_none() {
            if absent(
                ui,
                "Re-size the design with a battery-electric, series hybrid or parallel hybrid powertrain and compare takeoff mass, battery and machine mass and energy against the fuel baseline.",
                "Load example [powertrain] values",
                "Example values: the trainer values of examples/powertrain_trainer.toml. Most are typical example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddPowertrain(Box::new(starter_powertrain())));
            }
            return;
        }
        match c.solution.and_then(|s| s.powertrain.as_ref()) {
            Some(r) => powertrain_body(ui, c.units, r),
            None => missing_report(ui, c, "Powertrain", "[powertrain]"),
        }
        remove_button(ui, Action::RemovePowertrain, action);
    });
}

fn case_parts(c: &CaseReport) -> [(&'static str, f64); 5] {
    [
        ("Payload and structure", c.other_kg),
        ("Battery", c.battery_kg),
        (
            "Motor, inverter, cooling",
            c.motor_kg + c.inverter_kg + c.cooling_kg,
        ),
        ("Engine and generator", c.engine_kg + c.generator_kg),
        ("Fuel", c.fuel_kg),
    ]
}

fn powertrain_body(ui: &mut egui::Ui, u: UnitSystem, r: &PowertrainReport) {
    let p = theme::pal(ui.ctx());
    ui.label(
        RichText::new(format!(
            "Baseline fuel design: takeoff {}, fuel {}, engine {}, installed {:.0} kW.",
            text(u, Dim::Mass, r.baseline_w0_kg),
            text(u, Dim::Mass, r.baseline_fuel_kg),
            text(u, Dim::Mass, r.baseline_engine_kg),
            r.baseline_installed_kw
        ))
        .small()
        .weak(),
    );
    ui.add_space(6.0);
    mass_chart(ui, u, r);
    ui.add_space(6.0);
    egui::ScrollArea::horizontal().show(ui, |ui| {
        egui::Grid::new("energy_pt_cases")
            .striped(true)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "Architecture",
                    "Takeoff mass",
                    "vs baseline",
                    "Battery",
                    "Pack energy",
                    "Peak shaft",
                    "Machine",
                    "Fuel",
                ] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for cs in &r.cases {
                    ui.label(&cs.name);
                    if cs.converged {
                        ui.label(text(u, Dim::Mass, cs.w0_kg));
                    } else {
                        ui.label(RichText::new("does not close").color(p.bad));
                    }
                    let col = if cs.delta_w0_pct > 0.0 {
                        p.warn
                    } else {
                        p.good
                    };
                    ui.label(RichText::new(format!("{:+.1} %", cs.delta_w0_pct)).color(col));
                    ui.label(format!(
                        "{} ({:.0} %)",
                        text(u, Dim::Mass, cs.battery_kg),
                        cs.battery_fraction * 100.0
                    ));
                    ui.label(format!("{:.1} kWh", cs.battery_kwh));
                    ui.label(format!("{:.0} kW", cs.peak_shaft_kw));
                    ui.label(format!("{:.0} kW", cs.motor_kw));
                    ui.label(text(u, Dim::Mass, cs.fuel_kg));
                    ui.end_row();
                }
            });
    });
    if let Some(d) = &r.drop_in {
        ui.add_space(8.0);
        ui.label(RichText::new("Drop-in battery swap (same takeoff mass)").weak());
        table(
            ui,
            "energy_pt_dropin",
            &[
                (
                    "Battery that fits".into(),
                    format!(
                        "{} ({:.0} % of takeoff mass)",
                        text(u, Dim::Mass, d.battery_kg),
                        d.battery_fraction * 100.0
                    ),
                ),
                (
                    "Cruise".into(),
                    format!(
                        "{} at {}, L/D {:.1}",
                        text(u, Dim::Speed, d.cruise_speed_ms),
                        text(u, Dim::Length, d.cruise_altitude_m),
                        d.l_over_d
                    ),
                ),
                (
                    "Range and endurance".into(),
                    format!(
                        "{} and {:.1} h at cruise, up to {:.1} h at minimum power ({})",
                        text(u, Dim::Range, d.range_km * 1000.0),
                        d.cruise_endurance_h,
                        d.max_endurance_h,
                        text(u, Dim::Speed, d.max_endurance_speed_ms)
                    ),
                ),
                (
                    "Design mission".into(),
                    format!(
                        "{} and {:.1} h needed",
                        text(u, Dim::Range, d.mission_range_km * 1000.0),
                        d.mission_endurance_h
                    ),
                ),
            ],
        );
    }
    if !r.segments.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("Power by mission leg (all-electric)").weak());
        egui::Grid::new("energy_pt_segments")
            .striped(true)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for h in ["Leg", "Time", "L/D", "Shaft", "Pack output", "Pack energy"] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for s in &r.segments {
                    ui.label(&s.name);
                    ui.label(
                        s.duration_s
                            .map_or("energy only".into(), |t| format!("{:.1} min", t / 60.0)),
                    );
                    ui.label(s.l_over_d.map_or("n/a".into(), |x| format!("{x:.1}")));
                    ui.label(s.shaft_kw.map_or("n/a".into(), |x| format!("{x:.0} kW")));
                    ui.label(s.battery_kw.map_or("n/a".into(), |x| format!("{x:.0} kW")));
                    ui.label(format!("{:.0} Wh", s.battery_wh));
                    ui.end_row();
                }
            });
    }
    ui.add_space(6.0);
    checks_list(ui, "energy_pt_checks", &r.checks);
    for n in &r.notes {
        ui.add(egui::Label::new(RichText::new(n).small().weak()).wrap());
    }
}

/// Stacked mass bars: the baseline fuel design and each architecture.
fn mass_chart(ui: &mut egui::Ui, u: UnitSystem, r: &PowertrainReport) {
    let (k, un) = u.show(Dim::Mass, 1.0);
    let mut names = vec!["Fuel baseline".to_string()];
    names.extend(r.cases.iter().map(|c| c.name.clone()));
    // Baseline split: engine and fuel; the rest is payload, structure and systems.
    let base_other = r.baseline_w0_kg - r.baseline_fuel_kg - r.baseline_engine_kg;
    let mut cols: Vec<[f64; 5]> = vec![[
        base_other,
        0.0,
        0.0,
        r.baseline_engine_kg,
        r.baseline_fuel_kg,
    ]];
    for c in &r.cases {
        let p = case_parts(c);
        cols.push([p[0].1, p[1].1, p[2].1, p[3].1, p[4].1]);
    }
    let labels = [
        "Payload and structure",
        "Battery",
        "Motor, inverter, cooling",
        "Engine and generator",
        "Fuel",
    ];
    let mut below = vec![0.0_f64; cols.len()];
    let mut charts: Vec<BarChart> = Vec::new();
    for (j, label) in labels.iter().enumerate() {
        let bars: Vec<Bar> = cols
            .iter()
            .enumerate()
            .map(|(i, c)| {
                Bar::new(i as f64, c[j] * k)
                    .base_offset(below[i] * k)
                    .width(0.5)
                    .name(&names[i])
            })
            .collect();
        for (i, c) in cols.iter().enumerate() {
            below[i] += c[j];
        }
        charts.push(BarChart::new(*label, bars).color(theme::series_color(j)));
    }
    theme::plot_scope(ui, |ui| {
        let names2 = names.clone();
        crate::theme::gplot("energy_pt_mass")
            .height(200.0)
            .legend(Legend::default().position(egui_plot::Corner::LeftTop))
            .y_axis_label(format!("Mass ({un})"))
            .include_y(0.0)
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_drag(false)
            .x_axis_formatter(move |m, _| {
                let i = m.value.round();
                if (m.value - i).abs() < 0.01 && i >= 0.0 {
                    names2.get(i as usize).cloned().unwrap_or_default()
                } else {
                    String::new()
                }
            })
            .label_formatter(move |name, pt| format!("{name}\n{:.0} {un}", pt.y))
            .show(ui, |pu| {
                for ch in charts {
                    pu.bar_chart(ch);
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starters_parse_and_actions_round_trip() {
        let mut p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        apply(&mut p, Action::AddSolar(Box::new(starter_solar())));
        apply(
            &mut p,
            Action::AddPowertrain(Box::new(starter_powertrain())),
        );
        assert!(p.solar.is_some() && p.powertrain.is_some());
        apply(&mut p, Action::RemoveSolar);
        apply(&mut p, Action::RemovePowertrain);
        assert!(p.solar.is_none() && p.powertrain.is_none());
    }
}
