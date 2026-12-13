//! Weight and balance: component stations, loading cases and the CG envelope (the "potato"
//! diagram), with forward and aft CG limits tied to the design-level stability result.
//!
//! Report-only, like [`crate::stability`]: it never changes the constraint diagram, the sizing
//! or the optimizer. It takes the sized empty, payload and fuel masses and spreads them over the
//! stations given in `[balance]`.
//!
//! Method
//! * CG of a loading state: `x_cg = sum(W_i x_i) / sum(W_i)` (Roskam, *Airplane Design* Part II,
//!   Table 10.1b; Raymer 6th ed. Sec. 15.3 "group weight statement" and Fig. 15.1).
//! * Loading cases: Roskam Part II Sec. 10.2 and Step 10.5 combine empty weight, crew, fuel and
//!   payload in every order (six scenarios). Every order passes through a subset of the states
//!   enumerated here (crew, any payload subset, any fuel level), so the envelope is the convex
//!   hull of all those states in the (CG, weight) plane, which is the weight-c.g. excursion
//!   diagram of Roskam Part II Step 10.6 and Raymer Fig. 15.1.
//! * Fuel burns tank by tank in the listed order (Raymer Sec. 15.3: fuel tanks can be sequenced
//!   to manage CG); the landing reserve is left in the last tanks.
//! * Aft limit: the most aft CG that keeps the minimum static margin of the class, i.e.
//!   `x_np - SM_min` from [`crate::stability`] (Raymer Eqs. 16.9 to 16.11).
//! * Forward limit: longitudinal trim at the approach lift coefficient with the horizontal
//!   tail at its most negative lift (Raymer Sec. 16.3 and Eq. 16.7, "usually the most forward
//!   c.g. position is critical for trim"). With Eq. 16.7 set to zero, wing and tail lift
//!   splitting `CL = CL_w + eta_h (S_h/S) CL_h`, power, fuselage and ground-effect terms dropped:
//!   `x_cg = x_acw + [ -Cm_w + eta_h (S_h/S) CL_h (x_ach - x_acw) ] / CL`.
//!   `Cm_w` (flaps down) and the tail CL limit are PLACEHOLDER inputs.
//! * Explicit `forward_limit_mac` / `aft_limit_mac` override the computed limits.
//!
//! Limitations: pitch plane only (no vertical or lateral CG, no gear tip-over or nosewheel load
//! check), no CG shift from gear retraction, sweep or stores release, and the forward limit is
//! a first estimate: Raymer also lists nosewheel rotation, pull-up, trim drag and slapdown loads
//! as forward limits, and directional stability or spin recovery as aft limits.

use crate::stability::{Check, Status};
use crate::units::{Length, Mass, Qty};
use serde::{Deserialize, Serialize};

/// One mass at one station (`[[balance.empty]]`, `[[balance.crew]]`, `[[balance.payload]]`,
/// `[[balance.fuel_tank]]`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Item {
    pub name: String,
    /// Share of its pool: empty weight, `masses.payload` (crew and payload) or the sized fuel.
    pub fraction: Option<f64>,
    /// Absolute mass (crew and payload only).
    pub mass: Option<Mass>,
    /// Arm as a station measured along the fuselage from the datum.
    pub station: Option<Length>,
    /// Arm as a fraction of the MAC from its leading edge (alternative to `station`).
    pub mac_frac: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct BalanceInputs {
    /// Station of the MAC leading edge, from the same datum as every station.
    pub mac_le_station: Length,
    /// MAC length; zero takes it from the `[stability]` analysis.
    pub mac: Length,
    /// Wing pitching-moment coefficient about its aerodynamic centre, flaps down (negative).
    /// PLACEHOLDER.
    pub cm_wing: f64,
    /// Most negative tail lift coefficient the elevator can hold (negative, referenced to the
    /// tail area). PLACEHOLDER.
    pub tail_cl_min: f64,
    /// Total lift coefficient for the trim check; zero: `aero.cl_max_landing / 1.3^2` (approach
    /// at 1.3 stall speed).
    pub trim_cl: f64,
    /// Fraction of the sized fuel left at landing; zero: `1 - 1/fuel_reserve_factor`.
    pub landing_fuel_fraction: f64,
    /// Explicit forward CG limit (fraction of MAC); replaces the trim estimate.
    pub forward_limit_mac: Option<f64>,
    /// Explicit aft CG limit (fraction of MAC); replaces the static-margin limit.
    pub aft_limit_mac: Option<f64>,
    pub empty: Vec<Item>,
    pub crew: Vec<Item>,
    pub payload: Vec<Item>,
    pub fuel_tank: Vec<Item>,
}

