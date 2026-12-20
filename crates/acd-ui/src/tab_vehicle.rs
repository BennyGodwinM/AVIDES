//! Vehicle studies tab: the report-only configuration studies that had no screen. `[landing_gear]`
//! (ground loads, tires, tip-back, tail-strike and overturn angles), `[supersonic]` (area rule:
//! cross-section distribution against a Sears-Haack body, wave drag by Mach, optional
//! optimization) and `[materials]` (structure mass, takeoff mass and cost of each candidate
//! material against the baseline).
//!
//! Reports come from the solver (read from the [`Solution`]); this tab only formats them. The
//! empty states offer a one-click starter table parsed from the documented `examples/*.toml`;
//! each present table has Remove section. Inputs are edited in the Editor tab (the drag buildup in the project file).

use crate::study_ui::{absent, checks_list, missing_report, remove_button, table};
use crate::{theme, Ctx};
use acd_core::landing_gear::{LandingGearInputs, LandingGearReport};
use acd_core::materials::{MaterialsInputs, MaterialsReport};
use acd_core::supersonic::{SupersonicInputs, SupersonicReport};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, RichText};
use egui_plot::{Bar, BarChart, Legend, Line, PlotPoints};

/// What the tab asks the app to change in the project.
#[derive(Clone, Debug)]
pub enum Action {
    AddLandingGear(Box<LandingGearInputs>),
    AddSupersonic(Box<SupersonicInputs>),
    AddMaterials(Box<MaterialsInputs>),
    RemoveLandingGear,
    RemoveSupersonic,
    RemoveMaterials,
    AddAeroBuildup(Box<acd_core::aero_buildup::AeroBuildupSpec>),
    RemoveAeroBuildup,
}

fn example(text: &str) -> Project {
    Project::from_toml(text).expect("bundled example is valid")
}

/// Starter `[landing_gear]`: `examples/landing_gear_light.toml`.
pub fn starter_gear() -> LandingGearInputs {
    example(include_str!("../../../examples/landing_gear_light.toml"))
        .landing_gear
        .expect("example has [landing_gear]")
}

/// Starter `[supersonic]`: `examples/supersonic_fighter.toml`.
pub fn starter_supersonic() -> SupersonicInputs {
    example(include_str!("../../../examples/supersonic_fighter.toml"))
        .supersonic
        .expect("example has [supersonic]")
}

/// Starter `[materials]`: `examples/materials_light.toml`.
pub fn starter_materials() -> MaterialsInputs {
    example(include_str!("../../../examples/materials_light.toml"))
        .materials
        .expect("example has [materials]")
}

/// Apply an [`Action`] to the project; returns the status line.
pub fn apply(project: &mut Project, action: Action) -> String {
    const KEEP: &str = "save the project to keep it";
    match action {
        Action::AddLandingGear(mut s) => {
            // Without a [balance] table the CG range must come from the table itself.
            let mut note = String::new();
            if project.balance.is_none() && s.cg_forward_station.is_none() {
                if let (Some(m), Some(n)) = (s.main_station, s.nose_station) {
                    let wb = m.0 - n.0;
                    s.cg_forward_station = Some(acd_core::units::Qty(m.0 - 0.25 * wb));
                    s.cg_aft_station = Some(acd_core::units::Qty(m.0 - 0.12 * wb));
                    note = " The CG range (12 to 25 percent of the wheel base ahead of the main gear) is a PLACEHOLDER because the project has no [balance] table.".into();
                }
            }
            project.landing_gear = Some(*s);
            format!("Added a starter [landing_gear] table ({KEEP}).{note}")
        }
        Action::AddSupersonic(s) => {
            project.supersonic = Some(*s);
            format!("Added a starter [supersonic] table ({KEEP}).")
        }
        Action::AddMaterials(s) => {
            project.materials = Some(*s);
            format!("Added a starter [materials] table ({KEEP}).")
        }
        Action::AddAeroBuildup(s) => {
            project.aero_buildup = Some(*s);
            format!("Added a starter [aero_buildup] table; it replaces the entered cd0 and k1 ({KEEP}).")
        }
        Action::RemoveAeroBuildup => {
            project.aero_buildup = None;
            format!("Removed the [aero_buildup] table ({KEEP}).")
        }
        Action::RemoveLandingGear => {
            project.landing_gear = None;
            format!("Removed the [landing_gear] table ({KEEP}).")
        }
        Action::RemoveSupersonic => {
            project.supersonic = None;
            format!("Removed the [supersonic] table ({KEEP}).")
        }
        Action::RemoveMaterials => {
            project.materials = None;
            format!("Removed the [materials] table ({KEEP}).")
        }
    }
}

