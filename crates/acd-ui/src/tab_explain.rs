//! "Explain this design" panel on the Diagram tab: ranked cards from the deterministic design
//! assistant in `acd_core::explain`. Clicking a card highlights its curve on the diagram.

use crate::theme;
use acd_core::explain::{self, Explanation};
use acd_core::units::UnitSystem;
use acd_core::{Project, Solution};
use eframe::egui::{self, RichText};
use std::sync::mpsc;

#[derive(Default)]
pub struct State {
    /// Generation of the solve the current explanation (or running job) belongs to.
    key: Option<u64>,
    rx: Option<mpsc::Receiver<Option<Explanation>>>,
    result: Option<Explanation>,
    pub open: bool,
    /// Constraint name highlighted on the diagram.
    pub selected: Option<String>,
}

impl State {
    pub fn new() -> State {
        State {
            open: true,
            ..Default::default()
        }
    }

    /// Start (or collect) the background computation for the solve identified by `gen`.
    fn refresh(&mut self, ctx: &egui::Context, gen: u64, p: &Project, s: &Solution, u: UnitSystem) {
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() {
                self.result = r;
                self.rx = None;
            }
        }
        if self.key == Some(gen) {
            return;
        }
        self.key = Some(gen);
        self.selected = None;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let (p, s, ctx) = (p.clone(), s.clone(), ctx.clone());
        crate::plat::spawn("job", move || {
            let _ = tx.send(explain::explain(&p, &s, u));
            ctx.request_repaint();
        });
    }
}

/// The panel body; call inside the Diagram tab under the plot.
pub fn show(st: &mut State, ui: &mut egui::Ui, gen: u64, p: &Project, s: &Solution, u: UnitSystem) {
    st.refresh(ui.ctx(), gen, p, s, u);
    let pal = theme::pal(ui.ctx());
    let working = st.rx.is_some();
    let Some(e) = &st.result else {
        if working {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Working out what drives this design...").weak());
            });
        } else {
            ui.label(RichText::new("No feasible design point to explain.").weak());
        }
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(&e.summary);
        crate::help::tip(ui, "diagram.explain");
    });
    ui.add_space(6.0);
    let mut pick: Option<Option<String>> = None;
    for (i, c) in e.cards.iter().enumerate() {
        let sel = st.selected.as_deref() == Some(c.name.as_str());
        let frame = theme::card_frame(ui.ctx()).stroke(egui::Stroke::new(
            if sel { 2.0_f32 } else { 1.0_f32 },
            if sel { pal.accent } else { pal.border },
        ));
        let r = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}.", i + 1)).weak());
                    ui.label(RichText::new(&c.name).strong());
                    if c.active {
                        ui.colored_label(pal.warn, "ACTIVE");
                    } else if let Some(sl) = c.slack {
                        ui.label(RichText::new(format!("{:.0}% slack", sl * 100.0)).weak());
                    }
                });
                ui.label(RichText::new(&c.why).small());
                ui.horizontal_wrapped(|ui| {
                    if let Some(k) = &c.knob {
                        ui.label(RichText::new(k).small().weak());
                    }
                    if let Some(v) = c.cost_per_percent {
                        if v.abs() > 1e-9 {
                            ui.colored_label(
                                pal.accent,
                                format!("cost: {} per +1% tighter", explain::mass(u, v)),
                            );
                        }
                    }
                    if let (Some(dl), Some(to)) = (c.relax_delta, &c.relax_to) {
                        if dl < -1e-9 {
                            ui.colored_label(
                                pal.good,
                                format!("relax 10% to {to}: saves {}", explain::mass(u, -dl)),
                            );
                        }
                    }
                });
            })
            .response
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.clicked() {
            pick = Some(if sel { None } else { Some(c.name.clone()) });
        }
        ui.add_space(4.0);
    }
    if let Some(p) = pick {
        st.selected = p;
    }
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "What pins wing loading");
        ui.label(RichText::new(&e.wing_loading.text).small());
    });
    ui.add_space(6.0);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "What would move the design point");
        for (i, l) in e.levers.iter().take(8).enumerate() {
            ui.label(RichText::new(format!("{}. {}", i + 1, l.text)).small());
        }
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new("Costs are finite differences on the solver: each requirement is tightened and relaxed 5% and the design re-sized.")
            .small()
            .weak(),
    );
}
