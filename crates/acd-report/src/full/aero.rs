//! Vortex-lattice and section-polar figures computed from the sized outer mold line:
//! `acd-vlm` on the OML lifting surfaces, `acd-airfoil` (panel method) on the wing sections.

use super::model::{Figure, Series};
use acd_oml::design::Design;
use acd_oml::model::SurfaceRole;
use acd_vlm::{solve, stability, Condition, Section as VSec, Surface as VSurf};

/// Caption, header, rows and note of a table.
pub(super) type TableSpec = (String, Vec<String>, Vec<Vec<String>>, String);

pub(super) struct Out {
    pub figures: Vec<Figure>,
    pub tables: Vec<TableSpec>,
}

fn s(name: &str, pts: Vec<(f64, f64)>) -> Series {
    Series {
        name: name.into(),
        pts,
        ..Default::default()
    }
}

fn dashed(name: &str, pts: Vec<(f64, f64)>) -> Series {
    Series {
        name: name.into(),
        pts,
        dashed: true,
        ..Default::default()
    }
}

fn lattice(d: &Design) -> Vec<VSurf> {
    let af = &d.airframe;
    let mut out = Vec::new();
    for sf in &af.surfaces {
        if sf.sections.len() < 2 || sf.cant_deg.abs() > 1e-9 || sf.yaw_deg != 0.0 {
            continue;
        }
        let sections: Vec<VSec> = sf
            .sections
            .iter()
            .map(|c| VSec {
                xle: sf.root_le[0] + c.x_le,
                y: c.y,
                z: if sf.vertical {
                    sf.root_le[2]
                } else {
                    sf.root_le[2] + c.z
                },
                chord: c.chord,
                twist_deg: c.twist + sf.incidence_deg,
            })
            .collect();
        out.push(VSurf {
            name: sf.name.clone(),
            sections,
            symmetric: sf.symmetric && !sf.vertical,
            vertical: sf.vertical,
            n_chord: 6,
            n_span: 14,
        });
    }
    out
}

