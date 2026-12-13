//! First-look survivability: radar cross section (RCS) from simple shapes, the detection range
//! it implies, and an optional infrared (IR) intensity estimate.
//!
//! This is Rust-only post-processing of the `[survivability]` section. It does not feed the
//! constraint diagram, the sizing loop or the Python optimizer, and the RCS is not a substitute
//! for a method-of-moments or physical-optics code: it is a rough order-of-magnitude number from
//! public textbook formulas, good for comparing shaping choices against each other.
//!
//! Method (the aircraft is decomposed into primitives, as in the AIAA *Aerospace Design
//! Engineer's Guide*, 5th ed., Sec. 8 "Radar Cross Section", which says a collection of basic
//! shapes "will give a rough order of magnitude RCS estimate" for initial design, and that
//! tilting a surface or realigning an edge a few degrees can cut the RCS by 20 to 30 dB):
//!
//! * flat plate at normal incidence: sigma = 4 pi A^2 / lambda^2
//! * cylinder at broadside: sigma = 2 pi a l^2 / lambda (a radius, l length)
//! * sphere (optics regime): sigma = pi a^2 (AIAA guide)
//! * dihedral (right angle, square plates of side a): sigma = 8 pi a^4 / lambda^2
//! * edge: sigma = lambda L^2 / (4 pi) in the direction normal to a straight edge of length L,
//!   a rough order-of-magnitude placeholder (the AIAA guide gives edge diffraction and leading
//!   and trailing edge spikes qualitatively only)
//! * inlet: engine-face area times a reflectance (0.5, an assumption) times the line-of-sight
//!   shielding fraction, in the nose sector (the guide: cavity inlets give "a large, broad RCS
//!   lobe"; RAM and a serpentine duct are the cure)
//!
//! Aspect dependence: every specular term has a lobe about its normal direction with a Gaussian
//! shape of half-width `lobe_width_deg`. The true specular lobe of a part of size L is only about
//! lambda / L wide (a fraction of a degree at X band), so the textbook peak is scaled by
//! (lambda / L) / (lobe width * sqrt(pi)) (never above 1): the result is the RCS averaged over
//! the lobe sector, which is what a radar sees over a few degrees of aspect change. Components add as power (no phase coherence).
//! Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., Sec. 8 (Figs. 8.16 and 8.17)
//! gives the same picture: RCS is a strong function of aspect and the large spikes come from
//! flat sides, upright tails, leading edges, inlets and cavities. His sanity numbers: an untreated
//! non-stealth fighter is about 10 dBsm nose-on, B-52 about 20 dBsm, B-1B about 0 dBsm,
//! a stealth design -20 to -10 dBsm. Raymer also notes that an internal weapons bay is the only
//! way to take the weapons out of the RCS, which is why external stores are added here as
//! cylinders.
//!
//! Detection range for a monostatic radar follows from the radar equation (AIAA guide Sec. 8:
//! R_max = [P D D lambda^2 sigma / ((4 pi)^3 P_min)]^(1/4)), so R scales with sigma^(1/4):
//! R = R_ref (sigma / sigma_ref)^(1/4). Raymer: "it takes a very substantial reduction in RCS to
//! obtain a meaningful operational benefit" (16 times less RCS halves the range).
//!
//! IR: intensity I = eps A / pi * integral of the Planck function over the band, for a hot
//! nozzle and an optional plume, as grey Lambertian emitters; detection range scales with
//! I^(1/2) (point source, inverse square, no atmospheric loss).

use crate::stores::{Carriage, Store};
use crate::units::Length;
use serde::{Deserialize, Serialize};

