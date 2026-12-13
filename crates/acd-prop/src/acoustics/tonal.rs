//! Tonal (harmonic) propeller noise: steady loading and thickness, far field.
//!
//! The blade is a set of compact radial strips. Strip loads come from the BEMT solution; strip
//! volume from chord and thickness. For each blade-passing harmonic `k = m B` the pressure is the
//! Fourier integral over the emission angle of the free-field Green's function in a uniform axial
//! flow (Lowson's moving-source forms):
//!
//! * loading  `p_k = (i k Omega / 4 pi) <  F.n / ((c + n.U) sigma)  e^{-i k Omega t} >`
//! * thickness `p_k = -(k Omega)^2 rho0 / (4 pi) < V / sigma  e^{-i k Omega t} >`
//!
//! summed over the `B` blades, where `F` is the force on the fluid, `n` the wave normal, `U` the
//! flow velocity in the aircraft frame, `sigma = sqrt(dz^2 + beta^2 d_perp^2)` the Prandtl-Glauert
//! distance and `t` the reception time. Without flight speed the loading result reduces to Gutin's
//! formula (tested). Limits: compact chord (valid below roughly tip Mach 0.8), no nonlinear
//! (transonic) or quadrupole noise, no ground or atmospheric absorption.
use super::weighting::{a_weight_db, spl, sum_db};
use crate::bemt::{Condition, Performance};
use crate::blade::Propeller;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Observer in the aircraft-fixed frame (flow convected past the aircraft).
/// `s` is the distance from the hub, `theta_deg` the angle from the forward axis
/// (0 = ahead of the propeller, 90 = in the plane of rotation, 180 = behind).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Observer {
    pub s: f64,
    pub theta_deg: f64,
}

