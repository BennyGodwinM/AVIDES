//! Learn tab: worked textbook examples (open one, see our result against the book's) and a guided
//! tutorial that walks through the app one step at a time. Progress is remembered in the per-user
//! config folder (`learn_progress`, next to the first-run tour marker).

use crate::theme;
use acd_core::learn::{self, CheckResult, Example};
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::path::PathBuf;

mod novel;

/// Where a tutorial step sends the user.
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Goto {
    Overview,
    Editor,
    Requirements,
    Diagram,
    Optimizer,
    Report,
    Layout,
    Vtol,
}

/// The project a tutorial opens when it starts.
#[derive(Clone, Copy, Debug)]
pub enum Start {
    /// A sizing project (the Editor, Diagram and Layout tabs).
    Sizing(&'static str),
    /// A vertical-lift project (the Vertical lift tab).
    Vertical(&'static str),
}

pub enum Action {
    /// Open a tutorial's project, then jump to the tab of its first open step.
    Begin(Start, &'static str, Goto),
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

/// A guided tutorial: a title, a one-line summary and its steps.
pub struct Tutorial {
    /// Project loaded when the tutorial starts (`None`: works on whatever is open).
    pub start: Option<Start>,
    pub title: &'static str,
    pub blurb: &'static str,
    pub steps: &'static [TutorialStep],
}

const FIRST_STEPS: &[TutorialStep] = &[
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
        text: "The OpenMDAO tab, in the Optimize stage, runs gradient-based optimization of the design and shows which constraints are active and how sensitive the answer is to each input. The built-in optimizer needs nothing installed.",
        target: Goto::Optimizer,
        hint: "Done when a run finishes and the sensitivities appear.",
    },
    TutorialStep {
        title: "6  Export a report",
        text: "The Reports tab writes the full design report (PDF or HTML) and summaries in PDF, Excel, HTML, CSV or JSON. The desktop app asks for a folder; the browser downloads the file.",
        target: Goto::Report,
        hint: "Done when the report file exists in the folder you chose.",
    },
];

const COMPLIANCE_STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "1  Open an example",
        text: "Press Open in app on any worked example in the Learn tab (for example the Roskam jet maximum speed one) so there are several requirements to read. Then open the Requirements tab; its Compliance view is the matrix of every requirement at the solved design point.",
        target: Goto::Requirements,
        hint: "Done when the Compliance view lists the example's requirements and the heading reads \"N of M met\".",
    },
    TutorialStep {
        title: "2  Find a FAIL and a sizing row",
        text: "Each row gives the required value, what the design provides, the margin and a status. A row marked Sizing (active) is a requirement that pins the design point; a row marked FAIL is not met. If everything passes, tighten a requirement in the Editor until one fails.",
        target: Goto::Requirements,
        hint: "Done when you can point to one Sizing row and, if the design has one, a FAIL row.",
    },
    TutorialStep {
        title: "3  Use the filter chips",
        text: "The chips above the table narrow it: All, Sizing, Fail, and one chip per source or basis with its count. Tick \"Tightest margin first\" to sort the smallest margin to the top.",
        target: Goto::Requirements,
        hint: "Done when only Sizing or only Fail rows are listed.",
    },
    TutorialStep {
        title: "4  Click to scroll to the constraint",
        text: "Click a requirement name or its source. The app jumps to the Editor, scrolls to that constraint under Constraints and flashes its row, so you can change the number and watch the matrix update.",
        target: Goto::Editor,
        hint: "Done when the constraint row flashes in the Editor.",
    },
];

const ASSISTANT_STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "1  Open Explain this design",
        text: "On the Diagram tab, below the plot, open the collapsible \"Explain this design\" panel. It ranks the requirements by how much they shape the sized aircraft and says in words what the diagram shows.",
        target: Goto::Diagram,
        hint: "Done when the ranked cards are showing under the plot.",
    },
    TutorialStep {
        title: "2  Read the cost of each requirement",
        text: "Each card shows an ACTIVE tag or its slack, and a cost in weight per one percent tighter. The costs are finite differences on the real solver: the requirement is tightened and relaxed and the design re-sized. Click a card to highlight its curve on the diagram.",
        target: Goto::Diagram,
        hint: "Done when you know which requirement costs the most weight per percent.",
    },
    TutorialStep {
        title: "3  See what moves the design point",
        text: "Below the cards, \"What pins wing loading\" names the limit on the vertical axis, and \"What would move the design point\" lists the levers (relax a requirement, change CLmax, change the lapse) with the weight each would save.",
        target: Goto::Diagram,
        hint: "Done when you can name the first lever and what it would save.",
    },
    TutorialStep {
        title: "4  Try the best lever",
        text: "Open the Editor, change the requirement or input behind the first lever by about ten percent, and return to the Diagram. The design point and the explanation recompute.",
        target: Goto::Editor,
        hint: "Done when the design point has moved and the cards re-ranked.",
    },
];

