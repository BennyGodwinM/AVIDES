//! pyNastran: an independent reader for the Nastran deck the MYSTRAN tool writes.
//!
//! pyNastran (<https://github.com/SteveDoyle2/pyNastran>, PyPI `pyNastran`) is a Python
//! interface to Nastran decks. Licence: BSD-3-Clause (the 1.4.1 wheel's METADATA carries the
//! three-clause BSD text, "Copyright (c) 2011-2024 Steven Doyle"). AVIDES never bundles or
//! redistributes it: the user runs `pip install pyNastran`.
//!
//! What this hook does: it builds the same bulk-data deck as [`super::mystran`] (`wing.dat`),
//! runs a bundled script that reads it with pyNastran's BDF reader, cross-references every card,
//! collects the reader's warnings and writes `pynastran_report.json`; the Rust side compares the
//! card counts with what the AVIDES model says it wrote and writes `pynastran_report.csv`. The
//! script also re-writes the deck through pyNastran in fixed field (8 or 16 character fields,
//! `[tools.pynastran] extra_args = ["--rewrite", "16"]`, or `"none"`). pyNastran writes fixed
//! field only, so no free-field output is offered.
//!
//! This checks that an independent parser accepts the deck and sees the model AVIDES intended.
//! It does not solve anything and says nothing about whether MYSTRAN accepts the deck.

use super::aviary::{imports_module, interpreter_candidates};
use crate::error::ToolError;
use crate::result::ToolResult;
use crate::settings::ToolConfig;
use crate::tool::{Deck, DetectSource, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolId};
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub struct Pynastran;

const SCRIPT: &str = include_str!("pynastran_check.py");
const SCRIPT_NAME: &str = "pynastran_check.py";

#[derive(Debug, serde::Deserialize)]
pub struct PynastranOutput {
    pub pynastran_version: String,
    pub sol: Option<serde_json::Value>,
    pub card_counts: std::collections::BTreeMap<String, u64>,
    pub n_nodes: u64,
    pub n_elements: u64,
    pub n_properties: u64,
    pub n_materials: u64,
    pub n_force_cards: u64,
    pub force_sum_z_n: f64,
    pub spc_components: Vec<String>,
    pub y_min_m: Option<f64>,
    pub y_max_m: Option<f64>,
    pub cross_reference_ok: bool,
    pub cross_reference_error: String,
    pub warnings: Vec<String>,
    pub rewrite: Option<Rewrite>,
}

#[derive(Debug, serde::Deserialize)]
pub struct Rewrite {
    pub file: String,
    pub field_width: u32,
    pub reread_card_counts_equal: bool,
    pub bytes: u64,
}

/// One line of the check: what AVIDES wrote against what pyNastran read.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub item: String,
    pub expected: String,
    pub found: String,
    pub ok: bool,
}

fn count_check(item: &str, expected: usize, found: u64) -> Check {
    Check {
        item: item.into(),
        expected: expected.to_string(),
        found: found.to_string(),
        ok: expected as u64 == found,
    }
}

