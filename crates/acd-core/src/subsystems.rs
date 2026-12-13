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

/// Everything the `acd subsystems` command prints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SubsystemsReport {
    pub fuel: Option<FuelReport>,
}

impl Subsystems {
    pub fn report(&self, sizing: Sizing) -> Result<SubsystemsReport, String> {
        self.check()?;
        let fuel = match &self.fuel {
            Some(f) => Some(f.report(self, sizing)?),
            None => None,
        };
        Ok(SubsystemsReport { fuel })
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
        if o.is_empty() {
            o.push_str("[subsystems] has no sections to report (add [subsystems.fuel]).\n");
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
}