impl Default for BalanceInputs {
    fn default() -> Self {
        BalanceInputs {
            mac_le_station: Qty(0.0),
            mac: Qty(0.0),
            cm_wing: -0.10,
            tail_cl_min: -0.5,
            trim_cl: 0.0,
            landing_fuel_fraction: 0.0,
            forward_limit_mac: None,
            aft_limit_mac: None,
            empty: vec![],
            crew: vec![],
            payload: vec![],
            fuel_tank: vec![],
        }
    }
}

const MAX_PAYLOAD_ITEMS: usize = 10;

impl BalanceInputs {
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("[balance] {m}"));
        if self.empty.is_empty() {
            return bad(
                "needs at least one [[balance.empty]] group with a fraction of the empty weight",
            );
        }
        if self.payload.len() > MAX_PAYLOAD_ITEMS {
            return bad(&format!(
                "has more than {MAX_PAYLOAD_ITEMS} [[balance.payload]] items; group them"
            ));
        }
        if self.mac.0 < 0.0 || !self.mac.0.is_finite() || !self.mac_le_station.0.is_finite() {
            return bad("mac and mac_le_station must be finite and mac not negative");
        }
        if !(self.cm_wing <= 0.0 && self.cm_wing > -1.0) {
            return bad("cm_wing must be between -1 and 0");
        }
        if !(self.tail_cl_min < 0.0 && self.tail_cl_min >= -3.0) {
            return bad("tail_cl_min must be negative (down to -3)");
        }
        if self.trim_cl < 0.0 || !(0.0..1.0).contains(&self.landing_fuel_fraction) {
            return bad("trim_cl must not be negative and landing_fuel_fraction must be in [0, 1)");
        }
        let groups: [(&str, &[Item], bool); 4] = [
            ("empty", &self.empty, false),
            ("crew", &self.crew, true),
            ("payload", &self.payload, true),
            ("fuel_tank", &self.fuel_tank, false),
        ];
        for (kind, items, allow_mass) in groups {
            for it in items {
                let w = format!("[[balance.{kind}]] `{}`", it.name);
                if it.name.trim().is_empty() {
                    return bad(&format!("a [[balance.{kind}]] item has no name"));
                }
                match (it.fraction, it.mass) {
                    (Some(_), Some(_)) => {
                        return bad(&format!("{w}: give fraction or mass, not both"))
                    }
                    (None, None) => {
                        return bad(&format!(
                            "{w}: needs a fraction{}",
                            if allow_mass { " or a mass" } else { "" }
                        ))
                    }
                    (Some(f), None) if !(0.0..=1.0).contains(&f) => {
                        return bad(&format!("{w}: fraction must be in [0, 1]"))
                    }
                    (None, Some(m)) if !allow_mass => {
                        let _ = m;
                        return bad(&format!(
                            "{w}: mass is only allowed for crew and payload; use fraction"
                        ));
                    }
                    (None, Some(m)) if m.0 < 0.0 || m.0.is_nan() => {
                        return bad(&format!("{w}: mass must not be negative"))
                    }
                    _ => {}
                }
                match (it.station, it.mac_frac) {
                    (Some(_), Some(_)) => {
                        return bad(&format!("{w}: give station or mac_frac, not both"))
                    }
                    (None, None) => return bad(&format!("{w}: needs a station or a mac_frac")),
                    (Some(s), None) if !s.0.is_finite() => {
                        return bad(&format!("{w}: station is not finite"))
                    }
                    (None, Some(f)) if !f.is_finite() => {
                        return bad(&format!("{w}: mac_frac is not finite"))
                    }
                    _ => {}
                }
            }
        }
        for (kind, items) in [("empty", &self.empty), ("fuel_tank", &self.fuel_tank)] {
            if items.is_empty() {
                continue;
            }
            let sum: f64 = items.iter().filter_map(|i| i.fraction).sum();
            if (sum - 1.0).abs() > 0.02 {
                return bad(&format!(
                    "[[balance.{kind}]] fractions add up to {sum:.3}; they must add up to 1 (within 0.02)"
                ));
            }
        }
        Ok(())
    }
}

