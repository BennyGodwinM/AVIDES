//! Validation of the BEMT against measured propeller data (UIUC Propeller Data Site, Vol. 1).
//! See `data/validation/README.md` for sources and the polar choice.
use acd_prop::bemt::{solve, Condition};
use acd_prop::blade::{Blade, Propeller, Station};
use acd_prop::envelope;
use acd_prop::polar::{ParametricPolar, Polar};

const IN: f64 = 0.0254;

/// The section of the small-propeller cases ([`ParametricPolar::small_prop`]).
fn low_re_polar() -> Polar {
    Polar::Parametric(ParametricPolar::small_prop())
}

fn polar_with(cl_max: f64, a0: f64) -> Polar {
    Polar::Parametric(ParametricPolar {
        a0,
        cl_max,
        ..ParametricPolar::small_prop()
    })
}

fn parse(text: &str) -> Vec<Vec<f64>> {
    text.lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split(',').map(|x| x.trim().parse().unwrap()).collect())
        .collect()
}

fn prop(geom: &str, diameter_in: f64, polar: Polar) -> Propeller {
    let r = diameter_in * IN / 2.0;
    let stations = parse(geom)
        .iter()
        .map(|g| Station {
            r: g[0] * r,
            chord: g[1] * r,
            beta_deg: g[2],
            t_c: 0.10,
        })
        .collect();
    Propeller {
        blade: Blade {
            n_blades: 2,
            radius: r,
            hub_radius: 0.15 * r,
            stations,
        },
        polar,
        pitch_offset_deg: 0.0,
        rotational_augmentation: true,
    }
}

struct Row {
    j: f64,
    ct_err: f64,
    cp_err: f64,
    eta_err: f64,
}

fn compare(name: &str, p: &Propeller, perf: &str, d_in: f64, rpm: f64, print: bool) -> Vec<Row> {
    let d = d_in * IN;
    if print {
        println!("\n{name} at {rpm} rpm");
        println!(
            "{:>6} {:>8} {:>8} {:>7} {:>8} {:>8} {:>7} {:>7} {:>7} {:>7}",
            "J",
            "CT_meas",
            "CT_bemt",
            "err%",
            "CP_meas",
            "CP_bemt",
            "err%",
            "eta_m",
            "eta_b",
            "err%"
        );
    }
    let mut rows = Vec::new();
    for row in parse(perf) {
        let (j, ct_m, cp_m, eta_m) = (row[0], row[1], row[2], row[3]);
        let v = j * (rpm / 60.0) * d;
        let c = Condition::isa(0.0, 0.0, v, rpm);
        let s = solve(p, &c).unwrap();
        let e = |a: f64, m: f64| 100.0 * (a - m) / m;
        let (ct_err, cp_err, eta_err) = (e(s.ct, ct_m), e(s.cp, cp_m), e(s.eta, eta_m));
        if print {
            println!(
                "{j:6.3} {ct_m:8.4} {:8.4} {ct_err:7.1} {cp_m:8.4} {:8.4} {cp_err:7.1} {eta_m:7.3} {:7.3} {eta_err:7.1}",
                s.ct, s.cp, s.eta
            );
        }
        rows.push(Row {
            j,
            ct_err,
            cp_err,
            eta_err,
        });
    }
    rows
}

/// Largest |error| of `f` over rows with `lo <= J <= hi`.
fn max_err(rows: &[Row], lo: f64, hi: f64, f: impl Fn(&Row) -> f64) -> f64 {
    rows.iter()
        .filter(|r| r.j >= lo && r.j <= hi)
        .map(|r| f(r).abs())
        .fold(0.0, f64::max)
}

