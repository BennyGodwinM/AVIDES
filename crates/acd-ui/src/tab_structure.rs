//! Structural sizing tab: wing box gauges along the span and the margin of safety of every
//! failure mode at a station, plus the fuselage shell result. All arithmetic is
//! `acd_core::structures`; this file only shows it and edits the `[structures]` table.

use crate::controls::{self, Kind};
use crate::{theme, Ctx};
use acd_core::structures::{Check, StructuresResult, StructuresSpec, WingStation};
use acd_core::units::{Dim, UnitSystem};
use acd_core::Project;
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, PlotPoints, VLine};

const PSI_PER_MPA: f64 = 145.037_737_7;
const MM_PER_IN: f64 = 25.4;

/// What the tab asks the app to change in the project.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Replace the `[structures]` table (and add the starter `[loads]` one if given).
    Set(Box<StructuresSpec>, Option<Box<acd_core::loads::LoadsSpec>>),
}

#[derive(Default)]
pub struct State {
    key: String,
    cache: Option<Result<Sized, String>>,
    /// Station whose margins are listed, and the selected check (part, row).
    station: usize,
    check: Option<(usize, usize)>,
}

struct Sized {
    w0_kg: f64,
    result: StructuresResult,
    /// The limit load factor came from the V-n diagram, not `[structures] n_limit`.
    n_from_loads: bool,
}

fn compute(p: &Project, w0_kg: f64, s_m2: f64) -> Result<Sized, String> {
    let st = p.structures.as_ref().ok_or("no [structures] table")?;
    let n_loads = match (&p.loads, st.n_limit) {
        (Some(l), None) => Some(
            l.vn(
                w0_kg * acd_core::atmosphere::G0,
                s_m2,
                p.aero.cl_max_clean,
                0.8,
            )?
            .n_limit_pos,
        ),
        _ => None,
    };
    Ok(Sized {
        w0_kg,
        result: st.size(w0_kg, s_m2, n_loads)?,
        n_from_loads: n_loads.is_some(),
    })
}

/// The table a first visit starts from: buckling and torsion on, so every part has a check.
pub fn starter_spec() -> StructuresSpec {
    StructuresSpec {
        buckling: true,
        torsion: true,
        ..StructuresSpec::default()
    }
}

/// The starting inputs, taking the wing planform from `[stability]` when the project has one.
fn starter_for(p: &Project) -> StructuresSpec {
    let mut spec = starter_spec();
    if let Some(st) = &p.stability {
        spec.aspect_ratio = st.aspect_ratio;
        spec.taper_ratio = st.taper;
        spec.sweep_qc_deg = st.sweep_quarter_deg;
    }
    spec
}

/// A moment for a stat card: millions are spelled out so the value fits on one line.
fn moment_text(units: UnitSystem, nm: f64) -> String {
    let (v, unit) = units.show(Dim::MomentNm, nm);
    if v.abs() >= 1.0e6 {
        format!("{:.2} million {unit}", v / 1.0e6)
    } else {
        format!("{v:.0} {unit}")
    }
}

pub fn show(state: &mut State, ui: &mut egui::Ui, c: &Ctx) -> Option<Action> {
    let Some(design) = c.solution.and_then(|s| s.design.as_ref()) else {
        ui.label("Structural sizing needs a feasible design point. Fix the constraints first.");
        return None;
    };
    let Some(spec) = c.project.structures.clone() else {
        return empty_state(ui, c);
    };
    let key = format!(
        "{:?}|{:?}|{}|{}|{}",
        spec, c.project.loads, design.sized.w0, design.wing_area, c.project.aero.cl_max_clean
    );
    if state.cache.is_none() || state.key != key {
        state.cache = Some(compute(c.project, design.sized.w0, design.wing_area));
        state.key = key;
    }

    let mut edited = spec.clone();
    let wide = ui.available_width() > 820.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            theme::caption(
                ui,
                "Wing box sized station by station at the design point: each cover and web is as thick as its most demanding failure mode asks.",
                "loads.structures",
            );
            ui.add_space(6.0);
            if wide {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(300.0);
                        inputs(ui, c, &mut edited);
                    });
                    ui.add_space(8.0);
                    ui.vertical(|ui| results(state, ui, c, &spec));
                });
            } else {
                results(state, ui, c, &spec);
                ui.add_space(8.0);
                inputs(ui, c, &mut edited);
            }
        });
    (edited != spec).then(|| Action::Set(Box::new(edited), None))
}

