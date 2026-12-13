//! One design-check summary over every report-only section.
//!
//! Each section already judges itself (stability margins, gear geometry, energy balance, flutter
//! speed, and so on). This module only gathers those verdicts from the finished [`Solution`]
//! into one flat list so a run can say "N pass, N warn, N fail" in one place. It reads the
//! section reports and never feeds anything back: no check changes the sizing or the optimizer.
//!
//! Sections that carry a [`crate::stability::Check`] list (stability, balance, landing gear,
//! supersonic, solar, carrier, IR signature, powertrain) are copied as they are. The family,
//! multi-mission and aeroelastics sections have no check list of their own, so their existing
//! pass/fail fields are turned into checks here (variant closes, W/S and thrust cover the
//! constraint, flutter and divergence speed against `margin_factor * VD`).

use crate::solve::Solution;
use crate::stability::{Check, Status};
use serde::Serialize;

/// Outcome of one check.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Pass,
    /// Outside the typical range, but not a hard limit.
    Warn,
    Fail,
}

impl CheckStatus {
    pub fn label(self) -> &'static str {
        match self {
            CheckStatus::Pass => "pass",
            CheckStatus::Warn => "warn",
            CheckStatus::Fail => "FAIL",
        }
    }
}

impl From<Status> for CheckStatus {
    fn from(s: Status) -> Self {
        match s {
            Status::Ok => CheckStatus::Pass,
            Status::Warn => CheckStatus::Warn,
            Status::Fail => CheckStatus::Fail,
        }
    }
}

/// One check from one report section.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct DesignCheck {
    /// Section key, e.g. `stability`, `landing_gear`.
    pub section: String,
    pub name: String,
    /// Computed value; `None` when it could not be computed (e.g. a variant that does not close).
    pub value: Option<f64>,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    pub status: CheckStatus,
    pub note: String,
}

impl DesignCheck {
    /// Expected range as text (`>= 1.150`, `0.100 to 0.300`, `-`).
    pub fn range_text(&self) -> String {
        match (self.lo, self.hi) {
            (Some(l), Some(u)) => format!("{l:.3} to {u:.3}"),
            (Some(l), None) => format!(">= {l:.3}"),
            (None, Some(u)) => format!("<= {u:.3}"),
            _ => "-".into(),
        }
    }
    pub fn value_text(&self) -> String {
        self.value.map_or("-".into(), |v| format!("{v:.3}"))
    }
}

/// Pass, warn and fail counts.
#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Tally {
    pub pass: usize,
    pub warn: usize,
    pub fail: usize,
}

/// Every check of every section present in the project, in report order.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct DesignChecks {
    pub checks: Vec<DesignCheck>,
}

