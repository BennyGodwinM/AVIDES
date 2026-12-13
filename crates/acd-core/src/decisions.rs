//! Decision log: a dated record of why each design choice was made.
//!
//! Report only, like [`crate::concepts`]: `[[decision]]` entries never change the sizing and
//! need no sized design point. The log is validated when the project loads, then listed newest
//! first in the CLI, the HTML report and `decisions.csv`.
//!
//! Each entry has a `date` (a quoted `YYYY-MM-DD` string, checked against the calendar), a
//! `title`, the `choice` made, the `alternatives` considered, the `rationale`, a `status`
//! (`open`, `decided` or `superseded`) and an optional `affects` list of project section
//! names (the top-level tables of the project file). Order: newest date first; entries on the
//! same date keep the later one in the file first, so a later entry reads as the newer one.
//!
//! This is bookkeeping, not an engineering method: there are no equations and no book source.

use serde::{Deserialize, Serialize};

/// Lifecycle of a decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    /// Still being weighed: the choice may be empty.
    Open,
    /// Made and in force.
    #[default]
    Decided,
    /// Replaced by a later decision (kept for the record).
    Superseded,
}

impl DecisionStatus {
    pub fn label(self) -> &'static str {
        match self {
            DecisionStatus::Open => "open",
            DecisionStatus::Decided => "decided",
            DecisionStatus::Superseded => "superseded",
        }
    }
}

/// One `[[decision]]` entry as written in the project file.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DecisionEntry {
    /// Calendar date, `YYYY-MM-DD`, written as a quoted string.
    pub date: String,
    pub title: String,
    /// What was chosen (may be empty only while `status = "open"`).
    pub choice: String,
    pub alternatives: Vec<String>,
    pub rationale: String,
    pub status: DecisionStatus,
    /// Project sections the decision touches, e.g. `["constraints", "mission"]`.
    pub affects: Vec<String>,
}

const MAX_ENTRIES: usize = 500;

/// True for a real calendar date written `YYYY-MM-DD` (years 1900 to 2999).
pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let t = &s[r];
        t.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| t.parse().ok())?
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    if !(1900..=2999).contains(&y) || !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    d <= days
}

/// Validate the log. `sections` are the accepted names for `affects`.
pub fn check(entries: &[DecisionEntry], sections: &[&str]) -> Result<(), String> {
    if entries.len() > MAX_ENTRIES {
        return Err(format!(
            "[[decision]] has {} entries (at most {MAX_ENTRIES})",
            entries.len()
        ));
    }
    for (i, e) in entries.iter().enumerate() {
        let at = format!("[[decision]] #{}", i + 1);
        if !valid_date(&e.date) {
            return Err(format!(
                "{at}: date \"{}\" must be a real calendar date written as a quoted \"YYYY-MM-DD\" string",
                e.date
            ));
        }
        if e.title.trim().is_empty() {
            return Err(format!("{at}: title must not be empty"));
        }
        let at = format!("{at} ({})", e.title.trim());
        if e.choice.trim().is_empty() && e.status != DecisionStatus::Open {
            return Err(format!(
                "{at}: choice must not be empty unless status is \"open\""
            ));
        }
        if let Some(a) = e.alternatives.iter().find(|a| a.trim().is_empty()) {
            return Err(format!(
                "{at}: alternatives must not contain an empty entry (got {a:?})"
            ));
        }
        if let Some(a) = e.affects.iter().find(|a| !sections.contains(&a.as_str())) {
            return Err(format!(
                "{at}: affects names unknown section `{a}` (expected a top-level project table, e.g. constraints, mission, masses)"
            ));
        }
        if let Some(j) = entries[..i]
            .iter()
            .position(|o| o.date == e.date && o.title.trim() == e.title.trim())
        {
            return Err(format!(
                "{at}: duplicates [[decision]] #{} (same date and title)",
                j + 1
            ));
        }
    }
    Ok(())
}

/// A decision as reported (the entry plus its position in the file).
#[derive(Clone, Debug, Serialize)]
pub struct DecisionRow {
    /// 1-based position in the project file.
    pub index: usize,
    #[serde(flatten)]
    pub entry: DecisionEntry,
}

/// The log, newest first, with status counts.
#[derive(Clone, Debug, Serialize)]
pub struct DecisionLog {
    pub entries: Vec<DecisionRow>,
    pub open: usize,
    pub decided: usize,
    pub superseded: usize,
}

