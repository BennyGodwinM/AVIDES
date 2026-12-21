//! Physics depth for vertical-lift projects: tilt-conversion corridor, multi-segment mission and rotor sanity checks.
//!
//! Sources (public): W. Johnson, *Helicopter Theory* (1980) ch. 2-5; J. G. Leishman, *Principles of Helicopter
//! Aerodynamics* 2nd ed. ch. 2-5; W. Johnson, *NASA Design and Analysis of Rotorcraft (NDARC)*, NASA/TP-2015-218751
//! (mission segment structure and fuel closure). Constants marked "unverified" are rule-of-thumb values that
//! were not checked against the cited text and should be confirmed before being relied on.
//!
//! The corridor model uses actuator-disk rotors and a parabolic wing polar. The rotor-wing interaction, nacelle
//! download and the rotor H-force are ignored.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::atmosphere::{isa_offset, Atmosphere, G0};
use crate::rotorcraft::{
    hover_induced_velocity, hover_power, power_cases, size, RotorRole, VtolError, VtolKind,
    VtolProject, VtolSolution,
};
use serde::{Deserialize, Serialize};

/// Wing maximum lift coefficient used when `[wing] cl_max` is absent (unverified: typical flapped tiltrotor wing 1.5-2).
pub const DEFAULT_CL_MAX: f64 = 1.5;
/// Rotor `C_T/sigma` above which a warning is raised (unverified: stall onset ~0.12-0.15; Johnson ch. 5 / Leishman ch. 5).
pub const CT_SIGMA_WARN: f64 = 0.12;
/// Rotor `C_T/sigma` above which the design is flagged as beyond the usual limit (unverified).
pub const CT_SIGMA_LIMIT: f64 = 0.15;
/// Hover tip Mach number above which noise/compressibility warnings are raised (unverified rule of thumb).
pub const HOVER_TIP_MACH_WARN: f64 = 0.75;
/// Advancing-tip Mach number limit in forward flight (unverified rule of thumb 0.85-0.9).
pub const ADV_TIP_MACH_LIMIT: f64 = 0.85;

// ---- project wrapper -----------------------------------------------------------------------------------

/// One mission segment (NDARC-style, TP-2015-218751 sec. 5; simplified).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    /// Takeoff hover (OGE) for `time_s`.
    Hover,
    /// Climb from `altitude` to `end_altitude` at `rate` (m/s); `speed` 0 means vertical climb.
    Climb,
    /// Level cruise for `distance_m` (or `time_s`) at `speed`.
    Cruise,
    /// Level loiter for `time_s` at `speed`.
    Loiter,
    /// Descent from `altitude` to `end_altitude` at `rate` (m/s).
    Descent,
    /// Reserve flight, flown like a cruise at `speed` for `distance_m` (or `time_s`).
    Reserve,
    /// Hover landing for `time_s`.
    Landing,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionSegment {
    #[serde(default)]
    pub name: Option<String>,
    pub kind: SegmentKind,
    #[serde(default)]
    pub time_s: f64,
    #[serde(default)]
    pub distance_m: f64,
    /// True airspeed (m/s). Default: cruise speed (cruise, reserve, climb, descent) or 0.7 x cruise speed (loiter; unverified).
    #[serde(default)]
    pub speed: Option<f64>,
    #[serde(default)]
    pub altitude: f64,
    #[serde(default)]
    pub end_altitude: Option<f64>,
    /// Climb or descent rate (m/s, positive).
    #[serde(default)]
    pub rate: f64,
    #[serde(default)]
    pub delta_isa: f64,
}

/// A vertical-lift project plus an optional `[[mission]]` list. The base `VtolProject` rejects unknown keys, so the
/// mission table is split off before the remaining text is parsed as a `VtolProject`; existing files stay valid.
#[derive(Clone, Debug)]
pub struct VtolExtProject {
    pub project: VtolProject,
    pub mission: Vec<MissionSegment>,
}