fn text(u: UnitSystem, dim: Dim, si: f64) -> String {
    let (v, un) = u.show(dim, si);
    format!("{v:.2} {un}")
}

fn deg(v: Option<f64>) -> String {
    v.map_or("n/a".into(), |x| format!("{x:.1} deg"))
}

fn kg(v: Option<f64>, u: UnitSystem) -> String {
    v.map_or("n/a".into(), |x| text(u, Dim::Mass, x))
}

/// Show the tab. Returns a project change the app should apply.
#[derive(Default)]
pub struct State {
    pub vlm: crate::tab_vlm::State,
}

pub fn show(state: &mut State, ui: &mut egui::Ui, c: &Ctx) -> Option<Action> {
    let mut action = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        let ss_on = acd_core::modules::is_on(c.project, acd_core::modules::Module::Supersonic);
        theme::caption(
            ui,
            if ss_on {
                "Configuration studies that read the sized design: landing gear layout, supersonic area rule, structural material trades and a vortex-lattice screening of the lifting surfaces. Report only; none changes the sizing. Studies with a table come first."
            } else {
                "Configuration studies that read the sized design: landing gear layout, structural material trades and a vortex-lattice screening of the lifting surfaces. Report only; none changes the sizing. Studies with a table come first. The supersonic area rule is in the Modules menu."
            },
            "vehicle.overview",
        );
        ui.add_space(4.0);
        let mut order: Vec<usize> = [0_usize, 1, 2].into_iter().filter(|i| *i != 1 || ss_on).collect();
        let present = |i: usize| match i {
            0 => c.project.landing_gear.is_some(),
            1 => c.project.supersonic.is_some(),
            _ => c.project.materials.is_some(),
        };
        order.sort_by_key(|i| !present(*i));
        for (n, i) in order.into_iter().enumerate() {
            if n > 0 {
                ui.add_space(8.0);
            }
            match i {
                0 => gear_card(ui, c, &mut action),
                1 => supersonic_card(ui, c, &mut action),
                _ => materials_card(ui, c, &mut action),
            }
        }
        ui.add_space(8.0);
        crate::tab_aerobuild::card(ui, c, &mut action);
        ui.add_space(8.0);
        crate::tab_vlm::card(&mut state.vlm, ui, c);
    });
    action
}

// ---- Landing gear -----------------------------------------------------------------------

fn gear_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Landing gear layout", |ui| {
        if c.project.landing_gear.is_none() {
            if absent(
                ui,
                "Static and braking loads on the nose and main gear over the CG range, tire sizes, and the tip-back, tail-strike, overturn and wing-tip clearance angles (Raymer ch. 11, Roskam Part IV).",
                "Load example [landing_gear] values",
                "Example values: the light-aircraft values of examples/landing_gear_light.toml. Most are typical example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddLandingGear(Box::new(starter_gear())));
            }
            return;
        }
        match c.solution.and_then(|s| s.landing_gear.as_ref()) {
            Some(r) => gear_body(ui, c.units, r),
            None => missing_report(ui, c, "Landing gear", "[landing_gear]"),
        }
        remove_button(ui, Action::RemoveLandingGear, action);
    });
}

