use acd_prop::acoustics::broadband::{broadband, broadband_with, total_with_tonal, Options, Trip};
use acd_prop::acoustics::tonal::{tonal, Observer};
use acd_prop::bemt::{solve, Condition};
use acd_prop::design::{design, DesignSpec, Target};
use acd_prop::polar::Polar;

fn spec(n_blades: usize, rpm: f64) -> DesignSpec {
    DesignSpec {
        n_blades,
        diameter: 1.9,
        hub_ratio: 0.15,
        condition: Condition::isa(0.0, 0.0, 60.0, rpm),
        target: Target::Power(120_000.0),
        cl_design: Some(0.6),
        polar: Polar::default(),
        n_stations: 21,
        max_chord_ratio: 0.3,
        t_c_root: 0.18,
        t_c_tip: 0.07,
    }
}

#[test]
fn designed_propeller_broadband_is_sane() {
    let d = design(&spec(2, 2400.0)).unwrap();
    let c = Condition::isa(0.0, 0.0, 60.0, 2400.0);
    let p = solve(&d.propeller, &c).unwrap();
    let obs = Observer {
        s: 30.0,
        theta_deg: 90.0,
    };
    let bb = broadband(&d.propeller, &p, &c, obs);
    println!("bb oaspl {:.1} dBA {:.1}", bb.oaspl, bb.oaspl_a);
    for b in &bb.bands {
        println!("{:7.0} {:6.1} {:6.1}", b.f_hz, b.spl, b.spl_a);
    }
    assert_eq!(bb.bands.len(), 24);
    assert!(bb.bands.iter().all(|b| b.spl.is_finite()));
    assert!(bb.oaspl > 20.0 && bb.oaspl < 90.0, "{}", bb.oaspl);
    assert!(bb.oaspl_a <= bb.oaspl + 1.0);

    // Higher rpm is louder (strong Mach-number dependence).
    let c2 = Condition::isa(0.0, 0.0, 60.0, 2800.0);
    let p2 = solve(&d.propeller, &c2).unwrap();
    let bb2 = broadband(&d.propeller, &p2, &c2, obs);
    assert!(bb2.oaspl > bb.oaspl + 2.0, "{} {}", bb2.oaspl, bb.oaspl);

    // Closer observer is louder by about 20 log of the distance ratio.
    let near = broadband(&d.propeller, &p, &c, Observer { s: 15.0, ..obs });
    assert!((near.oaspl - bb.oaspl - 6.0).abs() < 1.0);

    // Blade count of an otherwise identical blade set doubles the energy.
    let mut p3 = d.propeller.clone();
    p3.blade.n_blades = 4;
    let b4 = broadband(&p3, &p, &c, obs);
    assert!((b4.oaspl - bb.oaspl - 3.0103).abs() < 1e-6);

    // Tripping changes the spectrum but stays finite.
    let un = broadband_with(
        &d.propeller,
        &p,
        &c,
        obs,
        &Options {
            trip: Trip::Untripped,
            n_psi: 12,
        },
    );
    assert!(un.oaspl.is_finite());

    // Energy sum with the tonal field.
    let t = tonal(&d.propeller, &p, &c, obs, 6, 128);
    let (tot, tot_a) = total_with_tonal(&t, &bb);
    assert!(tot >= t.oaspl.max(bb.oaspl) && tot <= t.oaspl.max(bb.oaspl) + 3.02);
    assert!(tot_a >= t.oaspl_a.max(bb.oaspl_a));
}
