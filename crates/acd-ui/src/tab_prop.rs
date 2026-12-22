//! Propeller tab: edit a prop.toml, design with Adkins-Liebeck, analyse operating points,
//! see blade planform and twist, efficiency maps, noise directivity and spectra, and the
//! FAR 36 / ICAO check. The analysis runs on a background thread.

use crate::{theme, Ctx};
use acd_core::propulsion::Propulsion;
use acd_prop::analysis::{analyze, Analysis};
use acd_prop::config::PropFile;
use acd_prop::sweep::SweepRow;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Legend, Line, PlotPoints, Points};
use std::sync::mpsc;
use web_time::Instant;

pub const EXAMPLE: &str = include_str!("../../../examples/propeller/light_single.toml");

pub struct State {
    text: String,
    result: Option<Result<Box<Analysis>, String>>,
    running: bool,
    started: Option<Instant>,
    tx: mpsc::Sender<Result<Box<Analysis>, String>>,
    rx: mpsc::Receiver<Result<Box<Analysis>, String>>,
    first: bool,
    sweep: Option<Result<Vec<SweepRow>, String>>,
    sweep_running: bool,
    stx: mpsc::Sender<Result<Vec<SweepRow>, String>>,
    srx: mpsc::Receiver<Result<Vec<SweepRow>, String>>,
    pending_eta: Option<(f64, Vec<[f64; 2]>)>,
    status: String,
    airfoil_requested: bool,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let (stx, srx) = mpsc::channel();
        State {
            sweep: None,
            sweep_running: false,
            stx,
            srx,
            text: EXAMPLE.to_string(),
            result: None,
            running: false,
            started: None,
            tx,
            rx,
            first: true,
            pending_eta: None,
            status: String::new(),
            airfoil_requested: false,
        }
    }
}

impl State {
    /// True once after the user pressed "Airfoil design…" (the app opens that window).
    pub fn take_airfoil_request(&mut self) -> bool {
        std::mem::take(&mut self.airfoil_requested)
    }

    /// Efficiency the user asked to put into the project, once.
    pub fn take_eta(&mut self) -> Option<(f64, Vec<[f64; 2]>)> {
        self.pending_eta.take()
    }
}

fn run(state: &mut State, ctx: &egui::Context) {
    let text = state.text.clone();
    let tx = state.tx.clone();
    let c = ctx.clone();
    state.running = true;
    state.started = Some(Instant::now());
    crate::plat::spawn("job", move || {
        let r = (|| {
            let f = PropFile::from_toml(&text).map_err(|e| e.to_string())?;
            let polar = f
                .polar(|p| std::fs::read_to_string(p))
                .map_err(|e| e.to_string())?;
            analyze(&f, polar).map(Box::new).map_err(|e| e.to_string())
        })();
        let _ = tx.send(r);
        c.request_repaint();
    });
}

/// Two equal-width halves (egui `columns` lets wide cards overflow).
fn two(ui: &mut egui::Ui, left: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) {
    let w = ((ui.available_width() - 36.0) / 2.0).floor();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(w);
                left(ui)
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(w);
                right(ui)
            },
        );
    });
}

fn run_sweep(state: &mut State, ctx: &egui::Context) {
    let text = state.text.clone();
    let tx = state.stx.clone();
    let c = ctx.clone();
    state.sweep_running = true;
    crate::plat::spawn("job", move || {
        let r = (|| {
            let f = PropFile::from_toml(&text).map_err(|e| e.to_string())?;
            let polar = f
                .polar(|p| std::fs::read_to_string(p))
                .map_err(|e| e.to_string())?;
            acd_prop::sweep::sweep(&f, polar).map_err(|e| e.to_string())
        })();
        let _ = tx.send(r);
        c.request_repaint();
    });
}

fn card(ui: &mut egui::Ui, title: &str, f: impl FnOnce(&mut egui::Ui)) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, title);
        f(ui);
    });
}

fn stat(ui: &mut egui::Ui, label: &str, value: String) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).small().weak());
        ui.label(RichText::new(value).strong().size(17.0));
    });
    ui.add_space(14.0);
}