fn gear_body(ui: &mut egui::Ui, u: UnitSystem, r: &LandingGearReport) {
    let m = |x: f64| text(u, Dim::Mass, x);
    let l = |x: f64| text(u, Dim::Length, x);
    let rows = vec![
        (
            "Layout".to_string(),
            format!(
                "{:?}, weight {}, wheel base {}, track {}",
                r.config,
                m(r.weight_kg),
                l(r.wheel_base),
                l(r.track)
            ),
        ),
        (
            "CG range".to_string(),
            format!(
                "{} to {} ({})",
                l(r.cg_forward_station),
                l(r.cg_aft_station),
                r.cg_source
            ),
        ),
        (
            "Main wheel".to_string(),
            format!(
                "static {} each, design {}",
                m(r.main_wheel_load_kg),
                m(r.main_wheel_design_kg)
            ),
        ),
        (
            "Nose or tail wheel".to_string(),
            format!(
                "static {}, design {}, braking {}",
                kg(r.nose_wheel_load_kg, u),
                kg(r.nose_wheel_design_kg, u),
                kg(r.braking_nose_load_kg, u)
            ),
        ),
        (
            "Main tire".to_string(),
            tire(u, r.main_tire.diameter_m, r.main_tire.width_m, r.main_tire.load_per_wheel_kg),
        ),
        (
            "Front tire (range)".to_string(),
            format!(
                "{} to {}",
                tire(u, r.front_tire_min.diameter_m, r.front_tire_min.width_m, r.front_tire_min.load_per_wheel_kg),
                tire(u, r.front_tire_max.diameter_m, r.front_tire_max.width_m, r.front_tire_max.load_per_wheel_kg)
            ),
        ),
        (
            "Angles".to_string(),
            format!(
                "tip-back {}, tail strike {} ({} compressed), overturn {:.1} deg, wing-tip clearance {}",
                deg(r.tipback_deg),
                deg(r.tail_strike_deg),
                deg(r.tail_strike_compressed_deg),
                r.overturn_deg,
                deg(r.wingtip_clearance_deg)
            ),
        ),
    ];
    table(ui, "veh_gear_rows", &rows);
    if !r.loads.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("Load share by CG case").weak());
        egui::Grid::new("veh_gear_loads")
            .striped(true)
            .spacing([16.0, 3.0])
            .show(ui, |ui| {
                for h in ["CG case", "Station", "Nose or tail", "Main (together)"] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for g in &r.loads {
                    ui.label(&g.name);
                    ui.label(l(g.cg_station));
                    ui.label(format!("{:.1} %", g.front_fraction * 100.0));
                    ui.label(format!("{:.1} %", g.main_fraction * 100.0));
                    ui.end_row();
                }
            });
    }
    ui.add_space(6.0);
    checks_list(ui, "veh_gear_checks", &r.checks);
    notes(ui, &r.notes);
}

fn tire(u: UnitSystem, d: f64, w: f64, load: f64) -> String {
    format!(
        "{} x {}, {} per wheel",
        text(u, Dim::Length, d),
        text(u, Dim::Length, w),
        text(u, Dim::Mass, load)
    )
}

fn notes(ui: &mut egui::Ui, n: &[String]) {
    for t in n {
        ui.add(egui::Label::new(RichText::new(t).small().weak()).wrap());
    }
}

// ---- Supersonic -------------------------------------------------------------------------

fn supersonic_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Supersonic area rule", |ui| {
        if c.project.supersonic.is_none() {
            if absent(
                ui,
                "Cross-section area distribution against the ideal Sears-Haack body of the same length and volume, wave drag by Mach number, and an optional redistribution of the body area.",
                "Load example [supersonic] values",
                "Example values: the fighter values of examples/supersonic_fighter.toml. Most are typical example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddSupersonic(Box::new(starter_supersonic())));
            }
            return;
        }
        match c.solution.and_then(|s| s.supersonic.as_ref()) {
            Some(r) => supersonic_body(ui, c.units, r),
            None => missing_report(ui, c, "Supersonic", "[supersonic]"),
        }
        remove_button(ui, Action::RemoveSupersonic, action);
    });
}

