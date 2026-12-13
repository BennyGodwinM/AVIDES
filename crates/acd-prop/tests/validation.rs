//! Validation of the BEMT against measured propeller data (UIUC Propeller Data Site, Vol. 1).
//! See `data/validation/README.md` for sources and the polar choice.
use acd_prop::bemt::{solve, Condition};
use acd_prop::blade::{Blade, Propeller, Station};
use acd_prop::polar::{ParametricPolar, Polar};

const IN: f64 = 0.0254;

/// Low-Reynolds-number thin cambered section for small model propellers (Re 3e4 to 1.5e5).
/// Choice follows UIUC low-Re airfoil measurements (Selig et al.) of thin cambered sections:
/// lift slope ~5.5/rad, zero-lift angle ~ -4 deg, cl_max ~1.1, cd_min ~0.02 near Re 1e5.
fn low_re_polar() -> Polar {
    polar_with(1.1, 5.5)
}

fn polar_with(cl_max: f64, a0: f64) -> Polar {
    Polar::Parametric(ParametricPolar {
        a0,
        alpha0_deg: -4.0,
        cl_max,
        cl_min: -0.6,
        cd0: 0.020,
        k: 0.02,
        cl_ref: 0.5,
        re_ref: 1.0e5,
        re_exp: -0.3,
        m_crit: 0.72,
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
