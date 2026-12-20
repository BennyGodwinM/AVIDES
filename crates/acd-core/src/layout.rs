//! Fixed-wing configuration layouts and V/STOL lift-system variants.
//!
//! A [`Layout`] is data: a [`LayoutKind`] (airframe arrangement) plus a [`LiftSystem`], with
//! optional per-field overrides. [`Layout::resolve`] turns it into a [`ResolvedLayout`] holding
//! explicit multipliers applied to the user's *conventional-layout* baseline:
//!
//! * aero: `CD0`, `K1` (Oswald/induced drag), `CLmax` clean / takeoff / landing (trim loss included),
//! * weights: tail removed (`fixed_fraction_factor`), wing structure (`wing_mass_factor`),
//!   whole-airframe factor for the statistical models (`empty_weight_factor`), plus an additive
//!   lift-system mass fraction of `W0`,
//! * extra constraints: STOL ground-roll limits and the VTOL hover requirement.
//!
//! Provenance of each number is one of:
//! * **Sourced / derived**: taken from, or computed from, a table in the books (cited per item);
//! * **Placeholder**: no number was found in the books that could be read, so the value is an
//!   editable engineering placeholder. Override it in the project file (`[layout]` table).
//!
//! Books used: Torenbeek, *Advanced Aircraft Design* (2013), Ch. 4 (Sec. 4.3 induced drag of
//! foreplane/tandem combinations, Sec. 4.6.1 wetted area), Ch. 5 (Sec. 5.1 flying wings,
//! Table 5.2 AWA/BWB/DWB comparison, Sec. 5.5.3), Ch. 6 (Sec. 6.4 canards, 6.6 joined wing,
//! 6.7 twin fuselage). Raymer ch. 4-6 and Roskam Part II could not be read in full through the
//! Drive connector (text limited to the first pages), so no coefficient was taken from them.
#![allow(clippy::neg_cmp_op_on_partial_ord)] // `!(x > y)` is deliberate: NaN must fail.