fn empty_state(ui: &mut egui::Ui, c: &Ctx) -> Option<Action> {
    let mut action = None;
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(520.0);
        theme::card(ui, "", |ui| {
            ui.label(RichText::new("No structure sized yet").size(20.0).strong());
            ui.label(
                "Size the wing box covers and spar webs along the span, see which failure mode sets each one, and get the fuselage shell gauge if the fuselage size is set. Every input has a starting value you can change.",
            );
            ui.add_space(8.0);
            if controls::button(ui, "Start structural sizing", Kind::Primary).clicked() {
                let mut spec = starter_for(c.project);
                let loads = c
                    .project
                    .loads
                    .is_none()
                    .then(|| Box::new(crate::tab_loads::starter_loads(c.project, c.solution)));
                if c.project.loads.as_ref().is_some_and(|l| l.vc_eas_ms.is_none()) {
                    spec.n_limit = Some(2.5);
                }
                action = Some(Action::Set(Box::new(spec), loads));
            }
            if c.project.loads.is_none() {
                ui.label(
                    RichText::new("This also adds starting flight loads, which set the limit load factor.")
                        .small()
                        .weak(),
                );
            }
        });
    });
    action
}

/// A labelled number row, shown in `factor` units per stored unit.
fn row(ui: &mut egui::Ui, label: &str, value: &mut f64, factor: f64, unit: &str, tip: &str) {
    ui.horizontal(|ui| {
        ui.label(label).on_hover_text(tip);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut shown = *value * factor;
            if controls::num_field(ui, &mut shown, unit, 0.0..=1.0e9).changed() && shown >= 0.0 {
                *value = shown / factor;
            }
        });
    });
}

/// A switch for an optional limit, with its number when on.
#[allow(clippy::too_many_arguments)]
fn optional(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<f64>,
    start: f64,
    factor: f64,
    unit: &str,
    tip: &str,
) {
    let mut on = value.is_some();
    ui.horizontal(|ui| {
        if controls::switch(ui, &mut on).changed() {
            *value = on.then_some(start);
        }
        ui.label(label).on_hover_text(tip);
    });
    if let Some(v) = value {
        let mut x = *v;
        row(ui, "", &mut x, factor, unit, tip);
        // Zero is not a valid limit: keep the last good value while a new one is typed.
        if x > 0.0 {
            *v = x;
        }
    }
}

fn flag(ui: &mut egui::Ui, label: &str, value: &mut bool, tip: &str) {
    ui.horizontal(|ui| {
        controls::switch(ui, value);
        ui.label(label).on_hover_text(tip);
    });
}