/// Compare the pyNastran read with the deck AVIDES intended to write (see
/// [`super::mystran::Mystran::build_deck`]: one GRID per station, one CBAR and PBAR per
/// element, one MAT1, one SPC1 at the root, one FORCE per station except the root).
pub fn checks(m: &AircraftModel, o: &PynastranOutput) -> Vec<Check> {
    let ne = m.stations().len() - 1;
    let n = |k: &str| o.card_counts.get(k).copied().unwrap_or(0);
    let lift: f64 = m.nodal_lift().iter().skip(1).sum();
    let tol = 1e-6 * lift.abs().max(1.0);
    let half = m.span / 2.0;
    let mut v = vec![
        count_check("GRID", ne + 1, n("GRID")),
        count_check("CBAR", ne, n("CBAR")),
        count_check("PBAR", ne, n("PBAR")),
        count_check("MAT1", 1, n("MAT1")),
        count_check("SPC1", 1, n("SPC1")),
        count_check("FORCE", ne, n("FORCE")),
    ];
    v.push(Check {
        item: "total FORCE in z (N)".into(),
        expected: format!("{lift:.3}"),
        found: format!("{:.3}", o.force_sum_z_n),
        ok: (o.force_sum_z_n - lift).abs() <= tol,
    });
    v.push(Check {
        item: "root and tip y (m)".into(),
        expected: format!("0.000 .. {half:.3}"),
        found: match (o.y_min_m, o.y_max_m) {
            (Some(a), Some(b)) => format!("{a:.3} .. {b:.3}"),
            _ => "none".into(),
        },
        ok: matches!((o.y_min_m, o.y_max_m),
            (Some(a), Some(b)) if a.abs() < 1e-6 && (b - half).abs() < 1e-6 * half.max(1.0)),
    });
    v.push(Check {
        item: "SPC at the root".into(),
        expected: "123456".into(),
        found: o.spc_components.join(" "),
        ok: o.spc_components == ["123456"],
    });
    v.push(Check {
        item: "cross-reference (GRID, PBAR, MAT1 links)".into(),
        expected: "ok".into(),
        found: if o.cross_reference_ok {
            "ok".into()
        } else {
            let flat = o
                .cross_reference_error
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            flat.chars().take(200).collect()
        },
        ok: o.cross_reference_ok,
    });
    v.push(Check {
        item: "reader warnings".into(),
        expected: "0".into(),
        found: o.warnings.len().to_string(),
        ok: o.warnings.is_empty(),
    });
    if let Some(r) = &o.rewrite {
        v.push(Check {
            item: format!("rewrite, {}-character fields, re-read", r.field_width),
            expected: "same card counts".into(),
            found: if r.reread_card_counts_equal {
                "same card counts".into()
            } else {
                "counts differ".into()
            },
            ok: r.reread_card_counts_equal,
        });
    }
    v
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn report_csv(c: &[Check]) -> String {
    let mut s = String::from("item,expected,found,ok\n");
    for r in c {
        let _ = writeln!(
            s,
            "{},{},{},{}",
            csv_field(&r.item),
            csv_field(&r.expected),
            csv_field(&r.found),
            r.ok
        );
    }
    s
}

impl Tool for Pynastran {
    fn id(&self) -> ToolId {
        ToolId::Pynastran
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["python3", "python"]
    }
    /// The "executable" is a Python interpreter that can `import pyNastran`.
    fn locate(&self, cfg: &ToolConfig, search_dirs: &[PathBuf]) -> (DetectSource, Option<PathBuf>) {
        let (src, cands) = interpreter_candidates(cfg, search_dirs, "pyNastran");
        match cands
            .into_iter()
            .find(|p| imports_module(p, "pyNastran.bdf.bdf"))
        {
            Some(p) => (src, Some(p)),
            None => (DetectSource::NotFound, None),
        }
    }
    fn version_args(&self) -> Option<&'static [&'static str]> {
        Some(&[
            "-c",
            "import importlib.metadata as m; print('pyNastran ' + m.version('pyNastran'))",
        ])
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let mut deck = super::mystran::Mystran.build_deck(m, cfg)?;
        deck.files.push((SCRIPT_NAME.into(), SCRIPT.to_string()));
        let mut args = vec![
            SCRIPT_NAME.to_string(),
            format!("{}.dat", super::mystran::JOB),
        ];
        if !cfg.extra_args.is_empty() {
            args.extend(cfg.extra_args.iter().cloned());
        }
        deck.steps = vec![Step {
            label: "pyNastran read".into(),
            program: Program::Main,
            args,
            stdin: None,
        }];
        Ok(deck)
    }

    fn parse_results(
        &self,
        dir: &Path,
        _log: &[String],
        m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        let p = dir.join("pynastran_report.json");
        let text = std::fs::read_to_string(&p)
            .map_err(|e| ToolError::io(format!("reading {}", p.display()), e))?;
        let o: PynastranOutput = serde_json::from_str(&text).map_err(|e| ToolError::Parse {
            tool: ToolId::Pynastran,
            msg: format!("{}: {e}", p.display()),
        })?;
        let cs = checks(m, &o);
        let csv = dir.join("pynastran_report.csv");
        std::fs::write(&csv, report_csv(&cs))
            .map_err(|e| ToolError::io(format!("writing {}", csv.display()), e))?;
        let mut r = ToolResult::new(ToolId::Pynastran);
        for (k, v) in &o.card_counts {
            r.set_named(&format!("cards_{}", k.to_lowercase()), *v as f64);
        }
        r.set_named("checks_total", cs.len() as f64);
        r.set_named("checks_failed", cs.iter().filter(|c| !c.ok).count() as f64);
        r.set_named("reader_warnings", o.warnings.len() as f64);
        r.set_named("force_sum_z_n", o.force_sum_z_n);
        r.artifacts.push(csv);
        r.artifacts.push(p);
        if let Some(rw) = &o.rewrite {
            let f = dir.join(&rw.file);
            if f.exists() {
                r.artifacts.push(f);
            }
        }
        r.notes.push(format!(
            "pyNastran {} (BSD-3-Clause) read the deck AVIDES wrote for MYSTRAN; it reads and re-writes the deck only, nothing is solved",
            o.pynastran_version
        ));
        for w in o.warnings.iter().take(5) {
            r.notes.push(format!("reader warning: {w}"));
        }
        for c in &cs {
            r.notes.push(format!(
                "{} {}: AVIDES wrote {}, pyNastran read {}",
                if c.ok { "ok    " } else { "FAILED" },
                c.item,
                c.expected,
                c.found
            ));
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    fn output(m: &AircraftModel) -> PynastranOutput {
        let ne = m.stations().len() - 1;
        let lift: f64 = m.nodal_lift().iter().skip(1).sum();
        let mut c = std::collections::BTreeMap::new();
        for (k, n) in [
            ("GRID", ne + 1),
            ("CBAR", ne),
            ("PBAR", ne),
            ("MAT1", 1),
            ("SPC1", 1),
            ("FORCE", ne),
        ] {
            c.insert(k.to_string(), n as u64);
        }
        PynastranOutput {
            pynastran_version: "1.4.1".into(),
            sol: None,
            card_counts: c,
            n_nodes: ne as u64 + 1,
            n_elements: ne as u64,
            n_properties: ne as u64,
            n_materials: 1,
            n_force_cards: ne as u64,
            force_sum_z_n: lift,
            spc_components: vec!["123456".into()],
            y_min_m: Some(0.0),
            y_max_m: Some(m.span / 2.0),
            cross_reference_ok: true,
            cross_reference_error: String::new(),
            warnings: vec![],
            rewrite: None,
        }
    }

    #[test]
    fn deck_is_the_mystran_deck_plus_script() {
        let m = sample();
        let d = Pynastran.build_deck(&m, &ToolConfig::default()).unwrap();
        let my = super::super::mystran::Mystran
            .build_deck(&m, &ToolConfig::default())
            .unwrap();
        assert_eq!(d.files[0], my.files[0]);
        assert_eq!(d.files[1].0, SCRIPT_NAME);
        assert_eq!(d.steps.len(), 1);
        assert_eq!(d.steps[0].args, vec![SCRIPT_NAME, "wing.dat"]);
        assert!(!d.first_incomplete());
    }

    #[test]
    fn extra_args_reach_the_script() {
        let m = sample();
        let cfg = ToolConfig {
            extra_args: vec!["--rewrite".into(), "16".into()],
            ..Default::default()
        };
        let d = Pynastran.build_deck(&m, &cfg).unwrap();
        assert_eq!(d.steps[0].args[2..], ["--rewrite", "16"]);
    }

    #[test]
    fn matching_read_passes_and_a_missing_card_fails() {
        let m = sample();
        let mut o = output(&m);
        assert!(checks(&m, &o).iter().all(|c| c.ok));
        o.card_counts.insert("CBAR".into(), 3);
        o.warnings.push("warning: x".into());
        let c = checks(&m, &o);
        assert!(!c.iter().find(|c| c.item == "CBAR").unwrap().ok);
        assert!(!c.iter().find(|c| c.item == "reader warnings").unwrap().ok);
        let csv = report_csv(&c);
        assert!(csv.starts_with("item,expected,found,ok\n"));
        assert!(csv.contains("CBAR,4,3,false"));
    }
}
