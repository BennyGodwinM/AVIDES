//! Loads and structures tab: the V-n diagram (maneuver polygon, gust lines, VA/VB/VC/VD, limit
//! and ultimate load factors), the first-pass structures result (wing box cap area, bending
//! material, fuselage shell) and a compact subsystems summary (fuel CG travel, electrical and
//! hydraulic peak, thermal heat load).
//!
//! Everything is report-only and closed form (microseconds), so it is recomputed only when the
//! tables or the sized design point change and is cached on that key; there is no worker thread.
//! The only edit this tab makes is the one-click starter `[loads]` table of the empty state.

use crate::{theme, Ctx};
use acd_core::aeroelastics::{AeroelasticsResult, AeroelasticsSpec};
use acd_core::loads::{LoadCategory, LoadsSpec, VnDiagram};
use acd_core::solve::Solution;
use acd_core::structures::{StructuresResult, StructuresSpec};
use acd_core::subsystems::{Sizing, SubsystemsReport};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{HLine, Line, LineStyle, PlotPoint, PlotPoints, Text, VLine};

/// What the tab asks the app to change in the project.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Add this `[loads]` table.
    AddLoads(Box<LoadsSpec>),
    /// Add an empty (all defaults) `[structures]` table.
    AddStructures,
    /// Add this `[aeroelastics]` table.
    AddAeroelastics(Box<AeroelasticsSpec>),
    /// Remove the `[aeroelastics]` table.
    RemoveAeroelastics,
}

/// Everything the tab shows, computed from the project and the sized design point.
pub struct Computed {
    pub w0_kg: f64,
    pub wing_area_m2: f64,
    pub vn: Option<Result<VnDiagram, String>>,
    pub structures: Option<Result<StructuresResult, String>>,
    pub subsystems: Option<Result<SubsystemsReport, String>>,
    pub aeroelastics: Option<Result<AeroelasticsResult, String>>,
    /// Why nothing could be computed (no feasible design point).
    pub no_design: bool,
}

/// Compute the three results. Each is `None` when its table is absent.
pub fn compute(p: &Project, sol: Option<&Solution>) -> Computed {
    let design = sol.and_then(|s| s.design.as_ref());
    let (w0_kg, s_m2) = design.map_or((0.0, 0.0), |d| (d.sized.w0, d.wing_area));
    let vn = match (&p.loads, design) {
        (Some(l), Some(_)) => Some(l.vn(
            w0_kg * acd_core::atmosphere::G0,
            s_m2,
            p.aero.cl_max_clean,
            0.8,
        )),
        _ => None,
    };
    let structures = match (&p.structures, design) {
        (Some(st), Some(_)) => {
            // Limit load factor from the V-n diagram when [structures] gives none.
            let n_loads = match (&vn, st.n_limit) {
                (Some(Ok(v)), None) => Some(v.n_limit_pos),
                _ => None,
            };
            Some(st.size(w0_kg, s_m2, n_loads))
        }
        _ => None,
    };
    let subsystems = p.subsystems.as_ref().map(|ss| {
        ss.report(Sizing {
            w0_kg: design.map(|d| d.sized.w0),
            fuel_kg: design.map(|d| d.sized.fuel),
        })
    });
    let aeroelastics = match (&p.aeroelastics, design) {
        (Some(a), Some(_)) => {
            let vd = match &vn {
                Some(Ok(v)) => Some(v.vd),
                _ => None,
            };
            Some(a.evaluate(w0_kg, s_m2, vd))
        }
        _ => None,
    };
    Computed {
        w0_kg,
        wing_area_m2: s_m2,
        vn,
        structures,
        subsystems,
        aeroelastics,
        no_design: design.is_none(),
    }
}

/// A starter `[loads]` table sized to the design: design cruise speed from FAR 23.335(a),
/// `VC >= 33 sqrt(W/S)` knots with `W/S` in lb/ft2, and the category from [`starter_category`].
pub fn starter_loads(p: &Project, sol: Option<&Solution>) -> LoadsSpec {
    let ws_pa = sol.and_then(|s| s.design.as_ref()).map_or(1800.0, |d| {
        d.sized.w0 * acd_core::atmosphere::G0 / d.wing_area
    });
    let ws_psf = ws_pa * 0.092_903_04 / 4.448_221_615_260_5;
    let vc_kt = 33.0 * ws_psf.max(1.0).sqrt();
    let vc = (vc_kt * 1852.0 / 3600.0 * 10.0).round() / 10.0;
    LoadsSpec {
        category: starter_category(p),
        vc_eas_ms: Some(vc),
        ..LoadsSpec::default()
    }
}

