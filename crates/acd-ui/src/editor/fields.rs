//! Units-aware numeric fields. The project always stores SI; these widgets show and accept the
//! app's current unit system, and also accept typed units ("5000 ft", "250 kt").
//!
//! No value is clamped: [`Rule`] only produces an inline error (red) for values the solver
//! cannot use, and `typ` produces a soft amber warning for values outside the usual range.

use crate::help;
use acd_core::units::{parse_quantity, Dim, UnitSystem};
use eframe::egui::{self, Color32, DragValue, RichText, Stroke, StrokeKind, Ui};
use std::cell::{Cell, RefCell};

/// What a field measures; decides display unit, label and parser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum U {
    /// Dimensionless.
    None,
    Dim(Dim),
    /// Rate of climb: m/s or ft/min.
    Rate,
    /// Mission range: km or nmi.
    Range,
    /// Fixed label, no conversion (W/N, kg/m2, ...).
    Label(&'static str),
    /// Mass per unit area: kg/m2 or lb/ft2.
    MassPerArea,
    /// Power per unit weight: W/N or hp/lbf.
    PowerLoading,
}

impl U {
    /// `(display units per SI unit, label, dimension used for typed units)`.
    pub fn conv(self, sys: UnitSystem) -> (f64, &'static str, Option<Dim>) {
        match self {
            U::None => (1.0, "", None),
            U::Label(l) => (1.0, l, None),
            U::MassPerArea => match sys {
                UnitSystem::Si => (1.0, "kg/m²", None),
                UnitSystem::Imperial => (crate::tab_diagram::LB_FT2_PER_KG_M2, "lb/ft²", None),
            },
            U::PowerLoading => match sys {
                UnitSystem::Si => (1.0, "W/N", None),
                UnitSystem::Imperial => {
                    (crate::tab_diagram::HP_PER_LBF_PER_W_PER_N, "hp/lbf", None)
                }
            },
            // Endurances and combat times are tens of minutes; hours read as 0.33333.
            U::Dim(Dim::Time) => (1.0 / 60.0, "min", Some(Dim::Time)),
            U::Dim(d) => {
                let (f, l) = sys.show(d, 1.0);
                (f, l, Some(d))
            }
            U::Rate => match sys {
                UnitSystem::Si => (1.0, "m/s", Some(Dim::Speed)),
                UnitSystem::Imperial => (60.0 / 0.3048, "ft/min", Some(Dim::Speed)),
            },
            U::Range => match sys {
                UnitSystem::Si => (0.001, "km", Some(Dim::Length)),
                UnitSystem::Imperial => (1.0 / 1852.0, "nmi", Some(Dim::Length)),
            },
        }
    }
}

pub fn to_display(u: U, sys: UnitSystem, si: f64) -> f64 {
    si * u.conv(sys).0
}

/// Parse user text to SI. A bare number is in the displayed unit; "<number> <unit>" is any unit
/// of the right dimension.
pub fn parse_input(u: U, sys: UnitSystem, text: &str) -> Result<f64, String> {
    let (f, _, dim) = u.conv(sys);
    let t = text.trim();
    let v = match (t.parse::<f64>(), dim) {
        (Ok(x), _) => x / f,
        (Err(_), Some(d)) => parse_quantity(t, d).map_err(|e| e.to_string())?,
        (Err(_), None) => return Err(format!("cannot read '{t}' as a number")),
    };
    if v.is_finite() {
        Ok(v)
    } else {
        Err("value must be finite".into())
    }
}

