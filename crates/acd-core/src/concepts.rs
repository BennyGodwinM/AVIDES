//! Concept generation and down-select: a morphological matrix that spawns candidate
//! configurations, a Pugh decision matrix against a datum, and an AHP weight derivation.
//!
//! Report-only, like [`crate::balance`]: it never changes the sizing and needs no sized design
//! point. Everything is deterministic and pure Rust.
//!
//! Method
//! * Morphological matrix (Ullman, The Mechanical Design Process, morphological method,
//!   pp. 204 to 208): each `[[concepts.function]]` lists named options. A candidate concept picks
//!   one option per function. The candidates are enumerated in a fixed odometer order (the last
//!   function varies fastest), minus any `[[concepts.incompatible]]` pair, and capped at
//!   `max_concepts` (default 500, at most 10 000). Past the cap the first concepts in that order
//!   are kept and a note says so; the datum is always scored.
//! * Pugh matrix (Ullman Sec. 8.5, steps 5 and 6): every concept is compared with a datum on
//!   each criterion as better (+1), same (0) or worse (-1). Each option carries a merit score per
//!   criterion (`scores`, -2 to 2, missing means 0). The rating of a concept on a criterion is
//!   the sum over functions of its option score minus the datum option's score; only its sign
//!   enters the Pugh counts. Reported: the plus count, the minus count, the overall total
//!   (plus minus minus) and the weighted total, the sum of weight times sign (Ullman: "an S
//!   counts as 0, a + as +1 and a - as -1"). The weighted total of the unrounded ratings is
//!   shown as a tie-break. Ranking: weighted total, then that tie-break, then enumeration order.
//!   Ullman stresses these are guidance, not absolute measures of value.
//! * AHP weights (Saaty, The Analytic Hierarchy Process, 1980; Saaty scale 1 to 9 and its
//!   reciprocals): `[[concepts.compare]]` gives, for every pair of criteria, how many times more
//!   important `a` is than `b`. The weights are the principal eigenvector of the reciprocal
//!   matrix (power iteration), normalised to sum to 1. `lambda_max` is the mean of `(A w)_i / w_i`,
//!   the consistency index `CI = (lambda_max - n)/(n - 1)` and the consistency ratio
//!   `CR = CI / RI` with Saaty's random index RI (n = 3 to 10: 0.58, 0.90, 1.12, 1.24, 1.32,
//!   1.41, 1.45, 1.49). `CR` above 0.10 is flagged inconsistent. Saaty is not among the project
//!   books, so the RI table is from the published literature and should be checked against the
//!   original. Without comparisons the criterion `weight` values (default 1) are normalised.
//!
//! Limitations: ratings are the user's judgement (every number in the example is a
//! PLACEHOLDER), the additive option model ignores interactions beyond the incompatible pairs,
//! and a down-select is only as good as its criteria. Concepts are not sized here.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DEFAULT_MAX_CONCEPTS: usize = 500;
const HARD_MAX_CONCEPTS: usize = 10_000;
/// Stop scanning combinations after this many, whatever the exclusions (deterministic bound).
const SCAN_LIMIT: u64 = 2_000_000;
pub const MAX_FUNCTIONS: usize = 12;
pub const MAX_OPTIONS: usize = 12;
pub const MAX_CRITERIA: usize = 10;
/// Saaty random consistency index for n = 1..=10 (Saaty 1980).
const RANDOM_INDEX: [f64; 10] = [0.0, 0.0, 0.58, 0.90, 1.12, 1.24, 1.32, 1.41, 1.45, 1.49];
/// Saaty's acceptable consistency ratio.
pub const CR_LIMIT: f64 = 0.10;
const SIGN_EPS: f64 = 1e-9;

/// One option of a function, with its merit score on each criterion (name to -2..2).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConceptOption {
    pub name: String,
    pub scores: BTreeMap<String, f64>,
}