/// Units for stress, gauge and length in the chosen system: factor from MPa, mm and m.
struct U {
    stress: (f64, &'static str),
    gauge: (f64, &'static str),
    length: (f64, &'static str),
}

fn units(u: UnitSystem) -> U {
    match u {
        UnitSystem::Si => U {
            stress: (1.0, "MPa"),
            gauge: (1.0, "mm"),
            length: (1.0, "m"),
        },
        UnitSystem::Imperial => U {
            stress: (PSI_PER_MPA / 1000.0, "ksi"),
            gauge: (1.0 / MM_PER_IN, "in"),
            length: (u.show(Dim::Length, 1.0).0, "ft"),
        },
    }
}

fn inputs(ui: &mut egui::Ui, c: &Ctx, s: &mut StructuresSpec) {
    let u = units(c.units);
    let (mk, mu) = c.units.show(Dim::Mass, 1.0);
    let (dk, du) = c.units.show(Dim::Density, 1.0);
    theme::card(ui, "Load case", |ui| {
        optional(
            ui,
            "Set limit load factor",
            &mut s.n_limit,
            2.5,
            1.0,
            "g",
            "Off: the positive limit of the V-n diagram on the Loads tab, gusts included.",
        );
        row(
            ui,
            "Ultimate factor",
            &mut s.ultimate_factor,
            1.0,
            "",
            "Ultimate load is limit load times this (14 CFR 25.303: 1.5).",
        );
        optional(
            ui,
            "Negative case",
            &mut s.n_negative,
            1.0,
            1.0,
            "g",
            "A second bending case at this negative limit factor.",
        );
        row(
            ui,
            "Fuel in the wing",
            &mut s.wing_fuel_kg,
            mk,
            mu,
            "Both sides together. It relieves the bending moment.",
        );
        flag(
            ui,
            "Also check empty tanks",
            &mut s.zero_fuel_case,
            "Size each station for the worse of full and empty wing tanks.",
        );
    });
    ui.add_space(8.0);
    theme::card(ui, "Planform and box", |ui| {
        row(
            ui,
            "Aspect ratio",
            &mut s.aspect_ratio,
            1.0,
            "",
            "Wing span squared over area.",
        );
        row(
            ui,
            "Taper ratio",
            &mut s.taper_ratio,
            1.0,
            "",
            "Tip chord over root chord, 1 or less.",
        );
        row(
            ui,
            "Thickness / chord",
            &mut s.thickness_to_chord,
            1.0,
            "",
            "At the box, constant along the span.",
        );
        row(
            ui,
            "Box width / chord",
            &mut s.box_width_fraction,
            1.0,
            "",
            "Between the spars.",
        );
        row(
            ui,
            "Rib pitch",
            &mut s.rib_pitch_m,
            u.length.0,
            u.length.1,
            "Sets panel and web buckling.",
        );
        row(
            ui,
            "Quarter-chord sweep",
            &mut s.sweep_qc_deg,
            1.0,
            "deg",
            "Enters the torque when torsion is on.",
        );
    });
    ui.add_space(8.0);
    theme::card(ui, "Material and checks", |ui| {
        row(
            ui,
            "Yield strength",
            &mut s.fty_mpa,
            u.stress.0,
            u.stress.1,
            "Tensile yield allowable.",
        );
        row(
            ui,
            "Ultimate strength",
            &mut s.ftu_mpa,
            u.stress.0,
            u.stress.1,
            "Tensile ultimate allowable.",
        );
        row(
            ui,
            "Density",
            &mut s.density_kg_m3,
            dk,
            du,
            "Of the box material.",
        );
        flag(
            ui,
            "Buckling",
            &mut s.buckling,
            "Stiffened upper cover (Torenbeek Eq. 11.71) and web shear buckling.",
        );
        flag(
            ui,
            "Torsion and webs",
            &mut s.torsion,
            "Size the spar webs for shear and the box for torque.",
        );
        optional(
            ui,
            "Fatigue limit, lower cover",
            &mut s.lower_stress_1g_mpa,
            75.0,
            u.stress.0,
            u.stress.1,
            "Largest 1 g tensile stress. Torenbeek Sec. 11.7.1: 75 MPa (10.9 ksi) riveted short-range, 110 MPa (16 ksi) integrally machined long-range.",
        );
        optional(
            ui,
            "Minimum gauge",
            &mut s.wing_min_gauge_mm,
            1.0,
            u.gauge.0,
            u.gauge.1,
            "Smallest smeared cover and web thickness you can build.",
        );
    });
}

fn stat(ui: &mut egui::Ui, title: &str, value: String, sub: &str) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        // The row of cards is a wrapping row; each card stacks its own lines.
        ui.vertical(|ui| {
            ui.set_width(165.0);
            ui.set_min_height(76.0);
            theme::card_title(ui, title);
            ui.label(RichText::new(value).size(22.0));
            ui.label(RichText::new(sub).small().weak());
        });
    });
}