pub fn show(state: &mut State, ui: &mut egui::Ui, c: &Ctx) {
    while let Ok(r) = state.rx.try_recv() {
        state.result = Some(r);
        state.running = false;
    }
    while let Ok(r) = state.srx.try_recv() {
        state.sweep = Some(r);
        state.sweep_running = false;
    }
    if state.first {
        state.first = false;
        run(state, c.egui);
        if std::env::var_os("ACD_UI_PROP_SWEEP").is_some() {
            run_sweep(state, c.egui);
        }
    }
    let p = theme::pal(c.egui);
    ui.label(RichText::new("Example propeller (a 2-blade light-single design with typical values, not a real product): edit the text below or load your own.").small().weak());
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(!state.running, egui::Button::new("Design and analyse")).clicked() {
            run(state, c.egui);
        }
        if ui.add_enabled(!state.sweep_running, egui::Button::new("Sweep diameter, rpm, blades")).on_hover_text("Designs one propeller per [sweep] combination and plots efficiency against flyover noise").clicked() {
            run_sweep(state, c.egui);
        }
        if state.sweep_running {
            ui.spinner();
            c.egui.request_repaint();
        }
        if ui.button("Reset to example").clicked() {
            state.text = EXAMPLE.to_string();
        }
        if ui
            .button("Airfoil design…")
            .on_hover_text("Design a section to lift, thickness and pitching-moment constraints (screening model), then export its coordinates")
            .clicked()
        {
            state.airfoil_requested = true;
        }
        if state.running {
            ui.spinner();
            c.egui.request_repaint();
        }
        ui.label(RichText::new("Adkins-Liebeck design, blade-element-momentum analysis, tonal (Gutin/Lowson) and BPM broadband noise").small().weak());
    });
    ui.add_space(6.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        let State {
            text,
            result,
            pending_eta,
            status,
            ..
        } = state;
        two(
            ui,
            |ui| {
                card(ui, "Propeller file (TOML)", |ui| {
                    let w = ui.available_width();
                    ui.add(
                        egui::TextEdit::multiline(text)
                            .code_editor()
                            .desired_rows(26)
                            .desired_width(w),
                    );
                });
            },
            |ui| match result {
                None => {
                    ui.label("Press Design and analyse.");
                }
                Some(Err(e)) => {
                    ui.colored_label(p.bad, e.as_str());
                }
                Some(Ok(a)) => summary(ui, a, c, pending_eta, status),
            },
        );
        if let Some(Ok(a)) = &state.result {
            ui.add_space(8.0);
            plots(ui, a, c);
        }
        match &state.sweep {
            Some(Ok(rows)) => {
                ui.add_space(6.0);
                sweep_plot(ui, rows);
            }
            Some(Err(e)) => {
                ui.colored_label(p.bad, e.as_str());
            }
            None => {}
        }
    });
}

