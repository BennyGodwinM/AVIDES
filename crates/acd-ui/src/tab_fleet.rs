//! Aircraft database tab: historical aircraft (`acd-fleet`) as a sortable, searchable table and a
//! scatter plot with selectable axes, a regression line with a 95 percent prediction band, hover
//! details with the source of every number, and the open project's design as a marker.

use crate::{theme, Ctx};
use acd_core::units::{Dim, UnitSystem};
use acd_fleet::check::{check_design, default_peers, DesignMetrics, MetricCheck, Verdict};
use acd_fleet::{Aircraft, Class, Database, Filter, Fit, Metric, Propulsion};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, MarkerShape, PlotPoint, PlotPoints, Points};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Col {
    Name,
    Class,
    Year,
    Mtow,
    WingLoading,
    Tw,
    Pw,
    EmptyFraction,
    DiscLoading,
}

impl Col {
    const ALL: [Col; 9] = [
        Col::Name,
        Col::Class,
        Col::Year,
        Col::Mtow,
        Col::WingLoading,
        Col::Tw,
        Col::Pw,
        Col::EmptyFraction,
        Col::DiscLoading,
    ];

    fn title(self) -> &'static str {
        match self {
            Col::Name => "Aircraft",
            Col::Class => "Class",
            Col::Year => "Year",
            Col::Mtow => "W0",
            Col::WingLoading => "W/S",
            Col::Tw => "T/W",
            Col::Pw => "P/W",
            Col::EmptyFraction => "We/W0",
            Col::DiscLoading => "W/A",
        }
    }

    fn width(self) -> f32 {
        match self {
            Col::Name => 180.0,
            Col::Class => 128.0,
            Col::Year => 42.0,
            _ => 62.0,
        }
    }

    fn metric(self) -> Option<Metric> {
        match self {
            Col::Year => Some(Metric::Year),
            Col::Mtow => Some(Metric::Mtow),
            Col::WingLoading => Some(Metric::WingLoading),
            Col::Tw => Some(Metric::ThrustToWeight),
            Col::Pw => Some(Metric::PowerToWeight),
            Col::EmptyFraction => Some(Metric::EmptyFraction),
            Col::DiscLoading => Some(Metric::DiscLoading),
            Col::Name | Col::Class => None,
        }
    }
}

/// Ready-made plots: (name, x, y, log x, log y).
const PRESETS: [(&str, Metric, Metric, bool, bool); 8] = [
    (
        "We/W0 vs W0",
        Metric::Mtow,
        Metric::EmptyFraction,
        true,
        true,
    ),
    ("We vs W0", Metric::Mtow, Metric::Empty, true, true),
    (
        "T/W vs W/S",
        Metric::WingLoading,
        Metric::ThrustToWeight,
        false,
        false,
    ),
    (
        "P/W vs W/S",
        Metric::WingLoading,
        Metric::PowerToWeight,
        false,
        false,
    ),
    ("Span vs area", Metric::WingArea, Metric::Span, true, true),
    (
        "W/S vs Vmax",
        Metric::Vmax,
        Metric::WingLoading,
        false,
        false,
    ),
    (
        "T/W vs Vmax",
        Metric::Vmax,
        Metric::ThrustToWeight,
        false,
        false,
    ),
    (
        "Disc loading vs W0",
        Metric::Mtow,
        Metric::DiscLoading,
        true,
        false,
    ),
];

pub struct State {
    db: std::sync::Arc<Database>,
    search: String,
    classes: Vec<Class>,
    propulsion: Option<Propulsion>,
    year_min: u16,
    year_max: u16,
    x: Metric,
    y: Metric,
    log_x: bool,
    log_y: bool,
    fit: bool,
    pooled: bool,
    band: bool,
    design: bool,
    sort: Col,
    ascending: bool,
    selected: Option<String>,
    show_check: bool,
    /// Diagram overlay: draw historical aircraft, and of which class (None: pick from the engine type).
    pub ov_on: bool,
    pub ov_class: Option<Class>,
    /// Buildup card: class to compare with (None: all fixed-wing aircraft with the same engine type).
    bu_class: Option<Class>,
}

impl Default for State {
    fn default() -> Self {
        State {
            db: std::sync::Arc::new(Database::builtin()),
            search: String::new(),
            classes: vec![Class::Fighter],
            propulsion: None,
            year_min: 1900,
            year_max: 2030,
            x: Metric::Mtow,
            y: Metric::EmptyFraction,
            log_x: true,
            log_y: true,
            fit: true,
            pooled: false,
            band: true,
            design: true,
            sort: Col::Name,
            ascending: true,
            selected: None,
            show_check: true,
            ov_on: false,
            ov_class: None,
            bu_class: None,
        }
    }
}

impl State {
    fn filter(&self) -> Filter {
        Filter {
            classes: self.classes.clone(),
            propulsion: self.propulsion.into_iter().collect(),
            year_min: (self.year_min > 1900).then_some(self.year_min),
            year_max: (self.year_max < 2030).then_some(self.year_max),
            text: self.search.clone(),
            ..Default::default()
        }
    }

    /// Open the tab on a class (used by the diagram overlay's "browse" link).
    #[allow(dead_code)]
    pub fn focus_class(&mut self, c: Class) {
        self.classes = vec![c];
    }
}

fn class_color(c: Class) -> Color32 {
    let i = Class::ALL.iter().position(|k| *k == c).unwrap_or(0);
    theme::series_color(i)
}

fn class_shape(c: Class) -> MarkerShape {
    let i = Class::ALL.iter().position(|k| *k == c).unwrap_or(0);
    [
        MarkerShape::Circle,
        MarkerShape::Diamond,
        MarkerShape::Square,
        MarkerShape::Up,
    ][(i / 8 + i) % 4]
}

