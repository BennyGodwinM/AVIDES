//! The design pipeline: the app's tabs grouped into stages (Define, Size, Optimize, Configure,
//! Analyze, Deliver) plus Learn. The stage rail sits above the tab strip; the strip then shows only
//! the current stage's tabs. A preference brings back the old flat strip.

use super::Tab;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Stage {
    Define,
    Size,
    Optimize,
    Configure,
    Analyze,
    Deliver,
    Learn,
}

impl Stage {
    pub const ALL: [Stage; 7] = [
        Stage::Define,
        Stage::Size,
        Stage::Optimize,
        Stage::Configure,
        Stage::Analyze,
        Stage::Deliver,
        Stage::Learn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Stage::Define => "Define",
            Stage::Size => "Size",
            Stage::Optimize => "Optimize",
            Stage::Configure => "Configure",
            Stage::Analyze => "Analyze",
            Stage::Deliver => "Deliver",
            Stage::Learn => "Learn",
        }
    }

    /// One line for the hover text of the rail.
    pub fn hint(self) -> &'static str {
        match self {
            Stage::Define => "Requirements, inputs and the aircraft database",
            Stage::Size => "Constraint diagram, weights and the design point",
            Stage::Optimize => "Optimizer, trades, sensitivity, uncertainty and surrogates",
            Stage::Configure => "Layout, outer mold line, rotors and propellers",
            Stage::Analyze => "Loads, performance, energy, propulsion and external tools",
            Stage::Deliver => "Reports and saved versions",
            Stage::Learn => "Tutorials, method guides and the validation dossier",
        }
    }

    /// Tabs of the stage, in the order they are shown.
    pub fn tabs(self) -> &'static [Tab] {
        match self {
            Stage::Define => &[Tab::Requirements, Tab::Editor, Tab::Fleet],
            Stage::Size => &[Tab::Overview, Tab::Diagram, Tab::Surface, Tab::Buildup],
            Stage::Optimize => &[
                Tab::Optimizer,
                Tab::Pareto,
                Tab::Sensitivity,
                Tab::Uncertainty,
                Tab::Surrogate,
                Tab::Studies,
            ],
            Stage::Configure => &[
                Tab::Compare,
                Tab::Builder,
                Tab::Layout,
                Tab::Vtol,
                Tab::Propeller,
            ],
            Stage::Analyze => &[
                Tab::Loads,
                Tab::Performance,
                Tab::Energy,
                Tab::Vehicle,
                Tab::PropEnv,
                Tab::Tools,
            ],
            Stage::Deliver => &[Tab::Report, Tab::Versions],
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
