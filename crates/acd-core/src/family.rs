//! Aircraft families: stretch variants that share a wing and an engine (report only).
//!
//! Each `[[family.variant]]` is evaluated against the sized base design (the solved design point):
//!
//! * the fuselage stretch adds structure mass `dM = f_fus * M_empty * ((L + dL) / L)^n - 1)`, a
//!   placeholder scaling (default linear in length, `n = 1`, `f_fus = 0.25` of empty mass),
//!   carried like extra payload in the weight closure;
//! * payload changes by `payload_delta` plus `seats_delta * payload_per_seat`;
//! * the variant is closed with the unchanged [`size_with`] (Raymer Ch. 6 / Roskam Part I Ch. 2
//!   fuel-fraction sizing and the project weight model);
//! * the **dedicated** reference keeps the base W/S and T/W, so wing area and thrust scale with
//!   the variant takeoff weight (a fresh wing and a rubber engine per variant);
//! * a **shared wing** keeps the base wing area (and span, so aspect ratio and the drag polar are
//!   unchanged): W/S then follows `W0 g / S_base` and the closure is iterated to a fixed point;
//!   the required T/W is re-read from the constraint diagram at that W/S;
//! * `thrust_scale = k` fixes the installed thrust at `k` times the base thrust (a fixed-size
//!   engine, Raymer ch. 3 "rubber" vs "fixed-size" engines); the available T/W is `k T / (W0 g)`.
//!
//! Commonality fraction = shared-parts mass over the variant empty mass: the base wing mass when
//! the wing is shared, the base engine mass when `thrust_scale = 1`, and `common_systems_fraction`
//! of the base fixed mass (systems, tails). The penalty is the variant against its dedicated design.
//!
//! Sources: the idea of a derivative family with a fuselage stretch, shared wing and re-engining is
//! discussed qualitatively in Raymer, Aircraft Design (6th ed.), Ch. 23 "Derivative Aircraft
//! Design" (no equations; the stretch, systems-sharing and payload-per-seat numbers above are
//! PLACEHOLDER values the user must calibrate). Numeric closure: Raymer Ch. 6, Roskam Part I Ch. 2.

use crate::atmosphere::G0;
use crate::constraints::Aero;
use crate::layout::ResolvedLayout;
use crate::mission::Segment;
use crate::sizing::{size_with, Masses, Sized};
use crate::units::{Length, Mass, Qty};
use crate::weights::WeightModel;
use serde::{Deserialize, Serialize};

fn d_fus() -> f64 {
    0.25 // PLACEHOLDER
}
fn d_exp() -> f64 {
    1.0 // PLACEHOLDER
}
fn d_sys() -> f64 {
    0.5 // PLACEHOLDER
}
fn d_seat() -> Mass {
    Qty(100.0) // PLACEHOLDER: kg per seat with baggage
}

/// `[family]`: shared assumptions and the variant list.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Family {
    /// Base fuselage length; needed when a variant has a `stretch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuselage_length: Option<Length>,
    /// Fuselage share of the base empty mass (PLACEHOLDER 0.25).
    #[serde(default = "d_fus")]
    pub fuselage_mass_fraction: f64,
    /// Fuselage mass scales with `(L / L0)^exponent` (PLACEHOLDER 1).
    #[serde(default = "d_exp")]
    pub fuselage_length_exponent: f64,
    /// Share of the base fixed (systems, tail) mass common to all variants (PLACEHOLDER 0.5).
    #[serde(default = "d_sys")]
    pub common_systems_fraction: f64,
    /// Payload per added or removed seat (PLACEHOLDER 100 kg).
    #[serde(default = "d_seat")]
    pub payload_per_seat: Mass,
    #[serde(default)]
    pub variant: Vec<Variant>,
}

/// One `[[family.variant]]`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub name: String,
    /// Fuselage length change (negative shrinks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stretch: Option<Length>,
    /// Payload change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_delta: Option<Mass>,
    /// Seats added (negative removes), at `payload_per_seat` each.
    #[serde(default)]
    pub seats_delta: i32,
    /// Installed thrust (or power) as a multiple of the base; default rubber engine at the required loading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thrust_scale: Option<f64>,
    /// Keep the base wing area and span.
    #[serde(default)]
    pub shared_wing: bool,
}