use crate::atmosphere::{isa, G0};
use crate::constraints::{Aero, Boundary, Constraint, ConstraintKind};
use crate::propulsion::Propulsion;
use crate::units::Qty;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum LayoutKind {
    #[default]
    Conventional,
    Canard,
    TandemWing,
    JoinedWing,
    BoxWing,
    FlyingWing,
    BlendedWingBody,
    TwinBoom,
    /// Canard (foreplane) plus an aft tail.
    ThreeSurface,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum LiftSystem {
    #[default]
    None,
    /// Short takeoff and landing through powered / blown high lift.
    Stol,
    /// Separate lift rotors/fans for hover plus a cruise propulsor.
    LiftPlusCruise,
    /// Tilting rotors or propellers shared between hover and cruise.
    Tiltrotor,
    /// Vectored-thrust jet (Harrier-type), shared engine.
    VectoredThrust,
}

impl LayoutKind {
    pub fn all() -> &'static [LayoutKind] {
        use LayoutKind::*;
        &[
            Conventional,
            Canard,
            TandemWing,
            JoinedWing,
            BoxWing,
            FlyingWing,
            BlendedWingBody,
            TwinBoom,
            ThreeSurface,
        ]
    }
    pub fn label(self) -> &'static str {
        match self {
            LayoutKind::Conventional => "Conventional (wing + aft tail)",
            LayoutKind::Canard => "Canard",
            LayoutKind::TandemWing => "Tandem wing",
            LayoutKind::JoinedWing => "Joined wing (diamond)",
            LayoutKind::BoxWing => "Box wing (closed biplane)",
            LayoutKind::FlyingWing => "Flying wing / tailless",
            LayoutKind::BlendedWingBody => "Blended wing body",
            LayoutKind::TwinBoom => "Twin boom",
            LayoutKind::ThreeSurface => "Three-surface (canard + aft tail)",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            LayoutKind::Conventional => "Baseline. All factors are 1.0: the project's aero and mass inputs are used as given.",
            LayoutKind::Canard => "Foreplane carries positive lift: slightly higher induced drag and a trim-limited CLmax; tail mass removed, foreplane added. Mostly placeholders (qualitative in Torenbeek Sec. 6.4).",
            LayoutKind::TandemWing => "Two lifting surfaces in tandem. Trimmed clean CLmax +5.5% (Torenbeek Sec. 6.6, joined wing: +4 to 7%), less effective flaps, lower induced drag by biplane effect (placeholder).",
            LayoutKind::JoinedWing => "Fore and aft wings joined at or inboard of the tips into a diamond. Induced drag 7% lower (tip-jointed span efficiency 1.05 to 1.10, Torenbeek Sec. 6.6), wing primary structure 20% lighter (low end of the reported 20 to 35%), trimmed CLmax +5.5%. CD0 and fixed mass are placeholders.",
            LayoutKind::BoxWing => "Two wings joined by tip fins into a closed box. Induced drag cut to 1/1.46 (Torenbeek Fig. 6.1 theoretical optimum), more wetted area and a heavier structure (placeholders), no conventional tail.",
            LayoutKind::FlyingWing => "No fuselage or tail. CD0 and K1 derived from Torenbeek Table 5.2 (all-wing aircraft vs discrete wing and body); reduced CLmax with trim; lower structure fraction (placeholders).",
            LayoutKind::BlendedWingBody => "Lifting centre body. CD0 and K1 derived from Torenbeek Table 5.2 (blended wing body vs discrete wing and body); trim-limited CLmax; placeholders for mass factors.",
            LayoutKind::TwinBoom => "Booms carry the tail: extra wetted area and structure (placeholders), conventional lift behaviour.",
            LayoutKind::ThreeSurface => "Foreplane and aft tail both trim the wing. In theory the lowest trim drag (Raymer Ch. 4, Torenbeek Sec. 6.4), but the third surface adds weight and interference drag and the canard must stall first, so CLmax is trim-limited. No numeric deltas are published: all values are placeholders.",
        }
    }
    pub fn sources(self) -> &'static str {
        match self {
            LayoutKind::Conventional => "baseline",
            LayoutKind::Canard => "Torenbeek 2013 Sec. 4.3 (Fig. 4.7), Sec. 6.4.1 (qualitative); numbers are placeholders",
            LayoutKind::TandemWing => "Torenbeek 2013 Sec. 6.6 (CLmax +4 to 7%, flaps less effective), Sec. 4.3; other numbers placeholders",
            LayoutKind::JoinedWing => "Torenbeek 2013 Sec. 6.6 and 6.6.1 (span efficiency 1.05 to 1.10, structure savings 20 to 35%, CLmax +4 to 7%); CD0 and fixed mass placeholders",
            LayoutKind::BoxWing => "Torenbeek 2013 Fig. 6.1 (box wing span efficiency factor 1.46, theoretical optimum lift distribution); CD0, CLmax and mass factors placeholders",
            LayoutKind::FlyingWing => "Torenbeek 2013 Table 5.2 and Sec. 5.1, 4.6.1 (derived CD0/K1); mass and CLmax factors placeholders",
            LayoutKind::BlendedWingBody => "Torenbeek 2013 Table 5.2 and Sec. 5.5.3 (derived CD0/K1); mass and CLmax factors placeholders",
            LayoutKind::TwinBoom => "placeholders (no book values read)",
            LayoutKind::ThreeSurface => "Direction only: Raymer 6th ed. Ch. 4 (three-surface layout, minimum trim drag in theory, added weight and interference), Torenbeek 2013 Sec. 6.4.1 (foreplane must stall first), Ch. 4 Fig. 4.7; every number is a placeholder",
        }
    }
}

impl LiftSystem {
    pub fn all() -> &'static [LiftSystem] {
        use LiftSystem::*;
        &[None, Stol, LiftPlusCruise, Tiltrotor, VectoredThrust]
    }
    pub fn label(self) -> &'static str {
        match self {
            LiftSystem::None => "None (conventional takeoff and landing)",
            LiftSystem::Stol => "STOL (powered / blown high lift)",
            LiftSystem::LiftPlusCruise => "VTOL lift + cruise (separate lift rotors)",
            LiftSystem::Tiltrotor => "VTOL tiltrotor / tilt-prop",
            LiftSystem::VectoredThrust => "V/STOL vectored thrust",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            LiftSystem::None => "No lift-system effects.",
            LiftSystem::Stol => "Raises takeoff/landing CLmax, adds drag and mass, and adds takeoff and landing ground-roll limits (stol_distance). All values are placeholders.",
            LiftSystem::LiftPlusCruise => "Hover from dedicated lift units sized by momentum theory (disk_loading, figure_of_merit, hover_margin); adds a lift-unit mass fraction and parasite drag. Placeholders.",
            LiftSystem::Tiltrotor => "Installed power must cover hover: power loading from momentum theory (disk_loading, figure_of_merit, hover_margin); tilt hardware mass and drag are placeholders.",
            LiftSystem::VectoredThrust => "Installed thrust must exceed weight by hover_margin; nozzle and reaction-control mass is a placeholder.",
        }
    }
}

