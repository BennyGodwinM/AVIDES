use acd_prop::polar::{ParametricPolar, Polar, TablePolar};

fn table_from(p: &ParametricPolar, from: f64, to: f64) -> Polar {
    let mut t = TablePolar {
        alpha_deg: vec![],
        cl: vec![],
        cd: vec![],
        re_ref: 0.0,
    };
    let n = 60;
    for i in 0..=n {
        let a = from + (to - from) * i as f64 / n as f64;
        let (cl, cd) = p.eval(a.to_radians(), 0.0, 0.0);
        t.alpha_deg.push(a);
        t.cl.push(cl);
        t.cd.push(cd);
    }
    Polar::Table(t)
}

#[test]
fn post_stall_is_continuous_and_bounded() {
    let p = Polar::default();
    let mut prev = p.eval((-180.0f64).to_radians(), 1e5, 0.1);
    for i in -179..=180 {
        let cur = p.eval((i as f64).to_radians(), 1e5, 0.1);
        assert!(
            (cur.0 - prev.0).abs() < 0.35 && (cur.1 - prev.1).abs() < 0.35,
            "jump at {i}"
        );
        assert!(
            cur.0.abs() < 1.7 && cur.1 >= 0.0 && cur.1 < 1.6,
            "range at {i}: {cur:?}"
        );
        prev = cur;
    }
    // Flat-plate-like peak drag near 90 degrees, lift near zero there.
    let (cl90, cd90) = p.eval(std::f64::consts::FRAC_PI_2, 1e5, 0.1);
    assert!(cl90.abs() < 0.1 && cd90 > 1.0);
}

#[test]
fn table_extends_like_parametric_past_stall() {
    let pp = ParametricPolar::default();
    // Table with attached data only (-8 to 14 deg, past the stall of this section).
    let t = table_from(&pp, -8.0, 14.0);
    let p = Polar::Parametric(pp);
    for a in [-6.0_f64, 0.0, 6.0, 10.0] {
        let (c1, d1) = p.eval(a.to_radians(), 0.0, 0.0);
        let (c2, d2) = t.eval(a.to_radians(), 0.0, 0.0);
        assert!(
            (c1 - c2).abs() < 0.03 && (d1 - d2).abs() < 0.004,
            "attached {a}"
        );
    }
    for a in [30.0_f64, 60.0, 90.0, 140.0, -45.0] {
        let (c2, d2) = t.eval(a.to_radians(), 0.0, 0.0);
        assert!(
            c2.abs() < 1.5 && d2 > 0.0 && d2 < 1.6,
            "post-stall {a}: {c2} {d2}"
        );
    }
    let (_, d90) = t.eval(std::f64::consts::FRAC_PI_2, 0.0, 0.0);
    assert!(d90 > 1.0);
}

#[test]
fn table_set_blends_in_log_reynolds() {
    use acd_prop::polar::{Polar, TablePolar};
    let mk = |re: f64, cd: f64| TablePolar {
        alpha_deg: vec![-4.0, 0.0, 4.0, 8.0],
        cl: vec![-0.2, 0.3, 0.8, 1.2],
        cd: vec![cd; 4],
        re_ref: re,
    };
    let set = Polar::TableSet(vec![mk(1.0e6, 0.006), mk(1.0e5, 0.012)]);
    set.validate().unwrap();
    let a = 2.0_f64.to_radians();
    // At each table's own Reynolds number the table is reproduced.
    assert!((set.eval(a, 1.0e5, 0.0).1 - 0.012).abs() < 1e-9);
    assert!((set.eval(a, 1.0e6, 0.0).1 - 0.006).abs() < 1e-9);
    // Halfway in log Re (3.16e5): each table is scaled to that Reynolds number by (Re/re_ref)^-0.2,
    // then the two are averaged.
    let re = (1.0e5_f64 * 1.0e6).sqrt();
    let mid = set.eval(a, re, 0.0).1;
    let want = 0.5 * (0.012 * (re / 1.0e5).powf(-0.2) + 0.006 * (re / 1.0e6).powf(-0.2));
    assert!((mid - want).abs() < 1e-9, "{mid} vs {want}");
    // Lift does not depend on Re in this data; outside the range drag follows the -0.2 law.
    let lo = set.eval(a, 2.0e4, 0.0).1;
    assert!((lo - 0.012 * (2.0e4_f64 / 1.0e5).powf(-0.2)).abs() < 1e-9);
    assert!((set.cd_min() - 0.006).abs() < 1e-12);
}