/// Print CT/CP error bands for a polar variant, so the sensitivity to the section model is visible.
fn sensitivity(name: &str, geom: &str, perf: &str, d_in: f64, rpm: f64) {
    println!("\nsensitivity of {name} to cl_max / lift slope (max |err| % over J<=0.35, J>=0.5)");
    for (cl_max, a0) in [
        (1.1, 5.5),
        (1.4, 5.5),
        (1.4, std::f64::consts::TAU),
        (1.8, std::f64::consts::TAU),
    ] {
        let p = prop(geom, d_in, polar_with(cl_max, a0));
        let r = compare(name, &p, perf, d_in, rpm, false);
        println!(
            "  cl_max {cl_max} a0 {a0}: low J CT {:.0} CP {:.0}; high J CT {:.0} CP {:.0}",
            max_err(&r, 0.0, 0.35, |x| x.ct_err),
            max_err(&r, 0.0, 0.35, |x| x.cp_err),
            max_err(&r, 0.5, 9.0, |x| x.ct_err),
            max_err(&r, 0.5, 9.0, |x| x.cp_err)
        );
    }
}

const G10: &str = include_str!("../data/validation/apcsp_10x6_geom.csv");
const P10: &str = include_str!("../data/validation/apcsp_10x6_5021rpm.csv");
const G14: &str = include_str!("../data/validation/apcsp_14x13_geom.csv");
const P14: &str = include_str!("../data/validation/apcsp_14x13_2998rpm.csv");

#[test]
fn apc_sport_10x6() {
    let p = prop(G10, 10.0, low_re_polar());
    let r = compare("APC Sport 10x6", &p, P10, 10.0, 5021.0, true);
    sensitivity("APC Sport 10x6", G10, P10, 10.0, 5021.0);
    // Pitch/diameter 0.6: the blade is lightly loaded and unstalled over J >= 0.4.
    let (ct, cp) = (
        max_err(&r, 0.4, 0.6, |x| x.ct_err),
        max_err(&r, 0.4, 0.6, |x| x.cp_err),
    );
    let eta = max_err(&r, 0.0, 0.6, |x| x.eta_err);
    println!("10x6 J>=0.4: CT {ct:.1}% CP {cp:.1}%; eta (all J) {eta:.1}%");
    assert!(ct < 15.0, "CT {ct}");
    assert!(cp < 20.0, "CP {cp}");
    assert!(eta < 14.0, "eta {eta}");
    // Known limitation: thrust and power are under-predicted at low J (post-stall section model, rotor stall delay only partly captured).
    assert!(max_err(&r, 0.0, 0.2, |x| x.ct_err) < 15.0);
    assert!(r
        .iter()
        .filter(|x| x.j < 0.3)
        .all(|x| x.ct_err < 0.0 && x.cp_err < 0.0));
}

#[test]
fn apc_sport_14x13() {
    let p = prop(G14, 14.0, low_re_polar());
    let r = compare("APC Sport 14x13", &p, P14, 14.0, 2998.0, true);
    sensitivity("APC Sport 14x13", G14, P14, 14.0, 2998.0);
    // Pitch/diameter 0.93: stalled inboard at low J, so only the high-J half is asserted tightly.
    let (ct, cp) = (
        max_err(&r, 0.55, 0.7, |x| x.ct_err),
        max_err(&r, 0.55, 0.7, |x| x.cp_err),
    );
    let eta = max_err(&r, 0.4, 0.7, |x| x.eta_err);
    println!("14x13 J>=0.55: CT {ct:.1}% CP {cp:.1}%; eta (J>=0.4) {eta:.1}%");
    assert!(ct < 20.0, "CT {ct}");
    assert!(cp < 20.0, "CP {cp}");
    assert!(eta < 10.0, "eta {eta}");
    // Low J: large under-prediction is expected and bounded, not hidden.
    assert!(max_err(&r, 0.0, 0.3, |x| x.ct_err) < 25.0);
    assert!(r
        .iter()
        .filter(|x| x.j < 0.3)
        .all(|x| x.ct_err < 0.0 && x.cp_err < 0.0));
}