/// Explicit deltas applied on top of the conventional baseline. All factors default to 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Deltas {
    pub cd0_factor: f64,
    pub k1_factor: f64,
    pub cl_max_clean_factor: f64,
    pub cl_max_takeoff_factor: f64,
    pub cl_max_landing_factor: f64,
    /// Additive CD0 (lift-system pods, booms, nacelles).
    pub delta_cd0: f64,
    /// Multiplies `fixed_fraction` (simple model); below 1 when the tail/fuselage is removed.
    pub fixed_fraction_factor: f64,
    /// Multiplies `wing_mass_per_area` (simple model).
    pub wing_mass_factor: f64,
    /// Multiplies the statistical empty-weight fraction (Raymer / Roskam models).
    pub empty_weight_factor: f64,
}

impl Default for Deltas {
    fn default() -> Self {
        Deltas {
            cd0_factor: 1.0,
            k1_factor: 1.0,
            cl_max_clean_factor: 1.0,
            cl_max_takeoff_factor: 1.0,
            cl_max_landing_factor: 1.0,
            delta_cd0: 0.0,
            fixed_fraction_factor: 1.0,
            wing_mass_factor: 1.0,
            empty_weight_factor: 1.0,
        }
    }
}

impl LayoutKind {
    /// Default deltas of the airframe arrangement (see module docs for provenance).
    pub fn deltas(self) -> Deltas {
        let one = Deltas::default();
        match self {
            LayoutKind::Conventional => one,
            // Placeholders; direction from Torenbeek Sec. 4.3 (foreplane induced-drag penalty) and 6.4.1
            // (flaps behind the CG need foreplane lift to trim, foreplane must stall first).
            LayoutKind::Canard => Deltas {
                k1_factor: 1.05,
                cl_max_clean_factor: 0.95,
                cl_max_takeoff_factor: 0.97,
                cl_max_landing_factor: 0.97,
                fixed_fraction_factor: 0.98,
                ..one
            },
            // Clean CLmax: Torenbeek Sec. 6.6 (joined wing, trimmed CLmax 4 to 7% above conventional; midpoint).
            // Flap effectiveness lower (same section). Remaining entries are placeholders.
            LayoutKind::TandemWing => Deltas {
                cd0_factor: 1.03,
                k1_factor: 0.95,
                cl_max_clean_factor: 1.055,
                cl_max_takeoff_factor: 0.98,
                cl_max_landing_factor: 0.98,
                fixed_fraction_factor: 0.97,
                wing_mass_factor: 1.05,
                ..one
            },
            // K1: tip-jointed span efficiency ratio 1.075 (midpoint of 1.05 to 1.10, Sec. 6.6) gives 1/1.075.
            // Wing mass: Sec. 6.6.1 reports 20 to 35% primary-structure savings; the conservative end is used.
            // Clean CLmax as for the tandem wing (Sec. 6.6). Remaining entries are placeholders.
            LayoutKind::JoinedWing => Deltas {
                cd0_factor: 1.03,
                k1_factor: 0.93,
                cl_max_clean_factor: 1.055,
                cl_max_takeoff_factor: 0.98,
                cl_max_landing_factor: 0.98,
                fixed_fraction_factor: 0.97,
                wing_mass_factor: 0.80,
                ..one
            },
            // K1 = 1/1.46 from Torenbeek Fig. 6.1 (box wing, theoretical optimum lift distribution).
            // Extra wetted area and structure, and the missing conventional tail, are placeholders.
            LayoutKind::BoxWing => Deltas {
                cd0_factor: 1.08,
                k1_factor: 0.685,
                cl_max_clean_factor: 1.0,
                cl_max_takeoff_factor: 0.98,
                cl_max_landing_factor: 0.98,
                fixed_fraction_factor: 0.95,
                wing_mass_factor: 1.10,
                ..one
            },
            // CD0 and K1 derived from Torenbeek Table 5.2 (see `table_5_2_derived`). Others placeholders.
            LayoutKind::FlyingWing => Deltas {
                cd0_factor: 0.41,
                k1_factor: 1.57,
                cl_max_clean_factor: 0.90,
                cl_max_takeoff_factor: 0.80,
                cl_max_landing_factor: 0.80,
                fixed_fraction_factor: 0.80,
                wing_mass_factor: 0.90,
                empty_weight_factor: 0.93,
                ..one
            },
            LayoutKind::BlendedWingBody => Deltas {
                cd0_factor: 0.47,
                k1_factor: 1.32,
                cl_max_clean_factor: 0.90,
                cl_max_takeoff_factor: 0.85,
                cl_max_landing_factor: 0.85,
                fixed_fraction_factor: 0.85,
                wing_mass_factor: 1.0,
                empty_weight_factor: 0.97,
                ..one
            },
            LayoutKind::TwinBoom => Deltas {
                cd0_factor: 1.06,
                fixed_fraction_factor: 1.04,
                empty_weight_factor: 1.02,
                ..one
            },
            // Placeholders. Direction: lower trim drag in theory (K1 down a little), a third surface adds
            // wetted area and weight (CD0, fixed fraction up), and the canard stalls first (CLmax down).
            LayoutKind::ThreeSurface => Deltas {
                cd0_factor: 1.02,
                k1_factor: 0.98,
                cl_max_clean_factor: 0.97,
                cl_max_takeoff_factor: 0.98,
                cl_max_landing_factor: 0.98,
                fixed_fraction_factor: 1.02,
                ..one
            },
        }
    }
}

