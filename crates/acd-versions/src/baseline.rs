//! Baselines: named snapshots that cannot be changed or deleted through the app or the CLI
//! (P-VER-01), tracked measures with their margin to the project's targets (P-VER-03) and the
//! difference report between two of them (P-VER-04).
//!
//! A baseline carries a SHA-256 over its content and the previous baseline's hash, so an edit made
//! to the file by hand is detected by [`verify`]. It is not a signature: someone who rewrites the
//! file and every hash after it is not detected.

use crate::store::{Snapshot, Store, StoreError};
use crate::summary::ResultSummary;
use crate::{compare, markdown};
use acd_core::units::{Dim, UnitSystem};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Review gates offered by the app; any other text is accepted too.
pub const GATES: [&str; 4] = ["SRR", "SFR", "PDR", "CDR"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Baseline {
    pub gate: String,
    /// Hash of the previous baseline, `None` for the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_hash: Option<String>,
    /// The result when the baseline was made, as JSON, so it reopens without a re-solve.
    pub results: String,
    pub sha256: String,
}

fn hash(s: &Snapshot, b: &Baseline) -> String {
    let text = serde_json::to_string(&(
        &b.gate,
        &s.name,
        &s.note,
        s.created,
        &s.toml,
        &b.results,
        &b.parent_hash,
    ))
    .unwrap_or_default();
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

impl Snapshot {
    /// The result recorded with a baseline, otherwise the stored summary.
    pub fn recorded(&self) -> Option<ResultSummary> {
        match &self.baseline {
            Some(b) => serde_json::from_str(&b.results).ok(),
            None => self.summary.clone(),
        }
    }
}

/// Why a baseline does not check out, or `Ok`. `all` is every snapshot of the store.
pub fn verify(s: &Snapshot, all: &[Snapshot]) -> Result<(), String> {
    let Some(b) = &s.baseline else {
        return Err("not a baseline".into());
    };
    if hash(s, b) != b.sha256 {
        return Err("content does not match its hash: the file was changed".into());
    }
    if let Some(p) = &b.parent_hash {
        if !all
            .iter()
            .any(|x| x.baseline.as_ref().is_some_and(|y| &y.sha256 == p))
        {
            return Err("the baseline before it is missing or was changed".into());
        }
    }
    Ok(())
}

impl Store {
    /// Every baseline, oldest first.
    pub fn baselines(&self) -> Result<Vec<Snapshot>, StoreError> {
        let mut v = self.list()?;
        v.retain(|s| s.baseline.is_some());
        Ok(v)
    }

    /// Save `toml` as a new baseline for review gate `gate`.
    pub fn baseline(
        &self,
        toml: &str,
        name: &str,
        gate: &str,
        note: &str,
    ) -> Result<Snapshot, StoreError> {
        if name.trim().is_empty() {
            return Err(StoreError::Unnamed);
        }
        let parent_hash = self
            .baselines()?
            .last()
            .and_then(|s| s.baseline.as_ref().map(|b| b.sha256.clone()));
        let mut s = self.save(toml, Some(name), note)?;
        let mut b = Baseline {
            gate: gate.trim().to_string(),
            parent_hash,
            results: serde_json::to_string(&s.summary)
                .map_err(|e| StoreError::Io(e.to_string()))?,
            sha256: String::new(),
        };
        b.sha256 = hash(&s, &b);
        s.baseline = Some(b);
        self.write(&s)?;
        Ok(s)
    }
}

/// A tracked measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Measure {
    TakeoffMass,
    EmptyMass,
    Range,
    UnitCost,
}

impl Measure {
    pub const ALL: [Measure; 4] = [
        Measure::TakeoffMass,
        Measure::EmptyMass,
        Measure::Range,
        Measure::UnitCost,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Measure::TakeoffMass => "Takeoff mass",
            Measure::EmptyMass => "Empty mass",
            Measure::Range => "Cruise range",
            Measure::UnitCost => "Cost per aircraft",
        }
    }

    /// True when the target is a floor, false when it is a ceiling.
    pub fn is_minimum(self) -> bool {
        self == Measure::Range
    }

    pub fn value(self, r: &ResultSummary) -> Option<f64> {
        r.metric(match self {
            Measure::TakeoffMass => "w0",
            Measure::EmptyMass => "empty",
            Measure::Range => "range",
            Measure::UnitCost => "unit_cost",
        })
    }

    /// The target written in the snapshot's project, SI.
    pub fn target(self, s: &Snapshot) -> Option<f64> {
        let t = s.project().ok()?.targets?;
        match self {
            Measure::TakeoffMass => t.max_takeoff_mass.map(|x| x.0),
            Measure::EmptyMass => t.max_empty_mass.map(|x| x.0),
            Measure::Range => t.min_range.map(|x| x.0),
            Measure::UnitCost => t.max_unit_cost,
        }
    }

    /// Display text of an SI value.
    pub fn show(self, v: f64, sys: UnitSystem) -> String {
        let dim = match self {
            Measure::TakeoffMass | Measure::EmptyMass => Dim::Mass,
            Measure::Range => Dim::Length,
            Measure::UnitCost => return format!("{:.2} M USD", v / 1e6),
        };
        match (self, sys) {
            (Measure::Range, UnitSystem::Si) => format!("{:.0} km", v / 1000.0),
            (Measure::Range, UnitSystem::Imperial) => format!("{:.0} nmi", v / 1852.0),
            _ => {
                let (x, unit) = sys.show(dim, v);
                format!("{x:.0} {unit}")
            }
        }
    }
}