// NACA Report 640 (Hartman and Biermann 1938): full-scale 10 ft, 2-blade Clark Y propeller 5868-9
// tested in the NACA 20 ft tunnel. Data digitised from the report figures (see data/validation).
const G640: &str = include_str!("../data/validation/naca640_5868-9_geom.csv");
const P640: &str = include_str!("../data/validation/naca640_5868-9_perf.csv");

fn naca640_prop(polar: Polar) -> Propeller {
    let r = 5.0 * 0.3048; // 10 ft diameter
    let mut st: Vec<Station> = vec![];
    for line in G640.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let g = |i: usize| f[i].parse::<f64>().ok();
        if let (Some(x), Some(b), Some(beta)) = (g(0), g(1), g(3)) {
            st.push(Station {
                r: x * r,
                chord: 2.0 * b * r, // b/D times D
                beta_deg: beta,
                t_c: g(2).unwrap_or(0.5),
            });
        }
    }
    // The report's curves end at 0.2R and 0.95R: hold the root, taper the tip to 0.028 D.
    let first = st[0];
    st.insert(
        0,
        Station {
            r: 0.15 * r,
            ..first
        },
    );
    let last = *st.last().unwrap();
    st.push(Station {
        r,
        chord: 2.0 * 0.028 * r,
        beta_deg: last.beta_deg - 0.3,
        t_c: 0.08,
    });
    Propeller {
        blade: Blade {
            n_blades: 2,
            radius: r,
            hub_radius: 0.15 * r,
            stations: st,
        },
        polar,
        pitch_offset_deg: 0.0,
        rotational_augmentation: true,
    }
}

/// Rows (beta75, J, CT, CP, eta) measured vs BEMT at sea level; propeller speeds from report p. 3.
/// (beta75, J, CT_m, CT_b, CP_m, CP_b, eta_m, eta_b)
type Row640 = (f64, f64, f64, f64, f64, f64, f64, f64);

fn naca640_rows(polar: Polar) -> Vec<Row640> {
    let p = naca640_prop(polar);
    let rpm_for = |b: f64| match b as i32 {
        15 | 20 => 1200.0,
        25 | 30 => 1000.0,
        35 | 45 => 800.0,
        _ => 900.0,
    };
    let d = 10.0 * 0.3048;
    let mut out = vec![];
    for line in P640.lines().skip(1) {
        let f: Vec<f64> = line.split(',').filter_map(|x| x.parse().ok()).collect();
        if f.len() < 5 {
            continue;
        }
        let (b, j, ct, cp, eta) = (f[0], f[1], f[2], f[3], f[4]);
        let rpm = rpm_for(b);
        let c = Condition::isa(0.0, 0.0, j * (rpm / 60.0) * d, rpm);
        let s = solve(&p.with_pitch(b - 35.0), &c).unwrap();
        out.push((b, j, ct, s.ct, cp, s.cp, eta, s.eta));
    }
    out
}