impl VtolExtProject {
    pub fn from_toml(s: &str) -> Result<Self, VtolError> {
        let mut v: toml::Value = toml::from_str(s)?;
        let mission = match v.as_table_mut().and_then(|t| t.remove("mission")) {
            Some(m) => m
                .try_into::<Vec<MissionSegment>>()
                .map_err(|e| VtolError::Invalid(format!("[[mission]]: {e}")))?,
            None => Vec::new(),
        };
        let text = toml::to_string(&v).map_err(|e| VtolError::Invalid(e.to_string()))?;
        let project = VtolProject::from_toml(&text)?;
        for (i, m) in mission.iter().enumerate() {
            let bad = |msg: &str| Err(VtolError::Invalid(format!("[[mission]] #{}: {msg}", i + 1)));
            if !(m.time_s >= 0.0 && m.distance_m >= 0.0 && m.rate >= 0.0) {
                return bad("time_s, distance_m and rate must be >= 0");
            }
            if m.speed.is_some_and(|s| !(s >= 0.0)) {
                return bad("speed must be >= 0");
            }
            match m.kind {
                SegmentKind::Hover | SegmentKind::Landing | SegmentKind::Loiter
                    if !(m.time_s > 0.0) =>
                {
                    return bad("needs time_s > 0")
                }
                SegmentKind::Cruise | SegmentKind::Reserve
                    if !(m.time_s > 0.0 || m.distance_m > 0.0) =>
                {
                    return bad("needs distance_m or time_s")
                }
                SegmentKind::Climb | SegmentKind::Descent
                    if !(m.rate > 0.0 && m.end_altitude.is_some()) =>
                {
                    return bad("needs rate > 0 and end_altitude")
                }
                _ => {}
            }
        }
        Ok(Self { project, mission })
    }
}

// ---- shared helpers ------------------------------------------------------------------------------------

struct RotorSet {
    n_lift: u32,
    n_tilt: u32,
    fm: f64,
    prop_eta: f64,
}

fn rotor_set(p: &VtolProject) -> RotorSet {
    let (mut n, mut nt) = (0u32, 0u32);
    let mut fm = 0.0;
    for r in p.rotors.iter().filter(|r| r.role != RotorRole::Cruise) {
        let w = r.count as f64;
        n += r.count;
        if r.role == RotorRole::Tilt {
            nt += r.count;
        }
        fm += w * r.figure_of_merit;
    }
    let nf = n.max(1) as f64;
    RotorSet {
        n_lift: n,
        n_tilt: nt,
        fm: fm / nf,
        prop_eta: p
            .rotors
            .iter()
            .map(|r| r.prop_efficiency)
            .fold(f64::INFINITY, f64::min),
    }
}

// ---- (1) tilt conversion corridor ----------------------------------------------------------------------

/// Trimmed level-flight state at one airspeed and nacelle tilt.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct TiltState {
    pub speed: f64,
    /// Nacelle tilt from vertical (0 = helicopter mode, 90 = airplane mode), degrees.
    pub tilt_deg: f64,
    pub cl: f64,
    pub wing_lift_n: f64,
    /// Total thrust of the tilting rotors (N).
    pub thrust_n: f64,
    pub drag_n: f64,
    pub power_w: f64,
    /// `L + T cos(tilt) - W` (N); zero by construction.
    pub vertical_residual_n: f64,
    /// `T sin(tilt) - D` (N); zero by construction.
    pub horizontal_residual_n: f64,
}

/// Fixed quantities for the corridor evaluation.
#[derive(Clone, Debug)]
pub struct CorridorContext {
    pub weight: f64,
    pub rho: f64,
    pub wing_area: f64,
    pub cd0: f64,
    pub k: f64,
    pub parasite_area: f64,
    pub cl_max: f64,
    /// Thrust the tilting rotors can deliver (N): `hover_margin x W` (assumption: no separate power limit).
    pub thrust_max: f64,
    pub tilt_area: f64,
    pub sigma: f64,
    pub cd0b: f64,
    /// Induced-power factor of the tilting rotors (see `RotorGroup::induced_power_factor`).
    pub kappa: f64,
    pub tip: f64,
}

