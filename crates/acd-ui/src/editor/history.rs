//! Bounded undo/redo of whole-project snapshots, and cheap change detection.

use acd_core::constraints::ConstraintKind;
use acd_core::mission::Segment;
use acd_core::Project;
use std::collections::VecDeque;

pub const CAP: usize = 100;

#[derive(Default)]
pub struct History {
    undo: VecDeque<Project>,
    redo: Vec<Project>,
}

impl History {
    /// Record the state *before* an edit. Clears the redo stack.
    pub fn push(&mut self, prev: Project) {
        self.undo.push_back(prev);
        while self.undo.len() > CAP {
            self.undo.pop_front();
        }
        self.redo.clear();
    }
    pub fn undo(&mut self, current: Project) -> Option<Project> {
        let p = self.undo.pop_back()?;
        self.redo.push(current);
        Some(p)
    }
    pub fn redo(&mut self, current: Project) -> Option<Project> {
        let p = self.redo.pop()?;
        self.undo.push_back(current);
        Some(p)
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn len(&self) -> usize {
        self.undo.len()
    }
}

fn bits(xs: &[f64]) -> Vec<u64> {
    xs.iter().map(|x| x.to_bits()).collect()
}

fn kind_nums(k: &ConstraintKind) -> (usize, Vec<u64>) {
    use ConstraintKind::*;
    let o = |m: &Option<f64>| m.unwrap_or(-1.0);
    let s = |m: &Option<acd_core::units::Speed>| m.map_or(-1.0, |x| x.0);
    match k {
        Cruise {
            altitude,
            mach,
            speed,
        } => (0, bits(&[altitude.0, o(mach), s(speed)])),
        Turn {
            altitude,
            mach,
            speed,
            n,
        } => (1, bits(&[altitude.0, o(mach), s(speed), *n])),
        Climb {
            altitude,
            mach,
            speed,
            rate,
        } => (2, bits(&[altitude.0, o(mach), s(speed), rate.0])),
        SpecificExcessPower {
            altitude,
            mach,
            speed,
            n,
            ps,
        } => (3, bits(&[altitude.0, o(mach), s(speed), *n, ps.0])),
        TakeoffRoll {
            altitude,
            distance,
            mu,
            liftoff_speed_factor,
            rotation_time,
            ..
        } => (
            4,
            bits(&[
                altitude.0,
                distance.0,
                *mu,
                *liftoff_speed_factor,
                *rotation_time,
            ]),
        ),
        LandingRoll {
            altitude,
            distance,
            decel_g,
            touchdown_speed_factor,
            ..
        } => (
            5,
            bits(&[altitude.0, distance.0, *decel_g, *touchdown_speed_factor]),
        ),
        ClimbGradient {
            altitude,
            gradient,
            speed_factor,
            configuration,
            stall_rate_coefficient,
        } => (
            7,
            bits(&[
                altitude.0,
                *gradient,
                *speed_factor,
                *configuration as u8 as f64,
                o(stall_rate_coefficient),
            ]),
        ),
        BalancedField {
            altitude,
            distance,
            engines,
            v2_speed_factor,
            run_factor,
        } => (
            8,
            bits(&[
                altitude.0,
                distance.0,
                *engines as f64,
                *v2_speed_factor,
                *run_factor,
            ]),
        ),
        Stall {
            altitude,
            speed,
            configuration,
        } => (6, bits(&[altitude.0, speed.0, *configuration as u8 as f64])),
    }
}

fn seg_nums(s: &Segment) -> (usize, String, Vec<u64>) {
    match s {
        Segment::Fixed { name, fraction } => (0, name.clone(), bits(&[*fraction])),
        Segment::Cruise {
            name,
            range,
            altitude,
            mach,
            speed,
            sfc,
        } => (
            1,
            name.clone(),
            bits(&[
                range.0,
                altitude.0,
                mach.unwrap_or(-1.0),
                speed.map_or(-1.0, |x| x.0),
                sfc.0,
            ]),
        ),
        Segment::Loiter {
            name,
            endurance,
            sfc,
            propeller,
        } => (
            2,
            name.clone(),
            bits(&[
                endurance.0,
                sfc.0,
                f64::from(u8::from(propeller.unwrap_or(false))),
            ]),
        ),
        Segment::Climb { name, mach } => (3, name.clone(), bits(&[*mach])),
        Segment::Combat {
            name,
            duration,
            thrust_ratio,
            sfc,
        } => (4, name.clone(), bits(&[duration.0, *thrust_ratio, sfc.0])),
        Segment::Hover {
            name,
            duration,
            thrust_ratio,
            sfc,
        } => (5, name.clone(), bits(&[duration.0, *thrust_ratio, sfc.0])),
    }
}

/// Structural equality without needing `PartialEq` on the model (floats compared bitwise).
/// Used once per frame to notice that the shell replaced the project behind our back.
pub fn project_eq(a: &Project, b: &Project) -> bool {
    let (x, y) = (&a.aero, &b.aero);
    let (m, n) = (&a.masses, &b.masses);
    a.name == b.name
        && a.objective == b.objective
        && a.method == b.method
        && bits(&[
            x.cd0,
            x.k1,
            x.k2,
            x.cl_max_clean,
            x.cl_max_takeoff,
            x.cl_max_landing,
            x.delta_cd0_takeoff,
        ]) == bits(&[
            y.cd0,
            y.k1,
            y.k2,
            y.cl_max_clean,
            y.cl_max_takeoff,
            y.cl_max_landing,
            y.delta_cd0_takeoff,
        ])
        && a.propulsion == b.propulsion
        && bits(&[
            m.payload.0,
            m.fixed_fraction,
            m.wing_mass_per_area,
            m.engine_specific,
            m.fuel_reserve_factor,
        ]) == bits(&[
            n.payload.0,
            n.fixed_fraction,
            n.wing_mass_per_area,
            n.engine_specific,
            n.fuel_reserve_factor,
        ])
        && a.weight_model == b.weight_model
        && a.layout == b.layout
        && a.mission.len() == b.mission.len()
        && a.mission
            .iter()
            .zip(&b.mission)
            .all(|(p, q)| seg_nums(p) == seg_nums(q))
        && a.constraints.len() == b.constraints.len()
        && a.constraints.iter().zip(&b.constraints).all(|(p, q)| {
            p.name == q.name
                && p.enabled == q.enabled
                && p.beta.to_bits() == q.beta.to_bits()
                && p.cdr.to_bits() == q.cdr.to_bits()
                && kind_nums(&p.kind) == kind_nums(&q.kind)
        })
        && bits(&[
            a.sweep.ws_min.0,
            a.sweep.ws_max.0,
            a.sweep.loading_max.unwrap_or(-1.0),
        ]) == bits(&[
            b.sweep.ws_min.0,
            b.sweep.ws_max.0,
            b.sweep.loading_max.unwrap_or(-1.0),
        ])
        && a.sweep.n_ws == b.sweep.n_ws
        && a.sweep.n_loading == b.sweep.n_loading
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> Project {
        Project::from_toml(include_str!("../../../../examples/fighter.toml")).unwrap()
    }

    #[test]
    fn undo_redo_and_bound() {
        let mut h = History::default();
        let mut cur = p();
        for i in 0..(CAP + 20) {
            let mut next = cur.clone();
            next.aero.cd0 = 0.01 + i as f64 * 1e-4;
            h.push(cur);
            cur = next;
        }
        assert_eq!(h.len(), CAP);
        let last = cur.aero.cd0;
        let back = h.undo(cur).unwrap();
        assert!(back.aero.cd0 < last);
        assert!(h.can_redo());
        let fwd = h.redo(back).unwrap();
        assert_eq!(fwd.aero.cd0, last);
        // A new edit drops the redo branch.
        let back = h.undo(fwd).unwrap();
        h.push(back.clone());
        assert!(!h.can_redo());
        assert!(History::default().undo(back).is_none());
    }

    #[test]
    fn project_eq_sees_every_kind_of_edit() {
        let a = p();
        assert!(project_eq(&a, &a.clone()));
        let mut b = a.clone();
        b.constraints[0].enabled = false;
        assert!(!project_eq(&a, &b));
        let mut b = a.clone();
        b.aero.k1 += 1e-9;
        assert!(!project_eq(&a, &b));
        let mut b = a.clone();
        b.mission.pop();
        assert!(!project_eq(&a, &b));
        let mut b = a.clone();
        b.sweep.n_ws += 1;
        assert!(!project_eq(&a, &b));
    }
}