/// Display factor and unit label of a metric in the app's unit system.
fn display(m: Metric, u: UnitSystem) -> (f64, String) {
    let dim = match m {
        Metric::Mtow | Metric::Empty => Some(Dim::Mass),
        Metric::WingArea => Some(Dim::Area),
        Metric::Span => Some(Dim::Length),
        Metric::WingLoading | Metric::DiscLoading => Some(Dim::WingLoading),
        Metric::Vmax | Metric::Cruise => Some(Dim::Speed),
        _ => None,
    };
    match dim {
        Some(d) => {
            let (k, unit) = u.show(d, 1.0);
            (k, unit.to_string())
        }
        None => (1.0, m.unit().to_string()),
    }
}

fn axis_label(m: Metric, u: UnitSystem, log: bool) -> String {
    let (_, unit) = display(m, u);
    let unit = if unit.is_empty() || unit == "-" {
        String::new()
    } else {
        format!(" ({unit})")
    };
    format!(
        "{}{}{}",
        m.label(),
        unit,
        if log { ", log scale" } else { "" }
    )
}

fn fmt_val(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else if v.abs() >= 1000.0 {
        theme::group_thousands(&format!("{v:.0}"))
    } else if v.abs() >= 100.0 {
        format!("{v:.0}")
    } else if v.abs() >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

fn cell(a: &Aircraft, c: Col, u: UnitSystem) -> String {
    let num = |m: Metric| {
        m.value(a)
            .map(|v| fmt_val(v * display(m, u).0))
            .unwrap_or_else(|| "-".into())
    };
    match c {
        Col::Name => a.name.clone(),
        Col::Class => a.class.label().to_string(),
        Col::Year => a.year.map(|y| y.to_string()).unwrap_or_else(|| "-".into()),
        Col::Mtow => num(Metric::Mtow),
        Col::WingLoading => num(Metric::WingLoading),
        Col::Tw => num(Metric::ThrustToWeight),
        Col::Pw => num(Metric::PowerToWeight),
        Col::EmptyFraction => num(Metric::EmptyFraction),
        Col::DiscLoading => num(Metric::DiscLoading),
    }
}

pub fn show(st: &mut State, ui: &mut egui::Ui, c: &Ctx) {
    let p = theme::pal(ui.ctx());
    let u = c.units;
    egui::SidePanel::left("fleet_filters")
        .resizable(false)
        .exact_width(236.0)
        .frame(egui::Frame::NONE)
        .show_inside(ui, |ui| filters(st, ui, u));
    let flt = st.filter();
    let db = st.db.clone();
    let shown: Vec<&Aircraft> = db.filter(&flt).collect();
    let design = c.solution.and_then(DesignMetrics::from_solution);
    egui::ScrollArea::vertical()
        .id_salt("fleet_main")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(2.0);
            axis_controls(st, ui);
            ui.add_space(4.0);
            plot_card(st, ui, &shown, &flt, design.as_ref(), u);
            ui.add_space(6.0);
            if let Some(id) = st.selected.clone() {
                if let Some(a) = st.db.get(&id) {
                    details_card(ui, a, u);
                    ui.add_space(6.0);
                }
            }
            if let Some(d) = &design {
                check_card(st, ui, d, c.solution.map(|s| s.axis_label.starts_with("P/W")), u);
                ui.add_space(6.0);
            }
            // Above the table: the table runs to the bottom of the page.
            sources_card(ui, &st.db);
            ui.add_space(6.0);
            table_card(st, ui, &shown, u);
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "Approximate public data (Wikipedia infoboxes, CC BY-SA 4.0, citing manufacturer data): verify against the manufacturer before relying on any value.",
                )
                .small()
                .color(p.dim),
            );
        });
}

fn filters(st: &mut State, ui: &mut egui::Ui, u: UnitSystem) {
    let _ = u;
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Find aircraft");
            crate::help::tip(ui, "fleet.database");
        });
        ui.add(
            egui::TextEdit::singleline(&mut st.search)
                .hint_text("Search name, e.g. F-16")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            theme::card_title(ui, "Class");
            if ui.small_button("All").clicked() {
                st.classes.clear();
            }
            if ui.small_button("Only fixed wing").clicked() {
                st.classes = Class::ALL
                    .into_iter()
                    .filter(|c| !c.is_rotorcraft() && *c != Class::Vtol)
                    .collect();
            }
        });
        let flt = Filter {
            classes: Vec::new(),
            ..st.filter()
        };
        for (cl, _) in st.db.class_counts() {
            let n = st.db.filter(&flt).filter(|a| a.class == cl).count();
            let on = st.classes.is_empty() || st.classes.contains(&cl);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(
                    r.center(),
                    4.5,
                    if on {
                        class_color(cl)
                    } else {
                        class_color(cl).gamma_multiply(0.25)
                    },
                );
                let text = RichText::new(format!("{}  ({n})", cl.label()));
                let resp = ui
                    .selectable_label(
                        st.classes.contains(&cl),
                        if on { text } else { text.weak() },
                    )
                    .on_hover_text("Click to show only this class; click more to add classes.");
                if resp.clicked() {
                    if let Some(i) = st.classes.iter().position(|k| *k == cl) {
                        st.classes.remove(i);
                    } else {
                        st.classes.push(cl);
                    }
                }
            });
        }
        ui.add_space(6.0);
        theme::card_title(ui, "Propulsion");
        egui::ComboBox::from_id_salt("fleet_prop")
            .width(ui.available_width() - 6.0)
            .selected_text(st.propulsion.map_or("Any", |p| p.id()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut st.propulsion, None, "Any");
                for pr in Propulsion::ALL {
                    ui.selectable_value(&mut st.propulsion, Some(pr), pr.id());
                }
            });
        ui.add_space(6.0);
        theme::card_title(ui, "First flight");
        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut st.year_min)
                    .range(1900..=2030)
                    .speed(1.0),
            );
            ui.label("to");
            ui.add(
                egui::DragValue::new(&mut st.year_max)
                    .range(1900..=2030)
                    .speed(1.0),
            );
        });
        if st.year_min > st.year_max {
            st.year_max = st.year_min;
        }
        ui.add_space(8.0);
        if ui.button("Reset filters").clicked() {
            st.search.clear();
            st.classes.clear();
            st.propulsion = None;
            st.year_min = 1900;
            st.year_max = 2030;
        }
    });
}