#[test]
fn naca640_full_scale_clark_y() {
    let rows = naca640_rows(Polar::default());
    println!("\nNACA 640 5868-9 (default parametric section)");
    println!("beta75     J  CT_m  CT_b  err%  CP_m  CP_b  err%  eta_m eta_b");
    for r in &rows {
        println!(
            "{:>5} {:>5.2} {:.4} {:.4} {:>5.1} {:.4} {:.4} {:>5.1} {:.3} {:.3}",
            r.0,
            r.1,
            r.2,
            r.3,
            100.0 * (r.3 - r.2) / r.2,
            r.4,
            r.5,
            100.0 * (r.5 - r.4) / r.4,
            r.6,
            r.7
        );
    }
    // Peak efficiency (the number a propeller selection leans on) for every blade angle: the
    // measured peak is for a propeller ahead of a nacelle, so the isolated-blade BEMT is allowed to
    // be a little optimistic, but not far off.
    for b in [15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0] {
        let sel: Vec<_> = rows.iter().filter(|r| r.0 == b).collect();
        let m = sel.iter().map(|r| r.6).fold(0.0, f64::max);
        let c = sel.iter().map(|r| r.7).fold(0.0, f64::max);
        let tol = if b <= 35.0 { 0.03 } else { 0.07 };
        println!("peak eta at {b} deg: measured {m:.3}, BEMT {c:.3}");
        assert!((c - m).abs() / m < tol, "{b} deg: {m} vs {c}");
    }
    // Efficient region: measured eta >= 0.75 and thrust still above 25% of that curve's maximum
    // (the steep drop to zero thrust is not compared: the measured thrust there is the tunnel's
    // effective thrust, tension minus slipstream effects on the nacelle, which an isolated-blade
    // BEMT does not model, and it moves the zero-thrust J by 5 to 10%).
    let worst = rows
        .iter()
        .filter(|r| {
            let ct_max = rows
                .iter()
                .filter(|q| q.0 == r.0)
                .map(|q| q.2)
                .fold(0.0, f64::max);
            r.6 >= 0.75 && r.2 >= 0.25 * ct_max
        })
        .map(|r| (r.7 - r.6).abs() / r.6)
        .fold(0.0, f64::max);
    println!(
        "worst eta error in the efficient region: {:.1}%",
        100.0 * worst
    );
    assert!(worst < 0.15, "{worst}");
}

/// XFOIL (6.99) NACA 4412 polars at Re 6e4 to 1.2e6, Ncrit 9, run with `acd prop-polars`. The APC
/// Sport sections are thinner and less cambered, so this is an untuned proxy, not a fit: it checks
/// that measured-style low-Reynolds drag (CDmin 0.03 at Re 6e4) behaves as well as the tuned
/// parametric section above.
fn xfoil_set() -> Polar {
    let files = [
        include_str!("../data/airfoil/naca4412/polar_re60000.txt"),
        include_str!("../data/airfoil/naca4412/polar_re150000.txt"),
        include_str!("../data/airfoil/naca4412/polar_re300000.txt"),
        include_str!("../data/airfoil/naca4412/polar_re600000.txt"),
        include_str!("../data/airfoil/naca4412/polar_re1200000.txt"),
    ];
    let tables = files
        .iter()
        .map(|t| match Polar::from_xfoil_text(t).unwrap() {
            Polar::Table(t) => t,
            _ => unreachable!(),
        })
        .collect();
    let p = Polar::TableSet(tables);
    p.validate().unwrap();
    p
}

#[test]
fn xfoil_polar_set_on_apc_sport() {
    for (name, g, perf, d, rpm) in [
        ("10x6", G10, P10, 10.0, 5021.0),
        ("14x13", G14, P14, 14.0, 2998.0),
    ] {
        let p = prop(g, d, xfoil_set());
        let r = compare(name, &p, perf, d, rpm, true);
        let (lo_ct, lo_cp) = (
            max_err(&r, 0.0, 0.35, |x| x.ct_err),
            max_err(&r, 0.0, 0.35, |x| x.cp_err),
        );
        let (hi_ct, hi_cp) = (
            max_err(&r, 0.4, 0.7, |x| x.ct_err),
            max_err(&r, 0.4, 0.7, |x| x.cp_err),
        );
        println!("XFOIL set {name}: J<=0.35 CT {lo_ct:.0}% CP {lo_cp:.0}%; J 0.4-0.7 CT {hi_ct:.0}% CP {hi_cp:.0}%");
        assert!(
            lo_ct < 18.0 && lo_cp < 18.0,
            "{name} low J: CT {lo_ct} CP {lo_cp}"
        );
        assert!(
            hi_ct < 18.0 && hi_cp < 18.0,
            "{name} mid J: CT {hi_ct} CP {hi_cp}"
        );
    }
}

