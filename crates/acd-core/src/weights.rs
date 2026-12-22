//! Pluggable empty-weight models for the sizing closure.
//!
//! * [`WeightModel::Simple`] (default) is the original placeholder closure in `sizing.rs`
//!   (`fixed_fraction`, `wing_mass_per_area`, `engine_specific`); results are unchanged.
//! * [`WeightModel::Raymer`] uses the statistical empty-weight fraction of Raymer,
//!   *Aircraft Design: A Conceptual Approach*, 6th ed., **Table 3.1** (the text of the copy used
//!   numbers it Chapter 3, "Sizing from a Conceptual Sketch"): `We/W0 = A W0^C Kvs`.
//!   `A` is for `W0` in kg (the book's metric column); the imperial column is kept for
//!   cross-checking. Composite structures use the book's rule of thumb of 0.95 times the
//!   statistical value; `Kvs` is 1.04 for variable sweep, 1.00 for fixed sweep.
//! * [`WeightModel::Roskam`] uses Roskam, *Airplane Design Part I*, 1997, Sec. 2.5,
//!   Eq. (2.16) and Table 2.15: `log10 WE = (log10 W_TO - A) / B` with weights in **lb**.
//!
//! The statistical regressions do not depend on `W/S` or `T/W`. To keep the (W/S, T/W) surface
//! meaningful the optional [`Adjust`] terms add the mass difference of the wing / engine from a
//! reference design point (`engine_specific`, `wing_mass_per_area` from `Masses`). Leaving them
//! `None` gives the pure regression.
//!
//! Not available: the Raymer "advanced" component regressions (the book text that could be read
//! through the Drive connector stopped inside Chapter 4) and several Roskam Table 2.15 rows
//! whose text layer is scrambled (homebuilt, single-engine piston, agricultural, military
//! patrol/bomb/transport). Use `RoskamCustom` / `RaymerCustom` with your own constants for those.
#![allow(clippy::neg_cmp_op_on_partial_ord)] // `!(x > y)` is deliberate: NaN must fail.

use serde::{Deserialize, Serialize};

pub const KG_TO_LB: f64 = 2.204_622_621_848_776;

/// Optional corrections that tie the statistical empty weight to the design point.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Adjust {
    /// Reference T/W (or P/W) already contained in the regression. When set, empty weight changes
    /// by `W0 (loading - ref) / engine_specific`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_loading: Option<f64>,
    /// Reference wing loading (N/m2) already contained in the regression. When set, empty weight
    /// changes by `W0 ( cw g / ws - cw g / ws_ref )`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_wing_loading: Option<f64>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RaymerClass {
    SailplaneUnpowered,
    SailplanePowered,
    HomebuiltMetalWood,
    HomebuiltComposite,
    GaSingleEngine,
    GaTwinEngine,
    Agricultural,
    TwinTurboprop,
    FlyingBoat,
    JetTrainer,
    JetFighter,
    MilitaryCargoBomber,
    JetTransport,
    UavTacticalUcav,
    UavHighAltitude,
    UavSmall,
}

impl RaymerClass {
    pub fn all() -> &'static [RaymerClass] {
        use RaymerClass::*;
        &[
            SailplaneUnpowered,
            SailplanePowered,
            HomebuiltMetalWood,
            HomebuiltComposite,
            GaSingleEngine,
            GaTwinEngine,
            Agricultural,
            TwinTurboprop,
            FlyingBoat,
            JetTrainer,
            JetFighter,
            MilitaryCargoBomber,
            JetTransport,
            UavTacticalUcav,
            UavHighAltitude,
            UavSmall,
        ]
    }

    pub fn label(self) -> &'static str {
        use RaymerClass::*;
        match self {
            SailplaneUnpowered => "Sailplane, unpowered",
            SailplanePowered => "Sailplane, powered",
            HomebuiltMetalWood => "Homebuilt, metal/wood",
            HomebuiltComposite => "Homebuilt, composite",
            GaSingleEngine => "General aviation, single engine",
            GaTwinEngine => "General aviation, twin engine",
            Agricultural => "Agricultural aircraft",
            TwinTurboprop => "Twin turboprop",
            FlyingBoat => "Flying boat",
            JetTrainer => "Jet trainer",
            JetFighter => "Jet fighter",
            MilitaryCargoBomber => "Military cargo/bomber",
            JetTransport => "Jet transport",
            UavTacticalUcav => "UAV, tactical recon / UCAV",
            UavHighAltitude => "UAV, high altitude",
            UavSmall => "UAV, small",
        }
    }

    /// `(A_imperial, A_metric, C)` from Raymer 6th ed. Table 3.1; `A_metric` applies to `W0` in kg.
    pub fn coefficients(self) -> (f64, f64, f64) {
        use RaymerClass::*;
        match self {
            SailplaneUnpowered => (0.86, 0.83, -0.05),
            SailplanePowered => (0.91, 0.88, -0.05),
            HomebuiltMetalWood => (1.19, 1.11, -0.09),
            HomebuiltComposite => (1.15, 1.07, -0.09),
            GaSingleEngine => (2.36, 2.05, -0.18),
            GaTwinEngine => (1.51, 1.40, -0.10),
            Agricultural => (0.74, 0.72, -0.03),
            TwinTurboprop => (0.96, 0.92, -0.05),
            FlyingBoat => (1.09, 1.05, -0.05),
            JetTrainer => (1.59, 1.47, -0.10),
            JetFighter => (2.34, 2.11, -0.13),
            MilitaryCargoBomber => (0.93, 0.88, -0.07),
            JetTransport => (1.02, 0.97, -0.06),
            UavTacticalUcav => (1.67, 1.47, -0.16),
            UavHighAltitude => (2.75, 2.39, -0.18),
            UavSmall => (0.97, 0.93, -0.06),
        }
    }
}