/// Fractional margin to the target; positive means the target is met.
pub fn margin(m: Measure, value: f64, target: f64) -> Option<f64> {
    (target > 0.0).then(|| {
        if m.is_minimum() {
            (value - target) / target
        } else {
            (target - value) / target
        }
    })
}

fn row(cells: &[String]) -> String {
    format!("| {} |\n", cells.join(" | "))
}

fn percent(m: Option<f64>) -> String {
    m.map_or("-".into(), |m| format!("{:+.1}%", m * 100.0))
}

/// The difference report between two baselines, as Markdown: identity and hash check, changed
/// inputs and outputs, and the status of every requirement in each.
pub fn report(
    a: &Snapshot,
    b: &Snapshot,
    all: &[Snapshot],
    sys: UnitSystem,
) -> Result<String, StoreError> {
    let (pa, pb) = (a.project()?, b.project()?);
    let missing = || StoreError::Io("a baseline has no readable result".into());
    let (ra, rb) = (
        a.recorded().ok_or_else(missing)?,
        b.recorded().ok_or_else(missing)?,
    );
    let banner = pb.marking.as_ref().and_then(|m| m.line());
    let mut out = String::new();
    if let Some(m) = &banner {
        out.push_str(&format!("**{m}**\n\n"));
    }
    out.push_str(&format!(
        "# Baseline difference: {} to {}\n\n",
        a.name, b.name
    ));
    out.push_str(
        "| Baseline | Gate | Saved | SHA-256 | Check |\n| --- | --- | --- | --- | --- |\n",
    );
    for s in [a, b] {
        let base = s.baseline.as_ref();
        out.push_str(&row(&[
            s.name.clone(),
            base.map_or("-".into(), |x| x.gate.clone()),
            crate::time::format_utc(s.created),
            base.map_or("-".into(), |x| x.sha256.chars().take(12).collect()),
            verify(s, all).map_or_else(|e| format!("FAILED: {e}"), |()| "verified".into()),
        ]));
    }
    out.push('\n');
    let c = compare(&a.name, &pa, &ra, &b.name, &pb, &rb);
    out.push_str(&markdown::render(&c, None, sys));
    out.push_str("\n## Requirement targets\n\n");
    out.push_str(&format!(
        "| Measure | {0} | margin | {1} | margin | Target in {1} |\n| --- | --- | --- | --- | --- | --- |\n",
        a.name, b.name
    ));
    for m in Measure::ALL {
        let side = |s: &Snapshot, r: &ResultSummary| {
            let v = m.value(r);
            (
                v.map_or("-".into(), |v| m.show(v, sys)),
                percent(v.zip(m.target(s)).and_then(|(v, t)| margin(m, v, t))),
            )
        };
        let (va, ma) = side(a, &ra);
        let (vb, mb) = side(b, &rb);
        out.push_str(&row(&[
            m.label().into(),
            va,
            ma,
            vb,
            mb,
            m.target(b).map_or("none set".into(), |t| {
                let dir = if m.is_minimum() {
                    "at least"
                } else {
                    "at most"
                };
                format!("{dir} {}", m.show(t, sys))
            }),
        ]));
    }
    out.push_str(&format!(
        "\n## Constraint status\n\n| Constraint | {} | {} |\n| --- | --- | --- |\n",
        a.name, b.name
    ));
    let mut names: Vec<&str> = ra.margins.iter().map(|m| m.name.as_str()).collect();
    for m in &rb.margins {
        if !names.contains(&m.name.as_str()) {
            names.push(&m.name);
        }
    }
    for n in names {
        let status = |r: &ResultSummary| match r.margins.iter().find(|m| m.name == n) {
            None => "not present".to_string(),
            Some(m) => match m.margin {
                Some(x) if x >= -1e-6 => format!("met, {}", percent(Some(x))),
                Some(x) => format!("NOT MET, {}", percent(Some(x))),
                None => "NOT MET".into(),
            },
        };
        out.push_str(&row(&[n.to_string(), status(&ra), status(&rb)]));
    }
    if let Some(m) = &banner {
        out.push_str(&format!("\n**{m}**\n"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::tmp;

    const TEXT: &str = include_str!("../../../examples/fighter.toml");

    fn store(tag: &str) -> (Store, Snapshot, Snapshot) {
        let st = Store::open(tmp(tag).join("p.acd-snapshots"));
        let text = format!(
            "{TEXT}\n[targets]\nmax_takeoff_mass = \"100 kg\"\n\n[marking]\nbanner = \"TEST ONLY\"\n"
        );
        let a = st.baseline(&text, "SRR", "SRR", "first").unwrap();
        let heavier = text.replace("\"1800 kg\"", "\"2000 kg\"");
        assert_ne!(heavier, text);
        let b = st.baseline(&heavier, "PDR", "PDR", "").unwrap();
        (st, a, b)
    }

    #[test]
    fn baselines_refuse_every_change() {
        let (st, a, _) = store("locked");
        for e in [
            st.delete("SRR").unwrap_err(),
            st.rename("SRR", "other").unwrap_err(),
            st.set_note("SRR", "x").unwrap_err(),
            st.resummarize("SRR").unwrap_err(),
        ] {
            assert!(matches!(e, StoreError::Locked(_)), "{e}");
        }
        assert!(st.baseline(TEXT, "SRR", "SRR", "").is_err());
        assert!(st.baseline(TEXT, " ", "SRR", "").is_err());
        assert_eq!(st.get("SRR").unwrap(), a);
    }

    #[test]
    fn hashes_verify_and_detect_hand_edits() {
        let (st, a, b) = store("hash");
        let all = st.list().unwrap();
        assert_eq!(
            b.baseline.as_ref().unwrap().parent_hash,
            Some(a.baseline.as_ref().unwrap().sha256.clone())
        );
        for s in &all {
            verify(s, &all).unwrap();
        }
        let mut edited = a.clone();
        edited.toml = edited.toml.replace("\"1800 kg\"", "\"1700 kg\"");
        assert!(verify(&edited, &all).is_err());
        assert!(verify(&b, std::slice::from_ref(&b)).is_err());
    }

    #[test]
    fn baselines_travel_inside_the_project_file() {
        let (st, ..) = store("embed");
        let other = Store::open(tmp("embed2").join("q.acd-snapshots"));
        assert_eq!(other.import_embedded(&st.export_embedded(0)), 2);
        let all = other.list().unwrap();
        for s in &all {
            verify(s, &all).unwrap();
        }
    }

    #[test]
    fn report_lists_changes_margins_and_the_banner() {
        let (st, a, b) = store("report");
        let all = st.list().unwrap();
        let text = report(&a, &b, &all, UnitSystem::Si).unwrap();
        assert!(text.starts_with("**TEST ONLY**"), "{text}");
        for want in [
            "verified",
            "## Requirement targets",
            "at most 100 kg",
            "## Constraint status",
            "payload",
        ] {
            assert!(text.contains(want), "missing {want}: {text}");
        }
        assert!(margin(Measure::TakeoffMass, 110.0, 100.0).unwrap() < 0.0);
        assert!(margin(Measure::Range, 110.0, 100.0).unwrap() > 0.0);
    }
}