fn summary(
    ui: &mut egui::Ui,
    a: &Analysis,
    c: &Ctx,
    pending: &mut Option<(f64, Vec<[f64; 2]>)>,
    status: &mut String,
) {
    let bl = &a.design.propeller.blade;
    let d = &a.points[0].perf;
    card(ui, "How far to trust this", |ui| {
        let warn = theme::pal(ui.ctx()).warn;
        for w in &a.warnings {
            ui.colored_label(warn, w);
        }
        egui::CollapsingHeader::new("What was run")
            .id_salt("prop_run_record")
            .show(ui, |ui| {
                let lines = a.record.lines();
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(lines.join("\n"));
                }
                for l in &lines {
                    ui.label(RichText::new(l).monospace().size(12.0));
                }
            });
    });
    ui.add_space(6.0);
    card(ui, "Design", |ui| {
        ui.horizontal_wrapped(|ui| {
            stat(ui, "Efficiency", format!("{:.1} %", 100.0 * d.eta));
            stat(ui, "Thrust", format!("{:.0} N", d.thrust));
            stat(ui, "Power", format!("{:.1} kW", d.power / 1e3));
            stat(ui, "Diameter", format!("{:.2} m", bl.diameter()));
            stat(
                ui,
                "Solidity / AF",
                format!("{:.3} / {:.0}", bl.solidity(), bl.activity_factor()),
            );
            stat(ui, "Beta 0.75R", format!("{:.1} deg", bl.beta_75_deg()));
        });
        let can = matches!(c.project.propulsion, Propulsion::Propeller { .. });
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(can, egui::Button::new(format!("Use eta = {:.3} in the sizing", d.eta))).on_hover_text("Replaces the constant propeller efficiency of the open project with this design-point value").clicked() {
                *pending = Some((d.eta, Vec::new()));
                *status = format!("Project propeller efficiency set to {:.3}", d.eta);
            }
            let curve: Vec<[f64; 2]> = {
                let mut v: Vec<[f64; 2]> = a.points.iter().filter(|p| p.speed > 0.0 && p.perf.eta > 0.0).map(|p| [p.speed, (p.perf.eta * 1000.0).round() / 1000.0]).collect();
                v.sort_by(|x, y| x[0].partial_cmp(&y[0]).unwrap());
                v.dedup_by(|x, y| x[0] == y[0]);
                v
            };
            if ui
                .add_enabled(can && curve.len() >= 2, egui::Button::new(format!("Use eta curve ({} points)", curve.len())))
                .on_hover_text("Sets the efficiency-versus-airspeed table of the open project from the operating points, so take-off and climb are sized with their own efficiency")
                .clicked()
            {
                *status = format!("Project eta_curve set from {} operating points", curve.len());
                *pending = Some((d.eta, curve));
            }
            for (label, curve, tip) in [
                ("Fixed-pitch curve", &a.eta_fixed, "Efficiency versus airspeed of this blade at the design rpm and altitude, pitch fixed"),
                ("Constant-speed curve", &a.eta_constant_speed, "Efficiency versus airspeed when the pitch is varied to absorb the design power at every speed (variable-pitch or constant-speed propeller)"),
            ] {
                if ui
                    .add_enabled(can && curve.len() >= 2, egui::Button::new(format!("Use {label}")))
                    .on_hover_text(tip)
                    .clicked()
                {
                    *status = format!("Project eta_curve set to the {} ({} points)", label.to_lowercase(), curve.len());
                    *pending = Some((d.eta, curve.clone()));
                }
            }
            if !can {
                ui.label(RichText::new("(open project is not a propeller aircraft)").small().weak());
            }
            if !status.is_empty() {
                ui.label(RichText::new(status.as_str()).small().weak());
            }
        });
    });
    ui.add_space(6.0);
    card(ui, "Operating points", |ui| {
        egui::Grid::new("prop_points").striped(true).show(ui, |ui| {
            for h in [
                "point", "V m/s", "rpm", "T N", "P kW", "J", "CT", "CP", "eta", "pitch",
            ] {
                ui.label(RichText::new(h).small().weak());
            }
            ui.end_row();
            for p in &a.points {
                let q = &p.perf;
                ui.label(&p.name);
                ui.label(format!("{:.1}", p.speed));
                ui.label(format!("{:.0}", p.rpm));
                ui.label(format!("{:.0}", q.thrust));
                ui.label(format!("{:.1}", q.power / 1e3));
                ui.label(format!("{:.3}", q.j));
                ui.label(format!("{:.4}", q.ct));
                ui.label(format!("{:.4}", q.cp));
                ui.label(format!("{:.3}", q.eta));
                ui.label(format!("{:+.1}", p.pitch_offset_deg));
                ui.end_row();
            }
        });
    });
    ui.add_space(6.0);
    let n = &a.noise;
    card(ui, "Noise and certification", |ui| {
        ui.horizontal_wrapped(|ui| {
            stat(
                ui,
                &format!("Tonal at {:.0} m, 90 deg", n.distance_m),
                format!(
                    "{:.1} dB / {:.1} dB(A)",
                    n.tonal_90.oaspl, n.tonal_90.oaspl_a
                ),
            );
            stat(
                ui,
                "Blade-passing frequency",
                format!("{:.0} Hz", n.tonal_90.bpf_hz),
            );
            if let Some(l) = n.flyover_la_max {
                stat(ui, "Flyover LAmax", format!("{l:.1} dB(A)"));
            }
            if let Some(s) = n.flyover_sel {
                stat(ui, "SEL", format!("{s:.1} dB"));
            }
        });
        for cp in &n.compliance {
            let col = if cp.pass {
                ui.visuals().text_color()
            } else {
                theme::pal(ui.ctx()).bad
            };
            ui.colored_label(
                col,
                format!(
                    "{}: limit {:.1} dB(A), margin {:+.1} dB, {}",
                    cp.rule,
                    cp.limit,
                    cp.margin,
                    if cp.pass { "pass" } else { "FAIL" }
                ),
            );
        }
        if n.compliance.is_empty() {
            ui.label(
                RichText::new(
                    "Set [noise] mtow_kg to check FAR 36 App. G and ICAO Annex 16 Ch. 10 limits.",
                )
                .small()
                .weak(),
            );
        }
    });
}