/// Roskam Part I Table 2.15 rows whose A, B assignment could be read unambiguously and that
/// reproduce the book's worked examples (twin-engine propeller, jet transport). The single-engine propeller row (A = -0.1440, B = 1.1162, Table 2.15 row 2) is added from the same table; its data (Table 2.4) are mostly piston aircraft with a few turboprops such as the Caravan 208 and the Cheyenne I.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RoskamClass {
    SingleEnginePropeller,
    TwinEnginePropeller,
    BusinessJet,
    RegionalTurboprop,
    TransportJet,
    TrainerPistonProp,
    TrainerTurboprop,
    FighterJetExternalLoad,
    FighterJetClean,
    FlyingBoatAmphibian,
    SupersonicCruise,
}

impl RoskamClass {
    pub fn all() -> &'static [RoskamClass] {
        use RoskamClass::*;
        &[
            TwinEnginePropeller,
            SingleEnginePropeller,
            BusinessJet,
            RegionalTurboprop,
            TransportJet,
            TrainerPistonProp,
            TrainerTurboprop,
            FighterJetExternalLoad,
            FighterJetClean,
            FlyingBoatAmphibian,
            SupersonicCruise,
        ]
    }

    pub fn label(self) -> &'static str {
        use RoskamClass::*;
        match self {
            SingleEnginePropeller => "Single-engine propeller driven (piston and turboprop)",
            TwinEnginePropeller => "Twin-engine propeller driven",
            BusinessJet => "Business jet",
            RegionalTurboprop => "Regional turboprop",
            TransportJet => "Transport jet",
            TrainerPistonProp => "Military trainer, piston/prop",
            TrainerTurboprop => "Military trainer, turboprop",
            FighterJetExternalLoad => "Fighter, jet (with external load)",
            FighterJetClean => "Fighter, jet (clean)",
            FlyingBoatAmphibian => "Flying boat / amphibian / float airplane",
            SupersonicCruise => "Supersonic cruise airplane",
        }
    }

    /// `(A, B)` of `log10 WE = (log10 WTO - A)/B`, weights in lb (Roskam Part I, Table 2.15).
    pub fn coefficients(self) -> (f64, f64) {
        use RoskamClass::*;
        match self {
            SingleEnginePropeller => (-0.1440, 1.1162),
            TwinEnginePropeller => (0.0966, 1.0298),
            BusinessJet => (0.2678, 0.9979),
            RegionalTurboprop => (0.3774, 0.9647),
            TransportJet => (0.0833, 1.0383),
            TrainerPistonProp => (0.5627, 0.8761),
            TrainerTurboprop => (-1.4041, 1.4660),
            FighterJetExternalLoad => (0.5091, 0.9505),
            FighterJetClean => (0.1362, 1.0116),
            FlyingBoatAmphibian => (0.1703, 1.0083),
            SupersonicCruise => (0.4221, 0.9876),
        }
    }
}