/// Wing mass multiplier for the vertical wing position named in the project's `[oml]` table
/// (`wing_position`). A high wing is "structurally about 20% heavier than a low wing" (Sadraey,
/// Aircraft Design: A Systems Engineering Approach, Sec. 5.3.1); a shoulder wing is treated as a
/// high wing, and a parasol wing is at least that heavy (Sec. 5.3.4: struts, more drag), so it takes
/// the same 1.2 as a lower bound. Low and mid wing, and no explicit position, keep 1.0 (the
/// conventional baseline). The 20 % is a single flat statement in one book: edit it with the
/// `wing_mass_factor` override of `[layout]`, which wins over this.
pub fn wing_position_mass_factor(oml: Option<&toml::Value>) -> f64 {
    match oml
        .and_then(|o| o.get("wing_position"))
        .and_then(|v| v.as_str())
    {
        Some("high" | "shoulder" | "parasol") => 1.2,
        _ => 1.0,
    }
}

/// CD0 and K1 of a concept relative to the discrete wing-and-body design, from Torenbeek Table 5.2
/// (Mach 0.85 at 35,000 ft): with `CL*` and `(L/D)max` of the table, `CD0 = CL*/(2 (L/D)max)` and
/// `K = CD0/CL*^2`. Returns `(cd0_ratio, k_ratio)`.
pub fn table_5_2_derived(cl_star: f64, ld_max: f64) -> (f64, f64) {
    let (cl0, ld0) = (0.47, 20.6); // discrete wing and body
    let cd0 = |cl: f64, ld: f64| cl / (2.0 * ld);
    let k = |cl: f64, ld: f64| cd0(cl, ld) / (cl * cl);
    (
        cd0(cl_star, ld_max) / cd0(cl0, ld0),
        k(cl_star, ld_max) / k(cl0, ld0),
    )
}

/// Lift-system parameters. `None` fields take the placeholder defaults below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LiftParams {
    /// Hover thrust (or power) margin over weight. Placeholder 1.2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_margin: Option<f64>,
    /// Rotor / fan disk loading T/A in N/m2. Placeholder 500 N/m2 (about 10 psf).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_loading: Option<f64>,
    /// Hover figure of merit. Placeholder 0.7.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure_of_merit: Option<f64>,
    /// Installed power per unit mass of separate lift units, W/kg. Placeholder 2000.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lift_power_specific: Option<f64>,
    /// Ground-roll limit for takeoff and landing in STOL mode, m. Placeholder 300 m.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stol_distance: Option<f64>,
}

pub const DEFAULT_HOVER_MARGIN: f64 = 1.2;
pub const DEFAULT_DISK_LOADING: f64 = 500.0;
pub const DEFAULT_FIGURE_OF_MERIT: f64 = 0.7;
pub const DEFAULT_LIFT_POWER_SPECIFIC: f64 = 2000.0;
pub const DEFAULT_STOL_DISTANCE: f64 = 300.0;