/// Check the family when a project is read.
pub fn check(f: &Family) -> Result<(), String> {
    if f.variant.is_empty() {
        return Err("family needs at least one [[family.variant]]".into());
    }
    let in01 = |x: f64| x.is_finite() && (0.0..=1.0).contains(&x);
    if !in01(f.fuselage_mass_fraction) || !in01(f.common_systems_fraction) {
        return Err(
            "family: fuselage_mass_fraction and common_systems_fraction must be in 0..1".into(),
        );
    }
    if !(f.fuselage_length_exponent.is_finite()
        && (0.0..=3.0).contains(&f.fuselage_length_exponent))
    {
        return Err("family: fuselage_length_exponent must be in 0..3".into());
    }
    if !(f.payload_per_seat.0.is_finite() && f.payload_per_seat.0 >= 0.0) {
        return Err("family: payload_per_seat must be >= 0".into());
    }
    if let Some(l) = f.fuselage_length {
        if !(l.0.is_finite() && l.0 > 0.0) {
            return Err("family: fuselage_length must be > 0".into());
        }
    }
    let mut seen = std::collections::HashSet::new();
    for v in &f.variant {
        if v.name.trim().is_empty() {
            return Err("family variant needs a name".into());
        }
        if !seen.insert(v.name.as_str()) {
            return Err(format!("family variant `{}` is defined twice", v.name));
        }
        if let Some(s) = v.stretch {
            let l = f.fuselage_length.ok_or_else(|| {
                format!(
                    "variant `{}` has a stretch: set family.fuselage_length",
                    v.name
                )
            })?;
            if !(s.0.is_finite() && l.0 + s.0 > 0.0) {
                return Err(format!(
                    "variant `{}`: stretched length must be > 0",
                    v.name
                ));
            }
        }
        if let Some(k) = v.thrust_scale {
            if !(k.is_finite() && k > 0.0) {
                return Err(format!("variant `{}`: thrust_scale must be > 0", v.name));
            }
        }
        if v.payload_delta.is_some_and(|p| !p.0.is_finite()) {
            return Err(format!(
                "variant `{}`: payload_delta must be finite",
                v.name
            ));
        }
    }
    Ok(())
}

/// One row of the family table.
#[derive(Clone, Debug, Serialize)]
pub struct VariantRow {
    pub name: String,
    pub stretch: f64,
    pub payload: f64,
    /// Fuselage mass added by the stretch (kg).
    pub fuselage_delta: f64,
    pub shared_wing: bool,
    pub thrust_scale: Option<f64>,
    /// `None` when the closure does not converge or the constraints are impossible.
    pub w0: Option<f64>,
    pub fuel: Option<f64>,
    pub empty: Option<f64>,
    pub wing_area: Option<f64>,
    /// Wing loading (N/m2).
    pub ws: Option<f64>,
    pub ws_over_base: Option<f64>,
    /// Required T/W (or P/W) from the constraint diagram at the variant W/S.
    pub required_loading: Option<f64>,
    /// Available loading `T / (W0 g)`.
    pub available_loading: Option<f64>,
    /// Installed thrust (N) or power (W).
    pub installed: Option<f64>,
    pub shared_mass: Option<f64>,
    /// Shared-parts mass over variant empty mass.
    pub commonality: Option<f64>,
    /// Takeoff mass of the dedicated design (base W/S and T/W) for the same payload.
    pub w0_dedicated: Option<f64>,
    pub fuel_dedicated: Option<f64>,
    /// `w0 / w0_dedicated - 1`.
    pub w0_penalty: Option<f64>,
    /// `fuel / fuel_dedicated - 1`.
    pub fuel_penalty: Option<f64>,
    /// W/S is within the wing-loading limit.
    pub ws_ok: bool,
    /// Available loading covers the requirement.
    pub thrust_ok: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct FamilyReport {
    pub base_w0: f64,
    pub base_payload: f64,
    pub base_fuel: f64,
    pub base_empty: f64,
    pub base_wing_area: f64,
    pub base_ws: f64,
    pub base_loading: f64,
    pub base_installed: f64,
    /// Wing-loading ceiling (N/m2) from the stall and landing constraints (inf when none).
    pub ws_limit: Option<f64>,
    pub rows: Vec<VariantRow>,
    /// Mean commonality over the variants that closed.
    pub mean_commonality: Option<f64>,
}

/// The solved base design the variants are measured against.
pub struct Base<'a> {
    pub ws: f64,
    pub loading: f64,
    pub sized: &'a Sized,
}