impl CorridorContext {
    pub fn new(p: &VtolProject, weight: f64) -> Result<Self, VtolError> {
        let w = p
            .wing
            .as_ref()
            .ok_or_else(|| VtolError::Invalid("tilt corridor needs a [wing] table".into()))?;
        let rs = rotor_set(p);
        if rs.n_tilt == 0 {
            return Err(VtolError::Invalid(
                "tilt corridor needs at least one rotor group with role = \"tilt\"".into(),
            ));
        }
        let q = &p.requirements;
        let atm = isa_offset(q.cruise_altitude, q.cruise_delta_isa);
        let area_total = weight / p.disk_loading;
        let tilt_sigma = {
            let (mut s, mut n) = (0.0, 0.0);
            for r in p.rotors.iter().filter(|r| r.role == RotorRole::Tilt) {
                s += r.count as f64 * r.solidity;
                n += r.count as f64;
            }
            s / n
        };
        let (mut cd, mut tip, mut n, mut kappa) = (0.0, 0.0, 0.0, 0.0);
        for r in p.rotors.iter().filter(|r| r.role == RotorRole::Tilt) {
            kappa += r.count as f64 * r.induced_power_factor;
            cd += r.count as f64 * r.cd0_blade;
            tip += r.count as f64 * r.tip_speed;
            n += r.count as f64;
        }
        Ok(Self {
            weight,
            rho: atm.density,
            wing_area: weight / w.wing_loading,
            cd0: w.cd0,
            k: w.k,
            parasite_area: q.parasite_coefficient * (weight / 1000.0).powf(2.0 / 3.0),
            cl_max: w.cl_max.unwrap_or(DEFAULT_CL_MAX),
            thrust_max: q.hover_margin * weight,
            tilt_area: area_total * rs.n_tilt as f64 / rs.n_lift as f64,
            sigma: tilt_sigma,
            cd0b: cd / n,
            kappa: kappa / n,
            tip: tip / n,
        })
    }

    /// Rotor shaft power (W): Glauert induced velocity with the inflow resolved along and in the disk plane,
    /// plus blade profile power (Leishman ch. 5; same form as `edgewise_power`). Propeller efficiency is not
    /// applied separately; the actuator-disk induced power and profile power stand in for it.
    fn rotor_power(&self, thrust: f64, v: f64, tilt: f64) -> f64 {
        let vh = hover_induced_velocity(thrust.max(1e-9), self.rho, self.tilt_area);
        let (vax, vpl) = (v * tilt.sin(), v * tilt.cos());
        let mut vi = vh;
        for _ in 0..200 {
            vi = 0.5 * vi + 0.5 * self.kappa * vh * vh / (vpl * vpl + (vax + vi).powi(2)).sqrt();
        }
        let mu = vpl / self.tip;
        let prof = self.sigma * self.cd0b / 8.0
            * self.rho
            * self.tilt_area
            * self.tip.powi(3)
            * (1.0 + 4.65 * mu * mu);
        thrust * (vi + vax) + prof
    }

