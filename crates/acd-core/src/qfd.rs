//! Requirements derivation with Quality Function Deployment (QFD): customer needs with
//! importance weights, engineering characteristics with a direction of improvement, a
//! relationship matrix and an optional correlation roof, reduced to the absolute and relative
//! importance of each characteristic and a ranked list.
//!
//! Report-only, like [`crate::concepts`]: it never changes the sizing and needs no sized design
//! point. Everything is deterministic and pure Rust.
//!
//! Method (Ullman, The Mechanical Design Process, Ch. 6, "house of quality", Fig. 6.3, steps 3,
//! 5, 6 and 7, pp. 163 to 165)
//! * Relationship matrix: each cell relates one engineering characteristic ("how") to one
//!   customer need ("what") as 0 (none), 1 (weak), 3 (medium) or 9 (strong). Ullman: "The
//!   0-1-3-9 values are used to reflect the dominance of strong relationships."
//! * Absolute importance of characteristic j: `A_j = sum_i w_i r_ij` where `w_i` is the need
//!   importance weight and `r_ij` the cell (Ullman steps 2.1 and 2.2: multiply the importance
//!   weighting by the 0-1-3-9 value, then sum for each specification).
//! * Relative importance: `A_j / sum_k A_k` (Ullman step 2.3: "Normalize these sums across all
//!   specifications", e.g. 134/1475 = 9 percent). The ranking is by absolute importance,
//!   descending, ties in input order. Need weights are also reported normalised to 100 percent.
//! * Roof (optional): the correlation of two characteristics is -2 (strong negative), -1
//!   (negative), +1 (positive) or +2 (strong positive). It is reported, and negative pairs are
//!   listed as trade-off conflicts; it does not change the importances. The four-level scale is
//!   the usual house-of-quality convention and is not a number from the books (PLACEHOLDER).
//! * Matrix checks follow Ullman's guidelines for step 6: every need should have at least one
//!   strong (9) relationship; a need with only weak or medium relationships is "not well
//!   understood"; a characteristic that relates to no need measures nothing.
//! * `maps_to` is a free-text label naming the sizing parameter or constraint the characteristic
//!   will be carried into (for example "wing loading W/S" or the name of a `[[constraints]]`
//!   entry). It is not parsed and not checked.
//!
//! Limitations: the importance weights and every cell are expert judgement, so every number in
//! the example is a PLACEHOLDER. Raymer (Aircraft Design, 6th ed., ch. 3, Requirements) cautions
//! that the House of Quality can become "little more than a consolidation of guesswork" and
//! consume time better spent on layout and trade studies; treat the ranking as a prompt for
//! discussion, not as a result. Importances are linear in the weights; no competitor
//! benchmarking (Ullman steps 4 and 7) is done here.

use serde::{Deserialize, Serialize};

pub const MAX_NEEDS: usize = 40;
pub const MAX_CHARACTERISTICS: usize = 40;
const EPS: f64 = 1e-12;

/// Direction in which a characteristic should move to satisfy the needs.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Larger is better (Ullman's up arrow).
    #[default]
    Maximize,
    /// Smaller is better.
    Minimize,
    /// Hit a target value.
    Target,
}

impl Direction {
    pub fn text(self) -> &'static str {
        match self {
            Direction::Maximize => "maximize",
            Direction::Minimize => "minimize",
            Direction::Target => "target",
        }
    }
}

/// A customer need ("what") with its importance weight (any positive scale, such as 1 to 5).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Need {
    pub name: String,
    pub weight: f64,
}

/// An engineering characteristic ("how") with a direction of improvement.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Characteristic {
    pub name: String,
    pub direction: Direction,
    /// Optional unit text for the measure, for display only.
    pub unit: String,
    /// Optional free-text target, for display only (a number is a PLACEHOLDER until sourced).
    pub target: String,
    /// Optional free-text label of the sizing parameter or constraint it maps to.
    pub maps_to: String,
}

/// One cell of the relationship matrix. Omitted cells are 0.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Relation {
    pub need: String,
    pub characteristic: String,
    /// 0, 1, 3 or 9.
    pub value: u32,
}

/// One cell of the correlation roof: -2, -1, 1 or 2.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Correlation {
    pub a: String,
    pub b: String,
    pub value: i32,
}

