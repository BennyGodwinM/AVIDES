//! Vortex-lattice screening card of the Vehicle studies tab (`acd vlm`, native `acd-vlm`).
//!
//! Unlike the other studies this one has no project table: the lifting-surface geometry is not
//! in the sized design (only its area is), so the card has its own small form, prefilled from the
//! sized wing area and, when present, the `[stability]` planform. The solver is a design-level
//! screening (flat panels, incompressible, no fuselage, no viscous drag) and takes a few tens of
//! milliseconds, so it re-runs whenever an input changes and the result is cached on the inputs.

use crate::{controls, theme, Ctx};
use acd_core::units::{Dim, UnitSystem};
use acd_vlm::{
    lateral, solve, stability, to_vtk, Condition, Lateral, Stability, Surface, VlmResult,
};
use eframe::egui::{self, RichText};
use egui_plot::{Legend, Line, PlotPoints, Polygon};

/// Inputs of the screening. Wing area comes from the sized design.
#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    pub aspect_ratio: f64,
    pub taper: f64,
    /// Leading-edge sweep (deg).
    pub sweep_le_deg: f64,
    pub dihedral_deg: f64,
    /// Tip twist, washout negative (deg).
    pub twist_deg: f64,
    pub tail: bool,
    /// Horizontal tail area over wing area.
    pub tail_area_ratio: f64,
    pub tail_aspect_ratio: f64,
    /// Distance from the wing quarter-MAC to the tail quarter-chord, in wing MACs.
    pub tail_arm_mac: f64,
    pub tail_incidence_deg: f64,
    pub fin: bool,
    /// Vertical tail area over wing area.
    pub fin_area_ratio: f64,
    pub fin_aspect_ratio: f64,
    pub fin_sweep_deg: f64,
    /// CG as a fraction of the wing MAC from its leading edge.
    pub cg_mac: f64,
    pub alpha_deg: f64,
}

impl Default for Inputs {
    fn default() -> Self {
        Inputs {
            aspect_ratio: 8.0,
            taper: 0.5,
            sweep_le_deg: 0.0,
            dihedral_deg: 0.0,
            twist_deg: 0.0,
            tail: true,
            tail_area_ratio: 0.2,
            tail_aspect_ratio: 4.0,
            tail_arm_mac: 3.0,
            tail_incidence_deg: 0.0,
            fin: true,
            fin_area_ratio: 0.1,
            fin_aspect_ratio: 1.5,
            fin_sweep_deg: 25.0,
            cg_mac: 0.25,
            alpha_deg: 2.0,
        }
    }
}

/// Everything shown for one run.
#[derive(Clone, Debug)]
pub struct Output {
    pub span: f64,
    pub area: f64,
    pub mac: f64,
    pub mac_le: f64,
    pub xcg: f64,
    pub result: VlmResult,
    pub stab: Stability,
    pub lat: Option<Lateral>,
}

#[derive(Default)]
pub struct State {
    pub inputs: Inputs,
    /// The user changed an input, so stop re-filling from the project.
    touched: bool,
    key: String,
    /// Result of the last Export VTK.
    status: String,
    out: Option<Result<Output, String>>,
}

/// Leading-edge sweep (deg) of a trapezoid from its quarter-chord sweep.
pub fn sweep_le_from_quarter(quarter_deg: f64, ar: f64, taper: f64) -> f64 {
    let t = quarter_deg.to_radians().tan() + (1.0 - taper) / (ar * (1.0 + taper));
    t.atan().to_degrees()
}