fn plot_card(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    xl: &str,
    yl: &str,
    h: f32,
    f: impl FnOnce(&mut egui_plot::PlotUi),
) {
    card(ui, title, |ui| {
        theme::plot_scope(ui, |ui| {
            crate::theme::gplot(id)
                .height(h)
                .x_axis_label(xl)
                .y_axis_label(yl)
                .legend(Legend::default())
                .show(ui, f);
        });
    });
}

fn plots(ui: &mut egui::Ui, a: &Analysis, c: &Ctx) {
    let p = theme::pal(c.egui);
    let bl = &a.design.propeller.blade;
    let r = bl.radius;
    two(
        ui,
        |ui| {
            plot_card(
                ui,
                "prop_planform",
                "Blade planform (quarter-chord line straight)",
                "r/R",
                "y / R",
                220.0,
                |pu| {
                    let mut poly: Vec<[f64; 2]> = bl
                        .stations
                        .iter()
                        .map(|s| [s.r / r, (0.25 * s.chord) / r])
                        .collect();
                    poly.extend(
                        bl.stations
                            .iter()
                            .rev()
                            .map(|s| [s.r / r, (-0.75 * s.chord) / r]),
                    );
                    theme::concave_polygon(
                        pu,
                        "blade",
                        poly,
                        p.accent.gamma_multiply(0.35),
                        egui::Stroke::new(1.5_f32, p.accent),
                    );
                    pu.set_plot_bounds_y(-0.35..=0.2);
                },
            );
        },
        |ui| {
            plot_card(
                ui,
                "prop_twist",
                "Twist and chord",
                "r/R",
                "beta (deg)  |  c/R x 100",
                220.0,
                |pu| {
                    pu.line(
                        Line::new(
                            "blade angle (deg)",
                            PlotPoints::from_iter(
                                bl.stations.iter().map(|s| [s.r / r, s.beta_deg]),
                            ),
                        )
                        .color(theme::series_color(0)),
                    );
                    pu.line(
                        Line::new(
                            "chord / R x 100",
                            PlotPoints::from_iter(
                                bl.stations.iter().map(|s| [s.r / r, 100.0 * s.chord / r]),
                            ),
                        )
                        .color(theme::series_color(1)),
                    );
                },
            );
        },
    );
    ui.add_space(6.0);
    two(
        ui,
        |ui| {
            plot_card(
                ui,
                "prop_eta",
                "Efficiency map (fixed pitch curves, offsets in deg)",
                "advance ratio J",
                "efficiency",
                250.0,
                |pu| {
                    let mut offs: Vec<f64> = a.map.iter().map(|m| m.pitch_offset_deg).collect();
                    offs.sort_by(|x, y| x.partial_cmp(y).unwrap());
                    offs.dedup();
                    for (i, o) in offs.iter().enumerate() {
                        let mut pts: Vec<[f64; 2]> = a
                            .map
                            .iter()
                            .filter(|m| m.pitch_offset_deg == *o && m.eta > 0.0)
                            .map(|m| [m.j, m.eta])
                            .collect();
                        pts.sort_by(|x, y| x[0].partial_cmp(&y[0]).unwrap());
                        pu.line(
                            Line::new(format!("{o:+.0} deg"), PlotPoints::from(pts))
                                .color(theme::series_color(i)),
                        );
                    }
                    for pt in &a.points {
                        pu.points(
                            Points::new(
                                pt.name.clone(),
                                PlotPoints::from(vec![[pt.perf.j, pt.perf.eta]]),
                            )
                            .radius(5.0_f32)
                            .color(Color32::WHITE),
                        );
                    }
                },
            );
        },
        |ui| {
            plot_card(
                ui,
                "prop_ctcp",
                "CT and CP at the design pitch",
                "advance ratio J",
                "CT, CP",
                250.0,
                |pu| {
                    for (i, (name, f)) in [("CT", 0usize), ("CP", 1)].iter().enumerate() {
                        let mut pts: Vec<[f64; 2]> = a
                            .map
                            .iter()
                            .filter(|m| m.pitch_offset_deg == 0.0)
                            .map(|m| [m.j, if *f == 0 { m.ct } else { m.cp }])
                            .collect();
                        pts.sort_by(|x, y| x[0].partial_cmp(&y[0]).unwrap());
                        pu.line(
                            Line::new(*name, PlotPoints::from(pts)).color(theme::series_color(i)),
                        );
                    }
                },
            );
        },
    );
    ui.add_space(6.0);
    let n = &a.noise;
    two(
        ui,
        |ui| {
            plot_card(
                ui,
                "prop_dir",
                &format!(
                    "Directivity at {:.0} m (0 deg = ahead of the propeller)",
                    n.distance_m
                ),
                "angle from the forward axis (deg)",
                "level (dB, dB(A))",
                250.0,
                |pu| {
                    pu.line(
                        Line::new(
                            "tonal, dB",
                            PlotPoints::from_iter(n.directivity.iter().map(|d| [d.0, d.1])),
                        )
                        .color(theme::series_color(0)),
                    );
                    pu.line(
                        Line::new(
                            "tonal + broadband, dB",
                            PlotPoints::from_iter(n.directivity.iter().map(|d| [d.0, d.2])),
                        )
                        .color(theme::series_color(1)),
                    );
                    pu.line(
                        Line::new(
                            "tonal + broadband, dB(A)",
                            PlotPoints::from_iter(n.directivity.iter().map(|d| [d.0, d.3])),
                        )
                        .color(theme::series_color(2)),
                    );
                },
            );
        },
        |ui| {
            plot_card(
                ui,
                "prop_spec",
                "Spectrum at 90 deg (x = log10 of frequency in Hz)",
                "log10 f (Hz)",
                "SPL (dB)",
                250.0,
                |pu| {
                    pu.line(
                        Line::new(
                            "broadband, 1/3 octave",
                            PlotPoints::from_iter(
                                n.broadband_bands
                                    .iter()
                                    .filter(|b| b.1 > 0.0)
                                    .map(|b| [b.0.log10(), b.1]),
                            ),
                        )
                        .color(theme::series_color(1)),
                    );
                    pu.points(
                        Points::new(
                            "tonal harmonics",
                            PlotPoints::from_iter(
                                n.tonal_90
                                    .harmonics
                                    .iter()
                                    .map(|h| [h.freq_hz.log10(), h.spl]),
                            ),
                        )
                        .radius(5.0_f32)
                        .color(theme::series_color(0)),
                    );
                },
            );
        },
    );
}

