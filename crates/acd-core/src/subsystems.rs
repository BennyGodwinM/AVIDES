//! Aircraft subsystems, first look (report-only): fuel system, electrical and hydraulic power
//! budgets, and thermal management. Nothing here feeds back into sizing.
//!
//! The `[subsystems]` project table is read by `acd subsystems project.toml`. Sources:
//!
//! * Fuel: Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., Ch. 10 "Fuel systems" (Table 10.5 fuel densities, the 85/92/77/83 percent usable-volume rule of thumb, the
//!   3 to 5 percent expansion allowance, the 1 percent trapped fuel of Eq. 6.7 discussion); Roskam,
//!   *Airplane Design Part IV*, section 5.1 (pump capacity of 1.5 times the maximum engine fuel flow,
//!   Eq. 5.1); system weights from Raymer Eqs. 15.34 and 15.53 and Roskam Part V Eqs. 6.15, 6.23.
//!
//! Internally everything is SI; the book weight equations take pounds, gallons and feet and are
//! converted at the boundary.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

const LB_PER_KG: f64 = 1.0 / 0.453_592_37;
const KG_PER_LB: f64 = 0.453_592_37;
const L_PER_GAL: f64 = 3.785_411_784;

/// Optional `[subsystems]` project table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subsystems {
    /// Takeoff mass (kg) for the weight equations; absent uses the sized design point.
    #[serde(default)]
    pub mtow_kg: Option<f64>,
    /// Engines installed (fuel pumps and fuel-system weight).
    #[serde(default = "one_usize")]
    pub engines: usize,
    /// Which book weight equations to report: `transport` (Raymer 15.34) or `ga` (Raymer 15.53).
    #[serde(default)]
    pub weight_basis: WeightBasis,
    #[serde(default)]
    pub fuel: Option<FuelSpec>,
    #[serde(default)]
    pub electrical: Option<ElectricalSpec>,
    #[serde(default)]
    pub hydraulics: Option<HydraulicsSpec>,
    #[serde(default)]
    pub thermal: Option<ThermalSpec>,
}

fn one_usize() -> usize {
    1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeightBasis {
    #[default]
    Transport,
    Ga,
}

/// Fuel grades of Raymer Table 10.5 at 15 degC (kg/m3 and lb/gal as printed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FuelKind {
    Avgas,
    #[default]
    JetA1,
    Jp4,
    Jp5,
    Jp8,
    Jp10,
}

impl FuelKind {
    /// Density at 15 degC, kg/m3 (Raymer Table 10.5).
    pub fn density_kg_m3(self) -> f64 {
        match self {
            FuelKind::Avgas => 710.0,
            FuelKind::JetA1 => 803.0,
            FuelKind::Jp4 => 757.0,
            FuelKind::Jp5 => 813.0,
            FuelKind::Jp8 => 808.0,
            FuelKind::Jp10 => 941.0,
        }
    }
    /// Roskam Part V `K_fsp` (lb/gal): 5.87 for avgas, 6.55 for JP-4; the latter is also used for
    /// the other turbine fuels.
    fn k_fsp(self) -> f64 {
        if self == FuelKind::Avgas {
            5.87
        } else {
            6.55
        }
    }
}

/// Tank construction, which sets the usable fraction of the external-skin volume (Raymer: 85 percent
/// integral wing, 92 percent integral fuselage, 77 percent bladder wing, 83 percent bladder fuselage).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TankKind {
    WingIntegral,
    WingBladder,
    FuselageIntegral,
    FuselageBladder,
}

impl TankKind {
    pub fn usable_fraction(self) -> f64 {
        match self {
            TankKind::WingIntegral => 0.85,
            TankKind::FuselageIntegral => 0.92,
            TankKind::WingBladder => 0.77,
            TankKind::FuselageBladder => 0.83,
        }
    }
    pub fn integral(self) -> bool {
        matches!(self, TankKind::WingIntegral | TankKind::FuselageIntegral)
    }
}

/// How the fuel load is spread over the tanks before the burn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Loading {
    /// Every tank holds the same fraction of its usable capacity.
    #[default]
    Proportional,
    /// Tanks burned last are filled first (partial loads leave the first-burned tanks empty).
    LastBurnedFirst,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tank {
    pub name: String,
    pub kind: TankKind,
    /// Volume measured to the external skin (m3).
    pub volume_m3: f64,
    /// Longitudinal CG of the fuel in the tank (m, same datum as the aircraft CG).
    pub x_cg_m: f64,
    /// Burn group: tanks with the same group burn together in proportion to their usable
    /// capacity; groups burn in ascending order. Default: the tank's position in the list.
    #[serde(default)]
    pub burn_group: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FuelSpec {
    #[serde(default)]
    pub kind: FuelKind,
    /// Overrides the grade's density (kg/m3), e.g. for a hot day.
    #[serde(default)]
    pub density_kg_m3: Option<f64>,
    /// Total fuel carried (kg) including reserve and trapped fuel; absent uses the sized fuel mass.
    #[serde(default)]
    pub fuel_mass_kg: Option<f64>,
    /// Unusable (trapped) fuel as a fraction of the total (Raymer: 1 percent).
    #[serde(default = "d_trapped")]
    pub trapped_fraction: f64,
    /// Extra volume for thermal expansion (Raymer: 3 to 5 percent).
    #[serde(default = "d_expansion")]
    pub expansion_fraction: f64,
    /// Maximum engine fuel flow, all engines (kg/s); sizes the pumps (Roskam Part IV Eq. 5.1).
    #[serde(default)]
    pub max_fuel_flow_kg_s: Option<f64>,
    #[serde(default)]
    pub loading: Loading,
    #[serde(default)]
    pub tanks: Vec<Tank>,
}

fn d_trapped() -> f64 {
    0.01
}
fn d_expansion() -> f64 {
    0.04
}

impl Subsystems {
    pub fn check(&self) -> Result<(), String> {
        if self.engines == 0 {
            return Err("subsystems.engines must be at least 1".into());
        }
        if let Some(m) = self.mtow_kg {
            pos("subsystems.mtow_kg", m)?;
        }
        if let Some(f) = &self.fuel {
            f.check()?;
        }
        if let Some(e) = &self.electrical {
            e.check()?;
        }
        if let Some(h) = &self.hydraulics {
            h.check()?;
        }
        if let Some(t) = &self.thermal {
            t.check()?;
        }
        Ok(())
    }
}

fn pos(name: &str, v: f64) -> Result<(), String> {
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(format!("{name} must be a positive number (got {v})"))
    }
}

fn frac(name: &str, v: f64, max: f64) -> Result<(), String> {
    if v.is_finite() && (0.0..max).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be in [0, {max}) (got {v})"))
    }
}

impl FuelSpec {
    pub fn check(&self) -> Result<(), String> {
        if let Some(d) = self.density_kg_m3 {
            pos("subsystems.fuel.density_kg_m3", d)?;
        }
        if let Some(m) = self.fuel_mass_kg {
            pos("subsystems.fuel.fuel_mass_kg", m)?;
        }
        if let Some(m) = self.max_fuel_flow_kg_s {
            pos("subsystems.fuel.max_fuel_flow_kg_s", m)?;
        }
        frac(
            "subsystems.fuel.trapped_fraction",
            self.trapped_fraction,
            0.5,
        )?;
        frac(
            "subsystems.fuel.expansion_fraction",
            self.expansion_fraction,
            1.0,
        )?;
        for t in &self.tanks {
            pos(
                &format!("subsystems.fuel.tanks[{}].volume_m3", t.name),
                t.volume_m3,
            )?;
            if !t.x_cg_m.is_finite() {
                return Err(format!("tank {}: x_cg_m must be finite", t.name));
            }
        }
        Ok(())
    }

    pub fn density(&self) -> f64 {
        self.density_kg_m3
            .unwrap_or_else(|| self.kind.density_kg_m3())
    }
}

/// Values taken from the sized design point when the table leaves them out.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sizing {
    pub w0_kg: Option<f64>,
    pub fuel_kg: Option<f64>,
}

/// One tank in the report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TankRow {
    pub name: String,
    pub volume_m3: f64,
    pub usable_fraction: f64,
    pub usable_m3: f64,
    pub capacity_kg: f64,
    pub x_cg_m: f64,
    pub burn_group: u32,
}

/// Fuel CG after a fraction of the burnable fuel is gone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CgPoint {
    pub burned_fraction: f64,
    pub fuel_kg: f64,
    pub x_cg_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FuelReport {
    pub density_kg_m3: f64,
    pub fuel_kg: f64,
    pub trapped_kg: f64,
    pub burnable_kg: f64,
    /// Fuel volume at the reference density (m3, trapped fuel included).
    pub fuel_volume_m3: f64,
    /// Volume the tanks must offer: fuel volume plus the expansion allowance (m3, usable).
    pub required_usable_m3: f64,
    pub available_usable_m3: f64,
    /// `available / required`; below 1 the fuel does not fit.
    pub volume_margin: f64,
    pub tanks: Vec<TankRow>,
    pub cg_travel: Vec<CgPoint>,
    pub cg_min_m: f64,
    pub cg_max_m: f64,
    /// Fuel pump capacity (kg/s): 1.5 times the maximum engine fuel flow.
    pub pump_kg_s: Option<f64>,
    pub pump_l_min: Option<f64>,
    /// System weight estimates (kg) by published method.
    pub weights: Vec<(String, f64)>,
    pub notes: Vec<String>,
}