/// A function the aircraft must perform, with the options that could provide it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Function {
    pub name: String,
    pub option: Vec<ConceptOption>,
}

/// A Pugh criterion. `weight` is used only when there are no AHP comparisons.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub name: String,
    #[serde(default = "one")]
    pub weight: f64,
}

fn one() -> f64 {
    1.0
}

/// AHP pairwise comparison: criterion `a` is `value` times as important as `b` (1/9 to 9).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    pub a: String,
    pub b: String,
    pub value: f64,
}

/// Two options that cannot be combined in one concept.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Incompatible {
    pub function_a: String,
    pub option_a: String,
    pub function_b: String,
    pub option_b: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConceptsInputs {
    /// Cap on enumerated concepts (default 500, at most 10 000).
    pub max_concepts: Option<usize>,
    pub function: Vec<Function>,
    pub criterion: Vec<Criterion>,
    /// AHP comparisons: all `n (n - 1) / 2` pairs, or none.
    pub compare: Vec<Comparison>,
    pub incompatible: Vec<Incompatible>,
    /// Datum option per function name; omitted functions use their first option.
    pub datum: BTreeMap<String, String>,
}

impl ConceptsInputs {
    fn fidx(&self, name: &str) -> Option<usize> {
        self.function.iter().position(|f| f.name == name)
    }
    fn oidx(&self, f: usize, name: &str) -> Option<usize> {
        self.function[f].option.iter().position(|o| o.name == name)
    }
    fn cidx(&self, name: &str) -> Option<usize> {
        self.criterion.iter().position(|c| c.name == name)
    }

    /// Option indices (one per function) of the datum concept.
    fn datum_indices(&self) -> Result<Vec<usize>, String> {
        for k in self.datum.keys() {
            if self.fidx(k).is_none() {
                return Err(format!("[concepts.datum] names an unknown function `{k}`"));
            }
        }
        self.function
            .iter()
            .enumerate()
            .map(|(i, f)| match self.datum.get(&f.name) {
                None => Ok(0),
                Some(o) => self.oidx(i, o).ok_or_else(|| {
                    format!(
                        "[concepts.datum] option `{o}` is not an option of function `{}`",
                        f.name
                    )
                }),
            })
            .collect()
    }

    fn incompatible_indices(&self) -> Result<Vec<[(usize, usize); 2]>, String> {
        let mut v = Vec::new();
        for x in &self.incompatible {
            let find = |fun: &str, opt: &str| -> Result<(usize, usize), String> {
                let f = self
                    .fidx(fun)
                    .ok_or_else(|| format!("[[concepts.incompatible]] unknown function `{fun}`"))?;
                let o = self.oidx(f, opt).ok_or_else(|| {
                    format!("[[concepts.incompatible]] `{opt}` is not an option of `{fun}`")
                })?;
                Ok((f, o))
            };
            let a = find(&x.function_a, &x.option_a)?;
            let b = find(&x.function_b, &x.option_b)?;
            if a.0 == b.0 {
                return Err(format!(
                    "[[concepts.incompatible]] pairs two options of the same function `{}`",
                    x.function_a
                ));
            }
            v.push([a, b]);
        }
        Ok(v)
    }

