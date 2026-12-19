//! The collapsible Inputs areas of the carrier and IR signature cards on the Design studies tab.
//!
//! Each area edits a clone of the project's table with the editor's units-aware fields and
//! returns an [`Action`] when anything changed; the app stores it and re-solves, so the result
//! cards below update live. Undo is not wired: the editor's history lives in the Editor tab and
//! restarts whenever the project is changed from outside it, which includes this tab.

use crate::tab_editor::editor::fields::{self, Cx, Rule, Spec, U};
use crate::tab_studies::Action;
use crate::{controls, theme};
use acd_core::carrier::CarrierInputs;
use acd_core::ir_signature::{Band, IrSignatureInputs};
use acd_core::units::{Dim, Mass, Qty, Speed, UnitSystem};
use eframe::egui::{self, RichText, Ui};
use std::cell::{Cell, RefCell};

const CARRIER_TOPIC: &str = "studies.carrier_inputs";
const IR_TOPIC: &str = "studies.ir_inputs";

/// Default end speed (m/s) of an arresting-gear limit when it is switched on: 110 kt of the
/// trainer example is a launch value, so use a landing-sized PLACEHOLDER instead.
const ARREST_SPEED_MS: f64 = 60.0;
/// Default landing mass (kg) of an arresting-gear limit when switched on (PLACEHOLDER).
const ARREST_MASS_KG: f64 = 10_000.0;

fn spec(unit: U, rule: Rule) -> Spec {
    Spec::new(unit, rule)
}

/// The arresting-gear limit is a pair (mass, speed): both or neither (the solver rejects one).
pub fn set_arresting_limit(c: &mut CarrierInputs, on: bool) {
    if on {
        c.arresting_limit_mass = c.arresting_limit_mass.or(Some(Qty(ARREST_MASS_KG)));
        c.arresting_limit_speed = c.arresting_limit_speed.or(Some(Qty(ARREST_SPEED_MS)));
    } else {
        c.arresting_limit_mass = None;
        c.arresting_limit_speed = None;
    }
}

/// Append a band: a copy of the last one (a sensible start), or a MWIR band when there is none.
pub fn band_add(bands: &mut Vec<Band>) {
    let new = bands.last().cloned().unwrap_or(Band {
        name: "MWIR".into(),
        lambda_min_um: 3.0,
        lambda_max_um: 5.0,
        nei_w_m2: 1.0e-10,
        ..Band::default()
    });
    bands.push(Band {
        name: format!("{} copy", new.name),
        ..new
    });
}

/// Remove band `i`; the last remaining band is kept (the solver needs at least one).
pub fn band_remove(bands: &mut Vec<Band>, i: usize) -> bool {
    if bands.len() <= 1 || i >= bands.len() {
        return false;
    }
    bands.remove(i);
    true
}

/// Insert a copy of band `i` right after it.
pub fn band_duplicate(bands: &mut Vec<Band>, i: usize) -> bool {
    let Some(b) = bands.get(i).cloned() else {
        return false;
    };
    bands.insert(
        i + 1,
        Band {
            name: format!("{} copy", b.name),
            ..b
        },
    );
    true
}

/// Optional SI quantity: enable checkbox plus value editor.
fn opt_qty<const D: u8>(
    ui: &mut Ui,
    cx: &Cx,
    path: &str,
    v: &mut Option<Qty<D>>,
    default: f64,
    s: Spec,
) -> bool {
    let mut x = v.map(|q| q.0);
    let ch = fields::opt_num(ui, cx, path, &mut x, default, s);
    *v = x.map(Qty);
    ch
}

fn opt_note(
    ui: &mut Ui,
    cx: &Cx,
    path: &str,
    v: &mut Option<f64>,
    default: f64,
    s: Spec,
    note: &str,
) -> bool {
    fields::opt_num_note(ui, cx, path, v, default, s, Some(note))
}

