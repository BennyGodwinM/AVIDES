//! Bundled engine catalog and rubber-engine scaling of a catalog engine to the sized rating.
//!
//! The catalog is data (`data/engines/catalog.toml`, embedded at compile time): widely published
//! sea-level static rating, mass, envelope and SFC for real engines, each with a `source` and the
//! list of fields that are only approximate. A project selects one with `[propulsion] engine =
//! "<id>"`; `acd engines` lists them. The selection is report-only: it never changes the sizing,
//! it shows which real engine the sized rating corresponds to and what scaling it needs.
//!
//! Scaling laws (checked against the books in the project library):
//! * Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., Sec. 10.3 "Engine Dimensions": the
//!   scale factor is `SF = T_required / T_actual` and, for a jet engine, `L = L_actual SF^0.4`
//!   (10.1), `D = D_actual SF^0.5` (10.2), `W = W_actual SF^1.1` (10.3). Raymer suggests a 10 to
//!   20 percent technology reduction of fuel consumption and weight for a newer engine; that is not
//!   applied here, the catalog engine is scaled as it is.
//! * Nicolai and Carichner, *Fundamentals of Aircraft and Airship Design* Vol. 1, Sec. 18.2: weight
//!   `W = (mdot/mdot_ref)^n W_ref` (18.1), n = 0.8 to 1.3 (usually about 1.0); with a constant
//!   nozzle velocity thrust is proportional to SLS airflow (18.2), so `mdot/mdot_ref = SF`;
//!   `d = SF^(1/2) d_ref` (18.3), `l = SF^(n - 1/2) l_ref` (18.4). Used here for the weight range
//!   (n = 0.8 and 1.3) shown next to the Raymer value, and with n = 1 for shaft engines (power is
//!   proportional to airflow, so mass is linear in power).
//! * Mattingly, Heiser and Pratt, *Aircraft Engine Design* 2nd ed., Sec. 5.2 (AEDsys): the thrust
//!   scale factor (TSF) scales the reference engine's thrust and mass flow together, so specific
//!   quantities (thrust per unit flow, hence TSFC) do not change with size. The text defines TSF as
//!   F_SL / T_SL,req but its printout (TSF 0.9372 reduces 200 lbm/s to 187.45 lbm/s) shows the
//!   usual multiplier `T_req / F_SL`, which is `SF` above.
//!
//! SFC therefore does not change with the scale factor in any of the three texts. Limits: this is a
//! statistical first look; a scale factor far from 1 (outside about 0.7 to 1.4) extrapolates
//! beyond what an existing engine can be stretched to, and the report says so.

use crate::project::Project;
use crate::propulsion::Propulsion;
use crate::solve::DesignPoint;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Raw catalog file.
const CATALOG_TOML: &str = include_str!("../../../data/engines/catalog.toml");

/// Exponents of the jet-engine scaling (Raymer Eqs. 10.1 to 10.3).
const RAYMER_LENGTH: f64 = 0.4;
const RAYMER_DIAMETER: f64 = 0.5;
const RAYMER_WEIGHT: f64 = 1.1;
/// Range of the Nicolai weight exponent n (Eq. 18.1).
const NICOLAI_N_LOW: f64 = 0.8;
const NICOLAI_N_HIGH: f64 = 1.3;
/// Scale factors outside this range are flagged as an extrapolation.
const SF_COMFORT: (f64, f64) = (0.7, 1.4);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    HighBypassTurbofan,
    LowBypassTurbofan,
    Turbojet,
    Turboprop,
    Piston,
}

impl EngineKind {
    pub fn label(self) -> &'static str {
        match self {
            EngineKind::HighBypassTurbofan => "high-bypass turbofan",
            EngineKind::LowBypassTurbofan => "low-bypass turbofan",
            EngineKind::Turbojet => "turbojet",
            EngineKind::Turboprop => "turboprop",
            EngineKind::Piston => "piston",
        }
    }
    pub fn is_shaft(self) -> bool {
        matches!(self, EngineKind::Turboprop | EngineKind::Piston)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Engine {
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub kind: EngineKind,
    /// Jets: maximum rated SLS thrust (kN), afterburning where fitted.
    #[serde(default)]
    pub thrust_kn: Option<f64>,
    /// Jets with afterburner: military (dry) SLS thrust (kN).
    #[serde(default)]
    pub thrust_dry_kn: Option<f64>,
    /// Shaft engines: SLS power (kW).
    #[serde(default)]
    pub power_kw: Option<f64>,
    /// Jets: SLS thrust specific fuel consumption at `thrust_kn`, mg/(N s).
    #[serde(default)]
    pub sfc_mg_per_ns: Option<f64>,
    #[serde(default)]
    pub sfc_dry_mg_per_ns: Option<f64>,
    /// Shaft engines: SLS fuel consumption per shaft power, kg/(kW h).
    #[serde(default)]
    pub psfc_kg_per_kwh: Option<f64>,
    pub mass_kg: f64,
    #[serde(default)]
    pub length_m: Option<f64>,
    #[serde(default)]
    pub diameter_m: Option<f64>,
    #[serde(default)]
    pub bypass_ratio: Option<f64>,
    pub source: String,
    /// Names of the fields that are rounded, class-typical or uncertain.
    #[serde(default)]
    pub approximate: Vec<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Deserialize)]
