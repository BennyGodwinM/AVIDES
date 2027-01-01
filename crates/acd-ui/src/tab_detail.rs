//! The Detail checks view of Structural sizing: pick a check, type the part and its ultimate load,
//! read the margin of each failure mode. All arithmetic is `acd_core::detail`.

use crate::controls;
use crate::tab_structure::row;
use crate::{theme, Ctx};
use acd_core::detail::{CheckResult, ColumnSpec, DetailSpec, EdgesFree, EndFixity};
use acd_core::units::UnitSystem;
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, RichText, Sense, Stroke};
use egui_plot::{Line, PlotPoints, Points};

const CHECKS: [&str; 3] = ["Column and crippling", "Fastened joint", "Lug and pin"];

/// Display factors from the stored mm, MPa, GPa and kN.
#[derive(Clone, Copy)]
struct U {
    len: (f64, &'static str),
    stress: (f64, &'static str),
    modulus: (f64, &'static str),
    force: (f64, &'static str),
}

fn units(u: UnitSystem) -> U {
    match u {
        UnitSystem::Si => U {
            len: (1.0, "mm"),
            stress: (1.0, "MPa"),
            modulus: (1.0, "GPa"),
            force: (1.0, "kN"),
        },
        UnitSystem::Imperial => U {
            len: (1.0 / 25.4, "in"),
            stress: (0.145_037_737_7, "ksi"),
            modulus: (0.145_037_737_7, "Msi"),
            force: (224.808_943, "lbf"),
        },
    }
}

fn result_of(check: usize, s: &DetailSpec) -> Result<CheckResult, String> {
    match check {
        0 => s.column.check(),
        1 => s.joint.check(),
        _ => s.lug.check(),
    }
}

/// Draw the view; returns the edited table when an input changed.
pub fn show(selected: &mut usize, ui: &mut egui::Ui, c: &Ctx) -> Option<DetailSpec> {
    let spec = c.project.detail_checks.clone().unwrap_or_default();
    let mut edited = spec.clone();
    *selected = (*selected).min(CHECKS.len() - 1);
    theme::caption(
        ui,
        "Hand checks of one part under one ultimate load that you give. The starting values are a worked example: replace them with your part. Nothing here changes the sized aircraft.",
        "loads.structures",
    );
    ui.add_space(6.0);
    let u = units(c.units);
    let width = ui.available_width();
    if width > 820.0 {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                theme::card(ui, "Check", |ui| {
                    for (i, name) in CHECKS.iter().enumerate() {
                        if ui.selectable_label(*selected == i, *name).clicked() {
                            *selected = i;
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_width(270.0);
                inputs(*selected, ui, &u, &mut edited);
            });
            ui.add_space(8.0);
            ui.vertical(|ui| outputs(*selected, ui, &u, &edited));
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            for (i, name) in CHECKS.iter().enumerate() {
                if ui.selectable_label(*selected == i, *name).clicked() {
                    *selected = i;
                }
            }
        });
        ui.add_space(6.0);
        outputs(*selected, ui, &u, &edited);
        ui.add_space(8.0);
        inputs(*selected, ui, &u, &mut edited);
    }
    (edited != spec).then_some(edited)
}

fn count(ui: &mut egui::Ui, label: &str, value: &mut u32, max: u32, tip: &str) {
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(tip);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            controls::underlined(ui, |ui| ui.add(egui::DragValue::new(value).range(1..=max)));
        });
    });
}