/// Hover power per unit weight (W/N) from actuator-disk momentum theory:
/// `P/W = margin * sqrt(DL / (2 rho)) / FM` (ideal power `P = T sqrt(T/(2 rho A))`, divided by the
/// figure of merit). Textbook rotor theory, not taken from the project's book list.
pub fn hover_power_loading(disk_loading: f64, figure_of_merit: f64, margin: f64, rho: f64) -> f64 {
    margin * (disk_loading / (2.0 * rho)).sqrt() / figure_of_merit
}

/// Per-field overrides (`None` keeps the default for the chosen kind / lift system).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Overrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cd0_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub k1_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cl_max_clean_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cl_max_takeoff_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cl_max_landing_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta_cd0: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_fraction_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wing_mass_factor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty_weight_factor: Option<f64>,
    /// Lift-system mass as a fraction of W0 (overrides the placeholder per lift system).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lift_system_fraction: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Layout {
    pub kind: LayoutKind,
    pub lift_system: LiftSystem,
    #[serde(flatten)]
    pub lift: LiftParams,
    #[serde(flatten)]
    pub overrides: Overrides,
}

/// Project-file shape: `layout = "canard"` or a `[layout]` table.
#[derive(Deserialize)]
#[serde(untagged)]
#[allow(clippy::large_enum_variant)]
enum Repr {
    Name(LayoutKind),
    Full(Full),
}
#[derive(Deserialize)]
struct Full {
    #[serde(default)]
    kind: LayoutKind,
    #[serde(default)]
    lift_system: LiftSystem,
    #[serde(flatten)]
    lift: LiftParams,
    #[serde(flatten)]
    overrides: Overrides,
}

impl<'de> Deserialize<'de> for Layout {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Repr::deserialize(d)? {
            Repr::Name(kind) => Layout {
                kind,
                ..Layout::default()
            },
            Repr::Full(f) => Layout {
                kind: f.kind,
                lift_system: f.lift_system,
                lift: f.lift,
                overrides: f.overrides,
            },
        })
    }
}

/// A layout reduced to the numbers the engine uses.
#[derive(Clone, Debug, Serialize)]
pub struct ResolvedLayout {
    pub deltas: Deltas,
    /// Technology factors and growth margin (`[technology]`); identity when absent.
    pub tech: crate::technology::Technology,
    /// Lift-system mass as a fraction of W0 (added to the empty weight).
    pub lift_system_fraction: f64,
    /// Hover requirement as a floor on installed T/W (or P/W): `(name, value)`.
    pub hover_floor: Option<(String, f64)>,
    /// Constraints added by the layout (STOL ground rolls).
    pub extra_constraints: Vec<Constraint>,
    /// `[structures] use_in_sizing`: wing box and fuselage shell as the structural weight model.
    #[serde(skip)]
    pub structures: Option<crate::structures_weight::StructuresSizing>,
}

impl Default for ResolvedLayout {
    fn default() -> Self {
        ResolvedLayout {
            deltas: Deltas::default(),
            tech: Default::default(),
            lift_system_fraction: 0.0,
            hover_floor: None,
            extra_constraints: Vec::new(),
            structures: None,
        }
    }
}

impl ResolvedLayout {
    pub fn is_identity(&self) -> bool {
        self.deltas == Deltas::default()
            && self.tech.is_identity()
            && self.lift_system_fraction == 0.0
            && self.hover_floor.is_none()
            && self.extra_constraints.is_empty()
            && self.structures.is_none()
    }

    pub fn apply_aero(&self, a: &Aero) -> Aero {
        let d = &self.deltas;
        Aero {
            cd0: a.cd0 * d.cd0_factor + d.delta_cd0,
            k1: a.k1 * d.k1_factor,
            k2: a.k2,
            cl_max_clean: a.cl_max_clean * d.cl_max_clean_factor,
            cl_max_takeoff: a.cl_max_takeoff * d.cl_max_takeoff_factor,
            cl_max_landing: a.cl_max_landing * d.cl_max_landing_factor,
            delta_cd0_takeoff: a.delta_cd0_takeoff,
            wave: None,
            ground_effect_h_over_b: None,
        }
    }

