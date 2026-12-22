//! Method registry: for every correlation the solver applies, its citation, the range its source
//! states or the implementation enforces, and the tests that cover it. [`check_range`] returns a
//! [`Warning`] for each input outside a range, so a result computed outside the validated envelope
//! says so instead of looking like any other number.
//!
//! A range is only recorded when a source states it (`Basis::Source`) or the code itself clamps or
//! refuses beyond it (`Basis::Guard`). Where the source gives no number the entry carries none, and
//! `docs/about/validation.md` says so.

use crate::methods::Method;
use serde::Serialize;

/// Where a range comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// Stated by the cited source.
    Source,
    /// Enforced or assumed by the implementation; the source does not state it.
    Guard,
    /// Covered by the AVIDES comparisons with measurements.
    Validation,
}

/// An applicable range of one input.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Range {
    pub param: &'static str,
    pub unit: &'static str,
    pub min: f64,
    pub max: f64,
    pub basis: Basis,
}

/// One registered method.
#[derive(Clone, Debug, Serialize)]
pub struct MethodEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub citation: &'static str,
    pub ranges: &'static [Range],
    /// What the code does outside the range.
    pub extrapolation: &'static str,
    /// Test files (under `crates/`) that cover the method.
    pub validation: &'static [&'static str],
}

pub const TRANSPORT_BUILDUP: &str = "weight_torenbeek_transport";
pub const GROUND_EFFECT: &str = "ground_effect_nicolai";
pub const WAVE_DRAG: &str = "wave_drag_korn";
pub const OSWALD: &str = "oswald_raymer";
pub const PROP_LOITER: &str = "prop_loiter_raymer";
pub const ROTOR_KAPPA: &str = "rotor_induced_power_factor";
pub const PROP_BEMT: &str = "prop_bemt";

