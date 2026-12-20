//! New-project wizard: aircraft class, lift system, propulsion and speed regime. The answers pick
//! the app modules the project starts with (see `acd_core::modules`); they can be changed later
//! from the Modules menu in the tab bar.

use crate::controls::{self, Kind};
use crate::theme;
use acd_core::layout::LayoutKind;
use acd_core::library::Params;
use acd_core::library::{self, AircraftClass};
use acd_core::modules::{self, LiftChoice, Module, PowerChoice, SpeedChoice};
use acd_oml::inputs::{EngineMount, TailKind, WingPos};
use eframe::egui::{self, vec2, RichText};

#[derive(Default)]
pub struct State {
    pub open: bool,
    class: usize,
    lift: usize,
    power: usize,
    speed: usize,
    /// Airframe: index into `LayoutKind::all()`, then wing position, tail and engine mount (0 = automatic).
    layout: usize,
    wing: usize,
    tail: usize,
    mount: usize,
    /// Class whose defaults are currently filled in.
    prefilled: Option<usize>,
}

/// What the wizard produced: the class to instantiate and the modules to switch on.
pub struct Done {
    pub class: AircraftClass,
    pub modules: acd_core::modules::ModulesSpec,
    pub layout: LayoutKind,
    /// The `[oml]` placement choices (None when everything is automatic).
    pub oml: Option<toml::Value>,
}

const WING: [(&str, Option<WingPos>); 6] = [
    ("Automatic (by class)", None),
    ("High wing", Some(WingPos::High)),
    ("Mid wing", Some(WingPos::Mid)),
    ("Low wing", Some(WingPos::Low)),
    ("Shoulder wing", Some(WingPos::Shoulder)),
    ("Parasol wing", Some(WingPos::Parasol)),
];
const TAIL: [(&str, Option<TailKind>); 7] = [
    ("Automatic (by class)", None),
    ("Conventional aft tail", Some(TailKind::Conventional)),
    ("T-tail", Some(TailKind::TTail)),
    ("V-tail", Some(TailKind::VTail)),
    ("Cruciform tail", Some(TailKind::Cruciform)),
    ("Twin fins / H-tail", Some(TailKind::TwinFin)),
    ("No horizontal tail", Some(TailKind::None)),
];
const MOUNT: [(&str, Option<EngineMount>); 7] = [
    ("Automatic (by class)", None),
    ("Buried in the fuselage", Some(EngineMount::Buried)),
    ("Under-wing nacelles", Some(EngineMount::WingPods)),
    ("Aft-fuselage pods", Some(EngineMount::AftFuselage)),
    ("Nose tractor propeller", Some(EngineMount::Nose)),
    ("Wing tractor propellers", Some(EngineMount::WingTractor)),
    ("Pusher propeller", Some(EngineMount::Pusher)),
];

/// Layouts that carry no separate horizontal tail, so the tail choice does not apply.
fn tailless(k: LayoutKind) -> bool {
    matches!(
        k,
        LayoutKind::FlyingWing
            | LayoutKind::BlendedWingBody
            | LayoutKind::Canard
            | LayoutKind::TandemWing
    )
}

const LIFT: [&str; 3] = ["Wing only", "VTOL / tilt-rotor", "Helicopter"];
const POWER: [&str; 3] = ["Jet", "Propeller", "Electric"];
const SPEED: [&str; 2] = ["Subsonic", "Supersonic"];

impl State {
    pub fn start(&mut self) {
        // The preferred class (Settings) is the wizard's starting choice.
        let pref = library::AircraftClass::from_id(&crate::prefs::get().default_class);
        let class = pref
            .and_then(|c| library::classes().iter().position(|x| *x == c))
            .unwrap_or(0);
        *self = State {
            open: true,
            class,
            ..State::default()
        };
    }

    /// Fill the answers from what the chosen class implies, so the defaults are already right.
    fn prefill(&mut self) {
        let classes = library::classes();
        let Some(&c) = classes.get(self.class) else {
            return;
        };
        if let Ok(p) = library::instantiate(c, &Params::default()) {
            self.lift = if modules::implied(&p, Module::VerticalLift) {
                1
            } else {
                0
            };
            self.power = if modules::implied(&p, Module::Electric) {
                2
            } else if modules::implied(&p, Module::Propeller) {
                1
            } else {
                0
            };
            self.speed = usize::from(modules::implied(&p, Module::Supersonic));
            self.layout = LayoutKind::all()
                .iter()
                .position(|k| *k == p.layout.kind)
                .unwrap_or(0);
            (self.wing, self.tail, self.mount) = (0, 0, 0);
        }
        self.prefilled = Some(self.class);
    }
}

