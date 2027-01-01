//! Optimize view of the Structural sizing tab: the three-bar truss study (resizing by stress
//! against the lightest design) and what the sized structure does to the aircraft when it sets
//! the weight. The truss arithmetic is `acd_core::truss`.

use crate::controls::{self, Kind};
use crate::tab_structure::{row, stats, Stat};
use crate::{theme, Ctx};
use acd_core::structures::StructuresSpec;
use acd_core::truss::{Study, Truss, MAX_STEPS};
use acd_core::units::{Dim, UnitSystem};
use eframe::egui::{self, RichText};
use egui_plot::{Line, PlotPoints, Points};
use std::sync::mpsc;

/// The aircraft numbers compared.
#[derive(Clone, Copy)]
struct Aircraft {
    wing_kg: f64,
    takeoff_kg: f64,
    area_m2: f64,
}

/// The other way of weighing the wing, solved on request.
enum Other {
    Working(mpsc::Receiver<Option<Aircraft>>),
    Done(Option<Aircraft>),
}

#[derive(Default)]
pub struct State {
    /// 0 truss study, 1 feed back into sizing.
    study: usize,
    /// Study inputs; not part of the project.
    truss: Truss,
    /// Inputs and design point the other solve belongs to.
    key: String,
    other: Option<Other>,
}

const IN2_MM2: f64 = 645.16;
const KN_PER_KIP: f64 = 4.448_221_6;
const MPA_PER_KSI: f64 = 6.894_757_3;

