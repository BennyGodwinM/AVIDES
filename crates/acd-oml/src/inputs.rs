//! Inputs to the layout: aircraft class, sizing results, and optional designer overrides.

use acd_core::atmosphere::{isa, G0};
use acd_core::layout::{LayoutKind, LiftSystem};
use acd_core::mission::Segment;
use acd_core::project::Project;
use acd_core::propulsion::Propulsion;
use acd_core::solve::Solution;
use serde::{Deserialize, Serialize};

/// Aircraft class: selects the statistical tables of Raymer ch. 4 to 6 and 11.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AircraftClass {
    Sailplane,
    Homebuilt,
    GaSingle,
    GaTwin,
    Agricultural,
    TwinTurboprop,
    FlyingBoat,
    JetTrainer,
    JetFighter,
    MilCargoBomber,
    JetTransport,
    UavTactical,
    UavMale,
    UavHale,
}

/// Raymer Table 6.3 `Length = a W0^C` (SI: kg -> m).
const FUSE_LEN: [(AircraftClass, f64, f64); 14] = [
    (AircraftClass::Sailplane, 0.383, 0.48),
    (AircraftClass::Homebuilt, 1.35, 0.23),
    (AircraftClass::GaSingle, 1.6, 0.23),
    (AircraftClass::GaTwin, 0.366, 0.42),
    (AircraftClass::Agricultural, 1.48, 0.23),
    (AircraftClass::TwinTurboprop, 0.169, 0.51),
    (AircraftClass::FlyingBoat, 0.439, 0.40),
    (AircraftClass::JetTrainer, 0.333, 0.41),
    (AircraftClass::JetFighter, 0.389, 0.39),
    (AircraftClass::MilCargoBomber, 0.104, 0.50),
    (AircraftClass::JetTransport, 0.287, 0.43),
    // UAVs have no row in the table; the single-engine general-aviation line is the nearest.
    (AircraftClass::UavTactical, 1.6, 0.23),
    (AircraftClass::UavMale, 1.6, 0.23),
    (AircraftClass::UavHale, 1.6, 0.23),
];

