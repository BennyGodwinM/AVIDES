//! Infrared signature first look: exhaust plume and hot tailpipe radiant intensity in
//! user-given wavelength bands, aerodynamic skin heating and a detection-range estimate against
//! a detector threshold.
//!
//! Report-only, like [`crate::balance`] and [`crate::landing_gear`]: it never changes the
//! sizing. The flight condition (altitude, Mach) defaults to the first cruise segment of the
//! mission; the engine count defaults to `[installation] engines`; the sea-level static thrust
//! and T/W of the sized design are shown for context. Everything else is an input.
//!
//! Method
//! * Planck blackbody spectral exitance `M_l = c1 / (l^5 (exp(c2 / (l T)) - 1))` with
//!   `c1 = 2 pi h c^2 = 3.7418e8 W um^4/m2` and `c2 = h c / k = 14387.8 um K`, integrated over
//!   the band `[l1, l2]` by Simpson's rule in `ln l`. Checked in the unit tests against the
//!   Wien displacement law `l_max T = 2897.77 um K` and the Stefan-Boltzmann total
//!   `sigma T^4`. These are textbook physics, not equations of the design books in
//!   `/books` (Raymer Sec. 8.5 treats IR detectability only qualitatively and Mattingly Sec.
//!   10.3.2.4 only mentions the signature), so the sources are PLACEHOLDER-cited to a general
//!   radiometry text.
//! * A Lambertian grey source of emissivity `e` and projected area `A` radiates the band
//!   intensity `I = e A (M(T) - M(T_bg)) / pi` in W/sr, net of a background at `T_bg` (the
//!   ambient air temperature unless given), so a source at the background temperature has zero
//!   contrast. This replaces a full sky and ground radiance model (PLACEHOLDER).
//! * Hot-metal tailpipe: the nozzle exit area seen at aspect angle `theta` (0 = looking up the
//!   tailpipe), `A cos(theta)`, at the tailpipe temperature `tailpipe_temperature_k`.
//! * Plume: a cylinder of the nozzle diameter `D` and length `n D`, projected area
//!   `A cos(theta) + D n D sin(theta)`, at the mean plume temperature
//!   `plume_temperature_fraction * exhaust_temperature_k` with one effective band emissivity
//!   `plume_emissivity`. A real plume is a hot CO2 / H2O gas radiating in bands (4.3 um CO2 in
//!   the 3-5 um band), not grey, so this is an order-of-magnitude estimate (PLACEHOLDER
//!   emissivity and length).
//! * Aerodynamic skin heating: stagnation temperature `Tt = T (1 + (gamma - 1)/2 M^2)`
//!   (Mattingly Eq. 1.1, checked against the text) and adiabatic wall temperature
//!   `T_aw = T (1 + r (gamma - 1)/2 M^2)` with recovery factor `r` (about 0.85 laminar,
//!   0.89 turbulent flat plate; not in the books, PLACEHOLDER 0.89). The heated skin area seen
//!   by the sensor is an input.
//! * Detection: the irradiance at range `R` is `E = I tau(R) / R^2` with
//!   `tau = exp(-beta R)` and `beta` the band extinction coefficient (km^-1, PLACEHOLDER: a
//!   clear-air value from a tabulated model such as MODTRAN should replace it). The detector
//!   needs `E >= snr * NEI` with `NEI` the noise-equivalent irradiance; the range is solved by
//!   bisection. The range with no atmosphere (`beta = 0`) is shown as the upper bound.
//!
//! Limitations: no solar or earthshine reflection, no cloud or sky background model, no
//! plume spectral (band-model) radiance, no nozzle view factor shadowing, no sensor optics or
//! false-alarm statistics, and a single aspect angle. Every default noted PLACEHOLDER is an
//! assumption to edit.