fn inputs(check: usize, ui: &mut egui::Ui, u: &U, s: &mut DetailSpec) {
    let (lf, l) = u.len;
    let (sf, st) = u.stress;
    let (ff, f) = u.force;
    match check {
        0 => {
            let c = &mut s.column;
            theme::card(ui, "Load", |ui| {
                row(
                    ui,
                    "Ultimate load",
                    &mut c.load_kn,
                    ff,
                    f,
                    "Compression, already at ultimate (limit times 1.5).",
                );
                row(
                    ui,
                    "Extra factor",
                    &mut c.factor,
                    1.0,
                    "",
                    "A fitting or casting factor on top of ultimate.",
                );
            });
            theme::card(ui, "Formed angle", |ui| {
                row(ui, "Leg h", &mut c.leg_h_mm, lf, l, "One leg.");
                row(ui, "Leg b", &mut c.leg_b_mm, lf, l, "The other leg.");
                row(
                    ui,
                    "Thickness t",
                    &mut c.thickness_mm,
                    lf,
                    l,
                    "Sheet thickness.",
                );
                row(
                    ui,
                    "Bend radius r",
                    &mut c.bend_radius_mm,
                    lf,
                    l,
                    "Inside bend radius.",
                );
                let mut edges = match c.edges_free {
                    EdgesFree::Two => 0,
                    EdgesFree::One => 1,
                    EdgesFree::None => 2,
                };
                ui.label("Free edges").on_hover_text(
                    "How many leg edges are free; a stringer attached along a leg holds that edge.",
                );
                if controls::segmented(ui, &mut edges, &["Two", "One", "None"]) {
                    c.edges_free = [EdgesFree::Two, EdgesFree::One, EdgesFree::None][edges];
                }
                row(
                    ui,
                    "Radius of gyration",
                    &mut c.gyration_mm,
                    lf,
                    l,
                    "About the weakest axis of the section.",
                );
            });
            theme::card(ui, "Length and ends", |ui| {
                row(ui, "Length L", &mut c.length_mm, lf, l, "Between supports.");
                const FIX: [(EndFixity, &str); 4] = [
                    (EndFixity::FixedFree, "Fixed, free (c 0.25)"),
                    (EndFixity::Pinned, "Pinned (c 1)"),
                    (EndFixity::FixedPinned, "Fixed, pinned (c 2.05)"),
                    (EndFixity::Fixed, "Fixed (c 4)"),
                ];
                ui.label("Ends")
                    .on_hover_text("End restraint. Real ends lie between pinned and fixed.");
                let now = FIX.iter().find(|x| x.0 == c.end_fixity).map_or("", |x| x.1);
                egui::ComboBox::from_id_salt("detail_ends")
                    .selected_text(now)
                    .show_ui(ui, |ui| {
                        for (v, name) in FIX {
                            ui.selectable_value(&mut c.end_fixity, v, name);
                        }
                    });
            });
            theme::card(ui, "Material", |ui| {
                row(
                    ui,
                    "Compression yield",
                    &mut c.fcy_mpa,
                    sf,
                    st,
                    "F_cy from your handbook.",
                );
                row(
                    ui,
                    "Modulus E",
                    &mut c.e_gpa,
                    u.modulus.0,
                    u.modulus.1,
                    "Compression modulus.",
                );
            });
        }
        1 => {
            let j = &mut s.joint;
            theme::card(ui, "Load", |ui| {
                row(
                    ui,
                    "Ultimate load",
                    &mut j.load_kn,
                    ff,
                    f,
                    "Total on the joint, already at ultimate.",
                );
                row(
                    ui,
                    "Fitting factor",
                    &mut j.factor,
                    1.0,
                    "",
                    "At least 1.15 (14 CFR 25.625) unless the joint is covered by test data.",
                );
            });
            theme::card(ui, "Fasteners", |ui| {
                count(
                    ui,
                    "Number in the row",
                    &mut j.fasteners,
                    40,
                    "One row, sharing the load equally.",
                );
                ui.label("Shear planes")
                    .on_hover_text("1 for a lap joint, 2 for a double strap.");
                let mut plane = usize::from(j.shear_planes > 1);
                if controls::segmented(ui, &mut plane, &["One", "Two"]) {
                    j.shear_planes = plane as u32 + 1;
                }
                row(
                    ui,
                    "Diameter D",
                    &mut j.diameter_mm,
                    lf,
                    l,
                    "Hole diameter.",
                );
                row(
                    ui,
                    "Shear, one plane",
                    &mut j.fastener_shear_kn,
                    ff,
                    f,
                    "From the fastener's table.",
                );
            });
            theme::card(ui, "Sheet", |ui| {
                row(
                    ui,
                    "Thickness t",
                    &mut j.thickness_mm,
                    lf,
                    l,
                    "The thinner, loaded sheet.",
                );
                row(ui, "Width w", &mut j.width_mm, lf, l, "Across the row.");
                row(
                    ui,
                    "Edge distance e",
                    &mut j.edge_mm,
                    lf,
                    l,
                    "Hole centre to the sheet end, along the load.",
                );
                row(
                    ui,
                    "Tension ultimate",
                    &mut j.ftu_mpa,
                    sf,
                    st,
                    "F_tu of the sheet.",
                );
                row(
                    ui,
                    "Bearing ultimate",
                    &mut j.fbru_mpa,
                    sf,
                    st,
                    "F_bru at your e/D.",
                );
                row(
                    ui,
                    "Shear ultimate",
                    &mut j.fsu_mpa,
                    sf,
                    st,
                    "F_su of the sheet.",
                );
            });
        }
        _ => {
            let g = &mut s.lug;
            theme::card(ui, "Load", |ui| {
                row(
                    ui,
                    "Ultimate load",
                    &mut g.load_kn,
                    ff,
                    f,
                    "Along the lug, already at ultimate.",
                );
                row(
                    ui,
                    "Fitting factor",
                    &mut g.factor,
                    1.0,
                    "",
                    "At least 1.15 (14 CFR 25.625) unless covered by test data.",
                );
            });
            theme::card(ui, "Geometry", |ui| {
                row(
                    ui,
                    "Pin diameter D",
                    &mut g.diameter_mm,
                    lf,
                    l,
                    "No bushing.",
                );
                row(
                    ui,
                    "Edge distance e",
                    &mut g.edge_mm,
                    lf,
                    l,
                    "Hole centre to the end of the lug.",
                );
                row(
                    ui,
                    "Lug width w",
                    &mut g.width_mm,
                    lf,
                    l,
                    "Across the hole.",
                );
                row(ui, "Male lug t", &mut g.male_mm, lf, l, "The middle lug.");
                row(
                    ui,
                    "Each female lug t",
                    &mut g.female_mm,
                    lf,
                    l,
                    "The two outer lugs.",
                );
                row(
                    ui,
                    "Gap g",
                    &mut g.gap_mm,
                    lf,
                    l,
                    "Between the male and each female lug.",
                );
            });
            theme::card(ui, "Lug material", |ui| {
                row(
                    ui,
                    "F_tu, load direction",
                    &mut g.ftu_mpa,
                    sf,
                    st,
                    "For net tension.",
                );
                row(
                    ui,
                    "F_ty, load direction",
                    &mut g.fty_mpa,
                    sf,
                    st,
                    "For net tension.",
                );
                row(
                    ui,
                    "F_tu, cross grain",
                    &mut g.ftux_mpa,
                    sf,
                    st,
                    "F_tux, for shear-bearing.",
                );
                row(
                    ui,
                    "F_ty, cross grain",
                    &mut g.ftyx_mpa,
                    sf,
                    st,
                    "F_tyx, for shear-bearing.",
                );
            });
            theme::card(ui, "Chart values and pin", |ui| {
                row(
                    ui,
                    "K",
                    &mut g.k,
                    1.0,
                    "",
                    "Shear-bearing coefficient: read AFFDL-TR-69-42 Fig. 9-2 at your e/D.",
                );
                row(
                    ui,
                    "K_n",
                    &mut g.kn,
                    1.0,
                    "",
                    "Net tension coefficient: read AFFDL-TR-69-42 Fig. 9-4 for your material.",
                );
                ui.label(
                    RichText::new("K and K_n exist only as charts, so read them and type them in. Update K when e/D changes.")
                        .small()
                        .color(theme::pal(ui.ctx()).warn),
                );
                row(
                    ui,
                    "Pin F_su",
                    &mut g.pin_fsu_mpa,
                    sf,
                    st,
                    "Pin ultimate shear.",
                );
                row(
                    ui,
                    "Pin F_tu",
                    &mut g.pin_ftu_mpa,
                    sf,
                    st,
                    "Pin ultimate tension; ductile pin.",
                );
            });
        }
    }
}