/// Display units of the study: factors from kN, MPa, mm, mm2, kg/m3 and kg.
struct U {
    force: (f64, &'static str),
    stress: (f64, &'static str),
    length: (f64, &'static str),
    area: (f64, &'static str),
    density: (f64, &'static str),
    mass: (f64, &'static str),
}

fn units(u: UnitSystem) -> U {
    match u {
        UnitSystem::Si => U {
            force: (1.0, "kN"),
            stress: (1.0, "MPa"),
            length: (1.0, "mm"),
            area: (1.0, "mm\u{b2}"),
            density: (1.0, "kg/m\u{b3}"),
            mass: (1.0, "kg"),
        },
        UnitSystem::Imperial => U {
            force: (1.0 / KN_PER_KIP, "kip"),
            stress: (1.0 / MPA_PER_KSI, "ksi"),
            length: (1.0 / 25.4, "in"),
            area: (1.0 / IN2_MM2, "in\u{b2}"),
            density: (3.612_729_2e-5, "lb/in\u{b3}"),
            mass: (1.0 / 0.453_592_37, "lb"),
        },
    }
}

/// Draw the view. Returns the edited `[structures]` table when the sizing switch changes.
pub fn show(state: &mut State, ui: &mut egui::Ui, c: &Ctx) -> Option<StructuresSpec> {
    theme::caption(
        ui,
        if state.study == 0 {
            "A fully stressed design is not always the lightest: the textbook three-bar truss. A study only: it does not change the aircraft, and its inputs are not saved."
        } else {
            "Let the sized structure set the weight, and see what that does to the aircraft."
        },
        "loads.structures",
    );
    ui.add_space(6.0);
    let wide = ui.available_width() > 1000.0;
    let mut edited = None;
    if wide {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                chooser(state, ui);
            });
            ui.add_space(8.0);
            if state.study == 0 {
                ui.vertical(|ui| {
                    ui.set_width(270.0);
                    inputs(&mut state.truss, ui, c);
                });
                ui.add_space(8.0);
                ui.vertical(|ui| results(&state.truss, ui, c));
            } else {
                ui.vertical(|ui| edited = feed_back(state, ui, c));
            }
        });
    } else {
        chooser(state, ui);
        ui.add_space(8.0);
        if state.study == 0 {
            results(&state.truss, ui, c);
            ui.add_space(8.0);
            inputs(&mut state.truss, ui, c);
        } else {
            edited = feed_back(state, ui, c);
        }
    }
    edited
}

fn chooser(state: &mut State, ui: &mut egui::Ui) {
    theme::card(ui, "Study", |ui| {
        for (i, name) in ["Fully stressed or lightest", "Feed back into sizing"]
            .iter()
            .enumerate()
        {
            if ui.selectable_label(state.study == i, *name).clicked() {
                state.study = i;
            }
        }
    });
}

fn inputs(t: &mut Truss, ui: &mut egui::Ui, c: &Ctx) {
    let u = units(c.units);
    // A blank or zero field keeps the last good value while a new one is typed.
    let field = |ui: &mut egui::Ui, label: &str, v: &mut f64, f: (f64, &str), tip: &str| {
        let mut x = *v;
        row(ui, label, &mut x, f.0, f.1, tip);
        if x > 0.0 {
            *v = x;
        }
    };
    theme::card(ui, "Truss and load", |ui| {
        field(
            ui,
            "Load P",
            &mut t.load_kn,
            u.force,
            "At 45 degrees below horizontal, from one side and then the other.",
        );
        field(
            ui,
            "Allowable stress",
            &mut t.allowable_mpa,
            u.stress,
            "In tension and compression.",
        );
        field(
            ui,
            "Height H",
            &mut t.height_mm,
            u.length,
            "Length of the middle bar. The outer bars are at 45 degrees.",
        );
        field(
            ui,
            "Density",
            &mut t.density_kg_m3,
            u.density,
            "Of all three bars.",
        );
    });
    ui.add_space(8.0);
    theme::card(ui, "Start", |ui| {
        field(
            ui,
            "Outer bars A1",
            &mut t.a1_mm2,
            u.area,
            "Area of each outer bar before resizing.",
        );
        field(
            ui,
            "Middle bar A2",
            &mut t.a2_mm2,
            u.area,
            "Area of the middle bar before resizing.",
        );
        ui.horizontal(|ui| {
            ui.label("Resizing steps")
                .on_hover_text("How many times to resize.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::DragValue::new(&mut t.steps).range(1..=MAX_STEPS));
            });
        });
    });
}

fn results(t: &Truss, ui: &mut egui::Ui, c: &Ctx) {
    let p = theme::pal(ui.ctx());
    let s = match t.study() {
        Ok(s) => s,
        Err(e) => {
            theme::card(ui, "Cannot run", |ui| {
                ui.label(RichText::new(e).color(p.bad));
            });
            return;
        }
    };
    let u = units(c.units);
    let mass = |kg: f64| format!("{:.3} {}", kg * u.mass.0, u.mass.1);
    let last = s.path[s.path.len() - 1];
    let over = last.s1_mpa / t.allowable_mpa - 1.0;
    let cards: [Stat; 4] = [
        (
            "Lightest design",
            mass(s.lightest.mass_kg),
            format!(
                "A1 {:.3}, A2 {:.3} {}",
                s.lightest.a1_mm2 * u.area.0,
                s.lightest.a2_mm2 * u.area.0,
                u.area.1
            ),
        ),
        (
            "After resizing",
            mass(last.mass_kg),
            if over > 5e-4 {
                format!("bar 1 still {:.1} % over", 100.0 * over)
            } else {
                format!("{} steps, stresses within 0.05 %", s.path.len() - 1)
            },
        ),
        (
            "Resizing limit",
            mass(s.limit.mass_kg),
            "where the middle bar vanishes".into(),
        ),
        (
            "Extra weight",
            format!(
                "{:.1} %",
                100.0 * (s.limit.mass_kg / s.lightest.mass_kg - 1.0)
            ),
            "limit over lightest".into(),
        ),
    ];
    stats(ui, &cards);
    ui.add_space(8.0);
    theme::card(ui, "Where resizing goes", |ui| space(ui, t, &s, &u));
    ui.add_space(8.0);
    theme::card(ui, "Steps", |ui| steps(ui, &s, &u));
}

/// The design space: the stress limit, the constant-weight line through the lightest truss and
/// the path resizing takes.
fn space(ui: &mut egui::Ui, t: &Truss, s: &Study, u: &U) {
    let unit = t.unit_area_mm2();
    let f = u.area.0;
    let top = 1.1 * unit;
    let mut limit = Vec::new();
    let mut weight = Vec::new();
    for i in 0..=200 {
        let a = 0.6 + 0.45 * i as f64 / 200.0;
        let a2 = unit * (a / (2.0 * a - 1.0) - a) / std::f64::consts::SQRT_2;
        if (0.0..=top).contains(&a2) {
            limit.push([a * unit * f, a2 * f]);
        }
        let iso =
            s.lightest.a2_mm2 - 2.0 * std::f64::consts::SQRT_2 * (a * unit - s.lightest.a1_mm2);
        if (0.0..=top).contains(&iso) {
            weight.push([a * unit * f, iso * f]);
        }
    }
    let path: Vec<[f64; 2]> = s
        .path
        .iter()
        .map(|d| [d.a1_mm2 * f, d.a2_mm2 * f])
        .collect();
    let best = [s.lightest.a1_mm2 * f, s.lightest.a2_mm2 * f];
    let names = ["bar 1 at its allowable", "resizing", "constant weight"];
    let items: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.to_string(), theme::series_color(i)))
        .collect();
    theme::legend_row(ui, &items);
    let area = u.area.1;
    theme::plot_scope(ui, |ui| {
        theme::gplot("truss_space")
            .height(260.0)
            .x_axis_label(format!("Outer bar area A1 ({area})"))
            .y_axis_label(format!("Middle bar area A2 ({area})"))
            .include_y(0.0)
            .allow_scroll(false)
            .allow_drag(false)
            .allow_zoom(false)
            .label_formatter(move |name, pt| {
                format!("{name}\nA1 {:.3}\nA2 {:.3} {area}", pt.x, pt.y)
            })
            .show(ui, |pu| {
                for (i, points) in [limit, path.clone(), weight].into_iter().enumerate() {
                    pu.line(
                        Line::new(names[i], PlotPoints::from(points))
                            .color(theme::series_color(i))
                            .style(theme::series_style(i))
                            .width(2.0_f32),
                    );
                }
                pu.points(
                    Points::new("resizing", PlotPoints::from(path))
                        .color(theme::series_color(1))
                        .radius(2.5_f32),
                );
                pu.points(
                    Points::new("lightest", PlotPoints::from(vec![best]))
                        .color(theme::pal(pu.ctx()).good)
                        .radius(6.0_f32),
                );
            });
    });
    ui.label(
        RichText::new("Green point: the lightest truss. Hover a line to read the areas.")
            .small()
            .weak(),
    );
}