/// Evaluate every variant. `required(ws)` is the constraint-diagram loading at `ws`.
#[allow(clippy::too_many_arguments)]
pub fn analyse(
    fam: &Family,
    segments: &[Segment],
    masses: &Masses,
    model: &WeightModel,
    layout: &ResolvedLayout,
    aero: &Aero,
    base: &Base,
    ws_limit: f64,
    required: &dyn Fn(f64) -> Option<f64>,
) -> FamilyReport {
    let b = base.sized;
    let s_base = b.w0 * G0 / base.ws;
    let t_base = base.loading * b.w0 * G0;
    let size = |payload: f64, ws: f64, loading: f64| {
        let m = Masses {
            payload: Qty(payload),
            ..masses.clone()
        };
        size_with(&m, model, layout, segments, aero, ws, loading)
    };
    // Fixed-point closure: W/S follows the fixed wing area, loading follows a fixed thrust.
    let close = |payload: f64, shared: bool, scale: Option<f64>| -> Option<(Sized, f64, f64)> {
        let at = |w: f64| -> Option<(f64, f64)> {
            let ws = if shared { w * G0 / s_base } else { base.ws };
            let loading = match scale {
                Some(k) => k * t_base / (w * G0),
                None if shared => required(ws)?,
                None => base.loading,
            };
            Some((ws, loading))
        };
        let mut w = b.w0;
        let mut last = None;
        for _ in 0..500 {
            let (ws, l) = at(w)?;
            let s = size(payload, ws, l)?;
            let done = (s.w0 - w).abs() < 1e-9 * w;
            w = 0.5 * (w + s.w0);
            last = Some((s, ws, l));
            if done {
                return last;
            }
        }
        // Not converged: accept only a tight final iterate.
        let (s, ws, l) = last?;
        ((s.w0 - w).abs() < 1e-6 * w).then_some((s, ws, l))
    };
    let mut rows = Vec::new();
    for v in &fam.variant {
        let stretch = v.stretch.map_or(0.0, |s| s.0);
        let dfus = match (fam.fuselage_length, v.stretch) {
            (Some(l), Some(s)) => {
                fam.fuselage_mass_fraction
                    * b.empty
                    * (((l.0 + s.0) / l.0).powf(fam.fuselage_length_exponent) - 1.0)
            }
            _ => 0.0,
        };
        let payload = masses.payload.0
            + v.payload_delta.map_or(0.0, |p| p.0)
            + f64::from(v.seats_delta) * fam.payload_per_seat.0;
        // Stretch structure is carried like payload in the closure.
        let carried = payload + dfus;
        let ded = if carried > 0.0 {
            close(carried, false, None)
        } else {
            None
        };
        let act = if carried > 0.0 {
            close(carried, v.shared_wing, v.thrust_scale)
        } else {
            None
        };
        let mut row = VariantRow {
            name: v.name.clone(),
            stretch,
            payload,
            fuselage_delta: dfus,
            shared_wing: v.shared_wing,
            thrust_scale: v.thrust_scale,
            w0: None,
            fuel: None,
            empty: None,
            wing_area: None,
            ws: None,
            ws_over_base: None,
            required_loading: None,
            available_loading: None,
            installed: None,
            shared_mass: None,
            commonality: None,
            w0_dedicated: ded.as_ref().map(|d| d.0.w0),
            fuel_dedicated: ded.as_ref().map(|d| d.0.fuel),
            w0_penalty: None,
            fuel_penalty: None,
            ws_ok: false,
            thrust_ok: false,
        };
        if let Some((s, ws, l)) = act {
            let req = required(ws);
            // Stretch structure is part of the empty mass of the variant.
            let empty = s.empty + dfus;
            let shared = if v.shared_wing {
                b.wing.min(s.wing)
            } else {
                0.0
            } + if v.thrust_scale.is_some_and(|k| (k - 1.0).abs() < 1e-9) {
                b.engine.min(s.engine)
            } else {
                0.0
            } + fam.common_systems_fraction * b.fixed.min(s.fixed);
            let shared = shared.min(empty);
            row.w0 = Some(s.w0);
            row.fuel = Some(s.fuel);
            row.empty = Some(empty);
            row.wing_area = Some(s.w0 * G0 / ws);
            row.ws = Some(ws);
            row.ws_over_base = Some(ws / base.ws);
            row.required_loading = req;
            row.available_loading = Some(l);
            row.installed = Some(l * s.w0 * G0);
            row.shared_mass = Some(shared);
            row.commonality = Some(shared / empty);
            row.ws_ok = ws <= ws_limit * (1.0 + 1e-9);
            row.thrust_ok = req.is_some_and(|r| l >= r * (1.0 - 1e-9));
            if let Some((d, _, _)) = &ded {
                row.w0_penalty = Some(s.w0 / d.w0 - 1.0);
                row.fuel_penalty = Some(s.fuel / d.fuel - 1.0);
            }
        }
        rows.push(row);
    }
    let c: Vec<f64> = rows.iter().filter_map(|r| r.commonality).collect();
    FamilyReport {
        base_w0: b.w0,
        base_payload: b.payload,
        base_fuel: b.fuel,
        base_empty: b.empty,
        base_wing_area: s_base,
        base_ws: base.ws,
        base_loading: base.loading,
        base_installed: t_base,
        ws_limit: ws_limit.is_finite().then_some(ws_limit),
        mean_commonality: (!c.is_empty()).then(|| c.iter().sum::<f64>() / c.len() as f64),
        rows,
    }
}