impl DesignChecks {
    pub fn tally(&self) -> Tally {
        let mut t = Tally::default();
        for c in &self.checks {
            match c.status {
                CheckStatus::Pass => t.pass += 1,
                CheckStatus::Warn => t.warn += 1,
                CheckStatus::Fail => t.fail += 1,
            }
        }
        t
    }
    pub fn is_empty(&self) -> bool {
        self.checks.is_empty()
    }
    pub fn has_failures(&self) -> bool {
        self.checks.iter().any(|c| c.status == CheckStatus::Fail)
    }
    pub fn failing(&self) -> impl Iterator<Item = &DesignCheck> {
        self.checks.iter().filter(|c| c.status == CheckStatus::Fail)
    }
    /// "12 pass, 2 warn, 1 fail".
    pub fn summary(&self) -> String {
        let t = self.tally();
        format!("{} pass, {} warn, {} fail", t.pass, t.warn, t.fail)
    }
    /// One-line text for a check, used by the CLI and the UI.
    pub fn line(c: &DesignCheck) -> String {
        format!(
            "[{}] {}: {} = {} (expected {}){}",
            c.section,
            c.name,
            c.status.label(),
            c.value_text(),
            c.range_text(),
            if c.note.is_empty() {
                String::new()
            } else {
                format!(" - {}", c.note)
            }
        )
    }
    pub fn csv(&self) -> String {
        let mut s = String::from("section,name,value,lo,hi,status,note\n");
        let f = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v}"));
        for c in &self.checks {
            s.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                csv_field(&c.section),
                csv_field(&c.name),
                f(c.value),
                f(c.lo),
                f(c.hi),
                match c.status {
                    CheckStatus::Pass => "pass",
                    CheckStatus::Warn => "warn",
                    CheckStatus::Fail => "fail",
                },
                csv_field(&c.note)
            ));
        }
        s
    }
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn push_list(out: &mut Vec<DesignCheck>, section: &str, list: &[Check]) {
    for c in list {
        out.push(DesignCheck {
            section: section.to_string(),
            name: c.name.clone(),
            value: Some(c.value).filter(|v| v.is_finite()),
            lo: c.lo,
            hi: c.hi,
            status: c.status.into(),
            note: c.note.clone(),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn flag(
    out: &mut Vec<DesignCheck>,
    section: &str,
    name: String,
    ok: bool,
    value: Option<f64>,
    lo: Option<f64>,
    hi: Option<f64>,
    note: &str,
) {
    out.push(DesignCheck {
        section: section.to_string(),
        name,
        value,
        lo,
        hi,
        status: if ok {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        note: note.to_string(),
    });
}

/// Gather the checks of every section present on `s`. Sections without a design point are absent
/// from `s` and so contribute nothing.
pub fn collect(s: &Solution) -> DesignChecks {
    let mut v = Vec::new();
    if let Some(r) = &s.stability {
        push_list(&mut v, "stability", &r.checks);
    }
    if let Some(r) = &s.balance {
        push_list(&mut v, "balance", &r.checks);
    }
    if let Some(r) = &s.landing_gear {
        push_list(&mut v, "landing_gear", &r.checks);
    }
    if let Some(r) = &s.supersonic {
        push_list(&mut v, "supersonic", &r.checks);
    }
    if let Some(r) = &s.solar {
        push_list(&mut v, "solar", &r.checks);
    }
    if let Some(r) = &s.carrier {
        push_list(&mut v, "carrier", &r.checks);
    }
    if let Some(r) = &s.ir_signature {
        push_list(&mut v, "ir_signature", &r.checks);
    }
    if let Some(r) = &s.powertrain {
        push_list(&mut v, "powertrain", &r.checks);
    }
    if let Some(m) = &s.multimission {
        for r in &m.rows {
            flag(
                &mut v,
                "multimission",
                format!("{}: weight closure", r.name),
                r.w0.is_some(),
                r.w0_ratio,
                None,
                None,
                "value is takeoff mass over the envelope mass; a mission that does not close fails",
            );
        }
    }
    if let Some(f) = &s.family {
        for r in &f.rows {
            flag(
                &mut v,
                "family",
                format!("{}: weight closure", r.name),
                r.w0.is_some(),
                r.w0.map(|w| w / f.base_w0),
                None,
                None,
                "value is variant takeoff mass over the base mass",
            );
            if r.w0.is_some() {
                flag(
                    &mut v,
                    "family",
                    format!("{}: wing loading within limit", r.name),
                    r.ws_ok,
                    r.ws,
                    None,
                    f.ws_limit.filter(|l| l.is_finite()),
                    "stall and landing wing-loading ceiling (N/m2)",
                );
                flag(
                    &mut v,
                    "family",
                    format!("{}: thrust or power covers constraints", r.name),
                    r.thrust_ok,
                    r.available_loading,
                    r.required_loading,
                    None,
                    "available loading against the constraint-diagram requirement",
                );
            }
        }
    }
    if let Some(a) = s.depth.as_ref().and_then(|d| d.aeroelastics.as_ref()) {
        let margin = if a.vd_eas_ms > 0.0 {
            a.required_eas_ms / a.vd_eas_ms
        } else {
            f64::NAN
        };
        let lo = Some(margin).filter(|m| m.is_finite());
        if let Some(d) = &a.divergence {
            flag(
                &mut v,
                "aeroelastics",
                "Divergence speed over VD".into(),
                d.meets_requirement,
                Some(d.ratio_to_vd),
                lo,
                None,
                "required factor on VD (14 CFR 25.629(b)(1))",
            );
        }
        if let Some(fl) = &a.flutter {
            if let Some(ok) = fl.meets_requirement {
                flag(
                    &mut v,
                    "aeroelastics",
                    "Flutter speed over VD".into(),
                    ok,
                    fl.ratio_to_vd,
                    lo,
                    None,
                    "required factor on VD (14 CFR 25.629(b)(1))",
                );
            }
        }
        if let Some(e) = &a.external {
            if let Some(ok) = e.flutter_meets_requirement {
                flag(
                    &mut v,
                    "aeroelastics",
                    format!("{} flutter speed over VD", e.source),
                    ok,
                    e.flutter_ratio_to_vd,
                    lo,
                    None,
                    "external solver result",
                );
            }
            if let Some(ok) = e.divergence_meets_requirement {
                flag(
                    &mut v,
                    "aeroelastics",
                    format!("{} divergence speed over VD", e.source),
                    ok,
                    e.divergence_ratio_to_vd,
                    lo,
                    None,
                    "external solver result",
                );
            }
        }
    }
    DesignChecks { checks: v }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chk(section: &str, status: CheckStatus) -> DesignCheck {
        DesignCheck {
            section: section.into(),
            name: "n".into(),
            value: Some(1.0),
            lo: Some(0.5),
            hi: None,
            status,
            note: String::new(),
        }
    }

    #[test]
    fn tally_and_failures() {
        let d = DesignChecks {
            checks: vec![
                chk("a", CheckStatus::Pass),
                chk("a", CheckStatus::Warn),
                chk("b", CheckStatus::Fail),
                chk("b", CheckStatus::Pass),
            ],
        };
        assert_eq!(
            d.tally(),
            Tally {
                pass: 2,
                warn: 1,
                fail: 1
            }
        );
        assert!(d.has_failures());
        assert_eq!(d.failing().count(), 1);
        assert_eq!(d.summary(), "2 pass, 1 warn, 1 fail");
        assert!(!DesignChecks::default().has_failures());
    }

    #[test]
    fn status_mapping_and_range_text() {
        assert_eq!(CheckStatus::from(Status::Ok), CheckStatus::Pass);
        assert_eq!(CheckStatus::from(Status::Warn), CheckStatus::Warn);
        assert_eq!(CheckStatus::from(Status::Fail), CheckStatus::Fail);
        assert_eq!(chk("a", CheckStatus::Pass).range_text(), ">= 0.500");
        let mut c = chk("a", CheckStatus::Pass);
        c.lo = None;
        assert_eq!(c.range_text(), "-");
        c.hi = Some(2.0);
        assert_eq!(c.range_text(), "<= 2.000");
    }

    #[test]
    fn csv_quotes_fields_and_leaves_missing_values_empty() {
        let mut c = chk("s", CheckStatus::Fail);
        c.name = "a, b".into();
        c.value = None;
        c.note = "say \"hi\"".into();
        let csv = DesignChecks { checks: vec![c] }.csv();
        let mut lines = csv.lines();
        assert_eq!(lines.next(), Some("section,name,value,lo,hi,status,note"));
        assert_eq!(
            lines.next(),
            Some("s,\"a, b\",,0.5,,fail,\"say \"\"hi\"\"\"")
        );
    }

    #[test]
    fn nonfinite_values_become_none() {
        let src = [Check {
            name: "x".into(),
            value: f64::NAN,
            lo: None,
            hi: None,
            status: Status::Warn,
            note: String::new(),
        }];
        let mut out = Vec::new();
        push_list(&mut out, "stability", &src);
        assert_eq!(out[0].value, None);
        assert_eq!(out[0].status, CheckStatus::Warn);
    }
}