/// The load category from what the project says it is: the class of a new project, else the
/// `[stability]` tail class. Failing both, from the propulsion type.
fn starter_category(p: &Project) -> LoadCategory {
    use acd_core::stability::TailClass;
    let draft = p.draft.as_ref().map(|d| d.class.as_str());
    let tail = p.stability.as_ref().map(|s| s.class);
    match (draft, tail) {
        (Some("fighter" | "trainer"), _) => LoadCategory::Fighter,
        (Some("bomber"), _) => LoadCategory::TacticalBomber,
        (Some("transport" | "patrol"), _) => LoadCategory::Transport,
        (None, Some(TailClass::JetFighter | TailClass::JetTrainer)) => LoadCategory::Fighter,
        _ if p.propulsion.is_propeller() => LoadCategory::GaNormal,
        _ => LoadCategory::Transport,
    }
}

#[derive(Default)]
pub struct State {
    key: String,
    cache: Option<Computed>,
}

fn cache_key(p: &Project, sol: Option<&Solution>) -> String {
    let d = sol.and_then(|s| s.design.as_ref());
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{}|{:?}",
        p.loads,
        p.structures,
        p.subsystems,
        d.map(|d| (d.sized.w0, d.wing_area, d.sized.fuel)),
        p.propulsion.is_propeller(),
        p.aero.cl_max_clean,
        p.aeroelastics
    )
}

fn card(ui: &mut egui::Ui, title: &str, f: impl FnOnce(&mut egui::Ui)) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, title);
        ui.add_space(2.0);
        f(ui);
    });
}

fn stat(ui: &mut egui::Ui, label: &str, value: String, tip: &str) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).small().weak());
        ui.label(RichText::new(value).strong().size(16.0))
            .on_hover_text(tip);
    });
    ui.add_space(12.0);
}

fn error_line(ui: &mut egui::Ui, e: &str) {
    ui.label(RichText::new(e).color(theme::pal(ui.ctx()).bad));
}

fn note_lines(ui: &mut egui::Ui, notes: &[String]) {
    for n in notes {
        ui.label(RichText::new(n).small().weak());
    }
}

/// Show the tab. Returns a project change the app should apply.
pub fn show(state: &mut State, ui: &mut egui::Ui, c: &Ctx) -> Option<Action> {
    let key = cache_key(c.project, c.solution);
    if state.cache.is_none() || state.key != key {
        state.cache = Some(compute(c.project, c.solution));
        state.key = key;
    }
    let comp = state.cache.as_ref().expect("computed above");
    let mut action = None;

    if c.project.loads.is_none() {
        empty_state(ui, c, &mut action);
        return action;
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        theme::caption(
            ui,
            "Flight envelope at the sized design point: the load factor the airframe may see at each equivalent airspeed. Report only; nothing here changes the sizing.",
            "loads.vn",
        );
        ui.add_space(4.0);
        if comp.no_design {
            error_line(ui, "No feasible design point, so there is no weight or wing area to compute loads for. Fix the constraints first.");
            return;
        }
        let wide = ui.available_width() > 960.0;
        if wide {
            let total = ui.available_width();
            let left_w = (total * 0.58).floor();
            let right_w = total - left_w - 14.0;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(left_w);
                        vn_section(ui, c, comp);
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(right_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(right_w);
                        side_sections(ui, c, comp, &mut action);
                    },
                );
            });
        } else {
            vn_section(ui, c, comp);
            ui.add_space(8.0);
            side_sections(ui, c, comp, &mut action);
        }
    });
    action
}

