//! Learn tab: worked textbook examples (open one, see our result against the book's) and a guided
//! tutorial that walks through the app one step at a time. Progress is remembered in the per-user
//! config folder (`learn_progress`, next to the first-run tour marker).

use crate::stages::Stage;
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
    Mission,
    Compare,
}

/// The project a tutorial opens when it starts.
#[derive(Clone, Copy, Debug)]
pub enum Start {
    /// A new light aircraft with nothing entered yet.
    Blank,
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
    /// The design step each tutorial step follows, in order: the app ticks the tutorial step when
    /// that design step is done and the user has moved past it. Empty: the user ticks by hand.
    pub follows: &'static [Stage],
}

const MAIN_STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "1  Say what it must do",
        text: "On the Mission screen, type 800 lb (360 kg) for Payload and crew: four people and their bags. Type 600 nmi (1110 km) for Range. Look over the other values, which are typical for a light aircraft, and change any that differ for you. Then press Next: Size.",
        target: Goto::Mission,
        hint: "Ticks when payload and range are set and you move on.",
    },
    TutorialStep {
        title: "2  Read the size",
        text: "Each curve is one requirement. The aircraft has to sit above every curve and left of the dashed lines, and the dot is the lightest design that does. Find the curve or line the dot touches: that requirement drives your aircraft. Then press Next: Configuration.",
        target: Goto::Diagram,
        hint: "Ticks when a design meets every requirement and you move on.",
    },
    TutorialStep {
        title: "3  Choose a configuration",
        text: "Every row is sized on your own requirements. Read the takeoff weight change and the reasons for and against; click a name for the sources. Press Use this on a row, or Keep this and continue.",
        target: Goto::Compare,
        hint: "Ticks when you have chosen.",
    },
    TutorialStep {
        title: "4  Optimize",
        text: "Press Run the optimizer. It searches for the best design point and says which requirements limit it. If you change anything later, the step loses its tick until you run it again. Then press Next: Shape.",
        target: Goto::Optimizer,
        hint: "Ticks when the result matches your design and you move on.",
    },
    TutorialStep {
        title: "5  Check the shape",
        text: "The three views are drawn from your sizing and your choice. Check that the arrangement is the one you picked and read the length and span. Then press Next: Report.",
        target: Goto::Layout,
        hint: "Ticks when you press Next: Report.",
    },
    TutorialStep {
        title: "6  Save the report",
        text: "Save the full design report. It records your requirements, the sized aircraft, the values left at their typical figures and the methods used.",
        target: Goto::Report,
        hint: "Ticks when the report is saved.",
    },
];

const MAIN_FOLLOWS: &[Stage] = &[
    Stage::Requirements,
    Stage::Size,
    Stage::Configuration,
    Stage::Optimize,
    Stage::Shape,
    Stage::Report,
];

const CONFIGURATION_STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "1  Compare arrangements",
        text: "This is a sized light aircraft. Each row re-sizes it with another arrangement and shows the change in takeoff weight and wing area. A row marked estimate uses a factor with no book value; one marked check borrows data from a very different aircraft.",
        target: Goto::Compare,
        hint: "Done when you have found one option that is lighter and one that is heavier.",
    },
    TutorialStep {
        title: "2  Read why",
        text: "Click the name of an option. The card lists every point for and against with its book and section, and what the choice changes in the sizing.",
        target: Goto::Compare,
        hint: "Done when you can give one reason for and one against the option.",
    },
    TutorialStep {
        title: "3  Look beyond weight",
        text: "Switch between Wing position, Tail and Engine mount. Several of these barely change the weight: they are decided by visibility, ground clearance, loading and structure, which the text describes.",
        target: Goto::Compare,
        hint: "Done when you have opened all three.",
    },
    TutorialStep {
        title: "4  Use one and check it",
        text: "Press Use this on an option, then look at the three views. The previous design is kept in Versions.",
        target: Goto::Layout,
        hint: "Done when the drawing shows your choice.",
    },
];

const VTOL_STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "1  Read the hover sizing",
        text: "This tiltrotor is open on the Vertical lift screen. A vertical-lift aircraft is usually sized by hover: find the takeoff mass, the installed power and the disk loading.",
        target: Goto::Vtol,
        hint: "Done when you have noted those three numbers.",
    },
    TutorialStep {
        title: "2  Change the rotor size",
        text: "In the left panel lower Disk loading W/A by a fifth, which makes the rotors larger. Watch installed power, rotor radius and gross mass. A larger disk needs less hover power, but the rotors weigh more.",
        target: Goto::Vtol,
        hint: "Done when you can say which way power and mass moved.",
    },
    TutorialStep {
        title: "3  Change the mission",
        text: "Under Masses and mission, double Hover time and read the gross mass. Put it back and double Cruise range. See which one costs more mass for this aircraft.",
        target: Goto::Vtol,
        hint: "Done when you know whether hover or cruise costs more.",
    },
];

