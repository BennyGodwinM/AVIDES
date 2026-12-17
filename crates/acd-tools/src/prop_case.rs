//! The propeller case handed to the CCBlade cross-check: the blade AVIDES designed, the operating
//! points it runs at, what the AVIDES blade-element solver computed there, and the section polar
//! sampled into tables.
//!
//! The propeller is read from the `[tools.propeller]` table of the project (the same keys as an
//! `acd prop` file: `[design]`, `[[points]]`, `[airfoil]`, `constant_speed`), designed with
//! `acd_prop` exactly as `acd prop` does, and solved at every point. Nothing is estimated here:
//! the stations and results are the ones `acd_prop` produced.
//!
//! Polar tables: CCBlade only reads tabulated polars, so the AVIDES section polar (the
//! parametric model, or the tables the project supplies) is evaluated on an angle-of-attack grid
//! at three Reynolds numbers (0.5, 1 and 2 times the Reynolds number of each station in the AVIDES
//! solution) and at the Mach number of that station in the AVIDES solution. Reynolds number and
//! Mach number therefore follow the AVIDES solution, and CCBlade interpolates between them.
//! The tables are in the AVIDES convention (angle of attack = blade angle minus inflow angle,
//! lift positive when it produces thrust); `ccblade_run.py` converts them to CCBlade's.

use crate::error::ToolError;
use crate::settings::ToolSettings;
use crate::AircraftModel;
use serde::{Deserialize, Serialize};

/// Angle-of-attack grid of the polar tables (deg): 5 degree steps in the far field, 1 degree
/// steps over the working range.
pub fn alpha_grid_deg() -> Vec<f64> {
    let mut v: Vec<f64> = (0..28).map(|i| -180.0 + 5.0 * i as f64).collect();
    v.extend((-40..=40).map(|i| i as f64));
    v.extend((0..28).map(|i| 45.0 + 5.0 * i as f64));
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    v
}

