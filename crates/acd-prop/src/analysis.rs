//! One-call analysis of a [`PropFile`]: design, operating points, map, noise, compliance.
use crate::acoustics::broadband::{broadband, total_with_tonal};
use crate::acoustics::certification::{
    check_far36_g, check_icao_annex16_ch10, flyover, Ch10Variant, Compliance, FlyoverInput,
};
use crate::acoustics::tonal::{directivity, tonal, Observer, Tonal};
use crate::bemt::{solve, solve_n, Condition, Performance};
use crate::config::PropFile;
use crate::design::{design, Design};
use crate::envelope;
use crate::maps::{efficiency_map, trim_pitch_for_power, MapPoint};
use crate::polar::Polar;
use crate::Result;
use serde::Serialize;

#[derive(Serialize)]
pub struct PointResult {
    pub name: String,
    pub speed: f64,
    pub altitude_m: f64,
    pub rpm: f64,
    pub pitch_offset_deg: f64,
    pub perf: Performance,
}

#[derive(Serialize)]
pub struct Noise {
    pub point: String,
    pub distance_m: f64,
    pub tonal_90: Tonal,
    /// (theta_deg, tonal OASPL, tonal + broadband OASPL, tonal + broadband dBA).
    pub directivity: Vec<(f64, f64, f64, f64)>,
    pub broadband_bands: Vec<(f64, f64)>,
    pub flyover_la_max: Option<f64>,
    pub flyover_sel: Option<f64>,
    pub compliance: Vec<Compliance>,
}

/// What produced an analysis (P-PROP-05).
#[derive(Clone, Debug, Serialize)]
pub struct RunRecord {
    pub avides_version: &'static str,
    /// SHA-256 of the propeller file as the app reads it (comments and layout do not count).
    pub inputs_sha256: String,
    /// Kind of section polar and the SHA-256 of its data.
    pub polar: String,
    pub polar_sha256: String,
    pub elements: usize,
    pub design_rpm: f64,
}

impl RunRecord {
    pub fn lines(&self) -> Vec<String> {
        vec![
            format!("AVIDES {}", self.avides_version),
            format!("inputs sha256: {}", self.inputs_sha256),
            format!("polar: {}", self.polar),
            format!("polar sha256: {}", self.polar_sha256),
            format!("blade elements: {}", self.elements),
            format!("design rpm: {}", self.design_rpm),
        ]
    }
}

fn sha256(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Serialize)]
pub struct Analysis {
    pub record: RunRecord,
    /// Results outside what the method has been checked against.
    pub warnings: Vec<String>,
    pub design: Design,
    pub points: Vec<PointResult>,
    pub map: Vec<MapPoint>,
    /// Efficiency versus airspeed for the fixed-pitch blade at the design rpm and altitude
    /// (`[speed m/s, eta]`, the form of the project's `propulsion.eta_curve`).
    pub eta_fixed: Vec<[f64; 2]>,
    /// Same for a constant-speed (variable-pitch) propeller absorbing the design power at every speed.
    pub eta_constant_speed: Vec<[f64; 2]>,
    pub noise: Noise,
}