fn supersonic_body(ui: &mut egui::Ui, u: UnitSystem, r: &SupersonicReport) {
    let p = theme::pal(ui.ctx());
    let (kl, lu) = u.show(Dim::Length, 1.0);
    let (ka, au) = u.show(Dim::Area, 1.0);
    let actual: Vec<[f64; 2]> = r
        .stations
        .iter()
        .map(|s| [s.station * kl, s.area * ka])
        .collect();
    let ideal: Vec<[f64; 2]> = r
        .stations
        .iter()
        .map(|s| [s.station * kl, s.ideal_area * ka])
        .collect();
    let optimized: Option<Vec<[f64; 2]>> = r.optimization.as_ref().map(|o| {
        o.rows
            .iter()
            .map(|s| [s.station * kl, (s.wing + s.body_optimized) * ka])
            .collect()
    });
    ui.label(RichText::new("Cross-section area along the body").weak());
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("veh_area_rule")
            .height(210.0)
            .legend(Legend::default().position(egui_plot::Corner::LeftTop))
            .x_axis_label(format!("Station ({lu})"))
            .y_axis_label(format!("Area ({au})"))
            .include_y(0.0)
            .allow_scroll(false)
            .label_formatter(move |n, pt| {
                format!("{n}\nx = {:.2} {lu}\nA = {:.3} {au}", pt.x, pt.y)
            })
            .show(ui, |pu| {
                pu.line(
                    Line::new("Design", PlotPoints::from(actual))
                        .color(p.accent)
                        .width(2.0_f32),
                );
                if let Some(o) = optimized {
                    pu.line(
                        Line::new("Optimized", PlotPoints::from(o))
                            .color(theme::series_color(2))
                            .width(2.0_f32),
                    );
                }
                pu.line(
                    Line::new("Sears-Haack ideal", PlotPoints::from(ideal))
                        .color(theme::series_color(1))
                        .style(egui_plot::LineStyle::dashed_dense())
                        .width(1.5_f32),
                );
            });
    });
    ui.add_space(6.0);
    let rows = vec![
        (
            "Body".to_string(),
            format!(
                "length {}, reference area {}, volume {}, fineness {:.1}",
                text(u, Dim::Length, r.length),
                text(u, Dim::Area, r.ref_area),
                text(u, Dim::Volume, r.volume),
                r.fineness
            ),
        ),
        (
            "Area rule".to_string(),
            format!(
                "maximum area {} at {:.0} % of length; deviation from ideal {:.3} rms, {:.3} max at {}; {} bump(s)",
                text(u, Dim::Area, r.a_max),
                r.x_max_fraction * 100.0,
                r.rms_deviation,
                r.max_deviation,
                text(u, Dim::Length, r.max_deviation_station),
                r.bumps
            ),
        ),
        (
            "Wave-drag factor".to_string(),
            format!("E_WD {:.2}; length rule: {}", r.ewd, r.length_rule),
        ),
    ];
    table(ui, "veh_ss_rows", &rows);
    if let Some(o) = &r.optimization {
        ui.add_space(6.0);
        ui.label(RichText::new("Optimization").weak());
        table(
            ui,
            "veh_ss_opt",
            &[
                (
                    "Wave-drag measure".into(),
                    format!(
                        "{:.3} to {:.3} (ideal {:.3}), a {:.0} % reduction",
                        o.dq_baseline,
                        o.dq_optimized,
                        o.dq_ideal,
                        o.reduction * 100.0
                    ),
                ),
                (
                    "E_WD".into(),
                    format!("{:.2} to {:.2}", o.ewd_baseline, o.ewd_optimized),
                ),
                (
                    "Fit".into(),
                    format!("{} terms, residual {:.4}", o.terms, o.fit_residual),
                ),
            ],
        );
    }
    if !r.mach_table.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new("Wave drag by Mach").weak());
        let wave: Vec<[f64; 2]> = r.mach_table.iter().map(|m| [m.mach, m.cd_wave]).collect();
        let ideal: Vec<[f64; 2]> = r
            .mach_table
            .iter()
            .map(|m| [m.mach, m.cd_wave_ideal])
            .collect();
        theme::plot_scope(ui, |ui| {
            crate::theme::gplot("veh_ss_mach")
                .height(150.0)
                .legend(Legend::default().position(egui_plot::Corner::LeftTop))
                .x_axis_label("Mach")
                .y_axis_label("Wave drag CD")
                .include_y(0.0)
                .allow_scroll(false)
                .label_formatter(|n, pt| format!("{n}\nMach {:.2}\nCD wave {:.4}", pt.x, pt.y))
                .show(ui, |pu| {
                    pu.line(
                        Line::new("Design", PlotPoints::from(wave))
                            .color(p.accent)
                            .width(2.0_f32),
                    );
                    pu.line(
                        Line::new("Sears-Haack ideal", PlotPoints::from(ideal))
                            .color(theme::series_color(1))
                            .style(egui_plot::LineStyle::dashed_dense())
                            .width(1.5_f32),
                    );
                });
        });
        egui::Grid::new("veh_ss_machtab")
            .striped(true)
            .spacing([16.0, 3.0])
            .show(ui, |ui| {
                for h in ["Mach", "Regime", "CD wave", "CD0 total", "CD wave (ideal)"] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for m in &r.mach_table {
                    ui.label(format!("{:.2}", m.mach));
                    ui.label(&m.regime);
                    ui.label(format!("{:.4}", m.cd_wave));
                    ui.label(format!("{:.4}", m.cd0));
                    ui.label(format!("{:.4}", m.cd_wave_ideal));
                    ui.end_row();
                }
            });
    }
    ui.add_space(6.0);
    checks_list(ui, "veh_ss_checks", &r.checks);
    notes(ui, &r.notes);
}

// ---- Materials --------------------------------------------------------------------------