pub(crate) fn form(ui: &mut Ui, id: impl std::hash::Hash, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([14.0, 5.0])
        .min_col_width(290.0)
        .show(ui, add);
}

/// Shared frame: header, intro, the validation message and the parse error line.
pub(crate) fn area(
    ui: &mut Ui,
    title: &str,
    topic: &str,
    intro: &str,
    units: UnitSystem,
    check: impl FnOnce() -> Result<(), String>,
    body: impl FnOnce(&mut Ui, &Cx) -> bool,
) -> bool {
    let base = serde_json::Value::Null;
    let cx = Cx {
        sys: units,
        base: &base,
        errors: Cell::new(0),
        parse_err: RefCell::new(None),
        draft: None,
        touched: RefCell::new(Vec::new()),
    };
    let mut changed = false;
    egui::CollapsingHeader::new(title)
        .default_open(false)
        .show(ui, |ui| {
            theme::caption(ui, intro, topic);
            ui.add_space(4.0);
            changed = body(ui, &cx);
            if let Some(e) = cx.parse_err.borrow().as_ref() {
                ui.label(RichText::new(e).small().color(theme::pal(ui.ctx()).bad));
            }
        });
    // The solver note repeats this, but only after the solve; show it while typing.
    if let Err(e) = check() {
        let p = theme::pal(ui.ctx());
        ui.add(egui::Label::new(RichText::new(e).small().color(p.bad)).wrap());
    }
    changed
}