/// XFOIL Clark Y (UIUC coordinate database, clarky.dat) at Re 6e4 to 4e6, Ncrit 9, from
/// `acd prop-polars --dat clarky.dat`. Clark Y is the section of the NACA 640 propellers.
fn clarky_set() -> Polar {
    let files = [
        include_str!("../data/airfoil/clarky/polar_re60000.txt"),
        include_str!("../data/airfoil/clarky/polar_re150000.txt"),
        include_str!("../data/airfoil/clarky/polar_re300000.txt"),
        include_str!("../data/airfoil/clarky/polar_re600000.txt"),
        include_str!("../data/airfoil/clarky/polar_re1200000.txt"),
        include_str!("../data/airfoil/clarky/polar_re2500000.txt"),
        include_str!("../data/airfoil/clarky/polar_re4000000.txt"),
    ];
    let tables = files
        .iter()
        .map(|t| match Polar::from_xfoil_text(t).unwrap() {
            Polar::Table(t) => t,
            _ => unreachable!(),
        })
        .collect();
    let p = Polar::TableSet(tables);
    p.validate().unwrap();
    p
}

#[test]
fn naca640_with_xfoil_clark_y() {
    let rows = naca640_rows(clarky_set());
    println!("\nNACA 640 5868-9, XFOIL Clark Y set");
    for b in [15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0] {
        let sel: Vec<_> = rows.iter().filter(|r| r.0 == b).collect();
        let m = sel.iter().map(|r| r.6).fold(0.0, f64::max);
        let c = sel.iter().map(|r| r.7).fold(0.0, f64::max);
        let lowj = sel
            .iter()
            .take(3)
            .map(|r| (100.0 * (r.5 - r.4) / r.4, 100.0 * (r.3 - r.2) / r.2))
            .collect::<Vec<_>>();
        println!("{b} deg: peak eta {m:.3} vs {c:.3}; lowest-J (CP%, CT%) {lowj:.0?}");
        assert!((c - m).abs() / m < 0.08, "{b} deg peak eta {m} vs {c}");
        if b <= 20.0 {
            // Lightly loaded blade: the measured power at low J is reproduced to a few percent.
            assert!(lowj.iter().all(|x| x.0.abs() < 6.0), "{b} deg {lowj:?}");
        }
    }
    for (name, g, perf, d, rpm) in [
        ("10x6", G10, P10, 10.0, 5021.0),
        ("14x13", G14, P14, 14.0, 2998.0),
    ] {
        let p = prop(g, d, clarky_set());
        let r = compare(name, &p, perf, d, rpm, false);
        println!(
            "APC {name} Clark Y set: J<=0.35 CT {:.0}% CP {:.0}%; J 0.4-0.7 CT {:.0}% CP {:.0}%",
            max_err(&r, 0.0, 0.35, |x| x.ct_err),
            max_err(&r, 0.0, 0.35, |x| x.cp_err),
            max_err(&r, 0.4, 0.7, |x| x.ct_err),
            max_err(&r, 0.4, 0.7, |x| x.cp_err)
        );
    }
}

/// Static thrust and power (J = 0) against UIUC Propeller Data Site static tests, with and without
/// the Du-Selig rotational augmentation. Source files: apcsp_10x6_static_pg0802.txt and
/// apcsp_14x13_static_jb1048.txt (see data/validation/README.md).
fn static_rows(name: &str, geom: &str, stat: &str, d_in: f64) -> Vec<(f64, [f64; 4])> {
    let mut on = prop(geom, d_in, low_re_polar());
    on.rotational_augmentation = true;
    let mut off = on.clone();
    off.rotational_augmentation = false;
    println!("\n{name} static: rpm, CT_meas, CT_on, CT_off, CP_meas, CP_on, CP_off");
    let mut out = Vec::new();
    for r in parse(stat) {
        let (rpm, ct_m, cp_m) = (r[0], r[1], r[2]);
        let c = Condition::isa(0.0, 0.0, 0.0, rpm);
        let (a, b) = (solve(&on, &c).unwrap(), solve(&off, &c).unwrap());
        println!(
            "{rpm:6.0} {ct_m:7.4} {:7.4} {:7.4} {cp_m:7.4} {:7.4} {:7.4}",
            a.ct, b.ct, a.cp, b.cp
        );
        let e = |x: f64, m: f64| 100.0 * (x - m) / m;
        out.push((
            rpm,
            [e(a.ct, ct_m), e(b.ct, ct_m), e(a.cp, cp_m), e(b.cp, cp_m)],
        ));
    }
    out
}