    /// Solve the two force balances for wing lift coefficient and rotor thrust at airspeed `v` (m/s) and
    /// tilt `tilt_deg`. `None` if no trim exists inside `0 <= CL <= cl_max` and `T <= thrust_max`.
    ///
    /// Vertical: `q S CL + T cos(t) = W`; horizontal: `T sin(t) = q S (CD0 + K CL^2) + q f`.
    /// Eliminating T leaves `g(CL) = (W - q S CL) sin t - D(CL) cos t`, strictly decreasing in CL, solved by bisection.
    pub fn trim(&self, v: f64, tilt_deg: f64) -> Option<TiltState> {
        let t = tilt_deg.to_radians();
        let q = 0.5 * self.rho * v * v;
        let qs = q * self.wing_area;
        let make = |cl: f64, thrust: f64| {
            let lift = qs * cl;
            let drag = qs * (self.cd0 + self.k * cl * cl) + q * self.parasite_area;
            TiltState {
                speed: v,
                tilt_deg,
                cl,
                wing_lift_n: lift,
                thrust_n: thrust,
                drag_n: drag,
                power_w: self.rotor_power(thrust, v, t),
                vertical_residual_n: lift + thrust * t.cos() - self.weight,
                horizontal_residual_n: thrust * t.sin() - drag,
            }
        };
        if qs < 1e-6 {
            // No dynamic pressure: only pure hover trims.
            return (tilt_deg.abs() < 1e-9 && self.thrust_max >= self.weight)
                .then(|| make(0.0, self.weight));
        }
        let (sn, cs) = (t.sin(), t.cos());
        let g = |cl: f64| {
            (self.weight - qs * cl) * sn
                - (qs * (self.cd0 + self.k * cl * cl) + q * self.parasite_area) * cs
        };
        if g(0.0) < 0.0 {
            return None;
        }
        let (mut lo, mut hi) = (0.0, self.weight / qs); // g(hi) = -D < 0 (T = 0 end)
        for _ in 0..100 {
            let mid = 0.5 * (lo + hi);
            if g(mid) > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let cl = 0.5 * (lo + hi);
        // Use the better-conditioned of the two balances (cos t vanishes at 90 degrees).
        let drag = qs * (self.cd0 + self.k * cl * cl) + q * self.parasite_area;
        let thrust = if sn > cs {
            drag / sn
        } else {
            (self.weight - qs * cl) / cs
        };
        if cl > self.cl_max || thrust > self.thrust_max || !(thrust >= 0.0) {
            return None;
        }
        Some(make(cl, thrust))
    }
}

/// Feasible tilt range and minimum-power tilt at one airspeed.
#[derive(Clone, Debug, Serialize)]
pub struct CorridorRow {
    pub speed: f64,
    pub tilt_min_deg: Option<f64>,
    pub tilt_max_deg: Option<f64>,
    pub best_tilt_deg: Option<f64>,
    pub min_power_w: Option<f64>,
}

/// Feasible speed range at one tilt angle.
#[derive(Clone, Debug, Serialize)]
pub struct TiltLimits {
    pub tilt_deg: f64,
    pub speed_min: Option<f64>,
    pub speed_max: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Corridor {
    pub weight_n: f64,
    pub cl_max: f64,
    /// Fully wing-borne stall speed `sqrt(2 W / (rho S CLmax))` (m/s).
    pub stall_speed: f64,
    pub rows: Vec<CorridorRow>,
    pub by_tilt: Vec<TiltLimits>,
}

/// Conversion corridor for airspeeds `0..=cruise_speed` at gross weight `weight` (N).
pub fn tilt_corridor(p: &VtolProject, weight: f64, n_speeds: usize) -> Result<Corridor, VtolError> {
    let c = CorridorContext::new(p, weight)?;
    let vmax = p.requirements.cruise_speed;
    let n = n_speeds.max(2);
    // Fine steps at small tilt where the low-speed corridor lives, 0.5 degree steps above 5 degrees.
    let tilts: Vec<f64> = (0..50)
        .map(|i| i as f64 * 0.1)
        .chain((10..=180).map(|i| i as f64 * 0.5))
        .collect();
    let rows = (0..n)
        .map(|i| {
            let v = vmax * i as f64 / (n - 1) as f64;
            let ok: Vec<TiltState> = tilts.iter().filter_map(|&t| c.trim(v, t)).collect();
            let best = ok.iter().min_by(|a, b| a.power_w.total_cmp(&b.power_w));
            CorridorRow {
                speed: v,
                tilt_min_deg: ok.first().map(|s| s.tilt_deg),
                tilt_max_deg: ok.last().map(|s| s.tilt_deg),
                best_tilt_deg: best.map(|s| s.tilt_deg),
                min_power_w: best.map(|s| s.power_w),
            }
        })
        .collect();
    let by_tilt = (0..=9)
        .map(|j| {
            let t = j as f64 * 10.0;
            let ok: Vec<f64> = (0..=400)
                .map(|i| vmax * i as f64 / 400.0)
                .filter(|&v| c.trim(v, t).is_some())
                .collect();
            TiltLimits {
                tilt_deg: t,
                speed_min: ok.first().copied(),
                speed_max: ok.last().copied(),
            }
        })
        .collect();
    Ok(Corridor {
        weight_n: weight,
        cl_max: c.cl_max,
        stall_speed: (2.0 * weight / (c.rho * c.wing_area * c.cl_max)).sqrt(),
        rows,
        by_tilt,
    })
}

// ---- (2) mission ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct SegmentResult {
    pub name: String,
    pub kind: SegmentKind,
    pub time_s: f64,
    pub distance_m: f64,
    pub power_w: f64,
    /// Shaft energy (J).
    pub energy_j: f64,
    /// Fuel mass (kg) or battery mass-equivalent (kg of cells) consumed.
    pub energy_mass_kg: f64,
    pub weight_start_n: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct MissionResult {
    pub segments: Vec<SegmentResult>,
    pub total_time_s: f64,
    pub total_distance_m: f64,
    pub peak_power_w: f64,
    pub shaft_energy_j: f64,
    pub required_energy_mass_kg: f64,
    /// Energy mass carried by the sized aircraft (`VtolSolution::energy_mass_kg`, includes its reserve factor).
    pub onboard_energy_mass_kg: f64,
    /// `onboard - required`; positive means the mission closes on the carried fuel or battery.
    pub margin_kg: f64,
    pub closes: bool,
}

/// Fly the segments at gross weight `sol.gross_weight_n`, burning fuel (if `specific_fuel_consumption` is set) as
/// the mission progresses; battery aircraft keep constant weight. Areas stay at their design values while the
/// weight changes (NDARC holds the geometry fixed during the mission).
///
/// Per-segment power: hover/landing `hover_power`; level segments `power_cases` cruise power at the segment speed;
/// climb adds `W ROC / eta_prop`; descent subtracts `W RoD / eta_prop` with a floor of 10 % of level power
/// (unverified idle assumption); vertical flight (speed 0) uses hover momentum power.
pub fn fly_mission(
    p: &VtolProject,
    sol: &VtolSolution,
    segs: &[MissionSegment],
) -> Result<MissionResult, VtolError> {
    let m = &p.masses;
    let q = &p.requirements;
    let rs = rotor_set(p);
    let w0 = sol.gross_weight_n;
    let area = sol.disk_area_m2;
    let mut w = w0;
    let mut out = Vec::new();
    let (mut t_tot, mut d_tot, mut peak, mut e_tot, mut mass_tot) = (0.0, 0.0, 0.0f64, 0.0, 0.0);
    for (i, s) in segs.iter().enumerate() {
        let name = s
            .name
            .clone()
            .unwrap_or_else(|| format!("{:?} {}", s.kind, i + 1));
        let v_default = match s.kind {
            SegmentKind::Loiter => 0.7 * q.cruise_speed,
            _ => q.cruise_speed,
        };
        let v = match s.kind {
            SegmentKind::Hover | SegmentKind::Landing => 0.0,
            _ => s.speed.unwrap_or(v_default),
        };
        let end_alt = s.end_altitude.unwrap_or(s.altitude);
        let alt = 0.5 * (s.altitude + end_alt);
        let atm = isa_offset(alt, s.delta_isa);
        let level = |weight: f64, v: f64, atm: &Atmosphere| -> Result<f64, VtolError> {
            if !(v > 0.0) {
                return Ok(hover_power(weight, atm.density, area, rs.fm));
            }
            // Re-express the project at this weight with unchanged areas, then read its cruise power.
            let mut pp = p.clone();
            let k = weight / w0;
            pp.disk_loading *= k;
            if let Some(wg) = pp.wing.as_mut() {
                wg.wing_loading *= k;
            }
            pp.requirements.parasite_coefficient *= (w0 / weight).powf(2.0 / 3.0);
            pp.requirements.cruise_speed = v;
            pp.requirements.cruise_altitude = alt;
            pp.requirements.cruise_delta_isa = s.delta_isa;
            Ok(power_cases(&pp, weight).1)
        };
        let (time, dist, power) = match s.kind {
            SegmentKind::Hover | SegmentKind::Landing => (s.time_s, 0.0, level(w, 0.0, &atm)?),
            SegmentKind::Climb | SegmentKind::Descent => {
                let dh = (end_alt - s.altitude).abs();
                let t = dh / s.rate.max(1e-9);
                let sign = if s.kind == SegmentKind::Climb {
                    1.0
                } else {
                    -1.0
                };
                let base = level(w, v, &atm)?;
                let pw = base + sign * w * s.rate / rs.prop_eta;
                (t, v * t, pw.max(0.1 * base))
            }
            SegmentKind::Cruise | SegmentKind::Reserve | SegmentKind::Loiter => {
                let (t, d) = if s.distance_m > 0.0 && v > 0.0 {
                    (s.distance_m / v, s.distance_m)
                } else {
                    (s.time_s, v * s.time_s)
                };
                (t, d, level(w, v, &atm)?)
            }
        };
        let energy = power * time;
        let mass = match (m.specific_fuel_consumption, m.energy_density) {
            (Some(sfc), _) => sfc * energy / 3.6e6,
            (None, Some(e)) => energy / 3600.0 / m.drive_efficiency / e,
            _ => unreachable!("validated"),
        };
        out.push(SegmentResult {
            name,
            kind: s.kind,
            time_s: time,
            distance_m: dist,
            power_w: power,
            energy_j: energy,
            energy_mass_kg: mass,
            weight_start_n: w,
        });
        if m.specific_fuel_consumption.is_some() {
            w -= mass * G0;
        }
        t_tot += time;
        d_tot += dist;
        peak = peak.max(power);
        e_tot += energy;
        mass_tot += mass;
    }
    Ok(MissionResult {
        segments: out,
        total_time_s: t_tot,
        total_distance_m: d_tot,
        peak_power_w: peak,
        shaft_energy_j: e_tot,
        required_energy_mass_kg: mass_tot,
        onboard_energy_mass_kg: sol.energy_mass_kg,
        margin_kg: sol.energy_mass_kg - mass_tot,
        closes: sol.energy_mass_kg >= mass_tot && peak <= sol.installed_power_w * (1.0 + 1e-9),
    })
}

// ---- (3) rotor sanity checks ---------------------------------------------------------------------------

/// Blade-loading and tip-Mach warnings for the sized design (Johnson ch. 5; Leishman ch. 5; limits unverified).
///
/// Hover `C_T/sigma = margin DL / (rho (Omega R)^2 sigma)` at the hover condition; hover tip Mach `Omega R / a`;
/// forward-flight tip Mach `(Omega R + V)/a` for edgewise rotors and `sqrt((Omega R)^2 + V^2)/a` for tilt and
/// cruise rotors, at the hover rotor speed (no cruise RPM reduction is modelled).
pub fn rotor_warnings(p: &VtolProject) -> Vec<String> {
    let q = &p.requirements;
    let ah = isa_offset(q.hover_altitude, q.hover_delta_isa);
    let ac = isa_offset(q.cruise_altitude, q.cruise_delta_isa);
    let mut out = Vec::new();
    for r in &p.rotors {
        if r.role != RotorRole::Cruise {
            let ct_s = q.hover_margin * p.disk_loading
                / (ah.density * r.tip_speed * r.tip_speed * r.solidity);
            if ct_s > CT_SIGMA_LIMIT {
                out.push(format!(
                    "rotor '{}': hover C_T/sigma {:.3} exceeds {CT_SIGMA_LIMIT} (blade stall margin); add solidity or lower disk loading",
                    r.name, ct_s
                ));
            } else if ct_s > CT_SIGMA_WARN {
                out.push(format!(
                    "rotor '{}': hover C_T/sigma {:.3} is above {CT_SIGMA_WARN} (little blade-stall margin in manoeuvre)",
                    r.name, ct_s
                ));
            }
            let mh = r.tip_speed / ah.sound_speed;
            if mh > HOVER_TIP_MACH_WARN {
                out.push(format!(
                    "rotor '{}': hover tip Mach {:.2} above {HOVER_TIP_MACH_WARN} (noise and compressibility)",
                    r.name, mh
                ));
            }
        }
        let adv = match r.role {
            RotorRole::Lift => (r.tip_speed + q.cruise_speed) / ac.sound_speed,
            _ => (r.tip_speed.powi(2) + q.cruise_speed.powi(2)).sqrt() / ac.sound_speed,
        };
        let applies =
            !(r.role == RotorRole::Lift && p.wing.is_some() && p.kind == VtolKind::LiftCruise);
        if applies && adv > ADV_TIP_MACH_LIMIT {
            out.push(format!(
                "rotor '{}': cruise tip Mach {:.2} exceeds {ADV_TIP_MACH_LIMIT} at hover rotor speed (reduce RPM in cruise)",
                r.name, adv
            ));
        }
    }
    out
}

// ---- combined solution ---------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct VtolExtSolution {
    pub base: VtolSolution,
    pub corridor: Option<Corridor>,
    pub mission: Option<MissionResult>,
    pub warnings: Vec<String>,
}

/// Size the project and attach the corridor (tilt types), mission (if segments given) and warnings.
pub fn solve_ext(e: &VtolExtProject) -> Result<VtolExtSolution, VtolError> {
    let base = size(&e.project)?;
    let mut warnings = rotor_warnings(&e.project);
    let corridor = if e.project.rotors.iter().any(|r| r.role == RotorRole::Tilt)
        && e.project.wing.is_some()
    {
        let c = tilt_corridor(&e.project, base.gross_weight_n, 41)?;
        let cruise = c.rows.last().expect("rows");
        if cruise.tilt_min_deg.is_none() {
            warnings.push(format!(
                "no feasible tilt angle at the cruise speed (stall speed {:.1} m/s, CLmax {:.2}); thrust or CLmax is insufficient",
                c.stall_speed, c.cl_max
            ));
        }
        Some(c)
    } else {
        None
    };
    let mission = if e.mission.is_empty() {
        None
    } else {
        let r = fly_mission(&e.project, &base, &e.mission)?;
        if !r.closes {
            warnings.push(format!(
                "mission does not close: needs {:.1} kg of energy, {:.1} kg carried; peak power {:.0} kW vs installed {:.0} kW",
                r.required_energy_mass_kg,
                r.onboard_energy_mass_kg,
                r.peak_power_w / 1e3,
                base.installed_power_w / 1e3
            ));
        }
        Some(r)
    };
    Ok(VtolExtSolution {
        base,
        corridor,
        mission,
        warnings,
    })
}

/// Text table of the corridor for `acd vtol --corridor`.
pub fn corridor_table(c: &Corridor) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let f = |x: Option<f64>, d: usize| x.map_or("-".to_string(), |v| format!("{v:.d$}"));
    let _ = writeln!(
        s,
        "Tilt conversion corridor at {:.0} kg: CLmax {:.2}, wing-borne stall speed {:.1} m/s",
        c.weight_n / G0,
        c.cl_max,
        c.stall_speed
    );
    let _ = writeln!(
        s,
        "speed m/s, min tilt deg, max tilt deg, best tilt deg, min power kW"
    );
    for r in &c.rows {
        let _ = writeln!(
            s,
            "{:.1}, {}, {}, {}, {}",
            r.speed,
            f(r.tilt_min_deg, 1),
            f(r.tilt_max_deg, 1),
            f(r.best_tilt_deg, 1),
            f(r.min_power_w.map(|w| w / 1e3), 0)
        );
    }
    let _ = writeln!(s, "tilt deg, min speed m/s, max speed m/s");
    for t in &c.by_tilt {
        let _ = writeln!(
            s,
            "{:.0}, {}, {}",
            t.tilt_deg,
            f(t.speed_min, 1),
            f(t.speed_max, 1)
        );
    }
    s
}