/// The Inputs area of the carrier card. Returns the edit action when a value changed.
pub fn carrier_inputs(ui: &mut Ui, units: UnitSystem, inp: &CarrierInputs) -> Option<Action> {
    let mut c = inp.clone();
    let t = CARRIER_TOPIC;
    let ch = area(
        ui,
        "Inputs",
        t,
        "Every [carrier] input. Edits re-solve the report below; save the project to keep them. Most defaults are PLACEHOLDERs.",
        units,
        || inp.check(),
        |ui, cx| {
            let spd = U::Dim(Dim::Speed);
            let len = U::Dim(Dim::Length);
            let none = U::None;
            let mut ch = false;
            theme::card_title(ui, "Launch");
            form(ui, "ed_carrier_launch", |ui| {
                ch |= fields::row(ui, "Catapult end speed", t, |ui| {
                    opt_qty(ui, cx, "/carrier/catapult_end_speed", &mut c.catapult_end_speed, 56.6, spec(spd, Rule::Pos).typ(30.0, 100.0))
                });
                ch |= fields::row(ui, "Thrust speed gain", t, |ui| {
                    fields::num(ui, cx, "/carrier/thrust_speed_gain", &mut c.thrust_speed_gain.0, spec(spd, Rule::NonNeg).typ(1.5, 5.2))
                });
                ch |= fields::row(ui, "Ship speed", t, |ui| {
                    fields::num(ui, cx, "/carrier/ship_speed", &mut c.ship_speed.0, spec(spd, Rule::NonNeg).typ(0.0, 18.0))
                });
                ch |= fields::row(ui, "Headwind", t, |ui| {
                    fields::num(ui, cx, "/carrier/headwind", &mut c.headwind.0, spec(spd, Rule::Any))
                });
                ch |= fields::row(ui, "Wind over deck", t, |ui| {
                    let auto = c.ship_speed.0 + c.headwind.0;
                    let mut v = c.wind_over_deck.map(|q| q.0);
                    let r = fields::opt_num_note(ui, cx, "/carrier/wind_over_deck", &mut v, auto, spec(spd, Rule::Any), Some("ship speed + headwind"));
                    c.wind_over_deck = v.map(Qty);
                    r
                });
                ch |= fields::row(ui, "Launch speed margin over stall", t, |ui| {
                    fields::num(ui, cx, "/carrier/launch_speed_margin", &mut c.launch_speed_margin, spec(none, Rule::Range(1.0, 1.5)).typ(1.05, 1.2))
                });
                ch |= fields::row(ui, "Air density (kg/m3)", t, |ui| {
                    fields::num(ui, cx, "/carrier/air_density_kg_m3", &mut c.air_density_kg_m3, spec(none, Rule::Range(0.5, 1.5)).typ(1.0, 1.25))
                });
            });
            ui.add_space(6.0);
            theme::card_title(ui, "Landing");
            form(ui, "ed_carrier_landing", |ui| {
                ch |= fields::row(ui, "Landing mass fraction", t, |ui| {
                    fields::num(ui, cx, "/carrier/landing_mass_fraction", &mut c.landing_mass_fraction, spec(none, Rule::Frac))
                });
                ch |= fields::row(ui, "Approach margin over stall", t, |ui| {
                    fields::num(ui, cx, "/carrier/approach_margin", &mut c.approach_margin, spec(none, Rule::Range(1.0, 1.5)).typ(1.1, 1.3))
                });
                ch |= fields::row(ui, "Glideslope (deg)", t, |ui| {
                    fields::num(ui, cx, "/carrier/glideslope_deg", &mut c.glideslope_deg, spec(none, Rule::Range(0.0, 10.0)).typ(2.5, 4.0))
                });
                ch |= fields::row(ui, "Gear sink rate capability", t, |ui| {
                    opt_qty(ui, cx, "/carrier/sink_rate_capability", &mut c.sink_rate_capability, 6.0, spec(U::Rate, Rule::Pos))
                });
                ch |= fields::row(ui, "Arresting gear limit", t, |ui| {
                    let mut on = c.arresting_limit_mass.is_some() || c.arresting_limit_speed.is_some();
                    let mut r = false;
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, "").on_hover_text("Both mass and engaging speed, or neither").changed() {
                            set_arresting_limit(&mut c, on);
                            r = true;
                        }
                        if !on {
                            ui.label(RichText::new("none").weak());
                        }
                    });
                    r
                });
                if c.arresting_limit_mass.is_some() {
                    ch |= fields::row(ui, "   Limit landing mass", t, |ui| {
                        let mut v = c.arresting_limit_mass;
                        let r = fields::num(ui, cx, "/carrier/arresting_limit_mass", &mut v.get_or_insert(Mass::default()).0, spec(U::Dim(Dim::Mass), Rule::Pos));
                        c.arresting_limit_mass = v;
                        r
                    });
                    ch |= fields::row(ui, "   Limit engaging speed", t, |ui| {
                        let mut v = c.arresting_limit_speed;
                        let r = fields::num(ui, cx, "/carrier/arresting_limit_speed", &mut v.get_or_insert(Speed::default()).0, spec(spd, Rule::Pos));
                        c.arresting_limit_speed = v;
                        r
                    });
                }
            });
            ui.add_space(6.0);
            theme::card_title(ui, "Ground roll and austere field");
            form(ui, "ed_carrier_roll", |ui| {
                ch |= fields::row(ui, "Deck run available", t, |ui| {
                    opt_qty(ui, cx, "/carrier/deck_run_available", &mut c.deck_run_available, 100.0, spec(len, Rule::Pos))
                });
                ch |= fields::row(ui, "Rotation time (s)", t, |ui| {
                    fields::num(ui, cx, "/carrier/rotation_time_s", &mut c.rotation_time_s, spec(none, Rule::Range(0.0, 10.0)).typ(1.0, 3.0))
                });
                ch |= fields::row(ui, "Rolling friction", t, |ui| {
                    fields::num(ui, cx, "/carrier/rolling_friction", &mut c.rolling_friction, spec(none, Rule::Range(0.0, 0.5)))
                });
                ch |= fields::row(ui, "Ground-roll CL", t, |ui| {
                    fields::num(ui, cx, "/carrier/ground_cl", &mut c.ground_cl, spec(none, Rule::Range(0.0, 1.0)))
                });
                ch |= fields::row(ui, "Field length available", t, |ui| {
                    opt_qty(ui, cx, "/carrier/field_length_available", &mut c.field_length_available, 500.0, spec(len, Rule::Pos))
                });
                ch |= fields::row(ui, "Surface CBR (%)", t, |ui| {
                    opt_note(ui, cx, "/carrier/cbr", &mut c.cbr, 6.0, spec(none, Rule::Pos), "no flotation check")
                });
                ch |= fields::row(ui, "Allowable psi per CBR", t, |ui| {
                    fields::num(ui, cx, "/carrier/psi_per_cbr", &mut c.psi_per_cbr, spec(none, Rule::Pos))
                });
                ch |= fields::row(ui, "Tire pressure (0 = from landing gear)", t, |ui| {
                    fields::num(ui, cx, "/carrier/tire_pressure_kpa", &mut c.tire_pressure_kpa, spec(U::Label("kPa"), Rule::NonNeg))
                });
                ch |= fields::row(ui, "Main wheel load (0 = from landing gear)", t, |ui| {
                    fields::num(ui, cx, "/carrier/main_wheel_load_kg", &mut c.main_wheel_load_kg, spec(U::Label("kg"), Rule::NonNeg))
                });
            });
            ch
        },
    );
    (ch && c != *inp).then(|| Action::EditCarrier(Box::new(c)))
}