fn outputs(check: usize, ui: &mut egui::Ui, u: &U, s: &DetailSpec) {
    let p = theme::pal(ui.ctx());
    let r = match result_of(check, s) {
        Ok(r) => r,
        Err(e) => {
            theme::card(ui, "Result", |ui| {
                ui.label(RichText::new(e).color(p.bad));
            });
            return;
        }
    };
    let title = format!("Result: {} governs", r.modes[0].mode);
    theme::card(ui, &title, |ui| {
        egui::Grid::new("detail_modes")
            .num_columns(3)
            .spacing([24.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for h in ["Mode", "Strength", "Margin"] {
                    ui.label(RichText::new(h).small().weak());
                }
                ui.end_row();
                for m in &r.modes {
                    ui.label(m.mode);
                    ui.label(format!(
                        "{} {}",
                        theme::fmt_num(round3(m.strength_kn * u.force.0)),
                        u.force.1
                    ));
                    let color = if m.ms < 0.0 { p.bad } else { p.good };
                    controls::badge(ui, &format!("{:+.2}", m.ms), color);
                    ui.end_row();
                }
            });
        if r.modes[0].ms < 0.0 {
            ui.label(
                RichText::new("A negative margin: this part does not carry the load.").color(p.bad),
            );
        }
        for w in &r.warnings {
            ui.label(RichText::new(w).small().color(p.warn));
        }
    });
    ui.add_space(8.0);
    match check {
        0 => column_curve(ui, u, &s.column),
        1 => theme::card(ui, "Sketch (from your inputs)", |ui| joint_sketch(ui, s)),
        _ => theme::card(ui, "Sketch (from your inputs)", |ui| lug_sketch(ui, s)),
    }
    ui.add_space(8.0);
    theme::card(ui, "How it is calculated", |ui| {
        let (formulas, source) = explain(check);
        for f in formulas {
            ui.label(RichText::new(*f).monospace());
        }
        ui.add_space(4.0);
        ui.label(RichText::new(source).small().weak());
    });
}