#[test]
fn static_thrust_with_and_without_augmentation() {
    let a = static_rows(
        "APC Sport 10x6",
        G10,
        include_str!("../data/validation/apcsp_10x6_static.csv"),
        10.0,
    );
    let b = static_rows(
        "APC Sport 14x13",
        G14,
        include_str!("../data/validation/apcsp_14x13_static.csv"),
        14.0,
    );
    // The augmented static thrust is closer to the measurement than the unaugmented one on average
    // for each propeller and at nearly every rpm (at the lowest 10x6 rpm the unaugmented thrust
    // happens to be closer), and is within 22 percent. Static power is under-predicted either way
    // (the low-Reynolds-number section drag is the likely cause; see docs/propeller-validation.md),
    // so power is only bounded here.
    for rows in [&a, &b] {
        let mean = |i: usize| rows.iter().map(|(_, e)| e[i].abs()).sum::<f64>() / rows.len() as f64;
        assert!(
            mean(0) < mean(1),
            "mean CT error on {} off {}",
            mean(0),
            mean(1)
        );
        let closer = rows.iter().filter(|(_, e)| e[0].abs() < e[1].abs()).count();
        println!("augmentation closer at {closer} of {} rpm", rows.len());
        assert!(closer * 10 >= rows.len() * 9, "closer at only {closer} rpm");
        for (rpm, e) in rows {
            assert!(e[0].abs() < 22.0, "{rpm} rpm: CT error {}", e[0]);
            assert!(
                e[2] < 0.0 && e[2].abs() < 52.0,
                "{rpm} rpm: CP error {}",
                e[2]
            );
        }
    }
}