use crate::atmosphere::{isa, GAMMA};
use crate::stability::{Check, Status};
use crate::units::{Length, Qty, AREA};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// First radiation constant `2 pi h c^2`, W um^4 / m2.
const C1: f64 = 3.741_771_852e8;
/// Second radiation constant `h c / k`, um K.
const C2: f64 = 14_387.768_8;
/// Wien displacement constant `l_max T`, um K.
const WIEN_UM_K: f64 = 2_897.771_955;
/// Simpson intervals (even) over the band in `ln l`.
const SIMPSON_N: usize = 4000;

/// Planck spectral exitance, W/m2 per um, at wavelength `l_um` (um) and temperature `t` (K).
pub fn planck_exitance(l_um: f64, t: f64) -> f64 {
    if l_um <= 0.0 || t <= 0.0 {
        return 0.0;
    }
    let x = C2 / (l_um * t);
    if x > 700.0 {
        return 0.0;
    }
    C1 / (l_um.powi(5) * x.exp_m1())
}

/// Blackbody exitance (W/m2) in the band `[l1, l2]` um at temperature `t` K.
pub fn band_exitance(l1_um: f64, l2_um: f64, t: f64) -> f64 {
    if !(l1_um > 0.0 && l2_um > l1_um && t > 0.0) {
        return 0.0;
    }
    // integral of M(l) dl = integral of M(l) l ds with l = exp(s)
    let (s1, s2) = (l1_um.ln(), l2_um.ln());
    let h = (s2 - s1) / SIMPSON_N as f64;
    let f = |s: f64| {
        let l = s.exp();
        planck_exitance(l, t) * l
    };
    let mut sum = f(s1) + f(s2);
    for i in 1..SIMPSON_N {
        let w = if i % 2 == 1 { 4.0 } else { 2.0 };
        sum += w * f(s1 + h * i as f64);
    }
    sum * h / 3.0
}

/// Wavelength (um) of the peak of the Planck spectral exitance at `t` K, found numerically.
pub fn peak_wavelength_um(t: f64) -> f64 {
    // golden-section search on ln l around the Wien estimate
    let guess = WIEN_UM_K / t;
    let (mut a, mut b) = ((0.2 * guess).ln(), (5.0 * guess).ln());
    let g = (5.0_f64.sqrt() - 1.0) / 2.0;
    // maximise the spectral exitance M_l itself (not M_l l)
    let f = |s: f64| planck_exitance(s.exp(), t);
    let (mut c, mut d) = (b - g * (b - a), a + g * (b - a));
    for _ in 0..200 {
        if f(c) > f(d) {
            b = d;
        } else {
            a = c;
        }
        c = b - g * (b - a);
        d = a + g * (b - a);
    }
    (0.5 * (a + b)).exp()
}

/// One wavelength band with its detector and atmosphere.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Band {
    pub name: String,
    pub lambda_min_um: f64,
    pub lambda_max_um: f64,
    /// Detector noise-equivalent irradiance in the band at the aperture, W/m2. Required.
    pub nei_w_m2: f64,
    /// Required signal-to-noise ratio (E >= snr NEI). PLACEHOLDER 5.
    pub snr: f64,
    /// Atmospheric extinction coefficient, 1/km. PLACEHOLDER 0.2.
    pub extinction_per_km: f64,
}

