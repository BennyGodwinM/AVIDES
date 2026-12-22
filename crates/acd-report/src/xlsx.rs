//! Excel workbook: inputs, constraint curves (with an embedded diagram chart), design
//! point, weight buildup (with stacked bar), mission, surface grid and optional Pareto.

use crate::view::*;
use crate::ReportError;
use rust_xlsxwriter::{
    Chart, ChartMarker, ChartMarkerType, ChartType, DocProperties, ExcelDateTime, Format,
    FormatAlign, FormatBorder, Formula, Workbook, Worksheet,
};

struct Fmts {
    head: Format,
    title: Format,
    int: Format,
    dec1: Format,
    dec3: Format,
    dec4: Format,
    pct: Format,
    bold: Format,
}

fn fmts() -> Fmts {
    Fmts {
        head: Format::new()
            .set_bold()
            .set_font_color(0xFFFFFF)
            .set_background_color(0x1F3A5F)
            .set_border(FormatBorder::Thin)
            .set_align(FormatAlign::Center),
        title: Format::new().set_bold().set_font_size(14.0),
        int: Format::new().set_num_format("#,##0"),
        dec1: Format::new().set_num_format("#,##0.0"),
        dec3: Format::new().set_num_format("0.000"),
        dec4: Format::new().set_num_format("0.0000"),
        pct: Format::new().set_num_format("0.0%"),
        bold: Format::new().set_bold(),
    }
}

fn headers(ws: &mut Worksheet, row: u32, heads: &[String], f: &Fmts) -> Result<(), ReportError> {
    for (c, h) in heads.iter().enumerate() {
        ws.write_with_format(row, c as u16, h.as_str(), &f.head)?;
    }
    Ok(())
}

fn fmt_for(dec: usize, f: &Fmts) -> &Format {
    match dec {
        0 => &f.int,
        1 | 2 => &f.dec1,
        3 => &f.dec3,
        _ => &f.dec4,
    }
}