struct File {
    engine: Vec<Engine>,
}

/// The bundled catalog (parsed once; a malformed catalog is a build-time bug caught by tests).
pub fn catalog() -> &'static [Engine] {
    static CAT: OnceLock<Vec<Engine>> = OnceLock::new();
    CAT.get_or_init(|| {
        toml::from_str::<File>(CATALOG_TOML)
            .expect("data/engines/catalog.toml must parse")
            .engine
    })
}

pub fn find(id: &str) -> Option<&'static Engine> {
    catalog().iter().find(|e| e.id.eq_ignore_ascii_case(id))
}

impl Engine {
    /// Rated SLS value (kN or kW), SFC and rating label for the given propulsion model.
    /// SFC is mg/(N s) for jets and kg/(kW h) for shaft engines.
    fn rating(&self, p: &Propulsion) -> (f64, f64, &'static str) {
        if self.kind.is_shaft() {
            return (
                self.power_kw.unwrap_or(f64::NAN),
                self.psfc_kg_per_kwh.unwrap_or(f64::NAN),
                "shaft power",
            );
        }
        let max = (
            self.thrust_kn.unwrap_or(f64::NAN),
            self.sfc_mg_per_ns.unwrap_or(f64::NAN),
        );
        let dry = (
            self.thrust_dry_kn.unwrap_or(max.0),
            self.sfc_dry_mg_per_ns.unwrap_or(max.1),
        );
        let wants_dry = matches!(
            p,
            Propulsion::LowBypassDry { .. } | Propulsion::Turbojet { military: true, .. }
        );
        if self.thrust_dry_kn.is_some() && wants_dry {
            (dry.0, dry.1, "military (dry) thrust")
        } else if self.thrust_dry_kn.is_some() {
            (max.0, max.1, "maximum (afterburning) thrust")
        } else {
            (max.0, max.1, "rated thrust")
        }
    }

    /// Does this engine suit the propulsion model of the project?
    fn matches(&self, p: &Propulsion) -> bool {
        matches!(
            (self.kind, p),
            (
                EngineKind::HighBypassTurbofan,
                Propulsion::HighBypass { .. }
            ) | (
                EngineKind::LowBypassTurbofan,
                Propulsion::LowBypassDry { .. } | Propulsion::LowBypassMax { .. }
            ) | (EngineKind::Turbojet, Propulsion::Turbojet { .. })
                | (
                    EngineKind::Turboprop | EngineKind::Piston,
                    Propulsion::Propeller { .. }
                )
        )
    }
}

fn kind_name(p: &Propulsion) -> &'static str {
    match p {
        Propulsion::HighBypass { .. } => "high_bypass",
        Propulsion::LowBypassDry { .. } => "low_bypass_dry",
        Propulsion::LowBypassMax { .. } => "low_bypass_max",
        Propulsion::Turbojet { .. } => "turbojet",
        Propulsion::Propeller { .. } => "propeller",
    }
}

impl Propulsion {
    /// Mutable access to the selected catalog engine id (used by the editor picker).
    pub fn engine_mut(&mut self) -> &mut Option<String> {
        match self {
            Propulsion::HighBypass { engine, .. }
            | Propulsion::LowBypassDry { engine, .. }
            | Propulsion::LowBypassMax { engine, .. }
            | Propulsion::Turbojet { engine, .. }
            | Propulsion::Propeller { engine, .. } => engine,
        }
    }

    /// Selected catalog engine id, if any.
    pub fn engine_id(&self) -> Option<&str> {
        match self {
            Propulsion::HighBypass { engine, .. }
            | Propulsion::LowBypassDry { engine, .. }
            | Propulsion::LowBypassMax { engine, .. }
            | Propulsion::Turbojet { engine, .. }
            | Propulsion::Propeller { engine, .. } => engine.as_deref(),
        }
    }
}