/// About five significant digits, no trailing zeros.
pub fn format_sig(v: f64) -> String {
    if !v.is_finite() {
        return format!("{v}");
    }
    if v == 0.0 {
        return "0".into();
    }
    let mag = v.abs().log10().floor() as i32;
    if !(-4..=9).contains(&mag) {
        return format!("{v:.4e}");
    }
    let dec = (4 - mag).clamp(0, 9) as usize;
    let s = format!("{v:.dec$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Hard validity rule (SI values).
#[derive(Clone, Copy, Debug)]
pub enum Rule {
    Any,
    Pos,
    NonNeg,
    /// 0 < x <= 1
    Frac,
    /// 0 < x <= 1.2 (what `Project::validate` accepts for beta)
    Beta,
    Min(f64),
    /// lo <= x <= hi
    Range(f64, f64),
}

pub fn check(rule: Rule, v: f64) -> Option<&'static str> {
    if !v.is_finite() {
        return Some("must be a finite number");
    }
    match rule {
        Rule::Any => None,
        Rule::Pos if v <= 0.0 => Some("must be greater than 0"),
        Rule::NonNeg if v < 0.0 => Some("must not be negative"),
        Rule::Frac if !(v > 0.0 && v <= 1.0) => Some("must be in (0, 1]"),
        Rule::Beta if !(v > 0.0 && v <= 1.2) => Some("must be in (0, 1.2]"),
        Rule::Min(m) if v < m => Some("below the minimum allowed"),
        Rule::Range(lo, hi) if !(lo..=hi).contains(&v) => Some("outside the allowed range"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub struct Spec {
    pub unit: U,
    pub rule: Rule,
    /// Typical SI range; outside gives a soft warning only.
    pub typ: Option<(f64, f64)>,
}

impl Spec {
    pub const fn new(unit: U, rule: Rule) -> Spec {
        Spec {
            unit,
            rule,
            typ: None,
        }
    }
    pub const fn typ(mut self, lo: f64, hi: f64) -> Spec {
        self.typ = Some((lo, hi));
        self
    }
}

/// Per-frame context shared by all fields.
pub struct Cx<'a> {
    pub sys: UnitSystem,
    /// JSON of the project the editor started from (for "reset to loaded value").
    pub base: &'a serde_json::Value,
    pub errors: Cell<usize>,
    pub parse_err: RefCell<Option<String>>,
    /// A new project's assumed values and required inputs (see `acd_core::draft`).
    pub draft: Option<acd_core::draft::Draft>,
    /// Fields the user set this frame; the editor removes them from the draft afterwards.
    pub touched: RefCell<Vec<String>>,
}

pub const RED: Color32 = Color32::from_rgb(220, 70, 70);
pub const AMBER: Color32 = Color32::from_rgb(220, 160, 40);

fn outline(ui: &Ui, r: &egui::Response, c: Color32) {
    ui.painter().rect_stroke(
        r.rect.expand(1.0),
        3.0_f32,
        Stroke::new(1.5_f32, c),
        StrokeKind::Outside,
    );
}

/// Reset-to-loaded button; returns the base value when clicked.
fn reset_button(
    ui: &mut Ui,
    base: Option<f64>,
    cur: f64,
    shown: impl Fn(f64) -> String,
) -> Option<f64> {
    let b = base?;
    if (b - cur).abs() <= 1e-12 * b.abs().max(cur.abs()).max(1e-300) {
        return None;
    }
    let r = ui
        .small_button("reset")
        .on_hover_text(format!("Reset to loaded value ({})", shown(b)));
    r.clicked().then_some(b)
}

/// A drag/type numeric field for an SI `f64`. `path` is the JSON pointer of the field in the
/// project (e.g. `/aero/cd0`) used to find the loaded value.
pub fn num(ui: &mut Ui, cx: &Cx, path: &str, v: &mut f64, spec: Spec) -> bool {
    let (f, label, _) = spec.unit.conv(cx.sys);
    let sys = cx.sys;
    let unit = spec.unit;
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let speed = if *v == 0.0 { 0.01 / f } else { v.abs() * 0.004 };
        let mut dv = DragValue::new(v)
            .speed(speed)
            .custom_formatter(move |x, _| format_sig(x * f))
            .custom_parser(|s| match parse_input(unit, sys, s) {
                Ok(x) => Some(x),
                Err(e) => {
                    *cx.parse_err.borrow_mut() = Some(format!("'{}': {e}", s.trim()));
                    None
                }
            });
        if !label.is_empty() {
            dv = dv.suffix(format!(" {label}"));
        }
        let r = ui.add(dv);
        changed = r.changed();
        let err = check(spec.rule, *v);
        if let Some(e) = err {
            cx.errors.set(cx.errors.get() + 1);
            outline(ui, &r, RED);
            ui.label(RichText::new(e).small().color(RED));
        } else if let Some((lo, hi)) = spec.typ {
            if *v < lo || *v > hi {
                outline(ui, &r, AMBER);
                r.on_hover_text(format!(
                    "Outside the usual range {} to {} {label}. Allowed, but check it.",
                    format_sig(lo * f),
                    format_sig(hi * f)
                ));
            }
        }
        let base = cx.base.pointer(path).and_then(|b| b.as_f64());
        if let Some(b) = reset_button(ui, base, *v, |b| format!("{} {label}", format_sig(b * f))) {
            *v = b;
            changed = true;
        }
        if changed {
            cx.touched.borrow_mut().push(path.to_string());
        }
        draft_badge(ui, cx, path, &format!("{} {label}", format_sig(*v * f)));
    });
    changed
}

/// "default" badge on a value that is still the class's assumed starting value, and "required" with a
/// "Use as is" button on an input the user must give before the design is sized.
fn draft_badge(ui: &mut Ui, cx: &Cx, path: &str, shown: &str) {
    let Some(d) = &cx.draft else { return };
    if d.is_required(path) {
        ui.label(RichText::new("required").small().color(AMBER));
        if ui
            .small_button("Use as is")
            .on_hover_text(format!(
                "{shown} is only a starting value for the {} class. Click to accept it, or type your own.",
                d.class_label()
            ))
            .clicked()
        {
            cx.touched.borrow_mut().push(path.to_string());
        }
    } else if d.is_default(path) {
        ui.label(RichText::new("default").small().weak()).on_hover_text(format!(
            "Assumed: typical for the {} class ({shown}). Edit it to make it yours; assumed values are listed in the report.",
            d.class_label()
        ));
    }
}

/// Grid size and similar counts.
pub fn count(ui: &mut Ui, cx: &Cx, path: &str, v: &mut usize, min: usize, max: usize) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let r = crate::controls::underlined(ui, |ui| ui.add(DragValue::new(v).speed(1.0)));
        changed = r.changed();
        if *v < min || *v > max {
            cx.errors.set(cx.errors.get() + 1);
            outline(ui, &r, RED);
            ui.label(
                RichText::new(format!("use {min} to {max}"))
                    .small()
                    .color(RED),
            );
        }
        if let Some(b) = cx.base.pointer(path).and_then(|b| b.as_u64()) {
            if b as usize != *v
                && ui
                    .small_button("reset")
                    .on_hover_text(format!("Reset to loaded value ({b})"))
                    .clicked()
            {
                *v = b as usize;
                changed = true;
            }
        }
    });
    changed
}

