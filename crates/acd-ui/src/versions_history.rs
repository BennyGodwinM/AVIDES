//! The History view of the Versions tab: tracked measures across baselines, against their targets
//! (P-VER-03).

use crate::theme;
use acd_core::units::UnitSystem;
use acd_versions::baseline::{margin, Measure};
use acd_versions::store::Snapshot;
use eframe::egui::{self, vec2, RichText};
use egui_plot::{Line, LineStyle, PlotPoints, Points};

/// (value, target), SI.
type Cell = (Option<f64>, Option<f64>);

/// One baseline's values, parsed once when the store is read.
pub(crate) struct Row {
    name: String,
    gate: String,
    /// One per [`Measure::ALL`].
    cells: [Cell; 4],
}

pub(crate) fn rows(snaps: &[Snapshot]) -> Vec<Row> {
    snaps
        .iter()
        .filter_map(|s| {
            let b = s.baseline.as_ref()?;
            let r = s.recorded();
            Some(Row {
                name: s.name.clone(),
                gate: b.gate.clone(),
                cells: Measure::ALL.map(|m| (r.as_ref().and_then(|r| m.value(r)), m.target(s))),
            })
        })
        .collect()
}

pub(crate) fn show(ui: &mut egui::Ui, rows: &[Row], units: UnitSystem, p: &theme::Pal) {
    if rows.is_empty() {
        ui.label(
            RichText::new(
                "No baselines yet. Pick a gate on the left and press Save baseline to start the history.",
            )
            .weak(),
        );
        return;
    }
    for (i, m) in Measure::ALL.into_iter().enumerate() {
        if rows.iter().all(|r| r.cells[i].0.is_none()) {
            continue;
        }
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width() - 26.0);
            theme::card_title(ui, m.label());
            plot(ui, rows, i, m, units, p);
            egui::Grid::new(("tpm", i))
                .num_columns(4)
                .spacing(vec2(18.0, 4.0))
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Baseline", "Value", "Target", "Margin"] {
                        ui.label(RichText::new(h).small().color(p.dim));
                    }
                    ui.end_row();
                    for r in rows {
                        let (v, t) = r.cells[i];
                        ui.label(format!("{} ({})", r.name, r.gate));
                        ui.label(v.map_or("-".into(), |v| m.show(v, units)));
                        ui.label(t.map_or("none set".into(), |t| m.show(t, units)));
                        match v.zip(t).and_then(|(v, t)| margin(m, v, t)) {
                            Some(x) => ui.label(
                                RichText::new(format!(
                                    "{:+.1}% {}",
                                    x * 100.0,
                                    if x >= 0.0 { "met" } else { "not met" }
                                ))
                                .color(if x >= 0.0 {
                                    p.good
                                } else {
                                    p.bad
                                }),
                            ),
                            None => ui.label("-"),
                        };
                        ui.end_row();
                    }
                });
        });
        ui.add_space(6.0);
    }
    ui.label(
        RichText::new("Set targets in the project file under [targets] (see the guide).")
            .small()
            .weak(),
    );
}

/// Plot scale: the value in the unit the table shows.
fn shown(m: Measure, v: f64, units: UnitSystem) -> f64 {
    m.show(v, units)
        .split(' ')
        .next()
        .and_then(|x| x.parse().ok())
        .unwrap_or(v)
}

fn plot(ui: &mut egui::Ui, rows: &[Row], i: usize, m: Measure, units: UnitSystem, p: &theme::Pal) {
    let series = |pick: fn(&Cell) -> Option<f64>| -> Vec<[f64; 2]> {
        rows.iter()
            .enumerate()
            .filter_map(|(x, r)| pick(&r.cells[i]).map(|v| [x as f64, shown(m, v, units)]))
            .collect()
    };
    let values = series(|c| c.0);
    let targets = series(|c| c.1);
    let names: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    egui_plot::Plot::new(("tpm_plot", i))
        .height(130.0)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .show_grid([false, true])
        .include_x(-0.5)
        .include_x(rows.len() as f64 - 0.5)
        .x_axis_formatter(move |mark, _| {
            let k = mark.value.round();
            if (mark.value - k).abs() > 1e-6 || k < 0.0 {
                return String::new();
            }
            names.get(k as usize).cloned().unwrap_or_default()
        })
        .show(ui, |plot| {
            plot.line(
                Line::new(m.label(), PlotPoints::from(values.clone()))
                    .color(p.accent)
                    .width(2.0_f32),
            );
            plot.points(
                Points::new(m.label(), PlotPoints::from(values))
                    .color(p.accent)
                    .radius(4.0_f32),
            );
            if !targets.is_empty() {
                plot.line(
                    Line::new("Target", PlotPoints::from(targets.clone()))
                        .color(p.warn)
                        .style(LineStyle::dashed_loose()),
                );
                plot.points(
                    Points::new("Target", PlotPoints::from(targets))
                        .color(p.warn)
                        .radius(2.5_f32),
                );
            }
        });
}