fn sweep_plot(ui: &mut egui::Ui, rows: &[SweepRow]) {
    plot_card(
        ui,
        "prop_sweep",
        "Design space: efficiency against noise (line = Pareto front; grey = tip Mach too high)",
        "A-weighted level (dB(A))",
        "efficiency",
        280.0,
        |pu| {
            let bl: Vec<usize> = {
                let mut b: Vec<usize> = rows.iter().map(|r| r.n_blades).collect();
                b.sort();
                b.dedup();
                b
            };
            for (i, b) in bl.iter().enumerate() {
                let pts: Vec<[f64; 2]> = rows
                    .iter()
                    .filter(|r| r.n_blades == *b && r.feasible && r.eta > 0.0)
                    .map(|r| [r.level_dba, r.eta])
                    .collect();
                pu.points(
                    Points::new(format!("{b} blades"), PlotPoints::from(pts))
                        .radius(4.5_f32)
                        .color(theme::series_color(i)),
                );
            }
            let bad: Vec<[f64; 2]> = rows
                .iter()
                .filter(|r| !r.feasible && r.eta > 0.0)
                .map(|r| [r.level_dba, r.eta])
                .collect();
            pu.points(
                Points::new("infeasible", PlotPoints::from(bad))
                    .radius(3.0_f32)
                    .color(Color32::from_gray(110)),
            );
            let mut front: Vec<[f64; 2]> = rows
                .iter()
                .filter(|r| r.pareto)
                .map(|r| [r.level_dba, r.eta])
                .collect();
            front.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
            pu.line(Line::new("Pareto front", PlotPoints::from(front)).color(Color32::WHITE));
        },
    );
}