const C: f64 = 299_792_458.0;
const H: f64 = 6.626_070_15e-34;
const KB: f64 = 1.380_649e-23;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Survivability {
    /// Threat radar frequency, GHz (X band is about 10).
    #[serde(default = "d_freq")]
    pub frequency_ghz: f64,
    /// Fuselage as a cylinder.
    pub fuselage_length: Length,
    pub fuselage_diameter: Length,
    /// Number of vertical tails and the flat area of each (one side), m2.
    #[serde(default)]
    pub fin_count: u32,
    #[serde(default)]
    pub fin_area_m2: f64,
    /// Cant of the fins from vertical, deg. A canted fin throws its spike out of the horizontal plane.
    #[serde(default)]
    pub fin_cant_deg: f64,
    /// Length of each aligned wing edge (leading and trailing edges taken equal), and the sweep
    /// of those edges; spikes appear at azimuth +-sweep and 180 +- sweep.
    #[serde(default)]
    pub edge_length: Length,
    #[serde(default)]
    pub edge_sweep_deg: f64,
    /// Engine-face (inlet opening) area seen through the inlet, m2, and the fraction of it that
    /// stays in line of sight (1 = straight duct, about 0.05 = serpentine duct with a blocker).
    #[serde(default)]
    pub inlet_area_m2: f64,
    #[serde(default = "one")]
    pub inlet_exposure: f64,
    /// Right-angle dihedral corners (for example fin to stabilator) and their plate side.
    #[serde(default)]
    pub dihedral_count: u32,
    #[serde(default)]
    pub dihedral_side: Length,
    /// A spherical radome or sensor ball, diameter.
    #[serde(default)]
    pub sphere_diameter: Length,
    /// Add the external stores of `[[stores]]` as cylinders (internal stores add nothing).
    #[serde(default = "yes")]
    pub include_external_stores: bool,
    /// Shaping credit, dB, on the specular terms (plates, cylinders, dihedrals): facets aligned
    /// away from the threat. 0 for a conventional airframe.
    #[serde(default)]
    pub shaping_reduction_db: f64,
    /// Radar-absorbing material credit, dB, on every term.
    #[serde(default)]
    pub ram_reduction_db: f64,
    /// Half-width of the specular lobes, deg.
    #[serde(default = "d_lobe")]
    pub lobe_width_deg: f64,
    /// Detection range of the threat radar against `reference_rcs_m2`.
    #[serde(default = "one")]
    pub reference_rcs_m2: f64,
    #[serde(default = "d_rref")]
    pub reference_range_km: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir: Option<Ir>,
}

fn d_freq() -> f64 {
    10.0
}
fn one() -> f64 {
    1.0
}
fn yes() -> bool {
    true
}
fn d_lobe() -> f64 {
    5.0
}
fn d_rref() -> f64 {
    100.0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IrBand {
    /// 3 to 5 micrometres.
    #[default]
    Mwir,
    /// 8 to 12 micrometres.
    Lwir,
}

impl IrBand {
    pub fn microns(self) -> (f64, f64) {
        match self {
            IrBand::Mwir => (3.0, 5.0),
            IrBand::Lwir => (8.0, 12.0),
        }
    }
}

/// `[survivability.ir]`: hot parts seen from behind.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Ir {
    #[serde(default)]
    pub band: IrBand,
    /// Hot nozzle or tailpipe: temperature (K) and projected area (m2).
    pub nozzle_temp_k: f64,
    pub nozzle_area_m2: f64,
    #[serde(default = "d_eps")]
    pub nozzle_emissivity: f64,
    /// Exhaust plume: temperature, projected area and band emissivity (0 area = ignored).
    #[serde(default)]
    pub plume_temp_k: f64,
    #[serde(default)]
    pub plume_area_m2: f64,
    #[serde(default = "d_plume_eps")]
    pub plume_emissivity: f64,
    /// Detection range of the threat seeker against `reference_intensity_w_sr` in the band.
    #[serde(default = "d_iref")]
    pub reference_intensity_w_sr: f64,
    #[serde(default = "d_irr")]
    pub reference_range_km: f64,
}
fn d_eps() -> f64 {
    0.9
}
fn d_plume_eps() -> f64 {
    0.1
}
fn d_iref() -> f64 {
    1000.0
}
fn d_irr() -> f64 {
    20.0
}