fn empty_state(ui: &mut egui::Ui, c: &Ctx, action: &mut Option<Action>) {
    let p = theme::pal(ui.ctx());
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(560.0);
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("No flight loads yet").size(20.0).strong());
            ui.add_space(4.0);
            ui.label(
                RichText::new("Add a [loads] table to see the V-n diagram of the sized design: maneuver envelope, gust lines, the speeds VA, VB, VC and VD, and the limit and ultimate load factors. With a [structures] table you also get the wing box and fuselage shell material, and with [subsystems] the fuel CG travel, power and heat budgets. Divergence and flutter (aeroelastics) appear beside the diagram once the loads table exists.")
                    .color(p.dim),
            );
            ui.add_space(10.0);
            let starter = starter_loads(c.project, c.solution);
            let vc = starter.vc_eas_ms.unwrap_or(0.0);
            let (v, u) = c.units.show(Dim::Speed, vc);
            if ui
                .add(egui::Button::new(RichText::new("Load example structural loads values").strong()).fill(p.accent.gamma_multiply(0.35)))
                .on_hover_text("Adds [loads] with the category and a design cruise speed taken from the sized wing loading. You can edit both in the project file.")
                .clicked()
            {
                *action = Some(Action::AddLoads(Box::new(starter.clone())));
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Example values: category {}, design cruise {v:.0} {u} EAS (FAR 23.335(a): 33 sqrt(W/S) kt). Everything else uses defaults.",
                    category_label(starter.category)
                ))
                .small()
                .weak(),
            );
            ui.add_space(2.0);
            crate::help::tip(ui, "loads.vn");
        });
    });
}

fn category_label(c: LoadCategory) -> &'static str {
    match c {
        LoadCategory::GaNormal => "ga_normal",
        LoadCategory::GaUtility => "ga_utility",
        LoadCategory::GaAerobatic => "ga_aerobatic",
        LoadCategory::Transport => "transport",
        LoadCategory::StrategicBomber => "strategic_bomber",
        LoadCategory::TacticalBomber => "tactical_bomber",
        LoadCategory::Fighter => "fighter",
    }
}

fn spd(units: UnitSystem, si: f64) -> String {
    let (v, u) = units.show(Dim::Speed, si);
    format!("{v:.0} {u}")
}

fn vn_section(ui: &mut egui::Ui, c: &Ctx, comp: &Computed) {
    let p = theme::pal(ui.ctx());
    match &comp.vn {
        Some(Err(e)) => {
            card(ui, "V-n diagram", |ui| error_line(ui, e));
        }
        Some(Ok(v)) => {
            card(ui, "V-n diagram", |ui| {
                ui.horizontal_wrapped(|ui| {
                    stat(
                        ui,
                        "Limit +",
                        format!("{:+.2} g", v.n_limit_pos),
                        &format!(
                            "Positive limit load factor, set by the {} condition.",
                            v.positive_driver
                        ),
                    );
                    stat(
                        ui,
                        "Limit -",
                        format!("{:+.2} g", v.n_limit_neg),
                        &format!(
                            "Negative limit load factor, set by the {} condition.",
                            v.negative_driver
                        ),
                    );
                    stat(
                        ui,
                        "Ultimate +",
                        format!("{:+.2} g", v.n_ultimate_pos),
                        "Limit times the 1.5 ultimate factor.",
                    );
                    stat(
                        ui,
                        "Ultimate -",
                        format!("{:+.2} g", v.n_ultimate_neg),
                        "Negative limit times the 1.5 ultimate factor.",
                    );
                    stat(
                        ui,
                        "VA",
                        spd(c.units, v.va),
                        "Maneuvering speed: the positive stall line meets the maneuver limit.",
                    );
                    stat(ui, "VC", spd(c.units, v.vc), "Design cruise speed (EAS).");
                    stat(ui, "VD", spd(c.units, v.vd), "Design dive speed (EAS).");
                    stat(
                        ui,
                        "W/S",
                        {
                            let (x, u) = c.units.show(Dim::WingLoading, v.wing_loading);
                            format!("{x:.0} {u}")
                        },
                        "Wing loading at the sized takeoff weight.",
                    );
                });
                ui.add_space(4.0);
                legend(ui, c);
                vn_plot(ui, c, v);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "W0 = {}, S = {}. Positive limit set by {}, negative by {}. Gust alleviation Kg = {:.2} (mu = {:.1}); gust increment at VB / VC / VD = {:.2} / {:.2} / {:.2} g.",
                        mass(c.units, comp.w0_kg), {
                            let (a, u) = c.units.show(Dim::Area, comp.wing_area_m2);
                            format!("{a:.1} {u}")
                        },
                        v.positive_driver, v.negative_driver, v.kg, v.mass_ratio,
                        v.dn_gust[0], v.dn_gust[1], v.dn_gust[2]
                    ))
                    .small()
                    .color(p.dim),
                );
                note_lines(ui, &v.notes);
            });
        }
        None => {}
    }
}

