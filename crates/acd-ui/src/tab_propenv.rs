//! Propulsion and environment tab: the report-only `[installation]` study (inlet recovery, ram,
//! bleed, power extraction and nozzle losses, rubber-engine scaling and inlet sizing, as in
//! `acd install`) and the environmental screening (`acd environment`: mission fuel and CO2,
//! LTO-cycle NOx, jet noise).
//!
//! Both are closed form and cheap, so they are evaluated from the sized design on every frame the
//! tab is open; nothing is cached and no worker thread is needed. The empty state of installation
//! offers a starter table (the transport example); the environmental card works with its
//! defaults and `[environment]` can be added or removed.

use crate::study_ui::{absent, remove_button, table};
use crate::{theme, Ctx};
use acd_core::environment::{evaluate, DesignFacts, EnvironmentInputs, EnvironmentReport};
use acd_core::propulsion_install::{analyze, Installation, Report};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, RichText};

/// What the tab asks the app to change in the project.
#[derive(Clone, Debug)]
pub enum Action {
    AddInstallation(Box<Installation>),
    RemoveInstallation,
    AddEnvironment,
    RemoveEnvironment,
}

/// Starter `[installation]`: `examples/engine_catalog_transport.toml`.
pub fn starter_installation() -> Installation {
    Project::from_toml(include_str!(
        "../../../examples/engine_catalog_transport.toml"
    ))
    .expect("bundled example is valid")
    .installation
    .expect("example has [installation]")
}

/// Apply an [`Action`] to the project; returns the status line.
pub fn apply(project: &mut Project, action: Action) -> String {
    const KEEP: &str = "save the project to keep it";
    match action {
        Action::AddInstallation(i) => {
            project.installation = Some(*i);
            format!("Added a starter [installation] table ({KEEP}).")
        }
        Action::RemoveInstallation => {
            project.installation = None;
            format!("Removed the [installation] table ({KEEP}).")
        }
        Action::AddEnvironment => {
            project.environment = Some(EnvironmentInputs::default());
            format!("Added an [environment] table with defaults ({KEEP}).")
        }
        Action::RemoveEnvironment => {
            project.environment = None;
            format!("Removed the [environment] table ({KEEP}).")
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
            "Propulsion installation losses and environmental screening of the sized design. Report only; neither changes the sizing. Installation covers jet engines.",
            "propenv.overview",
        );
        ui.add_space(4.0);
        installation_card(ui, c, &mut action);
        ui.add_space(8.0);
        environment_card(ui, c, &mut action);
    });
    action
}

// ---- Installation -----------------------------------------------------------------------

fn installation_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Installed propulsion", |ui| {
        if c.project.installation.is_none() {
            if c.project.propulsion.is_propeller() {
                ui.label(
                    RichText::new("The installation study covers jet engines; this project is propeller-driven, so there is no inlet or nozzle model to show.")
                        .weak(),
                );
                return;
            }
            if absent(
                ui,
                "Inlet pressure recovery, ram, bleed, power-extraction and nozzle losses, installed thrust against uninstalled thrust at each flight condition, rubber-engine scaling and inlet sizing (Raymer ch. 10, Mattingly).",
                "Load example [installation] values",
                "Example values: the two-engine table of examples/engine_catalog_transport.toml; everything else uses defaults.",
            ) {
                *action = Some(Action::AddInstallation(Box::new(starter_installation())));
            }
            return;
        }
        let Some(sol) = c.solution else {
            ui.label(RichText::new("Wait for the solve to finish.").weak());
            return;
        };
        match analyze(c.project, sol) {
            Ok(r) => installation_body(ui, c.units, &r),
            Err(e) => {
                ui.add(egui::Label::new(RichText::new(e).color(theme::pal(ui.ctx()).bad)).wrap());
            }
        }
        remove_button(ui, Action::RemoveInstallation, action);
    });
}