impl Survivability {
    pub fn validate(&self) -> Result<(), String> {
        let pos = |v: f64| v > 0.0 && v.is_finite();
        let non = |v: f64| v >= 0.0 && v.is_finite();
        if !(self.frequency_ghz >= 0.1 && self.frequency_ghz <= 200.0) {
            return Err("survivability.frequency_ghz must be 0.1 to 200".into());
        }
        if !pos(self.fuselage_length.0) || !pos(self.fuselage_diameter.0) {
            return Err(
                "survivability.fuselage_length and fuselage_diameter must be positive".into(),
            );
        }
        if self.fuselage_diameter.0 > self.fuselage_length.0 {
            return Err("survivability.fuselage_diameter exceeds the length".into());
        }
        for (k, v) in [
            ("fin_area_m2", self.fin_area_m2),
            ("edge_length", self.edge_length.0),
            ("inlet_area_m2", self.inlet_area_m2),
            ("dihedral_side", self.dihedral_side.0),
            ("sphere_diameter", self.sphere_diameter.0),
            ("shaping_reduction_db", self.shaping_reduction_db),
            ("ram_reduction_db", self.ram_reduction_db),
        ] {
            if !non(v) {
                return Err(format!("survivability.{k} must not be negative"));
            }
        }
        if self.shaping_reduction_db > 60.0 || self.ram_reduction_db > 60.0 {
            return Err(
                "survivability shaping and RAM credits above 60 dB are not credible".into(),
            );
        }
        if !(self.inlet_exposure >= 0.0 && self.inlet_exposure <= 1.0) {
            return Err("survivability.inlet_exposure must be in [0, 1]".into());
        }
        if !(self.lobe_width_deg >= 0.5 && self.lobe_width_deg <= 45.0) {
            return Err("survivability.lobe_width_deg must be 0.5 to 45".into());
        }
        if !(self.edge_sweep_deg >= 0.0 && self.edge_sweep_deg <= 90.0) {
            return Err("survivability.edge_sweep_deg must be 0 to 90".into());
        }
        if !(self.fin_cant_deg >= 0.0 && self.fin_cant_deg <= 90.0) {
            return Err("survivability.fin_cant_deg must be 0 to 90".into());
        }
        if !pos(self.reference_rcs_m2) || !pos(self.reference_range_km) {
            return Err(
                "survivability.reference_rcs_m2 and reference_range_km must be positive".into(),
            );
        }
        if self.fin_count > 8 || self.dihedral_count > 16 {
            return Err(
                "survivability fin_count (max 8) or dihedral_count (max 16) is too large".into(),
            );
        }
        if let Some(ir) = &self.ir {
            if !(ir.nozzle_temp_k >= 250.0 && ir.nozzle_temp_k <= 3000.0) {
                return Err("survivability.ir.nozzle_temp_k must be 250 to 3000".into());
            }
            if !non(ir.nozzle_area_m2) || !non(ir.plume_area_m2) {
                return Err("survivability.ir areas must not be negative".into());
            }
            if ir.plume_area_m2 > 0.0 && !(ir.plume_temp_k >= 250.0 && ir.plume_temp_k <= 3000.0) {
                return Err("survivability.ir.plume_temp_k must be 250 to 3000".into());
            }
            for e in [ir.nozzle_emissivity, ir.plume_emissivity] {
                if !(e > 0.0 && e <= 1.0) {
                    return Err("survivability.ir emissivities must be in (0, 1]".into());
                }
            }
            if !pos(ir.reference_intensity_w_sr) || !pos(ir.reference_range_km) {
                return Err(
                    "survivability.ir reference intensity and range must be positive".into(),
                );
            }
        }
        Ok(())
    }
}