pub static REGISTRY: &[MethodEntry] = &[
    MethodEntry {
        id: "constraint_mattingly",
        name: "Constraint analysis: Mattingly master equation",
        citation: "Mattingly, Heiser and Pratt, Aircraft Engine Design, 2nd ed.",
        ranges: &[],
        extrapolation: "none; the source states no numeric range",
        validation: &["acd-validation/tests/aaf_design_point.rs"],
    },
    MethodEntry {
        id: "constraint_torenbeek",
        name: "Constraint analysis: Torenbeek",
        citation: "Torenbeek, Advanced Aircraft Design (2013), ch. 9",
        ranges: &[],
        extrapolation: "none; the source states no numeric range",
        validation: &["acd-validation/tests/torenbeek_ch9.rs"],
    },
    MethodEntry {
        id: "constraint_loftin",
        name: "Constraint analysis: Loftin statistical sizing",
        citation: "Loftin (1980) as presented in Scholz, Aircraft Design (HAW Hamburg), ch. 5",
        ranges: &[],
        extrapolation: "none; the source states no numeric range",
        validation: &[],
    },
    MethodEntry {
        id: "constraint_raymer",
        name: "Constraint analysis: Raymer",
        citation: "Raymer, Aircraft Design: A Conceptual Approach, 6th ed., ch. 5",
        ranges: &[],
        extrapolation: "none; the source states no numeric range",
        validation: &[],
    },
    MethodEntry {
        id: "constraint_nicolai",
        name: "Constraint analysis: Nicolai",
        citation: "Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 1, ch. 6",
        ranges: &[],
        extrapolation: "none; the source states no numeric range",
        validation: &[],
    },
    MethodEntry {
        id: "constraint_roskam",
        name: "Constraint analysis: Roskam takeoff and landing",
        citation: "Roskam, Airplane Design Part I, ch. 3",
        ranges: &[],
        extrapolation: "none; the source states no numeric range",
        validation: &[],
    },
    MethodEntry {
        id: GROUND_EFFECT,
        name: "Ground effect on induced drag",
        citation: "Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 1, Sec. 10.2, p. 259-260",
        ranges: &[Range {
            param: "ground_effect_h_over_b",
            unit: "-",
            min: 0.033,
            max: 0.25,
            basis: Basis::Source,
        }],
        extrapolation: "h/b below 0.033 is held at 0.033; above 0.25 the free-air K1 is used",
        validation: &["acd-core/src/constraints.rs (ground_effect_k1_matches_nicolai_hand_calc)"],
    },
    MethodEntry {
        id: WAVE_DRAG,
        name: "Korn wave drag",
        citation: "Torenbeek, Advanced Aircraft Design (2013), Eqs. 10.46-10.48; Malone and Mason (1995)",
        ranges: &[Range {
            param: "mach",
            unit: "-",
            min: 0.0,
            max: crate::aero_buildup::WAVE_MODEL_MAX_MACH,
            basis: Basis::Guard,
        }],
        extrapolation: "wave drag is held at its value at Mach 1.05; supersonic drag needs the supersonic tier",
        validation: &["acd-core/src/aero_buildup.rs (wave drag tests)"],
    },
    MethodEntry {
        id: OSWALD,
        name: "Oswald efficiency of a swept wing",
        citation: "Raymer, Aircraft Design: A Conceptual Approach, 6th ed., Eqs. 12.48-12.49, p. 444",
        ranges: &[Range {
            param: "oswald_e",
            unit: "-",
            min: 0.7,
            max: 0.85,
            basis: Basis::Source,
        }],
        extrapolation: "the equations hold for normal aspect ratios and sweeps; the result is floored at 0.7",
        validation: &["acd-core/src/aero_buildup.rs (oswald hand-calc test)"],
    },
    MethodEntry {
        id: PROP_LOITER,
        name: "Propeller loiter at 0.866 of maximum L/D",
        citation: "Raymer, Aircraft Design: A Conceptual Approach, 6th ed., p. 41 and Eq. 6.15",
        ranges: &[],
        extrapolation: "none; the source states no numeric range",
        validation: &["acd-core/src/mission.rs (propeller loiter hand-calc test)"],
    },
    MethodEntry {
        id: "weight_fitted_airliner",
        name: "Fitted empty weight, jet airliner",
        citation: "AVIDES least-squares fit of data/aircraft (61 aircraft, rms 7.4 percent)",
        ranges: &[Range {
            param: "w0_kg",
            unit: "kg",
            min: 15500.0,
            max: 396830.0,
            basis: Basis::Source,
        }],
        extrapolation: "the fit is extrapolated outside the takeoff masses of its sample",
        validation: &["acd-validation/tests/fitted_weights.rs"],
    },
    MethodEntry {
        id: "weight_fitted_trainer",
        name: "Fitted empty weight, jet trainer",
        citation: "AVIDES least-squares fit of data/aircraft (12 aircraft, rms 10.6 percent)",
        ranges: &[Range {
            param: "w0_kg",
            unit: "kg",
            min: 2982.0,
            max: 10722.0,
            basis: Basis::Source,
        }],
        extrapolation: "the fit is extrapolated outside the takeoff masses of its sample",
        validation: &["acd-validation/tests/fitted_weights.rs"],
    },
    MethodEntry {
        id: "weight_fitted_turboprop",
        name: "Fitted empty weight, single-engine turboprop",
        citation: "AVIDES least-squares fit of data/aircraft (46 aircraft, rms 14.3 percent)",
        ranges: &[Range {
            param: "w0_kg",
            unit: "kg",
            min: 1179.0,
            max: 11181.0,
            basis: Basis::Source,
        }],
        extrapolation: "the fit is extrapolated outside the takeoff masses of its sample",
        validation: &["acd-validation/tests/fitted_weights.rs"],
    },
    MethodEntry {
        id: TRANSPORT_BUILDUP,
        name: "Jet transport weight buildup",
        citation: "Torenbeek, Advanced Aircraft Design (2013), Eqs. 8.1-8.10",
        ranges: &[Range {
            param: "w0_kg",
            unit: "kg",
            min: 35245.0,
            max: 396830.0,
            basis: Basis::Source,
        }],
        extrapolation: "AVIDES has checked the buildup only over the takeoff masses of its validation sample",
        validation: &["acd-validation/tests/transport_buildup.rs"],
    },
    MethodEntry {
        id: ROTOR_KAPPA,
        name: "Rotor induced-power factor",
        citation: "Austin, Unmanned Aircraft Systems, Eq. 3.7 (typical 1.05 to 1.2)",
        ranges: &[Range {
            param: "induced_power_factor",
            unit: "-",
            min: 1.0,
            max: 2.0,
            basis: Basis::Guard,
        }],
        extrapolation: "values outside 1 to 2 are rejected when the project loads",
        validation: &["acd-rotor/src/rotorcraft.rs (induced_power_factor_scales_induced_power)"],
    },
    MethodEntry {
        id: PROP_BEMT,
        name: "Propeller blade-element-momentum analysis",
        citation: "Ning (2014), a simple solution method for the blade element momentum equations with guaranteed convergence",
        ranges: &[
            Range {
                param: "n_blades",
                unit: "-",
                min: 2.0,
                max: 2.0,
                basis: Basis::Validation,
            },
            Range {
                param: "reynolds_75",
                unit: "-",
                min: 2.6e4,
                max: 2.0e6,
                basis: Basis::Validation,
            },
            Range {
                param: "tip_mach",
                unit: "-",
                min: 0.079,
                max: 0.57,
                basis: Basis::Validation,
            },
        ],
        extrapolation: "results are computed and marked as extrapolations; no case lies between Re 8.6e4 and 1.2e6",
        validation: &["acd-prop/tests/validation.rs"],
    },
    MethodEntry {
        id: "prop_design_adkins_liebeck",
        name: "Propeller design: Adkins-Liebeck minimum induced loss",
        citation: "Adkins and Liebeck, Design of Optimum Propellers, J. Propulsion and Power 10(5), 1994",
        ranges: &[],
        extrapolation: "none; the finished blade is re-analysed with the blade-element-momentum method",
        validation: &["acd-prop/tests/prop.rs"],
    },
    MethodEntry {
        id: "prop_noise",
        name: "Propeller noise: tonal (Gutin, Lowson) and broadband (Brooks, Pope and Marcolini)",
        citation: "NASA RP-1218 (1989) for broadband self-noise",
        ranges: &[],
        extrapolation: "not compared with measured propeller noise; the broadband code reproduces the report's Table D2 calculation",
        validation: &["acd-prop/tests/broadband.rs"],
    },
];