fn materials_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Structural materials", |ui| {
        if c.project.materials.is_none() {
            if absent(
                ui,
                "Compare candidate materials (metals and composites) on structure mass, takeoff-mass growth and cost against the baseline, using the first-pass wing box and fuselage shell.",
                "Load example [materials] values",
                "Example values: the light-aircraft values of examples/materials_light.toml. Most are typical example numbers, not from a real aircraft; replace them with yours.",
            ) {
                *action = Some(Action::AddMaterials(Box::new(starter_materials())));
            }
            return;
        }
        match c.solution.and_then(|s| s.materials.as_ref()) {
            Some(r) => materials_body(ui, c.units, r),
            None => missing_report(ui, c, "Materials", "[materials]"),
        }
        remove_button(ui, Action::RemoveMaterials, action);
    });
}

fn materials_body(ui: &mut egui::Ui, u: UnitSystem, r: &MaterialsReport) {
    let p = theme::pal(ui.ctx());
    ui.label(
        RichText::new(format!(
            "Baseline {}, takeoff mass {}, limit load factor {:.1}, dead-weight growth factor {:.2} ({}).",
            r.baseline,
            text(u, Dim::Mass, r.w0_kg),
            r.n_limit,
            r.growth_factor,
            r.growth_factor_source
        ))
        .small()
        .weak(),
    );
    ui.add_space(6.0);
    let names: Vec<String> = r.rows.iter().map(|m| m.label.clone()).collect();
    let bars: Vec<Bar> = r
        .rows
        .iter()
        .enumerate()
        .map(|(i, m)| {
            Bar::new(i as f64, m.delta_w0_pct)
                .width(0.5)
                .name(&m.label)
                .fill(if m.delta_w0_pct <= 0.0 {
                    p.good
                } else {
                    p.warn
                })
        })
        .collect();
    theme::plot_scope(ui, |ui| {
        let names2 = names.clone();
        crate::theme::gplot("veh_mat_bars")
            .height(160.0)
            .y_axis_label("Takeoff mass change (%)")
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
            .label_formatter(|n, pt| format!("{n}\n{:+.2} %", pt.y))
            .show(ui, |pu| {
                pu.bar_chart(BarChart::new("W0 change", bars));
            });
    });
    ui.add_space(6.0);
    egui::ScrollArea::horizontal().show(ui, |ui| {
        egui::Grid::new("veh_mat_rows")
            .striped(true)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "Material",
                    "Ftu",
                    "Strength / weight",
                    "Wing box",
                    "Fuselage",
                    "Structure",
                    "vs baseline",
                    "Takeoff mass",
                    "Cost index",
                ] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for m in &r.rows {
                    ui.label(&m.label);
                    ui.label(format!("{:.0} MPa", m.ftu_mpa));
                    ui.label(format!("{:.1} km", m.specific_strength_km));
                    ui.label(text(u, Dim::Mass, m.wing_box_kg));
                    ui.label(text(u, Dim::Mass, m.fuselage_kg));
                    ui.label(text(u, Dim::Mass, m.structure_kg));
                    let col = if m.delta_structure_pct <= 0.0 {
                        p.good
                    } else {
                        p.warn
                    };
                    ui.label(RichText::new(format!("{:+.1} %", m.delta_structure_pct)).color(col));
                    ui.label(format!("{:+.2} %", m.delta_w0_pct));
                    ui.label(format!("{:.2}", m.cost_index));
                    ui.end_row();
                }
            });
    });
    notes(ui, &r.notes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starters_parse_and_actions_round_trip() {
        let mut p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        apply(&mut p, Action::AddLandingGear(Box::new(starter_gear())));
        apply(
            &mut p,
            Action::AddSupersonic(Box::new(starter_supersonic())),
        );
        apply(&mut p, Action::AddMaterials(Box::new(starter_materials())));
        assert!(p.landing_gear.is_some() && p.supersonic.is_some() && p.materials.is_some());
        apply(&mut p, Action::RemoveLandingGear);
        apply(&mut p, Action::RemoveSupersonic);
        apply(&mut p, Action::RemoveMaterials);
        assert!(p.landing_gear.is_none() && p.supersonic.is_none() && p.materials.is_none());
    }

    #[test]
    fn landing_gear_starter_gets_a_cg_range_without_balance() {
        let mut p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        assert!(p.balance.is_none());
        let status = apply(&mut p, Action::AddLandingGear(Box::new(starter_gear())));
        let g = p.landing_gear.as_ref().unwrap();
        let (f, a) = (g.cg_forward_station.unwrap().0, g.cg_aft_station.unwrap().0);
        assert!(f < a && a < g.main_station.unwrap().0);
        assert!(status.contains("PLACEHOLDER"));
    }
}