/// The `[qfd]` table.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct QfdInputs {
    pub need: Vec<Need>,
    pub characteristic: Vec<Characteristic>,
    pub relation: Vec<Relation>,
    pub correlation: Vec<Correlation>,
}

impl QfdInputs {
    fn nidx(&self, n: &str) -> Option<usize> {
        self.need.iter().position(|x| x.name == n)
    }

    fn cidx(&self, n: &str) -> Option<usize> {
        self.characteristic.iter().position(|x| x.name == n)
    }

    /// Validate names, ranges and duplicates.
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: String| Err(format!("[qfd] {m}"));
        if self.need.is_empty() || self.need.len() > MAX_NEEDS {
            return bad(format!("needs 1 to {MAX_NEEDS} [[qfd.need]] entries"));
        }
        if self.characteristic.is_empty() || self.characteristic.len() > MAX_CHARACTERISTICS {
            return bad(format!(
                "needs 1 to {MAX_CHARACTERISTICS} [[qfd.characteristic]] entries"
            ));
        }
        for (i, n) in self.need.iter().enumerate() {
            if n.name.trim().is_empty() {
                return bad("a need has an empty name".into());
            }
            if self.need[..i].iter().any(|d| d.name == n.name) {
                return bad(format!("duplicate need `{}`", n.name));
            }
            if !(n.weight.is_finite() && n.weight > 0.0) {
                return bad(format!("need `{}` weight must be positive", n.name));
            }
        }
        for (i, c) in self.characteristic.iter().enumerate() {
            if c.name.trim().is_empty() {
                return bad("a characteristic has an empty name".into());
            }
            if self.characteristic[..i].iter().any(|d| d.name == c.name) {
                return bad(format!("duplicate characteristic `{}`", c.name));
            }
        }
        let mut seen: Vec<(usize, usize)> = Vec::new();
        for r in &self.relation {
            let Some(i) = self.nidx(&r.need) else {
                return bad(format!("[[qfd.relation]] unknown need `{}`", r.need));
            };
            let Some(j) = self.cidx(&r.characteristic) else {
                return bad(format!(
                    "[[qfd.relation]] unknown characteristic `{}`",
                    r.characteristic
                ));
            };
            if !matches!(r.value, 0 | 1 | 3 | 9) {
                return bad(format!(
                    "[[qfd.relation]] `{}` x `{}` value must be 0, 1, 3 or 9",
                    r.need, r.characteristic
                ));
            }
            if seen.contains(&(i, j)) {
                return bad(format!(
                    "[[qfd.relation]] `{}` x `{}` is given twice",
                    r.need, r.characteristic
                ));
            }
            seen.push((i, j));
        }
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for c in &self.correlation {
            let a = self.cidx(&c.a).ok_or_else(|| {
                format!("[qfd] [[qfd.correlation]] unknown characteristic `{}`", c.a)
            })?;
            let b = self.cidx(&c.b).ok_or_else(|| {
                format!("[qfd] [[qfd.correlation]] unknown characteristic `{}`", c.b)
            })?;
            if a == b {
                return bad(format!(
                    "[[qfd.correlation]] correlates `{}` with itself",
                    c.a
                ));
            }
            if !matches!(c.value, -2 | -1 | 1 | 2) {
                return bad(format!(
                    "[[qfd.correlation]] `{}` x `{}` value must be -2, -1, 1 or 2",
                    c.a, c.b
                ));
            }
            let key = (a.min(b), a.max(b));
            if pairs.contains(&key) {
                return bad(format!(
                    "[[qfd.correlation]] `{}` x `{}` is given twice",
                    c.a, c.b
                ));
            }
            pairs.push(key);
        }
        Ok(())
    }
}

/// A need with its normalised importance.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NeedRow {
    pub name: String,
    pub weight: f64,
    /// Weight over the sum of weights.
    pub relative: f64,
    /// Strongest relationship (0, 1, 3 or 9) to any characteristic.
    pub max_relation: u32,
}

/// A characteristic with its importance and rank.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CharacteristicRow {
    pub name: String,
    pub direction: Direction,
    pub unit: String,
    pub target: String,
    pub maps_to: String,
    /// `sum_i w_i r_ij`.
    pub absolute: f64,
    /// Absolute importance over the sum across characteristics (0 when that sum is 0).
    pub relative: f64,
    /// 1 is most important.
    pub rank: usize,
    /// Number of non-zero cells in its column.
    pub n_relations: usize,
}