/// Run the screening for wing area `s` (m2).
pub fn run(s: f64, i: &Inputs) -> Result<Output, String> {
    if !(s > 0.0 && i.aspect_ratio > 0.0 && i.taper > 0.0) {
        return Err("wing area, aspect ratio and taper must be positive".into());
    }
    let b = (i.aspect_ratio * s).sqrt();
    let cr = 2.0 * s / (b * (1.0 + i.taper));
    let mut wing = Surface::trapezoid(
        "wing",
        b,
        cr,
        cr * i.taper,
        i.sweep_le_deg,
        i.dihedral_deg,
        i.twist_deg,
        0.0,
        0.0,
    );
    wing.n_chord = 6;
    wing.n_span = 20;
    let (mac, mac_le) = wing.mac();
    let x_ac = mac_le + 0.25 * mac;
    let mut surfs = vec![wing.clone()];
    let mut tail_x = x_ac + i.tail_arm_mac * mac;
    if i.tail {
        if !(i.tail_area_ratio > 0.0 && i.tail_aspect_ratio > 0.0) {
            return Err("tail area ratio and aspect ratio must be positive".into());
        }
        let st = i.tail_area_ratio * s;
        let bt = (i.tail_aspect_ratio * st).sqrt();
        let ct = 2.0 * st / (bt * 1.6);
        tail_x = x_ac + i.tail_arm_mac * mac - 0.25 * ct;
        let mut t = Surface::trapezoid("tail", bt, ct, ct * 0.6, 0.0, 0.0, 0.0, tail_x, 0.0);
        for sec in &mut t.sections {
            sec.twist_deg += i.tail_incidence_deg;
        }
        t.n_chord = 4;
        t.n_span = 10;
        surfs.push(t);
    }
    if i.fin {
        if !(i.fin_area_ratio > 0.0 && i.fin_aspect_ratio > 0.0) {
            return Err("fin area ratio and aspect ratio must be positive".into());
        }
        let sv = i.fin_area_ratio * s;
        let h = (i.fin_aspect_ratio * sv).sqrt();
        let cv = 2.0 * sv / (h * 1.6);
        let mut f = Surface::fin("fin", h, cv, cv * 0.6, i.fin_sweep_deg, tail_x, 0.0);
        f.n_chord = 4;
        f.n_span = 10;
        surfs.push(f);
    }
    let xcg = mac_le + i.cg_mac * mac;
    let cond = Condition {
        alpha_deg: i.alpha_deg,
        sref: s,
        cref: mac,
        bref: b,
        xref: [xcg, 0.0, 0.0],
    };
    let result = solve(&surfs, &cond).map_err(|e| e.to_string())?;
    let stab = stability(&surfs, &cond).map_err(|e| e.to_string())?;
    let lat = lateral(&surfs, &cond).ok();
    Ok(Output {
        span: b,
        area: s,
        mac,
        mac_le,
        xcg,
        result,
        stab,
        lat,
    })
}

fn text(u: UnitSystem, dim: Dim, si: f64) -> String {
    let (v, un) = u.show(dim, si);
    format!("{v:.2} {un}")
}

/// Fill the inputs from the project: the `[stability]` planform and, from the lattice
/// dimensions of the sized design, the tail and fin size and arm.
fn prefill(i: &mut Inputs, c: &Ctx, s: f64) {
    if let Some(st) = &c.project.stability {
        i.aspect_ratio = st.aspect_ratio;
        i.taper = st.taper;
        i.dihedral_deg = st.dihedral_deg;
        i.sweep_le_deg = sweep_le_from_quarter(st.sweep_quarter_deg, st.aspect_ratio, st.taper);
        i.cg_mac = st.cg_mac;
        if let Ok(d) = acd_core::stability::vlm_dims(st, s) {
            let sh = 0.5 * d.tail_span * d.tail_root_chord * (1.0 + d.tail_taper);
            let sv = 0.5 * d.fin_height * d.fin_root_chord * (1.0 + d.fin_taper);
            let x_ac = d.x_le_mac + 0.25 * d.mac;
            if sh > 0.0 && d.tail_span > 0.0 {
                i.tail = true;
                i.tail_area_ratio = sh / d.wing_area;
                i.tail_aspect_ratio = d.tail_span * d.tail_span / sh;
                i.tail_arm_mac = (d.tail_x + 0.25 * d.tail_root_chord - x_ac) / d.mac;
            } else {
                i.tail = false;
            }
            if sv > 0.0 && d.fin_height > 0.0 {
                i.fin = true;
                i.fin_area_ratio = sv / d.wing_area;
                i.fin_aspect_ratio = d.fin_height * d.fin_height / sv;
                i.fin_sweep_deg = d.fin_sweep_le_deg;
            } else {
                i.fin = false;
            }
        }
    }
}

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    ui.label(RichText::new(label).weak());
    let c = add(ui);
    ui.end_row();
    c
}

