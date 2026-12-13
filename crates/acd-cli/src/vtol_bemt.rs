//! `acd vtol --bemt`: check the assumed hover figure of merit against a blade-element design.
//!
//! The sized rotor (radius, tip speed, thrust per rotor at the hover margin) is turned into an
//! Adkins-Liebeck blade by `acd-prop`, then analysed by BEMT at zero airspeed. The sizing uses a
//! constant figure of merit; this prints the one a real blade of that diameter and solidity gives.
use acd_core::atmosphere::isa_offset;
use acd_core::rotorcraft::{RotorRole, VtolProject, VtolSolution};
use acd_prop::bemt::{solve, Condition};
use acd_prop::design::{design, DesignSpec, Target};
use acd_prop::Polar;

pub fn run(p: &VtolProject, s: &VtolSolution) -> Result<(), String> {
    let q = &p.requirements;
    let lifters: Vec<_> = p
        .rotors
        .iter()
        .filter(|r| r.role != RotorRole::Cruise)
        .collect();
    let n: u32 = lifters.iter().map(|r| r.count).sum();
    let g = lifters[0];
    let t_each = q.hover_margin * s.gross_weight_n / n as f64;
    let radius = s.rotor_radius_m;
    let rpm = g.tip_speed / radius * 30.0 / std::f64::consts::PI;
    let a = isa_offset(q.hover_altitude, q.hover_delta_isa);
    let _ = a;
    let base_blades = ((g.solidity * std::f64::consts::PI / 0.07).round() as usize).clamp(2, 8);
    // Heavily loaded discs (tiltrotors) need a wider chord limit and more blades before the
    // optimum-wake design can carry the thrust; try progressively more generous settings.
    let ladder: [(usize, f64, f64, f64); 5] = [
        (base_blades, 8.0, 0.2, 0.7),
        (base_blades + 1, 8.0, 0.3, 0.7),
        (base_blades + 2, 15.0, 0.3, 0.8),
        (base_blades + 3, 25.0, 0.4, 0.9),
        (8, 40.0, 0.5, 1.0),
    ];
    let mut found = None;
    for (blades, v, max_chord, cl) in ladder {
        let spec = DesignSpec {
            n_blades: blades,
            diameter: 2.0 * radius,
            hub_ratio: 0.15,
            // A small forward speed keeps the optimum-wake design well posed; the analysis below is static.
            condition: Condition::isa(q.hover_altitude, q.hover_delta_isa, v, rpm),
            target: Target::Thrust(t_each),
            cl_design: Some(cl),
            polar: Polar::default(),
            n_stations: 25,
            max_chord_ratio: max_chord,
            t_c_root: 0.18,
            t_c_tip: 0.08,
        };
        if let Ok(d) = design(&spec) {
            found = Some((d, blades));
            break;
        }
    }
    let Some((d, blades)) = found else {
        println!(
            "BEMT check skipped: no blade design carries {:.0} N per rotor at this diameter and rpm (disc loading too high for the optimum-wake design).",
            t_each
        );
        return Ok(());
    };
    let hover = Condition::isa(q.hover_altitude, q.hover_delta_isa, 0.0, rpm);
    // Trim collective so the static thrust equals the thrust the sizing asks of each rotor.
    let thrust_at = |off: f64| solve(&d.propeller.with_pitch(off), &hover).map(|x| x.thrust);
    let (mut lo, mut hi) = (-20.0_f64, 20.0_f64);
    let mut off = 0.0;
    for _ in 0..40 {
        off = 0.5 * (lo + hi);
        match thrust_at(off) {
            Ok(t) if t > t_each => hi = off,
            Ok(_) => lo = off,
            Err(_) => lo = off,
        }
    }
    let perf = solve(&d.propeller.with_pitch(off), &hover).map_err(|e| e.to_string())?;
    println!("  collective trim    {:+.1} deg from the design pitch", off);
    println!(
        "BEMT check of the hover rotor ({} rotors, {} blades each)",
        n, blades
    );
    println!(
        "  thrust per rotor   {:.0} N asked, {:.0} N trimmed at {:.0} rpm",
        t_each, perf.thrust, rpm
    );
    println!(
        "  figure of merit    {:.3} from BEMT, {:.3} assumed in the sizing",
        perf.figure_of_merit, g.figure_of_merit
    );
    println!("  tip Mach           {:.2}", perf.tip_mach);
    if perf.thrust > 0.0 {
        println!(
            "  hover power        {:.0} kW per rotor from BEMT",
            perf.power / 1e3
        );
    }
    if !perf.converged {
        println!("  note: some blade elements did not converge");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bemt_check_runs_on_every_example() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples-vtol");
        for e in std::fs::read_dir(dir).unwrap() {
            let text = std::fs::read_to_string(e.unwrap().path())
                .unwrap()
                .replace("\r\n", "\n");
            let p = VtolProject::from_toml(&text).unwrap();
            let s = acd_core::rotorcraft::size(&p).unwrap();
            run(&p, &s).unwrap();
        }
    }
}