/// Optional number: a checkbox ("override") plus a field. `default` is used when switched on.
pub fn opt_num(
    ui: &mut Ui,
    cx: &Cx,
    path: &str,
    v: &mut Option<f64>,
    default: f64,
    spec: Spec,
) -> bool {
    opt_num_note(ui, cx, path, v, default, spec, None)
}

/// Like [`opt_num`] with custom text for the "not overridden" state.
#[allow(clippy::too_many_arguments)]
pub fn opt_num_note(
    ui: &mut Ui,
    cx: &Cx,
    path: &str,
    v: &mut Option<f64>,
    default: f64,
    spec: Spec,
    note: Option<&str>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut on = v.is_some();
        if ui
            .checkbox(&mut on, "")
            .on_hover_text("Override the built-in value")
            .changed()
        {
            *v = on.then_some(default);
            changed = true;
        }
        match v {
            Some(x) => changed |= num(ui, cx, path, x, spec),
            None => {
                let (f, l, _) = spec.unit.conv(cx.sys);
                let t = note.map_or_else(
                    || format!("auto ({} {l})", format_sig(default * f)),
                    |n| format!("auto ({n})"),
                );
                ui.label(RichText::new(t).weak());
            }
        }
    });
    changed
}

/// One form row inside a `Grid`: label with help tip, then the widget.
pub fn row(ui: &mut Ui, label: &str, topic: &str, add: impl FnOnce(&mut Ui) -> bool) -> bool {
    let label_resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            help::labelled(ui, label, topic);
        })
        .response;
    crate::focus::row(ui, label, &label_resp);
    let c = add(ui);
    ui.end_row();
    c
}