const METHODS_STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "1  Pick the main method",
        text: "The left panel has a Method list: the textbook whose constraint equations draw the main curves. Start with Raymer on the Diagram tab and note the design point.",
        target: Goto::Diagram,
        hint: "Done when the Diagram shows the design point for Raymer.",
    },
    TutorialStep {
        title: "2  Overlay Nicolai and Torenbeek",
        text: "Under \"Overlay methods on the diagram\" tick Nicolai and Torenbeek. Their curves are drawn on the same axes as the main method, so the spread between textbooks is visible directly.",
        target: Goto::Diagram,
        hint: "Done when three sets of curves are drawn.",
    },
    TutorialStep {
        title: "3  Find where they disagree",
        text: "Look at which constraint curves separate most and where each method puts the lowest allowed thrust loading. A wide gap on one requirement is where the textbooks model the physics differently (for example the drag polar or the energy-height term).",
        target: Goto::Diagram,
        hint: "Done when you can name the requirement with the widest spread.",
    },
    TutorialStep {
        title: "4  Check the design point per method",
        text: "Switch the main method between Raymer, Nicolai and Torenbeek and read the Overview each time: wing loading, thrust loading and takeoff weight change by the method, not by the aircraft.",
        target: Goto::Overview,
        hint: "Done when you have noted the design point under each of the three methods.",
    },
];

/// All guided tutorials, in display order. The first is the original six-step walkthrough.
pub const TUTORIALS: &[Tutorial] = &[
    Tutorial {
        start: None,
        title: "Your first design",
        blurb: "Six short steps from your first diagram to an exported report.",
        steps: FIRST_STEPS,
    },
    Tutorial {
        start: None,
        title: "Reading the compliance matrix",
        blurb: "Open an example, find a FAIL and a sizing row, filter, and click through to the Editor.",
        steps: COMPLIANCE_STEPS,
    },
    Tutorial {
        start: None,
        title: "Using the design assistant",
        blurb: "Explain this design: the cost of each requirement and what moves the design point.",
        steps: ASSISTANT_STEPS,
    },
    Tutorial {
        start: None,
        title: "Compare textbook methods",
        blurb: "Overlay Raymer, Nicolai and Torenbeek on one diagram and see where they disagree.",
        steps: METHODS_STEPS,
    },
    Tutorial {
        start: Some(Start::Sizing(include_str!("../../../examples/tutorials/bwb_airliner.toml"))),
        title: "Novel configuration 1: blended wing body airliner",
        blurb: "Size a BWB, compare it with a conventional airliner, find what the layout is really worth and what it breaks.",
        steps: novel::BWB_STEPS,
    },
    Tutorial {
        start: Some(Start::Sizing(include_str!("../../../examples/tutorials/box_wing_regional.toml"))),
        title: "Novel configuration 2: box-wing regional jet",
        blurb: "Test a published induced-drag gain against the placeholder penalties that come with it.",
        steps: novel::BOX_STEPS,
    },
    Tutorial {
        start: Some(Start::Vertical(include_str!("../../../examples/tutorials/tilt_air_taxi.toml"))),
        title: "Novel configuration 3: tilt-prop air taxi",
        blurb: "Size a four-seat electric tilt-prop: hover sets the power, disk loading sets the weight.",
        steps: novel::TAXI_STEPS,
    },
];