/// Catalog engines that suit the propulsion model.
pub fn compatible(p: &Propulsion) -> Vec<&'static Engine> {
    catalog().iter().filter(|e| e.matches(p)).collect()
}

/// Validate `[propulsion] engine`: the id must exist and suit the propulsion kind.
pub fn check_selection(p: &Propulsion) -> Result<(), String> {
    let Some(id) = p.engine_id() else {
        return Ok(());
    };
    let e = find(id).ok_or_else(|| {
        format!("propulsion.engine `{id}` is not in the engine catalog (see `acd engines`)")
    })?;
    if !e.matches(p) {
        return Err(format!(
            "propulsion.engine `{}` is a {}, which does not fit propulsion.kind = \"{}\" (see `acd engines`)",
            e.id,
            e.kind.label(),
            kind_name(p)
        ));
    }
    Ok(())
}

/// A catalog engine scaled to the sized rating.
#[derive(Clone, Debug, Serialize)]
pub struct EngineReport {
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub kind: EngineKind,
    pub source: String,
    pub approximate: Vec<String>,
    /// Engines on the aircraft (`[installation] engines`, default 1).
    pub engines: f64,
    /// Which catalog rating was scaled.
    pub rating_basis: String,
    /// "kN" or "kW".
    pub rating_unit: String,
    pub reference_rating: f64,
    /// Required SLS rating per engine (same unit).
    pub required_rating: f64,
    /// `SF = required / reference` (Raymer Sec. 10.3; Mattingly TSF; Nicolai mdot ratio).
    pub scale_factor: f64,
    pub mass_kg: f64,
    /// Nicolai Eq. 18.1 mass with n = 1.3 and n = 0.8 (jets) for comparison.
    pub mass_kg_nicolai: Option<(f64, f64)>,
    pub length_m: Option<f64>,
    pub diameter_m: Option<f64>,
    /// SFC of the scaled engine (unchanged by size). mg/(N s) or kg/(kW h).
    pub sfc: f64,
    pub sfc_unit: String,
    pub reference_mass_kg: f64,
    pub notes: Vec<String>,
}

/// Scale `e` to `required` (kN or kW per engine) for propulsion model `p`.
pub fn scale(e: &Engine, p: &Propulsion, required: f64, engines: f64) -> EngineReport {
    let (rated, sfc, basis) = e.rating(p);
    let sf = required / rated;
    let shaft = e.kind.is_shaft();
    // Jets: Raymer Eqs. (10.1) to (10.3). Shaft engines: Nicolai Eqs. (18.1) to (18.4) with n = 1.
    let (we, le, de) = if shaft {
        (1.0, 0.5, 0.5)
    } else {
        (RAYMER_WEIGHT, RAYMER_LENGTH, RAYMER_DIAMETER)
    };
    let mut notes = Vec::new();
    if !(SF_COMFORT.0..=SF_COMFORT.1).contains(&sf) {
        notes.push(format!(
            "Scale factor {sf:.2} is outside {:.1} to {:.1}: the sized rating is far from this engine, so the scaled mass and envelope are an extrapolation. Pick a closer engine, or change the number of engines.",
            SF_COMFORT.0, SF_COMFORT.1
        ));
    }
    if !e.approximate.is_empty() {
        notes.push(format!(
            "Catalog values for {} are approximate: {}.",
            e.name,
            e.approximate.join(", ")
        ));
    }
    if let Some(n) = &e.notes {
        notes.push(n.clone());
    }
    EngineReport {
        id: e.id.clone(),
        name: e.name.clone(),
        manufacturer: e.manufacturer.clone(),
        kind: e.kind,
        source: e.source.clone(),
        approximate: e.approximate.clone(),
        engines,
        rating_basis: basis.to_string(),
        rating_unit: if shaft { "kW" } else { "kN" }.to_string(),
        reference_rating: rated,
        required_rating: required,
        scale_factor: sf,
        mass_kg: e.mass_kg * sf.powf(we),
        mass_kg_nicolai: (!shaft).then(|| {
            (
                e.mass_kg * sf.powf(NICOLAI_N_HIGH),
                e.mass_kg * sf.powf(NICOLAI_N_LOW),
            )
        }),
        length_m: e.length_m.map(|l| l * sf.powf(le)),
        diameter_m: e.diameter_m.map(|d| d * sf.powf(de)),
        sfc,
        sfc_unit: if shaft { "kg/(kW h)" } else { "mg/(N s)" }.to_string(),
        reference_mass_kg: e.mass_kg,
        notes,
    }
}