fn field(ui: &mut egui::Ui, v: &mut f64, unit: &str, lo: f64, hi: f64) -> bool {
    controls::num_field(ui, v, unit, lo..=hi).changed()
}

pub fn card(state: &mut State, ui: &mut egui::Ui, c: &Ctx) {
    theme::card(ui, "Vortex-lattice screening", |ui| {
        let Some(d) = c.solution.and_then(|s| s.design.as_ref()) else {
            ui.label(RichText::new("No feasible design point, so no wing area to analyse.").weak());
            return;
        };
        let s = d.wing_area;
        if !state.touched {
            let mut i = Inputs::default();
            prefill(&mut i, c, s);
            state.inputs = i;
        }
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "Lift slope, induced drag, span efficiency, neutral point, static margin and sideslip derivatives of the lifting surfaces for the sized wing area ({}). A design-level screening: flat panels, incompressible, no fuselage, no viscous drag (as `acd vlm`).",
                    text(c.units, Dim::Area, s)
                ))
                .small()
                .weak(),
            )
            .wrap(),
        );
        ui.add_space(4.0);
        let key = format!("{s:.6}|{:?}", state.inputs);
        if state.out.is_none() || state.key != key {
            state.out = Some(run(s, &state.inputs));
            state.key = key;
        }
        ui.add_space(8.0);
        match state.out.as_ref().expect("computed above") {
            Err(e) => {
                ui.add(egui::Label::new(RichText::new(e).color(theme::pal(ui.ctx()).bad)).wrap());
            }
            Ok(o) => {
                output(ui, c.units, o, state.inputs.tail);
                plots(ui, o);
                ui.add_space(4.0);
                let o = o.clone();
                ui.horizontal(|ui| {
                    if controls::button(ui, "Export VTK", controls::Kind::Secondary)
                        .on_hover_text("Lattice panels with circulation, pressure jump and surface id, for ParaView or VisIt")
                        .clicked()
                    {
                        state.status = export(&o);
                    }
                    ui.label(
                        RichText::new(&state.status)
                            .small()
                            .color(theme::pal(ui.ctx()).dim),
                    );
                });
            }
        }
        let mut ch = false;
        let i = &mut state.inputs;
        egui::CollapsingHeader::new("Geometry and conditions (edit to re-run)")
            .id_salt("vlm_inputs")
            .default_open(false)
            .show(ui, |ui| {
                egui::Grid::new("vlm_in")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        ch |= row(ui, "Wing aspect ratio", |ui| {
                            field(ui, &mut i.aspect_ratio, "", 1.0, 40.0)
                        });
                        ch |= row(ui, "Taper ratio", |ui| {
                            field(ui, &mut i.taper, "", 0.05, 1.0)
                        });
                        ch |= row(ui, "Leading-edge sweep", |ui| {
                            field(ui, &mut i.sweep_le_deg, "deg", -45.0, 70.0)
                        });
                        ch |= row(ui, "Dihedral", |ui| {
                            field(ui, &mut i.dihedral_deg, "deg", -15.0, 30.0)
                        });
                        ch |= row(ui, "Tip twist (washout negative)", |ui| {
                            field(ui, &mut i.twist_deg, "deg", -10.0, 10.0)
                        });
                        ch |= row(ui, "CG (fraction of MAC)", |ui| {
                            field(ui, &mut i.cg_mac, "", -0.2, 1.0)
                        });
                        ch |= row(ui, "Angle of attack", |ui| {
                            field(ui, &mut i.alpha_deg, "deg", -10.0, 15.0)
                        });
                        ch |= row(ui, "Horizontal tail", |ui| {
                            controls::switch(ui, &mut i.tail).changed()
                        });
                        if i.tail {
                            ch |= row(ui, "  Area over wing area", |ui| {
                                field(ui, &mut i.tail_area_ratio, "", 0.02, 0.6)
                            });
                            ch |= row(ui, "  Aspect ratio", |ui| {
                                field(ui, &mut i.tail_aspect_ratio, "", 1.0, 10.0)
                            });
                            ch |= row(ui, "  Arm (wing MACs)", |ui| {
                                field(ui, &mut i.tail_arm_mac, "", 0.5, 8.0)
                            });
                            ch |= row(ui, "  Incidence", |ui| {
                                field(ui, &mut i.tail_incidence_deg, "deg", -10.0, 10.0)
                            });
                        }
                        ch |= row(ui, "Vertical tail", |ui| {
                            controls::switch(ui, &mut i.fin).changed()
                        });
                        if i.fin {
                            ch |= row(ui, "  Area over wing area", |ui| {
                                field(ui, &mut i.fin_area_ratio, "", 0.02, 0.4)
                            });
                            ch |= row(ui, "  Aspect ratio", |ui| {
                                field(ui, &mut i.fin_aspect_ratio, "", 0.5, 4.0)
                            });
                            ch |= row(ui, "  Leading-edge sweep", |ui| {
                                field(ui, &mut i.fin_sweep_deg, "deg", 0.0, 60.0)
                            });
                        }
                    });
            });
        if ch {
            state.touched = true;
            ui.ctx().request_repaint();
        }
    });
}