impl Default for Band {
    fn default() -> Self {
        Band {
            name: String::new(),
            lambda_min_um: 0.0,
            lambda_max_um: 0.0,
            nei_w_m2: 0.0,
            snr: 5.0,
            extinction_per_km: 0.2,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct IrSignatureInputs {
    /// Nozzle exit gas temperature, K (mean over the exit). Required.
    pub exhaust_temperature_k: f64,
    /// Nozzle exit area per engine. Required.
    pub nozzle_area: Qty<AREA>,
    /// Engines; omitted: `[installation] engines` or 1.
    pub engines: Option<f64>,
    /// Tailpipe wall temperature as a fraction of the exhaust temperature. PLACEHOLDER 0.8.
    pub tailpipe_temperature_fraction: f64,
    /// Hot-metal emissivity (oxidised nozzle metal 0.7 to 0.9). PLACEHOLDER 0.8.
    pub tailpipe_emissivity: f64,
    /// Mean plume temperature as a fraction of the exhaust temperature. PLACEHOLDER 0.7.
    pub plume_temperature_fraction: f64,
    /// Effective grey plume emissivity in the band. PLACEHOLDER 0.1.
    pub plume_emissivity: f64,
    /// Visible plume length in nozzle diameters. PLACEHOLDER 5.
    pub plume_length_diameters: f64,
    /// Viewing aspect angle from the tail (0 = looking up the tailpipe, 90 = beam), deg.
    pub aspect_deg: f64,
    /// Heated skin area seen by the sensor; omitted: no skin term.
    pub skin_area: Option<Qty<AREA>>,
    /// Skin emissivity (painted skin about 0.9). PLACEHOLDER.
    pub skin_emissivity: f64,
    /// Recovery factor of the boundary layer; 0.89 turbulent, 0.85 laminar. PLACEHOLDER.
    pub recovery_factor: f64,
    /// Flight altitude and Mach; omitted: the first cruise segment of the mission.
    pub altitude: Option<Length>,
    pub mach: Option<f64>,
    /// Background temperature, K; omitted: the ambient air temperature.
    pub background_temperature_k: Option<f64>,
    /// Optional goal: the detection range in km should not exceed this (check per band).
    pub max_detection_range_km: Option<f64>,
    /// Wavelength bands, e.g. 3 to 5 um and 8 to 12 um. At least one.
    pub band: Vec<Band>,
}

impl Default for IrSignatureInputs {
    fn default() -> Self {
        IrSignatureInputs {
            exhaust_temperature_k: 0.0,
            nozzle_area: Qty(0.0),
            engines: None,
            tailpipe_temperature_fraction: 0.8,
            tailpipe_emissivity: 0.8,
            plume_temperature_fraction: 0.7,
            plume_emissivity: 0.1,
            plume_length_diameters: 5.0,
            aspect_deg: 0.0,
            skin_area: None,
            skin_emissivity: 0.9,
            recovery_factor: 0.89,
            altitude: None,
            mach: None,
            background_temperature_k: None,
            max_detection_range_km: None,
            band: vec![],
        }
    }
}

impl IrSignatureInputs {
    pub fn check(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("[ir_signature] {m}"));
        if !(self.exhaust_temperature_k.is_finite() && self.exhaust_temperature_k > 0.0) {
            return bad("exhaust_temperature_k must be positive");
        }
        if !(self.nozzle_area.0.is_finite() && self.nozzle_area.0 > 0.0) {
            return bad("nozzle_area must be positive");
        }
        if self.engines.is_some_and(|n| !(n.is_finite() && n >= 1.0)) {
            return bad("engines must be at least 1");
        }
        for (n, v) in [
            (
                "tailpipe_temperature_fraction",
                self.tailpipe_temperature_fraction,
            ),
            (
                "plume_temperature_fraction",
                self.plume_temperature_fraction,
            ),
        ] {
            if !(v > 0.0 && v <= 1.0) {
                return bad(&format!("{n} must be in (0, 1]"));
            }
        }
        for (n, v) in [
            ("tailpipe_emissivity", self.tailpipe_emissivity),
            ("plume_emissivity", self.plume_emissivity),
            ("skin_emissivity", self.skin_emissivity),
        ] {
            if !(0.0..=1.0).contains(&v) {
                return bad(&format!("{n} must be in [0, 1]"));
            }
        }
        if !(self.plume_length_diameters.is_finite() && self.plume_length_diameters >= 0.0) {
            return bad("plume_length_diameters must not be negative");
        }
        if !(0.0..=90.0).contains(&self.aspect_deg) {
            return bad("aspect_deg must be in [0, 90]");
        }
        if !(self.recovery_factor > 0.0 && self.recovery_factor <= 1.0) {
            return bad("recovery_factor must be in (0, 1]");
        }
        if self
            .skin_area
            .is_some_and(|a| !(a.0.is_finite() && a.0 > 0.0))
        {
            return bad("skin_area must be positive");
        }
        if self.mach.is_some_and(|m| !(m.is_finite() && m >= 0.0)) {
            return bad("mach must not be negative");
        }
        if self.altitude.is_some_and(|h| !h.0.is_finite()) {
            return bad("altitude must be finite");
        }
        if self
            .background_temperature_k
            .is_some_and(|t| !(t.is_finite() && t > 0.0))
        {
            return bad("background_temperature_k must be positive");
        }
        if self
            .max_detection_range_km
            .is_some_and(|r| !(r.is_finite() && r > 0.0))
        {
            return bad("max_detection_range_km must be positive");
        }
        if self.band.is_empty() {
            return bad("give at least one [[ir_signature.band]]");
        }
        for b in &self.band {
            if !(b.lambda_min_um > 0.0 && b.lambda_max_um > b.lambda_min_um) {
                return bad("each band needs 0 < lambda_min_um < lambda_max_um");
            }
            if !(b.nei_w_m2.is_finite() && b.nei_w_m2 > 0.0) {
                return bad("each band needs a positive nei_w_m2");
            }
            if !(b.snr.is_finite() && b.snr > 0.0) {
                return bad("snr must be positive");
            }
            if !(b.extinction_per_km.is_finite() && b.extinction_per_km >= 0.0) {
                return bad("extinction_per_km must not be negative");
            }
        }
        Ok(())
    }
}

/// What `analyse` needs from the sized design and mission.
pub struct IrSignatureContext {
    /// Flight condition of the first cruise segment, (altitude m, Mach), when the mission has one.
    pub cruise: Option<(f64, f64)>,
    /// `[installation] engines`, when given.
    pub engines: Option<f64>,
    /// Sea-level static thrust of the sized design (N) and its takeoff mass (kg); thrust-based
    /// propulsion only.
    pub sls_thrust_n: Option<f64>,
    pub weight_kg: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct BandReport {
    pub name: String,
    pub lambda_min_um: f64,
    pub lambda_max_um: f64,
    /// Net band intensities, W/sr, all engines.
    pub plume_w_sr: f64,
    pub tailpipe_w_sr: f64,
    pub skin_w_sr: f64,
    pub total_w_sr: f64,
    pub nei_w_m2: f64,
    pub snr: f64,
    pub extinction_per_km: f64,
    /// Detection range with the atmosphere, km, and with none (upper bound), km.
    pub detection_range_km: f64,
    pub detection_range_vacuum_km: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct IrSignatureReport {
    pub altitude_m: f64,
    pub mach: f64,
    pub flight_source: String,
    pub engines: f64,
    pub ambient_k: f64,
    pub background_k: f64,
    pub stagnation_k: f64,
    pub skin_recovery_k: f64,
    pub tailpipe_k: f64,
    pub plume_k: f64,
    pub nozzle_diameter_m: f64,
    pub plume_area_m2: f64,
    pub tailpipe_area_m2: f64,
    /// Sea-level static thrust per engine, N, and thrust-to-weight, when known.
    pub thrust_per_engine_n: Option<f64>,
    pub thrust_to_weight: Option<f64>,
    pub bands: Vec<BandReport>,
    pub checks: Vec<Check>,
    pub notes: Vec<String>,
}

impl IrSignatureReport {
    /// (label, value text) rows for tables in every report format.
    pub fn rows(&self) -> Vec<(String, String)> {
        let mut v = vec![
            (
                "Flight condition".into(),
                format!(
                    "{:.0} m, Mach {:.2} ({})",
                    self.altitude_m, self.mach, self.flight_source
                ),
            ),
            (
                "Temperatures (ambient / stagnation / skin)".into(),
                format!(
                    "{:.0} / {:.0} / {:.0} K",
                    self.ambient_k, self.stagnation_k, self.skin_recovery_k
                ),
            ),
            (
                "Tailpipe / plume temperature".into(),
                format!("{:.0} / {:.0} K", self.tailpipe_k, self.plume_k),
            ),
            (
                "Engines, nozzle diameter".into(),
                format!("{:.0}, {:.3} m", self.engines, self.nozzle_diameter_m),
            ),
        ];
        if let (Some(t), Some(tw)) = (self.thrust_per_engine_n, self.thrust_to_weight) {
            v.push((
                "Sea-level static thrust / T/W".into(),
                format!("{:.1} kN per engine, T/W {:.2}", t / 1000.0, tw),
            ));
        }
        for b in &self.bands {
            let p = format!(
                "{} ({:.1} to {:.1} um)",
                b.name, b.lambda_min_um, b.lambda_max_um
            );
            v.push((
                format!("{p} intensity"),
                format!(
                    "{:.1} W/sr (plume {:.1}, tailpipe {:.1}, skin {:.1})",
                    b.total_w_sr, b.plume_w_sr, b.tailpipe_w_sr, b.skin_w_sr
                ),
            ));
            v.push((
                format!("{p} detection range"),
                format!(
                    "{:.1} km (no atmosphere {:.1} km), NEI {:.1e} W/m2 x SNR {:.1}",
                    b.detection_range_km, b.detection_range_vacuum_km, b.nei_w_m2, b.snr
                ),
            ));
        }
        v
    }
}

/// Net grey-body band intensity, W/sr, of a source of area `area`, emissivity `eps`, at `t`
/// against a background at `t_bg`.
fn intensity(area: f64, eps: f64, t: f64, t_bg: f64, l1: f64, l2: f64) -> f64 {
    let net = band_exitance(l1, l2, t) - band_exitance(l1, l2, t_bg);
    (eps * area * net / PI).max(0.0)
}

/// Range (m) where `i tau(R) / R^2 = e_th`, `tau = exp(-beta R)`; 0 when the source is below
/// the threshold even at 1 m.
fn solve_range(i: f64, e_th: f64, beta_per_m: f64) -> f64 {
    if !(i > 0.0 && e_th > 0.0) {
        return 0.0;
    }
    let g = |r: f64| i.ln() - beta_per_m * r - 2.0 * r.ln() - e_th.ln();
    let (mut lo, mut hi) = (1.0_f64, 1.0e8_f64);
    if g(lo) < 0.0 {
        return 0.0;
    }
    if g(hi) > 0.0 {
        return hi;
    }
    for _ in 0..200 {
        let mid = (lo * hi).sqrt();
        if g(mid) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

pub fn analyse(
    inp: &IrSignatureInputs,
    ctx: &IrSignatureContext,
) -> Result<IrSignatureReport, String> {
    inp.check()?;
    let mut notes = vec![];
    let (alt, mach, flight_source) = match (inp.altitude, inp.mach, ctx.cruise) {
        (Some(h), Some(m), _) => (h.0, m, "inputs".to_string()),
        (h, m, Some((ch, cm))) => (
            h.map(|q| q.0).unwrap_or(ch),
            m.unwrap_or(cm),
            if h.is_none() && m.is_none() {
                "first cruise segment".to_string()
            } else {
                "inputs and first cruise segment".to_string()
            },
        ),
        _ => {
            return Err(
                "[ir_signature] give altitude and mach (the mission has no cruise segment)".into(),
            )
        }
    };
    let atm = isa(alt);
    let t_amb = atm.temperature;
    let t_bg = inp.background_temperature_k.unwrap_or(t_amb);
    let m2 = 0.5 * (GAMMA - 1.0) * mach * mach;
    let t_stag = t_amb * (1.0 + m2);
    let t_aw = t_amb * (1.0 + inp.recovery_factor * m2);
    let engines = inp.engines.or(ctx.engines).unwrap_or(1.0);
    let a_noz = inp.nozzle_area.0;
    let d = (4.0 * a_noz / PI).sqrt();
    let th = inp.aspect_deg.to_radians();
    let tailpipe_area = engines * a_noz * th.cos();
    let plume_area = engines * (a_noz * th.cos() + d * inp.plume_length_diameters * d * th.sin());
    let t_pipe = inp.tailpipe_temperature_fraction * inp.exhaust_temperature_k;
    let t_plume = inp.plume_temperature_fraction * inp.exhaust_temperature_k;
    if t_plume <= t_bg {
        notes.push("The mean plume temperature is not above the background: no plume term.".into());
    }
    let skin_area = inp.skin_area.map(|a| a.0);
    if skin_area.is_none() {
        notes.push("No skin_area given: the aerodynamic heating term is omitted.".into());
    }
    let mut bands = vec![];
    let mut checks = vec![];
    for b in &inp.band {
        let (l1, l2) = (b.lambda_min_um, b.lambda_max_um);
        let plume = intensity(plume_area, inp.plume_emissivity, t_plume, t_bg, l1, l2);
        let pipe = intensity(tailpipe_area, inp.tailpipe_emissivity, t_pipe, t_bg, l1, l2);
        let skin = skin_area
            .map(|a| intensity(a, inp.skin_emissivity, t_aw, t_bg, l1, l2))
            .unwrap_or(0.0);
        let total = plume + pipe + skin;
        let e_th = b.snr * b.nei_w_m2;
        let r = solve_range(total, e_th, b.extinction_per_km / 1000.0) / 1000.0;
        let r0 = solve_range(total, e_th, 0.0) / 1000.0;
        if let Some(goal) = inp.max_detection_range_km {
            let status = if r <= goal { Status::Ok } else { Status::Warn };
            checks.push(Check {
                name: format!("Detection range, {}", b.name),
                value: r,
                lo: None,
                hi: Some(goal),
                status,
                note: "max_detection_range_km goal; a detection range above it is a warning".into(),
            });
        }
        bands.push(BandReport {
            name: b.name.clone(),
            lambda_min_um: l1,
            lambda_max_um: l2,
            plume_w_sr: plume,
            tailpipe_w_sr: pipe,
            skin_w_sr: skin,
            total_w_sr: total,
            nei_w_m2: b.nei_w_m2,
            snr: b.snr,
            extinction_per_km: b.extinction_per_km,
            detection_range_km: r,
            detection_range_vacuum_km: r0,
        });
    }
    notes.push(
        "First look: grey bodies, no reflected sun or earthshine, no sky background model; \
         emissivities, plume size and extinction are PLACEHOLDER inputs."
            .into(),
    );
    let thrust_per_engine_n = ctx.sls_thrust_n.map(|t| t / engines);
    let thrust_to_weight = ctx
        .sls_thrust_n
        .filter(|_| ctx.weight_kg > 0.0)
        .map(|t| t / (ctx.weight_kg * crate::atmosphere::G0));
    Ok(IrSignatureReport {
        altitude_m: alt,
        mach,
        flight_source,
        engines,
        ambient_k: t_amb,
        background_k: t_bg,
        stagnation_k: t_stag,
        skin_recovery_k: t_aw,
        tailpipe_k: t_pipe,
        plume_k: t_plume,
        nozzle_diameter_m: d,
        plume_area_m2: plume_area,
        tailpipe_area_m2: tailpipe_area,
        thrust_per_engine_n,
        thrust_to_weight,
        bands,
        checks,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stefan-Boltzmann constant, W/(m2 K4).
    const SIGMA: f64 = 5.670_374_419e-8;

    #[test]
    fn stefan_boltzmann_total() {
        for t in [300.0, 800.0, 1500.0] {
            let m = band_exitance(0.05 * WIEN_UM_K / t, 2000.0 * WIEN_UM_K / t, t);
            let sb = SIGMA * t.powi(4);
            assert!((m / sb - 1.0).abs() < 2e-3, "T {t}: {m} vs {sb}");
        }
    }

    #[test]
    fn wien_displacement() {
        for t in [300.0, 1000.0, 2500.0] {
            let l = peak_wavelength_um(t);
            assert!((l * t / WIEN_UM_K - 1.0).abs() < 1e-3, "T {t}: {l}");
        }
    }

    #[test]
    fn band_is_a_fraction_of_the_total() {
        // 1000 K: lambda T = 3000 and 5000 um K; the textbook blackbody fractions
        // F(0 to l T) are 0.2732 and 0.6337, so the 3 to 5 um band holds 0.3605 of sigma T^4.
        let t = 1000.0;
        let f = band_exitance(3.0, 5.0, t) / (SIGMA * t.powi(4));
        assert!((f - (0.63372 - 0.27323)).abs() < 2e-3, "{f}");
    }

    #[test]
    fn range_follows_inverse_square_without_atmosphere() {
        let r = solve_range(1000.0, 1e-6, 0.0);
        assert!((r - (1000.0_f64 / 1e-6).sqrt()).abs() / r < 1e-6);
        // the atmosphere shortens it and the result satisfies the equation
        let b = 0.2e-3;
        let ra = solve_range(1000.0, 1e-6, b);
        assert!(ra < r);
        assert!((1000.0 * (-b * ra).exp() / (ra * ra) / 1e-6 - 1.0).abs() < 1e-6);
        assert_eq!(solve_range(0.0, 1e-6, 0.0), 0.0);
    }

    fn inputs() -> IrSignatureInputs {
        IrSignatureInputs {
            exhaust_temperature_k: 900.0,
            nozzle_area: Qty(0.3),
            skin_area: Some(Qty(5.0)),
            band: vec![Band {
                name: "MWIR".into(),
                lambda_min_um: 3.0,
                lambda_max_um: 5.0,
                nei_w_m2: 1e-9,
                ..Band::default()
            }],
            ..IrSignatureInputs::default()
        }
    }

    fn ctx() -> IrSignatureContext {
        IrSignatureContext {
            cruise: Some((10_000.0, 0.8)),
            engines: Some(2.0),
            sls_thrust_n: Some(100_000.0),
            weight_kg: 20_000.0,
        }
    }

    #[test]
    fn skin_heating_and_detection() {
        let r = analyse(&inputs(), &ctx()).unwrap();
        // Mattingly Eq. 1.1 and the recovery-factor form at Mach 0.8, ISA 10 km (223.15 K).
        assert!((r.stagnation_k - 223.15 * 1.128).abs() < 0.1);
        assert!((r.skin_recovery_k - 223.15 * (1.0 + 0.89 * 0.128)).abs() < 0.1);
        assert_eq!(r.engines, 2.0);
        assert!(r.thrust_to_weight.unwrap() > 0.4);
        let b = &r.bands[0];
        assert!(b.total_w_sr > 0.0 && b.detection_range_km > 0.0);
        assert!(b.detection_range_km < b.detection_range_vacuum_km);
        // a hotter exhaust is seen from farther away
        let mut hot = inputs();
        hot.exhaust_temperature_k = 1200.0;
        let h = analyse(&hot, &ctx()).unwrap();
        assert!(h.bands[0].detection_range_km > b.detection_range_km);
    }

    #[test]
    fn needs_a_flight_condition_and_a_band() {
        let none = IrSignatureContext {
            cruise: None,
            ..ctx()
        };
        assert!(analyse(&inputs(), &none).is_err());
        let mut i = inputs();
        i.band.clear();
        assert!(i.check().is_err());
        let mut i = inputs();
        i.altitude = Some(Qty(5000.0));
        i.mach = Some(0.5);
        assert!(analyse(&i, &none).is_ok());
    }
}