fn steps(ui: &mut egui::Ui, s: &Study, u: &U) {
    let last = s.path.len() - 1;
    egui::Grid::new("truss_steps")
        .num_columns(6)
        .spacing([18.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for h in ["Step", "A1", "A2", "Bar 1", "Bar 2", "Mass"] {
                ui.label(RichText::new(h).small().weak());
            }
            ui.end_row();
            // The first few steps move most; then only the last one matters.
            for i in (0..=last.min(5)).chain((last > 5).then_some(last)) {
                let d = s.path[i];
                ui.label(i.to_string());
                for a in [d.a1_mm2, d.a2_mm2] {
                    ui.label(format!("{:.3}", a * u.area.0));
                }
                for st in [d.s1_mpa, d.s2_mpa] {
                    ui.label(format!("{:.2} {}", st * u.stress.0, u.stress.1));
                }
                ui.label(format!("{:.3} {}", d.mass_kg * u.mass.0, u.mass.1));
                ui.end_row();
            }
        });
    ui.label(
        RichText::new("Each step multiplies every area by its stress over the allowable (the stress-ratio rule). It never asks which bar is cheaper to grow, so it stops short of the lightest truss.")
            .small()
            .weak(),
    );
}

fn feed_back(state: &mut State, ui: &mut egui::Ui, c: &Ctx) -> Option<StructuresSpec> {
    let p = theme::pal(ui.ctx());
    let message = |ui: &mut egui::Ui, title: &str, text: &str| {
        theme::card(ui, title, |ui| {
            ui.label(text);
        });
    };
    let Some(spec) = c.project.structures.as_ref() else {
        message(
            ui,
            "No structure sized yet",
            "Press Start structural sizing in the Wing box view first.",
        );
        return None;
    };
    let Some(design) = c.solution.and_then(|s| s.design.as_ref()) else {
        message(
            ui,
            "No design point",
            "This needs a feasible design point. Fix the constraints, or switch the sized structure off if it was just turned on.",
        );
        return switch_card(ui, spec);
    };
    let here = Aircraft {
        wing_kg: design.sized.wing,
        takeoff_kg: design.sized.w0,
        area_m2: design.wing_area,
    };
    let key = format!(
        "{:?}|{:?}|{:?}|{}|{}",
        spec, c.project.loads, c.project.aero, here.takeoff_kg, here.area_m2
    );
    if state.key != key {
        state.key = key;
        state.other = None;
    }
    if let Some(Other::Working(rx)) = &state.other {
        match rx.try_recv() {
            Ok(a) => state.other = Some(Other::Done(a)),
            Err(mpsc::TryRecvError::Disconnected) => state.other = Some(Other::Done(None)),
            Err(mpsc::TryRecvError::Empty) => ui.ctx().request_repaint(),
        }
    }
    let on = spec.use_in_sizing;
    theme::card(ui, "Wing and takeoff mass, both ways", |ui| {
        match &state.other {
            None => {
                ui.label(if on {
                "The sized structure sets the weight now. Compare it with the statistical estimate."
            } else {
                "The statistical estimate sets the weight now. Compare it with the sized structure."
            });
                if controls::button(ui, "Compare", Kind::Primary).clicked() {
                    state.other = Some(solve_other(c, spec));
                }
            }
            Some(Other::Working(_)) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Sizing the aircraft the other way\u{2026}");
                });
            }
            Some(Other::Done(None)) => {
                ui.label(
                    RichText::new("The aircraft does not size the other way: no feasible design.")
                        .color(p.bad),
                );
            }
            Some(Other::Done(Some(other))) => {
                let (stat, sized) = if on { (*other, here) } else { (here, *other) };
                compare(ui, c, stat, sized, on);
                if spec.fuselage_length_m.is_some() && spec.fuselage_statistical_fraction == 0.0 {
                    ui.add_space(6.0);
                    ui.label(
                    RichText::new("The sized fuselage shell is added on top of the other fixed weights, which may already include a fuselage (fuselage_statistical_fraction = 0 in the project file).")
                        .small()
                        .weak(),
                );
                }
                if sized.wing_kg < 0.5 * stat.wing_kg {
                    ui.add_space(6.0);
                    ui.label(
                    RichText::new(format!(
                        "The sized wing is less than half the statistical one. Do not count that as a saving yet: check the Buckling and Torsion switches and the non-optimum factor for ribs, skin and fittings (wing_non_optimum_factor = {} in the project file).",
                        spec.wing_non_optimum_factor
                    ))
                    .color(p.warn),
                );
                }
            }
        }
    });
    ui.add_space(8.0);
    switch_card(ui, spec)
}

