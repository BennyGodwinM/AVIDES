//! Learn tab: worked textbook examples (open one, see our result against the book's) and a guided
//! tutorial that walks through the app one step at a time. Progress is remembered in the per-user
//! config folder (`learn_progress`, next to the first-run tour marker).

use crate::theme;
use acd_core::learn::{self, CheckResult, Example};
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::path::PathBuf;

/// Where a tutorial step sends the user.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Goto {
    Overview,
    Editor,
    Diagram,
    Optimizer,
    Report,
}

pub enum Action {
    /// Load the example with this id into the session.
    Open(String),
    Goto(Goto),
}

pub struct TutorialStep {
    pub title: &'static str,
    pub text: &'static str,
    pub target: Goto,
    pub hint: &'static str,
}

pub const STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "1  Your first constraint diagram",
        text: "The Diagram tab plots, for every requirement, the smallest thrust-to-weight it allows at each wing loading. Each curve is one requirement; vertical lines are wing-loading limits such as stall.",
        target: Goto::Diagram,
        hint: "Done when you can name the curve that sits highest at the yellow design point.",
    },
    TutorialStep {
        title: "2  Add a constraint",
        text: "Open the Editor tab, find the constraints section and add a requirement (for example a sustained turn or a climb). Give it an altitude and a Mach number.",
        target: Goto::Editor,
        hint: "Done when a new row appears in the constraint list.",
    },
    TutorialStep {
        title: "3  Read the design point",
        text: "The Overview shows the sized result: wing loading, thrust loading, takeoff weight and the driving constraint, which is the requirement to relax first if the aircraft is too heavy.",
        target: Goto::Overview,
        hint: "Done when you have found the driving constraint on the Overview.",
    },
    TutorialStep {
        title: "4  Switch method overlays",
        text: "In the left panel, under \"Overlay methods on the diagram\", tick another textbook method (Raymer, Torenbeek, Loftin, Nicolai). The curves of each method are drawn on the same axes so you can see how much the textbooks disagree.",
        target: Goto::Diagram,
        hint: "Done when a second set of curves is drawn.",
    },
    TutorialStep {
        title: "5  Run the optimizer",
        text: "The OpenMDAO tab runs gradient-based optimization of the design and shows which constraints are active and how sensitive the answer is to each input.",
        target: Goto::Optimizer,
        hint: "Done when a run finishes and the sensitivities appear (needs the Python engine; skip if it is not installed).",
    },
    TutorialStep {
        title: "6  Export a report",
        text: "The Reports tab writes the solved design to HTML, CSV or JSON (PDF and XLSX from the command line). Choose a folder and press the export button.",
        target: Goto::Report,
        hint: "Done when the report file exists in the folder you chose.",
    },
];

#[derive(Default)]
pub struct State {
    /// Active tutorial step, `None` when the tutorial window is closed.
    pub active: Option<usize>,
    done: Vec<bool>,
    loaded: bool,
    checks: HashMap<String, Result<Vec<CheckResult>, String>>,
    examples: Vec<Example>,
}

fn progress_path() -> Option<PathBuf> {
    crate::help::config_dir().map(|d| d.join("learn_progress"))
}

fn parse_progress(text: &str, n: usize) -> Vec<bool> {
    let mut v = vec![false; n];
    for i in text
        .split(',')
        .filter_map(|s| s.trim().parse::<usize>().ok())
    {
        if i < n {
            v[i] = true;
        }
    }
    v
}

fn format_progress(done: &[bool]) -> String {
    done.iter()
        .enumerate()
        .filter(|(_, d)| **d)
        .map(|(i, _)| i.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

impl State {
    fn ensure(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.examples = learn::examples();
        let text = progress_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        self.done = parse_progress(&text, STEPS.len());
        for e in &self.examples {
            self.checks.insert(e.id.clone(), e.compare());
        }
    }

    fn save(&self) {
        if let Some(p) = progress_path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, format_progress(&self.done));
        }
    }

    fn first_open(&self) -> usize {
        self.done.iter().position(|d| !d).unwrap_or(0)
    }

    pub fn completed(&self) -> usize {
        self.done.iter().filter(|d| **d).count()
    }
}