/// Vortex-lattice sweep, span loading and derivatives on the OML. `cl_design` is the lift
/// coefficient at which the span loading is reported.
pub(super) fn vlm(d: &Design, cl_design: f64, si: bool) -> Option<Out> {
    let (lk, lu) = if si { (1.0, "m") } else { (3.280_84, "ft") };
    let af = &d.airframe;
    let wing = af.surface(SurfaceRole::Wing)?;
    let surfs = lattice(d);
    if surfs.is_empty() {
        return None;
    }
    let st = &d.report.stability;
    let x_cg = d
        .report
        .cg_cases
        .iter()
        .find(|c| c.name.starts_with("Takeoff"))
        .or(d.report.cg_cases.first())
        .map(|c| c.x_cg)
        .unwrap_or(st.x_cg_aft);
    let mut cond = Condition {
        alpha_deg: 0.0,
        sref: wing.area(),
        cref: st.mac,
        bref: wing.span(),
        xref: [x_cg, 0.0, 0.0],
    };
    let alphas: Vec<f64> = (-4..=14).step_by(2).map(|a| a as f64).collect();
    let mut cl = vec![];
    let mut cdi = vec![];
    let mut cm = vec![];
    let mut per: Vec<Vec<(f64, f64)>> = vec![vec![]; surfs.len()];
    for &a in &alphas {
        cond.alpha_deg = a;
        let r = solve(&surfs, &cond).ok()?;
        cl.push((a, r.cl));
        cdi.push((r.cl, r.cdi));
        cm.push((a, r.cm));
        for (i, sr) in r.surfaces.iter().enumerate() {
            if i < per.len() {
                per[i].push((a, sr.cl));
            }
        }
    }
    let mut figures = vec![];
    let mut lift = Figure {
        caption: "Vortex-lattice lift curve of the sized lifting surfaces (inviscid)".into(),
        x_label: "Angle of attack (deg)".into(),
        y_label: "CL (reference: wing area)".into(),
        series: vec![s("Total", cl.clone())],
        ..Default::default()
    };
    for (i, p) in per.into_iter().enumerate() {
        lift.series
            .push(dashed(&format!("{} alone", surfs[i].name), p));
    }
    figures.push(lift);
    figures.push(Figure {
        caption: "Induced-drag polar from the vortex lattice".into(),
        x_label: "CL".into(),
        y_label: "CDi".into(),
        series: vec![s("CDi", cdi)],
        ..Default::default()
    });
    figures.push(Figure {
        caption: format!(
            "Pitching moment about the CG (x = {:.2} {lu}) from the vortex lattice",
            x_cg * lk
        ),
        x_label: "Angle of attack (deg)".into(),
        y_label: "Cm".into(),
        series: vec![s("Cm", cm)],
        ..Default::default()
    });
    // Alpha for the design lift coefficient (linear in the sweep).
    let slope = (cl[cl.len() - 1].1 - cl[0].1) / (cl[cl.len() - 1].0 - cl[0].0);
    let a_des = (cl_design - cl[0].1) / slope + cl[0].0;
    cond.alpha_deg = a_des;
    let r = solve(&surfs, &cond).ok()?;
    let b = wing.span();
    let mut strips: Vec<(f64, f64, f64)> = r
        .strips
        .iter()
        .filter(|t| t.surface == 0)
        .map(|t| (t.station, t.cl, t.cl * t.chord / st.mac))
        .collect();
    strips.sort_by(|a, c| a.0.total_cmp(&c.0));
    if !strips.is_empty() {
        let k = 4.0 * wing.area() * r.cl / (std::f64::consts::PI * b * st.mac);
        let ell: Vec<(f64, f64)> = (0..=60)
            .map(|i| {
                let y = -b / 2.0 + b * i as f64 / 60.0;
                (y * lk, k * (1.0 - (2.0 * y / b).powi(2)).max(0.0).sqrt())
            })
            .collect();
        figures.push(Figure {
            caption: format!(
                "Wing span loading at CL = {:.2} (alpha = {:.1} deg): section lift coefficient and lift per unit span against the elliptic distribution",
                r.cl, a_des
            ),
            x_label: format!("Span station y ({lu})"),
            y_label: "cl, and cl c / MAC".into(),
            series: vec![
                s("Section cl", strips.iter().map(|t| (t.0 * lk, t.1)).collect()),
                s("cl c / MAC", strips.iter().map(|t| (t.0 * lk, t.2)).collect()),
                dashed("Elliptic cl c / MAC (same lift)", ell),
            ],
            ..Default::default()
        });
    }
    let sb = stability(&surfs, &cond).ok();
    let mut rows = vec![
        vec![
            "Angle of attack for the design CL".into(),
            format!("{a_des:.2}"),
            "deg".into(),
        ],
        vec!["CL".into(), format!("{:.4}", r.cl), "-".into()],
        vec![
            "Induced drag CDi".into(),
            format!("{:.5}", r.cdi),
            "-".into(),
        ],
        vec![
            "Span efficiency e".into(),
            format!("{:.3}", r.span_efficiency),
            "-".into(),
        ],
        vec![
            "Pitching moment Cm about the CG".into(),
            format!("{:.4}", r.cm),
            "-".into(),
        ],
        vec!["Panels".into(), format!("{}", r.panels), "-".into()],
    ];
    if let Some(sb) = sb {
        rows.push(vec![
            "CL alpha".into(),
            format!("{:.3}", sb.cl_alpha),
            "1/rad".into(),
        ]);
        rows.push(vec![
            "Cm alpha about the CG".into(),
            format!("{:.3}", sb.cm_alpha),
            "1/rad".into(),
        ]);
        rows.push(vec![
            "Neutral point x".into(),
            format!("{:.3}", sb.x_np * lk),
            lu.into(),
        ]);
        rows.push(vec![
            "Static margin".into(),
            format!("{:.1}", sb.static_margin * 100.0),
            "% MAC".into(),
        ]);
    }
    let tables = vec![(
        "Vortex-lattice results at the design lift coefficient".to_string(),
        vec![
            "Quantity".to_string(),
            "Value".to_string(),
            "Unit".to_string(),
        ],
        rows,
        "Inviscid lattice of the lifting surfaces only (no fuselage or nacelle interference)."
            .to_string(),
    )];
    Some(Out { figures, tables })
}