fn installation_body(ui: &mut egui::Ui, u: UnitSystem, r: &Report) {
    ui.label(
        RichText::new(format!(
            "{} engine(s), {} sea-level static thrust each (uninstalled).",
            r.engines,
            text(u, Dim::Force, r.thrust_per_engine_n)
        ))
        .small()
        .weak(),
    );
    ui.add_space(4.0);
    egui::ScrollArea::horizontal().show(ui, |ui| {
        egui::Grid::new("pe_conditions")
            .striped(true)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "Condition",
                    "Altitude",
                    "Mach",
                    "Recovery",
                    "Ram",
                    "Bleed",
                    "Power extraction",
                    "Nozzle",
                    "Installed / uninstalled",
                    "Net force",
                    "SFC ratio",
                ] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for k in &r.conditions {
                    ui.label(&k.name);
                    ui.label(text(u, Dim::Length, k.altitude_m));
                    ui.label(format!("{:.2}", k.mach));
                    ui.label(format!("{:.3}", k.recovery));
                    ui.label(format!("{:.1} %", k.ram_loss_pct));
                    ui.label(format!("{:.1} %", k.bleed_loss_pct));
                    ui.label(format!("{:.1} %", k.power_extraction_loss_pct));
                    ui.label(format!("{:.1} %", k.nozzle_loss_pct));
                    ui.label(format!("{:.3}", k.installed_fraction));
                    ui.label(text(u, Dim::Force, k.net_propulsive_force_n));
                    ui.label(format!("{:.3}", k.sfc_ratio));
                    ui.end_row();
                }
            });
    });
    if let Some(e) = &r.rubber {
        ui.add_space(8.0);
        ui.label(RichText::new("Rubber engine").weak());
        table(
            ui,
            "pe_rubber",
            &[
                (
                    "Scaled engine".into(),
                    format!("{} x {:.2}", e.name, e.scale_factor),
                ),
                (
                    "Thrust and mass".into(),
                    format!(
                        "{:.1} kN, {} (T/W {:.1})",
                        e.thrust_kn,
                        text(u, Dim::Mass, e.mass_kg),
                        e.thrust_to_weight
                    ),
                ),
                (
                    "Size".into(),
                    format!(
                        "length {}, diameter {}",
                        text(u, Dim::Length, e.length_m),
                        text(u, Dim::Length, e.diameter_m)
                    ),
                ),
                (
                    "SFC and flow".into(),
                    format!(
                        "{:.1} mg/(N s), {:.1} kg/s",
                        e.sfc_mg_per_ns, e.mass_flow_kg_s
                    ),
                ),
            ],
        );
    }
    if let Some(i) = &r.inlet {
        ui.add_space(8.0);
        ui.label(RichText::new("Inlet and nozzle sizing").weak());
        table(
            ui,
            "pe_inlet",
            &[
                (
                    "Design point".into(),
                    format!(
                        "Mach {:.2} at {}",
                        i.design_mach,
                        text(u, Dim::Length, i.design_altitude_m)
                    ),
                ),
                (
                    "Mass flow".into(),
                    format!(
                        "engine {:.1} kg/s, total {:.1} kg/s",
                        i.engine_mass_flow_kg_s, i.total_mass_flow_kg_s
                    ),
                ),
                (
                    "Inlet".into(),
                    format!(
                        "capture area {}, diameter {}, face area {}",
                        text(u, Dim::Area, i.capture_area_m2),
                        text(u, Dim::Length, i.capture_diameter_m),
                        text(u, Dim::Area, i.face_area_m2)
                    ),
                ),
                (
                    "Nozzle".into(),
                    format!(
                        "exit area {}, diameter {}, area ratio {:.2}",
                        text(u, Dim::Area, i.nozzle_exit_area_m2),
                        text(u, Dim::Length, i.nozzle_exit_diameter_m),
                        i.nozzle_area_ratio
                    ),
                ),
            ],
        );
    }
    for n in &r.notes {
        ui.add(egui::Label::new(RichText::new(n).small().weak()).wrap());
    }
}

// ---- Environment ------------------------------------------------------------------------