/// One-line colour key above the plot (a plot legend would cover the envelope).
fn legend(ui: &mut egui::Ui, _c: &Ctx) {
    let p = theme::pal(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        for (label, col) in [
            ("Maneuver envelope", p.accent),
            ("Gust lines (dashed)", theme::series_color(2)),
            ("Limit", p.warn),
            ("Ultimate (dashed)", p.bad),
        ] {
            ui.label(RichText::new("\u{25A0}").color(col));
            ui.label(RichText::new(label).small().color(p.dim));
            ui.add_space(8.0);
        }
    });
}

fn vn_plot(ui: &mut egui::Ui, c: &Ctx, v: &VnDiagram) {
    let p = theme::pal(ui.ctx());
    let (k, uname) = {
        let (k, u) = c.units.show(Dim::Speed, 1.0);
        (k, u)
    };
    let pts = |l: &[acd_core::loads::VnPoint]| -> Vec<[f64; 2]> {
        l.iter().map(|q| [q.v * k, q.n]).collect()
    };
    let gust_col = theme::series_color(2);
    let ult_col = p.bad;
    let lim_col = p.warn;
    let ymin = v.n_ultimate_neg.min(v.n_limit_neg) - 0.6;
    let ymax = v.n_ultimate_pos.max(v.n_limit_pos) + 0.6;
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("loads_vn")
            .height(380.0)
            .x_axis_label(format!("Equivalent airspeed ({uname})"))
            .y_axis_label("Load factor n (g)")
            .include_x(0.0)
            .include_x(v.vd * k * 1.06)
            .include_y(ymin)
            .include_y(ymax)
            .label_formatter(move |name, pt| {
                let head = if name.is_empty() {
                    String::new()
                } else {
                    format!("{name}\n")
                };
                format!("{head}V = {:.1} {uname} EAS\nn = {:.2} g", pt.x, pt.y)
            })
            .show(ui, |pu| {
                crate::touch::plot_pan(pu);
                theme::concave_polygon(
                    pu,
                    "Maneuver envelope",
                    pts(&v.maneuver),
                    p.accent.gamma_multiply(0.18),
                    egui::Stroke::new(2.0_f32, p.accent),
                );
                pu.line(
                    Line::new("Gust +", PlotPoints::from(pts(&v.gust_up)))
                        .color(gust_col)
                        .width(1.5_f32)
                        .style(LineStyle::dashed_loose()),
                );
                pu.line(
                    Line::new("Gust -", PlotPoints::from(pts(&v.gust_down)))
                        .color(gust_col)
                        .width(1.5_f32)
                        .style(LineStyle::dashed_loose()),
                );
                for (name, n, col, style) in [
                    ("Limit", v.n_limit_pos, lim_col, LineStyle::Solid),
                    ("", v.n_limit_neg, lim_col, LineStyle::Solid),
                    (
                        "Ultimate",
                        v.n_ultimate_pos,
                        ult_col,
                        LineStyle::dashed_dense(),
                    ),
                    ("", v.n_ultimate_neg, ult_col, LineStyle::dashed_dense()),
                ] {
                    let mut h = HLine::new(name, n)
                        .color(col.gamma_multiply(0.8))
                        .width(1.0_f32)
                        .style(style);
                    if name.is_empty() {
                        h = h.allow_hover(true);
                    }
                    pu.hline(h);
                }
                pu.hline(HLine::new("", 0.0).color(p.border).width(1.0_f32));
                for (label, speed) in [("VA", v.va), ("VB", v.vb), ("VC", v.vc), ("VD", v.vd)] {
                    let x = speed * k;
                    pu.vline(
                        VLine::new(format!("{label} = {x:.0} {uname}"), x)
                            .color(p.dim.gamma_multiply(0.6))
                            .width(1.0_f32)
                            .style(LineStyle::dashed_dense()),
                    );
                    pu.text(
                        Text::new(
                            "",
                            PlotPoint::new(x, ymin + 0.25),
                            RichText::new(label).strong().color(p.dim),
                        )
                        .anchor(egui::Align2::CENTER_BOTTOM),
                    );
                }
                pu.points(
                    egui_plot::Points::new(
                        "",
                        PlotPoints::from(vec![
                            [v.va * k, v.n_max],
                            [
                                v.vc * k,
                                v.maneuver
                                    .iter()
                                    .map(|q| q.n)
                                    .fold(f64::MIN, f64::max)
                                    .min(v.n_max),
                            ],
                        ]),
                    )
                    .radius(4.0_f32)
                    .color(p.accent),
                );
            });
    });
    let _ = Color32::TRANSPARENT;
}