/// Report for the engine selected in `[propulsion] engine`, scaled to the sized rating.
/// `None` when no engine is selected or the project has no feasible design point.
pub fn report(p: &Project, design: Option<&DesignPoint>) -> Option<Result<EngineReport, String>> {
    let id = p.propulsion.engine_id()?;
    let res = (|| {
        check_selection(&p.propulsion)?;
        let e = find(id).ok_or("engine not found")?;
        let d = design.ok_or("engine selection skipped: no feasible design point to scale to")?;
        let n = p.installation.as_ref().map_or(1.0, |i| i.engines);
        // Sized `installed` is the total SLS thrust (N) or shaft power (W).
        let each = d.installed / n / 1000.0;
        Ok(scale(e, &p.propulsion, each, n))
    })();
    Some(res)
}

impl EngineReport {
    /// Multi-line text for the CLI.
    pub fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut s = String::new();
        let _ = writeln!(
            s,
            "Engine: {} ({}), scale factor {:.3}",
            self.name, self.manufacturer, self.scale_factor
        );
        let _ = writeln!(
            s,
            "  {} x {:.1} {} required per engine; catalog {:.1} {} ({})",
            self.engines,
            self.required_rating,
            self.rating_unit,
            self.reference_rating,
            self.rating_unit,
            self.rating_basis
        );
        let _ = write!(
            s,
            "  scaled mass {:.0} kg (catalog {:.0} kg)",
            self.mass_kg, self.reference_mass_kg
        );
        if let Some((hi, lo)) = self.mass_kg_nicolai {
            let _ = write!(s, ", Nicolai n 0.8 to 1.3: {lo:.0} to {hi:.0} kg");
        }
        let _ = writeln!(s);
        if let (Some(l), Some(d)) = (self.length_m, self.diameter_m) {
            let _ = writeln!(s, "  scaled length {l:.2} m, diameter {d:.2} m");
        }
        let _ = writeln!(
            s,
            "  SFC {:.2} {} (unchanged by scaling)",
            self.sfc, self.sfc_unit
        );
        let _ = writeln!(s, "  source: {}", self.source);
        for n in &self.notes {
            let _ = writeln!(s, "  note: {n}");
        }
        s
    }
}