fn axis_controls(st: &mut State, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Plot");
        egui::ComboBox::from_id_salt("fleet_preset")
            .selected_text("Quick plots")
            .show_ui(ui, |ui| {
                for (n, x, y, lx, ly) in PRESETS {
                    if ui.selectable_label(false, n).clicked() {
                        st.x = x;
                        st.y = y;
                        st.log_x = lx;
                        st.log_y = ly;
                    }
                }
            });
        ui.label("y");
        metric_combo(ui, "fleet_y", &mut st.y);
        ui.label("against x");
        metric_combo(ui, "fleet_x", &mut st.x);
        if ui
            .small_button("swap")
            .on_hover_text("Exchange the axes")
            .clicked()
        {
            std::mem::swap(&mut st.x, &mut st.y);
            std::mem::swap(&mut st.log_x, &mut st.log_y);
        }
        ui.separator();
        ui.checkbox(&mut st.log_x, "log x");
        ui.checkbox(&mut st.log_y, "log y");
        ui.checkbox(&mut st.fit, "fit").on_hover_text(
            "Least-squares line through the shown aircraft (straight on the chosen axes)",
        );
        ui.add_enabled(st.fit, egui::Checkbox::new(&mut st.pooled, "one fit"))
            .on_hover_text("Fit all shown aircraft together instead of one line per class");
        ui.add_enabled(st.fit, egui::Checkbox::new(&mut st.band, "95% band"))
            .on_hover_text("95 percent prediction band for a new aircraft");
        ui.checkbox(&mut st.design, "my design");
        crate::help::tip(ui, "fleet.regression");
    });
}

fn metric_combo(ui: &mut egui::Ui, id: &str, m: &mut Metric) {
    egui::ComboBox::from_id_salt(id)
        .width(150.0)
        .selected_text(m.label())
        .show_ui(ui, |ui| {
            for k in Metric::ALL {
                ui.selectable_value(m, k, k.label());
            }
        });
}

/// One logged or linear plot coordinate.
fn tr(v: f64, log: bool) -> f64 {
    if log {
        v.log10()
    } else {
        v
    }
}

fn log_formatter(
    log: bool,
) -> impl Fn(egui_plot::GridMark, &std::ops::RangeInclusive<f64>) -> String {
    move |m, _| {
        if log {
            fmt_val(10f64.powf(m.value))
        } else {
            fmt_val(m.value)
        }
    }
}