/// A correlation roof entry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CorrelationRow {
    pub a: String,
    pub b: String,
    pub value: i32,
    /// "strong positive", "positive", "negative" or "strong negative".
    pub label: String,
    /// True when the correlation is negative: improving one tends to hurt the other.
    pub conflict: bool,
}

/// The derived importances.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct QfdReport {
    pub needs: Vec<NeedRow>,
    /// In input order. `ranked` indexes into this.
    pub characteristics: Vec<CharacteristicRow>,
    /// Indices into `characteristics`, most important first.
    pub ranked: Vec<usize>,
    /// Relationship matrix, `matrix[need][characteristic]`.
    pub matrix: Vec<Vec<u32>>,
    pub correlations: Vec<CorrelationRow>,
    /// Sum of the absolute importances.
    pub total_absolute: f64,
    pub notes: Vec<String>,
}

fn corr_label(v: i32) -> &'static str {
    match v {
        2 => "strong positive",
        1 => "positive",
        -1 => "negative",
        _ => "strong negative",
    }
}

/// Derive the importances. Validates the inputs first.
pub fn analyse(inp: &QfdInputs) -> Result<QfdReport, String> {
    inp.check()?;
    let nn = inp.need.len();
    let nc = inp.characteristic.len();
    let mut m = vec![vec![0u32; nc]; nn];
    for r in &inp.relation {
        // `check` has already resolved the names.
        if let (Some(i), Some(j)) = (inp.nidx(&r.need), inp.cidx(&r.characteristic)) {
            m[i][j] = r.value;
        }
    }
    let wsum: f64 = inp.need.iter().map(|n| n.weight).sum();
    let abs: Vec<f64> = (0..nc)
        .map(|j| {
            (0..nn)
                .map(|i| inp.need[i].weight * f64::from(m[i][j]))
                .sum()
        })
        .collect();
    let total: f64 = abs.iter().sum();
    let mut ranked: Vec<usize> = (0..nc).collect();
    // Stable sort: ties keep input order, so the ranking is deterministic.
    ranked.sort_by(|&a, &b| abs[b].total_cmp(&abs[a]));
    let mut rank = vec![0usize; nc];
    for (k, &j) in ranked.iter().enumerate() {
        rank[j] = k + 1;
    }
    let mut notes = Vec::new();
    let needs: Vec<NeedRow> = (0..nn)
        .map(|i| {
            let mx = m[i].iter().copied().max().unwrap_or(0);
            let name = &inp.need[i].name;
            if mx == 0 {
                notes.push(format!(
                    "Need `{name}` has no relationship to any characteristic: it is not measured."
                ));
            } else if mx < 9 {
                notes.push(format!(
                    "Need `{name}` has no strong (9) relationship: it may be poorly understood or its characteristics poorly chosen (Ullman step 6)."
                ));
            }
            NeedRow {
                name: name.clone(),
                weight: inp.need[i].weight,
                relative: inp.need[i].weight / wsum,
                max_relation: mx,
            }
        })
        .collect();
    let characteristics: Vec<CharacteristicRow> = (0..nc)
        .map(|j| {
            let c = &inp.characteristic[j];
            let n_rel = (0..nn).filter(|&i| m[i][j] > 0).count();
            if n_rel == 0 {
                notes.push(format!(
                    "Characteristic `{}` relates to no need: it measures nothing.",
                    c.name
                ));
            }
            CharacteristicRow {
                name: c.name.clone(),
                direction: c.direction,
                unit: c.unit.clone(),
                target: c.target.clone(),
                maps_to: c.maps_to.clone(),
                absolute: abs[j],
                relative: if total > EPS { abs[j] / total } else { 0.0 },
                rank: rank[j],
                n_relations: n_rel,
            }
        })
        .collect();
    let correlations = inp
        .correlation
        .iter()
        .map(|c| CorrelationRow {
            a: c.a.clone(),
            b: c.b.clone(),
            value: c.value,
            label: corr_label(c.value).to_string(),
            conflict: c.value < 0,
        })
        .collect();
    Ok(QfdReport {
        needs,
        characteristics,
        ranked,
        matrix: m,
        correlations,
        total_absolute: total,
        notes,
    })
}

impl QfdReport {
    /// The most important characteristic.
    pub fn top(&self) -> Option<&CharacteristicRow> {
        self.ranked.first().map(|&j| &self.characteristics[j])
    }