/// Static CT and CP over all 16 UIUC rpm with the XFOIL NACA 4412 polar set (Reynolds-number
/// dependent section data) instead of the generic parametric polar.
#[test]
fn static_thrust_and_power_with_xfoil_set() {
    let mut worst = [(0.0_f64, 0.0_f64); 2];
    for (k, (name, g, stat, d)) in [
        (
            "10x6",
            G10,
            include_str!("../data/validation/apcsp_10x6_static.csv"),
            10.0,
        ),
        (
            "14x13",
            G14,
            include_str!("../data/validation/apcsp_14x13_static.csv"),
            14.0,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let p = prop(g, d, xfoil_set());
        let (mut ct_e, mut cp_e) = (vec![], vec![]);
        for r in parse(stat) {
            let s = solve(&p, &Condition::isa(0.0, 0.0, 0.0, r[0])).unwrap();
            ct_e.push(100.0 * (s.ct / r[1] - 1.0));
            cp_e.push(100.0 * (s.cp / r[2] - 1.0));
        }
        let rng = |v: &[f64]| {
            (
                v.iter().cloned().fold(f64::MAX, f64::min),
                v.iter().cloned().fold(f64::MIN, f64::max),
            )
        };
        println!(
            "XFOIL set {name} static: CT {:?} CP {:?} percent",
            rng(&ct_e),
            rng(&cp_e)
        );
        worst[k] = (
            ct_e.iter().fold(0.0, |a: f64, x| a.max(x.abs())),
            cp_e.iter().fold(0.0, |a: f64, x| a.max(x.abs())),
        );
        assert!(
            cp_e.iter().all(|e| *e < 0.0),
            "{name}: static power should stay low"
        );
    }
    // 10x6: thrust within 25 percent (high at the lowest rpm), power within 15 percent low.
    // 14x13: thrust within 27 percent high, power still 27 to 31 percent low (the remaining gap is
    // not section drag, see docs/propeller-validation.md).
    assert!(
        worst[0].0 < 25.0 && worst[0].1 < 15.0,
        "10x6 {:?}",
        worst[0]
    );
    assert!(
        worst[1].0 < 27.0 && worst[1].1 < 35.0,
        "14x13 {:?}",
        worst[1]
    );
}

/// Every measured point of every case lies inside the envelope that the app warns against, and the
/// Reynolds and tip Mach limits are close to what the cases reach (they are not padded).
#[test]
fn envelope_is_what_the_cases_cover() {
    let mut seen = [[f64::MAX, 0.0, f64::MAX, 0.0]; 2];
    let mut check = |k: usize, p: &Propeller, v: f64, rpm: f64| {
        let s = solve(p, &Condition::isa(0.0, 0.0, v, rpm)).unwrap();
        let r = p.blade.radius;
        let c = envelope::covering(&s, r);
        let re = envelope::re75(&s, r);
        assert!(
            c.is_some_and(|c| std::ptr::eq(c, &envelope::CASES[k])),
            "case {k}: Re {re:.3e} M {:.3} J {:.3}",
            s.tip_mach,
            s.j
        );
        let a = &mut seen[k];
        *a = [
            a[0].min(re),
            a[1].max(re),
            a[2].min(s.tip_mach),
            a[3].max(s.tip_mach),
        ];
    };
    for (g, perf, stat, d, rpm) in [
        (
            G10,
            P10,
            include_str!("../data/validation/apcsp_10x6_static.csv"),
            10.0,
            5021.0,
        ),
        (
            G14,
            P14,
            include_str!("../data/validation/apcsp_14x13_static.csv"),
            14.0,
            2998.0,
        ),
    ] {
        let p = prop(g, d, low_re_polar());
        for r in parse(perf) {
            check(0, &p, r[0] * rpm / 60.0 * d * IN, rpm);
        }
        for r in parse(stat) {
            check(0, &p, 0.0, r[0]);
        }
    }
    let p = naca640_prop(Polar::default());
    for line in P640.lines().skip(1) {
        let f: Vec<f64> = line.split(',').filter_map(|x| x.parse().ok()).collect();
        if f.len() < 5 {
            continue;
        }
        let rpm = match f[0] as i32 {
            15 | 20 => 1200.0,
            25 | 30 => 1000.0,
            35 | 45 => 800.0,
            _ => 900.0,
        };
        check(
            1,
            &p.with_pitch(f[0] - 35.0),
            f[1] * rpm / 60.0 * 3.048,
            rpm,
        );
    }
    for (c, a) in envelope::CASES.iter().zip(seen) {
        for (bound, got) in [c.re75.0, c.re75.1, c.tip_mach.0, c.tip_mach.1]
            .iter()
            .zip(a)
        {
            assert!(
                (bound - got).abs() / got < 0.06,
                "{}: {bound} vs {got}",
                c.name
            );
        }
    }
}

#[test]
fn outside_the_envelope_warns() {
    let p = prop(G10, 10.0, low_re_polar());
    let inside = solve(&p, &Condition::isa(0.0, 0.0, 10.0, 5021.0)).unwrap();
    let fast = solve(&p, &Condition::isa(0.0, 0.0, 10.0, 15000.0)).unwrap();
    let r = p.blade.radius;
    assert!(envelope::warnings(2, r, &[("a", &inside)]).is_empty());
    let w = envelope::warnings(3, r, &[("fast", &fast)]);
    assert_eq!(w.len(), 2, "{w:?}");
    assert!(w[0].contains("3 blades") && w[1].contains("fast (Re "));
}