fn plot_card(
    st: &mut State,
    ui: &mut egui::Ui,
    shown: &[&Aircraft],
    flt: &Filter,
    design: Option<&DesignMetrics>,
    u: UnitSystem,
) {
    let p = theme::pal(ui.ctx());
    let (kx, _) = display(st.x, u);
    let (ky, _) = display(st.y, u);
    let (lx, ly) = (st.log_x, st.log_y);
    let ok = |v: f64, log: bool| v.is_finite() && (!log || v > 0.0);
    // Points per class.
    let mut classes: Vec<Class> = Vec::new();
    let mut pts: Vec<(&Aircraft, f64, f64)> = Vec::new();
    for a in shown {
        if let (Some(x), Some(y)) = (st.x.value(a), st.y.value(a)) {
            if ok(x * kx, lx) && ok(y * ky, ly) {
                pts.push((a, x, y));
                if !classes.contains(&a.class) {
                    classes.push(a.class);
                }
            }
        }
    }
    classes.sort();
    // One pooled fit (with its band) when a single class is shown or the user pools; otherwise a
    // fit per class so mixed groups do not average into a meaningless line.
    let mut fits: Vec<(String, Color32, Fit, bool)> = Vec::new();
    if st.fit {
        let fit_of = |sel: &dyn Fn(&Aircraft) -> bool| {
            let xs: Vec<f64> = pts.iter().filter(|q| sel(q.0)).map(|q| q.1).collect();
            let ys: Vec<f64> = pts.iter().filter(|q| sel(q.0)).map(|q| q.2).collect();
            Fit::new(&xs, &ys, lx, ly)
        };
        if classes.len() <= 1 || st.pooled {
            let name = if classes.len() == 1 {
                classes[0].label().to_string()
            } else {
                "all shown".to_string()
            };
            if let Some(f) = fit_of(&|_| true) {
                fits.push((name, p.accent, f, st.band));
            }
        } else if classes.len() <= 4 {
            for cl in &classes {
                if let Some(f) = fit_of(&|a| a.class == *cl) {
                    if f.n >= 5 {
                        fits.push((cl.label().to_string(), class_color(*cl), f, false));
                    }
                }
            }
        }
    }
    let dm = st
        .design
        .then(|| design.and_then(|d| Some((d.value(st.x)?, d.value(st.y)?))))
        .flatten();
    let mut hovered: Option<usize> = None;
    let mut clicked = false;
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(
                ui,
                &format!(
                    "{} vs {}  ({} aircraft)",
                    st.y.label(),
                    st.x.label(),
                    pts.len()
                ),
            );
            if st.fit && fits.is_empty() {
                ui.label(RichText::new("too few points to fit").small().color(p.warn));
            }
        });
        let h = (ui.available_height() * 0.62).clamp(300.0, 520.0);
        let resp = theme::plot_scope(ui, |ui| {
            crate::theme::gplot("fleet_plot")
                .height(h)
                .x_axis_label(axis_label(st.x, u, lx))
                .y_axis_label(axis_label(st.y, u, ly))
                .x_axis_formatter(log_formatter(lx))
                .y_axis_formatter(log_formatter(ly))
                .label_formatter(|_, _| String::new())
                .show(ui, |pu| {
                    for cl in &classes {
                        let v: Vec<[f64; 2]> = pts
                            .iter()
                            .filter(|q| q.0.class == *cl)
                            .map(|q| [tr(q.1 * kx, lx), tr(q.2 * ky, ly)])
                            .collect();
                        pu.points(
                            Points::new(cl.label(), PlotPoints::from(v))
                                .shape(class_shape(*cl))
                                .radius(4.0_f32)
                                .color(class_color(*cl).gamma_multiply(0.85)),
                        );
                    }
                    for (fname, fcol, f, band) in &fits {
                        let n = 80;
                        let (a, b) = (f.x_min, f.x_max);
                        let xs: Vec<f64> = (0..n)
                            .map(|i| {
                                let t = i as f64 / (n - 1) as f64;
                                if lx {
                                    (a.ln() + (b.ln() - a.ln()) * t).exp()
                                } else {
                                    a + (b - a) * t
                                }
                            })
                            .collect();
                        let conv = |x: f64, y: f64| [tr(x * kx, lx), tr(y * ky, ly)];
                        if *band {
                            let t = f.band_t(0.95);
                            let mut poly: Vec<[f64; 2]> =
                                xs.iter().map(|x| conv(*x, f.band_with(*x, t).0)).collect();
                            poly.extend(xs.iter().rev().map(|x| conv(*x, f.band_with(*x, t).1)));
                            crate::theme::concave_polygon(
                                pu,
                                format!("95% band, {fname}"),
                                poly,
                                fcol.gamma_multiply(0.12),
                                egui::Stroke::new(0.8_f32, fcol.gamma_multiply(0.45)),
                            );
                        }
                        let line: Vec<[f64; 2]> =
                            xs.iter().map(|x| conv(*x, f.predict(*x))).collect();
                        pu.line(
                            Line::new(
                                format!("fit {fname}, R2 {:.2}, n {}", f.r2, f.n),
                                PlotPoints::from(line),
                            )
                            .color(*fcol)
                            .width(2.2_f32),
                        );
                    }
                    if let Some(sel) = st
                        .selected
                        .as_ref()
                        .and_then(|s| pts.iter().find(|q| &q.0.id == s))
                    {
                        pu.points(
                            Points::new("selected", vec![[tr(sel.1 * kx, lx), tr(sel.2 * ky, ly)]])
                                .shape(MarkerShape::Circle)
                                .radius(9.0_f32)
                                .filled(false)
                                .color(p.warn),
                        );
                    }
                    if let Some((dx, dy)) = dm {
                        if ok(dx * kx, lx) && ok(dy * ky, ly) {
                            pu.points(
                                Points::new("my design", vec![[tr(dx * kx, lx), tr(dy * ky, ly)]])
                                    .shape(MarkerShape::Asterisk)
                                    .radius(9.0_f32)
                                    .color(p.warn),
                            );
                        }
                    }
                    // Nearest aircraft to the pointer, in screen space.
                    if let Some(pc) = pu.pointer_coordinate() {
                        let t = pu.transform();
                        let ps = t.position_from_point(&pc);
                        let mut best = (f32::MAX, None);
                        for (i, q) in pts.iter().enumerate() {
                            let sp = t.position_from_point(&PlotPoint::new(
                                tr(q.1 * kx, lx),
                                tr(q.2 * ky, ly),
                            ));
                            let d = sp.distance(ps);
                            if d < best.0 {
                                best = (d, Some(i));
                            }
                        }
                        if best.0 < 14.0 {
                            hovered = best.1;
                        }
                    }
                })
        });
        clicked = resp.response.clicked();
        if let Some(i) = hovered {
            let (a, _, _) = pts[i];
            resp.response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_ui_at_pointer(|ui| aircraft_tip(ui, a, u));
        }
        if !fits.is_empty() {
            ui.add_space(4.0);
        }
        for (fname, fcol, f, _) in &fits {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("\u{25CF}").color(*fcol));
                ui.label(RichText::new(format!("{fname}:")).strong());
                let eq = match f.power_law() {
                    Some((a, b)) => format!("y = {a:.4} x^{b:.3} (SI)"),
                    None => format!("v = {:.4} + {:.4} u", f.intercept, f.slope),
                };
                ui.label(RichText::new(eq).monospace());
                ui.label(format!(
                    "n {}  R2 {:.2}  RMSPE {:.0} %  worst {:.0} %  sigma {:.3}{}",
                    f.n,
                    f.r2,
                    f.rmspe,
                    f.worst,
                    f.sigma,
                    if ly { " (ln)" } else { "" },
                ));
                ui.label(
                    RichText::new(format!(
                        "fitted from {} to {}",
                        fmt_val(f.x_min * kx),
                        fmt_val(f.x_max * kx)
                    ))
                    .weak(),
                );
                if let Some(d) = design {
                    if let (Some(x), Some(y)) = (d.value(st.x), d.value(st.y)) {
                        if let Some(z) = f.z(x, y) {
                            ui.label(
                                RichText::new(format!("my design {z:+.1} sigma"))
                                    .color(if z.abs() > 2.0 { p.warn } else { p.good }),
                            );
                        }
                    }
                }
            });
            if let Some(x) = design.and_then(|d| d.value(st.x)) {
                if !f.covers(x) {
                    ui.label(
                        RichText::new(format!(
                            "\u{26A0} My design ({} {}) is outside the {fname} fit range, so the line is extrapolated there.",
                            st.x.label(),
                            fmt_val(x * kx)
                        ))
                        .color(p.warn),
                    );
                }
            }
        }
        if st.fit && classes.len() > 1 && !st.pooled {
            ui.label(
                RichText::new(if classes.len() <= 4 {
                    "One fit per class (5 or more aircraft). Tick \"one fit\" for a pooled fit with a 95% band."
                } else {
                    "Too many classes for one line each: pick up to four classes, or tick \"one fit\" to pool them."
                })
                    .small()
                    .weak(),
            );
        }
    });
    if clicked {
        if let Some(i) = hovered {
            st.selected = Some(pts[i].0.id.clone());
        }
    }
    let _ = flt;
}