    /// Characteristics in rank order.
    pub fn ranked_rows(&self) -> impl Iterator<Item = &CharacteristicRow> {
        self.ranked.iter().map(|&j| &self.characteristics[j])
    }

    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut v = vec![(
            "House of quality".into(),
            format!(
                "{} needs, {} characteristics, {} roof entries",
                self.needs.len(),
                self.characteristics.len(),
                self.correlations.len()
            ),
        )];
        for c in self.ranked_rows().take(10) {
            let map = if c.maps_to.is_empty() {
                String::new()
            } else {
                format!(" -> {}", c.maps_to)
            };
            v.push((
                format!("#{} {}", c.rank, c.name),
                format!(
                    "{:.1} ({:.1} %), {}{}",
                    c.absolute,
                    100.0 * c.relative,
                    c.direction.text(),
                    map
                ),
            ));
        }
        let conflicts = self.correlations.iter().filter(|c| c.conflict).count();
        if conflicts > 0 {
            v.push((
                "Trade-off conflicts".into(),
                format!("{conflicts} negative roof entries"),
            ));
        }
        v
    }

    /// Ranked characteristics as CSV.
    pub fn csv(&self) -> String {
        let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        let mut s = String::from(
            "rank,characteristic,direction,unit,target,maps_to,absolute_importance,relative_importance,n_relations",
        );
        for n in &self.needs {
            s += &format!(",{}", q(&format!("rel {}", n.name)));
        }
        s += "\n";
        for &j in &self.ranked {
            let c = &self.characteristics[j];
            s += &format!(
                "{},{},{},{},{},{},{:.6},{:.6},{}",
                c.rank,
                q(&c.name),
                c.direction.text(),
                q(&c.unit),
                q(&c.target),
                q(&c.maps_to),
                c.absolute,
                c.relative,
                c.n_relations
            );
            for row in &self.matrix {
                s += &format!(",{}", row[j]);
            }
            s += "\n";
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn need(n: &str, w: f64) -> Need {
        Need {
            name: n.into(),
            weight: w,
        }
    }

    fn ch(n: &str, d: Direction) -> Characteristic {
        Characteristic {
            name: n.into(),
            direction: d,
            ..Default::default()
        }
    }

    fn rel(n: &str, c: &str, v: u32) -> Relation {
        Relation {
            need: n.into(),
            characteristic: c.into(),
            value: v,
        }
    }

    fn sample() -> QfdInputs {
        QfdInputs {
            need: vec![need("range", 5.0), need("cheap", 3.0), need("quiet", 1.0)],
            characteristic: vec![
                ch("L/D", Direction::Maximize),
                ch("empty mass", Direction::Minimize),
                ch("tip speed", Direction::Minimize),
            ],
            relation: vec![
                rel("range", "L/D", 9),
                rel("range", "empty mass", 3),
                rel("cheap", "empty mass", 9),
                rel("cheap", "L/D", 1),
                rel("quiet", "tip speed", 9),
                rel("quiet", "L/D", 0),
            ],
            correlation: vec![Correlation {
                a: "L/D".into(),
                b: "empty mass".into(),
                value: -1,
            }],
        }
    }

    #[test]
    fn absolute_and_relative_importance() {
        let r = analyse(&sample()).unwrap();
        // L/D: 5*9 + 3*1 = 48; empty mass: 5*3 + 3*9 = 42; tip speed: 1*9 = 9.
        assert_eq!(r.characteristics[0].absolute, 48.0);
        assert_eq!(r.characteristics[1].absolute, 42.0);
        assert_eq!(r.characteristics[2].absolute, 9.0);
        assert_eq!(r.total_absolute, 99.0);
        assert!((r.characteristics[0].relative - 48.0 / 99.0).abs() < 1e-12);
        let s: f64 = r.characteristics.iter().map(|c| c.relative).sum();
        assert!((s - 1.0).abs() < 1e-12);
        assert_eq!(r.ranked, vec![0, 1, 2]);
        assert_eq!(r.top().unwrap().name, "L/D");
        let w: f64 = r.needs.iter().map(|n| n.relative).sum();
        assert!((w - 1.0).abs() < 1e-12);
    }

    #[test]
    fn matches_ullman_worked_normalisation() {
        // Ullman Sec. 6.8.1: a column sum of 134 out of 1475 total is 9 percent.
        assert_eq!((100.0 * 134.0 / 1475.0f64).round(), 9.0);
    }

    #[test]
    fn ranking_is_stable_for_ties() {
        let mut q = sample();
        q.relation = vec![rel("range", "L/D", 3), rel("range", "empty mass", 3)];
        let r = analyse(&q).unwrap();
        assert_eq!(r.ranked, vec![0, 1, 2]);
        assert_eq!(r.characteristics[2].rank, 3);
        // Reversing the input order reverses the tie order.
        q.characteristic.reverse();
        let r = analyse(&q).unwrap();
        assert_eq!(r.top().unwrap().name, "empty mass");
    }

    #[test]
    fn weights_scale_invariant_relative() {
        let a = analyse(&sample()).unwrap();
        let mut q = sample();
        for n in &mut q.need {
            n.weight *= 7.0;
        }
        let b = analyse(&q).unwrap();
        for (x, y) in a.characteristics.iter().zip(&b.characteristics) {
            assert!((x.relative - y.relative).abs() < 1e-12);
            assert!((7.0 * x.absolute - y.absolute).abs() < 1e-9);
        }
    }

    #[test]
    fn roof_conflicts_and_notes() {
        let r = analyse(&sample()).unwrap();
        assert_eq!(r.correlations.len(), 1);
        assert!(r.correlations[0].conflict);
        assert_eq!(r.correlations[0].label, "negative");
        // "cheap" and "quiet" have a strong cell; every need here does, so no note.
        assert!(r.notes.is_empty());
        let mut q = sample();
        q.relation = vec![rel("range", "L/D", 3)];
        let r = analyse(&q).unwrap();
        assert!(r.notes.iter().any(|n| n.contains("no strong")));
        assert!(r.notes.iter().any(|n| n.contains("no relationship")));
        assert!(r.notes.iter().any(|n| n.contains("measures nothing")));
    }

    #[test]
    fn all_zero_matrix_gives_zero_relative() {
        let mut q = sample();
        q.relation.clear();
        let r = analyse(&q).unwrap();
        assert_eq!(r.total_absolute, 0.0);
        assert!(r.characteristics.iter().all(|c| c.relative == 0.0));
    }

    #[test]
    fn rejects_bad_inputs() {
        let mut q = sample();
        q.relation[0].value = 5;
        assert!(analyse(&q).unwrap_err().contains("0, 1, 3 or 9"));
        let mut q = sample();
        q.relation[0].need = "nope".into();
        assert!(analyse(&q).unwrap_err().contains("unknown need"));
        let mut q = sample();
        q.need[0].weight = 0.0;
        assert!(analyse(&q).unwrap_err().contains("positive"));
        let mut q = sample();
        q.need[1].name = "range".into();
        assert!(analyse(&q).unwrap_err().contains("duplicate need"));
        let mut q = sample();
        q.relation.push(rel("range", "L/D", 1));
        assert!(analyse(&q).unwrap_err().contains("twice"));
        let mut q = sample();
        q.correlation[0].value = 0;
        assert!(analyse(&q).unwrap_err().contains("-2, -1, 1 or 2"));
        let mut q = sample();
        q.correlation[0].b = "L/D".into();
        assert!(analyse(&q).unwrap_err().contains("itself"));
        assert!(analyse(&QfdInputs::default()).is_err());
    }

    #[test]
    fn deterministic_and_csv() {
        let a = analyse(&sample()).unwrap();
        let b = analyse(&sample()).unwrap();
        assert_eq!(a, b);
        let csv = a.csv();
        assert!(csv.starts_with("rank,characteristic,direction,"));
        assert_eq!(csv.lines().count(), 4);
        assert!(csv
            .lines()
            .nth(1)
            .unwrap()
            .starts_with("1,\"L/D\",maximize"));
    }

    #[test]
    fn parses_from_toml() {
        let t = r#"
[[need]]
name = "range"
weight = 5
[[characteristic]]
name = "L/D"
direction = "maximize"
maps_to = "cruise L/D"
[[relation]]
need = "range"
characteristic = "L/D"
value = 9
"#;
        let q: QfdInputs = toml::from_str(t).unwrap();
        let r = analyse(&q).unwrap();
        assert_eq!(r.characteristics[0].absolute, 45.0);
        assert_eq!(r.characteristics[0].maps_to, "cruise L/D");
        assert!(toml::from_str::<QfdInputs>("bogus = 1").is_err());
    }
}
