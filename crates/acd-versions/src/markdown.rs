//! Markdown rendering of a comparison, for `acd diff --markdown` and for reports.

use crate::attribution::Attribution;
use crate::diff::{format_sig, group_title, Comparison, ConstraintStatus, ParamDiff};
use crate::result::{format_delta, format_metric, Presence, ResultDiff};
use acd_core::units::UnitSystem;
use std::fmt::Write;

fn pct(p: Option<f64>) -> String {
    p.map_or("-".into(), |p| format!("{p:+.1}%"))
}

fn pp(d: f64) -> String {
    format!("{:+.1} pt", d * 100.0)
}

fn margin(m: Option<f64>) -> String {
    m.map_or("-".into(), |m| format!("{:.1}%", m * 100.0))
}

fn esc(s: &str) -> String {
    s.replace('|', "\\|")
}

/// Result table: metric, A, B, delta and percentage.
pub fn result_section(r: &ResultDiff, sys: UnitSystem, a: &str, b: &str) -> String {
    let mut s = String::new();
    if !r.feasible_a || !r.feasible_b {
        let _ = writeln!(
            s,
            "**Feasibility:** {} is {}, {} is {}.\n",
            a,
            if r.feasible_a {
                "feasible"
            } else {
                "infeasible"
            },
            b,
            if r.feasible_b {
                "feasible"
            } else {
                "infeasible"
            }
        );
    }
    if let Some((x, y)) = &r.method_change {
        let _ = writeln!(s, "**Method:** {x} -> {y}\n");
    }
    let _ = writeln!(
        s,
        "| Result | {} | {} | Change | % |\n| --- | ---: | ---: | ---: | ---: |",
        esc(a),
        esc(b)
    );
    for m in &r.metrics {
        if (m.a.is_none() && m.b.is_none()) || (m.a == Some(0.0) && m.b == Some(0.0)) {
            continue;
        }
        let f =
            |v: Option<f64>| v.map_or("-".into(), |v| format_metric(m.kind, v, sys, r.propeller));
        let d = m
            .delta
            .map_or("-".into(), |d| format_delta(m.kind, d, sys, r.propeller));
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} |",
            m.label,
            f(m.a),
            f(m.b),
            d,
            pct(m.pct)
        );
    }
    let moved: Vec<_> = r
        .margins
        .iter()
        .filter(|m| m.presence != Presence::Both || m.delta.is_some_and(|d| d.abs() >= 5e-4))
        .collect();
    if !moved.is_empty() {
        let _ = writeln!(s, "\n**Constraint margins**\n\n| Constraint | {} | {} | Change |\n| --- | ---: | ---: | ---: |", esc(a), esc(b));
        for m in moved {
            let tag = match m.presence {
                Presence::OnlyA => " (removed)",
                Presence::OnlyB => " (new)",
                Presence::Both => "",
            };
            let _ = writeln!(
                s,
                "| {}{} | {} | {} | {} |",
                esc(&m.name),
                tag,
                margin(m.a),
                margin(m.b),
                m.delta.map_or("-".into(), pp)
            );
        }
    }
    if !r.drivers.is_empty() {
        let _ = writeln!(s, "\n**Driver changes**\n");
        for d in &r.drivers {
            let _ = writeln!(
                s,
                "- {} {}",
                d.name,
                if d.now_active {
                    "now sets the design point"
                } else {
                    "no longer sets the design point"
                }
            );
        }
    }
    let comps: Vec<_> = r.components.iter().filter(|c| c.delta != 0.0).collect();
    if !comps.is_empty() {
        let _ = writeln!(s, "\n**Component masses**\n\n| Component | {} | {} | Change | % |\n| --- | ---: | ---: | ---: | ---: |", esc(a), esc(b));
        for c in comps {
            let f = |v: Option<f64>| {
                v.map_or("-".into(), |v| {
                    format_metric(crate::result::MetricKind::Mass, v, sys, false)
                })
            };
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} | {} |",
                esc(&c.name),
                f(c.a),
                f(c.b),
                format_delta(crate::result::MetricKind::Mass, c.delta, sys, false),
                pct(c.pct)
            );
        }
    }
    s
}