/// All guided tutorials, in display order. The first is the original six-step walkthrough.
pub const TUTORIALS: &[Tutorial] = &[
    Tutorial {
        start: Some(Start::Blank),
        title: "Design a four-seat light aircraft",
        blurb: "From a blank project through the six steps to a saved report, about 15 minutes.",
        steps: MAIN_STEPS,
        follows: MAIN_FOLLOWS,
    },
    Tutorial {
        start: Some(Start::Sizing(include_str!("../../../examples/class_light.toml"))),
        title: "Choosing a configuration",
        blurb: "Compare arrangements, read the reasons, and pick one.",
        steps: CONFIGURATION_STEPS,
        follows: &[],
    },
    Tutorial {
        start: Some(Start::Vertical(include_str!("../../../examples-vtol/tiltrotor.toml"))),
        title: "Sizing a VTOL",
        blurb: "What hover does to a tiltrotor's power and weight.",
        steps: VTOL_STEPS,
        follows: &[],
    },
    Tutorial {
        start: Some(Start::Sizing(include_str!("../../../examples/tutorials/bwb_airliner.toml"))),
        title: "Novel configuration 1: blended wing body airliner",
        blurb: "Size a BWB, compare it with a conventional airliner, find what the layout is really worth and what it breaks.",
        steps: novel::BWB_STEPS,
        follows: &[],
    },
    Tutorial {
        start: Some(Start::Sizing(include_str!("../../../examples/tutorials/box_wing_regional.toml"))),
        title: "Novel configuration 2: box-wing regional jet",
        blurb: "Test a published induced-drag gain against the placeholder penalties that come with it.",
        steps: novel::BOX_STEPS,
        follows: &[],
    },
    Tutorial {
        start: Some(Start::Vertical(include_str!("../../../examples/tutorials/tilt_air_taxi.toml"))),
        title: "Novel configuration 3: tilt-prop air taxi",
        blurb: "Size a four-seat electric tilt-prop: hover sets the power, disk loading sets the weight.",
        steps: novel::TAXI_STEPS,
        follows: &[],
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
    crate::help::config_dir().map(|d| d.join("learn_progress2"))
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

    /// Tick the active step when the app shows its work is finished: `done` says whether a design
    /// step is complete and `at` is the step on screen. True when the whole tutorial just ended.
    pub fn follow(&mut self, done: impl Fn(Stage) -> bool, at: Stage) -> bool {
        let Some((ti, step)) = self.active else {
            return false;
        };
        let Some(&st) = TUTORIALS[ti].follows.get(step) else {
            return false;
        };
        // Arriving is not finishing: wait until the user moves on, except after the last step.
        if !(done(st) && (at.index() > st.index() || st == Stage::Report)) {
            return false;
        }
        self.ensure();
        self.done[ti][step] = true;
        self.save();
        let last = step + 1 >= TUTORIALS[ti].steps.len();
        self.active = (!last).then_some((ti, step + 1));
        last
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
        "Your first design",
        "The main tutorial in five minutes, from blank project to saved report.",
        "first-design",
    ),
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
        ui.label("Narrated walkthroughs in 4K. They are not installed with the app: they open in your browser on the user guide site, which needs a connection.");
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
    let auto = !TUTORIALS[ti].follows.is_empty();
    let mut card = |ui: &mut egui::Ui| {
        ui.label(RichText::new(TUTORIALS[ti].title).small().weak());
        if auto {
            for (i, t) in steps.iter().enumerate() {
                let mark = if state.done[ti][i] { "✓" } else { " " };
                let text = RichText::new(format!("{mark}  {}", t.title));
                ui.label(if i == step {
                    text.strong()
                } else {
                    text.weak()
                });
            }
            ui.separator();
        }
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
        let auto = !TUTORIALS[ti].follows.is_empty();
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if auto {
                    "Skip step"
                } else if step + 1 >= n {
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
    };
    // Beside the screen where there is room, so it never covers what it talks about.
    if ctx.content_rect().width() >= 900.0 {
        egui::SidePanel::right("acd_tutorial")
            .exact_width(300.0)
            .resizable(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, &mut card);
            });
    } else {
        egui::Window::new("Tutorial")
            .id(egui::Id::new("acd_learn_window"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -40.0])
            .collapsible(true)
            .resizable(false)
            .default_width(320.0)
            .show(ctx, card);
    }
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
        assert_eq!(d[2], vec![false; 3]);
        assert_eq!(format_progress(&d[..4]), "0,2\n1\n\n0,3");
    }

    #[test]
    fn the_main_tutorial_ticks_only_after_moving_on() {
        let mut st = State::default();
        st.ensure();
        st.done = parse_progress("");
        st.active = Some((0, 0));
        // Done but still on the step: the user has not moved on.
        st.follow(|_| true, Stage::Requirements);
        assert_eq!(st.active, Some((0, 0)));
        // Moved on without finishing it.
        st.follow(|_| false, Stage::Size);
        assert_eq!(st.active, Some((0, 0)));
        st.follow(|_| true, Stage::Size);
        assert_eq!(st.active, Some((0, 1)));
        assert_eq!(TUTORIALS[0].steps.len(), TUTORIALS[0].follows.len());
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
                Some(Start::Blank) | None => {}
            }
        }
    }

    #[test]
    fn every_step_has_text_and_hint() {
        assert_eq!(TUTORIALS.len(), 6);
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