/// The Learn tab. Returns an action for the shell (open an example, jump to a tab).
pub fn show(state: &mut State, ui: &mut egui::Ui) -> Option<Action> {
    state.ensure();
    let mut action = None;
    let p = theme::pal(ui.ctx());
    egui::ScrollArea::vertical().show(ui, |ui| {
        theme::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::card_title(ui, "Guided tutorial");
            ui.label(format!(
                "Six short steps from your first diagram to an exported report. {} of {} done.",
                state.completed(),
                STEPS.len()
            ));
            ui.add(egui::ProgressBar::new(state.completed() as f32 / STEPS.len() as f32).desired_width(260.0));
            ui.horizontal(|ui| {
                let label = if state.completed() == 0 { "Start tutorial" } else { "Continue" };
                if ui.button(label).clicked() {
                    let s = state.first_open();
                    state.active = Some(s);
                    action = Some(Action::Goto(STEPS[s].target));
                }
                if state.completed() > 0 && ui.button("Reset progress").clicked() {
                    state.done = vec![false; STEPS.len()];
                    state.save();
                }
            });
        });
        ui.add_space(10.0);
        ui.label(RichText::new("Worked textbook examples").heading());
        ui.label(
            RichText::new("Each example opens the textbook's inputs as a project. The check compares our solver with the value the book prints, computed live.")
                .small()
                .weak(),
        );
        ui.add_space(6.0);
        for e in state.examples.clone() {
            theme::card_frame(ui.ctx()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&e.title).strong().size(15.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Open in app").clicked() {
                            action = Some(Action::Open(e.id.clone()));
                        }
                    });
                });
                ui.label(RichText::new(format!("{}, {}, {}", e.source, e.chapter, e.pages)).small().weak());
                ui.add_space(4.0);
                theme::card_title(ui, "Given");
                for g in &e.given {
                    ui.label(format!("- {g}"));
                }
                theme::card_title(ui, "Published answer");
                ui.label(&e.published);
                theme::card_title(ui, "What to look at");
                ui.label(&e.look_at);
                ui.add_space(4.0);
                theme::card_title(ui, "Check: our solver against the book");
                match state.checks.get(&e.id) {
                    Some(Ok(rows)) => {
                        egui::Grid::new(("learn-check", &e.id)).striped(true).show(ui, |ui| {
                            for h in ["", "Ours", "Book", "Error", ""] {
                                ui.label(RichText::new(h).small().weak());
                            }
                            ui.end_row();
                            for r in rows {
                                ui.label(&r.label);
                                ui.label(format!("{:.4}", r.ours));
                                ui.label(format!("{:.4}", r.book));
                                ui.label(format!("{:.2} % (tol {:.1} %)", r.rel_err * 100.0, r.tol * 100.0));
                                let (txt, col) = if r.pass { ("match", p.good) } else { ("outside tolerance", p.bad) };
                                ui.label(RichText::new(txt).color(col));
                                ui.end_row();
                            }
                        });
                    }
                    Some(Err(msg)) => {
                        ui.label(RichText::new(format!("Check failed: {msg}")).color(p.bad));
                    }
                    None => {}
                }
            });
            ui.add_space(8.0);
        }
    });
    action
}

/// Floating tutorial window, shown on every tab while a tutorial step is active.
/// `here` is the tab the user is on now (`None` for tabs a step cannot target).
pub fn show_tutorial(ctx: &egui::Context, state: &mut State, here: Option<Goto>) -> Option<Action> {
    state.ensure();
    let step = state.active?;
    let n = STEPS.len();
    let s = &STEPS[step.min(n - 1)];
    let mut action = None;
    let mut close = false;
    let mut finish = false;
    egui::Window::new("Tutorial")
        .id(egui::Id::new("acd_learn_window"))
        .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -40.0])
        .collapsible(false)
        .resizable(false)
        .fixed_size([340.0, 0.0])
        .show(ctx, |ui| {
            ui.label(RichText::new(s.title).heading());
            ui.label(
                RichText::new(format!("Step {} of {n}", step + 1))
                    .weak()
                    .small(),
            );
            ui.add_space(4.0);
            ui.add(egui::Label::new(s.text).wrap());
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(s.hint).italics().weak()).wrap());
            ui.add_space(6.0);
            if here != Some(s.target) && ui.button("Go to this tab").clicked() {
                action = Some(Action::Goto(s.target));
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .button(if step + 1 >= n {
                        "Finish"
                    } else {
                        "Done, next"
                    })
                    .clicked()
                {
                    finish = true;
                }
                if ui
                    .add_enabled(step > 0, egui::Button::new("Back"))
                    .clicked()
                {
                    state.active = Some(step - 1);
                    action = Some(Action::Goto(STEPS[step - 1].target));
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
    if finish {
        state.done[step] = true;
        state.save();
        if step + 1 >= n {
            state.active = None;
        } else {
            state.active = Some(step + 1);
            action = Some(Action::Goto(STEPS[step + 1].target));
        }
    }
    if close {
        state.active = None;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_round_trips_and_ignores_junk() {
        let d = parse_progress("0, 2,9,x", 6);
        assert_eq!(d, vec![true, false, true, false, false, false]);
        assert_eq!(format_progress(&d), "0,2");
    }

    #[test]
    fn every_step_has_text_and_hint() {
        for s in STEPS {
            assert!(!s.text.is_empty() && !s.hint.is_empty());
        }
        assert_eq!(STEPS.len(), 6);
    }
}