/// The registry id of a constraint-analysis method.
pub fn constraint_id(m: Method) -> &'static str {
    match m {
        Method::Mattingly => "constraint_mattingly",
        Method::Torenbeek => "constraint_torenbeek",
        Method::Loftin => "constraint_loftin",
        Method::Raymer => "constraint_raymer",
        Method::Nicolai => "constraint_nicolai",
        Method::Roskam => "constraint_roskam",
    }
}

pub fn lookup(id: &str) -> Option<&'static MethodEntry> {
    REGISTRY.iter().find(|e| e.id == id)
}

/// An input outside a method's range.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Warning {
    pub method: &'static str,
    pub param: &'static str,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub citation: &'static str,
    pub message: String,
}

/// Compare `inputs` (parameter name, value) with the ranges of method `id`. Parameters the method
/// has no range for are ignored; an unknown id gives no warnings (the registry test catches it).
pub fn check_range(id: &str, inputs: &[(&str, f64)]) -> Vec<Warning> {
    let Some(e) = lookup(id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, v) in inputs {
        let Some(r) = e.ranges.iter().find(|r| r.param == *name) else {
            continue;
        };
        if v.is_nan() || *v < r.min || *v > r.max {
            let basis = match r.basis {
                Basis::Source => "range stated by the source",
                Basis::Guard => "range enforced by the implementation",
                Basis::Validation => "range covered by the validation cases",
            };
            out.push(Warning {
                method: e.id,
                param: r.param,
                value: *v,
                min: r.min,
                max: r.max,
                citation: e.citation,
                message: format!(
                    "{}: {} = {:.3} is outside {:.3} to {:.3} ({basis}; {}). {}.",
                    e.name, r.param, v, r.min, r.max, e.citation, e.extrapolation
                ),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_every_constraint_method_is_registered() {
        for (i, e) in REGISTRY.iter().enumerate() {
            assert!(REGISTRY[i + 1..].iter().all(|o| o.id != e.id), "{}", e.id);
            assert!(!e.citation.is_empty() && !e.extrapolation.is_empty());
        }
        for m in Method::ALL {
            assert!(lookup(constraint_id(m)).is_some(), "{m:?}");
        }
        for id in [GROUND_EFFECT, WAVE_DRAG, OSWALD, PROP_LOITER, ROTOR_KAPPA] {
            assert!(lookup(id).is_some(), "{id}");
        }
    }

    #[test]
    fn out_of_range_input_warns_with_the_citation() {
        let w = check_range(GROUND_EFFECT, &[("ground_effect_h_over_b", 0.4)]);
        assert_eq!(w.len(), 1);
        assert!(w[0].message.contains("Nicolai") && w[0].message.contains("0.250"));
        assert!(check_range(GROUND_EFFECT, &[("ground_effect_h_over_b", 0.1)]).is_empty());
        assert!(check_range(GROUND_EFFECT, &[("ground_effect_h_over_b", f64::NAN)]).len() == 1);
        assert!(check_range(WAVE_DRAG, &[("mach", 1.4)]).len() == 1);
        assert!(check_range(WAVE_DRAG, &[("mach", 0.8)]).is_empty());
        assert!(check_range("nope", &[("x", 1.0)]).is_empty());
    }

    #[test]
    fn solve_notes_carry_the_range_warning() {
        let base = include_str!("../../../examples/aero_buildup_fighter.toml");
        let ok = crate::project::Project::from_toml(base).unwrap();
        let n = crate::solve::solve(&ok).notes;
        // The fighter's Mach 1.2 condition is above the wave-drag guard; ground effect is not set.
        assert!(n.iter().any(|x| x.contains("Korn wave drag")), "{n:?}");
        assert!(n.iter().all(|x| !x.contains("Nicolai")), "{n:?}");
        let text = base.replace("[aero]", "[aero]\nground_effect_h_over_b = 0.4");
        let p = crate::project::Project::from_toml(&text).unwrap();
        let n = crate::solve::solve(&p).notes;
        assert!(
            n.iter()
                .any(|x| x.starts_with("Range warning") && x.contains("Nicolai")),
            "{n:?}"
        );
    }
}