/// One row of the loading table, or one state of the envelope.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct LoadState {
    pub name: String,
    /// kg.
    pub mass: f64,
    /// CG station from the datum, m.
    pub station: f64,
    /// CG as a fraction of the MAC.
    pub cg_mac: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Limit {
    /// Fraction of the MAC.
    pub cg_mac: f64,
    /// Where the number comes from.
    pub source: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct BalanceReport {
    pub mac: f64,
    pub mac_le_station: f64,
    /// Loading sequence: empty weight, crew, payload items, fuel, then fuel burn to landing.
    pub sequence: Vec<LoadState>,
    /// Most forward and most aft states over every loading case.
    pub forward_most: LoadState,
    pub aft_most: LoadState,
    /// Convex hull of every state, (CG fraction of MAC, mass kg), counter-clockwise.
    pub envelope: Vec<(f64, f64)>,
    pub forward_limit: Option<Limit>,
    pub aft_limit: Option<Limit>,
    /// Neutral point (fraction of MAC) when `[stability]` is present.
    pub neutral_point_mac: Option<f64>,
    /// Static margin at the most aft CG when `[stability]` is present.
    pub static_margin_aft: Option<f64>,
    pub n_states: usize,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

impl BalanceReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let pc = |x: f64| format!("{:.1} % MAC", 100.0 * x);
        let st = |s: &LoadState| {
            format!(
                "{} ({:.0} kg, station {:.2} m, {})",
                pc(s.cg_mac),
                s.mass,
                s.station,
                s.name
            )
        };
        let lim = |l: &Option<Limit>| match l {
            Some(l) => format!("{} ({})", pc(l.cg_mac), l.source),
            None => "not available".into(),
        };
        let mut v = vec![
            (
                "MAC".into(),
                format!(
                    "{:.3} m, leading edge at station {:.2} m",
                    self.mac, self.mac_le_station
                ),
            ),
            ("Most forward CG".into(), st(&self.forward_most)),
            ("Most aft CG".into(), st(&self.aft_most)),
            (
                "CG travel".into(),
                pc(self.aft_most.cg_mac - self.forward_most.cg_mac),
            ),
            ("Forward CG limit".into(), lim(&self.forward_limit)),
            ("Aft CG limit".into(), lim(&self.aft_limit)),
        ];
        if let Some(sm) = self.static_margin_aft {
            v.push(("Static margin at most aft CG".into(), pc(sm)));
        }
        v
    }
}

/// What `analyse` needs from the sized design and, when present, the stability result.
pub struct BalanceContext<'a> {
    pub empty_kg: f64,
    pub payload_kg: f64,
    pub fuel_kg: f64,
    pub fuel_reserve_factor: f64,
    pub cl_max_landing: f64,
    pub wing_area: f64,
    pub stability: Option<(
        &'a crate::stability::StabilityInputs,
        &'a crate::stability::StabilityReport,
    )>,
}

struct Mass1 {
    name: String,
    kg: f64,
    x: f64,
}

fn station(it: &Item, mac_le: f64, mac: f64) -> f64 {
    match (it.station, it.mac_frac) {
        (Some(s), _) => s.0,
        (_, Some(f)) => mac_le + f * mac,
        _ => mac_le,
    }
}

fn state(name: &str, parts: &[&Mass1], mac_le: f64, mac: f64) -> LoadState {
    let m: f64 = parts.iter().map(|p| p.kg).sum();
    let mom: f64 = parts.iter().map(|p| p.kg * p.x).sum();
    let x = if m > 0.0 { mom / m } else { mac_le };
    LoadState {
        name: name.to_string(),
        mass: m,
        station: x,
        cg_mac: (x - mac_le) / mac,
    }
}

