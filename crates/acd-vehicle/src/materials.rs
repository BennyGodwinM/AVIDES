//! Materials trade (metal against composite): the wing box and fuselage shell are re-sized with
//! each candidate material and compared on structural mass, takeoff-mass sensitivity and cost.
//!
//! Report-only, like [`crate::balance`]: it never changes the sizing. Each material replaces the
//! density, tension allowables and modulus of `[structures]` (or of the `[structures]` defaults
//! when the project has no such table) and the same first-pass sizing of
//! [`crate::structures::StructuresSpec::size`] runs at the sized takeoff mass and wing area
//! (Nicolai Ch. 19 spar-cap sizing, optional Torenbeek buckling terms; see that module).
//!
//! Method
//! * Per material: wing box (bending material, webs and torsion skin as enabled, times the
//!   `[structures]` non-optimum factor) and fuselage shell mass from the structures module. The
//!   cap area is `max(P_limit / Fty, 1.5 P_limit / Ftu)`, so mass scales as `rho / F` for a
//!   strength-limited cap and as `rho / sqrt(E)`-like terms only when `buckling = true`.
//! * Composites have no yield: `Fty` is set to `Ftu / ultimate_factor`, so the ultimate case
//!   governs. The "allowable" of a composite is a design allowable (knocked down for notches,
//!   moisture and temperature), not the coupon strength.
//! * Takeoff-mass sensitivity: a structural mass change `dM` is a "dead weight" (Raymer
//!   6th ed. Ch. 19, growth-sensitivity trade studies, "Dead Weight"). With the sizing closure
//!   `W0 = W_payload / (1 - f_fuel - f_empty)` and the other fractions held fixed, a constant
//!   empty-mass change gives `dW0 = dM W0 / W_payload`. That growth factor `W0 / W_payload`
//!   is reported and can be overridden (`growth_factor`). It does not include secondary
//!   changes of the statistical regressions when W0 moves (a first-order value).
//! * Cost: a relative cost per kg of finished structure (aluminum 2024 = 1.0) times the
//!   structural mass, relative to the baseline material. With `baseline_cost_per_kg` the
//!   delta is also given in currency units. Raymer Ch. 18 (DAPCA) has no per-material
//!   prices, so every relative cost is a PLACEHOLDER.
//!
//! Sources of the table. Metals: Raymer 6th ed. Table 14.3 "Typical Metal Properties (Room
//! Temperature)": 0.100 lb/in3, Ftu 61 ksi, Fty 45 ksi, E 10.7 Msi for clad 2024 sheet; 0.101,
//! 72, 64, 10.3 for clad 7075-T6 sheet; 0.160, 160, 145, 16.0 for Ti-6Al-4V; 0.283, 180, 163,
//! 29 for wrought AISI 4130 chrom-moly steel. Composites: Raymer Table 14.5 gives graphite-epoxy
//! at 0.056 lb/in3 and 21.0 Msi longitudinal modulus (unidirectional), and E-glass-epoxy at
//! 0.071 lb/in3 and 4.23 Msi; the strength columns of the graphite rows did not survive the
//! OCR text and the book page was not available as an image, so those strengths and the
//! quasi-isotropic laminate values are PLACEHOLDERs (typical design allowables). The book values
//! were read from the OCR text, not from a rendered page: check them against the printed table.
//! Niu, *Composite Airframe Structures* and *Airframe Structural Design* are cited in the
//! reference lists of Torenbeek (2013) but are not in the project library, so no value here is
//! taken from them.
//!
//! Limitations: strength-and-stiffness first look only; no fatigue, damage tolerance,
//! lightning protection, joints and fittings, manufacturing cost model (learning curves, tooling,
//! autoclave), corrosion, temperature limits, fire or recycling. Composite laminate layup,
//! ply drops and the buckling cap of `[structures]` (aluminum value) are not adapted per
//! material.

use crate::structures::{StructuresResult, StructuresSpec};
use serde::{Deserialize, Serialize};