fn side_sections(ui: &mut egui::Ui, c: &Ctx, comp: &Computed, action: &mut Option<Action>) {
    // Structures.
    match &comp.structures {
        Some(Err(e)) => card(ui, "Structures", |ui| error_line(ui, e)),
        Some(Ok(r)) => card(ui, "Structures", |ui| structures_body(ui, c, comp, r)),
        None => card(ui, "Structures", |ui| {
            ui.label(
                RichText::new("Add a [structures] table to size the wing box bending material and the fuselage shell from the limit load above.")
                    .small()
                    .weak(),
            );
            ui.add_space(4.0);
            if ui
                .button("Add [structures] with defaults")
                .on_hover_text("Adds an empty [structures] table; every field has a default.")
                .clicked()
            {
                *action = Some(Action::AddStructures);
            }
        }),
    }
    ui.add_space(8.0);
    // Subsystems.
    match &comp.subsystems {
        Some(Err(e)) => card(ui, "Subsystems", |ui| error_line(ui, e)),
        Some(Ok(r)) => card(ui, "Subsystems", |ui| subsystems_body(ui, r)),
        None => card(ui, "Subsystems", |ui| {
            ui.label(
                RichText::new("Add a [subsystems] table (fuel, electrical, hydraulics, thermal) for the fuel CG travel, power peaks and heat load. See examples/subsystems_light_twin.toml.")
                    .small()
                    .weak(),
            );
        }),
    }
    ui.add_space(8.0);
    aeroelastics_card(ui, c, comp, action);
}

/// Starter `[aeroelastics]`: `examples/aeroelastics_light.toml`.
pub fn starter_aeroelastics() -> AeroelasticsSpec {
    Project::from_toml(include_str!("../../../examples/aeroelastics_light.toml"))
        .expect("bundled example is valid")
        .aeroelastics
        .expect("example has [aeroelastics]")
}