fn aircraft_tip(ui: &mut egui::Ui, a: &Aircraft, u: UnitSystem) {
    ui.set_max_width(360.0);
    ui.label(RichText::new(&a.name).strong());
    ui.label(
        RichText::new(format!(
            "{} - {}{}",
            a.class.label(),
            a.propulsion.id(),
            a.year
                .map(|y| format!(" - first flight {y}"))
                .unwrap_or_default()
        ))
        .small()
        .weak(),
    );
    ui.label(format!("W0 {}", u.fmt(Dim::Mass, a.mtow_kg)));
    if let Some(s) = a.wing_area_m2 {
        ui.label(format!(
            "S {}, W/S {}",
            u.fmt(Dim::Area, s),
            u.fmt(Dim::WingLoading, a.wing_loading().unwrap_or(0.0))
        ));
    }
    if let Some(t) = a.thrust_to_weight() {
        ui.label(format!("T/W {t:.2}"));
    }
    if let Some(pw) = a.power_to_weight() {
        ui.label(format!("P/W {}", power_loading(pw, u)));
    }
    if let Some(e) = a.empty_fraction() {
        ui.label(format!("We/W0 {e:.2}"));
    }
    if let Some(d) = a.disc_loading() {
        ui.label(format!("Disc loading {}", u.fmt(Dim::WingLoading, d)));
    }
    ui.label(RichText::new(&a.source).small().weak());
    ui.label(
        RichText::new("Click to pin the details below")
            .small()
            .weak(),
    );
}

fn licence_text(id: &str) -> &str {
    acd_fleet::LICENCES
        .iter()
        .find(|l| l.0 == id)
        .map_or(id, |l| l.1)
}

/// Where the records come from and on what terms (P-FLEET-01).
fn sources_card(ui: &mut egui::Ui, db: &Database) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::CollapsingHeader::new("Sources and licences").show(ui, |ui| {
            for (id, text) in acd_fleet::LICENCES {
                let n = db.aircraft.iter().filter(|a| a.licence == id).count();
                ui.label(format!("{n} aircraft: {text} ({id})"));
            }
            ui.label(
                RichText::new("Each aircraft names its own article, book or data sheet; select one to see it. The Wikipedia entries keep CC BY-SA 4.0 (attribution and share alike) if you pass the data on; the MIT licence of AVIDES does not cover them.")
                    .small()
                    .weak(),
            );
        });
    });
}

fn details_card(ui: &mut egui::Ui, a: &Aircraft, u: UnitSystem) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "Selected aircraft");
        ui.horizontal(|ui| {
            ui.label(RichText::new(&a.name).strong().size(16.0));
            ui.label(
                RichText::new(format!(
                    "{} - {}{}",
                    a.class.label(),
                    a.propulsion.id(),
                    a.year.map(|y| format!(" - {y}")).unwrap_or_default()
                ))
                .weak(),
            );
        });
        ui.add_space(4.0);
        let mut rows: Vec<(&str, String)> = vec![("Take-off mass", u.fmt(Dim::Mass, a.mtow_kg))];
        let mut opt = |k: &'static str, v: Option<f64>, f: &dyn Fn(f64) -> String| {
            if let Some(v) = v {
                rows.push((k, f(v)));
            }
        };
        opt("Empty mass", a.empty_kg, &|v| u.fmt(Dim::Mass, v));
        opt("Wing area", a.wing_area_m2, &|v| u.fmt(Dim::Area, v));
        opt("Span", a.span_m, &|v| u.fmt(Dim::Length, v));
        opt("Length", a.length_m, &|v| u.fmt(Dim::Length, v));
        opt("Max speed", a.vmax_ms, &|v| u.fmt(Dim::Speed, v));
        opt("Cruise speed", a.cruise_ms, &|v| u.fmt(Dim::Speed, v));
        opt("Stall speed", a.stall_ms, &|v| u.fmt(Dim::Speed, v));
        opt("Range", a.range_km, &|v| format!("{v:.0} km"));
        opt("Ceiling", a.ceiling_m, &|v| u.fmt(Dim::Length, v));
        opt("Rotor diameter", a.rotor_diameter_m, &|v| {
            u.fmt(Dim::Length, v)
        });
        opt("Disc area", a.disc_area_m2, &|v| u.fmt(Dim::Area, v));
        opt("Thrust per engine", a.thrust_n, &|v| u.fmt(Dim::Force, v));
        opt("Thrust with afterburner", a.thrust_ab_n, &|v| {
            u.fmt(Dim::Force, v)
        });
        opt("Power per engine", a.power_w, &|v| {
            format!("{:.0} kW", v / 1000.0)
        });
        opt("Engines", a.n_engines.map(|n| n as f64), &|v| {
            format!("{v:.0}")
        });
        opt("W/S", a.wing_loading(), &|v| u.fmt(Dim::WingLoading, v));
        opt("T/W", a.thrust_to_weight(), &|v| format!("{v:.2}"));
        opt("P/W", a.power_to_weight(), &|v| power_loading(v, u));
        opt("We/W0", a.empty_fraction(), &|v| format!("{v:.2}"));
        opt("Disc loading", a.disc_loading(), &|v| {
            u.fmt(Dim::WingLoading, v)
        });
        opt("Aspect ratio", a.aspect_ratio(), &|v| format!("{v:.1}"));
        egui::Grid::new("fleet_detail")
            .num_columns(6)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                for (i, (k, v)) in rows.iter().enumerate() {
                    ui.label(RichText::new(*k).weak());
                    ui.label(RichText::new(v).strong());
                    if i % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Source: {}", a.source))
                .small()
                .weak(),
        );
        ui.label(
            RichText::new(format!("Licence: {}", licence_text(&a.licence)))
                .small()
                .weak(),
        );
    });
}

