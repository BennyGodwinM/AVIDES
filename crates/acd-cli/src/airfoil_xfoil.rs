//! `acd airfoil compare`: the screening model next to XFOIL, run through the `acd-tools` XFOIL hook.
//!
//! This compares our model with another model. XFOIL is itself not an experiment, so agreement here
//! is not validation. XFOIL (GPL-2+, Drela and Youngren) is only ever run as a separate program.
use acd_airfoil::geometry::naca;
use acd_airfoil::model::{analyse, cd_at_cl, Conditions};
use acd_tools::settings::AirfoilOptions;
use acd_tools::tools::xfoil::{parse_polar, PolarPoint};
use acd_tools::{AircraftModel, ModelInputs, ToolId, ToolSettings};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The two drag-comparison lift coefficients.
pub const CD_CLS: [f64; 2] = [0.2, 0.5];

#[derive(Clone, Debug, PartialEq)]
pub struct Quantities {
    pub alpha_l0_deg: f64,
    pub cl_alpha_per_deg: f64,
    pub cm_ac: f64,
    pub cd_at: [Option<f64>; 2],
    pub cl_max: f64,
}

#[derive(Clone, Debug)]
pub struct CompareRow {
    pub naca: String,
    pub re: f64,
    pub model: Quantities,
    pub xfoil: Quantities,
    /// The XFOIL sweep ended before the lift peaked, so its `cl_max` is a lower bound.
    pub xfoil_stall_not_reached: bool,
}

/// Linear interpolation of `cd` at `cl` on the rising branch (points up to the lift peak).
pub fn cd_at_cl_polar(pts: &[PolarPoint], cl: f64) -> Option<f64> {
    let peak = pts
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.cl.total_cmp(&b.1.cl))?
        .0;
    pts[..=peak]
        .windows(2)
        .find(|w| w[0].cl <= cl && w[1].cl >= cl && w[1].cl > w[0].cl)
        .map(|w| w[0].cd + (w[1].cd - w[0].cd) * (cl - w[0].cl) / (w[1].cl - w[0].cl))
}

