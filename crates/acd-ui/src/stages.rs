//! The design pipeline: six steps (Requirements, Size, Configuration, Optimize, Shape, Report),
//! followed by Analyze and Help. The step bar sits above the tab strip; the strip then shows only
//! the current step's tabs. A preference brings back the old flat strip.

use super::Tab;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Stage {
    Requirements,
    Size,
    Configuration,
    Optimize,
    Shape,
    Report,
    Analyze,
    Learn,
}

impl Stage {
    pub const ALL: [Stage; 8] = [
        Stage::Requirements,
        Stage::Size,
        Stage::Configuration,
        Stage::Optimize,
        Stage::Shape,
        Stage::Report,
        Stage::Analyze,
        Stage::Learn,
    ];

    /// The numbered steps of a design, in order. Analyze and Help are not steps.
    pub const STEPS: usize = 6;

    pub fn index(self) -> usize {
        Stage::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            Stage::Requirements => "Requirements",
            Stage::Size => "Size",
            Stage::Configuration => "Configuration",
            Stage::Optimize => "Optimize",
            Stage::Shape => "Shape",
            Stage::Report => "Report",
            Stage::Analyze => "Analyze",
            Stage::Learn => "Help",
        }
    }

    /// One line for the hover text of the step bar.
    pub fn hint(self) -> &'static str {
        match self {
            Stage::Requirements => "The mission and the performance the aircraft must meet",
            Stage::Size => "Constraint diagram, weights and the design point",
            Stage::Configuration => "Compare arrangements, wings, tails and engine positions",
            Stage::Optimize => "Optimizer, trades, sensitivity, uncertainty and surrogates",
            Stage::Shape => "Three views, outer shape and propellers",
            Stage::Report => "Reports and saved versions",
            Stage::Analyze => "Loads, performance, energy, propulsion and external tools",
            Stage::Learn => "Tutorials, method guides and the validation dossier",
        }
    }

    /// Tabs of the step, in the order they are shown; the first is the step's own screen.
    pub fn tabs(self) -> &'static [Tab] {
        match self {
            Stage::Requirements => &[Tab::Brief, Tab::Requirements, Tab::Editor, Tab::Fleet],
            Stage::Size => &[
                Tab::Diagram,
                Tab::Overview,
                Tab::Surface,
                Tab::Buildup,
                Tab::Vtol,
            ],
            Stage::Configuration => &[Tab::Compare],
            Stage::Optimize => &[
                Tab::Optimizer,
                Tab::Pareto,
                Tab::Sensitivity,
                Tab::Uncertainty,
                Tab::Surrogate,
                Tab::Studies,
            ],
            Stage::Shape => &[Tab::Layout, Tab::Builder, Tab::Propeller],
            Stage::Report => &[Tab::Report, Tab::Versions],
            Stage::Analyze => &[
                Tab::Loads,
                Tab::Structure,
                Tab::Performance,
                Tab::Energy,
                Tab::Vehicle,
                Tab::PropEnv,
                Tab::Tools,
            ],
            Stage::Learn => &[Tab::Learn, Tab::Validation],
        }
    }

    pub fn of(tab: Tab) -> Stage {
        Stage::ALL
            .into_iter()
            .find(|s| s.tabs().contains(&tab))
            .unwrap_or(Stage::Size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_is_in_exactly_one_stage() {
        for (t, name) in Tab::ALL {
            let n = Stage::ALL.iter().filter(|s| s.tabs().contains(t)).count();
            assert_eq!(n, 1, "{name} must belong to exactly one stage");
        }
        let total: usize = Stage::ALL.iter().map(|s| s.tabs().len()).sum();
        assert_eq!(total, Tab::ALL.len());
    }
}