fn export(o: &Output) -> String {
    let text = to_vtk(&o.result, "AVIDES vortex-lattice screening");
    #[cfg(target_arch = "wasm32")]
    {
        crate::plat::web::download("lattice.vtk", text.into_bytes());
        "Downloaded lattice.vtk".into()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        #[cfg(any(windows, target_os = "macos"))]
        let path = match rfd::FileDialog::new()
            .add_filter("VTK", &["vtk"])
            .set_file_name("lattice.vtk")
            .save_file()
        {
            Some(p) => p.display().to_string(),
            None => return String::new(),
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let path = String::from("lattice.vtk");
        match std::fs::write(&path, text) {
            Ok(()) => format!("Wrote {path}"),
            Err(e) => format!("Could not write {path}: {e}"),
        }
    }
}

/// Single-hue ramp for the pressure jump (readable with any colour vision).
fn ramp(p: &theme::Pal, t: f32) -> egui::Color32 {
    p.dim.lerp_to_gamma(p.accent, t.clamp(0.0, 1.0))
}

fn plots(ui: &mut egui::Ui, o: &Output) {
    let p = theme::pal(ui.ctx());
    let r = &o.result;
    let is_fin = |k: usize| r.surfaces.get(k).map(|s| s.name == "fin").unwrap_or(false);
    ui.add_space(6.0);
    ui.label(
        RichText::new("Lattice and pressure jump (planform, nose up)")
            .small()
            .color(p.dim),
    );
    let max = r.detail.iter().map(|d| d.dcp.abs()).fold(1e-9, f64::max);
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("vlm_planform")
            .height(240.0)
            .data_aspect(1.0)
            .x_axis_label("y (m)")
            .y_axis_label("-x (m)")
            .allow_scroll(false)
            .allow_zoom(false)
            .show(ui, |pu| {
                for d in r.detail.iter().filter(|d| !is_fin(d.surface)) {
                    let poly: Vec<[f64; 2]> = d.corners.iter().map(|c| [c[1], -c[0]]).collect();
                    pu.polygon(
                        Polygon::new("", PlotPoints::from(poly))
                            .fill_color(ramp(&p, (d.dcp.abs() / max) as f32))
                            .stroke(egui::Stroke::new(0.5_f32, p.border)),
                    );
                }
                pu.points(
                    egui_plot::Points::new("CG", vec![[0.0, -o.xcg]])
                        .color(p.warn)
                        .radius(4.0_f32),
                );
            });
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new("Section lift coefficient along the span")
            .small()
            .color(p.dim),
    );
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("vlm_loading")
            .height(150.0)
            .legend(Legend::default())
            .x_axis_label("station (m)")
            .y_axis_label("section cl")
            .allow_scroll(false)
            .allow_zoom(false)
            .show(ui, |pu| {
                for (k, s) in r.surfaces.iter().enumerate().filter(|(k, _)| !is_fin(*k)) {
                    let mut pts: Vec<[f64; 2]> = r
                        .strips
                        .iter()
                        .filter(|t| t.surface == k)
                        .map(|t| [t.station, t.cl])
                        .collect();
                    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
                    pu.line(
                        Line::new(s.name.clone(), PlotPoints::from(pts))
                            .color(theme::series_color(k))
                            .width(2.0_f32),
                    );
                }
            });
    });
}