/// Raymer Eq. 15.34 (transport/cargo), lb; volumes in US gallons.
pub fn raymer_fuel_transport_lb(v_t: f64, v_i: f64, v_p: f64, n_t: f64) -> f64 {
    2.405 * v_t.powf(0.606) / (1.0 + v_i / v_t) * (1.0 + v_p / v_t) * n_t.powf(0.5)
}

/// Raymer Eq. 15.53 (general aviation), lb; volumes in US gallons.
pub fn raymer_fuel_ga_lb(v_t: f64, v_i: f64, n_t: f64, n_en: f64) -> f64 {
    2.49 * v_t.powf(0.726)
        * (1.0 / (1.0 + v_i / v_t)).powf(0.363)
        * n_t.powf(0.242)
        * n_en.powf(0.157)
}

/// Fuel-system weight estimates in kg: Raymer Eq. 15.34 (transport) or 15.53 (general aviation),
/// plus Roskam Part V Eq. 6.15 (GA, internal tanks) and Eq. 6.23 (Torenbeek bladder tanks).
pub fn fuel_system_weights(
    basis: WeightBasis,
    kind: FuelKind,
    fuel_kg: f64,
    total_gal: f64,
    integral_gal: f64,
    n_tanks: usize,
    n_engines: usize,
) -> Vec<(String, f64)> {
    let wf_lb = fuel_kg * LB_PER_KG;
    let mut out = Vec::new();
    match basis {
        WeightBasis::Transport => {
            let lb = raymer_fuel_transport_lb(total_gal, integral_gal, 0.0, n_tanks as f64);
            out.push(("Raymer Eq. 15.34".to_string(), lb * KG_PER_LB));
        }
        WeightBasis::Ga => {
            let lb = raymer_fuel_ga_lb(total_gal, integral_gal, n_tanks as f64, n_engines as f64);
            out.push(("Raymer Eq. 15.53".to_string(), lb * KG_PER_LB));
        }
    }
    let k = kind.k_fsp();
    out.push((
        "Roskam Part V Eq. 6.15 (GA, internal)".to_string(),
        0.40 * wf_lb / k * KG_PER_LB,
    ));
    out.push((
        "Roskam Part V Eq. 6.23 (Torenbeek, bladder)".to_string(),
        3.2 * (wf_lb / k).powf(0.727) * KG_PER_LB,
    ));
    out
}

/// Burn the fuel group by group and return the fuel CG after each burn fraction.
fn cg_after(masses: &[f64], x: &[f64], total: f64) -> f64 {
    if total <= 0.0 {
        return f64::NAN;
    }
    masses.iter().zip(x).map(|(m, x)| m * x).sum::<f64>() / total
}

impl FuelSpec {
    pub fn report(&self, s: &Subsystems, sizing: Sizing) -> Result<FuelReport, String> {
        let fuel = self
            .fuel_mass_kg
            .or(sizing.fuel_kg)
            .ok_or("subsystems.fuel: give fuel_mass_kg (the project did not size a fuel mass)")?;
        if self.tanks.is_empty() {
            return Err("subsystems.fuel: add at least one [[subsystems.fuel.tanks]] entry".into());
        }
        let rho = self.density();
        let trapped = fuel * self.trapped_fraction;
        let burnable = fuel - trapped;
        let fuel_vol = fuel / rho;
        let required = fuel_vol * (1.0 + self.expansion_fraction);

        let rows: Vec<TankRow> = self
            .tanks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let uf = t.kind.usable_fraction();
                let u = t.volume_m3 * uf;
                TankRow {
                    name: t.name.clone(),
                    volume_m3: t.volume_m3,
                    usable_fraction: uf,
                    usable_m3: u,
                    capacity_kg: u * rho / (1.0 + self.expansion_fraction),
                    x_cg_m: t.x_cg_m,
                    burn_group: t.burn_group.unwrap_or(i as u32),
                }
            })
            .collect();
        let available: f64 = rows.iter().map(|r| r.usable_m3).sum();
        let cap_kg: Vec<f64> = rows.iter().map(|r| r.capacity_kg).collect();
        let cap_total: f64 = cap_kg.iter().sum();
        let mut notes = Vec::new();
        if available < required {
            notes.push(format!(
                "tanks hold {:.3} m3 usable but {:.3} m3 is needed (fuel plus expansion allowance)",
                available, required
            ));
        }

        // Initial load per tank. The fuel (trapped part included) sits in the tanks; the trapped
        // part is spread in proportion to capacity and never burns, so the CG is that of the burnable
        // fuel plus the trapped remainder.
        let load = fuel.min(cap_total);
        let n = rows.len();
        let mut groups: Vec<u32> = rows.iter().map(|r| r.burn_group).collect();
        groups.sort_unstable();
        groups.dedup();
        let mut m0 = vec![0.0; n];
        match self.loading {
            Loading::Proportional => {
                for i in 0..n {
                    m0[i] = load * cap_kg[i] / cap_total;
                }
            }
            Loading::LastBurnedFirst => {
                let mut left = load;
                for g in groups.iter().rev() {
                    let gcap: f64 = (0..n)
                        .filter(|&i| rows[i].burn_group == *g)
                        .map(|i| cap_kg[i])
                        .sum();
                    let put = left.min(gcap);
                    for i in (0..n).filter(|&i| rows[i].burn_group == *g) {
                        m0[i] = put * cap_kg[i] / gcap;
                    }
                    left -= put;
                }
            }
        }
        let trapped_each: Vec<f64> = m0.iter().map(|m| trapped.min(load) * m / load).collect();
        let x: Vec<f64> = rows.iter().map(|r| r.x_cg_m).collect();

        let burn_to = |burned: f64| -> Vec<f64> {
            // Remove `burned` kg group by group, never touching the trapped part.
            let mut m = m0.clone();
            let mut left = burned;
            for g in &groups {
                let idx: Vec<usize> = (0..n).filter(|&i| rows[i].burn_group == *g).collect();
                let avail: f64 = idx.iter().map(|&i| m[i] - trapped_each[i]).sum();
                let take = left.min(avail);
                if avail > 0.0 {
                    for &i in &idx {
                        m[i] -= take * (m[i] - trapped_each[i]) / avail;
                    }
                }
                left -= take;
                if left <= 0.0 {
                    break;
                }
            }
            m
        };
        let burnable_loaded = load - trapped.min(load);
        let mut cg = Vec::new();
        for k in 0..=4 {
            let f = k as f64 / 4.0;
            let m = burn_to(f * burnable_loaded);
            let tot: f64 = m.iter().sum();
            cg.push(CgPoint {
                burned_fraction: f,
                fuel_kg: tot,
                x_cg_m: cg_after(&m, &x, tot),
            });
        }
        // Min and max over a fine burn so a sequence that reverses is not missed.
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for k in 0..=200 {
            let m = burn_to(burnable_loaded * k as f64 / 200.0);
            let tot: f64 = m.iter().sum();
            let c = cg_after(&m, &x, tot);
            if c.is_finite() {
                lo = lo.min(c);
                hi = hi.max(c);
            }
        }
        if fuel > cap_total {
            notes.push(format!(
                "only {:.0} kg of the {:.0} kg fits; the CG table is for the fuel that fits",
                cap_total, fuel
            ));
        }

        let pump_kg_s = self.max_fuel_flow_kg_s.map(|f| 1.5 * f);
        let pump_l_min = pump_kg_s.map(|p| p / rho * 1000.0 * 60.0);
        let total_gal = self.tanks.iter().map(|t| t.volume_m3).sum::<f64>() * 1000.0 / L_PER_GAL;
        let integral_gal = self
            .tanks
            .iter()
            .filter(|t| t.kind.integral())
            .map(|t| t.volume_m3)
            .sum::<f64>()
            * 1000.0
            / L_PER_GAL;
        let weights = fuel_system_weights(
            s.weight_basis,
            self.kind,
            fuel,
            total_gal,
            integral_gal,
            self.tanks.len(),
            s.engines,
        );
        Ok(FuelReport {
            density_kg_m3: rho,
            fuel_kg: fuel,
            trapped_kg: trapped,
            burnable_kg: burnable,
            fuel_volume_m3: fuel_vol,
            required_usable_m3: required,
            available_usable_m3: available,
            volume_margin: available / required,
            tanks: rows,
            cg_travel: cg,
            cg_min_m: lo,
            cg_max_m: hi,
            pump_kg_s,
            pump_l_min,
            weights,
            notes,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Electrical and hydraulic power budgets
// ---------------------------------------------------------------------------------------------

/// Mission phases of the electric power load profile (Roskam Part IV Fig. 7.4 and Tables 7.1 to 7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerPhase {
    GroundLoading,
    Start,
    Taxi,
    TakeoffClimb,
    Cruise,
    DescentLand,
}

pub const POWER_PHASES: [PowerPhase; 6] = [
    PowerPhase::GroundLoading,
    PowerPhase::Start,
    PowerPhase::Taxi,
    PowerPhase::TakeoffClimb,
    PowerPhase::Cruise,
    PowerPhase::DescentLand,
];

impl PowerPhase {
    pub fn label(self) -> &'static str {
        match self {
            PowerPhase::GroundLoading => "ground loading",
            PowerPhase::Start => "start",
            PowerPhase::Taxi => "taxi",
            PowerPhase::TakeoffClimb => "takeoff and climb",
            PowerPhase::Cruise => "cruise",
            PowerPhase::DescentLand => "descent and land",
        }
    }
}