impl AircraftClass {
    pub const ALL: [AircraftClass; 14] = [
        AircraftClass::Sailplane,
        AircraftClass::Homebuilt,
        AircraftClass::GaSingle,
        AircraftClass::GaTwin,
        AircraftClass::Agricultural,
        AircraftClass::TwinTurboprop,
        AircraftClass::FlyingBoat,
        AircraftClass::JetTrainer,
        AircraftClass::JetFighter,
        AircraftClass::MilCargoBomber,
        AircraftClass::JetTransport,
        AircraftClass::UavTactical,
        AircraftClass::UavMale,
        AircraftClass::UavHale,
    ];
    pub fn label(self) -> &'static str {
        match self {
            AircraftClass::Sailplane => "Sailplane",
            AircraftClass::Homebuilt => "Homebuilt",
            AircraftClass::GaSingle => "General aviation, single engine",
            AircraftClass::GaTwin => "General aviation, twin engine",
            AircraftClass::Agricultural => "Agricultural",
            AircraftClass::TwinTurboprop => "Twin turboprop",
            AircraftClass::FlyingBoat => "Flying boat",
            AircraftClass::JetTrainer => "Jet trainer",
            AircraftClass::JetFighter => "Jet fighter",
            AircraftClass::MilCargoBomber => "Military cargo / bomber",
            AircraftClass::JetTransport => "Jet transport",
            AircraftClass::UavTactical => "UAS, tactical",
            AircraftClass::UavMale => "UAS, MALE",
            AircraftClass::UavHale => "UAS, HALE",
        }
    }
    /// Fuselage length statistics (Raymer Table 6.3): `a`, `C`.
    pub fn fuselage_length_fit(self) -> (f64, f64) {
        let r = FUSE_LEN.iter().find(|r| r.0 == self).unwrap();
        (r.1, r.2)
    }
    /// Tail volume coefficients (Raymer Table 6.4): horizontal, vertical.
    pub fn tail_volume(self) -> (f64, f64) {
        match self {
            AircraftClass::Sailplane => (0.50, 0.02),
            AircraftClass::Homebuilt => (0.50, 0.04),
            AircraftClass::GaSingle => (0.70, 0.04),
            AircraftClass::GaTwin => (0.80, 0.07),
            AircraftClass::Agricultural => (0.50, 0.04),
            AircraftClass::TwinTurboprop => (0.90, 0.08),
            AircraftClass::FlyingBoat => (0.70, 0.06),
            AircraftClass::JetTrainer => (0.70, 0.06),
            AircraftClass::JetFighter => (0.40, 0.09),
            AircraftClass::MilCargoBomber => (1.00, 0.08),
            AircraftClass::JetTransport => (1.00, 0.09),
            AircraftClass::UavTactical => (0.60, 0.04),
            AircraftClass::UavMale => (0.70, 0.05),
            AircraftClass::UavHale => (0.70, 0.04),
        }
    }
    /// Typical wing aspect ratio when the designer gives none (round numbers from typical
    /// aircraft of each class; Raymer Table 4.1 and Roskam Part II).
    pub fn aspect_ratio(self) -> f64 {
        match self {
            AircraftClass::Sailplane => 25.0,
            AircraftClass::Homebuilt => 7.0,
            AircraftClass::GaSingle => 7.5,
            AircraftClass::GaTwin => 7.8,
            AircraftClass::Agricultural => 7.0,
            AircraftClass::TwinTurboprop => 9.5,
            AircraftClass::FlyingBoat => 8.0,
            AircraftClass::JetTrainer => 6.0,
            AircraftClass::JetFighter => 3.5,
            AircraftClass::MilCargoBomber => 8.0,
            AircraftClass::JetTransport => 9.0,
            AircraftClass::UavTactical => 9.0,
            AircraftClass::UavMale => 18.0,
            AircraftClass::UavHale => 25.0,
        }
    }
    /// Target fuselage fineness ratio (length / equivalent diameter).
    pub fn fineness(self) -> f64 {
        match self {
            AircraftClass::JetFighter => 9.0,
            AircraftClass::JetTrainer => 7.5,
            AircraftClass::JetTransport | AircraftClass::MilCargoBomber => 9.5,
            AircraftClass::TwinTurboprop => 8.5,
            AircraftClass::Sailplane => 9.0,
            AircraftClass::UavMale | AircraftClass::UavHale => 9.0,
            AircraftClass::UavTactical => 8.0,
            _ => 6.5,
        }
    }
    pub fn is_fighter_like(self) -> bool {
        matches!(self, AircraftClass::JetFighter | AircraftClass::JetTrainer)
    }
    pub fn is_uav(self) -> bool {
        matches!(
            self,
            AircraftClass::UavTactical | AircraftClass::UavMale | AircraftClass::UavHale
        )
    }
    /// Tire statistics (Raymer Table 11.1, metric): (A_d, B_d, A_w, B_w) for diameter and width in cm
    /// from weight on one main wheel in kg.
    pub fn tire_fit(self) -> (f64, f64, f64, f64) {
        match self {
            AircraftClass::JetFighter | AircraftClass::JetTrainer => (5.1, 0.302, 0.36, 0.467),
            AircraftClass::JetTransport | AircraftClass::MilCargoBomber => {
                (5.3, 0.315, 0.39, 0.480)
            }
            AircraftClass::GaTwin | AircraftClass::TwinTurboprop => (8.3, 0.251, 3.5, 0.216),
            _ => (5.1, 0.349, 2.3, 0.312),
        }
    }
    /// Safe default for a design with no class given.
    pub fn infer(mach: f64, jet: bool, w0: f64) -> AircraftClass {
        if jet {
            if mach >= 0.95 {
                AircraftClass::JetFighter
            } else if w0 > 20_000.0 {
                AircraftClass::JetTransport
            } else {
                AircraftClass::JetTrainer
            }
        } else if w0 > 8_000.0 {
            AircraftClass::TwinTurboprop
        } else if w0 > 1_800.0 {
            AircraftClass::GaTwin
        } else {
            AircraftClass::GaSingle
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WingPos {
    High,
    Mid,
    Low,
    /// Upper side of the fuselage, wing root blended into the top (between high and parasol).
    Shoulder,
    /// Wing carried above the fuselage on a pylon or struts.
    Parasol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TailKind {
    Conventional,
    TTail,
    VTail,
    /// Horizontal tail part-way up the fin.
    Cruciform,
    /// Twin vertical tails on the horizontal tail (H-tail) or on booms.
    #[serde(alias = "h_tail")]
    TwinFin,
    /// No horizontal tail (flying wing, canard and tandem layouts supply their own).
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineMount {
    /// Engine inside the fuselage, inlet on the nose, chin or cheeks.
    Buried,
    /// Under-wing nacelles.
    WingPods,
    /// Pods on the aft fuselage.
    AftFuselage,
    /// Tractor propeller on the nose.
    Nose,
    /// Tractor propellers on the wing leading edge.
    WingTractor,
    /// Pusher propeller at the tail.
    Pusher,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    Jet {
        /// Total sea-level static thrust (N).
        thrust: f64,
        high_bypass: bool,
        afterburner: bool,
    },
    Prop {
        /// Total installed shaft power (W).
        power: f64,
        blades: u32,
    },
}

/// Every field is optional: what is left out is chosen by the class tables.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Overrides {
    pub class: Option<AircraftClass>,
    pub aspect_ratio: Option<f64>,
    pub taper: Option<f64>,
    /// Quarter-chord sweep (deg).
    pub sweep_deg: Option<f64>,
    /// Mean thickness ratio.
    pub tc: Option<f64>,
    pub twist_deg: Option<f64>,
    pub dihedral_deg: Option<f64>,
    pub wing_position: Option<WingPos>,
    pub tail: Option<TailKind>,
    pub engine_mount: Option<EngineMount>,
    pub n_engines: Option<u32>,
    pub fuselage_length: Option<f64>,
    pub fineness: Option<f64>,
    pub static_margin: Option<f64>,
    pub crew: Option<u32>,
    pub passengers: Option<u32>,
    /// Payload bulk density for the payload bay (kg/m3).
    pub payload_density: Option<f64>,
    pub horizontal_tail_volume: Option<f64>,
    pub vertical_tail_volume: Option<f64>,
    pub n_vertical_tails: Option<u32>,
    /// Apply area-rule waisting to the fuselage (default: on for design Mach >= 0.95).
    pub area_rule: Option<bool>,
    /// Canard / front-wing share of the total area for lifting canard and tandem layouts.
    pub front_area_fraction: Option<f64>,
    /// Number of lift rotors (lift-plus-cruise) or tilt rotors.
    pub n_rotors: Option<u32>,
    /// Gear: tricycle (default) or taildragger.
    pub taildragger: Option<bool>,
    /// Propeller file (`prop.toml`, `acd prop` format) whose blades replace the flat rotor disks
    /// of propeller and tilt rotors in the mesh. `acd oml` resolves it relative to the project
    /// file; the library does not read it (pass a `blades::BladeSet` to `Design::set_propeller`).
    pub propeller: Option<String>,
    /// Rotorcraft data (`[oml.rotorcraft]`, the `acd rotor` project format). When present the rotor
    /// counts, radii, roles, tilt range and positions come from it (`rotors.rs`).
    pub rotorcraft: Option<acd_core::rotorcraft::VtolProject>,
    /// Weapons / stores / external tanks are not modelled; reserved so project files stay stable.
    pub notes: Option<String>,
}

impl Overrides {
    /// Read the project's optional `[oml]` table; an absent table gives all defaults.
    pub fn from_project(p: &Project) -> Result<Overrides, String> {
        match &p.oml {
            None => Ok(Overrides::default()),
            Some(v) => v
                .clone()
                .try_into::<Overrides>()
                .map_err(|e| format!("[oml]: {}", e.message())),
        }
    }
}

impl std::str::FromStr for AircraftClass {
    type Err = String;
    /// Accepts the snake_case id (`jet_fighter`) or the same with dashes (`jet-fighter`).
    fn from_str(s: &str) -> Result<Self, String> {
        let id = s.trim().to_lowercase().replace('-', "_");
        serde_json::from_value(serde_json::Value::String(id.clone())).map_err(|_| {
            let ids: Vec<String> = AircraftClass::ALL
                .iter()
                .filter_map(|c| serde_json::to_value(c).ok()?.as_str().map(String::from))
                .collect();
            format!(
                "unknown aircraft class `{id}` (expected one of: {})",
                ids.join(", ")
            )
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OmlInputs {
    pub name: String,
    pub class: AircraftClass,
    pub layout: LayoutKind,
    pub lift_system: LiftSystem,
    /// Takeoff mass (kg).
    pub w0: f64,
    pub empty_mass: f64,
    pub fuel_mass: f64,
    pub payload_mass: f64,
    /// Wing structural mass from sizing (kg).
    pub wing_mass: f64,
    pub engine_mass: f64,
    pub lift_system_mass: f64,
    pub wing_area: f64,
    /// Cruise Mach number for sweep and thickness selection.
    pub mach: f64,
    /// Highest Mach number in the constraints (supersonic dash etc.).
    pub mach_max: f64,
    pub cruise_cl: f64,
    pub cl_max: f64,
    pub propulsion: PropKind,
    /// Rotor / fan disk loading T/A (N/m2) for lift systems.
    pub disk_loading: f64,
    pub overrides: Overrides,
    /// Builder components (`[configuration]`); when present they replace the automatic geometry.
    pub configuration: Option<crate::config::Configuration>,
}

impl OmlInputs {
    pub fn n_engines(&self) -> u32 {
        self.overrides.n_engines.unwrap_or(match self.propulsion {
            PropKind::Jet { thrust, .. } => {
                if thrust > 600_000.0 && self.class == AircraftClass::JetTransport {
                    4
                } else if thrust > 250_000.0 || self.class == AircraftClass::JetTransport {
                    2
                } else if self.class == AircraftClass::JetFighter && thrust > 150_000.0 {
                    2
                } else {
                    1
                }
            }
            PropKind::Prop { power, .. } => {
                if power > 6.0e6 {
                    4
                } else if power > 1.0e6 {
                    2
                } else {
                    1
                }
            }
        })
    }

    /// Build from a project and its solved design point. `None` if no feasible design exists.
    pub fn from_solution(p: &Project, sol: &Solution, overrides: Overrides) -> Option<OmlInputs> {
        let d = sol.design.as_ref()?;
        let mut mach: f64 = 0.0;
        let mut mach_max: f64 = 0.0;
        for s in &p.mission {
            if let Segment::Cruise {
                mach: m,
                speed,
                altitude,
                ..
            } = s
            {
                let mm = m.unwrap_or_else(|| {
                    speed
                        .map(|v| v.0 / isa(altitude.0).sound_speed)
                        .unwrap_or(0.0)
                });
                mach = mach.max(mm);
            }
        }
        for c in &p.constraints {
            let v = serde_json::to_value(&c.kind).unwrap_or_default();
            let alt = v.get("altitude").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let m = v.get("mach").and_then(|x| x.as_f64()).or_else(|| {
                v.get("speed")
                    .and_then(|x| x.as_f64())
                    .map(|s| s / isa(alt).sound_speed)
            });
            if let Some(m) = m {
                mach_max = mach_max.max(m);
            }
        }
        if mach <= 0.0 {
            mach = mach_max.min(0.8).max(0.15);
        }
        mach_max = mach_max.max(mach);
        let jet = !matches!(p.propulsion, Propulsion::Propeller { .. });
        let propulsion = if jet {
            PropKind::Jet {
                thrust: d.installed,
                high_bypass: matches!(p.propulsion, Propulsion::HighBypass { .. }),
                afterburner: matches!(
                    p.propulsion,
                    Propulsion::LowBypassMax { .. }
                        | Propulsion::Turbojet {
                            military: false,
                            ..
                        }
                ),
            }
        } else {
            PropKind::Prop {
                power: d.installed,
                blades: 3,
            }
        };
        let r = p.resolve();
        let w0 = d.sized.w0;
        let class = overrides
            .class
            .unwrap_or_else(|| AircraftClass::infer(mach_max, jet, w0));
        let ws = w0 * G0 / d.wing_area;
        let q_cr = 0.5 * 0.4 * (mach * 295.0).powi(2); // rough cruise q near 11 km (rho 0.36)
        let cruise_cl = (0.97 * ws / q_cr.max(1.0)).clamp(0.05, 1.2);
        Some(OmlInputs {
            name: p.name.clone(),
            class,
            layout: p.layout.kind,
            lift_system: p.layout.lift_system,
            w0,
            empty_mass: d.sized.empty,
            fuel_mass: d.sized.fuel,
            payload_mass: d.sized.payload,
            wing_mass: d.sized.wing,
            engine_mass: d.sized.engine,
            lift_system_mass: d.sized.lift_system,
            wing_area: d.wing_area,
            mach,
            mach_max,
            cruise_cl,
            cl_max: r.aero.cl_max_clean,
            propulsion,
            disk_loading: p
                .layout
                .lift
                .disk_loading
                .unwrap_or(acd_core::layout::DEFAULT_DISK_LOADING),
            overrides,
            configuration: crate::config::Configuration::from_project(p).ok().flatten(),
        })
    }
}
