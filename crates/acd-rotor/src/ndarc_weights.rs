//! Empty-weight prediction for helicopters, compound helicopters and tiltrotors from the AFDD parametric
//! weight equations of NDARC (Johnson, "NDARC: NASA Design and Analysis of Rotorcraft", NASA/TP-2015-218751,
//! chapter 27, April 2015, printed pp. 223-241). The equations are regressions on existing turbine-powered
//! helicopters and tiltrotors (inputs in pounds, feet, feet per second, horsepower and rpm; the module
//! converts from SI). Equations used, with the NDARC section:
//!
//! * rotor blades and hub (27-2, AFDD82), rotor brake (27-7.4)
//! * gear box and rotor shaft (AFDD00) and interconnect drive shaft (AFDD82) (27-7.4)
//! * fuselage basic structure (27-4, AFDD82) with 6% crashworthiness
//! * helicopter horizontal and vertical tail and tail rotor (27-3, AFDD82); tiltrotor tails (27-3)
//! * engine accessories, engine support, air induction and cowling (27-6, 27-7.1, AFDD82)
//! * fuel tank and plumbing (27-7.3, AFDD82)
//! * rotary-wing flight controls: non-boosted, boost and boosted (27-8, AFDD82)
//! * wing (27-1.2, AFDD93 parametric aircraft wing)
//! * alighting gear: fractional method (27-5), 0.0325 W_MTO plus retraction 8% and crashworthiness 14%
//!
//! Not predicted by NDARC (its Table 27-20 gives typical fixed weights for medium to heavy aircraft):
//! cockpit controls, automatic flight control, auxiliary power, instruments, hydraulic equipment, electrical,
//! avionics, furnishings, environmental control, anti-icing and load handling. They are one `fixed_equipment`
//! input (kg). Its default is `FIXED_EQUIPMENT_FRACTION` of gross weight, fitted on the 46 turboshaft
//! helicopters of `data/aircraft` (empty weight minus the parametric groups of this module, median over the
//! fleet; the table midpoints scaled to the aircraft size overpredict by about 60% for the S-76).
//!
//! Geometry the project does not carry (tail areas, fuselage length and wetted area, nacelle area) comes
//! from ratios documented at each use and can be overridden by `[ndarc]` fields.
//!
//! NDARC reports 5.3% average error for the sum of the parametric groups (42 aircraft) and 8 to 25% for
//! individual groups; the fixed equipment and the geometry ratios add to that.

use crate::atmosphere::G0;
use crate::rotorcraft::{group_sizes, RotorRole, VtolError, VtolKind, VtolProject};
use serde::{Deserialize, Serialize};

const LB: f64 = 2.204_622_6;
const FT: f64 = 3.280_84;
const FT2: f64 = FT * FT;
const HP: f64 = 1.0 / 745.7;

/// Median of (empty weight minus the parametric groups) over W_MTO for the 46 turboshaft helicopters of the
/// fleet database (rotor sigma 0.08, tip speed 215 m/s, 4 blades and 12% fuel assumed for them); the spread
/// is large (standard deviation 0.116, interquartile range about 0.13 to 0.23).
pub const FIXED_EQUIPMENT_FRACTION: f64 = 0.167;