    /// Raise a constraint boundary to the hover floor, if any.
    pub fn apply_floor(&self, mut b: Boundary) -> Boundary {
        if let Some((name, floor)) = &self.hover_floor {
            b.per_constraint
                .push((name.clone(), b.required.map(|_| *floor)));
            if let Some(r) = b.required {
                if *floor > r {
                    b.required = Some(*floor);
                    b.driver = Some(name.clone());
                }
            }
        }
        b
    }
}

impl Layout {
    pub fn new(kind: LayoutKind, lift_system: LiftSystem) -> Layout {
        Layout {
            kind,
            lift_system,
            ..Layout::default()
        }
    }

    /// All airframe kinds, for UI lists.
    pub fn all() -> &'static [LayoutKind] {
        LayoutKind::all()
    }
    pub fn all_lift_systems() -> &'static [LiftSystem] {
        LiftSystem::all()
    }

    pub fn validate(&self) -> Result<(), String> {
        let o = &self.overrides;
        for (n, v) in [
            ("cd0_factor", o.cd0_factor),
            ("k1_factor", o.k1_factor),
            ("cl_max_clean_factor", o.cl_max_clean_factor),
            ("cl_max_takeoff_factor", o.cl_max_takeoff_factor),
            ("cl_max_landing_factor", o.cl_max_landing_factor),
            ("fixed_fraction_factor", o.fixed_fraction_factor),
            ("wing_mass_factor", o.wing_mass_factor),
            ("empty_weight_factor", o.empty_weight_factor),
            ("hover_margin", self.lift.hover_margin),
            ("disk_loading", self.lift.disk_loading),
            ("figure_of_merit", self.lift.figure_of_merit),
            ("lift_power_specific", self.lift.lift_power_specific),
            ("stol_distance", self.lift.stol_distance),
        ] {
            if let Some(v) = v {
                if !(v > 0.0) {
                    return Err(format!("layout.{n} must be positive"));
                }
            }
        }
        if let Some(f) = o.lift_system_fraction {
            if !(0.0..0.6).contains(&f) {
                return Err("layout.lift_system_fraction must be in [0, 0.6)".into());
            }
        }
        if self.lift.figure_of_merit.is_some_and(|f| f > 1.0) {
            return Err("layout.figure_of_merit must be at most 1".into());
        }
        Ok(())
    }

    /// Resolve defaults and overrides for the project's propulsion type.
    pub fn resolve(&self, prop: &Propulsion) -> ResolvedLayout {
        let mut d = self.kind.deltas();
        let hover_margin = self.lift.hover_margin.unwrap_or(DEFAULT_HOVER_MARGIN);
        let dl = self.lift.disk_loading.unwrap_or(DEFAULT_DISK_LOADING);
        let fm = self.lift.figure_of_merit.unwrap_or(DEFAULT_FIGURE_OF_MERIT);
        let rho0 = isa(0.0).density;
        let hover_pw = hover_power_loading(dl, fm, hover_margin, rho0);
        let is_prop = matches!(prop, Propulsion::Propeller { .. });

        // (lift-system mass fraction, hover floor, extra constraints). All values are placeholders.
        let mut fraction = 0.0;
        let mut floor = None;
        let mut extra = Vec::new();
        match self.lift_system {
            LiftSystem::None => {}
            LiftSystem::Stol => {
                d.cl_max_takeoff_factor *= 1.30;
                d.cl_max_landing_factor *= 1.30;
                d.delta_cd0 += 0.004;
                fraction = 0.02;
                let dist = self.lift.stol_distance.unwrap_or(DEFAULT_STOL_DISTANCE);
                extra.push(Constraint {
                    name: format!("STOL takeoff roll {:.0} m (layout)", dist),
                    kind: ConstraintKind::TakeoffRoll {
                        altitude: Qty(0.0),
                        distance: Qty(dist),
                        mu: 0.04,
                        liftoff_speed_factor: 1.2,
                        rotation_time: 1.0,
                        obstacle_height: None,
                    },
                    beta: 1.0,
                    cdr: 0.0,
                    delta_isa: 0.0,
                    enabled: true,
                    thrust_factor: 1.0,
                    engines_total: None,
                });
                extra.push(Constraint {
                    name: format!("STOL landing roll {:.0} m (layout)", dist),
                    kind: ConstraintKind::LandingRoll {
                        altitude: Qty(0.0),
                        distance: Qty(dist),
                        decel_g: 0.4,
                        touchdown_speed_factor: 1.15,
                        model: Default::default(),
                        free_roll_time: 3.0,
                        braking_mu: 0.4,
                        reverse_thrust: 0.0,
                        chute_cd: 0.0,
                    },
                    beta: 1.0,
                    cdr: 0.0,
                    delta_isa: 0.0,
                    enabled: true,
                    thrust_factor: 1.0,
                    engines_total: None,
                });
            }
            LiftSystem::LiftPlusCruise => {
                d.delta_cd0 += 0.010;
                // Lift units: hover power per weight (W/N) times g, over installed W/kg, plus 0.03 airframe/booms.
                fraction = hover_pw * G0
                    / self
                        .lift
                        .lift_power_specific
                        .unwrap_or(DEFAULT_LIFT_POWER_SPECIFIC)
                    + 0.03;
            }
            LiftSystem::Tiltrotor => {
                d.delta_cd0 += 0.006;
                fraction = 0.06;
                floor = Some((
                    "Hover power from disk loading (layout)".to_string(),
                    if is_prop { hover_pw } else { hover_margin },
                ));
            }
            LiftSystem::VectoredThrust => {
                d.delta_cd0 += 0.002;
                fraction = 0.03;
                floor = Some(("Hover thrust margin (layout)".to_string(), hover_margin));
            }
        }

        let o = &self.overrides;
        d.cd0_factor = o.cd0_factor.unwrap_or(d.cd0_factor);
        d.k1_factor = o.k1_factor.unwrap_or(d.k1_factor);
        d.cl_max_clean_factor = o.cl_max_clean_factor.unwrap_or(d.cl_max_clean_factor);
        d.cl_max_takeoff_factor = o.cl_max_takeoff_factor.unwrap_or(d.cl_max_takeoff_factor);
        d.cl_max_landing_factor = o.cl_max_landing_factor.unwrap_or(d.cl_max_landing_factor);
        d.delta_cd0 = o.delta_cd0.unwrap_or(d.delta_cd0);
        d.fixed_fraction_factor = o.fixed_fraction_factor.unwrap_or(d.fixed_fraction_factor);
        d.wing_mass_factor = o.wing_mass_factor.unwrap_or(d.wing_mass_factor);
        d.empty_weight_factor = o.empty_weight_factor.unwrap_or(d.empty_weight_factor);
        ResolvedLayout {
            deltas: d,
            tech: Default::default(),
            lift_system_fraction: o.lift_system_fraction.unwrap_or(fraction),
            hover_floor: floor,
            extra_constraints: extra,
            structures: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conventional_is_identity() {
        let r = Layout::default().resolve(&Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        });
        assert!(r.is_identity());
    }

    /// The flying-wing and BWB factors are those derived from Torenbeek Table 5.2.
    #[test]
    fn table_5_2_constants_match() {
        let (c, k) = table_5_2_derived(0.24, 25.7);
        let d = LayoutKind::FlyingWing.deltas();
        assert!(
            (c - d.cd0_factor).abs() < 0.01 && (k - d.k1_factor).abs() < 0.01,
            "{c} {k}"
        );
        let (c, k) = table_5_2_derived(0.28, 26.1);
        let d = LayoutKind::BlendedWingBody.deltas();
        assert!(
            (c - d.cd0_factor).abs() < 0.01 && (k - d.k1_factor).abs() < 0.01,
            "{c} {k}"
        );
    }

    #[test]
    fn parses_name_and_table() {
        #[derive(Deserialize)]
        struct W {
            layout: Layout,
        }
        let w: W = toml::from_str("layout = \"canard\"").unwrap();
        assert_eq!(w.layout.kind, LayoutKind::Canard);
        let w: W = toml::from_str("[layout]\nkind = \"twin_boom\"\nlift_system = \"stol\"\nstol_distance = 200.0\ncd0_factor = 1.1\n").unwrap();
        assert_eq!(w.layout.lift_system, LiftSystem::Stol);
        assert_eq!(w.layout.lift.stol_distance, Some(200.0));
        assert_eq!(w.layout.overrides.cd0_factor, Some(1.1));
    }

    #[test]
    fn hover_power_matches_momentum_theory() {
        // DL = 500 N/m2, rho = 1.225: v_i = sqrt(DL/2rho) = 14.29 m/s
        let p = hover_power_loading(500.0, 1.0, 1.0, 1.225);
        assert!((p - 14.285).abs() < 0.01);
    }
}