fn verdict_color(v: Verdict, p: &theme::Pal) -> Color32 {
    match v {
        Verdict::Typical => p.good,
        Verdict::High | Verdict::Low => p.warn,
        Verdict::Outlier => p.bad,
    }
}

/// Percentile bars with verdicts, shared by the tab and the Buildup card.
fn check_rows(ui: &mut egui::Ui, rows: &[MetricCheck], u: UnitSystem) {
    let p = theme::pal(ui.ctx());
    for r in rows {
        ui.horizontal(|ui| {
            ui.add_sized([150.0, 16.0], egui::Label::new(r.metric.label()));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(260.0, 14.0), egui::Sense::hover());
            let pt = ui.painter();
            pt.rect_filled(rect, 3.0, p.border);
            let lo = rect.left() + rect.width() * 0.10;
            let hi = rect.left() + rect.width() * 0.90;
            pt.rect_filled(
                egui::Rect::from_min_max(egui::pos2(lo, rect.top()), egui::pos2(hi, rect.bottom())),
                3.0,
                p.accent.gamma_multiply(0.22),
            );
            let x = rect.left() + rect.width() * (r.percentile / 100.0) as f32;
            pt.circle_filled(
                egui::pos2(x, rect.center().y),
                6.0,
                verdict_color(r.verdict, &p),
            );
            ui.label(
                RichText::new(format!("{:.0}% below", r.percentile.clamp(0.0, 100.0))).strong(),
            );
            ui.label(
                RichText::new(r.verdict.label())
                    .strong()
                    .color(verdict_color(r.verdict, &p)),
            );
            let (k, unit) = display(r.metric, u);
            let unit = if unit == "-" { String::new() } else { unit };
            ui.label(
                RichText::new(format!("median {} {unit}", fmt_val(r.median * k)))
                    .small()
                    .weak(),
            )
            .on_hover_text(format!(
                "Design {} {unit}; {} peers; middle 80% {} to {}; range {} to {}; nearest peer: {}",
                fmt_val(r.value * k),
                r.n,
                fmt_val(r.p10 * k),
                fmt_val(r.p90 * k),
                fmt_val(r.min * k),
                fmt_val(r.max * k),
                r.nearest
            ));
        });
    }
}

fn check_card(
    st: &mut State,
    ui: &mut egui::Ui,
    d: &DesignMetrics,
    propeller: Option<bool>,
    u: UnitSystem,
) {
    let mut flt = st.filter();
    let default = default_peers(propeller.unwrap_or(false));
    if flt.classes.is_empty() {
        flt.classes = default.classes;
    }
    if flt.propulsion.is_empty() {
        flt.propulsion = default.propulsion;
    }
    let rows: Vec<MetricCheck> = check_design(&st.db, &flt, d);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Where my design sits");
            crate::help::tip(ui, "fleet.percentile");
            ui.checkbox(&mut st.show_check, "show");
        });
        if !st.show_check {
            return;
        }
        if rows.is_empty() {
            ui.label("No peers for this selection. Widen the class or propulsion filters.");
            return;
        }
        ui.label(
            RichText::new(format!(
                "Peers: the {} aircraft selected on the left (default: fixed-wing with the same engine type). Pick one class for a sharper comparison.",
                st.db.filter(&flt).count()
            ))
            .small()
            .weak(),
        );
        check_rows(ui, &rows, u);
    });
}