pub fn show(ctx: &egui::Context, st: &mut State) -> Option<Option<Done>> {
    if !st.open {
        return None;
    }
    if st.prefilled != Some(st.class) {
        st.prefill();
    }
    let p = theme::pal(ctx);
    let classes = library::classes();
    let mut result = None;
    egui::Window::new("New project")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(460.0_f32.min(ctx.content_rect().width() - 60.0));
            ui.label(
                RichText::new("Answer a few questions and the app shows only the tools that apply; change this later from Modules in the tab bar. The project starts without your numbers: you set the payload and range, and typical class values fill in the rest, marked \"default\".")
                    .small()
                    .color(p.dim),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Aircraft class").strong());
            let label = classes.get(st.class).map(|c| c.label()).unwrap_or("");
            egui::ComboBox::from_id_salt("wiz-class")
                .selected_text(label)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (i, c) in classes.iter().enumerate() {
                        ui.selectable_value(&mut st.class, i, c.label());
                    }
                });
            for (title, sel, items) in [
                ("Lift system", &mut st.lift, &LIFT[..]),
                ("Propulsion", &mut st.power, &POWER[..]),
                ("Speed regime", &mut st.speed, &SPEED[..]),
            ] {
                ui.add_space(8.0);
                ui.label(RichText::new(title).strong());
                controls::segmented(ui, sel, items);
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Airframe").strong());
            let kinds = LayoutKind::all();
            let kind = kinds[st.layout.min(kinds.len() - 1)];
            egui::Grid::new("wiz-airframe").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("Arrangement");
                egui::ComboBox::from_id_salt("wiz-layout")
                    .selected_text(kind.label())
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for (i, k) in kinds.iter().enumerate() {
                            ui.selectable_value(&mut st.layout, i, k.label());
                        }
                    });
                ui.end_row();
                ui.label("Wing position");
                egui::ComboBox::from_id_salt("wiz-wing")
                    .selected_text(WING[st.wing].0)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for (i, (l, _)) in WING.iter().enumerate() {
                            ui.selectable_value(&mut st.wing, i, *l);
                        }
                    });
                ui.end_row();
                ui.label("Tail");
                ui.add_enabled_ui(!tailless(kind), |ui| {
                    egui::ComboBox::from_id_salt("wiz-tail")
                        .selected_text(if tailless(kind) { "Set by the arrangement" } else { TAIL[st.tail].0 })
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for (i, (l, _)) in TAIL.iter().enumerate() {
                                ui.selectable_value(&mut st.tail, i, *l);
                            }
                        });
                });
                ui.end_row();
                ui.label("Engine mount");
                egui::ComboBox::from_id_salt("wiz-mount")
                    .selected_text(MOUNT[st.mount].0)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for (i, (l, _)) in MOUNT.iter().enumerate() {
                            ui.selectable_value(&mut st.mount, i, *l);
                        }
                    });
                ui.end_row();
            });
            ui.label(
                RichText::new(kind.description())
                    .small()
                    .color(p.dim),
            );
            ui.add_space(10.0);
            let m = modules::from_wizard(
                [LiftChoice::WingOnly, LiftChoice::TiltOrLiftCruise, LiftChoice::Helicopter][st.lift.min(2)],
                [PowerChoice::Jet, PowerChoice::Prop, PowerChoice::Electric][st.power.min(2)],
                [SpeedChoice::Subsonic, SpeedChoice::Supersonic][st.speed.min(1)],
            );
            let on: Vec<&str> = m.enabled.iter().map(|x| x.label()).collect();
            ui.label(
                RichText::new(if on.is_empty() {
                    "Modules on: none beyond the core design tools.".to_string()
                } else {
                    format!("Modules on: {}.", on.join(", "))
                })
                .small()
                .color(p.dim),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if controls::button(ui, "Create project", Kind::Primary).clicked() {
                    if let Some(&class) = classes.get(st.class) {
                        let mut o = acd_oml::Overrides {
                            wing_position: WING[st.wing].1,
                            tail: if tailless(kind) { None } else { TAIL[st.tail].1 },
                            engine_mount: MOUNT[st.mount].1,
                            ..Default::default()
                        };
                        if o.wing_position.is_none() && o.tail.is_none() && o.engine_mount.is_none() {
                            o = acd_oml::Overrides::default();
                        }
                        result = Some(Some(Done {
                            class,
                            modules: m.clone(),
                            layout: kind,
                            oml: crate::tab_oml::encode_overrides(&o),
                        }));
                    }
                }
                if controls::button(ui, "Cancel", Kind::Ghost).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    result = Some(None);
                }
            });
        });
    if result.is_some() {
        st.open = false;
    }
    result
}