/// Mission and warnings text appended to the standard `acd vtol` output.
pub fn extras_text(e: &VtolExtSolution) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    if let Some(m) = &e.mission {
        let _ = writeln!(s, "  mission segments:");
        for g in &m.segments {
            let _ = writeln!(
                s,
                "    {:<18} {:>7.0} s {:>8.1} km {:>7.0} kW {:>7.1} kg",
                g.name,
                g.time_s,
                g.distance_m / 1e3,
                g.power_w / 1e3,
                g.energy_mass_kg
            );
        }
        let _ = writeln!(
            s,
            "  mission energy    need {:.1} kg, carried {:.1} kg ({})",
            m.required_energy_mass_kg,
            m.onboard_energy_mass_kg,
            if m.closes { "closes" } else { "DOES NOT CLOSE" }
        );
    }
    for w in &e.warnings {
        let _ = writeln!(s, "  warning: {w}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILT: &str = r#"
name = "Tiltrotor"
kind = "tiltrotor"
disk_loading = 500.0
[[rotors]]
name = "proprotor"
count = 2
role = "tilt"
figure_of_merit = 0.74
solidity = 0.11
tip_speed = 230.0
[wing]
wing_loading = 3500.0
cd0 = 0.030
k = 0.06
[requirements]
parasite_coefficient = 0.011
engines = 2
oei_hover_fraction = 1.0
cruise_speed = 130.0
cruise_altitude = 3000.0
[masses]
payload = 2000.0
empty_fraction = 0.40
powerplant_specific = 200.0
specific_fuel_consumption = 0.30
hover_time = 300.0
cruise_range = 800000.0

[[mission]]
kind = "hover"
time_s = 120.0
[[mission]]
kind = "climb"
rate = 5.0
altitude = 0.0
end_altitude = 3000.0
[[mission]]
kind = "cruise"
distance_m = 300000.0
altitude = 3000.0
[[mission]]
kind = "loiter"
time_s = 600.0
altitude = 3000.0
[[mission]]
kind = "descent"
rate = 4.0
altitude = 3000.0
end_altitude = 0.0
[[mission]]
kind = "reserve"
distance_m = 50000.0
[[mission]]
kind = "landing"
time_s = 90.0
"#;

    fn ext() -> VtolExtProject {
        VtolExtProject::from_toml(TILT).unwrap()
    }

    #[test]
    fn base_toml_without_mission_still_parses() {
        let s = TILT.split("[[mission]]").next().unwrap();
        let e = VtolExtProject::from_toml(s).unwrap();
        assert!(e.mission.is_empty());
        assert_eq!(e.mission.len(), 0);
        assert_eq!(ext().mission.len(), 7);
    }

    #[test]
    fn corridor_points_satisfy_force_balance() {
        let e = ext();
        let sol = size(&e.project).unwrap();
        let c = CorridorContext::new(&e.project, sol.gross_weight_n).unwrap();
        let mut n = 0;
        for v in [20.0, 45.0, 70.0, 100.0, 130.0] {
            for i in 0..=180 {
                if let Some(s) = c.trim(v, i as f64 * 0.5) {
                    n += 1;
                    assert!(s.vertical_residual_n.abs() < 1e-3 * sol.gross_weight_n);
                    assert!(s.horizontal_residual_n.abs() < 1e-3 * sol.gross_weight_n);
                    assert!(s.cl <= c.cl_max + 1e-9 && s.thrust_n >= 0.0);
                }
            }
        }
        assert!(n > 20, "only {n} feasible points");
    }

    #[test]
    fn corridor_shape_is_physical() {
        let e = ext();
        let sol = size(&e.project).unwrap();
        let c = tilt_corridor(&e.project, sol.gross_weight_n, 41).unwrap();
        // Hover trims only at zero speed and zero tilt.
        assert_eq!(c.rows[0].tilt_min_deg, Some(0.0));
        assert_eq!(c.rows[0].tilt_max_deg, Some(0.0));
        // Cruise exists and the minimum-power tilt is near airplane mode.
        let last = c.rows.last().unwrap();
        assert!(last.best_tilt_deg.unwrap() > 75.0, "{last:?}");
        // Min speed at 90 degrees tilt is the stall speed (within the 0.5 degree grid and speed step).
        let t90 = c.by_tilt.last().unwrap();
        assert!((t90.tilt_deg - 90.0).abs() < 1e-9);
        let dv = 130.0 / 400.0;
        let vmin = t90.speed_min.unwrap();
        assert!(
            vmin >= c.stall_speed - 1e-9 && vmin <= c.stall_speed + 2.0 * dv,
            "{vmin} vs {}",
            c.stall_speed
        );
        // Lower CLmax raises the stall speed.
        let mut p = e.project.clone();
        p.wing.as_mut().unwrap().cl_max = Some(1.0);
        let c2 = tilt_corridor(&p, sol.gross_weight_n, 41).unwrap();
        assert!(c2.stall_speed > c.stall_speed * 1.2);
    }

    #[test]
    fn power_falls_from_low_speed_conversion_to_cruise_bucket() {
        let e = ext();
        let sol = size(&e.project).unwrap();
        let c = tilt_corridor(&e.project, sol.gross_weight_n, 41).unwrap();
        let p_at = |v: f64| {
            c.rows
                .iter()
                .min_by(|a, b| (a.speed - v).abs().total_cmp(&(b.speed - v).abs()))
                .unwrap()
                .min_power_w
                .unwrap()
        };
        assert!(p_at(55.0) < p_at(25.0) && p_at(55.0) < p_at(130.0));
    }

    #[test]
    fn mission_closes_and_fuel_burn_reduces_weight() {
        let e = ext();
        let s = solve_ext(&e).unwrap();
        let m = s.mission.unwrap();
        assert_eq!(m.segments.len(), 7);
        for w in m.segments.windows(2) {
            assert!(w[1].weight_start_n < w[0].weight_start_n);
        }
        let sum: f64 = m.segments.iter().map(|g| g.energy_mass_kg).sum();
        assert!((sum - m.required_energy_mass_kg).abs() < 1e-9);
        assert!(m.peak_power_w > 0.0 && m.total_time_s > 0.0);
        // Hover is the peak-power segment of a tiltrotor.
        assert!(m.segments[0].power_w >= m.segments[2].power_w);
    }

    #[test]
    fn bad_mission_rejected_and_warnings_fire() {
        let bad = TILT.replace("time_s = 120.0", "time_s = 0.0");
        assert!(VtolExtProject::from_toml(&bad).is_err());
        // Very high disk loading, low solidity: blade loading warning.
        let mut p = ext().project;
        p.disk_loading = 1500.0;
        p.rotors[0].solidity = 0.06;
        p.rotors[0].tip_speed = 260.0;
        let w = rotor_warnings(&p);
        assert!(w.iter().any(|m| m.contains("C_T/sigma")), "{w:?}");
        assert!(rotor_warnings(&ext().project)
            .iter()
            .all(|m| !m.contains("exceeds 0.15")));
    }
}