/// The Inputs area of the IR signature card. Returns the edit action when a value changed.
pub fn ir_inputs(ui: &mut Ui, units: UnitSystem, inp: &IrSignatureInputs) -> Option<Action> {
    let mut c = inp.clone();
    let t = IR_TOPIC;
    let ch = area(
        ui,
        "Inputs",
        t,
        "Every [ir_signature] input and the detector bands. Edits re-solve the report below; save the project to keep them. Emissivities, temperature fractions and extinction are PLACEHOLDERs.",
        units,
        || inp.check(),
        |ui, cx| {
            let none = U::None;
            let kelvin = U::Label("K");
            let mut ch = false;
            theme::card_title(ui, "Source");
            form(ui, "ed_ir_source", |ui| {
                ch |= fields::row(ui, "Exhaust temperature", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/exhaust_temperature_k", &mut c.exhaust_temperature_k, spec(kelvin, Rule::Pos).typ(400.0, 2200.0))
                });
                ch |= fields::row(ui, "Nozzle exit area per engine", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/nozzle_area", &mut c.nozzle_area.0, spec(U::Dim(Dim::Area), Rule::Pos))
                });
                ch |= fields::row(ui, "Engines", t, |ui| {
                    opt_note(ui, cx, "/ir_signature/engines", &mut c.engines, 1.0, spec(none, Rule::Min(1.0)), "installation or 1")
                });
                ch |= fields::row(ui, "Tailpipe temperature fraction", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/tailpipe_temperature_fraction", &mut c.tailpipe_temperature_fraction, spec(none, Rule::Frac))
                });
                ch |= fields::row(ui, "Tailpipe emissivity", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/tailpipe_emissivity", &mut c.tailpipe_emissivity, spec(none, Rule::Range(0.0, 1.0)))
                });
                ch |= fields::row(ui, "Plume temperature fraction", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/plume_temperature_fraction", &mut c.plume_temperature_fraction, spec(none, Rule::Frac))
                });
                ch |= fields::row(ui, "Plume emissivity", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/plume_emissivity", &mut c.plume_emissivity, spec(none, Rule::Range(0.0, 1.0)))
                });
                ch |= fields::row(ui, "Plume length (nozzle diameters)", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/plume_length_diameters", &mut c.plume_length_diameters, spec(none, Rule::NonNeg))
                });
                ch |= fields::row(ui, "Aspect from tail (deg)", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/aspect_deg", &mut c.aspect_deg, spec(none, Rule::Range(0.0, 90.0)))
                });
                ch |= fields::row(ui, "Heated skin area", t, |ui| {
                    opt_qty(ui, cx, "/ir_signature/skin_area", &mut c.skin_area, 10.0, spec(U::Dim(Dim::Area), Rule::Pos))
                });
                ch |= fields::row(ui, "Skin emissivity", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/skin_emissivity", &mut c.skin_emissivity, spec(none, Rule::Range(0.0, 1.0)))
                });
                ch |= fields::row(ui, "Recovery factor", t, |ui| {
                    fields::num(ui, cx, "/ir_signature/recovery_factor", &mut c.recovery_factor, spec(none, Rule::Frac))
                });
            });
            ui.add_space(6.0);
            theme::card_title(ui, "Flight condition and goal");
            form(ui, "ed_ir_flight", |ui| {
                ch |= fields::row(ui, "Altitude", t, |ui| {
                    let mut v = c.altitude.map(|q| q.0);
                    let r = fields::opt_num_note(ui, cx, "/ir_signature/altitude", &mut v, 5000.0, spec(U::Dim(Dim::Length), Rule::Any), Some("first cruise segment"));
                    c.altitude = v.map(Qty);
                    r
                });
                ch |= fields::row(ui, "Mach", t, |ui| {
                    opt_note(ui, cx, "/ir_signature/mach", &mut c.mach, 0.8, spec(none, Rule::NonNeg).typ(0.05, 3.5), "first cruise segment")
                });
                ch |= fields::row(ui, "Background temperature", t, |ui| {
                    opt_note(ui, cx, "/ir_signature/background_temperature_k", &mut c.background_temperature_k, 250.0, spec(kelvin, Rule::Pos), "ambient air")
                });
                ch |= fields::row(ui, "Detection range goal (km)", t, |ui| {
                    opt_note(ui, cx, "/ir_signature/max_detection_range_km", &mut c.max_detection_range_km, 10.0, spec(none, Rule::Pos), "no goal")
                });
            });
            ui.add_space(6.0);
            theme::card_title(ui, "Detector bands");
            ch |= band_editor(ui, cx, &mut c.band);
            ch
        },
    );
    (ch && c != *inp).then(|| Action::EditIrSignature(Box::new(c)))
}