/// Convex hull (monotone chain), counter-clockwise, no repeated first point.
fn hull(mut pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    pts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(f64, f64)> = vec![];
    for &p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 1e-12
        {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<(f64, f64)> = vec![];
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 1e-12
        {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn masses_of(items: &[Item], pool_kg: f64, mac_le: f64, mac: f64, prefix: &str) -> Vec<Mass1> {
    items
        .iter()
        .map(|it| Mass1 {
            name: format!("{prefix}{}", it.name),
            kg: match (it.fraction, it.mass) {
                (Some(f), _) => f * pool_kg,
                (_, Some(m)) => m.0,
                _ => 0.0,
            },
            x: station(it, mac_le, mac),
        })
        .collect()
}

/// Fuel left in each tank after `burned` kg were taken tank by tank in the listed order.
fn fuel_after(tanks: &[Mass1], burned: f64) -> Vec<Mass1> {
    let mut left = burned;
    tanks
        .iter()
        .map(|t| {
            let take = left.min(t.kg).max(0.0);
            left -= take;
            Mass1 {
                name: t.name.clone(),
                kg: t.kg - take,
                x: t.x,
            }
        })
        .collect()
}

pub fn analyse(inp: &BalanceInputs, ctx: &BalanceContext) -> Result<BalanceReport, String> {
    inp.check()?;
    let mac = if inp.mac.0 > 0.0 {
        inp.mac.0
    } else if let Some((_, rep)) = ctx.stability {
        rep.mac
    } else {
        return Err("needs a MAC: add a [stability] section or set [balance] mac".into());
    };
    let mac_le = inp.mac_le_station.0;
    let mut notes = vec![];

    let empty = masses_of(&inp.empty, ctx.empty_kg, mac_le, mac, "");
    let crew = masses_of(&inp.crew, ctx.payload_kg, mac_le, mac, "");
    let pay = masses_of(&inp.payload, ctx.payload_kg, mac_le, mac, "");
    let (sum_f, mass_abs) =
        inp.crew
            .iter()
            .chain(inp.payload.iter())
            .fold((0.0, 0.0), |(f, a), i| {
                (
                    f + i.fraction.unwrap_or(0.0),
                    a + i.mass.map_or(0.0, |m| m.0),
                )
            });
    let used = sum_f * ctx.payload_kg + mass_abs;
    if ctx.payload_kg > 0.0 && (used - ctx.payload_kg).abs() > 0.02 * ctx.payload_kg {
        notes.push(format!(
            "Crew and payload items add up to {used:.0} kg but masses.payload (crew included) is {:.0} kg: the sizing uses masses.payload, this table uses the items.",
            ctx.payload_kg
        ));
    }
    if inp.fuel_tank.is_empty() && ctx.fuel_kg > 0.0 {
        return Err("needs at least one [[balance.fuel_tank]] (the design carries fuel)".into());
    }
    let tanks = masses_of(&inp.fuel_tank, ctx.fuel_kg, mac_le, mac, "");
    let landing_frac = if inp.landing_fuel_fraction > 0.0 {
        inp.landing_fuel_fraction
    } else {
        1.0 - 1.0 / ctx.fuel_reserve_factor.max(1.0)
    };
    let burnable = ctx.fuel_kg * (1.0 - landing_frac);

    // Loading sequence (Roskam Part II Table 10.1b order, then fuel burn).
    let mut seq = vec![];
    let mut cum: Vec<&Mass1> = empty.iter().collect();
    seq.push(state("Empty weight", &cum, mac_le, mac));
    cum.extend(crew.iter());
    seq.push(state("Operating weight empty (+ crew)", &cum, mac_le, mac));
    for p in &pay {
        cum.push(p);
        seq.push(state(&format!("+ {}", p.name), &cum, mac_le, mac));
    }
    let full: Vec<&Mass1> = cum.iter().copied().chain(tanks.iter()).collect();
    seq.push(state("Takeoff weight (+ full fuel)", &full, mac_le, mac));
    let base = cum.clone();
    for (i, f) in [0.25, 0.5, 0.75].iter().enumerate() {
        let left = fuel_after(&tanks, burnable * f);
        let parts: Vec<&Mass1> = base.iter().copied().chain(left.iter()).collect();
        seq.push(state(
            &format!("Fuel burned {}% of usable", 25 * (i + 1)),
            &parts,
            mac_le,
            mac,
        ));
    }
    let landing = fuel_after(&tanks, burnable);
    let parts: Vec<&Mass1> = base.iter().copied().chain(landing.iter()).collect();
    seq.push(state(
        "Landing weight (reserve fuel left)",
        &parts,
        mac_le,
        mac,
    ));
    let noload: Vec<&Mass1> = empty
        .iter()
        .chain(crew.iter())
        .chain(tanks.iter())
        .collect();
    seq.push(state(
        "Ferry: OWE + full fuel, no payload",
        &noload,
        mac_le,
        mac,
    ));

    // Every state: crew on, any payload subset, fuel at full, 75, 50, 25, 0 % of usable
    // burned, reserve left, and tanks dry; plus the bare empty weight.
    let burn_levels = [0.0, 0.25, 0.5, 0.75, 1.0];
    let mut all: Vec<LoadState> = vec![seq[0].clone()];
    let np = pay.len();
    for mask in 0..(1usize << np) {
        let sel: Vec<&Mass1> = (0..np)
            .filter(|i| mask >> i & 1 == 1)
            .map(|i| &pay[i])
            .collect();
        let label = if sel.is_empty() {
            "no payload".to_string()
        } else if sel.len() == np {
            "full payload".to_string()
        } else {
            sel.iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>()
                .join(" + ")
        };
        let mut levels: Vec<(String, Vec<Mass1>)> = burn_levels
            .iter()
            .map(|b| {
                let nm = if *b == 0.0 {
                    "full fuel".to_string()
                } else if *b == 1.0 {
                    "reserve fuel".to_string()
                } else {
                    format!("{:.0}% fuel burned", 100.0 * b)
                };
                (nm, fuel_after(&tanks, burnable * b))
            })
            .collect();
        levels.push(("dry tanks".into(), fuel_after(&tanks, ctx.fuel_kg)));
        for (fl, fuel) in &levels {
            let parts: Vec<&Mass1> = empty
                .iter()
                .chain(crew.iter())
                .chain(sel.iter().copied())
                .chain(fuel.iter())
                .collect();
            all.push(state(&format!("{label}, {fl}"), &parts, mac_le, mac));
        }
    }
    all.retain(|s| s.mass > 0.0);
    let pick = |ord: std::cmp::Ordering| {
        all.iter()
            .cloned()
            .reduce(|a, b| {
                if a.cg_mac.partial_cmp(&b.cg_mac) == Some(ord) {
                    a
                } else {
                    b
                }
            })
            .expect("at least the empty weight state")
    };
    let forward_most = pick(std::cmp::Ordering::Less);
    let aft_most = pick(std::cmp::Ordering::Greater);
    let envelope = hull(all.iter().map(|s| (s.cg_mac, s.mass)).collect());

    // Limits.
    let mut np_mac = None;
    let mut sm_aft = None;
    let mut aft_limit = inp.aft_limit_mac.map(|v| Limit {
        cg_mac: v,
        source: "[balance] aft_limit_mac".into(),
    });
    let mut fwd_limit = inp.forward_limit_mac.map(|v| Limit {
        cg_mac: v,
        source: "[balance] forward_limit_mac".into(),
    });
    if let Some((si, sr)) = ctx.stability {
        np_mac = Some(sr.neutral_point_mac);
        sm_aft = Some(sr.neutral_point_mac - aft_most.cg_mac);
        if aft_limit.is_none() {
            aft_limit = Some(Limit {
                cg_mac: sr.aft_cg_limit_mac,
                source: "minimum static margin, Raymer Eqs. 16.9 to 16.11".into(),
            });
        }
        if fwd_limit.is_none() {
            let cl = if inp.trim_cl > 0.0 {
                inp.trim_cl
            } else {
                ctx.cl_max_landing / 1.69
            };
            if cl > 0.0 && ctx.wing_area > 0.0 {
                let k = si.tail_efficiency * sr.htail_area / ctx.wing_area;
                let x_ach = 0.25 + sr.tail_arm / sr.mac;
                let x = si.wing_ac_mac
                    + (-inp.cm_wing + k * inp.tail_cl_min * (x_ach - si.wing_ac_mac)) / cl;
                fwd_limit = Some(Limit {
                    cg_mac: x,
                    source: format!(
                        "trim at CL {cl:.2}, tail CL {:.2}, Cm_w {:.2} (placeholders), Raymer Eq. 16.7",
                        inp.tail_cl_min, inp.cm_wing
                    ),
                });
            }
        }
    } else if aft_limit.is_none() || fwd_limit.is_none() {
        notes.push("No [stability] section: the CG limits are not computed. Add [stability] (aft limit from the minimum static margin, forward limit from trim) or set forward_limit_mac and aft_limit_mac.".into());
    }
    if inp.forward_limit_mac.is_none() && fwd_limit.is_some() {
        notes.push("The forward limit is a trim estimate at the approach lift coefficient with power, fuselage and ground-effect terms dropped; Cm_w and the tail CL limit are placeholders. Raymer Ch. 15 also lists nosewheel rotation, pull-up, trim drag and slapdown loads as forward limits.".into());
    }

    // Checks.
    let mut checks = vec![];
    let mk =
        |name: &str, v: f64, lo: Option<f64>, hi: Option<f64>, bad: bool, note: String| Check {
            name: name.into(),
            value: v,
            lo,
            hi,
            status: if bad { Status::Fail } else { Status::Ok },
            note,
        };
    if let Some(l) = &fwd_limit {
        let bad = forward_most.cg_mac < l.cg_mac;
        checks.push(mk(
            "Most forward CG against forward limit",
            forward_most.cg_mac,
            Some(l.cg_mac),
            None,
            bad,
            format!("Case: {}. Limit: {}", forward_most.name, l.source),
        ));
    }
    if let Some(l) = &aft_limit {
        let bad = aft_most.cg_mac > l.cg_mac;
        checks.push(mk(
            "Most aft CG against aft limit",
            aft_most.cg_mac,
            None,
            Some(l.cg_mac),
            bad,
            format!("Case: {}. Limit: {}", aft_most.name, l.source),
        ));
    }
    if let (Some(f), Some(a)) = (&fwd_limit, &aft_limit) {
        checks.push(mk(
            "Usable CG range (aft limit - forward limit)",
            a.cg_mac - f.cg_mac,
            Some(0.0),
            None,
            a.cg_mac <= f.cg_mac,
            "Must be positive. Raymer Ch. 15 rule of thumb: limits no more than about 8 % of the MAC apart is typical of a tight design".into(),
        ));
    }
    let travel = aft_most.cg_mac - forward_most.cg_mac;
    let mut c = mk(
        "CG travel over all loadings (fraction of MAC)",
        travel,
        None,
        Some(0.32),
        false,
        "Roskam Part II Table 10.3: 0.06 to 0.27 for single-engine aircraft, 0.12 to 0.32 for jet transports".into(),
    );
    if travel > 0.32 {
        c.status = Status::Warn;
    }
    checks.push(c);
    let total_ok = seq
        .iter()
        .find(|s| s.name.starts_with("Takeoff"))
        .map(|s| s.mass)
        .unwrap_or(0.0);
    let w0 = ctx.empty_kg + ctx.payload_kg + ctx.fuel_kg;
    if w0 > 0.0 && (total_ok - w0).abs() > 0.03 * w0 {
        notes.push(format!(
            "Takeoff mass from the items ({total_ok:.0} kg) differs from the sized takeoff mass ({w0:.0} kg) by more than 3 %."
        ));
    }
    notes.push("Pitch plane only: no vertical or lateral CG, no gear tip-over or nosewheel-load check, no CG shift from gear retraction, sweep or stores release. Stations and fractions are inputs, not computed from a layout.".into());

    Ok(BalanceReport {
        mac,
        mac_le_station: mac_le,
        sequence: seq,
        forward_most,
        aft_most,
        envelope,
        forward_limit: fwd_limit,
        aft_limit,
        neutral_point_mac: np_mac,
        static_margin_aft: sm_aft,
        n_states: all.len(),
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stability::{analyse as stab, StabilityInputs};

    fn item(name: &str, frac: f64, mac_frac: f64) -> Item {
        Item {
            name: name.into(),
            fraction: Some(frac),
            mac_frac: Some(mac_frac),
            ..Default::default()
        }
    }

    fn inputs() -> BalanceInputs {
        BalanceInputs {
            mac_le_station: Qty(2.0),
            mac: Qty(1.5),
            empty: vec![item("Wing", 0.4, 0.4), item("Fuselage", 0.6, 1.0)],
            crew: vec![Item {
                name: "Pilot".into(),
                mass: Some(Qty(80.0)),
                mac_frac: Some(0.0),
                ..Default::default()
            }],
            payload: vec![item("Front", 0.5, 0.2), item("Rear", 0.5, 1.6)],
            fuel_tank: vec![item("Wing tank", 1.0, 0.3)],
            ..Default::default()
        }
    }

    fn ctx<'a>() -> BalanceContext<'a> {
        BalanceContext {
            empty_kg: 600.0,
            payload_kg: 200.0,
            fuel_kg: 100.0,
            fuel_reserve_factor: 1.1,
            cl_max_landing: 2.0,
            wing_area: 16.0,
            stability: None,
        }
    }

    #[test]
    fn single_group_cg_is_its_station() {
        let mut i = inputs();
        i.empty = vec![item("All", 1.0, 0.5)];
        let r = analyse(&i, &ctx()).unwrap();
        assert!((r.sequence[0].cg_mac - 0.5).abs() < 1e-12);
        assert!((r.sequence[0].station - (2.0 + 0.75)).abs() < 1e-12);
    }

    #[test]
    fn moment_sum_matches_hand_calculation() {
        let r = analyse(&inputs(), &ctx()).unwrap();
        // Empty 600 kg: 240 kg at 0.4 MAC, 360 kg at 1.0 MAC -> 0.76 MAC.
        assert!(
            (r.sequence[0].cg_mac - 0.76).abs() < 1e-9,
            "{:?}",
            r.sequence[0]
        );
        // Takeoff: 600 + 80 (crew; item masses, payload 100 + 100 less than the 200 pool) + 200 + 100 fuel.
        let t = r
            .sequence
            .iter()
            .find(|s| s.name.starts_with("Takeoff"))
            .unwrap();
        assert!((t.mass - 980.0).abs() < 1e-9);
        let mom = 240.0 * 0.4 + 360.0 * 1.0 + 80.0 * 0.0 + 100.0 * 0.2 + 100.0 * 1.6 + 100.0 * 0.3;
        assert!((t.cg_mac - mom / 980.0).abs() < 1e-9);
    }

    #[test]
    fn envelope_bounds_every_state_and_extremes_are_hull_vertices() {
        let r = analyse(&inputs(), &ctx()).unwrap();
        assert!(r.envelope.len() >= 3);
        let (xmin, xmax) = r
            .envelope
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        assert!((xmin - r.forward_most.cg_mac).abs() < 1e-12);
        assert!((xmax - r.aft_most.cg_mac).abs() < 1e-12);
        for s in &r.sequence {
            assert!(
                s.cg_mac >= xmin - 1e-12 && s.cg_mac <= xmax + 1e-12,
                "{s:?}"
            );
        }
    }

    #[test]
    fn fuel_burns_tank_by_tank_in_listed_order() {
        let mut i = inputs();
        i.fuel_tank = vec![item("Fwd", 0.5, 0.0), item("Aft", 0.5, 2.0)];
        let r = analyse(&i, &ctx()).unwrap();
        let full = r
            .sequence
            .iter()
            .find(|s| s.name.starts_with("Takeoff"))
            .unwrap();
        let landing = r
            .sequence
            .iter()
            .find(|s| s.name.starts_with("Landing"))
            .unwrap();
        // Forward tank (50 kg) empties first, then 40.9 kg of the aft tank; 9.1 kg is left aft.
        let dry = 600.0 * 0.76 + 80.0 * 0.0 + 100.0 * 0.2 + 100.0 * 1.6;
        let left = 100.0 / 11.0;
        let want = (dry + left * 2.0) / (880.0 + left);
        assert!(
            (landing.cg_mac - want).abs() < 1e-9,
            "{} {want}",
            landing.cg_mac
        );
        assert!(full.mass > landing.mass);
        // Landing fuel is 1 - 1/1.1 of the fuel.
        assert!((landing.mass - (full.mass - 100.0 / 1.1)).abs() < 1e-6);
    }

    #[test]
    fn limits_follow_the_stability_result() {
        let si = StabilityInputs::default();
        let sr = stab(&si, 16.0).unwrap();
        let mut c = ctx();
        c.stability = Some((&si, &sr));
        let mut i = inputs();
        i.mac = Qty(0.0);
        let r = analyse(&i, &c).unwrap();
        assert!((r.mac - sr.mac).abs() < 1e-12);
        let a = r.aft_limit.as_ref().unwrap();
        assert!((a.cg_mac - sr.aft_cg_limit_mac).abs() < 1e-12);
        assert!(r.forward_limit.is_some());
        assert!(
            (r.static_margin_aft.unwrap() - (sr.neutral_point_mac - r.aft_most.cg_mac)).abs()
                < 1e-12
        );
    }

    #[test]
    fn forward_limit_moves_aft_with_a_weaker_tail() {
        let si = StabilityInputs::default();
        let sr = stab(&si, 16.0).unwrap();
        let mut c = ctx();
        c.stability = Some((&si, &sr));
        let strong = analyse(&inputs(), &c)
            .unwrap()
            .forward_limit
            .unwrap()
            .cg_mac;
        let mut i = inputs();
        i.tail_cl_min = -0.2;
        let weak = analyse(&i, &c).unwrap().forward_limit.unwrap().cg_mac;
        assert!(weak > strong, "{weak} {strong}");
        // Trim equation: at the limit the moment about the CG is zero.
        let cl = c.cl_max_landing / 1.69;
        let k = si.tail_efficiency * sr.htail_area / 16.0;
        let x = strong;
        let cl_h = -0.5;
        let cl_w = cl - k * cl_h;
        let x_ach = 0.25 + sr.tail_arm / sr.mac;
        let cm = cl_w * (x - si.wing_ac_mac) + (-0.10) - k * cl_h * (x_ach - x);
        assert!(cm.abs() < 1e-9, "{cm}");
    }

    #[test]
    fn out_of_limit_case_fails_the_check() {
        let mut i = inputs();
        i.aft_limit_mac = Some(0.5);
        i.forward_limit_mac = Some(0.0);
        let r = analyse(&i, &ctx()).unwrap();
        let c = r
            .checks
            .iter()
            .find(|c| c.name.contains("aft limit"))
            .unwrap();
        assert_eq!(c.status, Status::Fail);
    }

    #[test]
    fn rejects_bad_inputs() {
        let mut i = inputs();
        i.empty[0].fraction = Some(0.9);
        assert!(i.check().is_err());
        let mut i = inputs();
        i.payload[0].station = Some(Qty(1.0));
        assert!(i.check().is_err());
        let mut i = inputs();
        i.fuel_tank.clear();
        assert!(analyse(&i, &ctx()).is_err());
        assert!(toml::from_str::<BalanceInputs>("bogus = 1").is_err());
        let mut c = ctx();
        c.stability = None;
        let mut i = inputs();
        i.mac = Qty(0.0);
        assert!(analyse(&i, &c).is_err());
    }

    #[test]
    fn hull_of_a_square_with_an_interior_point() {
        let h = hull(vec![
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (0.5, 0.5),
        ]);
        assert_eq!(h.len(), 4);
    }
}