/// Reynolds-number factors of the tables around each station's AVIDES Reynolds number.
pub const RE_FACTORS: [f64; 3] = [0.5, 1.0, 2.0];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PropPerf {
    pub thrust_n: f64,
    pub torque_nm: f64,
    pub power_w: f64,
    pub ct: f64,
    pub cp: f64,
    pub eta: f64,
    pub j: f64,
    pub converged: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PropStation {
    pub r_m: f64,
    pub chord_m: f64,
    /// Blade angle from the plane of rotation including the point's pitch offset (deg).
    pub beta_deg: f64,
    /// Mach number and Reynolds number of the AVIDES solution at this element.
    pub mach: f64,
    pub reynolds: f64,
    /// `cl[i][k]` and `cd[i][k]`: Reynolds factor `RE_FACTORS[i]`, angle `alpha_deg[k]`.
    pub cl: Vec<Vec<f64>>,
    pub cd: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PropPoint {
    pub name: String,
    pub speed_ms: f64,
    pub altitude_m: f64,
    pub rpm: f64,
    pub pitch_offset_deg: f64,
    pub rho: f64,
    pub mu: f64,
    pub sound_speed: f64,
    pub avides: PropPerf,
    /// The same point solved with Du-Selig rotational augmentation switched off, which is what
    /// CCBlade (no rotation correction) computes from the same polar.
    pub avides_plain: PropPerf,
    pub stations: Vec<PropStation>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PropCase {
    pub n_blades: usize,
    pub radius_m: f64,
    pub hub_radius_m: f64,
    /// "parametric", "table" or "table set": which AVIDES polar the tables were sampled from.
    pub polar_kind: String,
    pub alpha_deg: Vec<f64>,
    pub re_factors: Vec<f64>,
    pub points: Vec<PropPoint>,
}

fn perf_of(q: &acd_prop::bemt::Performance) -> PropPerf {
    PropPerf {
        thrust_n: q.thrust,
        torque_nm: q.torque,
        power_w: q.power,
        ct: q.ct,
        cp: q.cp,
        eta: q.eta,
        j: q.j,
        converged: q.converged,
    }
}

impl PropCase {
    /// Design and solve the propeller of `[tools.propeller]`. `read` loads polar files named in
    /// `[airfoil]`.
    pub fn from_settings(
        s: &ToolSettings,
        read: impl Fn(&str) -> std::io::Result<String>,
    ) -> Result<PropCase, ToolError> {
        let bad = |m: String| ToolError::Model(m);
        let table = s.propeller.as_ref().ok_or_else(|| {
            bad("the CCBlade cross-check (and the Aviary cross-check of a propeller project) needs a [tools.propeller] table (the keys of an `acd prop` file: [design], [[points]], [airfoil]); see examples/class_light_ccblade.toml".into())
        })?;
        let text = toml::to_string(table).map_err(|e| bad(e.to_string()))?;
        let file = acd_prop::config::PropFile::from_toml(&text)
            .map_err(|e| bad(format!("[tools.propeller]: {e}")))?;
        let polar = file
            .polar(read)
            .map_err(|e| bad(format!("[tools.propeller]: {e}")))?;
        let polar_kind = match &polar {
            acd_prop::polar::Polar::Parametric(_) => "parametric",
            acd_prop::polar::Polar::Table(_) => "table",
            acd_prop::polar::Polar::TableSet(_) => "table set",
        };
        let a = acd_prop::analysis::analyze(&file, polar.clone())
            .map_err(|e| bad(format!("[tools.propeller]: {e}")))?;
        let blade = &a.design.propeller.blade;
        let mut pts = vec![acd_prop::config::Point {
            name: "design".into(),
            ..file.design.point.clone()
        }];
        pts.extend(file.points.iter().cloned());
        let alpha = alpha_grid_deg();
        let mut points = Vec::new();
        for (p, r) in pts.iter().zip(&a.points) {
            let c = p.condition();
            let q = &r.perf;
            let stations = q
                .elements
                .iter()
                .map(|e| {
                    let beta = blade.at(e.r).1 + r.pitch_offset_deg;
                    let (mut cl, mut cd) = (vec![], vec![]);
                    for f in RE_FACTORS {
                        let (mut l, mut d) = (vec![], vec![]);
                        for al in &alpha {
                            let (x, y) = polar.eval(al.to_radians(), e.reynolds * f, e.mach);
                            l.push(x);
                            d.push(y);
                        }
                        cl.push(l);
                        cd.push(d);
                    }
                    PropStation {
                        r_m: e.r,
                        chord_m: e.chord,
                        beta_deg: beta,
                        mach: e.mach,
                        reynolds: e.reynolds,
                        cl,
                        cd,
                    }
                })
                .collect();
            let mut plain = a.design.propeller.clone();
            plain.rotational_augmentation = false;
            plain.pitch_offset_deg = r.pitch_offset_deg;
            let qp = acd_prop::bemt::solve_n(&plain, &c, q.elements.len())
                .map_err(|e| bad(format!("[tools.propeller]: {e}")))?;
            points.push(PropPoint {
                name: p.name.clone(),
                speed_ms: p.speed,
                altitude_m: p.altitude_m,
                rpm: p.rpm,
                pitch_offset_deg: r.pitch_offset_deg,
                rho: c.rho,
                mu: c.mu,
                sound_speed: c.sound_speed,
                avides: perf_of(q),
                avides_plain: perf_of(&qp),
                stations,
            });
        }
        Ok(PropCase {
            n_blades: blade.n_blades,
            radius_m: blade.radius,
            hub_radius_m: blade.hub_radius,
            polar_kind: polar_kind.into(),
            alpha_deg: alpha,
            re_factors: RE_FACTORS.to_vec(),
            points,
        })
    }
}

impl AircraftModel {
    /// Attach the propeller of `[tools.propeller]` (see [`PropCase`]); needed by the CCBlade
    /// cross-check only. Polar files named there are read relative to the current directory.
    pub fn attach_propeller(&mut self, s: &ToolSettings) -> Result<(), ToolError> {
        self.propeller = Some(PropCase::from_settings(s, |p| std::fs::read_to_string(p))?);
        Ok(())
    }
}