/// Inputs of the NDARC weight model that the rest of the project does not carry. All optional.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NdarcInputs {
    /// Design ultimate flight load factor n_z (limit factor times 1.5; NDARC examples use about 3.5).
    #[serde(default = "d_nz")]
    pub ultimate_load_factor: f64,
    /// Rotor flap natural frequency per rev for the weight estimate (articulated 1.04 to 1.15, hingeless
    /// 1.1 to 1.2; the coning frequency for teetering and gimballed rotors).
    #[serde(default = "d_nu")]
    pub flap_frequency: f64,
    /// Fuselage length (m). Default: 1.95 R for a helicopter, 3.2 R for a tiltrotor (V-22 3.0 R, AW609 3.4 R).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuselage_length: Option<f64>,
    /// Fuselage wetted area (m2). Default 0.45 l^2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuselage_wetted_area: Option<f64>,
    /// Weight of every group NDARC does not predict (kg); see the module note for the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_equipment: Option<f64>,
    /// Bare engine specific power (W per N of engine weight; 500 is about 5 kW/kg).
    #[serde(default = "d_esp")]
    pub engine_specific_power: f64,
    /// Engine output shaft speed (rpm) for the gear box equation.
    #[serde(default = "d_rpm")]
    pub engine_output_rpm: f64,
    /// Drive system power limit (MCP) as a fraction of the installed takeoff power.
    #[serde(default = "d_mcp")]
    pub drive_limit_fraction: f64,
    /// Retractable landing gear. Default: skids or fixed gear for a helicopter, retractable otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retractable_gear: Option<bool>,
}
fn d_nz() -> f64 {
    3.5
}
fn d_nu() -> f64 {
    1.10
}
fn d_esp() -> f64 {
    500.0
}
fn d_rpm() -> f64 {
    6000.0
}
fn d_mcp() -> f64 {
    0.9
}
impl Default for NdarcInputs {
    fn default() -> Self {
        NdarcInputs {
            ultimate_load_factor: d_nz(),
            flap_frequency: d_nu(),
            fuselage_length: None,
            fuselage_wetted_area: None,
            fixed_equipment: None,
            engine_specific_power: d_esp(),
            engine_output_rpm: d_rpm(),
            drive_limit_fraction: d_mcp(),
            retractable_gear: None,
        }
    }
}

impl NdarcInputs {
    pub fn validate(&self) -> Result<(), VtolError> {
        let ok = self.ultimate_load_factor >= 1.0
            && self.flap_frequency >= 1.0
            && self.engine_specific_power > 0.0
            && self.engine_output_rpm > 0.0
            && self.drive_limit_fraction > 0.0
            && self.drive_limit_fraction <= 1.0
            && self.fuselage_length.is_none_or(|x| x > 0.0)
            && self.fuselage_wetted_area.is_none_or(|x| x > 0.0)
            && self.fixed_equipment.is_none_or(|x| x >= 0.0);
        if ok {
            Ok(())
        } else {
            Err(VtolError::Invalid(
                "[ndarc]: ultimate_load_factor and flap_frequency >= 1, positive speeds and lengths, drive_limit_fraction in (0, 1]".into(),
            ))
        }
    }
}