/// One RCS contributor: its largest value over azimuth.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Contributor {
    pub name: String,
    pub peak_m2: f64,
    pub peak_dbsm: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RcsSummary {
    pub label: String,
    pub rcs_m2: f64,
    pub dbsm: f64,
    pub detection_range_km: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct IrEstimate {
    pub band: String,
    pub nozzle_w_sr: f64,
    pub plume_w_sr: f64,
    pub total_w_sr: f64,
    pub detection_range_km: f64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Estimate {
    pub wavelength_m: f64,
    /// RCS (m2) at azimuth 0, 1, ... 359 degrees (0 = nose-on).
    pub azimuth_rcs_m2: Vec<f64>,
    pub contributors: Vec<Contributor>,
    /// Nose sector (+-30 deg), beam (60 to 120 and 240 to 300), tail (+-30 of 180), all-aspect
    /// mean (linear) and the peak spike.
    pub summaries: Vec<RcsSummary>,
    pub peak_azimuth_deg: f64,
    pub ir: Option<IrEstimate>,
}

pub fn dbsm(m2: f64) -> f64 {
    10.0 * m2.max(1e-12).log10()
}

/// Detection range scaling R = R_ref (sigma / sigma_ref)^(1/4).
pub fn detection_range(sigma: f64, sigma_ref: f64, r_ref: f64) -> f64 {
    r_ref * (sigma / sigma_ref).powf(0.25)
}

/// Ratio of the true lobe width (lambda / L) to the assumed sector half-width `w_deg`, at most 1.
fn spread(lam: f64, size: f64, w_deg: f64) -> f64 {
    ((lam / size) / (w_deg.to_radians() * std::f64::consts::PI.sqrt())).min(1.0)
}

fn wrap(d: f64) -> f64 {
    let mut x = d % 360.0;
    if x > 180.0 {
        x -= 360.0;
    }
    if x < -180.0 {
        x += 360.0;
    }
    x
}

fn lobe(az: f64, centre: f64, w: f64) -> f64 {
    let d = wrap(az - centre) / w;
    (-d * d).exp()
}

/// Planck radiance (W / m2 / sr / m) at wavelength `lam` (m) and temperature `t` (K).
fn planck(lam: f64, t: f64) -> f64 {
    let x = H * C / (lam * KB * t);
    if x > 700.0 {
        return 0.0;
    }
    2.0 * H * C * C / (lam.powi(5) * (x.exp() - 1.0))
}

/// Band radiance (W / m2 / sr) of a black body between two wavelengths in micrometres (Simpson).
pub fn band_radiance(t: f64, lo_um: f64, hi_um: f64) -> f64 {
    let n = 2000; // even
    let (a, b) = (lo_um * 1e-6, hi_um * 1e-6);
    let h = (b - a) / n as f64;
    let mut s = planck(a, t) + planck(b, t);
    for i in 1..n {
        s += planck(a + h * i as f64, t) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    s * h / 3.0
}

/// Run the first-look estimate. `stores` supplies the external stores when
/// `include_external_stores` is on.
pub fn estimate(s: &Survivability, stores: &[Store]) -> Estimate {
    let lam = C / (s.frequency_ghz * 1e9);
    let pi = std::f64::consts::PI;
    let w = s.lobe_width_deg;
    let shape = 10f64.powf(-s.shaping_reduction_db / 10.0);
    let ram = 10f64.powf(-s.ram_reduction_db / 10.0);

    // Each term: (name, closure over azimuth in degrees giving m2).
    type Term = (String, Box<dyn Fn(f64) -> f64>);
    let mut terms: Vec<Term> = Vec::new();
    let cyl = |l: f64, d: f64, n: f64| -> Box<dyn Fn(f64) -> f64> {
        let a = d / 2.0;
        let peak = n * 2.0 * pi * a * l * l / lam * spread(lam, l, w) * shape * ram;
        let floor = n * 0.02 * pi * a * a * ram;
        Box::new(move |az| peak * (lobe(az, 90.0, w) + lobe(az, 270.0, w)).min(1.0) + floor)
    };
    terms.push((
        "fuselage (cylinder, broadside)".into(),
        cyl(s.fuselage_length.0, s.fuselage_diameter.0, 1.0),
    ));
    if s.fin_count > 0 && s.fin_area_m2 > 0.0 {
        let peak = s.fin_count as f64 * 4.0 * pi * s.fin_area_m2.powi(2) / (lam * lam)
            * spread(lam, s.fin_area_m2.sqrt(), w)
            * shape
            * ram
            * (-(s.fin_cant_deg / w).powi(2)).exp();
        terms.push((
            "vertical tails (flat plates)".into(),
            Box::new(move |az| peak * (lobe(az, 90.0, w) + lobe(az, 270.0, w)).min(1.0)),
        ));
    }
    if s.edge_length.0 > 0.0 {
        let peak =
            lam * s.edge_length.0.powi(2) / (4.0 * pi) * spread(lam, s.edge_length.0, w) * ram;
        let sw = s.edge_sweep_deg;
        terms.push((
            "aligned wing edges".into(),
            Box::new(move |az| {
                peak * [sw, -sw, 180.0 - sw, 180.0 + sw]
                    .iter()
                    .map(|c| lobe(az, *c, w))
                    .sum::<f64>()
            }),
        ));
    }
    if s.inlet_area_m2 > 0.0 && s.inlet_exposure > 0.0 {
        let a = 0.5 * s.inlet_area_m2 * s.inlet_exposure * ram;
        terms.push((
            "inlet / engine face".into(),
            Box::new(move |az| {
                let d = wrap(az).abs();
                if d < 60.0 {
                    a * d.to_radians().cos().powi(2)
                } else {
                    0.0
                }
            }),
        ));
    }
    if s.dihedral_count > 0 && s.dihedral_side.0 > 0.0 {
        let peak = s.dihedral_count as f64 * 8.0 * pi * s.dihedral_side.0.powi(4) / (lam * lam)
            * spread(lam, s.dihedral_side.0, 3.0 * w)
            * shape
            * ram;
        let wd = 3.0 * w;
        terms.push((
            "dihedral corners".into(),
            Box::new(move |az| peak * (lobe(az, 90.0, wd) + lobe(az, 270.0, wd)).min(1.0)),
        ));
    }
    if s.sphere_diameter.0 > 0.0 {
        let v = pi * (s.sphere_diameter.0 / 2.0).powi(2) * ram;
        terms.push(("radome / sensor sphere".into(), Box::new(move |_| v)));
    }
    if s.include_external_stores {
        for st in stores.iter().filter(|x| x.carriage == Carriage::External) {
            terms.push((
                format!("external store {} x{}", st.name, st.count),
                cyl(st.length.0, st.diameter.0, st.count as f64),
            ));
        }
    }

    let eval = |az: f64| -> f64 { terms.iter().map(|t| (t.1)(az)).sum() };
    let rcs: Vec<f64> = (0..360).map(|i| eval(i as f64)).collect();
    let contributors = terms
        .iter()
        .map(|(n, f)| {
            let p = (0..360).map(|i| f(i as f64)).fold(0.0, f64::max);
            Contributor {
                name: n.clone(),
                peak_m2: p,
                peak_dbsm: dbsm(p),
            }
        })
        .collect();
    let mean = |pred: &dyn Fn(i32) -> bool| {
        let v: Vec<f64> = (0..360)
            .filter(|i| pred(*i))
            .map(|i| rcs[i as usize])
            .collect();
        v.iter().sum::<f64>() / v.len() as f64
    };
    let wrapi = |i: i32| wrap(i as f64).abs();
    let sectors = [
        ("nose sector (+-30 deg)", mean(&|i| wrapi(i) <= 30.0)),
        (
            "beam (60 to 120 deg, both sides)",
            mean(&|i| (60..=120).contains(&i) || (240..=300).contains(&i)),
        ),
        ("tail sector (+-30 deg)", mean(&|i| wrapi(i - 180) <= 30.0)),
        ("all-aspect mean (azimuth)", mean(&|_| true)),
    ];
    let (pk_i, pk) = rcs
        .iter()
        .enumerate()
        .fold((0, 0.0), |a, (i, v)| if *v > a.1 { (i, *v) } else { a });
    let mut summaries: Vec<RcsSummary> = sectors
        .iter()
        .map(|(l, v)| RcsSummary {
            label: l.to_string(),
            rcs_m2: *v,
            dbsm: dbsm(*v),
            detection_range_km: detection_range(*v, s.reference_rcs_m2, s.reference_range_km),
        })
        .collect();
    summaries.push(RcsSummary {
        label: "peak spike".into(),
        rcs_m2: pk,
        dbsm: dbsm(pk),
        detection_range_km: detection_range(pk, s.reference_rcs_m2, s.reference_range_km),
    });

    let ir = s.ir.as_ref().map(|ir| {
        let (lo, hi) = ir.band.microns();
        let nozzle =
            ir.nozzle_emissivity * ir.nozzle_area_m2 * band_radiance(ir.nozzle_temp_k, lo, hi);
        let plume = if ir.plume_area_m2 > 0.0 {
            ir.plume_emissivity * ir.plume_area_m2 * band_radiance(ir.plume_temp_k, lo, hi)
        } else {
            0.0
        };
        let total = nozzle + plume;
        IrEstimate {
            band: format!("{:?} ({lo} to {hi} um)", ir.band),
            nozzle_w_sr: nozzle,
            plume_w_sr: plume,
            total_w_sr: total,
            detection_range_km: ir.reference_range_km
                * (total / ir.reference_intensity_w_sr).sqrt(),
        }
    });
    Estimate {
        wavelength_m: lam,
        azimuth_rcs_m2: rcs,
        contributors,
        summaries,
        peak_azimuth_deg: pk_i as f64,
        ir,
    }
}

/// Plain-text table for the CLI.
pub fn format_table(e: &Estimate, s: &Survivability) -> String {
    use std::fmt::Write;
    let mut o = format!(
        "Survivability first look (radar {} GHz, lambda {:.3} m; rough shape-sum estimate, not fed to sizing)\n",
        s.frequency_ghz, e.wavelength_m
    );
    for c in &e.contributors {
        let _ = writeln!(
            o,
            "  peak {:<40} {:>9.3} m2 {:>7.1} dBsm",
            c.name, c.peak_m2, c.peak_dbsm
        );
    }
    let _ = writeln!(
        o,
        "  detection range vs {} m2 at {} km: R = R_ref (sigma/sigma_ref)^(1/4)",
        s.reference_rcs_m2, s.reference_range_km
    );
    for r in &e.summaries {
        let _ = writeln!(
            o,
            "  {:<36} {:>9.3} m2 {:>7.1} dBsm  {:>6.1} km",
            r.label, r.rcs_m2, r.dbsm, r.detection_range_km
        );
    }
    let _ = writeln!(
        o,
        "  peak spike at azimuth {:.0} deg (0 = nose)",
        e.peak_azimuth_deg
    );
    if let Some(i) = &e.ir {
        let _ = writeln!(
            o,
            "  IR {}: nozzle {:.1} W/sr, plume {:.1} W/sr, total {:.1} W/sr, detection range {:.1} km (R ~ I^(1/2))",
            i.band, i.nozzle_w_sr, i.plume_w_sr, i.total_w_sr, i.detection_range_km
        );
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Qty;

    fn base() -> Survivability {
        Survivability {
            frequency_ghz: 10.0,
            fuselage_length: Qty(15.0),
            fuselage_diameter: Qty(1.5),
            fin_count: 2,
            fin_area_m2: 2.0,
            fin_cant_deg: 0.0,
            edge_length: Qty(5.0),
            edge_sweep_deg: 40.0,
            inlet_area_m2: 0.4,
            inlet_exposure: 1.0,
            dihedral_count: 0,
            dihedral_side: Qty(0.0),
            sphere_diameter: Qty(0.0),
            include_external_stores: true,
            shaping_reduction_db: 0.0,
            ram_reduction_db: 0.0,
            lobe_width_deg: 5.0,
            reference_rcs_m2: 1.0,
            reference_range_km: 100.0,
            ir: None,
        }
    }

    #[test]
    fn range_scales_with_fourth_root() {
        assert!((detection_range(16.0, 1.0, 100.0) - 200.0).abs() < 1e-9);
        assert!((detection_range(0.0625, 1.0, 100.0) - 50.0).abs() < 1e-9);
    }

    #[test]
    fn sphere_is_pi_a_squared_at_all_aspects() {
        let mut s = base();
        s.fin_count = 0;
        s.edge_length = Qty(0.0);
        s.inlet_area_m2 = 0.0;
        s.sphere_diameter = Qty(2.0);
        let e = estimate(&s, &[]);
        let sphere = e
            .contributors
            .iter()
            .find(|c| c.name.contains("sphere"))
            .unwrap();
        assert!((sphere.peak_m2 - std::f64::consts::PI).abs() < 1e-9);
    }

    #[test]
    fn fin_peak_matches_flat_plate_formula_and_cant_kills_it() {
        let mut s = base();
        let lam = C / 10e9;
        let e = estimate(&s, &[]);
        let fin = e
            .contributors
            .iter()
            .find(|c| c.name.contains("tails"))
            .unwrap();
        let want =
            2.0 * 4.0 * std::f64::consts::PI * 4.0 / (lam * lam) * spread(lam, 2.0_f64.sqrt(), 5.0);
        assert!((fin.peak_m2 / want - 1.0).abs() < 1e-9);
        s.fin_cant_deg = 20.0; // four lobe half-widths away
        let c = estimate(&s, &[]);
        let fin2 = c
            .contributors
            .iter()
            .find(|c| c.name.contains("tails"))
            .unwrap();
        assert!(fin2.peak_dbsm < fin.peak_dbsm - 40.0);
    }

    #[test]
    fn beam_spike_exceeds_nose_and_credits_lower_everything() {
        let s = base();
        let e = estimate(&s, &[]);
        assert_eq!(e.peak_azimuth_deg, 90.0);
        let get = |k: &str| {
            e.summaries
                .iter()
                .find(|r| r.label.starts_with(k))
                .unwrap()
                .rcs_m2
        };
        assert!(get("beam") > get("nose"));
        let mut t = s.clone();
        t.shaping_reduction_db = 20.0;
        t.ram_reduction_db = 10.0;
        let f = estimate(&t, &[]);
        assert!(f.summaries.iter().all(|r| {
            let b = e.summaries.iter().find(|x| x.label == r.label).unwrap();
            r.rcs_m2 < b.rcs_m2
        }));
        let sh = f
            .summaries
            .iter()
            .find(|r| r.label == "peak spike")
            .unwrap();
        let sb = e
            .summaries
            .iter()
            .find(|r| r.label == "peak spike")
            .unwrap();
        assert!(sh.detection_range_km < sb.detection_range_km);
    }

    #[test]
    fn external_stores_add_rcs_internal_do_not() {
        let mut s = base();
        s.fin_count = 0;
        let mk = |c| Store {
            name: "Mk-82".into(),
            count: 4,
            mass: Qty(227.0),
            length: Qty(2.21),
            diameter: Qty(0.273),
            carriage: c,
        };
        let none = estimate(&s, &[mk(Carriage::Internal)]);
        let ext = estimate(&s, &[mk(Carriage::External)]);
        assert_eq!(none.contributors.len() + 1, ext.contributors.len());
        let pk = |e: &Estimate| e.summaries.last().unwrap().rcs_m2;
        assert!(pk(&ext) > pk(&none));
    }

    #[test]
    fn planck_band_matches_stefan_boltzmann() {
        let t = 1000.0;
        let all = band_radiance(t, 1.0, 400.0);
        let want = 5.670_374e-8 * t.powi(4) / std::f64::consts::PI;
        assert!((all / want - 1.0).abs() < 0.02, "{all} vs {want}");
        // 1000 K: a fraction of about 0.06 in 3 to 5 um is in the MWIR band
        let f = band_radiance(t, 3.0, 5.0) / want;
        assert!(f > 0.2 && f < 0.4, "{f}");
    }

    #[test]
    fn ir_range_scales_with_root_intensity() {
        let mut s = base();
        s.ir = Some(Ir {
            band: IrBand::Mwir,
            nozzle_temp_k: 900.0,
            nozzle_area_m2: 0.3,
            nozzle_emissivity: 0.9,
            plume_temp_k: 0.0,
            plume_area_m2: 0.0,
            plume_emissivity: 0.1,
            reference_intensity_w_sr: 100.0,
            reference_range_km: 10.0,
        });
        let a = estimate(&s, &[]).ir.unwrap();
        s.ir.as_mut().unwrap().nozzle_area_m2 = 1.2;
        let b = estimate(&s, &[]).ir.unwrap();
        assert!((b.total_w_sr / a.total_w_sr - 4.0).abs() < 1e-9);
        assert!((b.detection_range_km / a.detection_range_km - 2.0).abs() < 1e-9);
    }

    #[test]
    fn validation_catches_bad_values() {
        assert!(base().validate().is_ok());
        let mut s = base();
        s.frequency_ghz = 0.0;
        assert!(s.validate().is_err());
        let mut s = base();
        s.inlet_exposure = 2.0;
        assert!(s.validate().is_err());
        let mut s = base();
        s.shaping_reduction_db = -3.0;
        assert!(s.validate().is_err());
        let mut s = base();
        s.fuselage_length = Qty(0.0);
        assert!(s.validate().is_err());
    }
}
