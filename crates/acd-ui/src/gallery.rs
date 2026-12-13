//! Component gallery: every shared control in every state, rendered live in the active scheme and input style.

use crate::controls::{self as c, FieldState, Kind};
use crate::theme;
use eframe::egui::{self, RichText, Ui};

pub struct State {
    text: String,
    bad_text: String,
    num: f64,
    bad_num: f64,
    slider: f64,
    step: i32,
    check: bool,
    radio: usize,
    sw: bool,
    seg: usize,
    unit: usize,
}

impl Default for State {
    fn default() -> Self {
        State {
            text: "Lightweight fighter".into(),
            bad_text: "".into(),
            num: 9759.5,
            bad_num: 2.4,
            slider: 0.12,
            step: 2,
            check: true,
            radio: 0,
            sw: true,
            seg: 1,
            unit: 0,
        }
    }
}

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let p = theme::pal(ui.ctx());
        ui.add_sized(
            [130.0, 22.0],
            egui::Label::new(RichText::new(label).small().color(p.dim)),
        );
        add(ui);
    });
    ui.add_space(2.0);
}

pub fn show(ui: &mut Ui, s: &mut State) {
    let p = theme::pal(ui.ctx());
    let style = theme::access().input;
    ui.horizontal(|ui| {
        ui.heading("Component gallery");
        c::badge(ui, &format!("{} inputs", style.label()), p.accent);
    });
    ui.add_space(6.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                theme::card(&mut cols[0], "Inputs", |ui| {
                    row(ui, "Text", |ui| {
                        c::text_field(ui, &mut s.text, 200.0, FieldState::Normal);
                    });
                    row(ui, "Number + unit", |ui| {
                        c::num_field(ui, &mut s.num, "lb", 0.0..=1.0e6);
                        egui::ComboBox::from_id_salt("g-unit")
                            .selected_text(["lb", "kg", "N"][s.unit])
                            .width(60.0)
                            .show_ui(ui, |ui| {
                                for (i, u) in ["lb", "kg", "N"].iter().enumerate() {
                                    ui.selectable_value(&mut s.unit, i, *u);
                                }
                            });
                    });
                    row(ui, "Error", |ui| {
                        c::num_field(ui, &mut s.bad_num, "", 0.0..=2.0);
                    });
                    row(ui, "Empty (required)", |ui| {
                        let st = if s.bad_text.is_empty() {
                            FieldState::Error
                        } else {
                            FieldState::Normal
                        };
                        c::text_field(ui, &mut s.bad_text, 200.0, st);
                    });
                    row(ui, "Disabled", |ui| {
                        ui.add_enabled_ui(false, |ui| {
                            let mut t = String::from("locked by preset");
                            c::text_field(ui, &mut t, 200.0, FieldState::Normal);
                        });
                    });
                    row(ui, "Slider + input", |ui| {
                        ui.add(egui::Slider::new(&mut s.slider, 0.0..=0.3).show_value(false));
                        c::num_field(ui, &mut s.slider, "", 0.0..=0.3);
                    });
                    row(ui, "Stepper", |ui| {
                        if c::button(ui, "−", Kind::Secondary).clicked() {
                            s.step -= 1;
                        }
                        ui.label(RichText::new(format!("{}", s.step)).monospace());
                        if c::button(ui, "+", Kind::Secondary).clicked() {
                            s.step += 1;
                        }
                    });
                });
                theme::card(&mut cols[0], "Selection", |ui| {
                    row(ui, "Checkbox", |ui| {
                        ui.checkbox(&mut s.check, "Show feasible region");
                    });
                    row(ui, "Radio", |ui| {
                        for (i, t) in ["Mattingly", "Raymer"].iter().enumerate() {
                            ui.radio_value(&mut s.radio, i, *t);
                        }
                    });
                    row(ui, "Switch", |ui| {
                        c::switch(ui, &mut s.sw);
                        ui.label(if s.sw { "on" } else { "off" });
                    });
                    row(ui, "Segmented", |ui| {
                        c::segmented(ui, &mut s.seg, &["SI", "Imperial", "Mixed"]);
                    });
                });
                theme::card(&mut cols[1], "Buttons", |ui| {
                    ui.horizontal(|ui| {
                        c::button(ui, "Primary", Kind::Primary);
                        c::button(ui, "Secondary", Kind::Secondary);
                        c::button(ui, "Ghost", Kind::Ghost);
                        c::button(ui, "Danger", Kind::Danger);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(false, |ui| {
                            c::button(ui, "Primary", Kind::Primary);
                            c::button(ui, "Secondary", Kind::Secondary);
                        });
                        c::button(ui, "Hover for tooltip", Kind::Secondary).on_hover_text(
                            "Tooltips are short, sentence case, and never repeat the label.",
                        );
                    });
                });
                theme::card(&mut cols[1], "Badges", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        c::badge(ui, "Raymer ch. 5", p.accent);
                        c::badge(ui, "Roskam Part I", p.accent);
                        c::badge(ui, "MIL-STD-3013", p.dim);
                        c::badge(ui, "verified", p.good);
                        c::badge(ui, "partly verified", p.warn);
                        c::badge(ui, "template only", p.bad);
                    });
                });
                theme::card(&mut cols[1], "Table", |ui| {
                    egui::Grid::new("g-table")
                        .striped(true)
                        .num_columns(3)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            for h in ["Component", "Mass", "Share"] {
                                ui.label(RichText::new(h).small().color(p.dim));
                            }
                            ui.end_row();
                            for (n, m, f) in [
                                ("Payload", 3968.3, 40.7),
                                ("Fuel", 1669.4, 17.1),
                                ("Wing", 896.6, 9.2),
                                ("Engines", 1077.8, 11.0),
                            ] {
                                ui.label(n);
                                ui.label(RichText::new(format!("{m:>9.1} lb")).monospace());
                                ui.label(RichText::new(format!("{f:>5.1} %")).monospace());
                                ui.end_row();
                            }
                        });
                });
                theme::card(&mut cols[1], "Tabs", |ui| {
                    let mut sel = 0usize;
                    ui.horizontal(|ui| {
                        for (i, t) in ["Overview", "Editor", "Diagram"].iter().enumerate() {
                            let on = i == sel;
                            let _ = ui.selectable_label(on, *t);
                            sel = if on { i } else { sel };
                        }
                    });
                });
            });
        });
}