#[derive(Default)]
pub struct State {
    /// Active tutorial and step, `None` when the tutorial window is closed.
    pub active: Option<(usize, usize)>,
    /// Completed steps per tutorial.
    done: Vec<Vec<bool>>,
    loaded: bool,
    checks: HashMap<String, Result<Vec<CheckResult>, String>>,
    examples: Vec<Example>,
}

fn progress_path() -> Option<PathBuf> {
    crate::help::config_dir().map(|d| d.join("learn_progress"))
}

fn parse_line(text: &str, n: usize) -> Vec<bool> {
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

/// One line per tutorial, each a comma-separated list of finished step numbers. The first line is
/// the original single-tutorial format, so old progress files still load.
fn parse_progress(text: &str) -> Vec<Vec<bool>> {
    let mut lines = text.lines();
    TUTORIALS
        .iter()
        .map(|t| parse_line(lines.next().unwrap_or(""), t.steps.len()))
        .collect()
}

fn format_progress(done: &[Vec<bool>]) -> String {
    done.iter()
        .map(|d| {
            d.iter()
                .enumerate()
                .filter(|(_, d)| **d)
                .map(|(i, _)| i.to_string())
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n")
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
        self.done = parse_progress(&text);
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

    fn first_open(&self, t: usize) -> usize {
        self.done[t].iter().position(|d| !d).unwrap_or(0)
    }

    pub fn completed(&self, t: usize) -> usize {
        self.done[t].iter().filter(|d| **d).count()
    }

    /// Start (or resume) tutorial `ti` from outside the Learn tab (the start screen) and return what to do.
    pub fn begin(&mut self, ti: usize) -> Action {
        self.ensure();
        let t = &TUTORIALS[ti];
        let s = self.first_open(ti);
        self.active = Some((ti, s));
        match t.start {
            Some(st) => Action::Begin(st, t.title, t.steps[s].target),
            None => Action::Goto(t.steps[s].target),
        }
    }
}

/// The Learn tab. Returns an action for the shell (open an example, jump to a tab).
/// Narrated 4K walkthroughs, hosted on the user guide site (docs/tutorials/videos.md).
const VIDEOS: &[(&str, &str, &str)] = &[
    (
        "Cessna 172 walkthrough",
        "Start screen to a sized piston single, checked against the real aircraft.",
        "cessna-172",
    ),
    (
        "F-16 walkthrough",
        "A supersonic single-engine fighter from public requirements.",
        "f-16",
    ),
    (
        "Bixler 2 walkthrough",
        "A 1.5 m electric foam glider: the same logic at model scale.",
        "bixler-2",
    ),
    (
        "V-22 Osprey walkthrough",
        "Why hover sets the installed power of a tiltrotor.",
        "v-22-osprey",
    ),
];

const VIDEO_PAGE: &str = "https://bennygodwinm.github.io/AVIDES/tutorials/videos.html";

fn video_card(ui: &mut egui::Ui) {
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "Video tutorials");
        ui.label("Narrated walkthroughs in 4K. They open in your browser on the user guide site.");
        for (title, blurb, anchor) in VIDEOS {
            ui.horizontal(|ui| {
                let url = format!("{VIDEO_PAGE}#{anchor}");
                if ui.link(*title).on_hover_text(&url).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
                ui.label(RichText::new(*blurb).weak().small());
            });
        }
    });
}

