//! Constraint library and the "master equation".
//!
//! Thrust-loading constraints solve, per Mattingly / Nicolai,
//!
//! ```text
//! T_SL/W_TO = (beta/alpha) * [ q/w * ( K1 (n w/q)^2 + K2 (n w/q) + CD0 + CDR ) + Ps/V ]
//! ```
//!
//! with `w = beta * W_TO/S` the current wing loading. Wing-loading constraints (stall,
//! landing) give an upper limit on `W_TO/S`. Propeller aircraft convert the thrust
//! loading to power loading with `P/W = (T/W) V / eta`.

use crate::atmosphere::{isa_offset, Atmosphere, G0};
use crate::propulsion::Propulsion;
use crate::units::{Length, Speed};
use serde::{Deserialize, Serialize};

/// Aerodynamic model: parabolic polar `CD = CD0 + K1 CL^2 + K2 CL`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aero {
    pub cd0: f64,
    pub k1: f64,
    #[serde(default)]
    pub k2: f64,
    pub cl_max_clean: f64,
    pub cl_max_takeoff: f64,
    pub cl_max_landing: f64,
    /// Extra zero-lift drag in the takeoff configuration (flaps, gear).
    #[serde(default)]
    pub delta_cd0_takeoff: f64,
    /// Transonic wave-drag model of the wing-geometry design space (set by the native optimizer only).
    #[serde(skip)]
    pub wave: Option<Wave>,
    /// Wing height above the ground over span, `h/b`, for the ground-effect reduction of induced drag
    /// in the takeoff ground roll. `None` (default) uses the free-air `K1`.
    #[serde(default)]
    pub ground_effect_h_over_b: Option<f64>,
}

impl Aero {
    /// Induced-drag factor `K1` during the ground roll. With `h/b` given, Nicolai and Carichner
    /// (Fundamentals of Aircraft and Airship Design Vol. 1, Sec. 10.2, p. 259-260) reduce the
    /// induced drag by the ground-influence coefficient `sigma = (1 - 1.32 h/b) / (1.05 + 7.4 h/b)`,
    /// `CDi = K1 CL^2 (1 - sigma)`, stated for `0.033 <= h/b <= 0.25`. `h/b` below the range is held
    /// at 0.033; above 0.25 the free-air `K1` is used (the book gives no relation there).
    pub fn k1_ground(&self) -> f64 {
        match self.ground_effect_h_over_b {
            Some(hb) if hb > 0.0 && hb <= 0.25 => {
                let hb = hb.max(0.033);
                let sigma = (1.0 - 1.32 * hb) / (1.05 + 7.4 * hb);
                self.k1 * (1.0 - sigma)
            }
            _ => self.k1,
        }
    }
}

/// Korn-equation wave drag of a swept wing: `Mdd = kappa/cos - t_c/cos^2 - CL/(10 cos^3)`,
/// `CDw = 20 (M - Mcrit)^4` above `Mcrit = Mdd - (0.1/80)^(1/3)` (Torenbeek 2013, Eqs. 10.46-10.48;
/// Malone and Mason 1995). Mirrors `wave_drag` in `python/acd_mdo/physics.py`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub kappa: f64,
    pub tc: f64,
    pub cos_sweep: f64,
}

impl Aero {
    /// Wave-drag coefficient at Mach `m` and lift coefficient `cl` (zero without a wave model).
    pub fn wave_drag(&self, m: f64, cl: f64) -> f64 {
        let Some(w) = self.wave else { return 0.0 };
        let cs = w.cos_sweep;
        let mdd = w.kappa / cs - w.tc / (cs * cs) - cl / (10.0 * cs * cs * cs);
        let m = m.min(crate::aero_buildup::WAVE_MODEL_MAX_MACH);
        let x = m - (mdd - (0.1f64 / 80.0).powf(1.0 / 3.0));
        if x > 0.0 {
            20.0 * x.powi(4)
        } else {
            0.0
        }
    }
}

/// Landing-distance model for [`ConstraintKind::LandingRoll`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandingModel {
    /// Free roll excluded; touchdown speed from a constant average deceleration (original model).
    #[default]
    Simple,
    /// Mattingly, Heiser and Pratt Case 7: free roll plus braking roll with drag, friction,
    /// optional reverse thrust and drag chute.
    Mattingly,
}

impl LandingModel {
    fn is_simple(&self) -> bool {
        *self == LandingModel::Simple
    }
}

/// Flap configuration used by a stall-speed constraint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StallConfig {
    #[default]
    Clean,
    Takeoff,
    Landing,
}