fn round3(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let step = 10f64.powi(v.abs().log10().floor() as i32 - 2);
    (v / step).round() * step
}

fn explain(check: usize) -> (&'static [&'static str], &'static str) {
    match check {
        0 => (
            &[
                "b' = (h + b) / 2",
                "A = (b'/t \u{2212} 0.214 r/t) \u{b7} 2t\u{b2}",
                "F_cc = C_e \u{221a}(F_cy E) / (b'/t)^0.75, at most F_cy",
                "L' = L / \u{221a}c",
                "F = F_cc [1 \u{2212} F_cc (L'/\u{3c1})\u{b2} / (4\u{3c0}\u{b2}E)]   short",
                "F = \u{3c0}\u{b2}E / (L'/\u{3c1})\u{b2}                     long",
                "margin = F A / (load \u{b7} factor) \u{2212} 1",
            ],
            "AFFDL-TR-69-42, Table 2-1 and Eqs. 2-10, 2-26 and 2-28. C_e is 0.316 with two edges free, 0.342 with one, 0.366 with none. Torsional and inter-rivet buckling are not checked.",
        ),
        1 => (
            &[
                "fastener shear  = n \u{b7} planes \u{b7} P_s",
                "bearing         = n \u{b7} F_bru \u{b7} D \u{b7} t",
                "net tension     = F_tu \u{b7} (w \u{2212} n D) \u{b7} t",
                "shear-out       = n \u{b7} 2t (e \u{2212} D/2) \u{b7} F_su",
                "margin = strength / (load \u{b7} factor) \u{2212} 1",
            ],
            "Statics of one fastener row sharing equally, with no friction; fitting factor from 14 CFR 25.625. Several rows do not share equally, a single lap also bends, and pull-through is not checked.",
        ),
        _ => (
            &[
                "shear-bearing = K F_tux D t      (K a F_tux t if e/D < 1.5, a = e \u{2212} D/2)",
                "net tension   = K_n F_tu (w \u{2212} D) t",
                "pin shear     = 1.571 D\u{b2} F_su",
                "pin bending   = 0.1963 \u{b7} 1.56 D\u{b3} F_tu / (t_f/2 + t_m/4 + g)",
                "margin = strength / (load \u{b7} factor) \u{2212} 1",
            ],
            "AFFDL-TR-69-42, Eqs. 9-1 to 9-7, 9-12 and 9-15. Where F_tu is over 1.304 F_ty, 1.304 F_ty replaces it. Bushings, oblique load and lug yield are not checked.",
        ),
    }
}