fn table_card(st: &mut State, ui: &mut egui::Ui, shown: &[&Aircraft], u: UnitSystem) {
    let p = theme::pal(ui.ctx());
    let mut rows: Vec<&Aircraft> = shown.to_vec();
    let key = |a: &Aircraft| -> f64 {
        st.sort
            .metric()
            .and_then(|m| m.value(a))
            .unwrap_or(f64::NEG_INFINITY)
    };
    match st.sort {
        Col::Name => rows.sort_by_key(|a| a.name.to_lowercase()),
        Col::Class => rows.sort_by(|a, b| a.class.cmp(&b.class).then(a.name.cmp(&b.name))),
        _ => rows.sort_by(|a, b| key(a).total_cmp(&key(b))),
    }
    if !st.ascending {
        rows.reverse();
    }
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(
            ui,
            &format!(
                "{} aircraft (click a heading to sort, a row to select)",
                rows.len()
            ),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for c in Col::ALL {
                let arrow = if st.sort == c {
                    if st.ascending {
                        " ^"
                    } else {
                        " v"
                    }
                } else {
                    ""
                };
                let unit = c
                    .metric()
                    .filter(|m| !matches!(m, Metric::Year))
                    .map(|m| {
                        let (_, un) = display(m, u);
                        if un.is_empty() || un == "-" {
                            String::new()
                        } else {
                            format!(" {un}")
                        }
                    })
                    .unwrap_or_default();
                let r = ui.add_sized(
                    [c.width(), 20.0],
                    egui::Button::new(
                        RichText::new(format!("{}{unit}{arrow}", c.title()))
                            .strong()
                            .small(),
                    )
                    .frame(false),
                );
                if r.clicked() {
                    if st.sort == c {
                        st.ascending = !st.ascending;
                    } else {
                        st.sort = c;
                        st.ascending = matches!(c, Col::Name | Col::Class);
                    }
                }
            }
        });
        ui.separator();
        let row_h = 20.0;
        egui::ScrollArea::vertical()
            .id_salt("fleet_table")
            .min_scrolled_height(340.0)
            .max_height(380.0)
            .auto_shrink([false, true])
            .show_rows(ui, row_h, rows.len(), |ui, range| {
                for a in &rows[range] {
                    let sel = st.selected.as_deref() == Some(a.id.as_str());
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), row_h),
                        egui::Sense::click(),
                    );
                    if sel {
                        ui.painter()
                            .rect_filled(rect, 3.0, p.accent.gamma_multiply(0.22));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 3.0, p.card_hover);
                    }
                    let mut x = rect.left() + 4.0;
                    for c in Col::ALL {
                        let text = cell(a, c, u);
                        let col = if c == Col::Class {
                            class_color(a.class)
                        } else {
                            p.text
                        };
                        let align = if matches!(c, Col::Name | Col::Class) {
                            egui::Align2::LEFT_CENTER
                        } else {
                            egui::Align2::RIGHT_CENTER
                        };
                        let px = if matches!(c, Col::Name | Col::Class) {
                            x
                        } else {
                            x + c.width() - 14.0
                        };
                        let cell_rect = egui::Rect::from_min_size(
                            egui::pos2(x, rect.top()),
                            egui::vec2(c.width() - 4.0, row_h),
                        );
                        ui.painter().with_clip_rect(cell_rect).text(
                            egui::pos2(px, rect.center().y),
                            align,
                            text,
                            egui::FontId::proportional(13.0),
                            col,
                        );
                        x += c.width();
                    }
                    if resp.clicked() {
                        st.selected = Some(a.id.clone());
                    }
                    resp.on_hover_text(&a.source);
                }
            });
    });
}

// ---------------------------------------------------------------------------------------------
// Diagram overlay and Buildup card (used by tab_diagram).
// ---------------------------------------------------------------------------------------------

/// Class shown by default on the diagram: fighters for jets, light singles for propellers.
fn auto_class(power_axis: bool) -> Class {
    if power_axis {
        Class::GaSingle
    } else {
        Class::Fighter
    }
}

fn overlay_class(st: &State, power_axis: bool) -> Class {
    st.ov_class.unwrap_or_else(|| auto_class(power_axis))
}

/// The diagram's metric on the y axis.
fn axis_metric(power_axis: bool) -> Metric {
    if power_axis {
        Metric::PowerToWeight
    } else {
        Metric::ThrustToWeight
    }
}

/// Check box and class picker above the diagram.
pub fn overlay_bar(st: &mut State, ui: &mut egui::Ui, power_axis: bool) {
    let cl = overlay_class(st, power_axis);
    let n = st
        .db
        .filter(&Filter::class(cl))
        .filter(|a| a.wing_loading().is_some() && axis_metric(power_axis).value(a).is_some())
        .count();
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.ov_on, "Historical aircraft")
            .on_hover_text("Show real aircraft of one class as translucent points on this diagram (approximate public data).");
        ui.add_enabled_ui(st.ov_on, |ui| {
            egui::ComboBox::from_id_salt("fleet_overlay_class")
                .selected_text(format!("{} ({n})", cl.label()))
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(st.ov_class.is_none(), "Automatic (from the engine type)")
                        .clicked()
                    {
                        st.ov_class = None;
                    }
                    for (c, _) in st.db.class_counts() {
                        let has = st
                            .db
                            .filter(&Filter::class(c))
                            .any(|a| a.wing_loading().is_some() && axis_metric(power_axis).value(a).is_some());
                        if has && ui.selectable_label(st.ov_class == Some(c), c.label()).clicked() {
                            st.ov_class = Some(c);
                        }
                    }
                });
        });
        crate::help::tip(ui, "fleet.overlay");
    });
}

/// Points of the chosen class (plot coordinates: W/S in display units, T/W or P/W as is) inside the
/// plot window, as `(aircraft, x, y)`.
pub fn overlay_points(
    st: &State,
    power_axis: bool,
    kx: f64,
    x_max: f64,
    y_max: f64,
) -> Vec<(&Aircraft, f64, f64)> {
    if !st.ov_on {
        return Vec::new();
    }
    let m = axis_metric(power_axis);
    let cl = overlay_class(st, power_axis);
    st.db
        .aircraft
        .iter()
        .filter(|a| a.class == cl)
        .filter_map(|a| Some((a, a.wing_loading()? * kx, m.value(a)?)))
        .filter(|(_, x, y)| *x <= x_max && *y <= y_max)
        .collect()
}

/// Draw the overlay and return the aircraft nearest the pointer when it is within reach.
pub fn draw_overlay<'a>(
    pu: &mut egui_plot::PlotUi,
    pts: &[(&'a Aircraft, f64, f64)],
    class: Class,
    count_all: usize,
) -> Option<&'a Aircraft> {
    if pts.is_empty() {
        return None;
    }
    let v: Vec<[f64; 2]> = pts.iter().map(|q| [q.1, q.2]).collect();
    pu.points(
        Points::new(
            format!(
                "historical {} ({} of {count_all})",
                class.label(),
                pts.len()
            ),
            PlotPoints::from(v),
        )
        .shape(class_shape(class))
        .radius(5.0_f32)
        .color(class_color(class).gamma_multiply(0.75)),
    );
    let pc = pu.pointer_coordinate()?;
    let t = pu.transform();
    let ps = t.position_from_point(&pc);
    let mut best: (f32, Option<&Aircraft>) = (f32::MAX, None);
    for q in pts {
        let d = t
            .position_from_point(&PlotPoint::new(q.1, q.2))
            .distance(ps);
        if d < best.0 {
            best = (d, Some(q.0));
        }
    }
    (best.0 < 12.0).then_some(best.1).flatten()
}