pub fn analyze(file: &PropFile, polar: Polar) -> Result<Analysis> {
    let polar_text = serde_json::to_string(&polar).unwrap_or_default();
    let polar_kind = match &polar {
        Polar::Parametric(_) => "parametric section model".to_string(),
        Polar::Table(_) => "one tabulated polar".to_string(),
        Polar::TableSet(t) => format!("{} tabulated polars", t.len()),
    };
    let spec = file.design_spec(polar)?;
    let d = design(&spec)?;
    let prop = &d.propeller;
    let design_power = d.performance.power;

    let mut pts = vec![crate::config::Point {
        name: "design".into(),
        ..file.design.point.clone()
    }];
    pts.extend(file.points.iter().cloned());
    let mut points = Vec::new();
    for p in &pts {
        let c = p.condition();
        let (pr, off) = if file.constant_speed && p.name != "design" {
            let o = trim_pitch_for_power(prop, &c, design_power).unwrap_or(0.0);
            (prop.with_pitch(o), o)
        } else {
            (prop.clone(), 0.0)
        };
        let perf = solve(&pr, &c)?;
        points.push(PointResult {
            name: p.name.clone(),
            speed: p.speed,
            altitude_m: p.altitude_m,
            rpm: p.rpm,
            pitch_offset_deg: off,
            perf,
        });
    }

    // Efficiency map at the design rpm and altitude.
    let base = file.design.point.condition();
    let js: Vec<f64> = (1..=24).map(|i| 0.05 * i as f64).collect();
    let offs = [-6.0, -3.0, 0.0, 3.0, 6.0];
    let map = efficiency_map(prop, &Condition { v: 0.0, ..base }, &js, &offs);

    // Efficiency versus airspeed for the sizing: fixed pitch and constant speed.
    let v_d = file.design.point.speed.max(10.0);
    let speeds: Vec<f64> = (0..12)
        .map(|i| (v_d * (0.3 + 0.1 * i as f64) * 10.0).round() / 10.0)
        .collect();
    let round3 = |x: f64| (x * 1000.0).round() / 1000.0;
    let eta_fixed: Vec<[f64; 2]> = speeds
        .iter()
        .filter_map(|&v| {
            let r = solve(prop, &Condition { v, ..base }).ok()?;
            (r.eta > 0.0 && r.eta < 1.0).then_some([v, round3(r.eta)])
        })
        .collect();
    // Constant speed: pitch trimmed to absorb the design power. Where no pitch can (low speed, the
    // blade stalls before it takes that power) the best pitch that absorbs at most the design power.
    let eta_constant_speed: Vec<[f64; 2]> = speeds
        .iter()
        .filter_map(|&v| {
            let c = Condition { v, ..base };
            let eta = match trim_pitch_for_power(prop, &c, design_power) {
                Some(o) => solve_n(&prop.with_pitch(o), &c, 40).ok()?.eta,
                None => (-15..=20)
                    .filter_map(|i| solve_n(&prop.with_pitch(2.0 * i as f64), &c, 30).ok())
                    .filter(|r| r.power <= design_power)
                    .map(|r| r.eta)
                    .fold(f64::NAN, f64::max),
            };
            (eta > 0.0 && eta < 1.0).then_some([v, round3(eta)])
        })
        .collect();

    // Noise.
    let n = &file.noise;
    let sel = n.point.clone().unwrap_or_else(|| "design".into());
    let pr = points.iter().find(|p| p.name == sel).unwrap_or(&points[0]);
    let cp = pts
        .iter()
        .find(|p| p.name == pr.name)
        .unwrap_or(&pts[0])
        .condition();
    let prop_n = prop.with_pitch(pr.pitch_offset_deg);
    let obs90 = Observer {
        s: n.distance_m,
        theta_deg: 90.0,
    };
    let tonal_90 = tonal(&prop_n, &pr.perf, &cp, obs90, n.harmonics, 128);
    let thetas: Vec<f64> = (1..=17).map(|i| 10.0 * i as f64).collect();
    let dir_t = directivity(&prop_n, &pr.perf, &cp, n.distance_m, &thetas, n.harmonics);
    let directivity_rows = dir_t
        .iter()
        .map(|&(t, o, _)| {
            let obs = Observer {
                s: n.distance_m,
                theta_deg: t,
            };
            let tn = tonal(&prop_n, &pr.perf, &cp, obs, n.harmonics, 96);
            let bb = broadband(&prop_n, &pr.perf, &cp, obs);
            let (tot, tot_a) = total_with_tonal(&tn, &bb);
            (t, o, tot, tot_a)
        })
        .collect();
    let bb90 = broadband(&prop_n, &pr.perf, &cp, obs90);
    let broadband_bands = bb90.bands.iter().map(|b| (b.f_hz, b.spl)).collect();
    let (mut la_max, mut sel_v, mut compliance) = (None, None, vec![]);
    if cp.v > 5.0 {
        let mut fi = FlyoverInput::new(n.flyover_height_m, cp.v);
        fi.n_harm = n.harmonics;
        if let Ok(f) = flyover(&prop_n, &pr.perf, &cp, &fi) {
            la_max = Some(f.la_max);
            sel_v = Some(f.sel);
            if let Some(m) = n.mtow_kg {
                compliance.push(check_far36_g(m, f.la_max));
                compliance.push(check_icao_annex16_ch10(m, f.la_max, Ch10Variant::A));
            }
        }
    }
    let noise = Noise {
        point: pr.name.clone(),
        distance_m: n.distance_m,
        tonal_90,
        directivity: directivity_rows,
        broadband_bands,
        flyover_la_max: la_max,
        flyover_sel: sel_v,
        compliance,
    };
    let radius = d.propeller.blade.radius;
    let at: Vec<(&str, &Performance)> = points.iter().map(|p| (p.name.as_str(), &p.perf)).collect();
    let mut warnings = envelope::warnings(d.propeller.blade.n_blades, radius, &at);
    warnings.push(envelope::NOISE_WARNING.to_string());
    let record = RunRecord {
        avides_version: env!("CARGO_PKG_VERSION"),
        inputs_sha256: sha256(&serde_json::to_string(file).unwrap_or_default()),
        polar: polar_kind,
        polar_sha256: sha256(&polar_text),
        elements: d.performance.elements.len(),
        design_rpm: file.design.point.rpm,
    };
    Ok(Analysis {
        record,
        warnings,
        design: d,
        points,
        map,
        eta_fixed,
        eta_constant_speed,
        noise,
    })
}