fn environment_card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Environmental screening", |ui| {
        let Some(d) = c.solution.and_then(|s| s.design.as_ref()) else {
            ui.label(
                RichText::new("No feasible design point, so no environmental estimate yet.").weak(),
            );
            return;
        };
        let given = c.project.environment.is_some();
        let inp = c.project.environment.clone().unwrap_or_default();
        let facts = DesignFacts {
            mission: &c.project.mission,
            w0_kg: d.sized.w0,
            payload_kg: d.sized.payload,
            end_fraction: d.sized.mission.end_fraction,
            installed: d.installed,
            propulsion: &c.project.propulsion,
        };
        if !given {
            ui.label(
                RichText::new("Showing the defaults (jet fuel, ICAO reference LTO cycle). Add an [environment] table to record them in the project; edit its values in the Editor tab under Emissions and noise.")
                    .small()
                    .weak(),
            );
            ui.add_space(4.0);
            if crate::controls::button(
                ui,
                "Add [environment] with defaults",
                crate::controls::Kind::Primary,
            )
            .clicked()
            {
                *action = Some(Action::AddEnvironment);
            }
            ui.add_space(6.0);
        }
        match evaluate(&inp, &facts) {
            Ok(r) => environment_body(ui, c.units, &r),
            Err(e) => {
                ui.add(egui::Label::new(RichText::new(e).color(theme::pal(ui.ctx()).bad)).wrap());
            }
        }
        if given {
            remove_button(ui, Action::RemoveEnvironment, action);
        }
    });
}

fn environment_body(ui: &mut egui::Ui, u: UnitSystem, r: &EnvironmentReport) {
    let e = &r.emissions;
    let mut rows = vec![
        (
            "Mission fuel".to_string(),
            format!(
                "{} burned over {} ({:.3} kg/km)",
                text(u, Dim::Mass, e.fuel_burned_kg),
                text(u, Dim::Range, e.range_m),
                e.fuel_kg_per_km
            ),
        ),
        (
            "CO2".to_string(),
            format!("{} for the mission", text(u, Dim::Mass, e.co2_kg)),
        ),
    ];
    if let (Some(f), Some(c)) = (e.fuel_kg_per_tonne_km, e.co2_kg_per_tonne_km) {
        rows.push((
            "Per payload".to_string(),
            format!("{f:.3} kg fuel and {c:.3} kg CO2 per tonne-km"),
        ));
    }
    table(ui, "pe_env_rows", &rows);
    if !r.lto.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("Landing and takeoff cycle").weak());
        egui::Grid::new("pe_lto")
            .striped(true)
            .spacing([16.0, 3.0])
            .show(ui, |ui| {
                for h in ["Mode", "Time", "Fuel flow", "Fuel", "NOx index", "NOx"] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for m in &r.lto {
                    ui.label(&m.mode);
                    ui.label(format!("{:.1} min", m.minutes));
                    ui.label(format!("{:.3} kg/s", m.fuel_flow_kg_s));
                    ui.label(text(u, Dim::Mass, m.fuel_kg));
                    ui.label(format!("{:.1} g/kg", m.ei_nox_g_per_kg));
                    ui.label(format!("{:.3} kg", m.nox_kg));
                    ui.end_row();
                }
            });
        ui.label(
            RichText::new(format!("LTO NOx total {:.2} kg", r.lto_nox_kg))
                .small()
                .weak(),
        );
    }
    if let Some(n) = &r.jet_noise {
        ui.add_space(8.0);
        ui.label(RichText::new("Jet noise (indicative)").weak());
        table(
            ui,
            "pe_noise",
            &[
                (
                    "Jet".into(),
                    format!(
                        "exit Mach {:.2}, power {:.0} kW",
                        n.exit_mach,
                        n.power_w / 1000.0
                    ),
                ),
                (
                    "Level".into(),
                    format!(
                        "{:.0} dB power level, peak {:.0} Hz, {:.0} dB SPL, {:.0} dBA",
                        n.power_level_db, n.peak_freq_hz, n.spl_db, n.dba
                    ),
                ),
            ],
        );
    }
    for n in &r.notes {
        ui.add(egui::Label::new(RichText::new(n).small().weak()).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_installation_analyzes_and_actions_round_trip() {
        let mut p = Project::from_toml(include_str!(
            "../../../examples/engine_catalog_transport.toml"
        ))
        .unwrap();
        let sol = acd_core::solve(&p);
        assert!(analyze(&p, &sol).is_ok());
        apply(&mut p, Action::RemoveInstallation);
        assert!(p.installation.is_none());
        apply(
            &mut p,
            Action::AddInstallation(Box::new(starter_installation())),
        );
        apply(&mut p, Action::AddEnvironment);
        assert!(p.installation.is_some() && p.environment.is_some());
        apply(&mut p, Action::RemoveEnvironment);
        assert!(p.environment.is_none());
    }
}
