//! Common result type; only fields a tool really provides are filled.

use crate::ToolId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MassProperties {
    pub mass_kg: f64,
    pub cg_m: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ToolResult {
    pub tool: ToolId,
    pub workdir: PathBuf,
    pub elapsed_s: f64,
    /// Largest vertical (wing-tip) deflection magnitude (m).
    pub tip_deflection_m: Option<f64>,
    /// Peak von Mises stress (Pa).
    pub max_von_mises_pa: Option<f64>,
    pub flutter_speed_ms: Option<f64>,
    pub divergence_speed_ms: Option<f64>,
    pub cl: Option<f64>,
    pub cd: Option<f64>,
    pub trim_alpha_deg: Option<f64>,
    pub mass_properties: Option<MassProperties>,
    /// Natural frequencies (Hz) if the tool reports them.
    pub frequencies_hz: Vec<f64>,
    /// Tool-specific scalars (including `ScanRule` hits).
    pub extra: BTreeMap<String, f64>,
    /// Output files worth opening (HDF5, F06, FRD, ...).
    pub artifacts: Vec<PathBuf>,
    pub notes: Vec<String>,
    pub log_tail: Vec<String>,
    /// What was executed; filled by [`crate::run_blocking`].
    #[serde(default)]
    pub provenance: Option<crate::Provenance>,
}

impl ToolResult {
    pub fn new(tool: ToolId) -> ToolResult {
        ToolResult {
            tool,
            workdir: PathBuf::new(),
            elapsed_s: 0.0,
            tip_deflection_m: None,
            max_von_mises_pa: None,
            flutter_speed_ms: None,
            divergence_speed_ms: None,
            cl: None,
            cd: None,
            trim_alpha_deg: None,
            mass_properties: None,
            frequencies_hz: vec![],
            extra: BTreeMap::new(),
            artifacts: vec![],
            notes: vec![],
            log_tail: vec![],
            provenance: None,
        }
    }

    /// Store a named value in its typed field when the name is a known key, else in `extra`.
    pub fn set_named(&mut self, name: &str, v: f64) {
        match name {
            "tip_deflection_m" => self.tip_deflection_m = Some(v),
            "max_stress_pa" | "max_von_mises_pa" => self.max_von_mises_pa = Some(v),
            "flutter_speed_ms" => self.flutter_speed_ms = Some(v),
            "divergence_speed_ms" => self.divergence_speed_ms = Some(v),
            "cl" => self.cl = Some(v),
            "cd" => self.cd = Some(v),
            "trim_alpha_deg" => self.trim_alpha_deg = Some(v),
            _ => {
                self.extra.insert(name.to_string(), v);
            }
        }
    }

    /// One-line-per-value human summary.
    pub fn summary_lines(&self) -> Vec<String> {
        let mut v = vec![];
        let mut add = |k: &str, x: Option<f64>, u: &str| {
            if let Some(x) = x {
                v.push(format!("{k:<22} {x:.6} {u}"));
            }
        };
        add("tip deflection", self.tip_deflection_m, "m");
        add(
            "max von Mises",
            self.max_von_mises_pa.map(|p| p / 1e6),
            "MPa",
        );
        add("flutter speed", self.flutter_speed_ms, "m/s");
        add("divergence speed", self.divergence_speed_ms, "m/s");
        add("CL", self.cl, "");
        add("CD", self.cd, "");
        add("trim alpha", self.trim_alpha_deg, "deg");
        for (k, x) in &self.extra {
            v.push(format!("{k:<22} {x:.6}"));
        }
        for (i, f) in self.frequencies_hz.iter().enumerate() {
            v.push(format!("frequency {:<12} {f:.4} Hz", i + 1));
        }
        for n in &self.notes {
            v.push(format!("note: {n}"));
        }
        v
    }
}