/// Panel-method section polars for the wing root and tip sections at Reynolds number `re`.
pub(super) fn airfoil(d: &Design, re: f64) -> Option<Out> {
    use acd_airfoil::geometry::naca4_params;
    use acd_airfoil::model::{polar, Conditions, ACCURACY};
    let wing = d.airframe.surface(SurfaceRole::Wing)?;
    let secs = [
        ("root", wing.sections.first()?),
        ("tip", wing.sections.last()?),
    ];
    let alphas: Vec<f64> = (-8..=16).map(|a| a as f64).collect();
    let cond = Conditions {
        reynolds: re,
        ..Default::default()
    };
    let mut fig_cl = vec![];
    let mut fig_cd = vec![];
    let mut fig_cm = vec![];
    let mut fig_ld = vec![];
    let mut rows = vec![];
    for (name, sc) in secs {
        let m = sc.camber.clamp(0.0, 0.12);
        let p = if sc.camber_pos < 0.1 {
            0.4
        } else {
            sc.camber_pos.min(0.9)
        };
        let t = sc.tc.clamp(0.01, 0.4);
        let af = naca4_params(m, p, t, 100, true).ok()?;
        let (a, rows_p) = polar(&af, &cond, &alphas).ok()?;
        let label = format!("{name}, t/c {:.3}", t);
        fig_cl.push(s(
            &label,
            rows_p.iter().map(|r| (r.alpha_deg, r.cl)).collect(),
        ));
        fig_cd.push(s(&label, rows_p.iter().map(|r| (r.cd, r.cl)).collect()));
        fig_cm.push(s(
            &label,
            rows_p.iter().map(|r| (r.alpha_deg, r.cm_c4)).collect(),
        ));
        fig_ld.push(s(
            &label,
            rows_p.iter().map(|r| (r.alpha_deg, r.cl / r.cd)).collect(),
        ));
        rows.push(vec![
            name.to_string(),
            format!("{:.3}", t),
            format!("{:.3}", a.alpha_l0_deg),
            format!("{:.4}", a.cl_alpha),
            format!("{:.3}", a.cl0),
            format!("{:.4}", a.cm_ac),
            format!("{:.5}", a.cd0),
            format!("{:.2}", a.cl_max),
            format!("{:.1}", a.alpha_stall_deg),
        ]);
    }
    let note = format!("Reynolds number {re:.2e}. {ACCURACY}");
    let fig = |caption: &str, x: &str, y: &str, series: Vec<Series>| Figure {
        caption: format!("{caption} (panel method with viscous corrections, Re = {re:.1e})"),
        x_label: x.into(),
        y_label: y.into(),
        series,
        ..Default::default()
    };
    let figures = vec![
        fig(
            "Wing section lift curve",
            "Angle of attack (deg)",
            "cl",
            fig_cl,
        ),
        fig("Wing section drag polar", "cd", "cl", fig_cd),
        fig(
            "Wing section pitching moment about the quarter chord",
            "Angle of attack (deg)",
            "cm",
            fig_cm,
        ),
        fig(
            "Wing section lift-to-drag ratio",
            "Angle of attack (deg)",
            "cl/cd",
            fig_ld,
        ),
    ];
    let tables = vec![(
        "Wing section characteristics (panel method)".to_string(),
        [
            "Section",
            "t/c",
            "alpha L0 (deg)",
            "cl alpha (1/deg)",
            "cl0",
            "cm ac",
            "cd0",
            "cl max",
            "Stall (deg)",
        ]
        .iter()
        .map(|x| x.to_string())
        .collect(),
        rows,
        note,
    )];
    Some(Out { figures, tables })
}