    /// Validate names, ranges and completeness.
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: String| Err(format!("[concepts] {m}"));
        if let Some(n) = self.max_concepts {
            if n == 0 || n > HARD_MAX_CONCEPTS {
                return bad(format!("max_concepts must be 1 to {HARD_MAX_CONCEPTS}"));
            }
        }
        if self.function.is_empty() || self.function.len() > MAX_FUNCTIONS {
            return bad(format!(
                "needs 1 to {MAX_FUNCTIONS} [[concepts.function]] entries"
            ));
        }
        if self.criterion.is_empty() || self.criterion.len() > MAX_CRITERIA {
            return bad(format!(
                "needs 1 to {MAX_CRITERIA} [[concepts.criterion]] entries"
            ));
        }
        for (i, c) in self.criterion.iter().enumerate() {
            if c.name.trim().is_empty() {
                return bad("a criterion has an empty name".into());
            }
            if self.criterion[..i].iter().any(|d| d.name == c.name) {
                return bad(format!("duplicate criterion `{}`", c.name));
            }
            if !(c.weight.is_finite() && c.weight > 0.0) {
                return bad(format!("criterion `{}` weight must be positive", c.name));
            }
        }
        for (i, f) in self.function.iter().enumerate() {
            if f.name.trim().is_empty() {
                return bad("a function has an empty name".into());
            }
            if self.function[..i].iter().any(|g| g.name == f.name) {
                return bad(format!("duplicate function `{}`", f.name));
            }
            if f.option.is_empty() || f.option.len() > MAX_OPTIONS {
                return bad(format!(
                    "function `{}` needs 1 to {MAX_OPTIONS} options",
                    f.name
                ));
            }
            for (j, o) in f.option.iter().enumerate() {
                if o.name.trim().is_empty() {
                    return bad(format!("function `{}` has an option with no name", f.name));
                }
                if f.option[..j].iter().any(|p| p.name == o.name) {
                    return bad(format!("function `{}` repeats option `{}`", f.name, o.name));
                }
                for (k, v) in &o.scores {
                    if self.cidx(k).is_none() {
                        return bad(format!(
                            "option `{}` scores unknown criterion `{k}`",
                            o.name
                        ));
                    }
                    if !(v.is_finite() && (-2.0..=2.0).contains(v)) {
                        return bad(format!(
                            "option `{}` score for `{k}` must be between -2 and 2",
                            o.name
                        ));
                    }
                }
            }
        }
        self.datum_indices()?;
        let datum = self.datum_indices()?;
        for p in self.incompatible_indices()? {
            if datum[p[0].0] == p[0].1 && datum[p[1].0] == p[1].1 {
                return bad("the datum concept uses an incompatible pair".into());
            }
        }
        if !self.compare.is_empty() {
            let n = self.criterion.len();
            let mut seen = vec![vec![false; n]; n];
            for c in &self.compare {
                let (Some(a), Some(b)) = (self.cidx(&c.a), self.cidx(&c.b)) else {
                    return bad(format!(
                        "comparison `{}` vs `{}` names an unknown criterion",
                        c.a, c.b
                    ));
                };
                if a == b {
                    return bad(format!("criterion `{}` is compared with itself", c.a));
                }
                if !(c.value.is_finite() && c.value >= 1.0 / 9.0 - 1e-12 && c.value <= 9.0 + 1e-12)
                {
                    return bad(format!(
                        "comparison `{}` vs `{}` must be between 1/9 and 9",
                        c.a, c.b
                    ));
                }
                if seen[a][b] || seen[b][a] {
                    return bad(format!("pair `{}` and `{}` is compared twice", c.a, c.b));
                }
                seen[a][b] = true;
            }
            if self.compare.len() != n * (n - 1) / 2 {
                return bad(format!(
                    "AHP needs all {} pairwise comparisons for {n} criteria, found {}",
                    n * (n - 1) / 2,
                    self.compare.len()
                ));
            }
        }
        Ok(())
    }
}

/// AHP result: weights and consistency.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AhpReport {
    pub criteria: Vec<String>,
    /// Principal eigenvector, sums to 1.
    pub weights: Vec<f64>,
    pub lambda_max: f64,
    pub consistency_index: f64,
    pub random_index: f64,
    /// `CI / RI`; 0 for fewer than three criteria.
    pub consistency_ratio: f64,
    pub consistent: bool,
}