/// Our model's numbers for a NACA section.
pub fn model_quantities(code: &str, re: f64, x_tr: f64) -> Result<Quantities, String> {
    let af = naca(code, 160, true).map_err(|e| e.to_string())?;
    let a = analyse(
        &af,
        &Conditions {
            reynolds: re,
            x_transition: x_tr,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(Quantities {
        alpha_l0_deg: a.alpha_l0_deg,
        cl_alpha_per_deg: a.cl_alpha,
        cm_ac: a.cm_ac,
        cd_at: [Some(cd_at_cl(&a, CD_CLS[0])), Some(cd_at_cl(&a, CD_CLS[1]))],
        cl_max: a.cl_max,
    })
}

/// Run XFOIL through the tool hook for one section and Reynolds number.
pub fn run_xfoil(
    code: &str,
    re: f64,
    exe: Option<&Path>,
    work_root: Option<&Path>,
) -> Result<(Quantities, bool, PathBuf), String> {
    let mut m = AircraftModel::new("airfoil", 16.0, 1200.0, &ModelInputs::default())
        .map_err(|e| e.to_string())?;
    m.airfoil_naca = code.to_string();
    // Speed 0 so the XFOIL deck has no Mach command: the screening model is incompressible.
    m.speed_ms = 0.0;
    let mut s = ToolSettings {
        airfoil: AirfoilOptions {
            reynolds: re,
            mach: 0.0,
            alpha_start_deg: -4.0,
            alpha_end_deg: 20.0,
            alpha_step_deg: 1.0,
            ..AirfoilOptions::default()
        },
        work_root: work_root.map(Path::to_path_buf),
        ..ToolSettings::default()
    };
    s.config_mut(ToolId::Xfoil).path = exe.map(Path::to_path_buf);
    let cancel = AtomicBool::new(false);
    let r = acd_tools::run_blocking(ToolId::Xfoil, &m, &s, &cancel, |_| {})
        .map_err(|e| format!("XFOIL, NACA {code}, Re {re:.2e}: {e}"))?;
    let polar_path = r
        .artifacts
        .first()
        .cloned()
        .ok_or("XFOIL returned no polar file")?;
    let text = std::fs::read_to_string(&polar_path).map_err(|e| e.to_string())?;
    let pts = parse_polar(&text);
    let get = |k: &str| {
        r.extra
            .get(k)
            .copied()
            .ok_or_else(|| format!("XFOIL result lacks {k}"))
    };
    let q = Quantities {
        alpha_l0_deg: get("alpha_zero_lift_deg")?,
        cl_alpha_per_deg: get("cl_alpha_per_deg")?,
        cm_ac: get("cm_zero_lift")?,
        cd_at: [
            cd_at_cl_polar(&pts, CD_CLS[0]),
            cd_at_cl_polar(&pts, CD_CLS[1]),
        ],
        cl_max: get("cl_max")?,
    };
    let not_reached = r.notes.iter().any(|n| n.contains("CL_max is the highest"));
    Ok((q, not_reached, polar_path))
}

pub fn compare(
    codes: &[String],
    res: &[f64],
    x_tr: f64,
    exe: Option<&Path>,
    work_root: Option<&Path>,
) -> Result<Vec<CompareRow>, String> {
    let mut rows = vec![];
    for code in codes {
        for &re in res {
            let model = model_quantities(code, re, x_tr)?;
            let (xfoil, nr, _) = run_xfoil(code, re, exe, work_root)?;
            rows.push(CompareRow {
                naca: code.clone(),
                re,
                model,
                xfoil,
                xfoil_stall_not_reached: nr,
            });
        }
    }
    Ok(rows)
}

fn opt(v: Option<f64>, prec: usize) -> String {
    v.map_or("n/a".to_string(), |x| format!("{x:.prec$}"))
}

pub fn table(rows: &[CompareRow]) -> String {
    let mut s = format!(
        "{:<7} {:>8} {:<7} {:>9} {:>10} {:>8} {:>10} {:>10} {:>8}\n",
        "NACA", "Re", "", "alpha_L0", "cl_alpha", "cm_ac", "cd@0.2", "cd@0.5", "cl_max"
    );
    for r in rows {
        for (who, q) in [("model", &r.model), ("XFOIL", &r.xfoil)] {
            let star = if who == "XFOIL" && r.xfoil_stall_not_reached {
                "*"
            } else {
                ""
            };
            s += &format!(
                "{:<7} {:>8.1e} {:<7} {:>9.2} {:>10.4} {:>8.4} {:>10} {:>10} {:>8}\n",
                r.naca,
                r.re,
                who,
                q.alpha_l0_deg,
                q.cl_alpha_per_deg,
                q.cm_ac,
                opt(q.cd_at[0], 5),
                opt(q.cd_at[1], 5),
                format!("{:.2}{star}", q.cl_max),
            );
        }
    }
    if rows.iter().any(|r| r.xfoil_stall_not_reached) {
        s += "* XFOIL's sweep ended before the lift peaked: cl_max is a lower bound.\n";
    }
    s
}

pub fn csv(rows: &[CompareRow]) -> String {
    let mut s = String::from(
        "naca,re,source,alpha_l0_deg,cl_alpha_per_deg,cm_ac,cd_at_cl_0.2,cd_at_cl_0.5,cl_max,cl_max_is_lower_bound\n",
    );
    for r in rows {
        for (who, q, lb) in [
            ("screening_model", &r.model, false),
            ("xfoil", &r.xfoil, r.xfoil_stall_not_reached),
        ] {
            s += &format!(
                "{},{:.0},{who},{:.4},{:.5},{:.5},{},{},{:.4},{lb}\n",
                r.naca,
                r.re,
                q.alpha_l0_deg,
                q.cl_alpha_per_deg,
                q.cm_ac,
                opt(q.cd_at[0], 6),
                opt(q.cd_at[1], 6),
                q.cl_max
            );
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLAR: &str = include_str!("../../acd-tools/tests/golden/xfoil_polar.txt");

    #[test]
    fn cd_interpolates_on_rising_branch() {
        let p = parse_polar(POLAR);
        let cd = cd_at_cl_polar(&p, 0.5).unwrap();
        let (lo, hi) = p
            .windows(2)
            .find(|w| w[0].cl <= 0.5 && w[1].cl >= 0.5)
            .map(|w| (w[0].cd, w[1].cd))
            .unwrap();
        assert!(cd >= lo.min(hi) && cd <= lo.max(hi));
        assert!(cd_at_cl_polar(&p, 5.0).is_none());
    }

    #[test]
    fn model_numbers_are_sane() {
        let q = model_quantities("2412", 6.0e6, 0.35).unwrap();
        assert!((q.alpha_l0_deg + 2.15).abs() < 0.3);
        assert!(q.cd_at[1].unwrap() > q.cd_at[0].unwrap() - 1e-3);
    }

    #[test]
    fn table_and_csv_have_both_sources() {
        let q = model_quantities("0012", 3.0e6, 0.35).unwrap();
        let row = CompareRow {
            naca: "0012".into(),
            re: 3.0e6,
            model: q.clone(),
            xfoil: Quantities {
                cd_at: [None, Some(0.0071)],
                ..q
            },
            xfoil_stall_not_reached: true,
        };
        let t = table(std::slice::from_ref(&row));
        assert!(t.contains("model") && t.contains("XFOIL") && t.contains("n/a"));
        assert!(t.contains("lower bound"));
        let c = csv(&[row]);
        assert_eq!(c.lines().count(), 3);
        assert!(c.contains("screening_model") && c.contains(",xfoil,"));
    }

    /// A fake XFOIL (shell script) that writes the recorded real polar: exercises the whole hook.
    #[cfg(unix)]
    #[test]
    fn runs_through_a_fake_xfoil() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("acd-fake-xfoil-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let golden = dir.join("golden.txt");
        std::fs::write(&golden, POLAR).unwrap();
        let exe = dir.join("xfoil");
        std::fs::write(
            &exe,
            format!(
                "#!/bin/sh\ncat > /dev/null\ncp '{}' polar.txt\n",
                golden.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let rows = compare(&["2412".into()], &[3.0e6], 0.35, Some(&exe), Some(&dir)).unwrap();
        assert_eq!(rows.len(), 1);
        let x = &rows[0].xfoil;
        assert!((x.alpha_l0_deg + 2.1).abs() < 0.4, "{x:?}");
        assert!(x.cd_at[0].is_some() && x.cl_max > 1.6);
        assert!(rows[0].xfoil_stall_not_reached);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Real XFOIL (skipped unless `xfoil` is on PATH; the `tool smoke` workflow builds it from the
    /// MIT-licensed source and runs this). Bounds are looser than the numbers in docs/airfoil.md
    /// (alpha_L0 and cm_ac about 0.1 deg and 0.003, cl_alpha 3 percent, cl_max 9 to 11 percent low,
    /// cd -3 to +42 percent) so a regression in either model fails but run-to-run drift does not.
    #[test]
    fn real_xfoil_agrees_with_the_screening_model() {
        let on_path = acd_tools::tool::find_executable(
            &["xfoil", "xfoil.exe"],
            None,
            &acd_tools::tool::path_dirs(),
        )
        .1
        .is_some();
        if !on_path {
            eprintln!("xfoil not on PATH: skipped");
            return;
        }
        let rows = compare(
            &["0012".into(), "2412".into(), "23012".into()],
            &[3.0e6, 6.0e6],
            0.35,
            None,
            None,
        )
        .unwrap();
        assert_eq!(rows.len(), 6);
        for r in &rows {
            let (m, x) = (&r.model, &r.xfoil);
            let tag = format!("NACA {} Re {:.0e}", r.naca, r.re);
            assert!(
                (m.alpha_l0_deg - x.alpha_l0_deg).abs() < 0.3,
                "{tag}: {m:?} {x:?}"
            );
            assert!((m.cm_ac - x.cm_ac).abs() < 0.01, "{tag}: {m:?} {x:?}");
            assert!(
                (m.cl_alpha_per_deg / x.cl_alpha_per_deg - 1.0).abs() < 0.06,
                "{tag}: {m:?} {x:?}"
            );
            assert!(
                m.cl_max < x.cl_max * 1.05 && m.cl_max > x.cl_max * 0.8,
                "{tag}: {m:?} {x:?}"
            );
            for k in 0..2 {
                if let (Some(a), Some(b)) = (m.cd_at[k], x.cd_at[k]) {
                    assert!(a / b > 0.85 && a / b < 1.6, "{tag} cd[{k}]: {a} vs {b}");
                }
            }
        }
    }

    #[test]
    fn missing_xfoil_is_a_clear_error() {
        let e = compare(
            &["2412".into()],
            &[3.0e6],
            0.35,
            Some(Path::new("/nonexistent/xfoil")),
            None,
        )
        .unwrap_err();
        assert!(e.contains("XFOIL"), "{e}");
    }
}