fn column_curve(ui: &mut egui::Ui, u: &U, c: &ColumnSpec) {
    let Ok(s) = c.state() else { return };
    let end = (s.slenderness * 1.3).max(s.transition * 1.6);
    let curve: Vec<[f64; 2]> = (1..=120)
        .map(|i| {
            let x = end * f64::from(i) / 120.0;
            [x, c.allowable_mpa(s.fcc_mpa, x) * u.stress.0]
        })
        .collect();
    let here = [s.slenderness, s.fc_mpa * u.stress.0];
    let applied = c.load_kn * c.factor * 1000.0 / s.area_mm2 * u.stress.0;
    theme::card(ui, "Column curve", |ui| {
        theme::legend_row(
            ui,
            &[
                ("allowable".into(), theme::series_color(0)),
                (
                    "your member, at the applied stress".into(),
                    theme::series_color(1),
                ),
            ],
        );
        let unit = u.stress.1;
        theme::plot_scope(ui, |ui| {
            theme::gplot("detail_column")
                .height(170.0)
                .x_axis_label("Slenderness L'/\u{3c1}")
                .y_axis_label(unit)
                .include_x(0.0)
                .include_y(0.0)
                .allow_scroll(false)
                .allow_drag(false)
                .allow_zoom(false)
                .show(ui, |pu| {
                    pu.line(
                        Line::new("allowable", PlotPoints::from(curve))
                            .color(theme::series_color(0))
                            .width(2.0_f32),
                    );
                    pu.points(
                        Points::new("applied", vec![[here[0], applied]])
                            .color(theme::series_color(1))
                            .radius(5.0_f32),
                    );
                });
        });
        ui.label(
            RichText::new(format!(
                "Slenderness {:.0}, Johnson below {:.0}. Allowable {:.1} {unit}, applied {:.1} {unit}.",
                here[0], s.transition, here[1], applied
            ))
            .small()
            .weak(),
        );
    });
}

/// A canvas that maps millimetres to the card, returning the painter and the mapping.
fn canvas(
    ui: &mut egui::Ui,
    w_mm: f64,
    h_mm: f64,
) -> (egui::Painter, impl Fn(f64, f64) -> Pos2, f32) {
    let size = vec2(ui.available_width().min(460.0), 200.0);
    let (rect, painter) = {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        (rect, ui.painter_at(rect))
    };
    let scale = ((f64::from(size.x) - 80.0) / w_mm).min((f64::from(size.y) - 50.0) / h_mm) as f32;
    let origin = rect.center() - vec2(w_mm as f32, h_mm as f32) * scale / 2.0;
    let map = move |x: f64, y: f64| origin + vec2(x as f32, y as f32) * scale;
    (painter, map, scale)
}

fn label(p: &egui::Painter, at: Pos2, align: Align2, text: &str, color: Color32) {
    p.text(at, align, text, FontId::proportional(13.0), color);
}