/// Derive AHP weights from a reciprocal pairwise matrix `a` (row `i` over column `j`).
///
/// Power iteration from the uniform vector, so the result is deterministic. Saaty 1980.
pub fn ahp(names: &[String], a: &[Vec<f64>]) -> Result<AhpReport, String> {
    let n = a.len();
    if n == 0 || n > MAX_CRITERIA || names.len() != n || a.iter().any(|r| r.len() != n) {
        return Err("AHP needs a square matrix of 1 to 10 criteria".into());
    }
    if a.iter().flatten().any(|v| !(v.is_finite() && *v > 0.0)) {
        return Err("AHP matrix entries must be positive".into());
    }
    let mul = |w: &[f64]| -> Vec<f64> {
        a.iter()
            .map(|r| r.iter().zip(w).map(|(x, y)| x * y).sum())
            .collect()
    };
    let mut w = vec![1.0 / n as f64; n];
    for _ in 0..10_000 {
        let v = mul(&w);
        let s: f64 = v.iter().sum();
        let next: Vec<f64> = v.iter().map(|x| x / s).collect();
        let d = next
            .iter()
            .zip(&w)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max);
        w = next;
        if d < 1e-15 {
            break;
        }
    }
    let aw = mul(&w);
    let lambda = aw.iter().zip(&w).map(|(x, y)| x / y).sum::<f64>() / n as f64;
    let ci = if n > 1 {
        ((lambda - n as f64) / (n as f64 - 1.0)).max(0.0)
    } else {
        0.0
    };
    let ri = RANDOM_INDEX[n - 1];
    let cr = if ri > 0.0 { ci / ri } else { 0.0 };
    Ok(AhpReport {
        criteria: names.to_vec(),
        weights: w,
        lambda_max: lambda,
        consistency_index: ci,
        random_index: ri,
        consistency_ratio: cr,
        consistent: cr <= CR_LIMIT,
    })
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CriterionRow {
    pub name: String,
    /// Weight as given (1 when omitted); ignored when AHP is used.
    pub weight_input: f64,
    /// Normalised weight used in the Pugh totals.
    pub weight: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ConceptRow {
    pub rank: usize,
    /// `C0001` in enumeration order.
    pub id: String,
    /// Option name per function, in function order.
    pub options: Vec<String>,
    /// Summed rating against the datum per criterion, in criterion order.
    pub ratings: Vec<f64>,
    pub plus: usize,
    pub minus: usize,
    pub same: usize,
    /// `plus - minus` (Ullman overall total).
    pub total: i64,
    /// Sum of weight times sign (Ullman weighted total).
    pub weighted_total: f64,
    /// Sum of weight times the unrounded rating (tie-break).
    pub weighted_rating: f64,
    pub is_datum: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ConceptsReport {
    pub functions: Vec<String>,
    pub criteria: Vec<CriterionRow>,
    pub ahp: Option<AhpReport>,
    /// Product of the option counts (saturating).
    pub total_combinations: u64,
    /// Combinations dropped as incompatible among those scanned.
    pub excluded: u64,
    pub truncated: bool,
    pub datum: Vec<String>,
    /// Ranked best first.
    pub concepts: Vec<ConceptRow>,
    pub notes: Vec<String>,
}

fn sign(x: f64) -> i32 {
    if x > SIGN_EPS {
        1
    } else if x < -SIGN_EPS {
        -1
    } else {
        0
    }
}

/// Enumerate the morphological matrix, score against the datum and rank.
pub fn analyse(inp: &ConceptsInputs) -> Result<ConceptsReport, String> {
    inp.check()?;
    let nf = inp.function.len();
    let nc = inp.criterion.len();
    let mut notes = Vec::new();
    // Weights.
    let (ahp_report, weights, input_w): (Option<AhpReport>, Vec<f64>, Vec<f64>) = if inp
        .compare
        .is_empty()
    {
        let s: f64 = inp.criterion.iter().map(|c| c.weight).sum();
        let w: Vec<f64> = inp.criterion.iter().map(|c| c.weight / s).collect();
        (None, w, inp.criterion.iter().map(|c| c.weight).collect())
    } else {
        let mut m = vec![vec![1.0; nc]; nc];
        for c in &inp.compare {
            let (a, b) = (inp.cidx(&c.a).unwrap_or(0), inp.cidx(&c.b).unwrap_or(0));
            m[a][b] = c.value;
            m[b][a] = 1.0 / c.value;
        }
        let names: Vec<String> = inp.criterion.iter().map(|c| c.name.clone()).collect();
        let r = ahp(&names, &m)?;
        if !r.consistent {
            notes.push(format!(
                    "AHP consistency ratio {:.3} is above {CR_LIMIT:.2}: revisit the pairwise comparisons (Saaty).",
                    r.consistency_ratio
                ));
        }
        let w = r.weights.clone();
        (Some(r), w, inp.criterion.iter().map(|c| c.weight).collect())
    };
    let score = |f: usize, o: usize, c: usize| -> f64 {
        inp.function[f].option[o]
            .scores
            .get(&inp.criterion[c].name)
            .copied()
            .unwrap_or(0.0)
    };
    let datum = inp.datum_indices()?;
    let incompat = inp.incompatible_indices()?;
    let sizes: Vec<usize> = inp.function.iter().map(|f| f.option.len()).collect();
    let total: u64 = sizes
        .iter()
        .fold(1u64, |acc, &s| acc.saturating_mul(s as u64));
    let cap = inp.max_concepts.unwrap_or(DEFAULT_MAX_CONCEPTS);

    let make_row = |idx: &[usize], id: String, is_datum: bool| -> ConceptRow {
        let mut ratings = vec![0.0; nc];
        for (c, r) in ratings.iter_mut().enumerate() {
            for f in 0..nf {
                *r += score(f, idx[f], c) - score(f, datum[f], c);
            }
        }
        let (mut plus, mut minus, mut same) = (0, 0, 0);
        let (mut wt, mut wr) = (0.0, 0.0);
        for (c, r) in ratings.iter().enumerate() {
            match sign(*r) {
                1 => plus += 1,
                -1 => minus += 1,
                _ => same += 1,
            }
            wt += weights[c] * f64::from(sign(*r));
            wr += weights[c] * r;
        }
        ConceptRow {
            rank: 0,
            id,
            options: idx
                .iter()
                .enumerate()
                .map(|(f, &o)| inp.function[f].option[o].name.clone())
                .collect(),
            ratings,
            plus,
            minus,
            same,
            total: plus as i64 - minus as i64,
            weighted_total: wt,
            weighted_rating: wr,
            is_datum,
        }
    };

    // Odometer enumeration, last function fastest.
    let mut rows: Vec<ConceptRow> = Vec::new();
    let mut idx = vec![0usize; nf];
    let (mut scanned, mut excluded) = (0u64, 0u64);
    let mut truncated = false;
    let mut datum_seen = false;
    loop {
        let blocked = incompat
            .iter()
            .any(|p| idx[p[0].0] == p[0].1 && idx[p[1].0] == p[1].1);
        scanned += 1;
        if blocked {
            excluded += 1;
        } else {
            if rows.len() == cap {
                truncated = true;
                break;
            }
            let is_datum = idx == datum;
            datum_seen |= is_datum;
            rows.push(make_row(&idx, format!("C{scanned:04}"), is_datum));
        }
        if scanned >= SCAN_LIMIT && scanned < total {
            truncated = true;
            break;
        }
        // Advance.
        let mut k = nf;
        loop {
            if k == 0 {
                k = usize::MAX;
                break;
            }
            k -= 1;
            idx[k] += 1;
            if idx[k] < sizes[k] {
                break;
            }
            idx[k] = 0;
        }
        if k == usize::MAX {
            break;
        }
    }
    if truncated {
        notes.push(format!(
            "Capped: ranked the first {} concepts in enumeration order out of {total} combinations. Raise max_concepts or prune options.",
            rows.len()
        ));
    }
    if !datum_seen {
        let mut r = make_row(&datum, "datum".into(), true);
        r.id = "datum".into();
        rows.push(r);
        notes.push("The datum concept lay outside the capped list and was added.".into());
    }
    if excluded > 0 {
        notes.push(format!(
            "{excluded} incompatible combinations were dropped while scanning."
        ));
    }
    // Rank: weighted total, then weighted rating, then enumeration order (stable sort).
    rows.sort_by(|a, b| {
        b.weighted_total
            .total_cmp(&a.weighted_total)
            .then(b.weighted_rating.total_cmp(&a.weighted_rating))
    });
    for (i, r) in rows.iter_mut().enumerate() {
        r.rank = i + 1;
    }
    Ok(ConceptsReport {
        functions: inp.function.iter().map(|f| f.name.clone()).collect(),
        criteria: inp
            .criterion
            .iter()
            .enumerate()
            .map(|(i, c)| CriterionRow {
                name: c.name.clone(),
                weight_input: input_w[i],
                weight: weights[i],
            })
            .collect(),
        ahp: ahp_report,
        total_combinations: total,
        excluded,
        truncated,
        datum: inp
            .function
            .iter()
            .enumerate()
            .map(|(f, fun)| fun.option[datum[f]].name.clone())
            .collect(),
        concepts: rows,
        notes,
    })
}

impl ConceptsReport {
    /// The highest-ranked concept.
    pub fn best(&self) -> Option<&ConceptRow> {
        self.concepts.first()
    }

    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut v = vec![
            (
                "Morphological matrix".into(),
                format!(
                    "{} functions, {} combinations, {} ranked",
                    self.functions.len(),
                    self.total_combinations,
                    self.concepts.len()
                ),
            ),
            ("Pugh datum".into(), self.datum.join(" / ")),
        ];
        for c in &self.criteria {
            v.push((
                format!("Weight, {}", c.name),
                format!("{:.1} %", 100.0 * c.weight),
            ));
        }
        if let Some(a) = &self.ahp {
            v.push((
                "AHP consistency".into(),
                format!(
                    "lambda_max {:.3}, CI {:.3}, CR {:.3} ({})",
                    a.lambda_max,
                    a.consistency_index,
                    a.consistency_ratio,
                    if a.consistent {
                        "acceptable"
                    } else {
                        "above 0.10"
                    }
                ),
            ));
        } else {
            v.push(("Weights".into(), "criterion weights as given".into()));
        }
        if let Some(b) = self.best() {
            v.push((
                "Top concept".into(),
                format!(
                    "{}: {} (weighted {:+.3})",
                    b.id,
                    b.options.join(" / "),
                    b.weighted_total
                ),
            ));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(name: &str, s: &[(&str, f64)]) -> ConceptOption {
        ConceptOption {
            name: name.into(),
            scores: s.iter().map(|(k, v)| ((*k).to_string(), *v)).collect(),
        }
    }

    fn inputs() -> ConceptsInputs {
        ConceptsInputs {
            function: vec![
                Function {
                    name: "Wing".into(),
                    option: vec![
                        opt("Low", &[]),
                        opt("High", &[("cost", -1.0), ("drag", 1.0)]),
                    ],
                },
                Function {
                    name: "Tail".into(),
                    option: vec![
                        opt("Conventional", &[]),
                        opt("T-tail", &[("cost", -1.0), ("drag", 1.0)]),
                        opt("V-tail", &[("cost", 1.0), ("drag", 1.0)]),
                    ],
                },
            ],
            criterion: vec![
                Criterion {
                    name: "cost".into(),
                    weight: 3.0,
                },
                Criterion {
                    name: "drag".into(),
                    weight: 1.0,
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn enumerates_the_product_in_odometer_order() {
        let r = analyse(&inputs()).unwrap();
        assert_eq!(r.total_combinations, 6);
        assert_eq!(r.concepts.len(), 6);
        let mut ids: Vec<&str> = r.concepts.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["C0001", "C0002", "C0003", "C0004", "C0005", "C0006"]);
        let c3 = r.concepts.iter().find(|c| c.id == "C0003").unwrap();
        assert_eq!(c3.options, ["Low", "V-tail"]);
        let c4 = r.concepts.iter().find(|c| c.id == "C0004").unwrap();
        assert_eq!(c4.options, ["High", "Conventional"]);
    }

    #[test]
    fn pugh_counts_and_ranking_against_the_datum() {
        let r = analyse(&inputs()).unwrap();
        // weights 0.75 / 0.25. High + V-tail: cost 0, drag +2 -> plus 1, same 1, weighted 0.25.
        // Low + V-tail: cost +1, drag +1 -> weighted 1.0 and the best concept.
        let best = r.best().unwrap();
        assert_eq!(best.options, ["Low", "V-tail"]);
        assert_eq!((best.plus, best.minus, best.same), (2, 0, 0));
        assert!((best.weighted_total - 1.0).abs() < 1e-12);
        let hv = r
            .concepts
            .iter()
            .find(|c| c.options == ["High", "V-tail"])
            .unwrap();
        assert_eq!((hv.plus, hv.minus, hv.same), (1, 0, 1));
        assert!((hv.weighted_total - 0.25).abs() < 1e-12);
        assert_eq!(hv.total, 1);
        let d = r.concepts.iter().find(|c| c.is_datum).unwrap();
        assert_eq!(d.options, ["Low", "Conventional"]);
        assert_eq!(d.weighted_total, 0.0);
        assert!(r
            .concepts
            .windows(2)
            .all(|w| w[0].weighted_total >= w[1].weighted_total));
        assert_eq!(
            r.concepts.iter().map(|c| c.rank).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn datum_option_scores_are_subtracted() {
        let mut i = inputs();
        i.datum.insert("Tail".into(), "T-tail".into());
        let r = analyse(&i).unwrap();
        let d = r.concepts.iter().find(|c| c.is_datum).unwrap();
        assert_eq!(d.options, ["Low", "T-tail"]);
        assert!(d.ratings.iter().all(|x| *x == 0.0));
        // V-tail vs T-tail: cost +2, drag 0.
        let v = r
            .concepts
            .iter()
            .find(|c| c.options == ["Low", "V-tail"])
            .unwrap();
        assert_eq!(v.ratings, [2.0, 0.0]);
    }

    #[test]
    fn cap_truncates_and_still_scores_the_datum() {
        let mut i = inputs();
        i.max_concepts = Some(2);
        i.datum.insert("Wing".into(), "High".into());
        i.datum.insert("Tail".into(), "V-tail".into());
        let r = analyse(&i).unwrap();
        assert!(r.truncated);
        assert_eq!(r.concepts.len(), 3);
        assert!(r.concepts.iter().any(|c| c.is_datum && c.id == "datum"));
        assert!(r.notes.iter().any(|n| n.contains("Capped")));
    }

    #[test]
    fn incompatible_pairs_are_dropped() {
        let mut i = inputs();
        i.incompatible.push(Incompatible {
            function_a: "Wing".into(),
            option_a: "High".into(),
            function_b: "Tail".into(),
            option_b: "T-tail".into(),
        });
        let r = analyse(&i).unwrap();
        assert_eq!(r.concepts.len(), 5);
        assert_eq!(r.excluded, 1);
        assert!(!r.concepts.iter().any(|c| c.options == ["High", "T-tail"]));
    }

    #[test]
    fn ahp_consistent_matrix_recovers_weights() {
        // Perfectly consistent: weights 0.6, 0.3, 0.1 -> a_ij = w_i / w_j.
        let w = [0.6, 0.3, 0.1];
        let a: Vec<Vec<f64>> = w
            .iter()
            .map(|x| w.iter().map(|y| x / y).collect())
            .collect();
        let names: Vec<String> = ["a", "b", "c"].iter().map(|s| (*s).to_string()).collect();
        let r = ahp(&names, &a).unwrap();
        for (x, y) in r.weights.iter().zip(w) {
            assert!((x - y).abs() < 1e-9, "{x} vs {y}");
        }
        assert!((r.lambda_max - 3.0).abs() < 1e-9);
        assert!(r.consistency_ratio < 1e-9 && r.consistent);
    }

    #[test]
    fn ahp_saaty_example_is_consistent_enough() {
        // Classic 3x3: [1 3 5; 1/3 1 3; 1/5 1/3 1]. lambda_max about 3.0385, CI 0.0193,
        // CR = 0.0193/0.58 = 0.0332, weights about 0.637, 0.258, 0.105.
        let a = vec![
            vec![1.0, 3.0, 5.0],
            vec![1.0 / 3.0, 1.0, 3.0],
            vec![0.2, 1.0 / 3.0, 1.0],
        ];
        let names: Vec<String> = ["a", "b", "c"].iter().map(|s| (*s).to_string()).collect();
        let r = ahp(&names, &a).unwrap();
        assert!((r.lambda_max - 3.0385).abs() < 1e-3, "{}", r.lambda_max);
        assert!((r.consistency_ratio - 0.0332).abs() < 1e-3);
        assert!((r.weights[0] - 0.637).abs() < 1e-3);
        assert!((r.weights.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn ahp_inconsistent_matrix_is_flagged() {
        // a > b > c > a: a cycle.
        let a = vec![
            vec![1.0, 9.0, 1.0 / 9.0],
            vec![1.0 / 9.0, 1.0, 9.0],
            vec![9.0, 1.0 / 9.0, 1.0],
        ];
        let names: Vec<String> = ["a", "b", "c"].iter().map(|s| (*s).to_string()).collect();
        let r = ahp(&names, &a).unwrap();
        assert!(!r.consistent && r.consistency_ratio > CR_LIMIT);
    }

    #[test]
    fn ahp_weights_drive_the_pugh_totals() {
        let mut i = inputs();
        i.compare.push(Comparison {
            a: "cost".into(),
            b: "drag".into(),
            value: 3.0,
        });
        let r = analyse(&i).unwrap();
        let a = r.ahp.as_ref().unwrap();
        assert!((a.weights[0] - 0.75).abs() < 1e-9);
        assert_eq!(a.consistency_ratio, 0.0);
        assert!((r.criteria[0].weight - 0.75).abs() < 1e-9);
    }

    #[test]
    fn analysis_is_deterministic() {
        let a = analyse(&inputs()).unwrap();
        let b = analyse(&inputs()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn validation_rejects_bad_input() {
        let mut i = inputs();
        i.compare.push(Comparison {
            a: "cost".into(),
            b: "nope".into(),
            value: 2.0,
        });
        assert!(i.check().is_err());
        let mut i = inputs();
        i.function[0].option[1].scores.insert("bogus".into(), 1.0);
        assert!(i.check().is_err());
        let mut i = inputs();
        i.function[0].option[1].scores.insert("cost".into(), 3.0);
        assert!(i.check().is_err());
        let mut i = inputs();
        i.datum.insert("Wing".into(), "Canard".into());
        assert!(i.check().is_err());
        let mut i = inputs();
        i.criterion[0].weight = 0.0;
        assert!(i.check().is_err());
        let mut i = inputs();
        i.max_concepts = Some(0);
        assert!(i.check().is_err());
        assert!(ConceptsInputs::default().check().is_err());
        assert!(toml::from_str::<ConceptsInputs>("bogus = 1").is_err());
    }

    #[test]
    fn incomplete_ahp_is_rejected() {
        let mut i = inputs();
        i.criterion.push(Criterion {
            name: "risk".into(),
            weight: 1.0,
        });
        i.compare.push(Comparison {
            a: "cost".into(),
            b: "drag".into(),
            value: 3.0,
        });
        assert!(i.check().unwrap_err().contains("pairwise"));
    }
}
