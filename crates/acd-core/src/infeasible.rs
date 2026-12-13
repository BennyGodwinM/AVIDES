//! Plain-language reasons why a project has no feasible design point, with suggested relaxations.

use crate::solve::Solution;

/// Reasons for a missing design point. Empty when the solution has a design point.
pub fn why(sol: &Solution) -> Vec<String> {
    if sol.design.is_some() {
        return Vec::new();
    }
    let n = sol.curve.len().max(1);
    let with_req = sol.curve.iter().filter(|c| c.required.is_some()).count();
    let with_obj = sol.curve.iter().filter(|c| c.objective.is_some()).count();
    let mut out = Vec::new();

    if with_req == 0 {
        // Some constraint is unreachable at every wing loading on the grid.
        let mut worst: Vec<(usize, &String)> = sol
            .constraint_names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let bad = sol
                    .curve
                    .iter()
                    .filter(|c| c.per_constraint.get(i).is_some_and(|v| v.is_none()))
                    .count();
                (bad, name)
            })
            .filter(|(bad, _)| *bad > 0)
            .collect();
        worst.sort_by_key(|b| std::cmp::Reverse(b.0));
        if worst.is_empty() {
            out.push("No wing loading satisfies every constraint at once.".to_string());
        }
        for (bad, name) in worst.iter().take(3) {
            out.push(format!(
                "Constraint `{name}` is unreachable at {bad} of {n} wing loadings (the required lift coefficient exceeds the available maximum, or the speed or altitude is beyond what the polar can reach). Relax it, or raise the matching CL max or lower the speed, altitude or load factor."
            ));
        }
    } else if with_obj == 0 {
        out.push(format!(
            "The constraint diagram is feasible at {with_req} of {n} wing loadings, but the weight closure finds no takeoff weight there: the fuel and structure fractions leave nothing for payload and crew. Reduce range, payload or reserves, improve L/D or fuel consumption, or loosen the empty-weight model."
        ));
    } else {
        out.push(
            "The design point search failed even though some wing loadings close; check the weight model inputs.".to_string(),
        );
    }

    if sol.wing_loading_limit.is_finite() {
        let lo = sol
            .curve
            .iter()
            .filter(|c| c.required.is_some())
            .map(|c| c.ws)
            .fold(f64::INFINITY, f64::min);
        if with_req > 0 && lo > sol.wing_loading_limit {
            out.push(format!(
                "The wing-loading ceiling {:.0} N/m² (set by `{}`) lies below the lowest feasible wing loading {:.0} N/m². Relax that constraint, for example raise CL max or the allowed stall speed or distance.",
                sol.wing_loading_limit,
                sol.wing_loading_driver.as_deref().unwrap_or("a limit"),
                lo
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{solve, Project};

    #[test]
    fn feasible_example_has_no_reasons() {
        let t = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/class_fighter.toml"
        ))
        .unwrap();
        let sol = solve(&Project::from_toml(&t).unwrap());
        assert!(why(&sol).is_empty());
    }
}