const PSI_PER_KSI_PA: f64 = 6.894_757_293_168e6;
const KG_M3_PER_LB_IN3: f64 = 27_679.904_71;

/// One row of the material table. Strengths and modulus in MPa, density in kg/m3.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Material {
    pub key: String,
    pub label: String,
    pub density_kg_m3: f64,
    /// Tension ultimate allowable (design allowable for composites).
    pub ftu_mpa: f64,
    /// Tension yield allowable; `None` for brittle composites (taken as `Ftu / ultimate_factor`).
    pub fty_mpa: Option<f64>,
    pub modulus_mpa: f64,
    /// Cost per kg of finished structure relative to aluminum 2024 (PLACEHOLDER for all).
    pub rel_cost: f64,
    pub composite: bool,
    /// Where the numbers come from, and which are PLACEHOLDER.
    pub source: String,
}

fn ksi(x: f64) -> f64 {
    x * PSI_PER_KSI_PA / 1.0e6
}
fn lbin3(x: f64) -> f64 {
    x * KG_M3_PER_LB_IN3
}
fn msi(x: f64) -> f64 {
    x * 1.0e3 * PSI_PER_KSI_PA / 1.0e6
}

/// The built-in material table.
pub fn table() -> Vec<Material> {
    vec![
        Material {
            key: "al_2024".into(),
            label: "Aluminum 2024 (clad sheet)".into(),
            density_kg_m3: lbin3(0.100),
            ftu_mpa: ksi(61.0),
            fty_mpa: Some(ksi(45.0)),
            modulus_mpa: msi(10.7),
            rel_cost: 1.0,
            composite: false,
            source: "Raymer Table 14.3 (OCR); relative cost 1.0 is the reference, others PLACEHOLDER".into(),
        },
        Material {
            key: "al_7075".into(),
            label: "Aluminum 7075-T6 (clad sheet)".into(),
            density_kg_m3: lbin3(0.101),
            ftu_mpa: ksi(72.0),
            fty_mpa: Some(ksi(64.0)),
            modulus_mpa: msi(10.3),
            rel_cost: 1.3,
            composite: false,
            source: "Raymer Table 14.3 (OCR); relative cost PLACEHOLDER".into(),
        },
        Material {
            key: "ti_6al_4v".into(),
            label: "Titanium Ti-6Al-4V".into(),
            density_kg_m3: lbin3(0.160),
            ftu_mpa: ksi(160.0),
            fty_mpa: Some(ksi(145.0)),
            modulus_mpa: msi(16.0),
            rel_cost: 8.0,
            composite: false,
            source: "Raymer Table 14.3 (OCR); relative cost PLACEHOLDER".into(),
        },
        Material {
            key: "steel_4130".into(),
            label: "Steel AISI 4130 (wrought)".into(),
            density_kg_m3: lbin3(0.283),
            ftu_mpa: ksi(180.0),
            fty_mpa: Some(ksi(163.0)),
            modulus_mpa: msi(29.0),
            rel_cost: 1.5,
            composite: false,
            source: "Raymer Table 14.3 (OCR); relative cost PLACEHOLDER".into(),
        },
        Material {
            key: "cfrp_qi".into(),
            label: "CFRP quasi-isotropic laminate".into(),
            density_kg_m3: lbin3(0.056),
            ftu_mpa: 450.0,
            fty_mpa: None,
            modulus_mpa: 54_000.0,
            rel_cost: 5.0,
            composite: true,
            source: "density Raymer Table 14.5 (graphite-epoxy, OCR); allowable, modulus and relative cost PLACEHOLDER".into(),
        },
        Material {
            key: "cfrp_ud".into(),
            label: "CFRP unidirectional (cap dominated)".into(),
            density_kg_m3: lbin3(0.056),
            ftu_mpa: 1000.0,
            fty_mpa: None,
            modulus_mpa: msi(21.0),
            rel_cost: 5.0,
            composite: true,
            source: "density and modulus Raymer Table 14.5 (graphite-epoxy 0 deg, OCR); allowable and relative cost PLACEHOLDER".into(),
        },
        Material {
            key: "gfrp".into(),
            label: "GFRP E-glass/epoxy".into(),
            density_kg_m3: lbin3(0.071),
            ftu_mpa: 400.0,
            fty_mpa: None,
            modulus_mpa: msi(4.23),
            rel_cost: 1.5,
            composite: true,
            source: "density and modulus Raymer Table 14.5 (E-glass-epoxy 0 deg, OCR); allowable and relative cost PLACEHOLDER".into(),
        },
    ]
}