/// Number of aircraft of the overlay class that have both loadings (for the "n of N" label).
pub fn overlay_total(st: &State, power_axis: bool) -> usize {
    let m = axis_metric(power_axis);
    st.db
        .filter(&Filter::class(overlay_class(st, power_axis)))
        .filter(|a| a.wing_loading().is_some() && m.value(a).is_some())
        .count()
}

pub fn overlay_class_of(st: &State, power_axis: bool) -> Class {
    overlay_class(st, power_axis)
}

/// Tooltip text for a hovered historical aircraft.
pub fn overlay_tip(ui: &mut egui::Ui, a: &Aircraft, u: UnitSystem) {
    aircraft_tip(ui, a, u);
}

/// "Design vs fleet" card for the Buildup tab: percentiles of the sized design among the aircraft of
/// one class (or all fixed-wing aircraft with the same engine type).
pub fn buildup_card(st: &mut State, ui: &mut egui::Ui, s: &acd_core::Solution, u: UnitSystem) {
    let Some(d) = DesignMetrics::from_solution(s) else {
        return;
    };
    let power_axis = s.axis_label.starts_with("P/W");
    let mut flt = default_peers(power_axis);
    if let Some(c) = st.bu_class {
        flt.classes = vec![c];
    }
    let rows = check_design(&st.db, &flt, &d);
    let peers = st.db.filter(&flt).count();
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::card_title(ui, "Design vs historical aircraft");
            crate::help::tip(ui, "fleet.percentile");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Compare with");
            egui::ComboBox::from_id_salt("fleet_buildup_class")
                .selected_text(
                    st.bu_class
                        .map_or("all fixed-wing, same engine type".to_string(), |c| {
                            c.label().to_string()
                        }),
                )
                .show_ui(ui, |ui| {
                    if ui.selectable_label(st.bu_class.is_none(), "All fixed-wing, same engine type").clicked() {
                        st.bu_class = None;
                    }
                    for (c, _) in st.db.class_counts() {
                        if ui.selectable_label(st.bu_class == Some(c), c.label()).clicked() {
                            st.bu_class = Some(c);
                        }
                    }
                });
            ui.label(RichText::new(format!("{peers} aircraft")).small().weak());
        });
        if rows.is_empty() {
            ui.label("No peers for this class and engine type.");
            return;
        }
        check_rows(ui, &rows, u);
        ui.label(
            RichText::new("Percentile = share of the historical aircraft below your design. Approximate public data; see the Aircraft database tab for sources.")
                .small()
                .weak(),
        );
    });
}

/// A power loading (W/N) in the project's units.
fn power_loading(w_per_n: f64, u: UnitSystem) -> String {
    match u {
        UnitSystem::Si => format!("{w_per_n:.1} W/N"),
        UnitSystem::Imperial => format!(
            "{:.3} hp/lbf",
            w_per_n * crate::tab_diagram::HP_PER_LBF_PER_W_PER_N
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_builds_and_filters() {
        let st = State::default();
        assert!(st.db.len() >= 250);
        let shown = st.db.filter(&st.filter()).count();
        let fighters = st
            .db
            .aircraft
            .iter()
            .filter(|a| a.class == Class::Fighter)
            .count();
        assert_eq!(shown, fighters);
    }

    #[test]
    fn overlay_points_respect_the_plot_window_and_the_toggle() {
        let mut st = State::default();
        assert!(overlay_points(&st, false, 1.0, 1e9, 1e9).is_empty());
        st.ov_on = true;
        let all = overlay_points(&st, false, 1.0, 1e9, 1e9);
        assert!(all.len() > 50, "{}", all.len());
        let some = overlay_points(&st, false, 1.0, 4000.0, 0.5);
        assert!(!some.is_empty() && some.len() < all.len());
        assert!(some.iter().all(|(_, x, y)| *x <= 4000.0 && *y <= 0.5));
        // propeller axis defaults to light singles with P/W
        let p = overlay_points(&st, true, 1.0, 1e9, 1e9);
        assert!(p.iter().all(|(a, _, _)| a.class == Class::GaSingle));
    }

    #[test]
    fn display_factors_follow_units() {
        let (k, unit) = display(Metric::Mtow, UnitSystem::Imperial);
        assert!((k - 1.0 / 0.45359237).abs() < 1e-9 && unit == "lb");
        let (k, unit) = display(Metric::ThrustToWeight, UnitSystem::Imperial);
        assert_eq!((k, unit.as_str()), (1.0, "-"));
    }

    #[test]
    fn tab_renders_without_panic_for_every_preset() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        for (_, x, y, lx, ly) in PRESETS {
            st.x = x;
            st.y = y;
            st.log_x = lx;
            st.log_y = ly;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let db = st.db.clone();
                    let flt = st.filter();
                    let shown: Vec<&Aircraft> = db.filter(&flt).collect();
                    plot_card(&mut st, ui, &shown, &flt, None, UnitSystem::Si);
                });
            });
        }
    }

    #[test]
    fn classes_with_blank_wing_area_render_without_panic() {
        let ctx = egui::Context::default();
        let mut st = State::default();
        for c in [Class::Uav, Class::Vtol, Class::Tiltrotor, Class::Airliner] {
            st.classes = vec![c];
            for (_, x, y, lx, ly) in PRESETS {
                st.x = x;
                st.y = y;
                st.log_x = lx;
                st.log_y = ly;
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let db = st.db.clone();
                        let flt = st.filter();
                        let shown: Vec<&Aircraft> = db.filter(&flt).collect();
                        plot_card(&mut st, ui, &shown, &flt, None, UnitSystem::Si);
                    });
                });
            }
        }
    }
}