fn aeroelastics_card(ui: &mut egui::Ui, c: &Ctx, comp: &Computed, action: &mut Option<Action>) {
    card(ui, "Aeroelastics (first look)", |ui| {
        let p = theme::pal(ui.ctx());
        if c.project.aeroelastics.is_none() {
            ui.label(
                RichText::new("Wing divergence and flutter-speed margin against the dive speed VD, from the first torsion frequency and a typical section. A first look, not an aeroelastic analysis.")
                    .small()
                    .weak(),
            );
            ui.add_space(4.0);
            if crate::controls::button(
                ui,
                "Load example aeroelastics values",
                crate::controls::Kind::Primary,
            )
            .clicked()
            {
                *action = Some(Action::AddAeroelastics(Box::new(starter_aeroelastics())));
            }
            ui.add_space(2.0);
            ui.label(RichText::new("Example values: examples/aeroelastics_light.toml; every number is an example, not from a real aircraft (replace with ground vibration or FE values). Edit the inputs in the Editor tab.").small().weak());
            return;
        }
        match &comp.aeroelastics {
            Some(Err(e)) => error_line(ui, e),
            None => {
                ui.label(
                    RichText::new("No feasible design point, so no aeroelastics yet.").color(p.dim),
                );
            }
            Some(Ok(r)) => {
                ui.label(
                    RichText::new(format!(
                        "Dive speed VD {} EAS, required {} EAS. Span {:.2} m, root chord {:.2} m, tip chord {:.2} m.",
                        spd(c.units, r.vd_eas_ms),
                        spd(c.units, r.required_eas_ms),
                        r.span_m,
                        r.root_chord_m,
                        r.tip_chord_m
                    ))
                    .small()
                    .weak(),
                );
                ui.add_space(4.0);
                let verdict = |ui: &mut egui::Ui, name: &str, ok: Option<bool>, text: String| {
                    ui.horizontal(|ui| {
                        match ok {
                            Some(true) => crate::controls::badge(ui, "ok", p.good),
                            Some(false) => crate::controls::badge(ui, "below requirement", p.bad),
                            None => crate::controls::badge(ui, "n/a", p.dim),
                        }
                        ui.label(RichText::new(name).strong());
                        ui.label(text);
                    });
                };
                if let Some(d) = &r.divergence {
                    verdict(
                        ui,
                        "Divergence",
                        Some(d.meets_requirement),
                        format!(
                            "{} EAS = {:.2} x VD (q = {:.0} Pa)",
                            spd(c.units, d.v_divergence_eas_ms),
                            d.ratio_to_vd,
                            d.q_divergence_pa
                        ),
                    );
                } else {
                    ui.label(
                        RichText::new(
                            "Divergence needs ea_offset_chords and radius_of_gyration_chords.",
                        )
                        .small()
                        .weak(),
                    );
                }
                if let Some(f) = &r.flutter {
                    let t = match (f.v_flutter_eas_ms, f.ratio_to_vd) {
                        (Some(v), Some(x)) => format!("{} EAS = {:.2} x VD (index {:.2}, needs {:.2})", spd(c.units, v), x, f.fsi_given.unwrap_or(f64::NAN), f.fsi_required),
                        _ => format!("needs a flutter speed index of {:.2} or more (mass ratio {:.0}); give flutter_speed_index to check", f.fsi_required, f.mass_ratio_at_sea_level),
                    };
                    verdict(ui, "Flutter", f.meets_requirement, t);
                }
                if let Some(x) = r.frequency_ratio_bending_to_torsion {
                    ui.label(
                        RichText::new(format!("Bending to torsion frequency ratio {x:.2}"))
                            .small()
                            .weak(),
                    );
                }
                if let Some(e) = &r.external {
                    ui.label(
                        RichText::new(format!(
                            "External solver ({}): flutter {}, divergence {}",
                            e.source,
                            e.v_flutter_eas_ms.map_or("n/a".into(), |v| spd(c.units, v)),
                            e.v_divergence_eas_ms
                                .map_or("n/a".into(), |v| spd(c.units, v))
                        ))
                        .small()
                        .weak(),
                    );
                }
                note_lines(ui, &r.notes);
            }
        }
        ui.add_space(4.0);
        if crate::controls::button(ui, "Remove section", crate::controls::Kind::Danger).clicked() {
            *action = Some(Action::RemoveAeroelastics);
        }
    });
}

fn structures_body(ui: &mut egui::Ui, c: &Ctx, comp: &Computed, r: &StructuresResult) {
    let w = &r.wing;
    ui.horizontal_wrapped(|ui| {
        stat(
            ui,
            "Root cap area",
            c.units.fmt(Dim::SmallArea, w.root_cap_area_m2),
            "Required area of each spar cap at the wing root, at ultimate load.",
        );
        stat(
            ui,
            "Bending material",
            mass(c.units, w.bending_material_kg),
            "Cap material of both caps on both sides of the wing box.",
        );
        stat(
            ui,
            "Wing box",
            mass(c.units, w.box_kg),
            "Bending material times the non-optimum factor.",
        );
        if let Some(f) = &r.fuselage {
            let thickness = match c.units {
                UnitSystem::Si => format!("{:.2} mm", f.t_used_mm),
                UnitSystem::Imperial => format!("{:.3} in", f.t_used_mm / 25.4),
            };
            stat(
                ui,
                "Fuselage shell",
                mass(c.units, f.shell_kg),
                &format!("Skin thickness {thickness}, governed by {}.", f.governs),
            );
        }
    });
    let pct = if comp.w0_kg > 0.0 {
        100.0 * r.total_kg / comp.w0_kg
    } else {
        0.0
    };
    ui.label(
        RichText::new(format!(
            "Total {} ({pct:.1} % of W0) at limit n = {:.2}; span {}, root moment {}.",
            mass(c.units, r.total_kg),
            w.n_limit,
            c.units.fmt(Dim::Length, w.span_m),
            c.units.fmt(Dim::MomentNm, w.root_moment_limit_nm)
        ))
        .small(),
    );
    // Cap area along the span, root to tip.
    if w.stations.len() > 1 {
        let (lk, lu) = c.units.show(Dim::Length, 1.0);
        let (ak, au) = c.units.show(Dim::SmallArea, 1.0);
        let pts: Vec<[f64; 2]> = w
            .stations
            .iter()
            .map(|s| [s.y * lk, s.cap_area_m2 * ak])
            .collect();
        theme::plot_scope(ui, |ui| {
            crate::theme::gplot("loads_cap")
                .height(110.0)
                .x_axis_label(format!("Span station y ({lu})"))
                .y_axis_label(format!("Cap area ({au})"))
                .include_y(0.0)
                .allow_scroll(false)
                .label_formatter(move |_, pt| {
                    format!("y = {:.2} {lu}\ncap area = {:.2} {au}", pt.x, pt.y)
                })
                .show(ui, |pu| {
                    pu.line(
                        Line::new("cap area", PlotPoints::from(pts))
                            .color(theme::pal(pu.ctx()).accent)
                            .width(2.0_f32),
                    );
                });
        });
    }
    note_lines(ui, &r.notes);
}

