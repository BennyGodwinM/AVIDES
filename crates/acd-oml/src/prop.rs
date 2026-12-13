//! Engine, inlet, nacelle and propeller sizing.
//!
//! Engine envelopes are scaled from public data of real engines (F100, F404, F110 for afterburning
//! low-bypass turbofans; CFM56, CF6, GE90 for high-bypass): diameter proportional to the square
//! root of thrust. These are rules of thumb, not textbook equations. Propeller diameter is Raymer
//! Eq. 10.23 (metric form): `D = K_p P^0.25`, P in kW per engine.

use crate::inputs::*;

#[derive(Clone, Debug)]
pub struct EngineSpec {
    pub n: u32,
    pub mount: EngineMount,
    /// Largest external diameter of one engine installation (m): bare engine or nacelle.
    pub diameter: f64,
    /// Engine / nacelle length (m).
    pub length: f64,
    pub prop_diameter: Option<f64>,
    pub blades: u32,
    /// Inlet face area per engine (m2); 0 for propellers.
    pub inlet_area: f64,
    /// Airflow per engine (kg/s), 0 for propellers.
    pub airflow: f64,
    pub thrust_each: f64,
    pub power_each: f64,
    pub notes: Vec<String>,
}

/// Raymer Eq. 10.23 constant `K_p` (metric) by blade count: 2 blades 0.56, 3 blades 0.52, 4 or more 0.49.
pub fn raymer_kp(blades: u32) -> f64 {
    match blades {
        0..=2 => 0.56,
        3 => 0.52,
        _ => 0.49,
    }
}

/// Propeller diameter (m) from the shaft power of one propeller (kW): Raymer Eq. 10.23, `D = K_p P^0.25`.
/// A rule of thumb fitted to existing propellers, not a design optimum.
pub fn raymer_diameter(power_kw: f64, blades: u32) -> f64 {
    raymer_kp(blades) * power_kw.max(0.0).powf(0.25)
}

pub fn size(inp: &OmlInputs, wing_semispan: f64) -> EngineSpec {
    let n = inp.n_engines().max(1);
    let mut notes = Vec::new();
    let default_mount = |jet: bool| -> EngineMount {
        match inp.class {
            AircraftClass::JetFighter => EngineMount::Buried,
            AircraftClass::JetTrainer => EngineMount::Buried,
            AircraftClass::JetTransport => {
                if inp.w0 < 30_000.0 {
                    EngineMount::AftFuselage
                } else {
                    EngineMount::WingPods
                }
            }
            AircraftClass::MilCargoBomber => EngineMount::WingPods,
            AircraftClass::TwinTurboprop => EngineMount::WingTractor,
            AircraftClass::GaTwin => EngineMount::WingTractor,
            _ => {
                if jet {
                    EngineMount::AftFuselage
                } else {
                    EngineMount::Nose
                }
            }
        }
    };
    match inp.propulsion {
        PropKind::Jet {
            thrust,
            high_bypass,
            afterburner,
        } => {
            let t = thrust / n as f64;
            let mount = inp.overrides.engine_mount.unwrap_or(default_mount(true));
            let (d, l, airflow) = if high_bypass {
                let fan = 0.0048 * t.sqrt();
                // Nacelle 1.18 fan diameters, 2.6 fan diameters long (CFM56, CF6, GE90).
                // Airflow from a typical specific thrust of ~ 150 N s/kg at takeoff static.
                notes.push(format!(
                    "High-bypass fan {fan:.2} m (0.0048 sqrt(T), CFM56/CF6/GE90 data)."
                ));
                (1.18 * fan, 2.6 * fan, t / 150.0)
            } else if afterburner {
                let d = 0.0033 * t.sqrt();
                notes.push(format!(
                    "Afterburning turbofan {d:.2} m diameter (0.0033 sqrt(T), F100/F110/F404)."
                ));
                (d, 4.3 * d, t / 1100.0)
            } else {
                let d = 0.0041 * t.sqrt();
                notes.push(format!(
                    "Dry turbofan/turbojet {d:.2} m diameter (0.0041 sqrt(T))."
                ));
                (d, 3.6 * d, t / 700.0)
            };
            // Inlet face area from airflow at face Mach about 0.5 (rho 1.1, V 165 m/s).
            let inlet = if high_bypass {
                std::f64::consts::PI / 4.0 * (d / 1.18).powi(2) * 0.8
            } else {
                airflow / 180.0
            };
            EngineSpec {
                n,
                mount,
                diameter: d,
                length: l,
                prop_diameter: None,
                blades: 0,
                inlet_area: inlet,
                airflow,
                thrust_each: t,
                power_each: 0.0,
                notes,
            }
        }
        PropKind::Prop { power, blades } => {
            let p_each = power / n as f64;
            let mount = inp.overrides.engine_mount.unwrap_or(default_mount(false));
            let blades = blades.max(2);
            let kp = raymer_kp(blades);
            let kw = p_each / 1000.0;
            let mut dp = raymer_diameter(kw, blades);
            // Wing-mounted propellers must clear the fuselage and each other (tip gap 0.2 m).
            let max_dp = (wing_semispan * 0.5).max(0.3);
            if matches!(mount, EngineMount::WingTractor) && dp > max_dp {
                dp = max_dp;
                notes.push(
                    "Propeller limited by wing semi-span; use more blades or a larger wing.".into(),
                );
            }
            notes.push(format!(
                "Propeller {dp:.2} m ({blades} blades): Raymer Eq. 10.23, K_p {kp}, {kw:.0} kW per engine."
            ));
            let nac_d = (0.18 * dp).max(0.35);
            let l = (0.55 * dp).max(1.2) + 0.4;
            EngineSpec {
                n,
                mount,
                diameter: nac_d,
                length: l,
                prop_diameter: Some(dp),
                blades,
                inlet_area: 0.0,
                airflow: 0.0,
                thrust_each: 0.0,
                power_each: p_each,
                notes,
            }
        }
    }
}