/// One electrical load, in volt-amperes by flight phase. `essential` loads must survive a
/// generator failure (Roskam Part IV section 7.2: essential versus normal operating load).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElectricalLoad {
    pub name: String,
    #[serde(default)]
    pub essential: bool,
    #[serde(default)]
    pub ground_loading: f64,
    #[serde(default)]
    pub start: f64,
    #[serde(default)]
    pub taxi: f64,
    #[serde(default)]
    pub takeoff_climb: f64,
    #[serde(default)]
    pub cruise: f64,
    #[serde(default)]
    pub descent_land: f64,
}

impl ElectricalLoad {
    pub fn va(&self, p: PowerPhase) -> f64 {
        match p {
            PowerPhase::GroundLoading => self.ground_loading,
            PowerPhase::Start => self.start,
            PowerPhase::Taxi => self.taxi,
            PowerPhase::TakeoffClimb => self.takeoff_climb,
            PowerPhase::Cruise => self.cruise,
            PowerPhase::DescentLand => self.descent_land,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElectricalSpec {
    /// Rating of one generator (kVA), e.g. 90 for the Boeing 767 or DC-10 units.
    pub generator_kva: f64,
    /// Fraction of the rating usable in parallel operation (Roskam Fig. 7.4 includes a derating).
    #[serde(default = "d_one")]
    pub generator_derating: f64,
    /// Power factor to turn VA into watts for the battery.
    #[serde(default = "d_pf")]
    pub power_factor: f64,
    /// Battery endurance on the essential load (minutes).
    #[serde(default = "d_batt_min")]
    pub battery_minutes: f64,
    /// Battery cell-to-pack specific energy (Wh/kg); an assumption, not a book value.
    #[serde(default = "d_batt_se")]
    pub battery_wh_per_kg: f64,
    /// Usable depth of discharge.
    #[serde(default = "d_batt_dod")]
    pub battery_usable_fraction: f64,
    /// Electrical routing length from generators to avionics and cockpit (m), for Raymer Eq. 15.39.
    #[serde(default)]
    pub routing_length_m: Option<f64>,
    /// Instrumentation, avionics and electronics weight (kg), for Roskam Part V Eq. 7.15.
    #[serde(default)]
    pub avionics_weight_kg: Option<f64>,
    #[serde(default)]
    pub loads: Vec<ElectricalLoad>,
}

fn d_one() -> f64 {
    1.0
}
fn d_pf() -> f64 {
    0.8
}
fn d_batt_min() -> f64 {
    30.0
}
fn d_batt_se() -> f64 {
    150.0
}
fn d_batt_dod() -> f64 {
    0.8
}

impl ElectricalSpec {
    pub fn check(&self) -> Result<(), String> {
        pos("subsystems.electrical.generator_kva", self.generator_kva)?;
        pos(
            "subsystems.electrical.battery_wh_per_kg",
            self.battery_wh_per_kg,
        )?;
        pos(
            "subsystems.electrical.battery_minutes",
            self.battery_minutes,
        )?;
        for (n, v) in [
            ("generator_derating", self.generator_derating),
            ("power_factor", self.power_factor),
            ("battery_usable_fraction", self.battery_usable_fraction),
        ] {
            if !(v > 0.0 && v <= 1.0) {
                return Err(format!(
                    "subsystems.electrical.{n} must be in (0, 1] (got {v})"
                ));
            }
        }
        if self.loads.is_empty() {
            return Err(
                "subsystems.electrical: add at least one [[subsystems.electrical.loads]]".into(),
            );
        }
        for l in &self.loads {
            for p in POWER_PHASES {
                let v = l.va(p);
                if !v.is_finite() || v < 0.0 {
                    return Err(format!(
                        "electrical load {}: {} must be >= 0",
                        l.name,
                        p.label()
                    ));
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhaseLoad {
    pub phase: PowerPhase,
    pub total_va: f64,
    pub essential_va: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElectricalReport {
    pub phases: Vec<PhaseLoad>,
    pub peak_phase: PowerPhase,
    pub peak_va: f64,
    pub essential_va: f64,
    /// Rating of one generator after derating (kVA).
    pub unit_kva: f64,
    /// Generators needed for the normal peak load.
    pub generators_for_peak: usize,
    /// Installed: one more than needed for the peak, at least two, so one can fail.
    pub generators_installed: usize,
    pub installed_kva: f64,
    /// True when one generator alone carries the essential load.
    pub one_generator_carries_essential: bool,
    pub battery_wh: f64,
    pub battery_kg: f64,
    pub weights: Vec<(String, f64)>,
    pub notes: Vec<String>,
}

impl ElectricalSpec {
    pub fn report(
        &self,
        basis: WeightBasis,
        fuel_system_kg: Option<f64>,
    ) -> Result<ElectricalReport, String> {
        self.check()?;
        let phases: Vec<PhaseLoad> = POWER_PHASES
            .iter()
            .map(|&p| PhaseLoad {
                phase: p,
                total_va: self.loads.iter().map(|l| l.va(p)).sum(),
                essential_va: self
                    .loads
                    .iter()
                    .filter(|l| l.essential)
                    .map(|l| l.va(p))
                    .sum(),
            })
            .collect();
        let peak = phases
            .iter()
            .max_by(|a, b| a.total_va.total_cmp(&b.total_va))
            .expect("six phases");
        let essential = phases.iter().map(|p| p.essential_va).fold(0.0, f64::max);
        let unit = self.generator_kva * self.generator_derating;
        let need = (peak.total_va / 1000.0 / unit).ceil().max(1.0) as usize;
        let installed = (need + 1).max(2);
        let mut notes = Vec::new();
        let one_ok = essential / 1000.0 <= unit;
        if !one_ok {
            notes.push(format!(
                "one {:.0} kVA generator cannot carry the {:.1} kVA essential load",
                unit,
                essential / 1000.0
            ));
        }
        let battery_wh = essential * self.power_factor * self.battery_minutes
            / 60.0
            / self.battery_usable_fraction;
        let installed_kva = installed as f64 * self.generator_kva;
        let mut weights = Vec::new();
        match basis {
            WeightBasis::Transport => {
                if let Some(l) = self.routing_length_m {
                    // Raymer Eq. 15.39 with the installed system rating.
                    let lb = 7.291
                        * installed_kva.powf(0.782)
                        * (l / 0.3048).powf(0.346)
                        * (installed as f64).powf(0.10);
                    weights.push(("Raymer Eq. 15.39".to_string(), lb * KG_PER_LB));
                }
                if let (Some(fs), Some(av)) = (fuel_system_kg, self.avionics_weight_kg) {
                    let lb = 1163.0 * ((fs + av) * LB_PER_KG / 1000.0).powf(0.506);
                    weights.push((
                        "Roskam Part V Eq. 7.15 (GD, transport)".to_string(),
                        lb * KG_PER_LB,
                    ));
                } else if self.avionics_weight_kg.is_some() {
                    notes.push(
                        "Roskam Eq. 7.15 needs the fuel-system weight: add [subsystems.fuel]"
                            .into(),
                    );
                }
            }
            WeightBasis::Ga => {
                if let (Some(fs), Some(av)) = (fuel_system_kg, self.avionics_weight_kg) {
                    let lb = 12.57 * ((fs + av) * LB_PER_KG).powf(0.51);
                    weights.push((
                        "Raymer Eq. 15.56 (general aviation)".to_string(),
                        lb * KG_PER_LB,
                    ));
                } else {
                    notes.push(
                        "Raymer Eq. 15.56 needs avionics_weight_kg and [subsystems.fuel]".into(),
                    );
                }
            }
        }
        Ok(ElectricalReport {
            peak_phase: peak.phase,
            peak_va: peak.total_va,
            essential_va: essential,
            unit_kva: unit,
            generators_for_peak: need,
            generators_installed: installed,
            installed_kva,
            one_generator_carries_essential: one_ok,
            battery_wh,
            battery_kg: battery_wh / self.battery_wh_per_kg,
            phases,
            weights,
            notes,
        })
    }
}

/// One hydraulic flow demand, active in the listed phases (default: descent and land, where
/// Roskam Part IV section 6.2.1 puts the maximum flow).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HydraulicLoad {
    pub name: String,
    pub flow_l_min: f64,
    #[serde(default = "d_hyd_phases")]
    pub phases: Vec<PowerPhase>,
}

fn d_hyd_phases() -> Vec<PowerPhase> {
    vec![PowerPhase::DescentLand]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HydraulicsSpec {
    /// System pressure (MPa); 20.7 MPa is the 3000 psi of Roskam Part IV Table 6.1.
    #[serde(default = "d_hyd_p")]
    pub pressure_mpa: f64,
    /// Overall pump efficiency (shaft to hydraulic power).
    #[serde(default = "d_pump_eff")]
    pub pump_efficiency: f64,
    /// Engine-driven pumps; with two or more each is sized to carry the peak flow with one failed.
    #[serde(default = "d_two")]
    pub pumps: usize,
    /// Number of flight-control functions `Nf` for Raymer Eq. 15.38 (4 to 7).
    #[serde(default = "d_nf")]
    pub control_functions: f64,
    /// Fuselage length and wing span (m) for Raymer Eq. 15.38.
    #[serde(default)]
    pub fuselage_length_m: Option<f64>,
    #[serde(default)]
    pub span_m: Option<f64>,
    /// Mach number and `Kh` for Raymer Eq. 15.55 (general aviation).
    #[serde(default)]
    pub design_mach: Option<f64>,
    #[serde(default = "d_kh")]
    pub k_h: f64,
    #[serde(default)]
    pub loads: Vec<HydraulicLoad>,
}

fn d_hyd_p() -> f64 {
    20.7
}
fn d_pump_eff() -> f64 {
    0.85
}
fn d_two() -> usize {
    2
}
fn d_nf() -> f64 {
    5.0
}
fn d_kh() -> f64 {
    0.05
}

impl HydraulicsSpec {
    pub fn check(&self) -> Result<(), String> {
        pos("subsystems.hydraulics.pressure_mpa", self.pressure_mpa)?;
        if !(self.pump_efficiency > 0.0 && self.pump_efficiency <= 1.0) {
            return Err("subsystems.hydraulics.pump_efficiency must be in (0, 1]".into());
        }
        if self.pumps == 0 {
            return Err("subsystems.hydraulics.pumps must be at least 1".into());
        }
        if self.loads.is_empty() {
            return Err(
                "subsystems.hydraulics: add at least one [[subsystems.hydraulics.loads]]".into(),
            );
        }
        for l in &self.loads {
            if !l.flow_l_min.is_finite() || l.flow_l_min < 0.0 {
                return Err(format!(
                    "hydraulic load {}: flow_l_min must be >= 0",
                    l.name
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HydraulicReport {
    pub phase_flows_l_min: Vec<(PowerPhase, f64)>,
    pub peak_phase: PowerPhase,
    pub peak_flow_l_min: f64,
    /// Flow each pump must deliver (L/min).
    pub pump_flow_l_min: f64,
    /// Hydraulic power at the peak flow (kW), and shaft power including pump efficiency.
    pub hydraulic_kw: f64,
    pub shaft_kw: f64,
    pub shaft_hp: f64,
    pub pump_shaft_kw_each: f64,
    pub weights: Vec<(String, f64)>,
    pub notes: Vec<String>,
}

impl HydraulicsSpec {
    pub fn report(&self, s: &Subsystems, sizing: Sizing) -> Result<HydraulicReport, String> {
        self.check()?;
        let flows: Vec<(PowerPhase, f64)> = POWER_PHASES
            .iter()
            .map(|&p| {
                let q = self
                    .loads
                    .iter()
                    .filter(|l| l.phases.contains(&p))
                    .map(|l| l.flow_l_min)
                    .sum::<f64>()
                    + 0.0;
                (p, q)
            })
            .collect();
        let (peak_phase, peak) = flows
            .iter()
            .copied()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("six phases");
        let pump_flow = if self.pumps >= 2 {
            peak / (self.pumps - 1) as f64
        } else {
            peak
        };
        // Hydraulic power = pressure x volume flow.
        let hyd_kw = self.pressure_mpa * 1e6 * peak / 60_000.0 / 1000.0;
        let shaft_kw = hyd_kw / self.pump_efficiency;
        let mut weights = Vec::new();
        let mut notes = Vec::new();
        match s.weight_basis {
            WeightBasis::Transport => {
                if let (Some(lf), Some(b)) = (self.fuselage_length_m, self.span_m) {
                    let ft = (lf + b) / 0.3048;
                    let lb = 0.2673 * self.control_functions * ft.powf(0.937);
                    weights.push(("Raymer Eq. 15.38".to_string(), lb * KG_PER_LB));
                } else {
                    notes.push("Raymer Eq. 15.38 needs fuselage_length_m and span_m".into());
                }
            }
            WeightBasis::Ga => match (s.mtow_kg.or(sizing.w0_kg), self.design_mach) {
                (Some(w0), Some(m)) => {
                    let lb = self.k_h * (w0 * LB_PER_KG).powf(0.8) * m.powf(0.5);
                    weights.push(("Raymer Eq. 15.55".to_string(), lb * KG_PER_LB));
                }
                _ => notes.push("Raymer Eq. 15.55 needs design_mach and a takeoff mass".into()),
            },
        }
        Ok(HydraulicReport {
            phase_flows_l_min: flows,
            peak_phase,
            peak_flow_l_min: peak,
            pump_flow_l_min: pump_flow,
            hydraulic_kw: hyd_kw,
            shaft_kw,
            shaft_hp: shaft_kw / 0.745_699_872,
            pump_shaft_kw_each: shaft_kw * pump_flow / peak.max(1e-12),
            weights,
            notes,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Thermal management
// ---------------------------------------------------------------------------------------------

const CP_AIR: f64 = 1005.0;

/// A heat source rejecting waste heat. Either `heat_w` is given directly, or the heat follows from
/// the power the unit delivers and its efficiency: `Q = P (1 / eta - 1)`. Raymer, Ch. 20: a motor
/// controller "typically loses about 2 percent of the electrical energy as waste heat" (eta = 0.98).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatSource {
    pub name: String,
    /// Output power of the unit (W): shaft power of a motor, electrical power of a battery or inverter.
    #[serde(default)]
    pub power_w: f64,
    #[serde(default = "d_one")]
    pub efficiency: f64,
    /// Heat rejected directly (W), instead of from `power_w` and `efficiency`.
    #[serde(default)]
    pub heat_w: Option<f64>,
}

impl HeatSource {
    pub fn heat(&self) -> f64 {
        self.heat_w
            .unwrap_or_else(|| self.power_w * (1.0 / self.efficiency - 1.0))
    }
}

/// Battery pack heat and heat-up during a high-power leg such as an eVTOL hover.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatteryPack {
    /// Electrical power the pack delivers in the sizing leg (W).
    pub power_w: f64,
    /// Discharge efficiency (pack output over cell energy); the loss is heat in the pack.
    #[serde(default = "d_pack_eff")]
    pub efficiency: f64,
    pub mass_kg: f64,
    /// Pack specific heat (J/kg/K); about 1000 for lithium-ion packs (an assumption).
    #[serde(default = "d_pack_cp")]
    pub specific_heat_j_kg_k: f64,
    /// Length of the high-power leg (s).
    pub duration_s: f64,
    #[serde(default = "d_pack_t0")]
    pub start_temp_c: f64,
    #[serde(default = "d_pack_tmax")]
    pub limit_temp_c: f64,
}

fn d_pack_eff() -> f64 {
    0.95
}
fn d_pack_cp() -> f64 {
    1000.0
}
fn d_pack_t0() -> f64 {
    25.0
}
fn d_pack_tmax() -> f64 {
    55.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThermalSpec {
    /// Altitude (m) and true airspeed (m/s) of the ram-air case.
    #[serde(default)]
    pub altitude_m: f64,
    #[serde(default)]
    pub speed_m_s: f64,
    /// Hot-day offset from ISA (K).
    #[serde(default)]
    pub delta_isa_k: f64,
    /// Coolant (hot side) temperature entering the heat exchanger (degC).
    #[serde(default = "d_coolant")]
    pub coolant_temp_c: f64,
    /// Heat-exchanger effectiveness with the air side as the minimum-capacity stream.
    #[serde(default = "d_eff")]
    pub effectiveness: f64,
    /// Air velocity at the exchanger face (m/s).
    #[serde(default = "d_face_v")]
    pub face_velocity_m_s: f64,
    /// Exit air velocity over flight speed; 1.0 would give no momentum drag.
    #[serde(default = "d_exit_ratio")]
    pub exit_velocity_ratio: f64,
    /// Fan pressure rise (Pa) and efficiency for the no-ram case (hover, ground).
    #[serde(default = "d_fan_dp")]
    pub fan_pressure_pa: f64,
    #[serde(default = "d_fan_eff")]
    pub fan_efficiency: f64,
    /// Reference thrust (N) to compare the cooling drag with Raymer's 6 percent figure.
    #[serde(default)]
    pub reference_thrust_n: Option<f64>,
    #[serde(default)]
    pub sources: Vec<HeatSource>,
    #[serde(default)]
    pub battery_pack: Option<BatteryPack>,
}

fn d_coolant() -> f64 {
    60.0
}
fn d_eff() -> f64 {
    0.6
}
fn d_face_v() -> f64 {
    8.0
}
fn d_exit_ratio() -> f64 {
    0.8
}
fn d_fan_dp() -> f64 {
    500.0
}
fn d_fan_eff() -> f64 {
    0.5
}

impl ThermalSpec {
    pub fn check(&self) -> Result<(), String> {
        if !self.altitude_m.is_finite() || !self.speed_m_s.is_finite() || self.speed_m_s < 0.0 {
            return Err(
                "subsystems.thermal: altitude_m and speed_m_s must be finite, speed >= 0".into(),
            );
        }
        for (n, v) in [
            ("effectiveness", self.effectiveness),
            ("fan_efficiency", self.fan_efficiency),
        ] {
            if !(v > 0.0 && v <= 1.0) {
                return Err(format!(
                    "subsystems.thermal.{n} must be in (0, 1] (got {v})"
                ));
            }
        }
        pos(
            "subsystems.thermal.face_velocity_m_s",
            self.face_velocity_m_s,
        )?;
        pos("subsystems.thermal.fan_pressure_pa", self.fan_pressure_pa)?;
        if !(0.0..=1.0).contains(&self.exit_velocity_ratio) {
            return Err("subsystems.thermal.exit_velocity_ratio must be in [0, 1]".into());
        }
        if self.sources.is_empty() && self.battery_pack.is_none() {
            return Err(
                "subsystems.thermal: add [[subsystems.thermal.sources]] or a battery_pack".into(),
            );
        }
        for s in &self.sources {
            if !(s.efficiency > 0.0 && s.efficiency <= 1.0)
                || !s.power_w.is_finite()
                || s.power_w < 0.0
            {
                return Err(format!(
                    "heat source {}: power_w >= 0 and efficiency in (0, 1] required",
                    s.name
                ));
            }
        }
        if let Some(b) = &self.battery_pack {
            pos("subsystems.thermal.battery_pack.mass_kg", b.mass_kg)?;
            pos("subsystems.thermal.battery_pack.duration_s", b.duration_s)?;
            pos(
                "subsystems.thermal.battery_pack.specific_heat_j_kg_k",
                b.specific_heat_j_kg_k,
            )?;
            if !(b.efficiency > 0.0 && b.efficiency <= 1.0) || b.power_w < 0.0 {
                return Err(
                    "subsystems.thermal.battery_pack: power_w >= 0 and efficiency in (0, 1]".into(),
                );
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThermalReport {
    /// Heat of each source (W), the battery pack included.
    pub sources: Vec<(String, f64)>,
    pub heat_w: f64,
    pub air_static_k: f64,
    pub air_total_k: f64,
    pub coolant_k: f64,
    pub air_mass_flow_kg_s: f64,
    /// Heat-exchanger conductance `UA = NTU m cp` (W/K) for the effectiveness chosen.
    pub ua_w_k: f64,
    pub face_area_m2: f64,
    /// Free-stream capture area of the inlet (m2); `None` at zero speed.
    pub capture_area_m2: Option<f64>,
    /// Momentum cooling drag (N) and the power it costs at flight speed (W).
    pub cooling_drag_n: f64,
    pub cooling_drag_power_w: f64,
    pub drag_fraction_of_thrust: Option<f64>,
    /// Fan electrical-or-shaft power to move the same air with no ram (W).
    pub fan_power_w: f64,
    /// Pack heat-up: adiabatic temperature rise over the leg (K) and time to the limit (s).
    pub pack_rise_k: Option<f64>,
    pub pack_time_to_limit_s: Option<f64>,
    pub notes: Vec<String>,
}

impl ThermalSpec {
    pub fn report(&self) -> Result<ThermalReport, String> {
        self.check()?;
        let mut sources: Vec<(String, f64)> = self
            .sources
            .iter()
            .map(|s| (s.name.clone(), s.heat()))
            .collect();
        let mut pack_rise = None;
        let mut pack_t_lim = None;
        if let Some(b) = &self.battery_pack {
            let q = b.power_w * (1.0 / b.efficiency - 1.0);
            sources.push(("battery pack".to_string(), q));
            let c = b.mass_kg * b.specific_heat_j_kg_k;
            pack_rise = Some(q * b.duration_s / c);
            pack_t_lim = Some(if q > 0.0 {
                c * (b.limit_temp_c - b.start_temp_c).max(0.0) / q
            } else {
                f64::INFINITY
            });
        }
        let q: f64 = sources.iter().map(|s| s.1).sum();
        let atm = crate::atmosphere::isa_offset(self.altitude_m, self.delta_isa_k);
        let t_static = atm.temperature;
        let t_total = t_static + self.speed_m_s * self.speed_m_s / (2.0 * CP_AIR);
        let t_cool = self.coolant_temp_c + 273.15;
        if t_cool <= t_total {
            return Err(format!(
                "coolant at {:.1} degC cannot reject heat to air at {:.1} degC total temperature",
                self.coolant_temp_c,
                t_total - 273.15
            ));
        }
        let mdot = q / (self.effectiveness * CP_AIR * (t_cool - t_total));
        let ntu = -(1.0 - self.effectiveness).ln();
        let rho = atm.density;
        let face = mdot / (rho * self.face_velocity_m_s);
        let capture = (self.speed_m_s > 0.0).then(|| mdot / (rho * self.speed_m_s));
        let drag = mdot * self.speed_m_s * (1.0 - self.exit_velocity_ratio);
        let fan = mdot * self.fan_pressure_pa / (rho * self.fan_efficiency);
        let mut notes = Vec::new();
        let frac = self
            .reference_thrust_n
            .filter(|t| *t > 0.0)
            .map(|t| drag / t);
        if let Some(f) = frac {
            notes.push(format!(
                "cooling drag is {:.1}% of the reference thrust (Raymer Ch. 13: about 6% for an expertly designed cooling system, 8 to 10% for a poor one)",
                f * 100.0
            ));
        }
        if let (Some(t), Some(b)) = (pack_t_lim, &self.battery_pack) {
            if t < b.duration_s {
                notes.push(format!(
                    "the pack reaches {:.0} degC after {:.0} s, before the {:.0} s leg ends, if it is not cooled",
                    b.limit_temp_c, t, b.duration_s
                ));
            }
        }
        Ok(ThermalReport {
            sources,
            heat_w: q,
            air_static_k: t_static,
            air_total_k: t_total,
            coolant_k: t_cool,
            air_mass_flow_kg_s: mdot,
            ua_w_k: ntu * mdot * CP_AIR,
            face_area_m2: face,
            capture_area_m2: capture,
            cooling_drag_n: drag,
            cooling_drag_power_w: drag * self.speed_m_s,
            drag_fraction_of_thrust: frac,
            fan_power_w: fan,
            pack_rise_k: pack_rise,
            pack_time_to_limit_s: pack_t_lim,
            notes,
        })
    }
}

/// Everything the `acd subsystems` command prints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SubsystemsReport {
    pub fuel: Option<FuelReport>,
    pub electrical: Option<ElectricalReport>,
    pub hydraulics: Option<HydraulicReport>,
    pub thermal: Option<ThermalReport>,
}

impl Subsystems {
    pub fn report(&self, sizing: Sizing) -> Result<SubsystemsReport, String> {
        self.check()?;
        let fuel = match &self.fuel {
            Some(f) => Some(f.report(self, sizing)?),
            None => None,
        };
        let fuel_sys_kg = fuel.as_ref().and_then(|f| f.weights.first().map(|w| w.1));
        let electrical = match &self.electrical {
            Some(e) => Some(e.report(self.weight_basis, fuel_sys_kg)?),
            None => None,
        };
        let hydraulics = match &self.hydraulics {
            Some(h) => Some(h.report(self, sizing)?),
            None => None,
        };
        let thermal = match &self.thermal {
            Some(t) => Some(t.report()?),
            None => None,
        };
        Ok(SubsystemsReport {
            fuel,
            electrical,
            hydraulics,
            thermal,
        })
    }
}

impl SubsystemsReport {
    pub fn format_text(&self) -> String {
        let mut o = String::new();
        if let Some(f) = &self.fuel {
            let _ = writeln!(o, "Fuel system (report only)");
            let _ = writeln!(
                o,
                "  fuel {:.1} kg at {:.0} kg/m3 = {:.3} m3 ({:.1} kg trapped, {:.1} kg burnable)",
                f.fuel_kg, f.density_kg_m3, f.fuel_volume_m3, f.trapped_kg, f.burnable_kg
            );
            let _ = writeln!(
                o,
                "  usable volume needed {:.3} m3 (with expansion), available {:.3} m3, margin {:.2}",
                f.required_usable_m3, f.available_usable_m3, f.volume_margin
            );
            let _ = writeln!(
                o,
                "  {:<14} {:>9} {:>7} {:>9} {:>9} {:>8} {:>5}",
                "tank", "vol m3", "usable", "cap kg", "x_cg m", "group", ""
            );
            for t in &f.tanks {
                let _ = writeln!(
                    o,
                    "  {:<14} {:>9.3} {:>6.0}% {:>9.1} {:>9.3} {:>8}",
                    t.name,
                    t.volume_m3,
                    t.usable_fraction * 100.0,
                    t.capacity_kg,
                    t.x_cg_m,
                    t.burn_group
                );
            }
            let _ = writeln!(o, "  fuel CG as the fuel burns");
            for c in &f.cg_travel {
                let _ = writeln!(
                    o,
                    "    {:>4.0}% burned  fuel {:>9.1} kg  x_cg {:>8.3} m",
                    c.burned_fraction * 100.0,
                    c.fuel_kg,
                    c.x_cg_m
                );
            }
            let _ = writeln!(
                o,
                "  fuel CG travel {:.3} m (x {:.3} to {:.3} m)",
                f.cg_max_m - f.cg_min_m,
                f.cg_min_m,
                f.cg_max_m
            );
            if let (Some(k), Some(l)) = (f.pump_kg_s, f.pump_l_min) {
                let _ = writeln!(
                    o,
                    "  fuel pump capacity {:.3} kg/s ({:.1} L/min) = 1.5 x max fuel flow",
                    k, l
                );
            }
            for (name, kg) in &f.weights {
                let _ = writeln!(o, "  fuel system weight {:>8.1} kg  {}", kg, name);
            }
            for n in &f.notes {
                let _ = writeln!(o, "  note: {n}");
            }
        }
        if let Some(e) = &self.electrical {
            let _ = writeln!(o, "Electrical power budget (report only)");
            for p in &e.phases {
                let _ = writeln!(
                    o,
                    "  {:<18} {:>9.0} VA   essential {:>9.0} VA",
                    p.phase.label(),
                    p.total_va,
                    p.essential_va
                );
            }
            let _ = writeln!(
                o,
                "  peak {:.1} kVA ({}); essential {:.1} kVA",
                e.peak_va / 1000.0,
                e.peak_phase.label(),
                e.essential_va / 1000.0
            );
            let _ = writeln!(
                o,
                "  generators: {} needed for the peak at {:.1} kVA each, {} installed ({:.0} kVA total)",
                e.generators_for_peak, e.unit_kva, e.generators_installed, e.installed_kva
            );
            let _ = writeln!(
                o,
                "  battery for the essential load: {:.0} Wh, about {:.1} kg",
                e.battery_wh, e.battery_kg
            );
            for (name, kg) in &e.weights {
                let _ = writeln!(o, "  electrical system weight {:>8.1} kg  {}", kg, name);
            }
            for n in &e.notes {
                let _ = writeln!(o, "  note: {n}");
            }
        }
        if let Some(h) = &self.hydraulics {
            let _ = writeln!(o, "Hydraulic power budget (report only)");
            for (p, q) in &h.phase_flows_l_min {
                let _ = writeln!(o, "  {:<18} {:>8.1} L/min", p.label(), q);
            }
            let _ = writeln!(
                o,
                "  peak flow {:.1} L/min ({}); each pump {:.1} L/min",
                h.peak_flow_l_min,
                h.peak_phase.label(),
                h.pump_flow_l_min
            );
            let _ = writeln!(
                o,
                "  hydraulic power {:.1} kW, shaft power {:.1} kW ({:.1} hp); Roskam Part IV: 1 to 5 hp light airplanes, 200 to 300 hp transports",
                h.hydraulic_kw, h.shaft_kw, h.shaft_hp
            );
            for (name, kg) in &h.weights {
                let _ = writeln!(o, "  hydraulic system weight {:>8.1} kg  {}", kg, name);
            }
            for n in &h.notes {
                let _ = writeln!(o, "  note: {n}");
            }
        }
        if let Some(t) = &self.thermal {
            let _ = writeln!(o, "Thermal management (report only)");
            for (n, q) in &t.sources {
                let _ = writeln!(o, "  heat {:>10.0} W  {}", q, n);
            }
            let _ = writeln!(
                o,
                "  total heat {:.1} kW; air {:.1} degC static, {:.1} degC total; coolant {:.1} degC",
                t.heat_w / 1000.0,
                t.air_static_k - 273.15,
                t.air_total_k - 273.15,
                t.coolant_k - 273.15
            );
            let _ = writeln!(
                o,
                "  cooling air {:.3} kg/s, UA {:.0} W/K, exchanger face {:.3} m2",
                t.air_mass_flow_kg_s, t.ua_w_k, t.face_area_m2
            );
            match t.capture_area_m2 {
                Some(a) => {
                    let _ = writeln!(
                        o,
                        "  inlet capture area {:.4} m2; cooling drag {:.1} N ({:.0} W at flight speed)",
                        a, t.cooling_drag_n, t.cooling_drag_power_w
                    );
                }
                None => {
                    let _ = writeln!(o, "  no ram air at zero speed");
                }
            }
            let _ = writeln!(
                o,
                "  fan power for the same flow with no ram {:.0} W",
                t.fan_power_w
            );
            if let (Some(r), Some(l)) = (t.pack_rise_k, t.pack_time_to_limit_s) {
                let _ = writeln!(
                    o,
                    "  uncooled battery pack: +{:.1} K over the leg, {:.0} s to the limit",
                    r, l
                );
            }
            for n in &t.notes {
                let _ = writeln!(o, "  note: {n}");
            }
        }
        if o.is_empty() {
            o.push_str(
                "[subsystems] has no sections to report (add [subsystems.fuel], .electrical, .hydraulics or .thermal).\n",
            );
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(got: f64, want: f64, rel: f64) {
        assert!(
            (got - want).abs() <= rel * want.abs().max(1e-12),
            "got {got}, want {want}"
        );
    }

    fn tank(name: &str, kind: TankKind, cap_kg: f64, rho: f64, x: f64, g: u32) -> Tank {
        Tank {
            name: name.into(),
            kind,
            volume_m3: cap_kg / (rho * kind.usable_fraction()),
            x_cg_m: x,
            burn_group: Some(g),
        }
    }

    fn spec(tanks: Vec<Tank>, fuel: f64) -> FuelSpec {
        FuelSpec {
            kind: FuelKind::JetA1,
            density_kg_m3: Some(800.0),
            fuel_mass_kg: Some(fuel),
            trapped_fraction: 0.0,
            expansion_fraction: 0.0,
            max_fuel_flow_kg_s: None,
            loading: Loading::Proportional,
            tanks,
        }
    }

    /// Raymer Table 10.5 lists Jet A-1 at 15 degC as 6.70 lb/gal and 803 kg/m3, avgas 5.93 lb/gal and
    /// 710 kg/m3; the SI and gallon columns must agree.
    #[test]
    fn table_10_5_columns_agree() {
        for (k, lb_gal) in [
            (FuelKind::JetA1, 6.70),
            (FuelKind::Avgas, 5.93),
            (FuelKind::Jp4, 6.32),
            (FuelKind::Jp5, 6.78),
            (FuelKind::Jp8, 6.74),
            (FuelKind::Jp10, 7.85),
        ] {
            let got = k.density_kg_m3() * L_PER_GAL / 1000.0 * LB_PER_KG;
            close(got, lb_gal, 0.006);
        }
    }

    #[test]
    fn usable_fractions_are_the_rule_of_thumb() {
        assert_eq!(TankKind::WingIntegral.usable_fraction(), 0.85);
        assert_eq!(TankKind::FuselageIntegral.usable_fraction(), 0.92);
        assert_eq!(TankKind::WingBladder.usable_fraction(), 0.77);
        assert_eq!(TankKind::FuselageBladder.usable_fraction(), 0.83);
    }

    #[test]
    fn tank_volume_from_fuel_mass_density_and_allowance() {
        // 1000 kg of Jet A-1 (803 kg/m3) with 4 percent expansion room.
        let mut f = spec(
            vec![tank("w", TankKind::WingIntegral, 1100.0, 803.0, 3.0, 0)],
            1000.0,
        );
        f.density_kg_m3 = None;
        f.expansion_fraction = 0.04;
        let r = f.report(&Subsystems::default(), Sizing::default()).unwrap();
        close(r.fuel_volume_m3, 1000.0 / 803.0, 1e-12);
        close(r.required_usable_m3, 1000.0 / 803.0 * 1.04, 1e-12);
        assert!(r.volume_margin > 1.0);
    }

    #[test]
    fn sequential_burn_moves_the_cg_to_the_last_tank() {
        let f = spec(
            vec![
                tank("fwd", TankKind::WingIntegral, 100.0, 800.0, 2.0, 0),
                tank("aft", TankKind::WingIntegral, 100.0, 800.0, 4.0, 1),
            ],
            200.0,
        );
        let r = f.report(&Subsystems::default(), Sizing::default()).unwrap();
        close(r.cg_travel[0].x_cg_m, 3.0, 1e-9);
        // Half the fuel gone: the forward tank is empty, only the aft tank is left.
        close(r.cg_travel[2].x_cg_m, 4.0, 1e-9);
        close(r.cg_travel[2].fuel_kg, 100.0, 1e-9);
        close(r.cg_min_m, 3.0, 1e-9);
        close(r.cg_max_m, 4.0, 1e-9);
    }

    #[test]
    fn same_group_burns_in_proportion() {
        let f = spec(
            vec![
                tank("l", TankKind::WingIntegral, 100.0, 800.0, 2.0, 0),
                tank("r", TankKind::WingIntegral, 100.0, 800.0, 2.0, 0),
                tank("c", TankKind::FuselageIntegral, 50.0, 800.0, 5.0, 1),
            ],
            250.0,
        );
        let r = f.report(&Subsystems::default(), Sizing::default()).unwrap();
        // 200 kg burned from the wing pair, 50 kg of centre fuel left.
        close(r.cg_travel[4].fuel_kg, 0.0, 1.0);
        close(
            r.cg_travel[0].x_cg_m,
            (200.0 * 2.0 + 50.0 * 5.0) / 250.0,
            1e-9,
        );
    }

    #[test]
    fn trapped_fuel_never_burns() {
        let mut f = spec(
            vec![tank("w", TankKind::WingIntegral, 200.0, 800.0, 3.0, 0)],
            100.0,
        );
        f.trapped_fraction = 0.01;
        let r = f.report(&Subsystems::default(), Sizing::default()).unwrap();
        close(r.trapped_kg, 1.0, 1e-12);
        close(r.cg_travel[4].fuel_kg, 1.0, 1e-9);
    }

    #[test]
    fn last_burned_first_loading_leaves_early_tanks_empty() {
        let mut f = spec(
            vec![
                tank("fwd", TankKind::WingIntegral, 100.0, 800.0, 2.0, 0),
                tank("aft", TankKind::WingIntegral, 100.0, 800.0, 4.0, 1),
            ],
            100.0,
        );
        f.loading = Loading::LastBurnedFirst;
        let r = f.report(&Subsystems::default(), Sizing::default()).unwrap();
        close(r.cg_travel[0].x_cg_m, 4.0, 1e-9);
    }

    #[test]
    fn pump_is_one_and_a_half_times_max_flow() {
        let mut f = spec(
            vec![tank("w", TankKind::WingIntegral, 200.0, 800.0, 3.0, 0)],
            100.0,
        );
        f.max_fuel_flow_kg_s = Some(0.4);
        let r = f.report(&Subsystems::default(), Sizing::default()).unwrap();
        close(r.pump_kg_s.unwrap(), 0.6, 1e-12);
        close(r.pump_l_min.unwrap(), 0.6 / 800.0 * 60_000.0, 1e-12);
    }

    #[test]
    fn book_weight_equations_by_hand() {
        // Roskam Part V Eq. 6.15 with 1000 lb of avgas: 0.40 * 1000 / 5.87 = 68.14 lb.
        let w = fuel_system_weights(
            WeightBasis::Ga,
            FuelKind::Avgas,
            1000.0 * KG_PER_LB,
            100.0,
            50.0,
            2,
            2,
        );
        close(w[1].1 * LB_PER_KG, 0.40 * 1000.0 / 5.87, 1e-9);
        // Eq. 6.23: 3.2 (Wf/Kfsp)^0.727 = 134.08 lb.
        close(w[2].1 * LB_PER_KG, 134.0757, 1e-5);
        // Raymer Eq. 15.53 with Vt = 100 gal, Vi = 50 gal, Nt = 2, Neng = 2.
        close(w[0].1 * LB_PER_KG, 80.2397, 1e-5);
        // Raymer Eq. 15.34 with the same tanks.
        let t = fuel_system_weights(
            WeightBasis::Transport,
            FuelKind::JetA1,
            1000.0,
            100.0,
            50.0,
            2,
            2,
        );
        close(t[0].1 * LB_PER_KG, 36.9436, 1e-5);
    }

    #[test]
    fn missing_fuel_mass_and_tanks_are_reported() {
        let mut f = spec(vec![], 10.0);
        assert!(f.report(&Subsystems::default(), Sizing::default()).is_err());
        f.fuel_mass_kg = None;
        f.tanks = vec![tank("w", TankKind::WingIntegral, 200.0, 800.0, 3.0, 0)];
        assert!(f.report(&Subsystems::default(), Sizing::default()).is_err());
        let r = f
            .report(
                &Subsystems::default(),
                Sizing {
                    w0_kg: None,
                    fuel_kg: Some(50.0),
                },
            )
            .unwrap();
        close(r.fuel_kg, 50.0, 1e-12);
    }

    #[test]
    fn too_small_tanks_are_flagged() {
        let f = spec(
            vec![tank("w", TankKind::WingIntegral, 100.0, 800.0, 3.0, 0)],
            200.0,
        );
        let r = f.report(&Subsystems::default(), Sizing::default()).unwrap();
        assert!(r.volume_margin < 1.0);
        assert!(!r.notes.is_empty());
    }

    #[test]
    fn project_table_parses_and_rejects_unknown_keys() {
        let t: Subsystems = toml::from_str(
            "engines = 2\n[fuel]\nkind = \"jp8\"\n[[fuel.tanks]]\nname = \"a\"\nkind = \"wing_bladder\"\nvolume_m3 = 1.0\nx_cg_m = 2.0\n",
        )
        .unwrap();
        assert_eq!(t.fuel.unwrap().tanks.len(), 1);
        assert!(toml::from_str::<Subsystems>("bogus = 1").is_err());
    }

    /// Roskam Part IV Fig. 7.4 gives the McDD DC-10 load summaries (VA) for three phases; the printed
    /// totals are 69,800, 143,700 and 140,000 VA. The book then picks 90 kVA generators: two carry the
    /// maximum load and a third is the spare, so three are installed.
    fn dc10() -> ElectricalSpec {
        let rows: [(&str, f64, f64, f64); 15] = [
            ("exterior lighting", 2600.0, 3850.0, 200.0),
            ("flight compartment lighting", 650.0, 1200.0, 1200.0),
            ("passenger cabin lighting", 13400.0, 14200.0, 14700.0),
            ("galley", 30000.0, 84000.0, 84000.0),
            ("toilets", 3100.0, 0.0, 6100.0),
            ("entertainment", 50.0, 0.0, 3000.0),
            ("windshield heating", 1000.0, 6000.0, 7200.0),
            ("avionics", 5300.0, 7400.0, 7250.0),
            ("air conditioning", 1600.0, 1600.0, 1600.0),
            ("fuel", 0.0, 6500.0, 6500.0),
            ("hydraulic", 0.0, 8800.0, 0.0),
            ("flight control", 1250.0, 2000.0, 2000.0),
            ("electrical power (converted DC)", 7900.0, 7900.0, 6000.0),
            ("cargo handling", 2750.0, 0.0, 0.0),
            ("miscellaneous", 200.0, 250.0, 250.0),
        ];
        ElectricalSpec {
            generator_kva: 90.0,
            generator_derating: 1.0,
            power_factor: 0.8,
            battery_minutes: 30.0,
            battery_wh_per_kg: 150.0,
            battery_usable_fraction: 0.8,
            routing_length_m: None,
            avionics_weight_kg: None,
            loads: rows
                .iter()
                .map(|&(n, g, t, c)| ElectricalLoad {
                    name: n.into(),
                    essential: matches!(
                        n,
                        "avionics" | "flight control" | "fuel" | "flight compartment lighting"
                    ),
                    ground_loading: g,
                    takeoff_climb: t,
                    cruise: c,
                    ..Default::default()
                })
                .collect(),
        }
    }

    #[test]
    fn dc10_load_tables_sum_to_the_printed_totals() {
        let r = dc10().report(WeightBasis::Transport, None).unwrap();
        close(r.phases[0].total_va, 69_800.0, 1e-12);
        close(r.phases[3].total_va, 143_700.0, 1e-12);
        close(r.phases[4].total_va, 140_000.0, 1e-12);
        assert_eq!(r.peak_phase, PowerPhase::TakeoffClimb);
        close(r.peak_va, 143_700.0, 1e-12);
    }

    #[test]
    fn dc10_needs_two_90_kva_generators_and_installs_three() {
        let r = dc10().report(WeightBasis::Transport, None).unwrap();
        assert_eq!(r.generators_for_peak, 2);
        assert_eq!(r.generators_installed, 3);
        assert!(r.one_generator_carries_essential);
        close(r.installed_kva, 270.0, 1e-12);
    }

    #[test]
    fn battery_energy_from_essential_load() {
        let mut e = dc10();
        e.loads.retain(|l| l.name == "avionics");
        e.loads[0].essential = true;
        let r = e.report(WeightBasis::Transport, None).unwrap();
        // 7400 VA x 0.8 pf x 0.5 h / 0.8 usable = 3700 Wh at 150 Wh/kg.
        close(r.battery_wh, 3700.0, 1e-9);
        close(r.battery_kg, 3700.0 / 150.0, 1e-9);
    }

    #[test]
    fn raymer_and_roskam_electrical_weights_by_hand() {
        let mut e = dc10();
        e.routing_length_m = Some(30.0);
        e.avionics_weight_kg = Some(1000.0);
        let r = e.report(WeightBasis::Transport, Some(500.0)).unwrap();
        let ft: f64 = 30.0 / 0.3048;
        let want15_39 = 7.291 * 270.0_f64.powf(0.782) * ft.powf(0.346) * 3.0_f64.powf(0.10);
        close(r.weights[0].1 * LB_PER_KG, want15_39, 1e-9);
        let want7_15 = 1163.0 * (1500.0 * LB_PER_KG / 1000.0).powf(0.506);
        close(r.weights[1].1 * LB_PER_KG, want7_15, 1e-9);
    }

    fn hyd() -> HydraulicsSpec {
        HydraulicsSpec {
            pressure_mpa: 20.7,
            pump_efficiency: 0.85,
            pumps: 2,
            control_functions: 5.0,
            fuselage_length_m: Some(30.0),
            span_m: Some(35.0),
            design_mach: Some(0.8),
            k_h: 0.05,
            loads: vec![
                HydraulicLoad {
                    name: "gear".into(),
                    flow_l_min: 40.0,
                    phases: vec![PowerPhase::DescentLand],
                },
                HydraulicLoad {
                    name: "controls".into(),
                    flow_l_min: 60.0,
                    phases: vec![PowerPhase::TakeoffClimb, PowerPhase::DescentLand],
                },
            ],
        }
    }

    #[test]
    fn hydraulic_peak_is_in_landing_and_power_is_pressure_times_flow() {
        let r = hyd()
            .report(&Subsystems::default(), Sizing::default())
            .unwrap();
        assert_eq!(r.peak_phase, PowerPhase::DescentLand);
        close(r.peak_flow_l_min, 100.0, 1e-12);
        // 20.7 MPa x 100 L/min = 20.7e6 x 1.6667e-3 m3/s = 34.5 kW; shaft at 85 percent.
        close(r.hydraulic_kw, 34.5, 1e-9);
        close(r.shaft_kw, 34.5 / 0.85, 1e-9);
        // Two pumps: each carries the full peak so one can fail.
        close(r.pump_flow_l_min, 100.0, 1e-12);
        // Raymer Eq. 15.38 by hand: 0.2673 x 5 x ((30+35)/0.3048)^0.937.
        close(
            r.weights[0].1 * LB_PER_KG,
            0.2673 * 5.0 * (65.0_f64 / 0.3048).powf(0.937),
            1e-9,
        );
    }

    #[test]
    fn ga_hydraulic_weight_uses_takeoff_mass() {
        let s = Subsystems {
            weight_basis: WeightBasis::Ga,
            mtow_kg: Some(1000.0),
            ..Default::default()
        };
        let r = hyd().report(&s, Sizing::default()).unwrap();
        close(
            r.weights[0].1 * LB_PER_KG,
            0.05 * (1000.0 * LB_PER_KG).powf(0.8) * 0.8_f64.sqrt(),
            1e-9,
        );
    }

    #[test]
    fn ga_electrical_weight_is_raymer_15_56() {
        let mut e = dc10();
        e.avionics_weight_kg = Some(20.0);
        let r = e.report(WeightBasis::Ga, Some(30.0)).unwrap();
        close(
            r.weights[0].1 * LB_PER_KG,
            12.57 * (50.0 * LB_PER_KG).powf(0.51),
            1e-9,
        );
    }

    fn thermal_spec() -> ThermalSpec {
        ThermalSpec {
            altitude_m: 0.0,
            speed_m_s: 60.0,
            delta_isa_k: 0.0,
            coolant_temp_c: 60.0,
            effectiveness: 0.6,
            face_velocity_m_s: 8.0,
            exit_velocity_ratio: 0.8,
            fan_pressure_pa: 500.0,
            fan_efficiency: 0.5,
            reference_thrust_n: None,
            sources: vec![],
            battery_pack: None,
        }
    }

    fn src(name: &str, p: f64, eta: f64) -> HeatSource {
        HeatSource {
            name: name.into(),
            power_w: p,
            efficiency: eta,
            heat_w: None,
        }
    }

    /// Raymer Ch. 20: a motor controller loses about 2 percent of the electrical energy as waste heat.
    #[test]
    fn controller_at_98_percent_loses_2_percent_of_its_input() {
        let s = src("controller", 100_000.0, 0.98);
        let input = 100_000.0 / 0.98;
        close(s.heat() / input, 0.02, 1e-12);
    }

    #[test]
    fn direct_heat_overrides_efficiency() {
        let mut s = src("x", 1000.0, 0.5);
        s.heat_w = Some(42.0);
        close(s.heat(), 42.0, 1e-12);
    }

    #[test]
    fn evtol_pack_heat_and_heat_up_by_hand() {
        let mut t = thermal_spec();
        t.speed_m_s = 0.0;
        t.battery_pack = Some(BatteryPack {
            power_w: 200_000.0,
            efficiency: 0.95,
            mass_kg: 300.0,
            specific_heat_j_kg_k: 1000.0,
            duration_s: 120.0,
            start_temp_c: 25.0,
            limit_temp_c: 55.0,
        });
        let r = t.report().unwrap();
        let q = 200_000.0 * (1.0 / 0.95 - 1.0);
        close(r.heat_w, q, 1e-12);
        close(r.pack_rise_k.unwrap(), q * 120.0 / 300_000.0, 1e-12);
        close(r.pack_time_to_limit_s.unwrap(), 300_000.0 * 30.0 / q, 1e-12);
        assert!(r.capture_area_m2.is_none());
        assert_eq!(r.cooling_drag_n, 0.0);
    }

    #[test]
    fn heat_exchanger_energy_balance_closes() {
        let mut t = thermal_spec();
        t.sources = vec![
            src("motor", 150_000.0, 0.95),
            src("inverter", 150_000.0, 0.98),
        ];
        let r = t.report().unwrap();
        // Sea-level ISA static temperature is 288.15 K; ram rise is V^2 / 2 cp = 1.79 K at 60 m/s.
        close(r.air_static_k, 288.15, 1e-9);
        close(r.air_total_k, 288.15 + 3600.0 / 2010.0, 1e-9);
        // Q = effectiveness x mdot x cp x (T_coolant - T_air_total).
        let back = 0.6 * r.air_mass_flow_kg_s * CP_AIR * (r.coolant_k - r.air_total_k);
        close(back, r.heat_w, 1e-9);
        // Capture area: mdot / (rho V); face area: mdot / (rho x 8).
        let rho = crate::atmosphere::isa(0.0).density;
        close(
            r.capture_area_m2.unwrap(),
            r.air_mass_flow_kg_s / (rho * 60.0),
            1e-9,
        );
        close(r.face_area_m2, r.air_mass_flow_kg_s / (rho * 8.0), 1e-9);
        // Momentum drag with an 80 percent exit velocity ratio.
        close(r.cooling_drag_n, r.air_mass_flow_kg_s * 60.0 * 0.2, 1e-9);
        // NTU of a 0.6 effectiveness exchanger with Cr = 0.
        close(
            r.ua_w_k,
            -(0.4_f64).ln() * r.air_mass_flow_kg_s * CP_AIR,
            1e-9,
        );
    }

    #[test]
    fn hot_day_and_altitude_change_the_air_flow() {
        let mut t = thermal_spec();
        t.sources = vec![src("motor", 100_000.0, 0.95)];
        let cool = t.report().unwrap().air_mass_flow_kg_s;
        t.delta_isa_k = 20.0;
        let hot = t.report().unwrap().air_mass_flow_kg_s;
        assert!(hot > cool);
    }

    #[test]
    fn coolant_colder_than_the_air_is_an_error() {
        let mut t = thermal_spec();
        t.sources = vec![src("motor", 1000.0, 0.9)];
        t.coolant_temp_c = 10.0;
        assert!(t.report().is_err());
    }

    #[test]
    fn drag_fraction_note_cites_the_reference_thrust() {
        let mut t = thermal_spec();
        t.sources = vec![src("motor", 100_000.0, 0.95)];
        t.reference_thrust_n = Some(2000.0);
        let r = t.report().unwrap();
        close(
            r.drag_fraction_of_thrust.unwrap(),
            r.cooling_drag_n / 2000.0,
            1e-12,
        );
        assert!(r.notes[0].contains("6%"));
    }
}