/// Parameter changes grouped by section, with a constraint summary.
pub fn params_section(p: &ParamDiff, sys: UnitSystem) -> String {
    let mut s = String::new();
    if p.is_empty() {
        return "No input differences.\n".into();
    }
    if !p.constraints.is_empty() {
        let _ = writeln!(s, "**Constraints**\n");
        for c in &p.constraints {
            let what = match c.status {
                ConstraintStatus::Added => "added".to_string(),
                ConstraintStatus::Removed => "removed".to_string(),
                ConstraintStatus::Enabled => "enabled".to_string(),
                ConstraintStatus::Disabled => "disabled".to_string(),
                ConstraintStatus::Modified => format!("changed ({})", c.fields.join(", ")),
            };
            let _ = writeln!(s, "- `{}` {}", c.name, what);
        }
        s.push('\n');
    }
    for (g, items) in p.groups() {
        let _ = writeln!(
            s,
            "**{}**\n\n| Field | Before | After | % |\n| --- | --- | --- | ---: |",
            group_title(&g)
        );
        for c in items {
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} |",
                esc(&c.label()),
                esc(&c.old_text(sys)),
                esc(&c.new_text(sys)),
                pct(c.pct)
            );
        }
        s.push('\n');
    }
    s
}

/// Attribution of the objective (and, briefly, other masses) to changed inputs.
pub fn attribution_section(at: &Attribution, sys: UnitSystem, propeller: bool) -> String {
    let mut s = String::new();
    if let Some(n) = &at.note {
        return format!("{n}\n");
    }
    for key in ["objective", "fuel", "ws"] {
        let Some(m) = at.metric(key) else { continue };
        let _ = writeln!(
            s,
            "**What caused the change in {}** ({} -> {}, {})\n\n| Input | Share | % of change |\n| --- | ---: | ---: |",
            m.label.to_lowercase(),
            format_metric(m.kind, m.a, sys, propeller),
            format_metric(m.kind, m.b, sys, propeller),
            format_delta(m.kind, m.total, sys, propeller)
        );
        for c in m.sorted() {
            let share = match c.value {
                Some(v) => format_delta(m.kind, v, sys, propeller),
                None => "infeasible".into(),
            };
            let frac = c
                .value
                .filter(|_| m.total != 0.0)
                .map_or("-".into(), |v| format!("{:.0}%", v / m.total * 100.0));
            let _ = writeln!(s, "| {} | {} | {} |", esc(&c.label), share, frac);
        }
        let _ = writeln!(
            s,
            "| *interaction between inputs* | {} | {} |\n",
            format_delta(m.kind, m.residual, sys, propeller),
            if m.total != 0.0 {
                format!("{:.0}%", m.residual / m.total * 100.0)
            } else {
                "-".into()
            }
        );
    }
    if at.merged {
        let _ = writeln!(
            s,
            "_Inputs were merged by constraint or section because there are {} changes._",
            at.n_changes
        );
    }
    s
}

/// The whole comparison as a Markdown document.
pub fn render(c: &Comparison, at: Option<&Attribution>, sys: UnitSystem) -> String {
    let mut s = format!("# Design comparison: {} vs {}\n\n", c.a_label, c.b_label);
    if let Some(o) = c.result.metric("objective") {
        if let (Some(d), Some(p)) = (o.delta, o.pct) {
            let _ = writeln!(
                s,
                "{} changes by {} ({}) going from **{}** to **{}**.\n",
                c.result.objective_label.1,
                format_delta(o.kind, d, sys, c.result.propeller),
                pct(Some(p)),
                c.a_label,
                c.b_label
            );
        }
    }
    let _ = writeln!(
        s,
        "## Results\n\n{}",
        result_section(&c.result, sys, &c.a_label, &c.b_label)
    );
    if let Some(at) = at {
        let _ = writeln!(
            s,
            "## What caused it\n\n{}",
            attribution_section(at, sys, c.result.propeller)
        );
    }
    let _ = writeln!(s, "## Inputs\n\n{}", params_section(&c.params, sys));
    let _ = format_sig(0.0);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{attribute, compare, summarize};
    use acd_core::Project;

    #[test]
    fn renders_all_sections() {
        let a = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let mut b = a.clone();
        b.masses.payload.0 *= 1.2;
        b.aero.cd0 = 0.025;
        b.constraints.remove(0);
        let (sa, sb) = (summarize(&a), summarize(&b));
        let c = compare("base", &a, &sa, "heavy", &b, &sb);
        let at = attribute(&a, &b, &sa, &sb);
        let md = render(&c, Some(&at), UnitSystem::Si);
        for needle in [
            "# Design comparison: base vs heavy",
            "## Results",
            "Takeoff mass",
            "## What caused it",
            "interaction between inputs",
            "## Inputs",
            "removed",
            "masses",
        ] {
            assert!(md.contains(needle), "missing {needle}\n{md}");
        }
        let imp = render(&c, None, UnitSystem::Imperial);
        assert!(imp.contains(" lb"));
    }
}