fn results(state: &mut State, ui: &mut egui::Ui, c: &Ctx, spec: &StructuresSpec) {
    let p = theme::pal(ui.ctx());
    let s = match state.cache.as_ref() {
        Some(Ok(s)) => s,
        Some(Err(e)) => {
            theme::card(ui, "Cannot size", |ui| {
                ui.label(RichText::new(e).color(p.bad));
            });
            return;
        }
        None => return,
    };
    let u = units(c.units);
    let w = &s.result.wing;
    let mass = |kg: f64| {
        let (v, unit) = c.units.show(Dim::Mass, kg);
        format!("{v:.0} {unit}")
    };
    let root = &w.stations[0];
    ui.horizontal_wrapped(|ui| {
        stat(
            ui,
            "Root bending moment",
            moment_text(c.units, w.root_moment_limit_nm),
            &format!(
                "limit, n = {:.2}{}",
                w.n_limit,
                if s.n_from_loads { " from V-n" } else { "" }
            ),
        );
        stat(
            ui,
            "Root upper cover",
            format!("{:.3} {}", root.upper_mm * u.gauge.0, u.gauge.1),
            root.upper.first().map_or("", |c| c.mode),
        );
        stat(
            ui,
            "Wing box mass",
            mass(w.box_kg),
            &format!("{:.1} % of takeoff", 100.0 * w.box_kg / s.w0_kg),
        );
        stat(
            ui,
            "Tip deflection",
            format!("{:.2} {}", w.tip_deflection_m * u.length.0, u.length.1),
            "limit load, bending only",
        );
        if let Some(f) = &s.result.fuselage {
            stat(
                ui,
                "Fuselage shell",
                mass(f.shell_kg),
                &format!(
                    "{:.3} {}, {}",
                    f.t_used_mm * u.gauge.0,
                    u.gauge.1,
                    f.governs
                ),
            );
        }
    });
    ui.add_space(8.0);

    state.station = state.station.min(w.stations.len() - 1);
    let semi = w.span_m / 2.0;
    let at = w.stations[state.station].y / semi;
    let mut picked = None;
    theme::card(ui, "Thickness along the span", |ui| {
        let series: [(&str, Vec<[f64; 2]>); 3] = [
            (
                "upper cover",
                pts(w.stations.iter(), semi, |s| s.upper_mm * u.gauge.0),
            ),
            (
                "lower cover",
                pts(w.stations.iter(), semi, |s| s.lower_mm * u.gauge.0),
            ),
            (
                "spar web",
                pts(w.stations.iter(), semi, |s| s.web_mm * u.gauge.0),
            ),
        ];
        picked = plot(
            ui,
            "struct_gauge",
            &series[..if spec.torsion { 3 } else { 2 }],
            u.gauge.1,
            at,
        );
        ui.label(
            RichText::new("Cover thickness is smeared: skin plus stringers. Click the plot to pick a station.")
                .small()
                .weak(),
        );
    });
    ui.add_space(8.0);
    theme::card(ui, "Shear, moment and torque (share of root value)", |ui| {
        let share = |f: fn(&WingStation) -> f64| {
            let r = f(root).abs().max(1e-9);
            pts(w.stations.iter(), semi, |s| f(s).abs() / r)
        };
        let series: [(&str, Vec<[f64; 2]>); 3] = [
            ("shear", share(|s| s.shear_n)),
            ("moment", share(|s| s.moment_nm)),
            ("torque", share(|s| s.torque_nm)),
        ];
        if let Some(x) = plot(
            ui,
            "struct_vmt",
            &series[..if spec.torsion { 3 } else { 2 }],
            "",
            at,
        ) {
            picked = Some(x);
        }
    });
    if let Some(x) = picked {
        let near = |i: &usize| (w.stations[*i].y / semi - x).abs();
        state.station = (0..w.stations.len())
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .unwrap_or(0);
    }
    ui.add_space(8.0);
    margins(state, ui, c, spec);
    if let Some(Ok(s)) = &state.cache {
        for n in &s.result.notes {
            ui.label(RichText::new(n).small().weak());
        }
    }
}