/// Sheet seen face on: load to the right, one column of holes `edge` in from the left end.
fn joint_sketch(ui: &mut egui::Ui, s: &DetailSpec) {
    let pal = theme::pal(ui.ctx());
    let j = &s.joint;
    let long = (j.edge_mm * 3.0).max(j.width_mm * 0.8);
    let (p, at, scale) = canvas(ui, long, j.width_mm);
    let line = Stroke::new(1.5_f32, pal.text);
    let outline = [
        at(0.0, 0.0),
        at(long, 0.0),
        at(long, j.width_mm),
        at(0.0, j.width_mm),
    ];
    for i in 0..4 {
        p.line_segment([outline[i], outline[(i + 1) % 4]], line);
    }
    let n = j.fasteners.max(1);
    let pitch = j.width_mm / f64::from(n);
    for i in 0..n {
        let c = at(j.edge_mm, pitch * (f64::from(i) + 0.5));
        p.circle_stroke(
            c,
            j.diameter_mm as f32 / 2.0 * scale,
            Stroke::new(1.5_f32, pal.accent),
        );
    }
    let y = j.width_mm;
    p.line_segment(
        [
            at(0.0, y) + vec2(0.0, 8.0),
            at(j.edge_mm, y) + vec2(0.0, 8.0),
        ],
        Stroke::new(1.0_f32, pal.dim),
    );
    label(
        &p,
        at(j.edge_mm / 2.0, y) + vec2(0.0, 10.0),
        Align2::CENTER_TOP,
        "e",
        pal.dim,
    );
    label(
        &p,
        at(0.0, y / 2.0) - vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        "w",
        pal.dim,
    );
    let tip = at(long, y / 2.0);
    p.arrow(tip, vec2(30.0, 0.0), Stroke::new(1.5_f32, pal.warn));
    label(
        &p,
        tip + vec2(16.0, -6.0),
        Align2::CENTER_BOTTOM,
        "P",
        pal.warn,
    );
}

/// Male lug seen face on: rounded end to the right, load along it.
fn lug_sketch(ui: &mut egui::Ui, s: &DetailSpec) {
    let pal = theme::pal(ui.ctx());
    let g = &s.lug;
    let half = g.width_mm / 2.0;
    let centre = (g.edge_mm * 1.6).max(g.width_mm);
    let (p, at, scale) = canvas(ui, centre + g.edge_mm, g.width_mm);
    let line = Stroke::new(1.5_f32, pal.text);
    // Top edge, end arc of radius e about the hole (clipped to the width), bottom edge.
    let mut points = vec![at(0.0, 0.0)];
    for i in 0..=48 {
        let a = std::f64::consts::PI * (f64::from(i) / 48.0 - 0.5);
        let (x, y) = (g.edge_mm * a.cos(), half + g.edge_mm * a.sin());
        points.push(at(centre + x, y.clamp(0.0, g.width_mm)));
    }
    points.push(at(0.0, g.width_mm));
    points.push(at(0.0, 0.0));
    p.add(egui::Shape::line(points, line));
    let hole = at(centre, half);
    let radius = g.diameter_mm as f32 / 2.0 * scale;
    p.circle_stroke(hole, radius, Stroke::new(1.5_f32, pal.accent));
    label(
        &p,
        hole + vec2(0.0, radius + 4.0),
        Align2::CENTER_TOP,
        "D",
        pal.dim,
    );
    p.line_segment(
        [hole, at(centre + g.edge_mm, half)],
        Stroke::new(1.0_f32, pal.dim),
    );
    label(
        &p,
        at(centre + g.edge_mm * 0.75, half),
        Align2::CENTER_BOTTOM,
        "e",
        pal.dim,
    );
    label(
        &p,
        at(0.0, half) - vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        "w",
        pal.dim,
    );
    let tip = at(centre + g.edge_mm, half);
    p.arrow(tip, vec2(30.0, 0.0), Stroke::new(1.5_f32, pal.warn));
    label(
        &p,
        tip + vec2(16.0, -6.0),
        Align2::CENTER_BOTTOM,
        "P",
        pal.warn,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_check_has_a_result_and_an_explanation() {
        let s = DetailSpec::default();
        for i in 0..CHECKS.len() {
            assert!(!result_of(i, &s).unwrap().modes.is_empty());
            assert!(!explain(i).0.is_empty());
        }
        assert!((round3(34_688.0) - 34_700.0).abs() < 1e-6);
    }
}