/// A user-defined material added to the table.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CustomMaterial {
    pub key: String,
    #[serde(default)]
    pub label: String,
    pub density_kg_m3: f64,
    pub ftu_mpa: f64,
    /// Omitted: brittle, `Ftu / ultimate_factor`.
    #[serde(default)]
    pub fty_mpa: Option<f64>,
    pub modulus_mpa: f64,
    /// Cost per kg of finished structure relative to aluminum 2024.
    pub rel_cost: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct MaterialsInputs {
    /// Key of the material the others are compared with (default `al_2024`).
    pub baseline: String,
    /// Keys to include; empty: the whole table.
    pub only: Vec<String>,
    /// Cost per kg of the baseline material's finished structure; 0: report relative cost only.
    pub baseline_cost_per_kg: f64,
    /// Overrides the takeoff-mass growth factor `W0 / W_payload`.
    pub growth_factor: Option<f64>,
    /// Extra materials.
    pub custom: Vec<CustomMaterial>,
}

impl Default for MaterialsInputs {
    fn default() -> Self {
        MaterialsInputs {
            baseline: "al_2024".into(),
            only: Vec::new(),
            baseline_cost_per_kg: 0.0,
            growth_factor: None,
            custom: Vec::new(),
        }
    }
}

impl MaterialsInputs {
    /// The table with custom materials appended and `only` applied; checked for the baseline.
    fn resolved(&self) -> Result<Vec<Material>, String> {
        let mut all = table();
        for c in &self.custom {
            if c.key.is_empty() {
                return Err("[materials] custom material needs a key".into());
            }
            for (n, v) in [
                ("density_kg_m3", c.density_kg_m3),
                ("ftu_mpa", c.ftu_mpa),
                ("modulus_mpa", c.modulus_mpa),
                ("rel_cost", c.rel_cost),
            ] {
                if !(v.is_finite() && v > 0.0) {
                    return Err(format!(
                        "[materials] custom `{}`: {n} must be positive",
                        c.key
                    ));
                }
            }
            if c.fty_mpa.is_some_and(|v| !(v.is_finite() && v > 0.0)) {
                return Err(format!(
                    "[materials] custom `{}`: fty_mpa must be positive",
                    c.key
                ));
            }
            if all.iter().any(|m| m.key == c.key) {
                return Err(format!("[materials] duplicate material key `{}`", c.key));
            }
            all.push(Material {
                key: c.key.clone(),
                label: if c.label.is_empty() {
                    c.key.clone()
                } else {
                    c.label.clone()
                },
                density_kg_m3: c.density_kg_m3,
                ftu_mpa: c.ftu_mpa,
                fty_mpa: c.fty_mpa,
                modulus_mpa: c.modulus_mpa,
                rel_cost: c.rel_cost,
                composite: c.fty_mpa.is_none(),
                source: "user input".into(),
            });
        }
        for k in &self.only {
            if !all.iter().any(|m| &m.key == k) {
                return Err(format!("[materials] unknown material `{k}` in only"));
            }
        }
        if !self.only.is_empty() {
            all.retain(|m| self.only.contains(&m.key) || m.key == self.baseline);
        }
        if !all.iter().any(|m| m.key == self.baseline) {
            return Err(format!(
                "[materials] unknown baseline material `{}`",
                self.baseline
            ));
        }
        Ok(all)
    }