fn pts<'a>(
    stations: impl Iterator<Item = &'a WingStation>,
    semi: f64,
    f: impl Fn(&WingStation) -> f64,
) -> Vec<[f64; 2]> {
    stations.map(|s| [s.y / semi, f(s)]).collect()
}

/// A span plot; returns the station fraction the user clicked.
fn plot(
    ui: &mut egui::Ui,
    id: &str,
    series: &[(&str, Vec<[f64; 2]>)],
    unit: &str,
    at: f64,
) -> Option<f64> {
    let p = theme::pal(ui.ctx());
    let items: Vec<(String, Color32)> = series
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.to_string(), theme::series_color(i)))
        .collect();
    theme::legend_row(ui, &items);
    let mut clicked = None;
    let unit = unit.to_string();
    theme::plot_scope(ui, |ui| {
        theme::gplot(id)
            .height(170.0)
            .x_axis_label("Fraction of semispan, root to tip")
            .y_axis_label(unit.clone())
            .include_x(0.0)
            .include_x(1.0)
            .include_y(0.0)
            .allow_scroll(false)
            .allow_drag(false)
            .allow_zoom(false)
            .label_formatter(move |name, pt| {
                format!("{name}\n{:.2} of semispan\n{:.3} {unit}", pt.x, pt.y)
            })
            .show(ui, |pu| {
                for (i, (name, points)) in series.iter().enumerate() {
                    pu.line(
                        Line::new(*name, PlotPoints::from(points.clone()))
                            .color(theme::series_color(i))
                            .style(theme::series_style(i))
                            .width(2.0_f32),
                    );
                }
                pu.vline(VLine::new("station", at).color(p.dim).width(1.0_f32));
                if pu.response().clicked() {
                    clicked = pu.pointer_coordinate().map(|c| c.x.clamp(0.0, 1.0));
                }
            });
    });
    clicked
}

fn margins(state: &mut State, ui: &mut egui::Ui, c: &Ctx, spec: &StructuresSpec) {
    let Some(Ok(s)) = &state.cache else { return };
    let p = theme::pal(ui.ctx());
    let u = units(c.units);
    let stations = &s.result.wing.stations;
    let semi = s.result.wing.span_m / 2.0;
    let mut station = state.station;
    let mut check = state.check;
    theme::card(ui, "Margins of safety at one station", |ui| {
        ui.horizontal(|ui| {
            ui.label("Station");
            ui.add(
                egui::Slider::new(&mut station, 0..=stations.len() - 1)
                    .custom_formatter(|v, _| format!("{:.2}", stations[v as usize].y / semi)),
            );
            if stations[station].zero_fuel_governs {
                controls::badge(ui, "empty tanks govern", p.warn);
            }
        });
        let st = &stations[station];
        let parts: [(&str, &[Check]); 3] = [
            ("Upper cover", &st.upper),
            ("Lower cover", &st.lower),
            ("Spar web", &st.web),
        ];
        egui::Grid::new("struct_margins")
            .num_columns(5)
            .spacing([16.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for h in ["Part", "Failure mode", "Applied", "Allowable", "Margin"] {
                    ui.label(RichText::new(h).small().weak());
                }
                ui.end_row();
                for (pi, (part, checks)) in parts.iter().enumerate() {
                    for (ci, k) in checks.iter().enumerate() {
                        ui.label(if ci == 0 { *part } else { "" });
                        if ui
                            .selectable_label(check == Some((pi, ci)), k.mode)
                            .on_hover_text("Show how this is calculated")
                            .clicked()
                        {
                            check = (check != Some((pi, ci))).then_some((pi, ci));
                        }
                        for v in [k.applied_mpa, k.allowable_mpa] {
                            ui.label(if v > 0.0 {
                                format!("{:.1} {}", v * u.stress.0, u.stress.1)
                            } else {
                                "\u{2013}".into()
                            });
                        }
                        if ci == 0 {
                            controls::badge(ui, &format!("{:+.2} sets thickness", k.ms), p.accent);
                        } else {
                            ui.label(RichText::new(format!("{:+.2}", k.ms)).color(p.good));
                        }
                        ui.end_row();
                    }
                }
            });
        if !spec.torsion {
            ui.label(
                RichText::new("Turn on Torsion and webs to size the spar webs.")
                    .small()
                    .weak(),
            );
        }
        if let Some(k) = check.and_then(|(pi, ci)| parts[pi].1.get(ci)) {
            ui.add_space(6.0);
            ui.label(RichText::new(k.mode).strong());
            ui.label(explain(k.mode));
        }
    });
    state.station = station;
    state.check = check;
}