impl Observer {
    /// Observer given as emission-time distance and angle in the medium-fixed (flight) frame, as
    /// used for flyover measurement. Converts to the aircraft frame at reception.
    pub fn from_emission(r_e: f64, theta_e_deg: f64, mach_flight: f64) -> Observer {
        let t = theta_e_deg.to_radians();
        let rho = r_e * t.sin();
        let z = r_e * t.cos() - mach_flight * r_e;
        Observer {
            s: (rho * rho + z * z).sqrt(),
            theta_deg: rho.atan2(z).to_degrees(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Harmonic {
    pub m: usize,
    pub freq_hz: f64,
    pub spl_loading: f64,
    pub spl_thickness: f64,
    pub spl: f64,
    pub spl_a: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tonal {
    pub harmonics: Vec<Harmonic>,
    pub oaspl: f64,
    pub oaspl_a: f64,
    pub bpf_hz: f64,
}

#[derive(Clone, Copy)]
struct C {
    re: f64,
    im: f64,
}

/// Tonal noise at one observer. `n_harm` blade-passing harmonics, `n_psi` emission angles.
pub fn tonal(
    prop: &Propeller,
    perf: &Performance,
    cond: &Condition,
    obs: Observer,
    n_harm: usize,
    n_psi: usize,
) -> Tonal {
    let b = prop.blade.n_blades;
    let bf = b as f64;
    let c0 = cond.sound_speed;
    let omega = cond.omega();
    let v = cond.v;
    let m_f = v / c0;
    let beta2 = 1.0 - m_f * m_f;
    let th = obs.theta_deg.to_radians();
    let (xo, zo) = (obs.s * th.sin(), obs.s * th.cos()); // observer in the x-z plane
    let rho0 = cond.rho;

    let mut harmonics = Vec::with_capacity(n_harm);
    let mut levels = Vec::new();
    let mut levels_a = Vec::new();
    for m in 1..=n_harm {
        let k = (m * b) as f64;
        let mut acc_l = C { re: 0.0, im: 0.0 };
        let mut acc_t = C { re: 0.0, im: 0.0 };
        for j in 0..n_psi {
            let psi = 2.0 * PI * j as f64 / n_psi as f64;
            let (sp, cp) = psi.sin_cos();
            for e in &perf.elements {
                // Strip position and loads (per blade).
                let (yx, yy) = (e.r * cp, e.r * sp);
                let dx = xo - yx;
                let dy = -yy;
                let dz = zo;
                let dperp2 = dx * dx + dy * dy;
                let sigma = (dz * dz + beta2 * dperp2).sqrt();
                let dt = (v * dz + c0 * sigma) / (c0 * c0 * beta2);
                // Wave normal in the fluid frame: (d - U dt)/(c dt), with U = -V z.
                let (nx, ny, nz) = (dx / (c0 * dt), dy / (c0 * dt), (dz + v * dt) / (c0 * dt));
                let n_dot_u = -v * nz;
                let phase = -k * (psi + omega * dt);
                let (sn, cs) = phase.sin_cos();
                // Force on fluid for this strip of one blade: -dT z + (dQ/r) theta_hat.
                let dr = e.dr / bf;
                let ft = -e.dt_dr * dr;
                let fq = e.dq_dr / e.r * dr;
                let (tx, ty) = (-sp, cp);
                let f_dot_n = ft * nz + fq * (tx * nx + ty * ny);
                let wl = f_dot_n / ((c0 + n_dot_u) * sigma);
                acc_l.re += wl * cs;
                acc_l.im += wl * sn;
                // Thickness: strip volume = 0.685 (t/c) c^2 dr.
                let vol = 0.685 * e.t_c * e.chord * e.chord * e.dr;
                let wt = vol / sigma;
                acc_t.re += wt * cs;
                acc_t.im += wt * sn;
            }
        }
        let norm = bf / (4.0 * PI * n_psi as f64);
        let ko = k * omega;
        // loading: i k Omega * norm * acc  -> magnitude k Omega norm |acc|
        let amp_l = ko * norm * (acc_l.re.hypot(acc_l.im));
        let amp_t = ko * ko * rho0 * norm * (acc_t.re.hypot(acc_t.im));
        // Coherent sum: loading = i ko acc_l (rotate by +90 deg), thickness = -(ko^2) rho0 acc_t.
        let lre = -ko * norm * acc_l.im;
        let lim = ko * norm * acc_l.re;
        let tre = -ko * ko * rho0 * norm * acc_t.re;
        let tim = -ko * ko * rho0 * norm * acc_t.im;
        let tot = (lre + tre).hypot(lim + tim);
        // Complex amplitude of a real signal's exponential series: rms = sqrt(2) |c_k|.
        let rms = |a: f64| a * std::f64::consts::SQRT_2;
        let f = k * omega / (2.0 * PI);
        let s = spl(rms(tot));
        let sa = s + a_weight_db(f);
        levels.push(s);
        levels_a.push(sa);
        harmonics.push(Harmonic {
            m,
            freq_hz: f,
            spl_loading: spl(rms(amp_l)),
            spl_thickness: spl(rms(amp_t)),
            spl: s,
            spl_a: sa,
        });
    }
    Tonal {
        harmonics,
        oaspl: sum_db(&levels),
        oaspl_a: sum_db(&levels_a),
        bpf_hz: bf * omega / (2.0 * PI),
    }
}

/// Directivity: overall level (dB and dB(A)) on an arc of radius `s` at the given angles.
pub fn directivity(
    prop: &Propeller,
    perf: &Performance,
    cond: &Condition,
    s: f64,
    thetas_deg: &[f64],
    n_harm: usize,
) -> Vec<(f64, f64, f64)> {
    thetas_deg
        .iter()
        .map(|&t| {
            let r = tonal(prop, perf, cond, Observer { s, theta_deg: t }, n_harm, 128);
            (t, r.oaspl, r.oaspl_a)
        })
        .collect()
}

/// Gutin's static formula for the rms pressure (Pa) of harmonic `m` (loading only), for tests and
/// quick checks. `theta` from the axis; effective radius 0.8 R.
#[allow(clippy::too_many_arguments)]
pub fn gutin_rms(
    b: usize,
    m: usize,
    radius: f64,
    thrust: f64,
    power: f64,
    rpm: f64,
    c0: f64,
    s: f64,
    theta_deg: f64,
) -> f64 {
    let omega = rpm * PI / 30.0;
    let me = 0.8 * radius * omega / c0;
    let th = theta_deg.to_radians();
    let k = (m * b) as f64;
    let lead = k * omega / (2.0 * std::f64::consts::SQRT_2 * PI * c0 * s);
    let load = (power / (c0 * me * me) - thrust * th.cos()).abs();
    lead * load * bessel_j(m * b, k * me * th.sin()).abs()
}

/// Bessel function of the first kind J_n(x) by trapezoid integration of the integral form.
pub fn bessel_j(n: usize, x: f64) -> f64 {
    let np = 400;
    let mut s = 0.0;
    for i in 0..np {
        let t = PI * (i as f64 + 0.5) / np as f64;
        s += (n as f64 * t - x * t.sin()).cos();
    }
    s / np as f64
}
