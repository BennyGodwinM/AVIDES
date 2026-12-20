//! International Standard Atmosphere, 0 to 32 km.

pub const G0: f64 = 9.80665;
pub const R_AIR: f64 = 287.05287;
pub const GAMMA: f64 = 1.4;
const T0: f64 = 288.15;
const P0: f64 = 101_325.0;
const RHO0: f64 = 1.225;
const LAPSE: f64 = 0.0065;

#[derive(Clone, Copy, Debug)]
pub struct Atmosphere {
    pub temperature: f64,
    pub pressure: f64,
    pub density: f64,
    pub sound_speed: f64,
    /// T / T_sl
    pub theta: f64,
    /// p / p_sl
    pub delta: f64,
    /// rho / rho_sl
    pub sigma: f64,
}

/// ISA at geopotential altitude `h` (m). The troposphere formula holds below sea level (below-sea-level
/// airfields, hot-and-high studies down to -5 km); altitudes outside -5..32 km are clamped.
pub fn isa(h: f64) -> Atmosphere {
    let h = h.clamp(-5_000.0, 32_000.0);
    let t11 = T0 - LAPSE * 11_000.0;
    let p11 = P0 * (t11 / T0).powf(G0 / (LAPSE * R_AIR));
    let (t, p) = if h <= 11_000.0 {
        let t = T0 - LAPSE * h;
        (t, P0 * (t / T0).powf(G0 / (LAPSE * R_AIR)))
    } else if h <= 20_000.0 {
        (t11, p11 * (-G0 * (h - 11_000.0) / (R_AIR * t11)).exp())
    } else {
        let p20 = p11 * (-G0 * 9_000.0 / (R_AIR * t11)).exp();
        let t = t11 + 0.001 * (h - 20_000.0);
        (t, p20 * (t / t11).powf(-G0 / (0.001 * R_AIR)))
    };
    let rho = p / (R_AIR * t);
    Atmosphere {
        temperature: t,
        pressure: p,
        density: rho,
        sound_speed: (GAMMA * R_AIR * t).sqrt(),
        theta: t / T0,
        delta: p / P0,
        sigma: rho / RHO0,
    }
}

/// Atmosphere at pressure altitude `h` (m) on a day `delta_isa` kelvin warmer than ISA.
///
/// Pressure is the ISA pressure at `h` (that is what a pressure altitude means); temperature is
/// `T_ISA(h) + delta_isa`; density follows from the ideal gas law, `rho = p / (R T)`. `theta`
/// and `sigma` are referred to sea-level ISA, as in Mattingly (theta = T/T_sl, sigma = rho/rho_sl).
/// For `delta_isa == 0` this is exactly [`isa`].
pub fn isa_offset(h: f64, delta_isa: f64) -> Atmosphere {
    let a = isa(h);
    if delta_isa == 0.0 {
        return a;
    }
    let t = a.temperature + delta_isa;
    let rho = a.pressure / (R_AIR * t);
    Atmosphere {
        temperature: t,
        pressure: a.pressure,
        density: rho,
        sound_speed: (GAMMA * R_AIR * t).sqrt(),
        theta: t / T0,
        delta: a.delta,
        sigma: rho / RHO0,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn below_sea_level_is_denser_and_warmer() {
        let (a, s) = (super::isa(-1000.0), super::isa(0.0));
        assert!(a.density > s.density && a.temperature > s.temperature);
    }

    use super::*;
    #[test]
    fn sea_level_and_tropopause() {
        let a = isa(0.0);
        assert!((a.density - 1.225).abs() < 1e-3);
        assert!((a.sound_speed - 340.29).abs() < 0.05);
        let b = isa(11_000.0);
        assert!((b.pressure - 22_632.0).abs() < 10.0);
        assert!((b.density - 0.3639).abs() < 2e-3);
        let c = isa(20_000.0);
        assert!((c.pressure - 5_474.9).abs() < 10.0);
    }

    /// Mattingly, Heiser and Pratt Sec. 2.4: 2000 ft PA, 100 F. The book lists
    /// delta = 0.9298, theta = 1.0796, sigma = 0.8613, rho = 0.002047 slug/ft3.
    #[test]
    fn hot_day_matches_book_aaf_example() {
        let h = 2000.0 * 0.3048;
        let t_hot = (100.0 - 32.0) / 1.8 + 273.15;
        let d_isa = t_hot - isa(h).temperature;
        assert!((d_isa - 26.7).abs() < 0.1);
        let a = isa_offset(h, d_isa);
        assert!((a.delta - 0.9298).abs() < 5e-4, "delta {}", a.delta);
        assert!((a.theta - 1.0796).abs() < 6e-4, "theta {}", a.theta);
        assert!((a.sigma - 0.8613).abs() < 5e-4, "sigma {}", a.sigma);
        let rho_slug = a.density / 515.378818;
        assert!((rho_slug - 0.002047).abs() < 2e-6, "rho {rho_slug}");
        assert_eq!(isa_offset(h, 0.0).density, isa(h).density);
    }
}