/// How a mode is calculated, with its source.
fn explain(mode: &str) -> &'static str {
    match mode {
        "yield at limit load" => "The limit bending moment is carried as a couple between the covers, P = M / d. The cover stress P / A must stay below the yield strength. Nicolai and Carichner, Vol. 1, Example 19.2.",
        "ultimate strength" => "The same cap load at ultimate (limit times the ultimate factor) must stay below the ultimate strength. Nicolai and Carichner, Vol. 1, Example 19.2; 14 CFR 25.303.",
        "stiffened panel buckling" => "Allowable compression of a rib-supported stiffened panel: kF \u{221a}(E q / r), with q the load per unit width and r the rib pitch, capped at 420 MPa. Torenbeek, Advanced Aircraft Design, Eq. 11.71 and Sec. 11.7.2.",
        "fatigue, 1 g stress" => "The tensile stress in level flight (limit cap load divided by the limit load factor, over the cover area) must stay below your fatigue limit. Torenbeek, Advanced Aircraft Design, Sec. 11.7.1.",
        "torsion shear" => "Closed single-cell box: shear flow q = T / (2 A), carried by the cover at the shear allowable. Raymer Eq. 14.47.",
        "shear strength" => "Each web carries half the vertical shear plus the torsion shear flow, at the shear allowable (a fraction of the ultimate strength). Torenbeek, Advanced Aircraft Design, Sec. 11.3.3.",
        "shear buckling" => "Flat web between ribs, simply supported: ks \u{3c0}\u{b2} E / (12 (1 \u{2212} \u{3bd}\u{b2})) (t / h)\u{b2}, ks = 5.35 + 4 (b / a)\u{b2}. Raymer Eq. 14.37; Timoshenko and Gere.",
        _ => "The thickness you set as the smallest you can build.",
    }
}

pub fn apply(project: &mut Project, action: Action) -> String {
    match action {
        Action::Set(spec, loads) => {
            let added = project.structures.is_none();
            if let Some(l) = loads {
                project.loads = Some(*l);
            }
            project.structures = Some(*spec);
            if added {
                "Added structural sizing inputs (save the project to keep them).".into()
            } else {
                "Structural sizing inputs updated.".into()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_spec_sizes_every_part() {
        let r = starter_spec().size(1200.0, 16.0, Some(3.8)).expect("size");
        let st = &r.wing.stations[0];
        assert!(!st.upper.is_empty() && !st.lower.is_empty() && !st.web.is_empty());
        for part in [&st.upper, &st.lower, &st.web] {
            assert_ne!(explain(part[0].mode), explain("minimum gauge"));
        }
    }

    #[test]
    fn first_visit_adds_both_tables() {
        let mut p =
            Project::from_toml(include_str!("../../../examples/structures_light.toml")).unwrap();
        p.structures = None;
        let msg = apply(&mut p, Action::Set(Box::new(starter_spec()), None));
        assert!(p.structures.is_some_and(|s| s.torsion) && msg.contains("Added"));
    }
}