enum BandOp {
    Remove(usize),
    Duplicate(usize),
}

fn band_editor(ui: &mut Ui, cx: &Cx, bands: &mut Vec<Band>) -> bool {
    let t = IR_TOPIC;
    let mut ch = false;
    let mut op = None;
    let n = bands.len();
    for (i, b) in bands.iter_mut().enumerate() {
        ui.add_space(2.0);
        theme::card_frame(ui.ctx())
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Band {}", i + 1)).strong());
                    if controls::button(ui, "Duplicate", controls::Kind::Secondary).clicked() {
                        op = Some(BandOp::Duplicate(i));
                    }
                    let rm = ui.add_enabled_ui(n > 1, |ui| {
                        controls::button(ui, "Remove", controls::Kind::Danger)
                    });
                    if rm
                        .inner
                        .on_disabled_hover_text("At least one band is required")
                        .clicked()
                    {
                        op = Some(BandOp::Remove(i));
                    }
                });
                form(ui, ("ed_ir_band", i), |ui| {
                    ch |= fields::row(ui, "Name", t, |ui| {
                        controls::text_field(ui, &mut b.name, 140.0, controls::FieldState::Normal)
                            .changed()
                    });
                    let p = |f: &str| format!("/ir_signature/band/{i}/{f}");
                    ch |= fields::row(ui, "Wavelength min (um)", t, |ui| {
                        fields::num(
                            ui,
                            cx,
                            &p("lambda_min_um"),
                            &mut b.lambda_min_um,
                            spec(U::None, Rule::Pos),
                        )
                    });
                    ch |= fields::row(ui, "Wavelength max (um)", t, |ui| {
                        fields::num(
                            ui,
                            cx,
                            &p("lambda_max_um"),
                            &mut b.lambda_max_um,
                            spec(U::None, Rule::Min(b.lambda_min_um)),
                        )
                    });
                    ch |= fields::row(ui, "Detector NEI (W/m2)", t, |ui| {
                        fields::num(
                            ui,
                            cx,
                            &p("nei_w_m2"),
                            &mut b.nei_w_m2,
                            spec(U::None, Rule::Pos),
                        )
                    });
                    ch |= fields::row(ui, "Required SNR", t, |ui| {
                        fields::num(ui, cx, &p("snr"), &mut b.snr, spec(U::None, Rule::Pos))
                    });
                    ch |= fields::row(ui, "Extinction (1/km)", t, |ui| {
                        fields::num(
                            ui,
                            cx,
                            &p("extinction_per_km"),
                            &mut b.extinction_per_km,
                            spec(U::None, Rule::NonNeg),
                        )
                    });
                });
            });
    }
    ui.add_space(4.0);
    if controls::button(ui, "Add band", controls::Kind::Secondary).clicked() {
        band_add(bands);
        ch = true;
    }
    match op {
        Some(BandOp::Remove(i)) => ch |= band_remove(bands, i),
        Some(BandOp::Duplicate(i)) => ch |= band_duplicate(bands, i),
        None => {}
    }
    ch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab_studies::{apply, starter_carrier, starter_ir};
    use acd_core::Project;

    #[test]
    fn band_helpers() {
        let mut v = starter_ir().band;
        let n = v.len();
        assert!(band_duplicate(&mut v, 0));
        assert_eq!(v.len(), n + 1);
        assert_eq!(v[1].lambda_min_um, v[0].lambda_min_um);
        assert!(v[1].name.ends_with("copy"));
        band_add(&mut v);
        assert_eq!(v.len(), n + 2);
        assert!(band_remove(&mut v, 0));
        assert_eq!(v.len(), n + 1);
        assert!(!band_duplicate(&mut v, 99));
        assert!(!band_remove(&mut v, 99));
        // The last band cannot be removed.
        let mut one = vec![Band::default()];
        assert!(!band_remove(&mut one, 0));
        // Adding to an empty list gives a valid MWIR band.
        let mut none = vec![];
        band_add(&mut none);
        assert_eq!(none.len(), 1);
        assert!(none[0].lambda_max_um > none[0].lambda_min_um && none[0].nei_w_m2 > 0.0);
    }

    #[test]
    fn arresting_limit_is_a_pair() {
        let mut c = CarrierInputs::default();
        set_arresting_limit(&mut c, true);
        assert!(c.arresting_limit_mass.is_some() && c.arresting_limit_speed.is_some());
        assert!(c.check().is_ok());
        set_arresting_limit(&mut c, false);
        assert!(c.arresting_limit_mass.is_none() && c.arresting_limit_speed.is_none());
    }

    #[test]
    fn edited_tables_round_trip_through_toml_and_apply() {
        let mut p: Project =
            Project::from_toml(include_str!("../../../examples/carrier_trainer.toml")).unwrap();
        let mut c = starter_carrier();
        c.ship_speed = Qty(15.0);
        c.cbr = Some(8.0);
        set_arresting_limit(&mut c, true);
        let status = apply(&mut p, Action::EditCarrier(Box::new(c.clone())));
        assert!(status.contains("[carrier]"));
        assert_eq!(p.carrier.as_ref(), Some(&c));
        let back = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.carrier.as_ref(), Some(&c));

        let mut p = Project::from_toml(include_str!("../../../examples/ir_signature_fighter.toml"))
            .unwrap();
        let mut ir = starter_ir();
        ir.exhaust_temperature_k = 950.0;
        ir.skin_area = None;
        ir.mach = Some(0.9);
        band_add(&mut ir.band);
        ir.band[0].name = "edited".into();
        apply(&mut p, Action::EditIrSignature(Box::new(ir.clone())));
        let back = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.ir_signature.as_ref(), Some(&ir));
        assert!(ir.check().is_ok());
    }
}