/// Table for `acd engines`.
pub fn list_text() -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{:<14} {:<30} {:<21} {:>9} {:>9} {:>8} {:>12}",
        "id", "name", "kind", "rating", "dry", "mass kg", "SFC"
    );
    for e in catalog() {
        let (rating, dry, sfc) = if e.kind.is_shaft() {
            (
                format!("{:.0} kW", e.power_kw.unwrap_or(0.0)),
                "-".to_string(),
                format!("{:.3} kg/kWh", e.psfc_kg_per_kwh.unwrap_or(0.0)),
            )
        } else {
            (
                format!("{:.1} kN", e.thrust_kn.unwrap_or(0.0)),
                e.thrust_dry_kn
                    .map_or("-".to_string(), |t| format!("{t:.1} kN")),
                format!("{:.1} mg/Ns", e.sfc_mg_per_ns.unwrap_or(0.0)),
            )
        };
        let _ = writeln!(
            s,
            "{:<14} {:<30} {:<21} {:>9} {:>9} {:>8.0} {:>12}",
            e.id,
            e.name,
            e.kind.label(),
            rating,
            dry,
            e.mass_kg,
            sfc
        );
    }
    let _ = writeln!(
        s,
        "\n{} engines. Select one with `[propulsion] engine = \"<id>\"`. Figures are rounded public data; see `source` in data/engines/catalog.toml.",
        catalog().len()
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_and_is_consistent() {
        let c = catalog();
        assert!(c.len() >= 10);
        let mut ids: Vec<_> = c.iter().map(|e| e.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), c.len(), "duplicate engine ids");
        for e in c {
            assert!(!e.source.is_empty(), "{} has no source", e.id);
            assert!(e.mass_kg > 0.0);
            if e.kind.is_shaft() {
                assert!(e.power_kw.unwrap() > 0.0 && e.psfc_kg_per_kwh.unwrap() > 0.0);
            } else {
                let t = e.thrust_kn.unwrap();
                assert!(t > 0.0 && e.sfc_mg_per_ns.unwrap() > 0.0, "{}", e.id);
                if let Some(d) = e.thrust_dry_kn {
                    assert!(d < t, "{}: dry thrust must be below maximum", e.id);
                    assert!(e.sfc_dry_mg_per_ns.is_some(), "{}", e.id);
                }
                assert!(e.length_m.is_some() && e.diameter_m.is_some(), "{}", e.id);
            }
            // Approximate lists must name real fields.
            for f in &e.approximate {
                let v = serde_json::to_value(e).unwrap();
                assert!(v.get(f).is_some_and(|x| !x.is_null()), "{}: {f}", e.id);
            }
        }
    }

    #[test]
    fn catalog_covers_every_engine_kind() {
        let c = catalog();
        assert!(c.len() >= 30, "catalog has only {} engines", c.len());
        for kind in [
            EngineKind::HighBypassTurbofan,
            EngineKind::LowBypassTurbofan,
            EngineKind::Turbojet,
            EngineKind::Turboprop,
            EngineKind::Piston,
        ] {
            assert!(
                c.iter().any(|e| e.kind == kind),
                "no engine of kind {kind:?}"
            );
        }
    }

    fn hb() -> Propulsion {
        Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: Some("cfm56-7b27".into()),
        }
    }

    #[test]
    fn raymer_exponents_applied() {
        let e = find("cfm56-7b27").unwrap();
        let r = scale(e, &hb(), 121.4 * 0.8, 1.0);
        assert!((r.scale_factor - 0.8).abs() < 1e-12);
        assert!((r.mass_kg - 2366.0 * 0.8_f64.powf(1.1)).abs() < 1e-9);
        assert!((r.length_m.unwrap() - 2.5 * 0.8_f64.powf(0.4)).abs() < 1e-12);
        assert!((r.diameter_m.unwrap() - 1.55 * 0.8_f64.sqrt()).abs() < 1e-12);
        // SFC does not scale with size (Raymer, Nicolai Eq. 18.2, Mattingly TSF).
        assert_eq!(r.sfc, 10.6);
        let (hi, lo) = r.mass_kg_nicolai.unwrap();
        assert!(lo > r.mass_kg && r.mass_kg > hi, "n 0.8 heaviest at SF<1");
    }

    #[test]
    fn shaft_engine_mass_is_linear() {
        let e = find("pt6a-34").unwrap();
        let p = Propulsion::Propeller {
            eta: 0.8,
            lapse: crate::propulsion::PropLapse::PressureRatio,
            engine: Some("pt6a-34".into()),
            eta_curve: vec![],
        };
        let r = scale(e, &p, 559.0 * 1.5, 1.0);
        assert!((r.mass_kg - 150.0 * 1.5).abs() < 1e-9);
        assert!(
            r.notes.iter().any(|n| n.contains("outside")),
            "{:?}",
            r.notes
        );
    }

    #[test]
    fn afterburning_engine_uses_the_rating_of_the_propulsion_model() {
        let e = find("f100-pw-229").unwrap();
        let dry = Propulsion::LowBypassDry {
            throttle_ratio: 1.0,
            engine: None,
        };
        let max = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        assert!((scale(e, &dry, 79.2, 1.0).scale_factor - 1.0).abs() < 1e-12);
        assert!((scale(e, &max, 129.0, 1.0).scale_factor - 1.0).abs() < 1e-12);
    }

    #[test]
    fn kind_mismatch_and_unknown_id_are_rejected() {
        let bad = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: Some("j79-ge-17".into()),
        };
        assert!(check_selection(&bad).unwrap_err().contains("turbojet"));
        let unk = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: Some("nope".into()),
        };
        assert!(check_selection(&unk)
            .unwrap_err()
            .contains("not in the engine catalog"));
        assert!(check_selection(&hb()).is_ok());
    }
}

#[cfg(test)]
mod project_tests {
    use super::*;

    #[test]
    fn selection_survives_a_round_trip_and_never_changes_the_sizing() {
        let text = include_str!("../../../examples/engine_catalog_transport.toml");
        let p = Project::from_toml(text).unwrap();
        assert_eq!(p.propulsion.engine_id(), Some("cfm56-7b27"));
        let again = Project::from_toml(&toml::to_string_pretty(&p).unwrap()).unwrap();
        assert_eq!(again.propulsion, p.propulsion);
        // Same project without the engine sizes identically.
        let plain = Project::from_toml(&text.replace("engine = \"cfm56-7b27\"", "")).unwrap();
        let (a, b) = (crate::solve(&p), crate::solve(&plain));
        assert_eq!(
            a.design.as_ref().unwrap().installed,
            b.design.as_ref().unwrap().installed
        );
        assert!(b.engine.is_none());
        let r = a.engine.unwrap();
        // 2 engines share the sized thrust.
        let total = a.design.unwrap().installed / 1000.0;
        assert!((r.required_rating * 2.0 - total).abs() < 1e-6);
        assert!((r.scale_factor - r.required_rating / 121.4).abs() < 1e-12);
    }
}