/// One weight line.
#[derive(Clone, Debug, Serialize)]
pub struct WeightLine {
    pub name: &'static str,
    pub kg: f64,
    /// `powerplant` (engines, nacelle, drive system, fuel system) or `structure`.
    pub group: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct NdarcWeights {
    pub lines: Vec<WeightLine>,
    pub empty_kg: f64,
    pub powerplant_kg: f64,
    pub structure_kg: f64,
}

/// Predicted empty weight at gross weight `weight_n` with installed takeoff power `installed_w` and mission
/// fuel `fuel_kg`.
pub fn ndarc_weights(
    p: &VtolProject,
    weight_n: f64,
    installed_w: f64,
    fuel_kg: f64,
) -> Result<NdarcWeights, VtolError> {
    let nd = p.ndarc.clone().unwrap_or_default();
    let helicopter = matches!(p.kind, VtolKind::Helicopter | VtolKind::Compound);
    let area = weight_n / p.disk_loading;
    let groups = group_sizes(p, area)?;
    let main: Vec<_> = groups
        .iter()
        .filter(|g| g.role != RotorRole::Cruise)
        .collect();
    let n_rotor: u32 = main.iter().map(|g| g.count).sum();
    let g0 = main[0];
    // Rotor radius that goes with the disk area at this weight (a fixed `radius_m` is an OML hint only).
    let r_m = (area / (n_rotor as f64 * std::f64::consts::PI)).sqrt();
    let nb = g0.blades as f64;
    let rg = p
        .rotors
        .iter()
        .find(|r| r.role != RotorRole::Cruise)
        .unwrap();
    let nr = n_rotor as f64;

    let w_lb = weight_n / G0 * LB;
    let r_ft = r_m * FT;
    let chord_ft = rg.solidity * std::f64::consts::PI * r_m / nb * FT;
    let vtip = rg.tip_speed * FT;
    let rpm = rg.tip_speed / r_m * 60.0 / (2.0 * std::f64::consts::PI);
    let nu = nd.flap_frequency;
    let eng_n = p.requirements.engines as f64;
    let tilt = p.rotors.iter().any(|r| r.role == RotorRole::Tilt);
    let mcp_hp = installed_w * HP * nd.drive_limit_fraction;

    let mut l: Vec<(&'static str, f64, &'static str)> = Vec::new();
    // Rotor group (AFDD82).
    let w_blade = 0.02606
        * nr
        * nb.powf(0.6592)
        * r_ft.powf(1.3371)
        * chord_ft.powf(0.9959)
        * vtip.powf(0.6682)
        * nu.powf(2.5279);
    let w_hub = 0.003722
        * nr
        * nb.powf(0.2807)
        * r_ft.powf(1.5377)
        * vtip.powf(0.4290)
        * nu.powf(2.1414)
        * (w_blade / nr).powf(0.5505);
    l.push(("Rotor blades", w_blade, "structure"));
    l.push(("Rotor hubs", w_hub, "structure"));

    // Tail (helicopter: tail rotor and AFDD82 tails; tiltrotor: tails from the dive speed).
    let disk_ft2 = area * FT2;
    if helicopter {
        let r_tr = 0.2 * r_ft;
        l.push((
            "Tail rotor",
            1.3778 * r_tr.powf(0.0897) * (mcp_hp * r_ft / vtip).powf(0.8951),
            "structure",
        ));
        let (s_ht, s_vt) = (0.020 * disk_ft2, 0.025 * disk_ft2);
        let w_ht = 0.7176 * s_ht.powf(1.1881) * 4.0_f64.powf(0.3173);
        let w_vt = 1.0460 * 1.6311 * s_vt.powf(0.9441) * 1.5_f64.powf(0.5332);
        l.push(("Tail surfaces", w_ht + w_vt, "structure"));
    } else if let Some(w) = &p.wing {
        let s_wing_ft2 = weight_n / w.wing_loading * FT2;
        let vmax_kt = 1.15 * p.requirements.cruise_speed.max(p.requirements.max_speed) * 1.943_84;
        let vdive = 1.25 * vmax_kt;
        let s_tail = 0.12 * s_wing_ft2;
        let one = s_tail * (0.00395 * s_tail.powf(0.2) * vdive - 0.4885);
        l.push(("Tail surfaces", 2.0 * one.max(0.0), "structure"));
    }

    // Drive system (AFDD00 gear box and rotor shafts; AFDD82 interconnect shaft; rotor brake).
    let gbrs =
        95.7634 * nr.powf(0.38553) * mcp_hp.powf(0.78137) * nd.engine_output_rpm.powf(0.09899)
            / rpm.powf(0.80686);
    l.push(("Gear boxes and rotor shafts", gbrs, "powerplant"));
    if !helicopter && n_rotor >= 2 {
        let q_ds = mcp_hp / rpm;
        let x_hub = 2.4 * r_ft;
        l.push((
            "Interconnect drive shaft",
            1.166 * q_ds.powf(0.3828) * x_hub.powf(1.0455) * (0.01_f64 * 60.0).powf(0.2693),
            "powerplant",
        ));
    }
    l.push((
        "Rotor brake",
        0.000871 * w_blade * (0.01 * vtip).powi(2),
        "powerplant",
    ));

    // Fuselage (AFDD82 basic structure plus 6% crashworthiness).
    let ell_ft = nd.fuselage_length.map(|x| x * FT).unwrap_or(if helicopter {
        1.95 * r_ft
    } else {
        3.2 * r_ft
    });
    let s_body = nd
        .fuselage_wetted_area
        .map(|x| x * FT2)
        .unwrap_or(0.45 * ell_ft * ell_ft);
    let basic = 5.896
        * (w_lb / 1000.0).powf(0.4908)
        * nd.ultimate_load_factor.powf(0.1323)
        * s_body.powf(0.2544)
        * ell_ft.powf(0.6100);
    l.push(("Fuselage", basic * 1.06, "structure"));

    // Wing (AFDD93 parametric aircraft wing; a tiltrotor wing sized by stiffness is heavier than this trend).
    if let Some(w) = &p.wing {
        let s_ft2 = weight_n / w.wing_loading * FT2;
        let ar = 1.0 / (std::f64::consts::PI * 0.8 * w.k.max(1e-3));
        let wing = 5.66411
            * (w_lb / 1000.0).powf(0.847)
            * nd.ultimate_load_factor.powf(0.39579)
            * s_ft2.powf(0.21754)
            * ar.powf(0.50016)
            * ((1.0 + 0.7) / 0.20_f64).powf(0.09359);
        l.push(("Wing", wing, "structure"));
    }

    // Engines (bare weight from the specific power) and engine system, nacelle and air induction (AFDD82).
    let w_eng = installed_w / nd.engine_specific_power / G0 * LB;
    let w_each = w_eng / eng_n;
    l.push(("Engines", w_eng, "powerplant"));
    let lub = 1.4799;
    l.push((
        "Engine accessories",
        2.0088 * lub * w_each.powf(0.5919) * eng_n.powf(0.7858),
        "powerplant",
    ));
    let f_air = 0.3;
    let support = 0.0412 * w_each.powf(1.1433) * eng_n.powf(1.3762);
    l.push(("Engine support", (1.0 - f_air) * support, "powerplant"));
    l.push(("Air induction", f_air * support, "powerplant"));
    // Nacelle wetted area: 0.4 N (bare engine kg)^0.6 m2 (a geometry estimate of this module).
    let s_nac = 0.4 * eng_n * (w_each / LB).powf(0.6) * FT2;
    l.push(("Engine cowling", 0.2315 * s_nac.powf(1.3476), "powerplant"));

    // Landing gear, fractional method.
    let retract = nd.retractable_gear.unwrap_or(!helicopter);
    let lg = 0.0325 * w_lb;
    let lg_total = if retract { lg * 1.08 * 1.14 } else { lg * 1.14 };
    l.push(("Landing gear", lg_total, "structure"));

    // Fuel system: two tanks (fuel density 0.8 kg/L); plumbing with the takeoff fuel flow.
    let sfc = p.masses.specific_fuel_consumption.unwrap_or(0.33);
    let gallons = fuel_kg / 0.8 * 0.264_172;
    let n_tank = 2.0;
    let tank = 0.4341 * (gallons / n_tank).max(0.0).powf(0.7717) * n_tank.powf(0.5897);
    let flow_lb_hr = sfc * installed_w / 1000.0 * LB;
    let plumb = 50.0 + 2.0 * (0.01 * n_tank + 0.06 * eng_n) * (flow_lb_hr / eng_n).powf(0.866);
    l.push(("Fuel tanks", tank, "powerplant"));
    l.push(("Fuel plumbing", plumb, "powerplant"));

    // Rotary-wing flight controls (AFDD82) and conversion controls (not in NDARC without inputs).
    let wfc = 0.2873 * (nr * nb).powf(0.6257) * chord_ft.powf(1.3286) * (0.01 * vtip).powf(2.1129);
    l.push((
        "Flight controls: boost mechanisms and hydraulics",
        wfc,
        "structure",
    ));
    l.push((
        "Flight controls: boosted",
        0.02324
            * (nr * nb).powf(1.0042)
            * nr.powf(0.1155)
            * chord_ft.powf(2.2296)
            * (0.01 * vtip).powf(3.1877),
        "structure",
    ));
    l.push((
        "Flight controls: non-boosted",
        2.1785 * w_lb.powf(0.3999) * nr.powf(1.3855),
        "structure",
    ));
    if tilt {
        // Tilt actuation is outside the NDARC equations; included in the fixed equipment.
    }

    // Everything NDARC does not predict: a fleet-fitted fraction of gross weight (see FIXED_EQUIPMENT_FRACTION).
    let mtow_kg = weight_n / G0;
    let fixed_kg = nd
        .fixed_equipment
        .unwrap_or(FIXED_EQUIPMENT_FRACTION * mtow_kg);
    l.push((
        "Fixed equipment (not predicted)",
        fixed_kg * LB,
        "structure",
    ));

    let lines: Vec<WeightLine> = l
        .into_iter()
        .map(|(name, lb, group)| WeightLine {
            name,
            kg: lb / LB,
            group,
        })
        .collect();
    let empty_kg: f64 = lines.iter().map(|x| x.kg).sum();
    let powerplant_kg: f64 = lines
        .iter()
        .filter(|x| x.group == "powerplant")
        .map(|x| x.kg)
        .sum();
    Ok(NdarcWeights {
        lines,
        empty_kg,
        powerplant_kg,
        structure_kg: empty_kg - powerplant_kg,
    })
}