/// Mach or true airspeed. Mach wins when both are present (as in the solver).
pub fn mach_or_speed(
    ui: &mut Ui,
    cx: &Cx,
    base: &str,
    alt_m: f64,
    mach: &mut Option<f64>,
    speed: &mut Option<acd_core::units::Speed>,
) -> bool {
    let mut changed = false;
    let a = acd_core::atmosphere::isa(alt_m).sound_speed;
    ui.horizontal(|ui| {
        let is_mach = mach.is_some();
        let mut m = is_mach;
        egui::ComboBox::from_id_salt(format!("{base}/ms"))
            .width(64.0)
            .selected_text(if m { "Mach" } else { "Speed" })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut m, true, "Mach");
                ui.selectable_value(&mut m, false, "Speed");
            });
        if m != is_mach {
            changed = true;
            if m {
                *mach = Some(speed.map_or(0.8, |s| s.0 / a));
                *speed = None;
            } else {
                *speed = Some(acd_core::units::Qty(mach.unwrap_or(0.8) * a));
                *mach = None;
            }
        }
        if let Some(x) = mach {
            changed |= num(
                ui,
                cx,
                &format!("{base}/mach"),
                x,
                Spec::new(U::None, Rule::NonNeg).typ(0.05, 3.5),
            );
            ui.label(
                RichText::new(format!(
                    "= {} {}",
                    format_sig(to_display(U::Dim(Dim::Speed), cx.sys, *x * a)),
                    U::Dim(Dim::Speed).conv(cx.sys).1
                ))
                .weak(),
            );
        } else if let Some(s) = speed {
            changed |= num(
                ui,
                cx,
                &format!("{base}/speed"),
                &mut s.0,
                Spec::new(U::Dim(Dim::Speed), Rule::Pos),
            );
            ui.label(RichText::new(format!("= M {}", format_sig(s.0 / a))).weak());
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_units_and_bare_numbers() {
        let u = U::Dim(Dim::Length);
        // Bare numbers are in the displayed unit.
        assert!((parse_input(u, UnitSystem::Imperial, "5000").unwrap() - 1524.0).abs() < 1e-9);
        assert_eq!(parse_input(u, UnitSystem::Si, "5000").unwrap(), 5000.0);
        // Typed units win.
        assert!((parse_input(u, UnitSystem::Si, "5000 ft").unwrap() - 1524.0).abs() < 1e-9);
        assert!(
            (parse_input(U::Dim(Dim::Speed), UnitSystem::Si, "250 kt").unwrap() - 128.611).abs()
                < 1e-2
        );
        assert!((parse_input(U::Rate, UnitSystem::Imperial, "1000").unwrap() - 5.08).abs() < 1e-9);
        assert!(
            (parse_input(U::Range, UnitSystem::Si, "400 nmi").unwrap() - 740_800.0).abs() < 1e-6
        );
        // Errors are messages, not panics.
        assert!(parse_input(u, UnitSystem::Si, "5 kg").is_err());
        assert!(parse_input(u, UnitSystem::Si, "abc").is_err());
        assert!(parse_input(u, UnitSystem::Si, "inf").is_err());
        assert!(parse_input(U::None, UnitSystem::Si, "3 ft").is_err());
    }

    #[test]
    fn display_round_trip() {
        let units = [
            U::None,
            U::Dim(Dim::Length),
            U::Dim(Dim::Speed),
            U::Dim(Dim::Mass),
            U::Dim(Dim::Time),
            U::Dim(Dim::WingLoading),
            U::Dim(Dim::Sfc),
            U::Rate,
            U::Range,
        ];
        for sys in [UnitSystem::Si, UnitSystem::Imperial] {
            for u in units {
                for si in [0.0, 0.0123, 1.0, 77.7, 12_345.6, 3.0e6] {
                    let text = format_sig(to_display(u, sys, si));
                    let back = parse_input(u, sys, &text).unwrap();
                    assert!(
                        (back - si).abs() <= 2e-4 * si.abs().max(1e-9),
                        "{u:?} {sys:?} {si} -> {text} -> {back}"
                    );
                }
            }
        }
    }

    #[test]
    fn sig_format_and_rules() {
        assert_eq!(format_sig(0.02), "0.02");
        assert_eq!(format_sig(35000.0), "35000");
        assert_eq!(format_sig(1.0 / 3.0), "0.33333");
        assert!(check(Rule::Pos, 0.0).is_some());
        assert!(check(Rule::Frac, 1.0).is_none());
        assert!(check(Rule::Beta, 1.3).is_some());
        assert!(check(Rule::Any, f64::NAN).is_some());
        // No clamping: an out-of-range but valid value passes.
        assert!(check(Rule::Pos, 1.0e9).is_none());
    }
}
