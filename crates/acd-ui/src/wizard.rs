//! New-project wizard: aircraft class, lift system, propulsion and speed regime. The answers pick
//! the app modules the project starts with (see `acd_core::modules`); they can be changed later
//! from the Modules menu in the tab bar.

use crate::controls::{self, Kind};
use crate::theme;
use acd_core::library::Params;
use acd_core::library::{self, AircraftClass};
use acd_core::modules::{self, LiftChoice, Module, PowerChoice, SpeedChoice};
use eframe::egui::{self, vec2, RichText};

#[derive(Default)]
pub struct State {
    pub open: bool,
    class: usize,
    lift: usize,
    power: usize,
    speed: usize,
    /// Class whose defaults are currently filled in.
    prefilled: Option<usize>,
}

/// What the wizard produced: the class to instantiate and the modules to switch on.
pub struct Done {
    pub class: AircraftClass,
    pub modules: acd_core::modules::ModulesSpec,
}

const LIFT: [&str; 3] = ["Wing only", "VTOL / tilt-rotor", "Helicopter"];
const POWER: [&str; 3] = ["Jet", "Propeller", "Electric"];
const SPEED: [&str; 2] = ["Subsonic", "Supersonic"];

impl State {
    pub fn start(&mut self) {
        *self = State {
            open: true,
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
                RichText::new("Answer four questions and the app shows only the tools that apply. You can change this later from Modules in the tab bar.")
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
                        result = Some(Some(Done { class, modules: m.clone() }));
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