fn mass(units: UnitSystem, kg: f64) -> String {
    let (v, u) = units.show(Dim::Mass, kg);
    format!("{v:.1} {u}")
}

fn subsystems_body(ui: &mut egui::Ui, r: &SubsystemsReport) {
    let p = theme::pal(ui.ctx());
    if r.fuel.is_none() && r.electrical.is_none() && r.hydraulics.is_none() && r.thermal.is_none() {
        ui.label(
            RichText::new(
                "The [subsystems] table has no fuel, electrical, hydraulics or thermal section.",
            )
            .small()
            .weak(),
        );
        return;
    }
    if let Some(f) = &r.fuel {
        ui.horizontal_wrapped(|ui| {
            stat(
                ui,
                "Fuel CG travel",
                format!("{:.2} to {:.2} m", f.cg_min_m, f.cg_max_m),
                "Fuel centre of gravity from full tanks to the end of the burn (x from the datum).",
            );
            stat(
                ui,
                "Tank volume margin",
                format!("{:.2}x", f.volume_margin),
                "Usable tank volume over the volume the fuel needs; below 1 the fuel does not fit.",
            );
        });
        if f.cg_travel.len() > 1 {
            let pts: Vec<[f64; 2]> = f
                .cg_travel
                .iter()
                .map(|q| [q.burned_fraction * 100.0, q.x_cg_m])
                .collect();
            theme::plot_scope(ui, |ui| {
                crate::theme::gplot("loads_fuel_cg")
                    .height(90.0)
                    .x_axis_label("Fuel burned (%)")
                    .y_axis_label("x CG (m)")
                    .allow_scroll(false)
                    .label_formatter(|_, pt| format!("{:.0} % burned\nx = {:.3} m", pt.x, pt.y))
                    .show(ui, |pu| {
                        pu.line(
                            Line::new("fuel CG", PlotPoints::from(pts))
                                .color(theme::series_color(1))
                                .width(2.0_f32),
                        );
                    });
            });
        }
        if f.volume_margin < 1.0 {
            ui.label(
                RichText::new("Fuel does not fit in the tanks.")
                    .small()
                    .color(p.bad),
            );
        }
    }
    ui.horizontal_wrapped(|ui| {
        if let Some(e) = &r.electrical {
            stat(
                ui,
                "Electrical peak",
                format!("{:.1} kVA", e.peak_va / 1000.0),
                &format!(
                    "Peak load in the {} phase; {} generators of {:.1} kVA installed.",
                    e.peak_phase.label(),
                    e.generators_installed,
                    e.unit_kva
                ),
            );
        }
        if let Some(h) = &r.hydraulics {
            stat(
                ui,
                "Hydraulic peak",
                format!("{:.1} L/min", h.peak_flow_l_min),
                &format!(
                    "Peak flow in the {} phase; shaft power {:.1} kW.",
                    h.peak_phase.label(),
                    h.shaft_kw
                ),
            );
        }
        if let Some(t) = &r.thermal {
            stat(
                ui,
                "Heat load",
                format!("{:.1} kW", t.heat_w / 1000.0),
                &format!("Heat to reject; cooling drag {:.0} N.", t.cooling_drag_n),
            );
        }
    });
    let notes = r
        .fuel
        .iter()
        .flat_map(|f| f.notes.iter())
        .chain(r.electrical.iter().flat_map(|e| e.notes.iter()))
        .chain(r.hydraulics.iter().flat_map(|h| h.notes.iter()))
        .chain(r.thermal.iter().flat_map(|t| t.notes.iter()));
    for n in notes.take(4) {
        ui.label(RichText::new(n).small().weak());
    }
}