impl StallConfig {
    fn is_clean(&self) -> bool {
        *self == StallConfig::Clean
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConstraintKind {
    /// Steady level flight at constant speed.
    Cruise {
        altitude: Length,
        mach: Option<f64>,
        speed: Option<Speed>,
    },
    /// Sustained turn at load factor `n`.
    Turn {
        altitude: Length,
        mach: Option<f64>,
        speed: Option<Speed>,
        n: f64,
    },
    /// Climb at a given rate of climb (m/s, or "1000 ft/min").
    Climb {
        altitude: Length,
        mach: Option<f64>,
        speed: Option<Speed>,
        rate: Speed,
    },
    /// Specific excess power `Ps` at load factor `n` (dh/dt + d(V^2/2g)/dt).
    SpecificExcessPower {
        altitude: Length,
        mach: Option<f64>,
        speed: Option<Speed>,
        n: f64,
        ps: Speed,
    },
    /// Climb gradient flown at a multiple of the stall speed of a configuration, as the FAR 25
    /// climb requirements are written (FAR 25.111, 25.119, 25.121). `T/W = (beta/alpha)(gamma + CD/CL)`
    /// at `CL = CLmax / k^2`, so the thrust loading does not depend on wing loading. Use
    /// `engines_total` for the one-engine-inoperative cases and `cdr` for landing gear.
    ClimbGradient {
        altitude: Length,
        /// Required gradient (rise over run, e.g. 0.024 for 2.4 percent).
        gradient: f64,
        /// Speed as a multiple of the stall speed of `configuration` (1.2 second segment, 1.3 landing climb).
        speed_factor: f64,
        configuration: StallConfig,
        /// FAR 23.67 one-engine-out climb: the rate of climb is `coefficient * Vso^2` (feet per
        /// minute, Vso in knots, landing-configuration stall speed), so the gradient follows from the
        /// wing loading and `gradient` is ignored. 0.027 for the twin of 6,000 lb or less (23.67(a)(1)).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stall_rate_coefficient: Option<f64>,
    },
    /// FAR 25 / CS 25 balanced field length (accelerate-stop distance equal to the one-engine-out
    /// continued takeoff distance), by Torenbeek's quasi-analytical expression (Advanced Aircraft
    /// Design, Eqs. 9.9 to 9.11): the takeoff run at the thrust at V2 plus the air distance to a
    /// reference height of 21 m flown at the one-engine-out climb gradient. `engines` is the
    /// installed engine count (2 or more); do not also set `engines_total` on this constraint.
    BalancedField {
        altitude: Length,
        distance: Length,
        engines: u32,
        /// V2 as a multiple of the takeoff-configuration stall speed (1.2 for jets and twin turboprops).
        #[serde(default = "default_v2")]
        v2_speed_factor: f64,
        /// Thrust and drag allowance in the run, Torenbeek's `k_T` (about 0.85, statistical).
        #[serde(default = "default_kt")]
        run_factor: f64,
    },
    /// Takeoff ground roll.
    TakeoffRoll {
        altitude: Length,
        distance: Length,
        #[serde(default = "default_mu")]
        mu: f64,
        #[serde(default = "default_klo")]
        liftoff_speed_factor: f64,
        /// Rotation time (s); the rotation distance is `t_R * V_TO`.
        #[serde(default = "default_tr")]
        rotation_time: f64,
        /// Obstacle height (m). `None` (default) is the book's "no obstacle" takeoff, `S_TO = S_G + S_R`.
        /// With a height, the distance is the full Case 6 total including transition and climb over
        /// the obstacle (Eqs. 2.26 to 2.30) and the climb angle follows from the thrust loading.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        obstacle_height: Option<Length>,
    },
    /// Landing ground roll. Limits wing loading.
    LandingRoll {
        altitude: Length,
        distance: Length,
        /// Average deceleration in g.
        #[serde(default = "default_decel")]
        decel_g: f64,
        #[serde(default = "default_vapp")]
        touchdown_speed_factor: f64,
        /// `simple` (default): constant average deceleration. `mattingly`: Case 7, Eqs. 2.31 to 2.37.
        #[serde(default, skip_serializing_if = "LandingModel::is_simple")]
        model: LandingModel,
        /// Mattingly model: free-roll time `t_FR` (s), distance `t_FR V_TD`.
        #[serde(default = "default_tfr", skip_serializing_if = "is_default_tfr")]
        free_roll_time: f64,
        /// Mattingly model: wheel-braking friction coefficient `mu_B`.
        #[serde(default = "default_mu_b", skip_serializing_if = "is_default_mu_b")]
        braking_mu: f64,
        /// Mattingly model: reverse thrust over landing weight, `(-alpha) T_SL / (beta W_TO)`.
        #[serde(default, skip_serializing_if = "is_zero")]
        reverse_thrust: f64,
        /// Mattingly model: drag-chute drag coefficient referred to the wing area (CD_chute S_chute / S).
        #[serde(default, skip_serializing_if = "is_zero")]
        chute_cd: f64,
    },
    /// Stall speed limit. Limits wing loading.
    Stall {
        altitude: Length,
        speed: Speed,
        /// Which CLmax applies: clean (default), takeoff or landing flaps.
        #[serde(default, skip_serializing_if = "StallConfig::is_clean")]
        configuration: StallConfig,
    },
}

fn default_v2() -> f64 {
    1.2
}
fn default_kt() -> f64 {
    0.85
}
fn default_mu() -> f64 {
    0.04
}
fn default_klo() -> f64 {
    1.2
}
fn default_tr() -> f64 {
    3.0
}
fn default_decel() -> f64 {
    0.4
}
fn default_vapp() -> f64 {
    1.15
}
fn default_tfr() -> f64 {
    3.0
}
fn is_default_tfr(v: &f64) -> bool {
    *v == 3.0
}
fn default_mu_b() -> f64 {
    0.4
}
fn is_default_mu_b(v: &f64) -> bool {
    *v == 0.4
}
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Constraint {
    pub name: String,
    #[serde(flatten)]
    pub kind: ConstraintKind,
    /// Weight fraction W/W_TO for this condition.
    #[serde(default = "one")]
    pub beta: f64,
    /// Additional drag coefficient (stores, gear, trim).
    #[serde(default)]
    pub cdr: f64,
    /// Temperature offset from ISA (K) for hot or cold days. The constraint altitude is then a
    /// pressure altitude: p from ISA at that altitude, T = T_ISA + delta_isa, rho = p/(R T).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub delta_isa: f64,
    /// Fraction of the available thrust (or power) this condition may use, for example 0.9 for a
    /// part-throttle setting. Default 1.0 (the propulsion model's full setting). Scales the required loading by 1/factor.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub thrust_factor: f64,
    /// Engine count for one-engine-inoperative conditions: the surviving engines give `(n - 1) / n`
    /// of the thrust. `None` (default) means all engines operate. Needs `n >= 2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engines_total: Option<u32>,
    /// Disabled constraints are kept in the project but ignored by `Project::resolve` and the solver.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Limit {
    /// Needs at least this thrust (or power) loading at the given wing loading.
    Loading(f64),
    /// Wing loading must not exceed this value (N/m2).
    MaxWingLoading(f64),
    /// Condition is unreachable at this wing loading (e.g. CL beyond CLmax).
    Impossible,
}

impl Constraint {
    /// Flight Mach number of a cruise, turn, climb or specific-excess-power condition.
    pub fn flight_mach(&self) -> Option<f64> {
        self.flight_condition().map(|c| c.0)
    }

    /// Mach number and dynamic pressure (Pa) of a cruise, turn, climb or specific-excess-power
    /// condition; `None` for the others (takeoff, landing, stall, ...).
    pub fn flight_condition(&self) -> Option<(f64, f64)> {
        let (altitude, mach, speed) = match &self.kind {
            ConstraintKind::Cruise {
                altitude,
                mach,
                speed,
            }
            | ConstraintKind::Turn {
                altitude,
                mach,
                speed,
                ..
            }
            | ConstraintKind::Climb {
                altitude,
                mach,
                speed,
                ..
            }
            | ConstraintKind::SpecificExcessPower {
                altitude,
                mach,
                speed,
                ..
            } => (altitude, mach, speed),
            _ => return None,
        };
        let a = isa_offset(altitude.0, self.delta_isa);
        let (m, v) = mach_speed(&a, *mach, *speed);
        Some((m, 0.5 * a.density * v * v))
    }
}

fn mach_speed(a: &Atmosphere, mach: Option<f64>, speed: Option<Speed>) -> (f64, f64) {
    match (mach, speed) {
        (Some(m), _) => (m, m * a.sound_speed),
        (None, Some(v)) => (v.0 / a.sound_speed, v.0),
        (None, None) => (0.0, 0.0),
    }
}

/// Thrust-to-current-weight needed by the aerodynamics: `q/w (...) + Ps/V`.
#[allow(clippy::too_many_arguments)]
pub fn thrust_to_weight_inst(
    aero: &Aero,
    q: f64,
    v: f64,
    w: f64,
    n: f64,
    ps: f64,
    cd_extra: f64,
) -> f64 {
    thrust_to_weight_inst_at(aero, q, v, w, n, ps, cd_extra, None)
}

/// [`thrust_to_weight_inst`] with the wave-drag model evaluated at Mach `m` when given.
#[allow(clippy::too_many_arguments)]
pub fn thrust_to_weight_inst_at(
    aero: &Aero,
    q: f64,
    v: f64,
    w: f64,
    n: f64,
    ps: f64,
    cd_extra: f64,
    m: Option<f64>,
) -> f64 {
    let cl = n * w / q;
    let wave = m.map_or(0.0, |m| aero.wave_drag(m, cl));
    q / w * (aero.k1 * cl * cl + aero.k2 * cl + aero.cd0 + cd_extra + wave) + ps / v
}

impl Constraint {
    /// Combined thrust multiplier: `thrust_factor` times `(n - 1) / n` when one of `n` engines is out.
    pub fn thrust_available_factor(&self) -> f64 {
        let oei = match self.engines_total {
            Some(n) if n >= 2 => (n - 1) as f64 / n as f64,
            _ => 1.0,
        };
        self.thrust_factor * oei
    }

    /// True for constraints that cap wing loading (stall, landing roll) rather than set a thrust loading.
    pub fn is_wing_loading_limit(&self) -> bool {
        matches!(
            self.kind,
            ConstraintKind::Stall { .. } | ConstraintKind::LandingRoll { .. }
        )
    }

    /// Atmosphere at pressure altitude `h` (m) on this constraint's day (`delta_isa`).
    pub fn atmosphere(&self, h: f64) -> Atmosphere {
        isa_offset(h, self.delta_isa)
    }

    /// Evaluate at takeoff wing loading `ws` (N/m2).
    pub fn evaluate(&self, aero: &Aero, prop: &Propulsion, ws: f64) -> Limit {
        let w = self.beta * ws;
        let (h, m, v, n, ps, cl_cap) = match &self.kind {
            ConstraintKind::Cruise {
                altitude,
                mach,
                speed,
            } => {
                let (m, v) = mach_speed(&self.atmosphere(altitude.0), *mach, *speed);
                (altitude.0, m, v, 1.0, 0.0, aero.cl_max_clean)
            }
            ConstraintKind::Turn {
                altitude,
                mach,
                speed,
                n,
            } => {
                let (m, v) = mach_speed(&self.atmosphere(altitude.0), *mach, *speed);
                (altitude.0, m, v, *n, 0.0, aero.cl_max_clean)
            }
            ConstraintKind::Climb {
                altitude,
                mach,
                speed,
                rate,
            } => {
                let (m, v) = mach_speed(&self.atmosphere(altitude.0), *mach, *speed);
                (altitude.0, m, v, 1.0, rate.0, aero.cl_max_clean)
            }
            ConstraintKind::SpecificExcessPower {
                altitude,
                mach,
                speed,
                n,
                ps,
            } => {
                let (m, v) = mach_speed(&self.atmosphere(altitude.0), *mach, *speed);
                (altitude.0, m, v, *n, ps.0, aero.cl_max_clean)
            }
            ConstraintKind::ClimbGradient {
                altitude,
                gradient,
                speed_factor,
                configuration,
                stall_rate_coefficient,
            } => {
                let a = self.atmosphere(altitude.0);
                let (cl_max, extra) = match configuration {
                    StallConfig::Clean => (aero.cl_max_clean, 0.0),
                    StallConfig::Takeoff => (aero.cl_max_takeoff, aero.delta_cd0_takeoff),
                    StallConfig::Landing => (aero.cl_max_landing, 0.0),
                };
                let k = *speed_factor;
                let v = k * (2.0 * w / (a.density * cl_max)).sqrt();
                let cl = cl_max / (k * k);
                let cd = aero.cd0 + extra + self.cdr + aero.k1 * cl * cl + aero.k2 * cl;
                let gradient = match stall_rate_coefficient {
                    Some(c) => {
                        let v_so = (2.0 * w / (a.density * aero.cl_max_landing)).sqrt();
                        c * (v_so / KNOT).powi(2) * FPM / v
                    }
                    None => *gradient,
                };
                return finish(
                    prop,
                    self.beta,
                    &a,
                    v / a.sound_speed,
                    v,
                    gradient + cd / cl,
                );
            }
            ConstraintKind::BalancedField {
                altitude,
                distance,
                engines,
                v2_speed_factor,
                run_factor,
            } => {
                if *engines < 2 || distance.0 <= 0.0 {
                    return Limit::Impossible;
                }
                let a = self.atmosphere(altitude.0);
                let t_w = balanced_field_t_w(
                    aero,
                    self.cdr,
                    a.density,
                    w,
                    distance.0,
                    *engines,
                    *v2_speed_factor,
                    *run_factor,
                );
                let v2 = v2_speed_factor * (2.0 * w / (a.density * aero.cl_max_takeoff)).sqrt();
                return finish(prop, self.beta, &a, v2 / a.sound_speed, v2, t_w);
            }
            ConstraintKind::Stall {
                altitude,
                speed,
                configuration,
            } => {
                let rho = self.atmosphere(altitude.0).density;
                let cl_max = match configuration {
                    StallConfig::Clean => aero.cl_max_clean,
                    StallConfig::Takeoff => aero.cl_max_takeoff,
                    StallConfig::Landing => aero.cl_max_landing,
                };
                return Limit::MaxWingLoading(0.5 * rho * speed.0 * speed.0 * cl_max / self.beta);
            }
            ConstraintKind::LandingRoll {
                altitude,
                distance,
                decel_g,
                touchdown_speed_factor,
                model,
                free_roll_time,
                braking_mu,
                reverse_thrust,
                chute_cd,
            } => {
                let rho = self.atmosphere(altitude.0).density;
                if *model == LandingModel::Mattingly {
                    let p = MattinglyLanding {
                        rho,
                        beta: self.beta,
                        cl_max: aero.cl_max_landing,
                        k_td: *touchdown_speed_factor,
                        t_fr: *free_roll_time,
                        mu_b: *braking_mu,
                        reverse: *reverse_thrust,
                        cd_extra: self.cdr + chute_cd,
                    };
                    return match p.max_wing_loading(aero, distance.0) {
                        Some(w) => Limit::MaxWingLoading(w),
                        None => Limit::Impossible,
                    };
                }
                let v_td = (2.0 * decel_g * G0 * distance.0).sqrt();
                let v_s = v_td / touchdown_speed_factor;
                return Limit::MaxWingLoading(
                    0.5 * rho * v_s * v_s * aero.cl_max_landing / self.beta,
                );
            }
            ConstraintKind::TakeoffRoll {
                altitude,
                distance,
                mu,
                liftoff_speed_factor,
                rotation_time,
                obstacle_height,
            } => {
                // Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Case 6, Eqs. (2.23) to (2.26):
                // S_TO = S_G + S_R, S_R = t_R V_TO, and the integrated ground roll
                //   S_G = beta (W/S) / (rho g psi) ln{ 1 / (1 - psi k^2 beta / (CLmax (alpha T/W - beta mu))) }
                // with psi = CD + CDR - mu CL, CD evaluated at CL = CLmax / k^2.
                // alpha is evaluated at 0.7 V_TO (a representative mean, as the book assumes a constant value).
                let a = self.atmosphere(altitude.0);
                let k = *liftoff_speed_factor;
                let v_s = (2.0 * w / (a.density * aero.cl_max_takeoff)).sqrt();
                let v_to = k * v_s;
                let m = 0.7 * v_to / a.sound_speed;
                let cl = aero.cl_max_takeoff / (k * k);
                let psi = aero.cd0
                    + aero.delta_cd0_takeoff
                    + self.cdr
                    + aero.k1_ground() * cl * cl
                    + aero.k2 * cl
                    - mu * cl;
                if let Some(h_obs) = obstacle_height {
                    let t = TakeoffGeometry {
                        rho: a.density,
                        beta: self.beta,
                        ws,
                        cl_max: aero.cl_max_takeoff,
                        k,
                        mu: *mu,
                        psi,
                        t_r: *rotation_time,
                        h_obs: h_obs.0,
                        // thrust at the end of rotation / in the climb, V_TO
                        alpha_g: prop.alpha_atm(&a, m),
                        alpha_c: prop.alpha_atm(&a, v_to / a.sound_speed),
                        cd_climb: aero.cd0
                            + aero.delta_cd0_takeoff
                            + self.cdr
                            + aero.k1 * (TRANSITION_CL_FRACTION * aero.cl_max_takeoff).powi(2)
                            + aero.k2 * TRANSITION_CL_FRACTION * aero.cl_max_takeoff,
                    };
                    return match t.required_tsl_w(distance.0) {
                        Some(t_sl) => loading_from_tsl(prop, t_sl, 0.7 * v_to),
                        None => Limit::Impossible,
                    };
                }
                let s_g = distance.0 - rotation_time * v_to;
                if s_g <= 0.0 {
                    return Limit::Impossible;
                }
                let x = psi * k * k * self.beta / aero.cl_max_takeoff;
                let e = s_g * a.density * G0 * psi / w;
                // A = alpha T/W - beta mu; the psi -> 0 limit is the thrust-only roll (Case 5).
                let big_a = if e.abs() < 1e-9 {
                    self.beta * v_to * v_to / (2.0 * G0 * s_g)
                } else {
                    x / -(-e).exp_m1()
                };
                return finish(prop, self.beta, &a, m, 0.7 * v_to, big_a / self.beta + mu);
            }
        };
        let a = self.atmosphere(h);
        let q = 0.5 * a.density * v * v;
        if n * w / q > cl_cap {
            return Limit::Impossible;
        }
        let t_w = thrust_to_weight_inst_at(aero, q, v, w, n, ps, self.cdr, Some(m));
        finish(prop, self.beta, &a, m, v, t_w)
    }
}

/// Reference height of Torenbeek's balanced-field air distance (twice the 35 ft obstacle).
/// 1 knot in m/s and 1 ft/min in m/s.
const KNOT: f64 = 0.514_444;
const FPM: f64 = 0.005_08;

pub const BFL_REFERENCE_HEIGHT: f64 = 21.0;

/// Thrust-to-weight at V2 (all engines) that gives a balanced field length `l`: Torenbeek Eq. 9.11,
/// `L = A / t + h / (n t - c)` with `A = (W/S) / (rho g CL2 kT)`, `n = 1 - 1/N` and `c = CD2/CL2`.
/// Multiplying out gives `L n t^2 - (L c + A n + h) t + A c = 0`; the larger root is the physical one
/// (the quadratic is negative at `t = c / n`, so that point lies between the roots).
#[allow(clippy::too_many_arguments)]
pub fn balanced_field_t_w(
    aero: &Aero,
    cdr: f64,
    rho: f64,
    w_s: f64,
    l: f64,
    engines: u32,
    v2_factor: f64,
    kt: f64,
) -> f64 {
    let cl2 = aero.cl_max_takeoff / (v2_factor * v2_factor);
    let cd2 = aero.cd0 + aero.delta_cd0_takeoff + cdr + aero.k1 * cl2 * cl2 + aero.k2 * cl2;
    let c = cd2 / cl2;
    let n = 1.0 - 1.0 / engines as f64;
    let a_run = w_s / (rho * G0 * cl2 * kt);
    let h = BFL_REFERENCE_HEIGHT;
    let b = l * c + a_run * n + h;
    (b + (b * b - 4.0 * l * n * a_run * c).sqrt()) / (2.0 * l * n)
}

/// CL / CLmax during rotation and transition (Mattingly, Sec. 2.2.6: "traditionally CL = 0.8 CLmax").
pub const TRANSITION_CL_FRACTION: f64 = 0.8;
/// Landing: the book evaluates the braking-roll drag at 0.8 of the touchdown lift coefficient.
pub const BRAKING_CL_FRACTION: f64 = 0.8;

/// Thrust-to-current-weight `t_w` at atmosphere `a`, Mach `m`, speed `v` -> required loading.
pub(crate) fn finish(
    prop: &Propulsion,
    beta: f64,
    a: &Atmosphere,
    m: f64,
    v: f64,
    t_w: f64,
) -> Limit {
    let alpha = prop.alpha_atm(a, m);
    if alpha <= 0.0 {
        return Limit::Impossible;
    }
    loading_from_tsl(prop, beta / alpha * t_w, v)
}

/// Sea-level static thrust loading to the loading the solver compares (power loading for propellers).
fn loading_from_tsl(prop: &Propulsion, t_sl: f64, v: f64) -> Limit {
    match prop {
        Propulsion::Propeller { .. } => Limit::Loading(t_sl * v / prop.eta_at(v)),
        _ => Limit::Loading(t_sl),
    }
}

/// Mattingly Case 7 landing, Eqs. (2.31) to (2.37): `S_L = S_FR + S_B` with
/// `S_FR = t_FR V_TD`, `V_TD = k_TD V_stall`, and
/// `S_B = beta (W/S) / (rho g psi_L) ln{ 1 + psi_L k_TD^2 / (CLmax (mu_B + T_rev/W)) }`,
/// `psi_L = CD + CDR + CD_chute - mu_B CL` with the polar evaluated at `CL = 0.8 CLmax / k_TD^2`.
/// The obstacle approach distance `S_A` (Eq. 2.35) is not included, as in the book's AAF example.
struct MattinglyLanding {
    rho: f64,
    beta: f64,
    cl_max: f64,
    k_td: f64,
    t_fr: f64,
    mu_b: f64,
    reverse: f64,
    cd_extra: f64,
}

impl MattinglyLanding {
    fn psi(&self, aero: &Aero) -> f64 {
        let cl = BRAKING_CL_FRACTION * self.cl_max / (self.k_td * self.k_td);
        aero.cd0 + self.cd_extra + aero.k1_ground() * cl * cl + aero.k2 * cl - self.mu_b * cl
    }

    /// Braking roll `S_B` at landing wing loading `w = beta W_TO/S`.
    fn braking_roll(&self, aero: &Aero, w: f64) -> Option<f64> {
        let decel0 = self.mu_b + self.reverse;
        if decel0 <= 0.0 {
            return None;
        }
        let psi = self.psi(aero);
        let x = psi * self.k_td * self.k_td / (self.cl_max * decel0);
        if x <= -1.0 {
            return None;
        }
        // ln(1 + x)/psi, with the psi -> 0 limit k^2 / (CLmax decel0)
        let f = if x.abs() < 1e-9 {
            self.k_td * self.k_td / (self.cl_max * decel0)
        } else {
            x.ln_1p() / psi
        };
        Some(w / (self.rho * G0) * f)
    }

    /// Largest `W_TO/S` that lands within `s_l` (m): solves `a ws + b sqrt(ws) = s_l`.
    fn max_wing_loading(&self, aero: &Aero, s_l: f64) -> Option<f64> {
        let a = self.braking_roll(aero, self.beta)?; // S_B per unit ws
        let b = self.t_fr * self.k_td * (2.0 * self.beta / (self.rho * self.cl_max)).sqrt();
        if a <= 0.0 || s_l <= 0.0 {
            return None;
        }
        let root = (-b + (b * b + 4.0 * a * s_l).sqrt()) / (2.0 * a);
        Some(root * root)
    }
}

const MIN_TRANSITION_SPEED_FACTOR: f64 = 1.15;

/// Takeoff with obstacle clearance, Mattingly Case 6 with Eqs. (2.26) to (2.30).
struct TakeoffGeometry {
    rho: f64,
    beta: f64,
    ws: f64,
    cl_max: f64,
    k: f64,
    mu: f64,
    psi: f64,
    t_r: f64,
    h_obs: f64,
    alpha_g: f64,
    alpha_c: f64,
    cd_climb: f64,
}

impl TakeoffGeometry {
    /// Total takeoff distance (m) for `T_SL/W_TO = tw`; `None` when the aircraft cannot lift off
    /// or cannot climb.
    fn distance(&self, tw: f64) -> Option<f64> {
        let w = self.beta * self.ws;
        let v_to = self.k * (2.0 * w / (self.rho * self.cl_max)).sqrt();
        // Ground roll, Eq. (2.25)
        let big_a = self.alpha_g * tw - self.beta * self.mu;
        let x = self.psi * self.k * self.k * self.beta / self.cl_max;
        if big_a <= 0.0 || (self.psi > 0.0 && x >= big_a) {
            return None;
        }
        let s_g = if self.psi.abs() < 1e-12 {
            self.beta * v_to * v_to / (2.0 * G0 * big_a)
        } else {
            -w / (self.rho * G0 * self.psi) * (1.0 - x / big_a).ln()
        };
        let s_r = self.t_r * v_to; // Eq. (2.26)
                                   // Climb angle from sin(theta) = (T - D)/W at CL = 0.8 CLmax
        let q = 0.5 * self.rho * v_to * v_to;
        let sin_th = self.alpha_c / self.beta * tw - q * self.cd_climb / w;
        if sin_th <= 0.0 || sin_th >= 1.0 {
            return None;
        }
        // The transition is flown at no less than 1.15 Vs (a liftoff speed of 1.10 Vs, as MIL-STD-3013
        // defines it, would otherwise give a load factor below 1 at 0.8 CLmax and no possible pull-up).
        let k_tr = self.k.max(MIN_TRANSITION_SPEED_FACTOR);
        let v_tr = v_to * k_tr / self.k;
        let n = TRANSITION_CL_FRACTION * k_tr * k_tr;
        if n <= 1.0 {
            return None;
        }
        let r = v_tr * v_tr / (G0 * (n - 1.0));
        let th = sin_th.asin();
        let h_tr = r * (1.0 - th.cos()); // Eq. (2.29)
        let s_air = if self.h_obs > h_tr {
            r * th.sin() + (self.h_obs - h_tr) / th.tan() // Eqs. (2.27), (2.28)
        } else {
            let th_obs = (1.0 - self.h_obs / r).acos(); // Eq. (2.30)
            r * th_obs.sin()
        };
        Some(s_g + s_r + s_air)
    }

    /// Smallest `T_SL/W_TO` giving a total distance of `s_to`: scan up from the lift-off limit to
    /// the first loading that meets it (the distance decreases there), then bisect.
    fn required_tsl_w(&self, s_to: f64) -> Option<f64> {
        let meets = |tw: f64| self.distance(tw).is_some_and(|s| s <= s_to);
        let mut lo = 0.0;
        let mut hi = 0.02;
        while !meets(hi) {
            lo = hi;
            hi *= 1.15;
            if hi > 20.0 {
                return None;
            }
        }
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if meets(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(hi)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Boundary {
    /// Required loading (T/W or P/W); `None` if some constraint is impossible at this `ws`.
    pub required: Option<f64>,
    pub driver: Option<String>,
    pub per_constraint: Vec<(String, Option<f64>)>,
}

/// Wing-loading ceiling from all `MaxWingLoading` constraints (`None` limit = infinite).
pub fn max_wing_loading(
    constraints: &[Constraint],
    aero: &Aero,
    prop: &Propulsion,
) -> (f64, Option<String>) {
    let mut best = (f64::INFINITY, None);
    for c in constraints {
        if let Limit::MaxWingLoading(w) = c.evaluate(aero, prop, 1.0) {
            if w < best.0 {
                best = (w, Some(c.name.clone()));
            }
        }
    }
    best
}

pub fn boundary(constraints: &[Constraint], aero: &Aero, prop: &Propulsion, ws: f64) -> Boundary {
    let mut req: Option<f64> = Some(0.0);
    let mut driver = None;
    let mut per = Vec::new();
    for c in constraints {
        match c.evaluate(aero, prop, ws) {
            Limit::Loading(t) => {
                per.push((c.name.clone(), Some(t)));
                if let Some(r) = req {
                    if t > r {
                        req = Some(t);
                        driver = Some(c.name.clone());
                    }
                }
            }
            Limit::Impossible => {
                per.push((c.name.clone(), None));
                req = None;
            }
            Limit::MaxWingLoading(_) => {}
        }
    }
    Boundary {
        required: req,
        driver,
        per_constraint: per,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::isa;
    use crate::units::Qty;

    fn aero() -> Aero {
        Aero {
            cd0: 0.02,
            k1: 0.12,
            k2: 0.0,
            cl_max_clean: 1.4,
            cl_max_takeoff: 1.8,
            cl_max_landing: 2.2,
            delta_cd0_takeoff: 0.01,
            wave: None,
            ground_effect_h_over_b: None,
        }
    }
    fn cruise() -> Constraint {
        Constraint {
            name: "cruise".into(),
            kind: ConstraintKind::Cruise {
                altitude: Qty(10_000.0),
                mach: Some(0.8),
                speed: None,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        }
    }

    /// For level flight the minimum thrust loading is 2 sqrt(K CD0) and occurs where the
    /// induced and parasite drag terms are equal.
    #[test]
    fn cruise_minimum_matches_theory() {
        let a = aero();
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        let alt = isa(10_000.0);
        let v = 0.8 * alt.sound_speed;
        let q = 0.5 * alt.density * v * v;
        let ws_opt = q * (a.cd0 / a.k1).sqrt();
        let c = cruise();
        let alpha = p.alpha(10_000.0, 0.8);
        let Limit::Loading(t) = c.evaluate(&a, &p, ws_opt) else {
            panic!()
        };
        let expect = 2.0 * (a.k1 * a.cd0).sqrt() / alpha;
        assert!((t - expect).abs() / expect < 1e-9);
        for f in [0.7, 1.4] {
            let Limit::Loading(o) = c.evaluate(&a, &p, ws_opt * f) else {
                panic!()
            };
            assert!(o > t);
        }
    }

    /// FAR 25 style gradient: T/W = (beta/alpha)(gamma + CD/CL) at CL = CLmax/k^2, independent of W/S;
    /// with one of two engines out the loading needed from the installed thrust doubles in the
    /// `thrust_available_factor` sense (checked by the caller), here only the raw value is hand-checked.
    #[test]
    fn balanced_field_solution_reproduces_the_distance() {
        let a = aero();
        let (rho, ws, l, n, v2f, kt) = (1.225, 5500.0, 2400.0, 2u32, 1.2, 0.85);
        let t = balanced_field_t_w(&a, 0.0, rho, ws, l, n, v2f, kt);
        // Substitute back into Torenbeek Eq. 9.11.
        let cl2 = a.cl_max_takeoff / (v2f * v2f);
        let cd2 = a.cd0 + a.delta_cd0_takeoff + a.k1 * cl2 * cl2;
        let run = ws / (rho * G0 * cl2 * kt * t);
        let gamma = (1.0 - 1.0 / n as f64) * t - cd2 / cl2;
        assert!(gamma > 0.0);
        let total = run + BFL_REFERENCE_HEIGHT / gamma;
        assert!((total - l).abs() < 1e-6 * l, "{total} vs {l}");
        // More engines need less thrust per engine-out loss; a shorter field needs more thrust.
        assert!(balanced_field_t_w(&a, 0.0, rho, ws, l, 4, v2f, kt) < t);
        assert!(balanced_field_t_w(&a, 0.0, rho, ws, 0.8 * l, n, v2f, kt) > t);
    }

    #[test]
    fn far23_one_engine_out_rate_follows_stall_speed() {
        let a = aero();
        let prop = Propulsion::Propeller {
            eta: 0.8,
            lapse: crate::propulsion::PropLapse::Piston,
            eta_curve: vec![],
            engine: None,
        };
        let mk = |coef: Option<f64>, gradient: f64| Constraint {
            name: "oei".into(),
            kind: ConstraintKind::ClimbGradient {
                altitude: Qty(1524.0),
                gradient,
                speed_factor: 1.3,
                configuration: StallConfig::Clean,
                stall_rate_coefficient: coef,
            },
            beta: 1.0,
            cdr: 0.005,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: Some(2),
        };
        let ws = 1500.0;
        let rho = isa_offset(1524.0, 0.0).density;
        let v_so = (2.0 * ws / (rho * a.cl_max_landing)).sqrt();
        let v = 1.3 * (2.0 * ws / (rho * a.cl_max_clean)).sqrt();
        let rc = 0.027 * (v_so / 0.514_444).powi(2) * 0.00508;
        let by_rate = mk(Some(0.027), 0.0).evaluate(&a, &prop, ws);
        let by_gradient = mk(None, rc / v).evaluate(&a, &prop, ws);
        match (by_rate, by_gradient) {
            (Limit::Loading(x), Limit::Loading(y)) => assert!((x - y).abs() < 1e-9 * y, "{x} {y}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn climb_gradient_matches_hand_calculation() {
        let a = aero();
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        let c = Constraint {
            name: "second segment".into(),
            kind: ConstraintKind::ClimbGradient {
                altitude: Qty(0.0),
                gradient: 0.024,
                speed_factor: 1.2,
                configuration: StallConfig::Takeoff,
                stall_rate_coefficient: None,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: Some(2),
        };
        let cl = a.cl_max_takeoff / 1.44;
        let cd = a.cd0 + a.delta_cd0_takeoff + a.k1 * cl * cl;
        let mut last = None;
        for ws in [2000.0, 4000.0, 6000.0] {
            let v = 1.2 * (2.0 * ws / (isa(0.0).density * a.cl_max_takeoff)).sqrt();
            let alpha = p.alpha(0.0, v / isa(0.0).sound_speed);
            let expect = (0.024 + cd / cl) / alpha;
            let Limit::Loading(t) = c.evaluate(&a, &p, ws) else {
                panic!()
            };
            assert!((t - expect).abs() / expect < 1e-9);
            last = Some(t);
        }
        assert!(last.unwrap() > 0.024);
        assert!((c.thrust_available_factor() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn stall_limit_scales_with_speed_squared() {
        let a = aero();
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        let mk = |v: f64| Constraint {
            name: "s".into(),
            kind: ConstraintKind::Stall {
                altitude: Qty(0.0),
                speed: Qty(v),
                configuration: StallConfig::Clean,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        };
        let Limit::MaxWingLoading(a1) = mk(50.0).evaluate(&a, &p, 1.0) else {
            panic!()
        };
        let Limit::MaxWingLoading(a2) = mk(100.0).evaluate(&a, &p, 1.0) else {
            panic!()
        };
        assert!((a2 / a1 - 4.0).abs() < 1e-9);
        assert!((a1 - 0.5 * 1.225 * 2500.0 * 1.4).abs() < 1.0);
    }

    #[test]
    fn ground_effect_k1_matches_nicolai_hand_calc() {
        // h/b = 0.1: sigma = (1 - 0.132) / (1.05 + 0.74) = 0.48492, so K1 drops to 51.5 %.
        let mut a = aero();
        a.ground_effect_h_over_b = Some(0.1);
        assert!((a.k1_ground() / a.k1 - (1.0 - 0.868 / 1.79)).abs() < 1e-12);
        a.ground_effect_h_over_b = Some(0.4);
        assert_eq!(a.k1_ground(), a.k1);
        a.ground_effect_h_over_b = None;
        assert_eq!(a.k1_ground(), a.k1);
    }

    #[test]
    fn ground_effect_lowers_landing_braking_psi() {
        let free = aero();
        let mut ge = aero();
        ge.ground_effect_h_over_b = Some(0.1);
        let l = MattinglyLanding {
            rho: 1.225,
            beta: 1.0,
            cl_max: 2.0,
            k_td: 1.15,
            t_fr: 2.0,
            mu_b: 0.4,
            reverse: 0.0,
            cd_extra: 0.0,
        };
        // Less induced drag in the braking roll lowers psi, so the same roll needs a lower weight
        // loading cap: psi_ge < psi_free by K1 (1 - (1 - sigma)) CL^2 with CL = 0.8 CLmax / k_td^2.
        let cl = 0.8 * 2.0 / (1.15 * 1.15);
        let d = l.psi(&free) - l.psi(&ge);
        let sigma = (1.0 - 1.32 * 0.1) / (1.05 + 7.4 * 0.1);
        assert!((d - free.k1 * sigma * cl * cl).abs() < 1e-12);
    }

    #[test]
    fn takeoff_needs_more_thrust_for_shorter_runs() {
        let a = aero();
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        let mk = |d: f64| Constraint {
            name: "to".into(),
            kind: ConstraintKind::TakeoffRoll {
                altitude: Qty(0.0),
                distance: Qty(d),
                mu: 0.04,
                liftoff_speed_factor: 1.2,
                rotation_time: 3.0,
                obstacle_height: None,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        };
        let Limit::Loading(short) = mk(300.0).evaluate(&a, &p, 4000.0) else {
            panic!()
        };
        let Limit::Loading(long) = mk(600.0).evaluate(&a, &p, 4000.0) else {
            panic!()
        };
        assert!(short > long);
    }

    /// Independent check of the closed-form inversion: integrate V dV/ds numerically with the
    /// returned thrust loading and recover the requested ground roll.
    #[test]
    fn takeoff_roll_inversion_matches_numeric_integration() {
        let a = aero();
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        let (ws, dist, mu, k, t_r) = (3500.0, 450.0, 0.05, 1.2, 3.0);
        let c = Constraint {
            name: "to".into(),
            kind: ConstraintKind::TakeoffRoll {
                altitude: Qty(0.0),
                distance: Qty(dist),
                mu,
                liftoff_speed_factor: k,
                rotation_time: t_r,
                obstacle_height: None,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        };
        let Limit::Loading(t_sl) = c.evaluate(&a, &p, ws) else {
            panic!()
        };
        let atm = isa(0.0);
        let v_s = (2.0 * ws / (atm.density * a.cl_max_takeoff)).sqrt();
        let v_to = k * v_s;
        let alpha = p.alpha(0.0, 0.7 * v_to / atm.sound_speed);
        let cl = a.cl_max_takeoff / (k * k);
        let psi = a.cd0 + a.delta_cd0_takeoff + a.k1 * cl * cl - mu * cl;
        let (mut v, mut s) = (0.0_f64, 0.0_f64);
        let n = 200_000;
        let dv = v_to / n as f64;
        for _ in 0..n {
            let vm = v + 0.5 * dv;
            let accel = G0 * (alpha * t_sl - mu - psi * 0.5 * atm.density * vm * vm / ws);
            s += vm * dv / accel;
            v += dv;
        }
        assert!(
            (s + t_r * v_to - dist).abs() < 0.5,
            "s_G + s_R = {}",
            s + t_r * v_to
        );
    }

    #[test]
    fn stall_configuration_selects_cl_max() {
        let a = aero();
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        let mk = |cfg| Constraint {
            name: "s".into(),
            kind: ConstraintKind::Stall {
                altitude: Qty(0.0),
                speed: Qty(60.0),
                configuration: cfg,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        };
        let w = |cfg| match mk(cfg).evaluate(&a, &p, 1.0) {
            Limit::MaxWingLoading(w) => w,
            _ => panic!(),
        };
        assert!(
            (w(StallConfig::Landing) / w(StallConfig::Clean) - a.cl_max_landing / a.cl_max_clean)
                .abs()
                < 1e-12
        );
        assert!(
            (w(StallConfig::Takeoff) / w(StallConfig::Clean) - a.cl_max_takeoff / a.cl_max_clean)
                .abs()
                < 1e-12
        );
    }

    // ---- Mattingly, Heiser and Pratt AAF example (Sec. 2.4), converted from US units ----
    const FT: f64 = 0.3048;
    const LBF_FT2: f64 = 47.88026;

    fn aaf_aero() -> Aero {
        Aero {
            cd0: 0.014,
            k1: 0.18,
            k2: 0.0,
            cl_max_clean: 1.2,
            cl_max_takeoff: 2.0,
            cl_max_landing: 2.0,
            delta_cd0_takeoff: 0.0,
            wave: None,
            ground_effect_h_over_b: None,
        }
    }
    /// Hot day offset for 2000 ft PA and 100 F.
    fn aaf_delta_isa() -> f64 {
        (100.0 - 32.0) / 1.8 + 273.15 - isa(2000.0 * FT).temperature
    }
    fn aaf_takeoff(distance_ft: f64, obstacle_ft: Option<f64>) -> Constraint {
        // The book sets (CDR - mu CL) = 0 ("conservative"); cdr = mu CL does that here.
        Constraint {
            name: "to".into(),
            kind: ConstraintKind::TakeoffRoll {
                altitude: Qty(2000.0 * FT),
                distance: Qty(distance_ft * FT),
                mu: 0.05,
                liftoff_speed_factor: 1.2,
                rotation_time: 3.0,
                obstacle_height: obstacle_ft.map(|h| Qty(h * FT)),
            },
            beta: 1.0,
            cdr: 0.05 * 2.0 / 1.44,
            delta_isa: aaf_delta_isa(),
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        }
    }

    /// Book table for the takeoff boundary: T_SL/W_TO of 0.4, 0.8, 1.2, 1.6, 2.0 at
    /// W/S = 15.5, 46.4, 68.7, 86.9, 103 lbf/ft2. The book uses one lapse value (0.9006, M = 0.1);
    /// here alpha is taken at 0.7 V_TO, so a few percent of difference is expected. Checked at 3 %.
    #[test]
    fn aaf_takeoff_matches_book_table() {
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.07,
            engine: None,
        };
        let a = aaf_aero();
        let c = aaf_takeoff(1500.0, None);
        for (tw, ws) in [
            (0.4, 15.5),
            (0.8, 46.4),
            (1.2, 68.7),
            (1.6, 86.9),
            (2.0, 103.0),
        ] {
            let Limit::Loading(got) = c.evaluate(&a, &p, ws * LBF_FT2) else {
                panic!()
            };
            assert!(
                (got / tw - 1.0).abs() < 0.03,
                "ws {ws}: T/W {got} vs book {tw}"
            );
        }
        // With the book's own alpha_wet = 0.9006 the equation is reproduced at its stated precision.
        let atm = c.atmosphere(2000.0 * FT);
        let ws = 68.7 * LBF_FT2;
        let (rho, v_to) = (atm.density, 1.2 * (2.0 * ws / (atm.density * 2.0)).sqrt());
        let s_g = 1500.0 * FT - 3.0 * v_to;
        let psi = 0.014 + 0.18 * (2.0f64 / 1.44).powi(2);
        assert!((psi - 0.3612).abs() < 1e-3);
        let big_a = psi * 1.44 / 2.0 / (1.0 - (-s_g * rho * G0 * psi / ws).exp());
        let tw = (big_a + 0.05) / 0.9006;
        assert!((tw / 1.2 - 1.0).abs() < 0.01, "book-formula T/W {tw}");
    }

    /// Landing, AAF: kTD = 1.15, tFR = 3 s, mu_B = 0.18, beta = 0.56, drag chute CDRC = 0.5348,
    /// S_L = 1500 ft: book gives W_TO/S = 70.6 lbf/ft2 with the chute and 50.8 without.
    #[test]
    fn aaf_landing_matches_book() {
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.07,
            engine: None,
        };
        let a = aaf_aero();
        let mk = |chute: f64| Constraint {
            name: "ldg".into(),
            kind: ConstraintKind::LandingRoll {
                altitude: Qty(2000.0 * FT),
                distance: Qty(1500.0 * FT),
                decel_g: 0.4,
                touchdown_speed_factor: 1.15,
                model: LandingModel::Mattingly,
                free_roll_time: 3.0,
                braking_mu: 0.18,
                reverse_thrust: 0.0,
                chute_cd: chute,
            },
            beta: 0.56,
            cdr: 0.18 * 0.8 * 2.0 / 1.15f64.powi(2), // cancels -mu_B CL as the book assumes
            delta_isa: aaf_delta_isa(),
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        };
        let Limit::MaxWingLoading(w) = mk(0.5348).evaluate(&a, &p, 1.0) else {
            panic!()
        };
        assert!(
            (w / LBF_FT2 - 70.6).abs() < 0.5,
            "with chute {}",
            w / LBF_FT2
        );
        let Limit::MaxWingLoading(w0) = mk(0.0).evaluate(&a, &p, 1.0) else {
            panic!()
        };
        assert!(
            (w0 / LBF_FT2 - 50.8).abs() < 0.5,
            "no chute {}",
            w0 / LBF_FT2
        );
    }

    fn landing(model: LandingModel, reverse: f64, chute: f64, dist: f64) -> Constraint {
        Constraint {
            name: "l".into(),
            kind: ConstraintKind::LandingRoll {
                altitude: Qty(0.0),
                distance: Qty(dist),
                decel_g: 0.4,
                touchdown_speed_factor: 1.15,
                model,
                free_roll_time: 3.0,
                braking_mu: 0.4,
                reverse_thrust: reverse,
                chute_cd: chute,
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa: 0.0,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        }
    }

    #[test]
    fn landing_mattingly_monotone_and_default_unchanged() {
        let a = aero();
        let p = Propulsion::HighBypass {
            throttle_ratio: 1.07,
            engine: None,
        };
        let w = |c: Constraint| match c.evaluate(&a, &p, 1.0) {
            Limit::MaxWingLoading(w) => w,
            _ => panic!(),
        };
        let base = w(landing(LandingModel::Mattingly, 0.0, 0.0, 800.0));
        assert!(w(landing(LandingModel::Mattingly, 0.2, 0.0, 800.0)) > base);
        assert!(w(landing(LandingModel::Mattingly, 0.0, 0.3, 800.0)) > base);
        assert!(w(landing(LandingModel::Mattingly, 0.0, 0.0, 1200.0)) > base);
        // the simple model is still the default and ignores the Mattingly parameters
        assert_eq!(LandingModel::default(), LandingModel::Simple);
        let v_s = (2.0 * 0.4 * G0 * 800.0f64).sqrt() / 1.15;
        assert!(
            (w(landing(LandingModel::Simple, 0.0, 0.0, 800.0)) - 0.5 * 1.225 * v_s * v_s * 2.2)
                .abs()
                < 1.0
        );
        // hand check of S_FR + S_B at the returned loading
        let ws = base;
        let rho = 1.225;
        let cl = 0.8 * 2.2 / 1.15f64.powi(2);
        let psi = 0.02 + 0.12 * cl * cl - 0.4 * cl;
        let s_b = ws / (rho * G0 * psi) * (1.0 + psi * 1.15f64.powi(2) / (2.2 * 0.4)).ln();
        let s_fr = 3.0 * 1.15 * (2.0 * ws / (rho * 2.2)).sqrt();
        assert!((s_b + s_fr - 800.0).abs() < 1e-3, "{}", s_b + s_fr);
    }

    #[test]
    fn serde_defaults_do_not_serialise() {
        let c = landing(LandingModel::Simple, 0.0, 0.0, 800.0);
        let s = serde_json::to_string(&c).unwrap();
        for f in [
            "model",
            "free_roll_time",
            "braking_mu",
            "reverse_thrust",
            "chute_cd",
            "delta_isa",
            "obstacle_height",
        ] {
            assert!(!s.contains(f), "{f} in {s}");
        }
        let c = mk_takeoff(0.0, 500.0, None);
        assert!(!serde_json::to_string(&c)
            .unwrap()
            .contains("obstacle_height"));
    }

    fn mk_takeoff(delta_isa: f64, dist: f64, obstacle: Option<f64>) -> Constraint {
        Constraint {
            name: "to".into(),
            kind: ConstraintKind::TakeoffRoll {
                altitude: Qty(0.0),
                distance: Qty(dist),
                mu: 0.04,
                liftoff_speed_factor: 1.2,
                rotation_time: 3.0,
                obstacle_height: obstacle.map(Qty),
            },
            beta: 1.0,
            cdr: 0.0,
            delta_isa,
            enabled: true,
            thrust_factor: 1.0,
            engines_total: None,
        }
    }

    #[test]
    fn hot_day_needs_more_thrust_and_lowers_stall_limit() {
        let a = aero();
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        let t = |d: f64| match mk_takeoff(d, 900.0, None).evaluate(&a, &p, 4000.0) {
            Limit::Loading(t) => t,
            _ => panic!(),
        };
        assert!(t(20.0) > t(0.0) && t(0.0) > t(-20.0));
    }

    /// Hand calculation of Eqs. (2.26) to (2.30) at fixed T/W, then the inverse solve.
    #[test]
    fn obstacle_takeoff_matches_hand_calculation() {
        let a = aero();
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        let (ws, dist, h_obs) = (3500.0, 900.0, 15.24);
        let c = mk_takeoff(0.0, dist, Some(h_obs));
        let Limit::Loading(tw) = c.evaluate(&a, &p, ws) else {
            panic!()
        };
        // independent reconstruction
        let rho = 1.225;
        let atm = isa(0.0);
        let k = 1.2;
        let v_to = k * (2.0 * ws / (rho * 1.8)).sqrt();
        let alpha_g = p.alpha(0.0, 0.7 * v_to / atm.sound_speed);
        let alpha_c = p.alpha(0.0, v_to / atm.sound_speed);
        let cl = 1.8 / (k * k);
        let psi = 0.02 + 0.01 + 0.12 * cl * cl - 0.04 * cl;
        let big_a = alpha_g * tw - 0.04;
        let s_g = ws / (rho * G0 * psi) * -(1.0 - psi * k * k / (1.8 * big_a)).ln();
        let s_r = 3.0 * v_to;
        let cd = 0.02 + 0.01 + 0.12 * (0.8 * 1.8f64).powi(2);
        let sin_th = alpha_c * tw - 0.5 * rho * v_to * v_to * cd / ws;
        let th = sin_th.asin();
        let r = v_to * v_to / (G0 * (0.8 * k * k - 1.0));
        let h_tr = r * (1.0 - th.cos());
        let s_air = if h_obs > h_tr {
            r * th.sin() + (h_obs - h_tr) / th.tan()
        } else {
            r * (1.0 - h_obs / r).acos().sin()
        };
        assert!(
            (s_g + s_r + s_air - dist).abs() < 0.05,
            "total {}",
            s_g + s_r + s_air
        );
        assert!(sin_th > 0.0);
    }

    #[test]
    fn obstacle_takeoff_is_continuous_across_cases_a_and_b() {
        let g = TakeoffGeometry {
            rho: 1.225,
            beta: 1.0,
            ws: 3500.0,
            cl_max: 1.8,
            k: 1.2,
            mu: 0.04,
            psi: 0.05,
            t_r: 3.0,
            h_obs: 0.0,
            alpha_g: 1.0,
            alpha_c: 1.0,
            cd_climb: 0.2,
        };
        let tw = 0.5;
        let v_to = 1.2 * (2.0f64 * 3500.0 / (1.225 * 1.8)).sqrt();
        let sin_th = tw - 0.5f64 * 1.225 * v_to * v_to * 0.2 / 3500.0;
        let th = sin_th.asin();
        let r = v_to * v_to / (G0 * (0.8 * 1.44 - 1.0));
        let h_tr = r * (1.0 - th.cos());
        let d = |h: f64| {
            TakeoffGeometry {
                h_obs: h,
                ..g_clone(&g)
            }
            .distance(tw)
            .unwrap()
        };
        assert!((d(h_tr * (1.0 - 1e-6)) - d(h_tr * (1.0 + 1e-6))).abs() < 0.01);
        assert!(d(h_tr * 2.0) > d(h_tr * 0.5));
    }
    fn g_clone(g: &TakeoffGeometry) -> TakeoffGeometry {
        TakeoffGeometry {
            rho: g.rho,
            beta: g.beta,
            ws: g.ws,
            cl_max: g.cl_max,
            k: g.k,
            mu: g.mu,
            psi: g.psi,
            t_r: g.t_r,
            h_obs: g.h_obs,
            alpha_g: g.alpha_g,
            alpha_c: g.alpha_c,
            cd_climb: g.cd_climb,
        }
    }

    #[test]
    fn obstacle_takeoff_monotonicity() {
        let a = aero();
        let p = Propulsion::LowBypassMax {
            throttle_ratio: 1.0,
            engine: None,
        };
        let t = |ws: f64, d: f64, h: Option<f64>| match mk_takeoff(0.0, d, h).evaluate(&a, &p, ws) {
            Limit::Loading(t) => t,
            _ => panic!("impossible"),
        };
        let none = t(3500.0, 1000.0, None);
        let h15 = t(3500.0, 1000.0, Some(15.24));
        let h30 = t(3500.0, 1000.0, Some(30.0));
        assert!(none < h15 && h15 < h30, "{none} {h15} {h30}");
        assert!(t(3500.0, 1400.0, Some(15.24)) < h15);
        assert!(t(3000.0, 1000.0, Some(15.24)) < h15 && h15 < t(4000.0, 1000.0, Some(15.24)));
        // an obstacle that cannot be cleared in a very short field is reported impossible
        let c = mk_takeoff(0.0, 200.0, Some(15.24));
        assert_eq!(c.evaluate(&a, &p, 3500.0), Limit::Impossible);
    }
}

#[cfg(test)]
mod thrust_factor_tests {
    use super::*;

    #[test]
    fn one_engine_out_doubles_requirement_for_twin() {
        let base =
            crate::project::Project::from_toml(include_str!("../../../examples/fighter.toml"))
                .unwrap();
        let mut c = base.constraints[3].clone();
        let aero = base.aero.clone();
        let l0 = crate::methods::evaluate(
            crate::methods::Method::Mattingly,
            &c,
            &aero,
            &base.propulsion,
            3000.0,
        );
        c.engines_total = Some(2);
        let l1 = crate::methods::evaluate(
            crate::methods::Method::Mattingly,
            &c,
            &aero,
            &base.propulsion,
            3000.0,
        );
        if let (Limit::Loading(a), Limit::Loading(b)) = (l0, l1) {
            assert!((b / a - 2.0).abs() < 1e-12);
        } else {
            panic!("expected loadings");
        }
        assert!((c.thrust_available_factor() - 0.5).abs() < 1e-12);
    }
}