fn pct(x: Option<f64>) -> String {
    x.map_or("n/a".into(), |x| format!("{:+.1}", 100.0 * x))
}

impl FamilyReport {
    /// Summary lines for the CLI.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![format!(
            "base: W0 {:.0} kg, wing area {:.2} m2, W/S {:.0} N/m2, loading {:.4}",
            self.base_w0, self.base_wing_area, self.base_ws, self.base_loading
        )];
        v.push(format!(
            "{:<20} {:>8} {:>9} {:>8} {:>8} {:>8} {:>8} {:>8}  {}",
            "variant",
            "W0 (kg)",
            "W/S (Pa)",
            "req T/W",
            "avail",
            "common %",
            "W0 pen %",
            "fuel pen %",
            "checks"
        ));
        for r in &self.rows {
            let f = |x: Option<f64>, d: usize| x.map_or("n/a".to_string(), |x| format!("{x:.d$}"));
            let status = if r.w0.is_none() {
                "no closure".to_string()
            } else {
                let mut s = vec![];
                if !r.ws_ok {
                    s.push("W/S over limit");
                }
                if !r.thrust_ok {
                    s.push("thrust short");
                }
                if s.is_empty() {
                    "ok".into()
                } else {
                    s.join(", ")
                }
            };
            v.push(format!(
                "{:<20} {:>8} {:>9} {:>8} {:>8} {:>8} {:>8} {:>8}  {}",
                r.name,
                f(r.w0, 0),
                f(r.ws, 0),
                f(r.required_loading, 4),
                f(r.available_loading, 4),
                r.commonality
                    .map_or("n/a".into(), |x| format!("{:.1}", 100.0 * x)),
                pct(r.w0_penalty),
                pct(r.fuel_penalty),
                status
            ));
        }
        if let Some(c) = self.mean_commonality {
            v.push(format!("mean commonality {:.1} %", 100.0 * c));
        }
        v.push(
            "pen = penalty: the variant's W0 and fuel against the same variant designed dedicated (own wing and engine at the base W/S and T/W)"
                .into(),
        );
        v
    }

    /// Per-variant table as CSV.
    pub fn csv(&self) -> String {
        let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        let f = |x: Option<f64>, d: usize| x.map_or(String::new(), |x| format!("{x:.d$}"));
        let mut s = String::from(
            "variant,stretch_m,payload_kg,fuselage_delta_kg,shared_wing,thrust_scale,w0_kg,fuel_kg,empty_kg,wing_area_m2,ws_n_m2,ws_over_base,required_loading,available_loading,installed,shared_mass_kg,commonality,w0_dedicated_kg,w0_penalty,fuel_penalty,ws_ok,thrust_ok\n",
        );
        s += &format!(
            "\"base\",0,{:.2},0,,,{:.2},{:.2},{:.2},{:.3},{:.1},1,{:.5},{:.5},{:.1},,1,,,,,\n",
            self.base_payload,
            self.base_w0,
            self.base_fuel,
            self.base_empty,
            self.base_wing_area,
            self.base_ws,
            self.base_loading,
            self.base_loading,
            self.base_installed
        );
        for r in &self.rows {
            s += &format!(
                "{},{:.3},{:.2},{:.2},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
                q(&r.name),
                r.stretch,
                r.payload,
                r.fuselage_delta,
                r.shared_wing,
                f(r.thrust_scale, 4),
                f(r.w0, 2),
                f(r.fuel, 2),
                f(r.empty, 2),
                f(r.wing_area, 3),
                f(r.ws, 1),
                f(r.ws_over_base, 4),
                f(r.required_loading, 5),
                f(r.available_loading, 5),
                f(r.installed, 1),
                f(r.shared_mass, 2),
                f(r.commonality, 4),
                f(r.w0_dedicated, 2),
                f(r.w0_penalty, 5),
                f(r.fuel_penalty, 5),
                r.ws_ok,
                r.thrust_ok
            );
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use crate::solve::solve;

    fn project() -> Project {
        let t = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/family_utility.toml"
        ))
        .unwrap();
        Project::from_toml(&t).unwrap()
    }

    #[test]
    fn dedicated_unstretched_variant_reproduces_the_base() {
        let mut p = project();
        let f = p.family.as_mut().unwrap();
        f.variant = vec![Variant {
            name: "same".into(),
            stretch: None,
            payload_delta: None,
            seats_delta: 0,
            thrust_scale: None,
            shared_wing: false,
        }];
        let s = solve(&p);
        let r = &s.family.unwrap().rows[0];
        let w0 = s.design.unwrap().sized.w0;
        assert!((r.w0.unwrap() - w0).abs() < 1e-6 * w0);
        assert!(r.w0_penalty.unwrap().abs() < 1e-9);
    }

    #[test]
    fn stretch_adds_weight_and_shared_wing_raises_loading_and_commonality() {
        let s = solve(&project());
        let d = s.design.as_ref().unwrap();
        let f = s.family.as_ref().unwrap();
        let (new_wing, shared) = (&f.rows[0], &f.rows[1]);
        assert!(new_wing.w0.unwrap() > d.sized.w0 && new_wing.fuselage_delta > 0.0);
        // New wing keeps W/S; shared wing keeps the area and so raises W/S.
        assert!((new_wing.ws.unwrap() - d.ws).abs() < 1e-9);
        assert!((shared.wing_area.unwrap() - d.wing_area).abs() < 1e-6 * d.wing_area);
        assert!(shared.ws.unwrap() > d.ws);
        assert!(shared.commonality.unwrap() > new_wing.commonality.unwrap());
        // Commonality is a fraction of empty mass; the base is 100 percent by definition.
        for r in &f.rows {
            let c = r.commonality.unwrap();
            assert!((0.0..=1.0).contains(&c));
        }
    }

    #[test]
    fn fixed_engine_thrust_is_scale_times_base_and_penalty_is_signed() {
        let s = solve(&project());
        let d = s.design.as_ref().unwrap();
        let f = s.family.as_ref().unwrap();
        let sh = &f.rows[1];
        assert!((sh.installed.unwrap() - 1.1 * d.installed).abs() < 1e-6 * d.installed);
        assert!(
            (sh.available_loading.unwrap() * sh.w0.unwrap() * G0 - sh.installed.unwrap()).abs()
                < 1e-6 * d.installed
        );
        assert!(sh.w0_penalty.is_some());
        // Shortened variant with the engine unchanged shares it.
        let short = &f.rows[2];
        assert!(short.w0.unwrap() < d.sized.w0);
        assert!(short.shared_mass.unwrap() > 0.0 && short.thrust_ok);
    }

    #[test]
    fn bad_input_is_rejected() {
        let mut f = project().family.unwrap();
        assert!(check(&f).is_ok());
        f.fuselage_length = None;
        assert!(check(&f).is_err());
        let mut f = project().family.unwrap();
        f.variant[1].name = f.variant[0].name.clone();
        assert!(check(&f).is_err());
        let mut f = project().family.unwrap();
        f.variant[0].thrust_scale = Some(0.0);
        assert!(check(&f).is_err());
        let mut f = project().family.unwrap();
        f.variant[2].stretch = Some(Qty(-20.0));
        assert!(check(&f).is_err());
        f.variant.clear();
        assert!(check(&f).is_err());
    }
}