pub fn show(state: &mut State, ui: &mut egui::Ui) -> Option<Action> {
    state.ensure();
    let mut action = None;
    let p = theme::pal(ui.ctx());
    egui::ScrollArea::vertical().show(ui, |ui| {
        video_card(ui);
        ui.add_space(8.0);
        ui.label(RichText::new("Guided tutorials").heading());
        ui.add_space(4.0);
        for (ti, t) in TUTORIALS.iter().enumerate() {
            theme::card_frame(ui.ctx()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                theme::card_title(ui, t.title);
                ui.label(format!(
                    "{} {} of {} done.",
                    t.blurb,
                    state.completed(ti),
                    t.steps.len()
                ));
                ui.add(
                    egui::ProgressBar::new(state.completed(ti) as f32 / t.steps.len() as f32)
                        .desired_width(260.0),
                );
                ui.horizontal(|ui| {
                    let label = if state.completed(ti) == 0 { "Start tutorial" } else { "Continue" };
                    if ui.button(label).clicked() {
                        let s = state.first_open(ti);
                        state.active = Some((ti, s));
                        action = Some(match t.start {
                            Some(st) => Action::Begin(st, t.title, t.steps[s].target),
                            None => Action::Goto(t.steps[s].target),
                        });
                    }
                    if let Some(st) = t.start {
                        if ui
                            .button("Reload project")
                            .on_hover_text("Open the tutorial's starting project again, discarding your edits")
                            .clicked()
                        {
                            let s = state.first_open(ti).min(t.steps.len() - 1);
                            action = Some(Action::Begin(st, t.title, t.steps[s].target));
                        }
                    }
                    if state.completed(ti) > 0 && ui.button("Reset progress").clicked() {
                        state.done[ti] = vec![false; t.steps.len()];
                        state.save();
                    }
                });
            });
            ui.add_space(6.0);
        }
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
    let (ti, step) = state.active?;
    let steps = TUTORIALS[ti].steps;
    let n = steps.len();
    let step = step.min(n - 1);
    let s = &steps[step];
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
            ui.label(RichText::new(TUTORIALS[ti].title).small().weak());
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
                    state.active = Some((ti, step - 1));
                    action = Some(Action::Goto(steps[step - 1].target));
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
    if finish {
        state.done[ti][step] = true;
        state.save();
        if step + 1 >= n {
            state.active = None;
        } else {
            state.active = Some((ti, step + 1));
            action = Some(Action::Goto(steps[step + 1].target));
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
        let d = parse_progress("0, 2,9,x\n1\n\n3,0");
        assert_eq!(d[0], vec![true, false, true, false, false, false]);
        assert_eq!(d[1], vec![false, true, false, false]);
        assert_eq!(d[2], vec![false; 4]);
        assert_eq!(d[3], vec![true, false, false, true]);
        assert_eq!(format_progress(&d), "0,2\n1\n\n0,3\n\n\n");
        // An old single-line file still loads into the first tutorial.
        assert!(parse_progress("1,2")[0][1]);
    }

    #[test]
    fn tutorial_projects_parse() {
        for t in TUTORIALS {
            match t.start {
                Some(Start::Sizing(x)) => {
                    acd_core::Project::from_toml(x).unwrap_or_else(|e| panic!("{}: {e}", t.title));
                }
                Some(Start::Vertical(x)) => {
                    acd_core::rotorcraft::VtolProject::from_toml(x)
                        .unwrap_or_else(|e| panic!("{}: {e}", t.title));
                }
                None => {}
            }
        }
    }

    #[test]
    fn every_step_has_text_and_hint() {
        assert_eq!(TUTORIALS.len(), 7);
        assert_eq!(TUTORIALS[0].steps.len(), 6);
        for t in TUTORIALS {
            assert!(!t.title.is_empty() && !t.blurb.is_empty() && !t.steps.is_empty());
            for s in t.steps {
                assert!(!s.title.is_empty() && !s.text.is_empty() && !s.hint.is_empty());
            }
        }
    }

    #[test]
    fn every_step_target_is_a_real_tab() {
        for t in TUTORIALS {
            for s in t.steps {
                assert!(
                    crate::Tab::ALL
                        .iter()
                        .any(|(t, _)| *t == crate::goto_tab(s.target)),
                    "{}: {} targets a tab that does not exist",
                    t.title,
                    s.title
                );
            }
        }
    }
}