fn output(ui: &mut egui::Ui, u: UnitSystem, o: &Output, tail: bool) {
    let p = theme::pal(ui.ctx());
    let r = &o.result;
    let s = &o.stab;
    let np_pct = 100.0 * (s.x_np - o.mac_le) / o.mac;
    let margin = 100.0 * s.static_margin;
    ui.horizontal_wrapped(|ui| {
        if margin > 0.0 {
            controls::badge(ui, "statically stable", p.good);
        } else {
            controls::badge(ui, "statically unstable", p.bad);
        }
        ui.label(
            RichText::new(format!(
                "area {}, span {}, MAC {}, {} panels",
                text(u, Dim::Area, o.area),
                text(u, Dim::Length, o.span),
                text(u, Dim::Length, o.mac),
                r.panels
            ))
            .small()
            .weak(),
        );
    });
    ui.add_space(4.0);
    let mut rows = vec![
        (
            "Lift and drag".to_string(),
            format!(
                "CL {:.3}, induced drag CDi {:.5}, span efficiency e {:.3}",
                r.cl, r.cdi, r.span_efficiency
            ),
        ),
        (
            "Pitch".to_string(),
            format!(
                "Cm {:+.4}, CL_alpha {:.2}/rad, Cm_alpha {:+.2}/rad",
                r.cm, s.cl_alpha, s.cm_alpha
            ),
        ),
        (
            "Neutral point".to_string(),
            format!(
                "{np_pct:.1} % MAC; static margin {margin:+.1} % MAC (CG at {:.1} % MAC)",
                100.0 * (o.xcg - o.mac_le) / o.mac
            ),
        ),
    ];
    if let Some(l) = &o.lat {
        rows.push((
            "Sideslip".to_string(),
            format!(
                "CY_beta {:+.4}, Cl_beta {:+.4}, Cn_beta {:+.4} per rad (lifting surfaces only)",
                l.cy_beta, l.cl_beta, l.cn_beta
            ),
        ));
    }
    crate::study_ui::table(ui, "vlm_rows", &rows);
    if r.surfaces.len() > 1 {
        ui.add_space(4.0);
        egui::Grid::new("vlm_surfaces")
            .striped(true)
            .spacing([16.0, 3.0])
            .show(ui, |ui| {
                for h in ["Surface", "CL", "CDi"] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                for sr in &r.surfaces {
                    ui.label(&sr.name);
                    ui.label(format!("{:.4}", sr.cl));
                    ui.label(format!("{:.5}", sr.cdi));
                    ui.end_row();
                }
            });
    }
    if !tail {
        ui.add(
            egui::Label::new(
                RichText::new("Without a horizontal tail the pitch stability is the wing alone; the margin is usually negative.")
                    .small()
                    .weak(),
            )
            .wrap(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_screening_runs_and_is_stable_with_a_tail() {
        let o = run(20.0, &Inputs::default()).unwrap();
        assert!(o.result.cl > 0.0 && o.result.cdi > 0.0);
        assert!(o.stab.static_margin > 0.0, "{}", o.stab.static_margin);
        assert!(o.lat.is_some());
    }

    #[test]
    fn bad_inputs_are_reported() {
        let i = Inputs {
            taper: 0.0,
            ..Inputs::default()
        };
        assert!(run(20.0, &i).is_err());
    }

    #[test]
    fn straight_wing_leading_edge_sweep_is_the_taper_sweep() {
        // A quarter-chord unswept tapered wing has a positive leading-edge sweep.
        assert!(sweep_le_from_quarter(0.0, 8.0, 0.5) > 0.0);
        assert!((sweep_le_from_quarter(0.0, 8.0, 1.0)).abs() < 1e-9);
    }
}