fn switch_card(ui: &mut egui::Ui, spec: &StructuresSpec) -> Option<StructuresSpec> {
    let mut on = spec.use_in_sizing;
    theme::card(ui, "Sizing", |ui| {
        ui.horizontal(|ui| {
            controls::switch(ui, &mut on);
            ui.label("Use the sized wing box and fuselage shell in aircraft sizing");
        });
        ui.label(
            RichText::new("This is the one control in Optimize that changes your aircraft. Sizing is slower while it is on.")
                .small()
                .weak(),
        );
    });
    (on != spec.use_in_sizing).then(|| StructuresSpec {
        use_in_sizing: on,
        ..spec.clone()
    })
}

/// Size the project with the switch flipped; off the UI thread where there are threads.
fn solve_other(c: &Ctx, spec: &StructuresSpec) -> Other {
    let mut project = c.project.clone();
    project.structures = Some(StructuresSpec {
        use_in_sizing: !spec.use_in_sizing,
        ..spec.clone()
    });
    let solve = move || {
        acd_core::solve::solve_live(&project)
            .design
            .map(|d| Aircraft {
                wing_kg: d.sized.wing,
                takeoff_kg: d.sized.w0,
                area_m2: d.wing_area,
            })
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(solve()));
        Other::Working(rx)
    }
    #[cfg(target_arch = "wasm32")]
    {
        Other::Done(solve())
    }
}

fn compare(ui: &mut egui::Ui, c: &Ctx, stat: Aircraft, sized: Aircraft, sized_in_use: bool) {
    let used = |yes: bool| if yes { " (in use)" } else { "" };
    egui::Grid::new("feed_back")
        .num_columns(4)
        .spacing([28.0, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for h in [
                String::new(),
                format!("Statistical{}", used(!sized_in_use)),
                format!("Sized structure{}", used(sized_in_use)),
                "Change".into(),
            ] {
                ui.label(RichText::new(h).small().weak());
            }
            ui.end_row();
            for (name, dim, a, b) in [
                ("Wing", Dim::Mass, stat.wing_kg, sized.wing_kg),
                ("Takeoff mass", Dim::Mass, stat.takeoff_kg, sized.takeoff_kg),
                ("Wing area", Dim::Area, stat.area_m2, sized.area_m2),
            ] {
                let (k, unit) = c.units.show(dim, 1.0);
                ui.label(name);
                ui.label(format!("{:.0} {unit}", a * k));
                ui.label(format!("{:.0} {unit}", b * k));
                ui.label(format!("{:+.0} {unit}", (b - a) * k));
                ui.end_row();
            }
        });
}