/// Build the report from the validated entries (`None` when there are none).
pub fn report(entries: &[DecisionEntry]) -> Option<DecisionLog> {
    if entries.is_empty() {
        return None;
    }
    let mut rows: Vec<DecisionRow> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| DecisionRow {
            index: i + 1,
            entry: e.clone(),
        })
        .collect();
    // ISO dates sort as text; ties: the later file position first.
    rows.sort_by(|a, b| b.entry.date.cmp(&a.entry.date).then(b.index.cmp(&a.index)));
    let n = |s: DecisionStatus| entries.iter().filter(|e| e.status == s).count();
    Some(DecisionLog {
        open: n(DecisionStatus::Open),
        decided: n(DecisionStatus::Decided),
        superseded: n(DecisionStatus::Superseded),
        entries: rows,
    })
}

impl DecisionLog {
    /// Summary rows for the CLI and the HTML report.
    pub fn rows(&self) -> Vec<(String, String)> {
        vec![
            ("Decisions".into(), self.entries.len().to_string()),
            (
                "Status".into(),
                format!(
                    "{} decided, {} open, {} superseded",
                    self.decided, self.open, self.superseded
                ),
            ),
        ]
    }

    /// Plain-text listing, newest first (used by `acd decisions` and the `acd run` block).
    pub fn render(&self, limit: Option<usize>) -> String {
        let mut s = String::new();
        for (k, v) in self.rows() {
            s += &format!("  {k:<30} {v}\n");
        }
        for r in self.entries.iter().take(limit.unwrap_or(usize::MAX)) {
            let e = &r.entry;
            s += &format!("\n  {}  [{}]  {}\n", e.date, e.status.label(), e.title);
            if !e.choice.trim().is_empty() {
                s += &format!("      choice:        {}\n", e.choice.trim());
            }
            if !e.alternatives.is_empty() {
                s += &format!("      alternatives:  {}\n", e.alternatives.join("; "));
            }
            if !e.rationale.trim().is_empty() {
                s += &format!("      rationale:     {}\n", e.rationale.trim());
            }
            if !e.affects.is_empty() {
                s += &format!("      affects:       {}\n", e.affects.join(", "));
            }
        }
        if let Some(n) = limit.filter(|n| *n < self.entries.len()) {
            s += &format!(
                "\n  ({n} of {} shown; `acd decisions <file>` lists all)\n",
                self.entries.len()
            );
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(date: &str, title: &str) -> DecisionEntry {
        DecisionEntry {
            date: date.into(),
            title: title.into(),
            choice: "x".into(),
            ..Default::default()
        }
    }

    #[test]
    fn dates_are_calendar_checked() {
        assert!(valid_date("2026-02-28"));
        assert!(valid_date("2028-02-29"));
        assert!(!valid_date("2026-02-29"));
        assert!(!valid_date("2026-13-01"));
        assert!(!valid_date("2026-1-01"));
        assert!(!valid_date("2026-04-31"));
        assert!(!valid_date("26-04-01"));
        assert!(!valid_date(""));
    }

    #[test]
    fn validation_messages() {
        let ok = [e("2026-01-01", "a")];
        assert!(check(&ok, &["mission"]).is_ok());
        let mut bad = e("2026-01-01", "a");
        bad.choice.clear();
        assert!(check(&[bad.clone()], &[]).unwrap_err().contains("choice"));
        bad.status = DecisionStatus::Open;
        assert!(check(&[bad], &[]).is_ok());
        let mut aff = e("2026-01-01", "a");
        aff.affects = vec!["nonsense".into()];
        assert!(check(&[aff], &["mission"])
            .unwrap_err()
            .contains("nonsense"));
        assert!(check(&[e("2026-01-01", "a"), e("2026-01-01", "a")], &[])
            .unwrap_err()
            .contains("duplicates"));
        assert!(check(&[e("bad", "a")], &[]).unwrap_err().contains("date"));
        assert!(check(&[e("2026-01-01", " ")], &[])
            .unwrap_err()
            .contains("title"));
    }

    #[test]
    fn newest_first_with_stable_ties() {
        let mut x = e("2026-03-01", "mid");
        x.status = DecisionStatus::Superseded;
        let log = report(&[
            e("2026-01-01", "old"),
            x,
            e("2026-03-01", "tie"),
            e("2026-05-01", "new"),
        ])
        .unwrap();
        let t: Vec<&str> = log.entries.iter().map(|r| r.entry.title.as_str()).collect();
        assert_eq!(t, ["new", "tie", "mid", "old"]);
        assert_eq!((log.decided, log.open, log.superseded), (3, 0, 1));
        assert!(report(&[]).is_none());
    }
}
