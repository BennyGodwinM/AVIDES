//! Aerodynamic drag buildup card of the Vehicle studies tab: the project's `[aero_buildup]` table
//! (Raymer ch. 12: skin friction, form factor, interference, leakage) shown as a per-component
//! parasite-drag breakdown and the resulting drag polar. When the table is present it replaces
//! the entered `cd0` and `k1`, so the card says so.
//!
//! The numbers are computed here from the project with the same code the solver uses
//! ([`acd_core::aero_buildup`]); nothing is stored.

use crate::study_ui::{absent, remove_button, table};
use crate::tab_vehicle::Action;
use crate::{theme, Ctx};
use acd_core::aero_buildup::AeroBuildupSpec;
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, RichText};
use egui_plot::{Bar, BarChart, Legend, Line, PlotPoints};

/// Starter `[aero_buildup]`: `examples/aero_buildup_fighter.toml`.
pub fn starter() -> AeroBuildupSpec {
    Project::from_toml(include_str!("../../../examples/aero_buildup_fighter.toml"))
        .expect("bundled example is valid")
        .aero_buildup
        .expect("example has [aero_buildup]")
}

fn text(u: UnitSystem, dim: Dim, si: f64) -> String {
    let (v, un) = u.show(dim, si);
    format!("{v:.1} {un}")
}

pub fn card(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    theme::card(ui, "Drag buildup", |ui| {
        let Some(spec) = c.project.aero_buildup.as_ref() else {
            if absent(
                ui,
                "Component drag buildup (Raymer ch. 12): skin friction, form factor and interference for each wetted component, plus leakage and miscellaneous drag, giving CD0 and the induced-drag factor K1. When present it replaces the entered cd0 and k1.",
                "Load example [aero_buildup] values",
                "Example values: the fighter values of examples/aero_buildup_fighter.toml. Most are typical example numbers, not from a real aircraft; replace them with yours, and adding it changes the sizing.",
            ) {
                *action = Some(Action::AddAeroBuildup(Box::new(starter())));
            }
            return;
        };
        body(ui, c, spec);
        remove_button(ui, Action::RemoveAeroBuildup, action);
    });
}

fn body(ui: &mut egui::Ui, c: &Ctx, spec: &AeroBuildupSpec) {
    let p = theme::pal(ui.ctx());
    let u = c.units;
    let pd = spec.buildup.parasite(1.0, spec.mach, spec.altitude_m, 0.0);
    let polar = spec.polar();
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "Evaluated at Mach {:.2}, {} altitude, aspect ratio {:.2}, leading-edge sweep {:.0} deg. Wetted areas are ratios to the wing area. It replaces the entered cd0 ({:.4}) and k1 ({:.4}) in the sizing; a CFD polar, if present, overrides it.",
                spec.mach,
                text(u, Dim::Length, spec.altitude_m),
                spec.aspect_ratio,
                spec.le_sweep_deg,
                c.project.aero.cd0,
                c.project.aero.k1,
            ))
            .small()
            .weak(),
        )
        .wrap(),
    );
    ui.add_space(6.0);

    // Contribution bars: components, misc, leakage.
    let mut names: Vec<String> = pd.components.iter().map(|k| k.name.clone()).collect();
    let mut vals: Vec<f64> = pd.components.iter().map(|k| k.cd0).collect();
    names.push("misc".into());
    vals.push(pd.misc);
    names.push("leakage".into());
    vals.push(pd.leakage);
    let bars: Vec<Bar> = vals
        .iter()
        .enumerate()
        .map(|(i, v)| {
            Bar::new(i as f64, *v * 1e4)
                .width(0.5)
                .name(&names[i])
                .fill(theme::series_color(i))
        })
        .collect();
    theme::plot_scope(ui, |ui| {
        let n2 = names.clone();
        crate::theme::gplot("veh_aero_bars")
            .height(150.0)
            .y_axis_label("CD0 contribution (counts)")
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_drag(false)
            .x_axis_formatter(move |m, _| {
                let i = m.value.round();
                if (m.value - i).abs() < 0.01 && i >= 0.0 {
                    n2.get(i as usize).cloned().unwrap_or_default()
                } else {
                    String::new()
                }
            })
            .label_formatter(|n, pt| format!("{n}\n{:.1} counts", pt.y))
            .show(ui, |pu| {
                pu.bar_chart(BarChart::new("CD0", bars));
            });
    });
    ui.add_space(6.0);

    egui::ScrollArea::horizontal().show(ui, |ui| {
        egui::Grid::new("veh_aero_rows")
            .striped(true)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "Component",
                    "Length",
                    "Reynolds",
                    "Cf",
                    "Form factor",
                    "CD0",
                    "Share",
                ] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for (k, src) in pd.components.iter().zip(&spec.buildup.components) {
                    ui.label(&k.name);
                    ui.label(text(u, Dim::Length, src.length));
                    ui.label(format!("{:.2e}", k.reynolds));
                    ui.label(format!("{:.5}", k.cf));
                    ui.label(format!("{:.3}", k.form_factor));
                    ui.label(format!("{:.5}", k.cd0));
                    ui.label(format!("{:.0} %", 100.0 * k.cd0 / pd.cd0));
                    ui.end_row();
                }
            });
    });
    ui.add_space(6.0);
    table(
        ui,
        "veh_aero_totals",
        &[
            ("Miscellaneous".into(), format!("{:.5}", pd.misc)),
            (
                "Leakage and protuberances".into(),
                format!("{:.5}", pd.leakage),
            ),
            ("CD0 (parasite)".into(), format!("{:.5}", polar.cd0)),
            (
                "K1 (induced drag)".into(),
                format!(
                    "{:.4}  (Oswald e {:.3})",
                    polar.k1,
                    1.0 / (std::f64::consts::PI * spec.aspect_ratio * polar.k1)
                ),
            ),
        ],
    );
    ui.add_space(6.0);

    // Polar CD(CL) against the entered one.
    let cl_hi = c.project.aero.cl_max_clean.clamp(0.6, 2.0);
    let curve = |cd0: f64, k1: f64| -> PlotPoints<'static> {
        (0..=40)
            .map(|i| {
                let cl = cl_hi * f64::from(i) / 40.0;
                [cd0 + k1 * cl * cl, cl]
            })
            .collect()
    };
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("veh_aero_polar")
            .height(180.0)
            .x_axis_label("CD")
            .y_axis_label("CL")
            .legend(Legend::default().position(egui_plot::Corner::RightBottom))
            .allow_scroll(false)
            .allow_zoom(false)
            .allow_drag(false)
            .show(ui, |pu| {
                pu.line(
                    Line::new("Buildup", curve(polar.cd0, polar.k1))
                        .color(p.accent)
                        .width(2.0_f32),
                );
                pu.line(
                    Line::new(
                        "Entered cd0, k1",
                        curve(c.project.aero.cd0, c.project.aero.k1),
                    )
                    .color(p.dim)
                    .style(egui_plot::LineStyle::dashed_loose()),
                );
            });
    });
    ui.label(
        RichText::new(
            "Wave drag is not in this polar; it is added where a Mach-dependent study asks for it.",
        )
        .small()
        .weak(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_parses_and_has_components() {
        let s = starter();
        assert!(s.buildup.components.len() >= 3);
        let pd = s.buildup.parasite(1.0, s.mach, s.altitude_m, 0.0);
        assert!(pd.cd0 > 0.005 && pd.cd0 < 0.05, "cd0 {}", pd.cd0);
    }
}