    pub fn check(&self) -> Result<(), String> {
        if !(self.baseline_cost_per_kg.is_finite() && self.baseline_cost_per_kg >= 0.0) {
            return Err("[materials] baseline_cost_per_kg must not be negative".into());
        }
        if self
            .growth_factor
            .is_some_and(|g| !(g.is_finite() && g >= 1.0))
        {
            return Err("[materials] growth_factor must be at least 1".into());
        }
        self.resolved().map(|_| ())
    }
}

/// What the report needs from the sized design.
pub struct MaterialsContext<'a> {
    pub w0_kg: f64,
    pub payload_kg: f64,
    pub wing_area_m2: f64,
    /// Limit load factor from `[loads]`, used when `[structures]` gives none.
    pub n_limit: Option<f64>,
    /// `[structures]`, or its defaults when the project has none.
    pub structures: &'a StructuresSpec,
    pub structures_given: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MaterialRow {
    pub key: String,
    pub label: String,
    pub density_kg_m3: f64,
    pub ftu_mpa: f64,
    pub fty_mpa: f64,
    pub modulus_mpa: f64,
    pub rel_cost: f64,
    pub composite: bool,
    /// Ftu / (rho g) in km, and E / rho in MN m/kg (specific strength and stiffness).
    pub specific_strength_km: f64,
    pub specific_modulus: f64,
    pub wing_box_kg: f64,
    pub fuselage_kg: f64,
    pub structure_kg: f64,
    /// Structure mass over the sized takeoff mass (not adjusted).
    pub structure_fraction: f64,
    pub delta_structure_kg: f64,
    pub delta_structure_pct: f64,
    /// Takeoff mass change from the dead-weight growth factor, kg and percent of W0.
    pub delta_w0_kg: f64,
    pub delta_w0_pct: f64,
    /// Structure cost index (mass times relative cost) over the baseline's.
    pub cost_index: f64,
    /// Cost delta against the baseline in baseline-structure-cost units (index minus 1).
    pub delta_cost_rel: f64,
    /// Cost delta in currency units, when `baseline_cost_per_kg` is given.
    pub delta_cost: Option<f64>,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MaterialsReport {
    pub baseline: String,
    pub w0_kg: f64,
    pub growth_factor: f64,
    pub growth_factor_source: String,
    pub n_limit: f64,
    pub structures_given: bool,
    /// Structures result with the `[structures]` material as given.
    pub as_given_structure_kg: f64,
    pub rows: Vec<MaterialRow>,
    pub notes: Vec<String>,
}

pub fn analyse(inp: &MaterialsInputs, ctx: &MaterialsContext) -> Result<MaterialsReport, String> {
    let mats = inp.resolved()?;
    let spec = ctx.structures;
    if !(ctx.w0_kg > 0.0 && ctx.payload_kg > 0.0) {
        return Err("takeoff mass and payload must be positive".into());
    }
    let n = spec
        .n_limit
        .or(ctx.n_limit)
        .ok_or("no limit load factor: set n_limit in [structures] or add a [loads] table")?;
    let ult = spec.ultimate_factor;
    let size = |m: &Material| -> Result<StructuresResult, String> {
        let mut s = spec.clone();
        s.ftu_mpa = m.ftu_mpa;
        s.fty_mpa = m.fty_mpa.unwrap_or(m.ftu_mpa / ult);
        s.density_kg_m3 = m.density_kg_m3;
        s.elastic_modulus_mpa = m.modulus_mpa;
        s.size(ctx.w0_kg, ctx.wing_area_m2, ctx.n_limit)
    };
    let as_given = spec.size(ctx.w0_kg, ctx.wing_area_m2, ctx.n_limit)?;
    let sized: Vec<(&Material, StructuresResult)> = mats
        .iter()
        .map(|m| size(m).map(|r| (m, r)))
        .collect::<Result<_, _>>()?;
    let base = sized
        .iter()
        .find(|(m, _)| m.key == inp.baseline)
        .expect("baseline checked");
    let (m_base, cost_base) = (base.1.total_kg, base.1.total_kg * base.0.rel_cost);
    let (g, g_src) = match inp.growth_factor {
        Some(g) => (g, "input".to_string()),
        None => (
            ctx.w0_kg / ctx.payload_kg,
            "W0 / W_payload (Raymer Ch. 19 dead weight, other fractions fixed)".to_string(),
        ),
    };
    let rows = sized
        .iter()
        .map(|(m, r)| {
            let fty = m.fty_mpa.unwrap_or(m.ftu_mpa / ult);
            let d_m = r.total_kg - m_base;
            let cost = r.total_kg * m.rel_cost;
            MaterialRow {
                key: m.key.clone(),
                label: m.label.clone(),
                density_kg_m3: m.density_kg_m3,
                ftu_mpa: m.ftu_mpa,
                fty_mpa: fty,
                modulus_mpa: m.modulus_mpa,
                rel_cost: m.rel_cost,
                composite: m.composite,
                specific_strength_km: m.ftu_mpa * 1.0e6 / (m.density_kg_m3 * 9.806_65) / 1.0e3,
                specific_modulus: m.modulus_mpa / m.density_kg_m3,
                wing_box_kg: r.wing.box_kg,
                fuselage_kg: r.fuselage.as_ref().map_or(0.0, |f| f.shell_kg),
                structure_kg: r.total_kg,
                structure_fraction: r.total_kg / ctx.w0_kg,
                delta_structure_kg: d_m,
                delta_structure_pct: 100.0 * d_m / m_base,
                delta_w0_kg: g * d_m,
                delta_w0_pct: 100.0 * g * d_m / ctx.w0_kg,
                cost_index: cost / cost_base,
                delta_cost_rel: cost / cost_base - 1.0,
                delta_cost: (inp.baseline_cost_per_kg > 0.0)
                    .then_some(inp.baseline_cost_per_kg * (cost - cost_base) / base.0.rel_cost),
                source: m.source.clone(),
            }
        })
        .collect();
    let mut notes = vec![
        "Every relative cost, every composite allowable and the quasi-isotropic laminate values are PLACEHOLDERs: replace them with supplier or program data.".to_string(),
        "Metal values are Raymer Table 14.3 as read from OCR text; check them against the printed table (no page image was available).".to_string(),
        "Composite allowables are design allowables; the same structures model is used for every material, so laminate layup, joints and fittings, damage tolerance and manufacturing cost are not modelled.".to_string(),
        "The takeoff-mass change is the first-order dead-weight value; the statistical regressions are not re-closed.".to_string(),
    ];
    if !ctx.structures_given {
        notes.push("No [structures] table: its defaults (aspect ratio, taper, thickness, non-optimum factors) were used for the geometry.".to_string());
    }
    if spec.buckling {
        notes.push("[structures] buckling is on: the compression stress cap stays at the [structures] value for every material.".to_string());
    }
    Ok(MaterialsReport {
        baseline: inp.baseline.clone(),
        w0_kg: ctx.w0_kg,
        growth_factor: g,
        growth_factor_source: g_src,
        n_limit: n,
        structures_given: ctx.structures_given,
        as_given_structure_kg: as_given.total_kg,
        rows,
        notes,
    })
}

impl MaterialsReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        vec![
            ("Baseline material".into(), self.baseline.clone()),
            ("Takeoff mass".into(), format!("{:.1} kg", self.w0_kg)),
            ("Limit load factor".into(), format!("{:.2}", self.n_limit)),
            (
                "Structure with [structures] as given".into(),
                format!("{:.1} kg", self.as_given_structure_kg),
            ),
            (
                "Takeoff growth factor dW0/dM".into(),
                format!("{:.2} ({})", self.growth_factor, self.growth_factor_source),
            ),
        ]
    }

    /// One text line per material for the CLI.
    pub fn table_lines(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|r| {
                format!(
                    "{:<12} structure {:>7.1} kg ({:>4.1} % W0)  d {:>+7.1} kg  dW0 {:>+8.1} kg ({:>+5.1} %)  cost x{:.2}",
                    r.key,
                    r.structure_kg,
                    100.0 * r.structure_fraction,
                    r.delta_structure_kg,
                    r.delta_w0_kg,
                    r.delta_w0_pct,
                    r.cost_index
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(spec: &'a StructuresSpec) -> MaterialsContext<'a> {
        MaterialsContext {
            w0_kg: 1200.0,
            payload_kg: 300.0,
            wing_area_m2: 16.0,
            n_limit: Some(3.8),
            structures: spec,
            structures_given: true,
        }
    }

    #[test]
    fn unit_conversions_match_table_14_3() {
        let t = table();
        let al = &t[0];
        assert!((al.density_kg_m3 - 2768.0).abs() < 1.0);
        assert!((al.ftu_mpa - 420.6).abs() < 0.2);
        assert!((al.modulus_mpa - 73_770.0).abs() < 50.0);
    }

    #[test]
    fn baseline_row_is_zero_delta_and_stronger_metal_is_lighter() {
        let spec = StructuresSpec::default();
        let r = analyse(&MaterialsInputs::default(), &ctx(&spec)).unwrap();
        let al = r.rows.iter().find(|x| x.key == "al_2024").unwrap();
        assert_eq!(al.delta_structure_kg, 0.0);
        assert!((al.cost_index - 1.0).abs() < 1e-12);
        let a7 = r.rows.iter().find(|x| x.key == "al_7075").unwrap();
        assert!(a7.structure_kg < al.structure_kg && a7.delta_w0_kg < 0.0);
        // Cap mass scales with rho / F: the 7075 yield-limited cap ratio bounds the structure.
        let ratio = (2796.0 / 2768.0) * (310.3 / 441.3);
        assert!(a7.wing_box_kg / al.wing_box_kg > 0.9 * ratio);
    }

    #[test]
    fn growth_factor_scales_takeoff_delta() {
        let spec = StructuresSpec::default();
        let r = analyse(&MaterialsInputs::default(), &ctx(&spec)).unwrap();
        assert!((r.growth_factor - 4.0).abs() < 1e-12);
        for row in &r.rows {
            assert!((row.delta_w0_kg - 4.0 * row.delta_structure_kg).abs() < 1e-9);
        }
        let g = MaterialsInputs {
            growth_factor: Some(2.0),
            ..Default::default()
        };
        assert!((analyse(&g, &ctx(&spec)).unwrap().growth_factor - 2.0).abs() < 1e-12);
    }

    #[test]
    fn composite_uses_ultimate_case_and_cost_delta_in_currency() {
        let spec = StructuresSpec::default();
        let inp = MaterialsInputs {
            baseline_cost_per_kg: 100.0,
            ..Default::default()
        };
        let r = analyse(&inp, &ctx(&spec)).unwrap();
        let c = r.rows.iter().find(|x| x.key == "cfrp_ud").unwrap();
        assert!((c.fty_mpa - c.ftu_mpa / spec.ultimate_factor).abs() < 1e-9);
        let al = r.rows.iter().find(|x| x.key == "al_2024").unwrap();
        let want = 100.0 * (c.structure_kg * 5.0 - al.structure_kg) / 1.0;
        assert!((c.delta_cost.unwrap() - want).abs() < 1e-6 * want.abs());
    }

    #[test]
    fn input_errors() {
        let spec = StructuresSpec::default();
        let bad = MaterialsInputs {
            baseline: "unobtainium".into(),
            ..Default::default()
        };
        assert!(bad.check().is_err());
        let no_n = MaterialsContext {
            n_limit: None,
            ..ctx(&spec)
        };
        assert!(analyse(&MaterialsInputs::default(), &no_n).is_err());
        let only = MaterialsInputs {
            only: vec!["gfrp".into()],
            ..Default::default()
        };
        let r = analyse(&only, &ctx(&spec)).unwrap();
        assert_eq!(r.rows.len(), 2); // gfrp plus the baseline
    }
}