pub fn workbook(r: &ReportInput) -> Result<Vec<u8>, ReportError> {
    let s = r.solution;
    let f = fmts();
    let mut wb = Workbook::new();
    wb.set_properties(
        &DocProperties::new()
            .set_title(format!("{} - AVIDES report", s.name))
            .set_author("AVIDES")
            .set_creation_datetime(&ExcelDateTime::from_ymd(2024, 1, 1)?),
    );
    let (ws_scale, ws_unit) = r.ws(1.0);
    let mass_unit = r.mass(1.0).1;

    // ---- Inputs
    {
        let sh = wb.add_worksheet();
        sh.set_name("Inputs")?;
        sh.write_with_format(0, 0, format!("{} - inputs", s.name), &f.title)?;
        sh.write(
            1,
            0,
            format!(
                "Values are stored in SI (m, kg, s, N, N/m2, 1/s). Report units: {}.",
                r.units_name()
            ),
        )?;
        headers(sh, 3, &["Parameter".into(), "Value".into()], &f)?;
        for (i, (k, v)) in flatten_inputs(r.project).iter().enumerate() {
            let row = 4 + i as u32;
            sh.write(row, 0, k.as_str())?;
            match v.parse::<f64>() {
                Ok(x) => sh.write(row, 1, x)?,
                Err(_) => sh.write(row, 1, v.as_str())?,
            };
        }
        sh.set_column_width(0, 52.0)?.set_column_width(1, 24.0)?;
        sh.set_freeze_panes(4, 0)?;
    }

    // ---- Constraint curves + chart
    {
        let sh = wb.add_worksheet();
        sh.set_name("Constraint curves")?;
        let ncon = s.constraint_names.len();
        let mut heads = vec![format!("W/S ({ws_unit})")];
        heads.extend(s.constraint_names.iter().cloned());
        heads.extend([
            "Required (envelope)".into(),
            "Driver".into(),
            format!("Objective ({mass_unit})"),
        ]);
        headers(sh, 0, &heads, &f)?;
        let n = s.curve.len() as u32;
        for (i, c) in s.curve.iter().enumerate() {
            let row = 1 + i as u32;
            sh.write_with_format(row, 0, c.ws * ws_scale, &f.dec1)?;
            for k in 0..ncon {
                if let Some(v) = c.per_constraint.get(k).copied().flatten() {
                    sh.write_with_format(row, 1 + k as u16, v, &f.dec3)?;
                }
            }
            let ec = 1 + ncon as u16;
            if let Some(v) = c.required {
                sh.write_with_format(row, ec, v, &f.dec3)?;
            }
            if let Some(d) = &c.driver {
                sh.write(row, ec + 1, d.as_str())?;
            }
            if let Some(o) = c.objective {
                sh.write_with_format(row, ec + 2, r.mass(o).0, &f.int)?;
            }
        }
        sh.set_column_width(0, 14.0)?;
        for c in 1..(ncon as u16 + 4) {
            sh.set_column_width(c, 20.0)?;
        }
        sh.set_freeze_panes(1, 1)?;
        // Design point helper cells for the chart.
        let dc = ncon as u16 + 5;
        let mut chart = Chart::new(ChartType::ScatterStraight);
        let name = "Constraint curves";
        for k in 0..ncon {
            chart
                .add_series()
                .set_categories((name, 1, 0, n, 0))
                .set_values((name, 1, 1 + k as u16, n, 1 + k as u16))
                .set_name((name, 0, 1 + k as u16));
        }
        let ec = 1 + ncon as u16;
        let env = chart.add_series();
        env.set_categories((name, 1, 0, n, 0))
            .set_values((name, 1, ec, n, ec))
            .set_name("Constraint envelope");
        if let Some(d) = &s.design {
            sh.write_with_format(0, dc, "Design W/S", &f.head)?;
            sh.write_with_format(0, dc + 1, "Design loading", &f.head)?;
            sh.write_with_format(1, dc, d.ws * ws_scale, &f.dec1)?;
            sh.write_with_format(1, dc + 1, d.loading, &f.dec3)?;
            sh.set_column_width(dc, 14.0)?
                .set_column_width(dc + 1, 16.0)?;
            chart
                .add_series()
                .set_categories((name, 1, dc, 1, dc))
                .set_values((name, 1, dc + 1, 1, dc + 1))
                .set_name("Design point")
                .set_marker(
                    ChartMarker::new()
                        .set_type(ChartMarkerType::Circle)
                        .set_size(9),
                );
        }
        chart
            .title()
            .set_name(&format!("Constraint diagram - {}", s.name));
        chart
            .x_axis()
            .set_name(&format!("Wing loading W/S ({ws_unit})"));
        chart.y_axis().set_name(s.axis_label.as_str());
        chart.y_axis().set_min(0.0);
        chart.set_width(860).set_height(520);
        sh.insert_chart(3, dc + 3, &chart)?;
    }

    // ---- Design point
    {
        let sh = wb.add_worksheet();
        sh.set_name("Design point")?;
        sh.write_with_format(0, 0, format!("{} - design point", s.name), &f.title)?;
        match &s.design {
            None => {
                sh.write(2, 0, "No feasible design point found.")?;
            }
            Some(d) => {
                headers(
                    sh,
                    2,
                    &["Quantity".into(), "Value".into(), "Unit".into()],
                    &f,
                )?;
                let mut row = 3;
                for (l, v, u, dec) in design_rows(r, d) {
                    sh.write(row, 0, l)?;
                    sh.write_with_format(row, 1, v, fmt_for(dec, &f))?;
                    sh.write(row, 2, u)?;
                    row += 1;
                }
                sh.write(row, 0, "Active constraints")?;
                sh.write(row, 1, d.active.join(", "))?;
                row += 2;
                headers(
                    sh,
                    row,
                    &[
                        "Constraint".into(),
                        "Required".into(),
                        "Margin".into(),
                        "Active".into(),
                    ],
                    &f,
                )?;
                let first = row + 1;
                // Reference cell for the design loading (row index of the T/W line is 3 + 6 = 9).
                let ref_cell = "$B$10";
                for (i, m) in margin_rows(d).into_iter().enumerate() {
                    let rr = first + i as u32;
                    sh.write(rr, 0, m.name.as_str())?;
                    match m.required {
                        Some(v) => {
                            sh.write_with_format(rr, 1, v, &f.dec3)?;
                            let formula =
                                Formula::new(format!("=({ref_cell}-B{})/{ref_cell}", rr + 1))
                                    .set_result(format!("{}", m.margin.unwrap_or(0.0)));
                            sh.write_formula_with_format(rr, 2, formula, &f.pct)?;
                        }
                        None => {
                            sh.write(rr, 1, "unreachable")?;
                        }
                    }
                    sh.write(rr, 3, if m.active { "yes" } else { "" })?;
                }
            }
        }
        sh.set_column_width(0, 40.0)?
            .set_column_width(1, 20.0)?
            .set_column_width(2, 12.0)?
            .set_column_width(3, 10.0)?;
    }

    // ---- Compliance matrix
    {
        let rows = acd_core::compliance::matrix(r.project, r.solution);
        if !rows.is_empty() {
            let sh = wb.add_worksheet();
            sh.set_name("Compliance")?;
            let (met, total) = acd_core::compliance::tally(&rows);
            sh.write_with_format(
                0,
                0,
                format!("{} - compliance matrix ({met} of {total} met)", s.name),
                &f.title,
            )?;
            headers(
                sh,
                2,
                &[
                    "Requirement".into(),
                    "Type".into(),
                    "Title".into(),
                    "Source".into(),
                    "Basis".into(),
                    "Required".into(),
                    "Provided".into(),
                    "Margin".into(),
                    "Status".into(),
                ],
                &f,
            )?;
            for (i, t) in rows.iter().enumerate() {
                let rr = 3 + i as u32;
                sh.write(rr, 0, t.constraint.as_str())?;
                sh.write(rr, 1, t.kind.as_str())?;
                sh.write(rr, 2, t.requirement.as_str())?;
                sh.write(rr, 3, t.source.as_str())?;
                sh.write(rr, 4, t.basis.as_str())?;
                if let Some(v) = t.required {
                    sh.write(rr, 5, v)?;
                }
                if let Some(v) = t.provided {
                    sh.write(rr, 6, v)?;
                }
                if let Some(v) = t.margin {
                    sh.write(rr, 7, v)?;
                }
                sh.write(rr, 8, t.status.label())?;
            }
            sh.set_column_width(0, 46.0)?
                .set_column_width(1, 20.0)?
                .set_column_width(2, 36.0)?
                .set_column_width(3, 30.0)?
                .set_column_width(4, 12.0)?
                .set_column_width(5, 11.0)?
                .set_column_width(6, 11.0)?
                .set_column_width(7, 10.0)?
                .set_column_width(8, 14.0)?;
        }
    }

    // ---- Weight buildup
    if let Some(d) = &s.design {
        let sh = wb.add_worksheet();
        sh.set_name("Weight buildup")?;
        sh.write_with_format(0, 0, format!("{} - weight buildup", s.name), &f.title)?;
        headers(
            sh,
            2,
            &[
                "Item".into(),
                format!("Mass ({mass_unit})"),
                "Fraction of W0".into(),
            ],
            &f,
        )?;
        let items = weight_items(d);
        let tot = r.mass(d.sized.w0).0;
        for (k, v) in items.iter().enumerate() {
            let row = 3 + k as u32;
            sh.write(row, 0, WEIGHT_NAMES[k])?;
            sh.write_with_format(row, 1, r.mass(*v).0, &f.int)?;
            sh.write_formula_with_format(
                row,
                2,
                Formula::new(format!("=B{}/$B$9", row + 1))
                    .set_result(format!("{}", v / d.sized.w0)),
                &f.pct,
            )?;
        }
        sh.write(8, 0, "Takeoff total")?;
        sh.write_formula_with_format(
            8,
            1,
            Formula::new("=SUM(B4:B8)").set_result(format!("{tot}")),
            &f.int,
        )?;
        sh.write_formula_with_format(8, 2, Formula::new("=B9/$B$9").set_result("1"), &f.pct)?;
        sh.write(9, 0, "Empty weight (wing + engines + other)")?;
        sh.write_with_format(9, 1, r.mass(d.sized.empty).0, &f.int)?;
        sh.write_formula_with_format(
            9,
            2,
            Formula::new("=B10/$B$9").set_result(format!("{}", d.sized.empty / d.sized.w0)),
            &f.pct,
        )?;
        sh.set_column_width(0, 40.0)?
            .set_column_width(1, 16.0)?
            .set_column_width(2, 16.0)?;
        let mut chart = Chart::new(ChartType::BarStacked);
        for k in 0..5u32 {
            chart
                .add_series()
                .set_categories(("Weight buildup", 2, 1, 2, 1))
                .set_values(("Weight buildup", 3 + k, 1, 3 + k, 1))
                .set_name(("Weight buildup", 3 + k, 0));
        }
        chart.title().set_name("Takeoff weight buildup");
        chart.x_axis().set_name(&format!("Mass ({mass_unit})"));
        chart.set_width(720).set_height(260);
        sh.insert_chart(11, 0, &chart)?;
    }

    // ---- Component weight buildup
    if let Some(b) = &s.component_weights {
        let sh = wb.add_worksheet();
        sh.set_name("Component weights")?;
        sh.write_with_format(
            0,
            0,
            format!("{} - component weight buildup ({})", s.name, b.method),
            &f.title,
        )?;
        headers(
            sh,
            2,
            &[
                "Component".into(),
                "Weight (lb)".into(),
                "Fraction of total".into(),
                "Source".into(),
            ],
            &f,
        )?;
        let total = b.total_lb();
        let n = b.components.len() as u32;
        let total_row = 3 + n;
        let mut row = 3u32;
        for g in b.grouped() {
            for c in g.rows {
                sh.write(row, 0, format!("{}: {}", g.label, c.name))?;
                sh.write_with_format(row, 1, c.lb, &f.dec1)?;
                sh.write_formula_with_format(
                    row,
                    2,
                    Formula::new(format!("=B{}/$B${}", row + 1, total_row + 1))
                        .set_result(format!("{}", c.lb / total)),
                    &f.pct,
                )?;
                sh.write(row, 3, c.source.as_str())?;
                row += 1;
            }
        }
        sh.write_with_format(total_row, 0, "Total", &f.bold)?;
        sh.write_formula_with_format(
            total_row,
            1,
            Formula::new(format!("=SUM(B4:B{})", total_row)).set_result(format!("{total}")),
            &f.dec1,
        )?;
        if let Some(d) = &s.design {
            let e = d.sized.empty / 0.453_592_37;
            sh.write(total_row + 1, 0, "Sized empty weight (lb)")?;
            sh.write_with_format(total_row + 1, 1, e, &f.dec1)?;
            sh.write_formula_with_format(
                total_row + 1,
                2,
                Formula::new(format!("=B{}/B{}", total_row + 1, total_row + 2))
                    .set_result(format!("{}", total / e)),
                &f.pct,
            )?;
        }
        sh.set_column_width(0, 44.0)?
            .set_column_width(1, 14.0)?
            .set_column_width(2, 16.0)?
            .set_column_width(3, 30.0)?;
    }

    // ---- Static stability
    if let Some(st) = &s.stability {
        let sh = wb.add_worksheet();
        sh.set_name("Stability")?;
        sh.write_with_format(
            0,
            0,
            format!("{} - static stability (design level)", s.name),
            &f.title,
        )?;
        headers(
            sh,
            2,
            &[
                "Item".into(),
                "Value".into(),
                "Range".into(),
                "Result".into(),
            ],
            &f,
        )?;
        let mut row = 3u32;
        for (k, v) in st.rows() {
            sh.write(row, 0, k.as_str())?;
            sh.write(row, 1, v.as_str())?;
            row += 1;
        }
        row += 1;
        for c in &st.checks {
            sh.write(row, 0, c.name.as_str())?;
            sh.write_with_format(row, 1, c.value, &f.dec1)?;
            sh.write(row, 2, c.range_text().as_str())?;
            sh.write(row, 3, c.status_text())?;
            row += 1;
        }
        sh.set_column_width(0, 44.0)?
            .set_column_width(1, 26.0)?
            .set_column_width(2, 20.0)?
            .set_column_width(3, 24.0)?;
    }

    // ---- Loads, structures, subsystems, installation, environment, aeroelastics
    if let Some(dp) = &s.depth {
        for (title, sheet, tables) in dp.groups_in(r.units) {
            let sh = wb.add_worksheet();
            sh.set_name(sheet)?;
            sh.write_with_format(
                0,
                0,
                format!("{} - {}", s.name, title.to_lowercase()),
                &f.title,
            )?;
            let mut row = 2u32;
            let mut ncols = 2usize;
            for t in &tables {
                sh.write_with_format(row, 0, t.title.as_str(), &f.bold)?;
                row += 1;
                if !t.header.is_empty() {
                    headers(sh, row, &t.header, &f)?;
                    row += 1;
                }
                for r_ in &t.rows {
                    for (c, v) in r_.iter().enumerate() {
                        let txt = v.trim();
                        let numeric = !txt.is_empty()
                            && txt
                                .chars()
                                .all(|ch| ch.is_ascii_digit() || ".-+".contains(ch));
                        match txt.parse::<f64>() {
                            Ok(x) if numeric => sh.write(row, c as u16, x)?,
                            _ => sh.write(row, c as u16, v.as_str())?,
                        };
                    }
                    ncols = ncols.max(r_.len());
                    row += 1;
                }
                for n in &t.notes {
                    sh.write(row, 0, n.as_str())?;
                    row += 1;
                }
                row += 1;
            }
            sh.set_column_width(0, 44.0)?;
            for c in 1..ncols as u16 {
                sh.set_column_width(c, 22.0)?;
            }
            if let (Some(v), "Loads") = (&dp.loads, sheet) {
                let c0 = ncols as u16 + 1;
                let heads = [
                    "V maneuver (m/s)",
                    "n maneuver",
                    "V gust+ (m/s)",
                    "n gust+",
                    "V gust- (m/s)",
                    "n gust-",
                ];
                for (k, h) in heads.iter().enumerate() {
                    sh.write_with_format(2, c0 + k as u16, *h, &f.head)?;
                    sh.set_column_width(c0 + k as u16, 16.0)?;
                }
                let lists = [&v.maneuver, &v.gust_up, &v.gust_down];
                for (k, l) in lists.iter().enumerate() {
                    for (i, p) in l.iter().enumerate() {
                        let rr = 3 + i as u32;
                        let cc = c0 + 2 * k as u16;
                        sh.write_with_format(rr, cc, p.v, &f.dec1)?;
                        sh.write_with_format(rr, cc + 1, p.n, &f.dec3)?;
                    }
                }
                let mut chart = Chart::new(ChartType::ScatterStraight);
                for (k, l) in lists.iter().enumerate() {
                    let cc = c0 + 2 * k as u16;
                    let last = 2 + l.len() as u32;
                    chart
                        .add_series()
                        .set_categories((sheet, 3, cc, last, cc))
                        .set_values((sheet, 3, cc + 1, last, cc + 1))
                        .set_name(["Maneuver envelope", "Positive gust", "Negative gust"][k]);
                }
                chart.title().set_name(&format!("V-n diagram - {}", s.name));
                chart.x_axis().set_name("Equivalent airspeed (m/s)");
                chart.y_axis().set_name("Load factor n");
                chart.set_width(760).set_height(440);
                sh.insert_chart(3, c0 + 7, &chart)?;
            }
        }
    }

    // ---- Mission
    if let Some(d) = &s.design {
        let sh = wb.add_worksheet();
        sh.set_name("Mission")?;
        sh.write_with_format(0, 0, format!("{} - mission", s.name), &f.title)?;
        headers(
            sh,
            2,
            &[
                "Segment".into(),
                "Wf/Wi".into(),
                "L/D".into(),
                "Cumulative Wi/W0".into(),
                format!("Weight at end ({mass_unit})"),
            ],
            &f,
        )?;
        let mut beta = 1.0;
        for (i, sg) in d.sized.mission.segments.iter().enumerate() {
            let row = 3 + i as u32;
            beta *= sg.fraction;
            sh.write(row, 0, sg.name.as_str())?;
            sh.write_with_format(row, 1, sg.fraction, &f.dec4)?;
            if let Some(ld) = sg.l_over_d {
                sh.write_with_format(row, 2, ld, &f.dec1)?;
            }
            let prev = if i == 0 {
                "1".to_string()
            } else {
                format!("D{}", row)
            };
            sh.write_formula_with_format(
                row,
                3,
                Formula::new(format!("={prev}*B{}", row + 1)).set_result(format!("{beta}")),
                &f.dec4,
            )?;
            sh.write_with_format(row, 4, r.mass(d.sized.w0 * beta).0, &f.int)?;
        }
        let row = 4 + d.sized.mission.segments.len() as u32;
        sh.write_with_format(row, 0, "Mission fuel fraction incl. reserve", &f.bold)?;
        sh.write_with_format(row, 1, d.sized.mission.fuel_fraction, &f.dec4)?;
        sh.set_column_width(0, 36.0)?;
        for c in 1..5 {
            sh.set_column_width(c, 20.0)?;
        }
    }

    // ---- Surface grid
    {
        let sh = wb.add_worksheet();
        sh.set_name("Surface grid")?;
        let sf = &s.surface;
        sh.write_with_format(
            0,
            0,
            format!(
                "{} ({mass_unit}) by {} (rows) and W/S in {ws_unit} (columns)",
                s.objective_label, s.axis_label
            ),
            &f.bold,
        )?;
        for (j, w) in sf.ws.iter().enumerate() {
            sh.write_with_format(1, 1 + j as u16, w * ws_scale, &f.dec1)?;
        }
        let nx = sf.ws.len();
        for (i, l) in sf.loading.iter().enumerate() {
            let row = 2 + i as u32;
            sh.write_with_format(row, 0, *l, &f.dec3)?;
            for j in 0..nx {
                if let Some(v) = sf.objective[i * nx + j] {
                    sh.write_with_format(row, 1 + j as u16, r.mass(v).0, &f.int)?;
                }
            }
        }
        sh.set_freeze_panes(2, 1)?;
        sh.set_column_width(0, 12.0)?;
    }

    // ---- Pareto
    if let Some(pr) = r.pareto {
        let sh = wb.add_worksheet();
        sh.set_name("Pareto")?;
        sh.write_with_format(0, 0, "Pareto front (non-dominated designs)", &f.title)?;
        let mut heads = vec![
            "#".to_string(),
            format!("W/S ({ws_unit})"),
            if r.propeller() {
                "P/W".into()
            } else {
                "T/W".into()
            },
        ];
        for m in &pr.objectives {
            heads.push(format!(
                "{} ({})",
                m.label(),
                m.display(r.units, r.propeller(), 1.0).1
            ));
        }
        heads.push("Weighted score".into());
        headers(sh, 2, &heads, &f)?;
        for (i, p) in pr.front.iter().enumerate() {
            let row = 3 + i as u32;
            sh.write(row, 0, (i + 1) as f64)?;
            sh.write_with_format(row, 1, p.candidate.ws * ws_scale, &f.dec1)?;
            sh.write_with_format(row, 2, p.candidate.loading, &f.dec3)?;
            for (k, (m, v)) in pr.objectives.iter().zip(&p.values).enumerate() {
                sh.write_with_format(
                    row,
                    3 + k as u16,
                    m.display(r.units, r.propeller(), *v).0,
                    &f.int,
                )?;
            }
            if let Some(sc) = p.score {
                sh.write_with_format(row, 3 + pr.objectives.len() as u16, sc, &f.dec3)?;
            }
        }
        for c in 0..heads.len() as u16 {
            sh.set_column_width(c, 22.0)?;
        }
        if pr.objectives.len() >= 2 && !pr.front.is_empty() {
            let n = pr.front.len() as u32;
            let mut chart = Chart::new(ChartType::ScatterStraightWithMarkers);
            chart
                .add_series()
                .set_categories(("Pareto", 3, 3, 2 + n, 3))
                .set_values(("Pareto", 3, 4, 2 + n, 4))
                .set_name("Pareto front");
            chart.title().set_name("Pareto front");
            chart.x_axis().set_name(heads[3].as_str());
            chart.y_axis().set_name(heads[4].as_str());
            chart.set_width(720).set_height(420);
            sh.insert_chart(2, heads.len() as u16 + 1, &chart)?;
        }
    }

    // ---- Uncertainty
    if let Some(u) = r.uncertainty {
        let sh = wb.add_worksheet();
        sh.set_name("Uncertainty")?;
        sh.write_with_format(
            0,
            0,
            format!(
                "Uncertainty: {} samples ({}), seed {}, SI units",
                u.samples, u.sampling, u.seed
            ),
            &f.title,
        )?;
        headers(
            sh,
            2,
            &[
                "Output".into(),
                "Nominal".into(),
                "Mean".into(),
                "SD".into(),
                "P5".into(),
                "P50".into(),
                "P95".into(),
            ],
            &f,
        )?;
        let outs = [
            ("Takeoff weight (kg)", u.nominal.w0, &u.mass),
            ("Fuel (kg)", u.nominal.fuel, &u.fuel),
            ("Loading (N/kg or W/kg)", u.nominal.loading, &u.loading),
            ("Wing loading (N/m2)", u.nominal.ws, &u.ws),
        ];
        for (i, (n, nom, s)) in outs.iter().enumerate() {
            let row = 3 + i as u32;
            sh.write(row, 0, *n)?;
            for (c, v) in [*nom, s.mean, s.sd, s.p05, s.p50, s.p95]
                .into_iter()
                .enumerate()
            {
                sh.write_with_format(row, c as u16 + 1, v, &f.dec3)?;
            }
        }
        let mut row = 9u32;
        sh.write_with_format(row, 0, "Which constraint drives the design", &f.bold)?;
        for (n, pr) in &u.drivers {
            row += 1;
            sh.write(row, 0, n.as_str())?;
            sh.write_with_format(row, 1, *pr, &f.dec3)?;
        }
        row += 2;
        sh.write_with_format(
            row,
            0,
            format!(
                "Fixed design (W/S {:.0}, loading {:.3}): probability feasible",
                u.fixed.ws, u.fixed.loading
            ),
            &f.bold,
        )?;
        sh.write_with_format(row, 1, u.fixed.p_feasible, &f.dec3)?;
        row += 2;
        sh.write_with_format(row, 0, "Sensitivity of takeoff weight", &f.bold)?;
        headers(
            sh,
            row + 1,
            &[
                "Input".into(),
                "Rank correlation".into(),
                "Variance share".into(),
                "Mass at P5 input (kg)".into(),
                "Mass at P95 input (kg)".into(),
            ],
            &f,
        )?;
        for (i, e) in u.sensitivity.iter().enumerate() {
            let rw = row + 2 + i as u32;
            sh.write(rw, 0, e.name.as_str())?;
            sh.write_with_format(rw, 1, e.spearman_mass, &f.dec3)?;
            sh.write_with_format(rw, 2, e.s1_mass, &f.dec3)?;
            sh.write_with_format(rw, 3, e.mass_low, &f.dec3)?;
            sh.write_with_format(rw, 4, e.mass_high, &f.dec3)?;
        }
        sh.set_column_width(0, 46.0)?;
        for c in 1..7u16 {
            sh.set_column_width(c, 18.0)?;
        }
    }

    // ---- Sensitivity
    if let Some(t) = r.tornado {
        use acd_trades::Out;
        let sh = wb.add_worksheet();
        sh.set_name("Sensitivity")?;
        sh.write_with_format(
            0,
            0,
            format!(
                "Sensitivity: every input changed by -{0:.0}% and +{0:.0}%, design re-optimised",
                t.delta * 100.0
            ),
            &f.title,
        )?;
        let mut heads = vec![
            "Input".to_string(),
            "Group".to_string(),
            "Baseline (SI)".to_string(),
            "Low input (SI)".to_string(),
            "High input (SI)".to_string(),
        ];
        for o in [
            Out::W0,
            Out::Fuel,
            Out::WingArea,
            Out::Loading,
            Out::WingLoading,
            Out::Cost,
        ] {
            let u = r.out(o, 1.0).1;
            let u = if u.is_empty() {
                String::new()
            } else {
                format!(" ({u})")
            };
            heads.push(format!("{} low{u}", o.label()));
            heads.push(format!("{} high{u}", o.label()));
            heads.push(format!("{} elasticity", o.label()));
        }
        headers(sh, 2, &heads, &f)?;
        let rows = tornado_top(t, t.entries.len());
        for (i, e) in rows.iter().enumerate() {
            let row = 3 + i as u32;
            sh.write(row, 0, e.param.label.as_str())?;
            sh.write(row, 1, e.param.group)?;
            sh.write_with_format(row, 2, e.param.value, &f.dec4)?;
            sh.write_with_format(row, 3, e.low_x, &f.dec4)?;
            sh.write_with_format(row, 4, e.high_x, &f.dec4)?;
            let mut c = 5u16;
            for o in [
                Out::W0,
                Out::Fuel,
                Out::WingArea,
                Out::Loading,
                Out::WingLoading,
                Out::Cost,
            ] {
                let ef = e.effect(o);
                if let Some(v) = ef.low {
                    sh.write_with_format(row, c, r.out(o, v).0, &f.dec3)?;
                }
                if let Some(v) = ef.high {
                    sh.write_with_format(row, c + 1, r.out(o, v).0, &f.dec3)?;
                }
                if let Some(v) = ef.elasticity {
                    sh.write_with_format(row, c + 2, v, &f.dec3)?;
                }
                c += 3;
            }
        }
        sh.set_column_width(0, 44.0)?;
        sh.set_column_width(1, 14.0)?;
        for c in 2..heads.len() as u16 {
            sh.set_column_width(c, 16.0)?;
        }
        sh.set_freeze_panes(3, 1)?;
        if let Some(g) = r.growth {
            let top = 5 + rows.len() as u32;
            sh.write_with_format(
                top,
                0,
                "What drives takeoff weight (growth factors)",
                &f.bold,
            )?;
            headers(
                sh,
                top + 1,
                &[
                    "Driver".into(),
                    "Change of W0".into(),
                    "Per".into(),
                    "Elasticity".into(),
                ],
                &f,
            )?;
            for (i, c) in growth_rows(r, g).iter().enumerate() {
                let row = top + 2 + i as u32;
                sh.write(row, 0, c[0].as_str())?;
                sh.write(row, 1, c[1].as_str())?;
                sh.write(row, 2, c[2].as_str())?;
                sh.write(row, 3, c[3].as_str())?;
            }
        }
    }

    crate::stamp::Stamp::of(r).sheets(&mut wb);
    Ok(wb.save_to_buffer()?)
}