/// Apply an [`Action`] to the project; returns the status line.
pub fn apply(project: &mut Project, action: Action) -> String {
    match action {
        Action::AddLoads(spec) => {
            project.loads = Some(*spec);
            "Added a starter [loads] table (save the project to keep it).".into()
        }
        Action::AddAeroelastics(a) => {
            project.aeroelastics = Some(*a);
            "Added a starter [aeroelastics] table (save the project to keep it).".into()
        }
        Action::RemoveAeroelastics => {
            project.aeroelastics = None;
            "Removed the [aeroelastics] table (save the project to keep it).".into()
        }
        Action::AddStructures => {
            project.structures = Some(StructuresSpec::default());
            "Added a [structures] table with defaults (save the project to keep it).".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        Project::from_toml(include_str!("../../../examples/structures_light.toml")).unwrap()
    }

    #[test]
    fn computes_vn_and_structures_for_the_example() {
        let p = project();
        let sol = acd_core::solve(&p);
        let c = compute(&p, Some(&sol));
        let v = c.vn.expect("loads table").expect("vn ok");
        assert!(v.n_limit_pos > 1.0 && v.n_limit_neg < 0.0);
        assert!(v.va < v.vc && v.vc < v.vd);
        let s = c.structures.expect("structures table").expect("sized");
        assert!(s.total_kg > 0.0 && s.wing.root_cap_area_m2 > 0.0);
        assert!(c.subsystems.is_none());
    }

    #[test]
    fn empty_without_tables_and_starter_is_valid() {
        let mut p = project();
        p.loads = None;
        p.structures = None;
        let sol = acd_core::solve(&p);
        let c = compute(&p, Some(&sol));
        assert!(c.vn.is_none() && c.structures.is_none() && c.subsystems.is_none());
        let spec = starter_loads(&p, Some(&sol));
        spec.check().expect("starter is valid");
        let msg = apply(&mut p, Action::AddLoads(Box::new(spec)));
        assert!(msg.contains("[loads]"));
        let c = compute(&p, Some(&sol));
        assert!(matches!(c.vn, Some(Ok(_))));
        // A [structures] table added afterwards takes its limit load factor from the V-n diagram.
        apply(&mut p, Action::AddStructures);
        let c = compute(&p, Some(&sol));
        assert!(matches!(c.structures, Some(Ok(_))));
    }

    #[test]
    fn subsystems_summary_when_table_exists() {
        let p = Project::from_toml(include_str!("../../../examples/subsystems_light_twin.toml"))
            .unwrap();
        let sol = acd_core::solve(&p);
        let c = compute(&p, Some(&sol));
        let r = c.subsystems.expect("table").expect("report");
        assert!(r.fuel.is_some() || r.electrical.is_some());
    }

    #[test]
    fn no_design_point_is_reported_not_panicked() {
        let p = project();
        let c = compute(&p, None);
        assert!(c.no_design && c.vn.is_none());
    }
}

#[cfg(test)]
mod aeroelastics_tests {
    use super::*;

    #[test]
    fn starter_aeroelastics_evaluates_and_actions_round_trip() {
        let mut p =
            Project::from_toml(include_str!("../../../examples/aeroelastics_light.toml")).unwrap();
        let sol = acd_core::solve(&p);
        let comp = compute(&p, Some(&sol));
        assert!(
            matches!(comp.aeroelastics, Some(Ok(_))),
            "{:?}",
            comp.aeroelastics
                .as_ref()
                .map(|r| r.as_ref().err().cloned())
        );
        apply(&mut p, Action::RemoveAeroelastics);
        assert!(p.aeroelastics.is_none());
        apply(
            &mut p,
            Action::AddAeroelastics(Box::new(starter_aeroelastics())),
        );
        assert!(p.aeroelastics.is_some());
    }

    #[test]
    fn starter_category_follows_the_aircraft_class() {
        let cat = |text| starter_loads(&Project::from_toml(text).unwrap(), None).category;
        assert_eq!(
            cat(include_str!("../../../examples/fighter.toml")),
            LoadCategory::Fighter
        );
        assert_eq!(
            cat(include_str!("../../../examples/class_transport.toml")),
            LoadCategory::Transport
        );
        assert_eq!(
            cat(include_str!("../../../examples/class_light.toml")),
            LoadCategory::GaNormal
        );
    }
}