/// Empty-weight rows fitted by AVIDES to the cited aircraft database (`data/aircraft/aircraft.toml`,
/// Wikipedia infobox figures with article revision ids): `We/W0 = A W0^C`, `W0` in kg, least squares
/// on the logarithms. The aircraft the benchmarks compare against (737, 777, PC-12, T-46, MQ-9) are
/// left out of the samples. The test `acd-validation/tests/fitted_weights.rs` recomputes every row.
/// The database `empty_kg` is the infobox empty weight, which is not always the operating empty weight.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FittedClass {
    JetAirliner,
    JetTrainer,
    SingleTurboprop,
}

/// One fitted row with the sample it came from.
#[derive(Clone, Copy, Debug)]
pub struct FittedRow {
    pub a: f64,
    pub c: f64,
    /// Number of aircraft in the sample.
    pub n: usize,
    /// Root-mean-square relative error of the empty weight over the sample.
    pub rms: f64,
    /// Smallest and largest takeoff mass in the sample, kg.
    pub w0_min: f64,
    pub w0_max: f64,
}

impl FittedClass {
    pub fn all() -> &'static [FittedClass] {
        &[
            FittedClass::JetAirliner,
            FittedClass::JetTrainer,
            FittedClass::SingleTurboprop,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            FittedClass::JetAirliner => "Jet airliner (turbofan)",
            FittedClass::JetTrainer => "Jet trainer",
            FittedClass::SingleTurboprop => "Single-engine turboprop",
        }
    }

    pub fn row(self) -> FittedRow {
        let (a, c, n, rms, w0_min, w0_max) = match self {
            FittedClass::JetAirliner => (1.367, -0.0828, 61, 0.074, 15_500.0, 396_830.0),
            FittedClass::JetTrainer => (1.933, -0.1398, 12, 0.106, 2_982.0, 10_722.0),
            FittedClass::SingleTurboprop => (1.210, -0.0974, 46, 0.143, 1_179.0, 11_181.0),
        };
        FittedRow {
            a,
            c,
            n,
            rms,
            w0_min,
            w0_max,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WeightModel {
    /// Original closure from `Masses` (`fixed_fraction`, `wing_mass_per_area`, `engine_specific`).
    #[default]
    Simple,
    /// Raymer Table 3.1: `We/W0 = A W0^C Kvs`.
    Raymer {
        class: RaymerClass,
        #[serde(default)]
        composite: bool,
        #[serde(default)]
        variable_sweep: bool,
        #[serde(flatten)]
        adjust: Adjust,
    },
    /// Raymer form with user constants (`A` for `W0` in kg, `C` negative).
    RaymerCustom {
        a: f64,
        c: f64,
        #[serde(default)]
        composite: bool,
        #[serde(default)]
        variable_sweep: bool,
        #[serde(flatten)]
        adjust: Adjust,
    },
    /// AVIDES fit to the cited aircraft database, see [`FittedClass`].
    Fitted {
        class: FittedClass,
        #[serde(flatten)]
        adjust: Adjust,
    },
    /// Roskam Part I Class I regression (Eq. 2.16, Table 2.15).
    Roskam {
        class: RoskamClass,
        #[serde(flatten)]
        adjust: Adjust,
    },
    /// Roskam form with user constants (weights in lb).
    RoskamCustom {
        a: f64,
        b: f64,
        #[serde(flatten)]
        adjust: Adjust,
    },
}

impl WeightModel {
    pub fn is_simple(&self) -> bool {
        matches!(self, WeightModel::Simple)
    }

    pub fn label(&self) -> &'static str {
        match self {
            WeightModel::Simple => "Simple (fractions and specific masses)",
            WeightModel::Raymer { .. } | WeightModel::RaymerCustom { .. } => {
                "Raymer statistical We/W0 = A W0^C Kvs"
            }
            WeightModel::Roskam { .. } | WeightModel::RoskamCustom { .. } => {
                "Roskam Part I Class I regression"
            }
            WeightModel::Fitted { .. } => "Fitted to the aircraft database",
        }
    }

    /// `(name, description)` for every model family, for UI lists.
    pub fn all() -> [(&'static str, &'static str); 4] {
        [
            ("simple", "Placeholder closure: fixed fraction + wing mass per area + engine T/W. Default."),
            ("raymer", "Raymer 6th ed. Table 3.1 empty-weight fraction vs takeoff weight by aircraft class."),
            ("roskam", "Roskam Airplane Design Part I, Eq. (2.16) / Table 2.15, log-log WE vs WTO by class."),
            ("fitted", "Fit to the cited aircraft database (airliner, jet trainer, single turboprop), with sample size and scatter."),
        ]
    }

    pub fn adjust(&self) -> Adjust {
        match self {
            WeightModel::Simple => Adjust::default(),
            WeightModel::Raymer { adjust, .. }
            | WeightModel::RaymerCustom { adjust, .. }
            | WeightModel::Fitted { adjust, .. }
            | WeightModel::Roskam { adjust, .. }
            | WeightModel::RoskamCustom { adjust, .. } => *adjust,
        }
    }

    /// Statistical empty-weight fraction `We/W0` at takeoff mass `w0` (kg); `None` for `Simple`.
    pub fn empty_fraction(&self, w0: f64) -> Option<f64> {
        let raymer = |a: f64, c: f64, composite: bool, vs: bool| {
            let mut f = a * w0.powf(c) * if vs { 1.04 } else { 1.0 };
            if composite {
                f *= 0.95;
            }
            f
        };
        match self {
            WeightModel::Simple => None,
            WeightModel::Raymer {
                class,
                composite,
                variable_sweep,
                ..
            } => {
                let (_, a, c) = class.coefficients();
                Some(raymer(a, c, *composite, *variable_sweep))
            }
            WeightModel::RaymerCustom {
                a,
                c,
                composite,
                variable_sweep,
                ..
            } => Some(raymer(*a, *c, *composite, *variable_sweep)),
            WeightModel::Fitted { class, .. } => {
                let r = class.row();
                Some(raymer(r.a, r.c, false, false))
            }
            WeightModel::Roskam { class, .. } => {
                let (a, b) = class.coefficients();
                Some(roskam_we_kg(w0, a, b) / w0)
            }
            WeightModel::RoskamCustom { a, b, .. } => Some(roskam_we_kg(w0, *a, *b) / w0),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            WeightModel::RaymerCustom { a, c, .. } if !(*a > 0.0) || !(*c <= 0.0) => {
                Err("raymer_custom needs a > 0 and c <= 0".into())
            }
            WeightModel::RoskamCustom { b, .. } if !(*b > 0.0) => {
                Err("roskam_custom needs b > 0".into())
            }
            _ => Ok(()),
        }
    }
}

/// Roskam Eq. (2.16): `WE = 10^((log10 WTO - A)/B)` with weights in lb; input and output in kg.
pub fn roskam_we_kg(w_to_kg: f64, a: f64, b: f64) -> f64 {
    let w_lb = w_to_kg * KG_TO_LB;
    10f64.powf((w_lb.log10() - a) / b) / KG_TO_LB
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Metric and imperial columns of Raymer Table 3.1 agree once the unit conversion of W0 is applied.
    #[test]
    fn raymer_columns_are_consistent() {
        for c in RaymerClass::all() {
            let (ai, am, cc) = c.coefficients();
            let conv = ai * KG_TO_LB.powf(cc);
            assert!((conv - am).abs() / am < 0.012, "{:?}: {conv} vs {am}", c);
        }
    }

    /// Roskam Part I Sec. 2.6.1, Example 1 (twin-engine propeller): W_TO = 7,900 lb gives W_E of about 4,900 lb.
    #[test]
    fn roskam_twin_engine_example() {
        let (a, b) = RoskamClass::TwinEnginePropeller.coefficients();
        let we_lb = roskam_we_kg(7900.0 / KG_TO_LB, a, b) * KG_TO_LB;
        assert!((we_lb - 4900.0).abs() / 4900.0 < 0.01, "{we_lb}");
    }

    #[test]
    fn composite_and_variable_sweep_factors() {
        let base = WeightModel::Raymer {
            class: RaymerClass::JetFighter,
            composite: false,
            variable_sweep: false,
            adjust: Adjust::default(),
        };
        let comp = WeightModel::Raymer {
            class: RaymerClass::JetFighter,
            composite: true,
            variable_sweep: false,
            adjust: Adjust::default(),
        };
        let vs = WeightModel::Raymer {
            class: RaymerClass::JetFighter,
            composite: false,
            variable_sweep: true,
            adjust: Adjust::default(),
        };
        let f = base.empty_fraction(15_000.0).unwrap();
        assert!((comp.empty_fraction(15_000.0).unwrap() / f - 0.95).abs() < 1e-12);
        assert!((vs.empty_fraction(15_000.0).unwrap() / f - 1.04).abs() < 1e-12);
        assert!(f > 0.3 && f < 0.7);
    }
}
