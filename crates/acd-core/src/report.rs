//! Self-contained HTML report (inline SVG) and CSV exports.

use crate::project::Project;
use crate::solve::Solution;
use crate::units::{Dim, UnitSystem};
use std::fmt::Write;

const COLORS: [&str; 8] = [
    "#4e79a7", "#f28e2b", "#59a14f", "#e15759", "#b07aa1", "#76b7b2", "#edc948", "#9c755f",
];

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn surface_csv(s: &Solution) -> String {
    let mut out = String::from("ws_N_m2,loading,objective\n");
    let n = s.surface.ws.len();
    for (i, l) in s.surface.loading.iter().enumerate() {
        for (j, ws) in s.surface.ws.iter().enumerate() {
            if let Some(v) = s.surface.objective[i * n + j] {
                let _ = writeln!(out, "{ws:.3},{l:.5},{v:.3}");
            }
        }
    }
    out
}

pub fn curve_csv(s: &Solution) -> String {
    let mut out = String::from("ws_N_m2,required_loading,driver,objective\n");
    for c in &s.curve {
        let _ = writeln!(
            out,
            "{:.3},{},{},{}",
            c.ws,
            c.required.map_or(String::new(), |v| format!("{v:.5}")),
            c.driver.clone().unwrap_or_default(),
            c.objective.map_or(String::new(), |v| format!("{v:.3}"))
        );
    }
    out
}

pub fn diagram_svg(p: &Project, s: &Solution, u: UnitSystem) -> String {
    let (w, h, ml, mr, mt, mb) = (640.0, 420.0, 60.0, 20.0, 20.0, 50.0);
    let ws_min = s.curve.first().map_or(0.0, |c| c.ws);
    let ws_max = s.curve.last().map_or(1.0, |c| c.ws);
    let ymax = s.surface.loading.last().copied().unwrap_or(1.0);
    let x = |ws: f64| ml + (ws - ws_min) / (ws_max - ws_min) * (w - ml - mr);
    let y = |l: f64| h - mb - (l / ymax).min(1.0) * (h - mt - mb);
    let (_, ws_unit) = u.show(Dim::WingLoading, 1.0);
    let ws_scale = u.show(Dim::WingLoading, 1.0).0;
    let mut svg = format!("<svg viewBox='0 0 {w} {h}' xmlns='http://www.w3.org/2000/svg' font-family='sans-serif' font-size='11'>");
    let _ = write!(
        svg,
        "<rect x='{ml}' y='{mt}' width='{}' height='{}' fill='#fafafa' stroke='#999'/>",
        w - ml - mr,
        h - mt - mb
    );
    // Feasible region = above the envelope of constraints.
    let mut poly = String::new();
    for c in &s.curve {
        if let Some(r) = c.required {
            let _ = write!(poly, "{:.1},{:.1} ", x(c.ws), y(r));
        }
    }
    if let (Some(first), Some(last)) = (
        s.curve.iter().find(|c| c.required.is_some()),
        s.curve.iter().rev().find(|c| c.required.is_some()),
    ) {
        let _ = write!(
            svg,
            "<polygon points='{poly}{:.1},{:.1} {:.1},{:.1}' fill='#59a14f' fill-opacity='.12'/>",
            x(last.ws),
            mt,
            x(first.ws),
            mt
        );
    }
    for (k, name) in s.constraint_names.iter().enumerate() {
        let col = COLORS[k % COLORS.len()];
        let pts: Vec<String> = s
            .curve
            .iter()
            .filter_map(|c| {
                c.per_constraint
                    .get(k)
                    .copied()
                    .flatten()
                    .map(|v| format!("{:.1},{:.1}", x(c.ws), y(v)))
            })
            .collect();
        if pts.len() > 1 {
            let _ = write!(
                svg,
                "<polyline points='{}' fill='none' stroke='{col}' stroke-width='2'/>",
                pts.join(" ")
            );
        }
        let _ = write!(svg, "<rect x='{}' y='{}' width='10' height='10' fill='{col}'/><text x='{}' y='{}'>{}</text>", ml + 8.0, mt + 8.0 + 15.0 * k as f64, ml + 24.0, mt + 17.0 + 15.0 * k as f64, esc(name));
    }
    for (k, (name, lim)) in s.wing_loading_limits.iter().enumerate() {
        if *lim <= ws_max * 1.0001 {
            let col = if Some(name) == s.wing_loading_driver.as_ref() {
                "#d62728"
            } else {
                "#999"
            };
            let _ = write!(svg, "<line x1='{0}' x2='{0}' y1='{mt}' y2='{1}' stroke='{col}' stroke-width='2' stroke-dasharray='6 4'/>", x(*lim), h - mb);
            let _ = write!(
                svg,
                "<text x='{}' y='{}' fill='{col}' text-anchor='end'>{}</text>",
                x(*lim) - 4.0,
                mt + 14.0 + 14.0 * k as f64,
                esc(name)
            );
        }
    }
    if let Some(d) = &s.design {
        let _ = write!(svg, "<circle cx='{:.1}' cy='{:.1}' r='6' fill='#000'/><text x='{:.1}' y='{:.1}' text-anchor='{}'>design point</text>", x(d.ws), y(d.loading), if x(d.ws) > w * 0.75 { x(d.ws) - 10.0 } else { x(d.ws) + 9.0 }, y(d.loading) - 8.0, if x(d.ws) > w * 0.75 { "end" } else { "start" });
    }
    for i in 0..=5 {
        let ws = ws_min + (ws_max - ws_min) * i as f64 / 5.0;
        let _ = write!(
            svg,
            "<text x='{:.1}' y='{}' text-anchor='middle'>{:.0}</text>",
            x(ws),
            h - mb + 15.0,
            ws * ws_scale
        );
        let l = ymax * i as f64 / 5.0;
        let _ = write!(
            svg,
            "<text x='{}' y='{:.1}' text-anchor='end'>{:.2}</text>",
            ml - 5.0,
            y(l) + 4.0,
            l
        );
    }
    let _ = write!(
        svg,
        "<text x='{}' y='{}' text-anchor='middle'>W/S ({})</text>",
        ml + (w - ml - mr) / 2.0,
        h - 10.0,
        ws_unit
    );
    let _ = write!(
        svg,
        "<text transform='translate(14,{}) rotate(-90)' text-anchor='middle'>{}</text>",
        mt + (h - mt - mb) / 2.0,
        esc(&s.axis_label)
    );
    let _ = p; // reserved for future per-project annotations
    svg.push_str("</svg>");
    svg
}

fn weight_bar(d: &crate::solve::DesignPoint, u: UnitSystem) -> String {
    let parts = [
        ("payload", d.sized.payload),
        ("fuel", d.sized.fuel),
        ("wing", d.sized.wing),
        ("engine", d.sized.engine),
        ("other empty", d.sized.fixed + d.sized.growth),
    ];
    let w = 640.0;
    let mut x = 0.0;
    let mut svg = format!("<svg viewBox='0 0 {w} 70' xmlns='http://www.w3.org/2000/svg' font-family='sans-serif' font-size='11'>");
    for (k, (name, v)) in parts.iter().enumerate() {
        let wd = v / d.sized.w0 * w;
        let col = COLORS[k % COLORS.len()];
        let _ = write!(
            svg,
            "<rect x='{x:.1}' y='4' width='{wd:.1}' height='28' fill='{col}'/>"
        );
        if wd > 60.0 {
            let _ = write!(
                svg,
                "<text x='{:.1}' y='22' fill='#fff' text-anchor='middle'>{} {:.0}%</text>",
                x + wd / 2.0,
                name,
                v / d.sized.w0 * 100.0
            );
        }
        let _ = write!(
            svg,
            "<text x='{:.1}' y='{}' >{}</text>",
            4.0 + 125.0 * k as f64,
            50.0 + if k % 2 == 1 { 14.0 } else { 0.0 },
            esc(&format!("{name}: {}", u.fmt(Dim::Mass, *v)))
        );
        x += wd;
    }
    svg.push_str("</svg>");
    svg
}

/// "Component weight buildup" section (lb, the books' unit) with group subtotals, percent of total
/// and a comparison to the sized empty weight (`empty_kg`).
fn buildup_html(b: &crate::component_weights::Buildup, empty_kg: f64) -> String {
    let mut h = format!(
        "<h2>Component weight buildup</h2><p>Method: {}. Weights in lb.</p>",
        esc(&b.method)
    );
    h.push_str(
        "<table><tr><th>Component</th><th>Weight (lb)</th><th>% of total</th><th>Source</th></tr>",
    );
    let total = b.total_lb();
    for g in b.grouped() {
        let _ = write!(
            h,
            "<tr><th>{}</th><th>{:.1}</th><th>{:.1}%</th><th></th></tr>",
            g.label, g.lb, g.pct
        );
        for c in g.rows {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{:.1}</td><td>{:.1}%</td><td>{}</td></tr>",
                esc(&c.name),
                c.lb,
                if total > 0.0 {
                    100.0 * c.lb / total
                } else {
                    0.0
                },
                esc(&c.source)
            );
        }
    }
    let _ = write!(
        h,
        "<tr><th>Total</th><th>{total:.1}</th><th>100.0%</th><th></th></tr>"
    );
    let e = empty_kg / 0.453_592_37;
    if e > 0.0 {
        let _ = write!(h, "<tr><td>Sized empty weight</td><td>{e:.1}</td><td colspan=\"2\">buildup is {:+.1}% of sized</td></tr>", 100.0 * (total / e - 1.0));
    }
    h.push_str("</table>");
    h
}

/// Survivability and stores sections (report only; neither feeds the sizing).
fn military_html(p: &Project, s: &Solution) -> String {
    let mut h = String::new();
    if let Some(sv) = &p.survivability {
        let e = crate::survivability::estimate(sv, &p.stores);
        let _ = write!(h, "<h2>Survivability (first look)</h2><p>Radar {} GHz, simple-shape sum, not fed to sizing. Detection range scales as sigma^(1/4) from {} m2 at {} km.</p><table><tr><th>Contributor</th><th>Peak (m2)</th><th>Peak (dBsm)</th></tr>", sv.frequency_ghz, sv.reference_rcs_m2, sv.reference_range_km);
        for c in &e.contributors {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{:.3}</td><td>{:.1}</td></tr>",
                esc(&c.name),
                c.peak_m2,
                c.peak_dbsm
            );
        }
        h.push_str("</table><table><tr><th>Aspect</th><th>RCS (m2)</th><th>dBsm</th><th>Detection range (km)</th></tr>");
        for r in &e.summaries {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{:.3}</td><td>{:.1}</td><td>{:.1}</td></tr>",
                esc(&r.label),
                r.rcs_m2,
                r.dbsm,
                r.detection_range_km
            );
        }
        h.push_str("</table>");
        if let Some(i) = &e.ir {
            let _ = write!(h, "<p>IR {}: nozzle {:.1} W/sr, plume {:.1} W/sr, total {:.1} W/sr, detection range {:.1} km (R ~ I^(1/2)).</p>", esc(&i.band), i.nozzle_w_sr, i.plume_w_sr, i.total_w_sr, i.detection_range_km);
        }
    }
    if !p.stores.is_empty() {
        let o = p.store_opts();
        let r = crate::stores::size(&p.stores, &o);
        h.push_str("<h2>Stores and weapons bay</h2><table><tr><th>Store</th><th>Count</th><th>Mass each (kg)</th><th>Length (m)</th><th>Diameter (m)</th><th>Carriage</th></tr>");
        for st in &p.stores {
            let _ = write!(h, "<tr><td>{}</td><td>{}</td><td>{:.1}</td><td>{:.2}</td><td>{:.3}</td><td>{:?}</td></tr>", esc(&st.name), st.count, st.mass.0, st.length.0, st.diameter.0, st.carriage);
        }
        let _ = write!(
            h,
            "</table><p>Total store mass {:.0} kg (internal {:.0}, external {:.0}).",
            r.total_mass, r.internal_mass, r.external_mass
        );
        if r.internal_count > 0 {
            let _ = write!(
                h,
                " Internal bay {:.2} m long x {:.2} m wide x {:.2} m high, {:.2} m3.",
                r.bay_length, r.bay_width, r.bay_height, r.bay_volume
            );
        }
        if r.external_count > 0 {
            let _ = write!(h, " External drag area {:.3} m2", r.external_drag_area);
            if let Some(d) = &s.design {
                let _ = write!(
                    h,
                    ", delta CD0 {:.4} on {:.1} m2 of wing",
                    r.delta_cd0(d.wing_area),
                    d.wing_area
                );
            }
            h.push('.');
        }
        h.push_str(" Report only: masses.payload and the aero polar are what the sizing uses.</p>");
    }
    h
}

/// "Engine" section: the selected catalog engine and its scale factor.
fn engine_html(e: &crate::engine_catalog::EngineReport) -> String {
    let mut h = String::from("<h2>Engine (catalog, rubber-scaled)</h2><table>");
    let mut row = |k: &str, v: String| {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(k), esc(&v));
    };
    row("Engine", format!("{} ({})", e.name, e.manufacturer));
    row("Scale factor", format!("{:.3}", e.scale_factor));
    row(
        "Required per engine",
        format!("{:.1} {} x {}", e.required_rating, e.rating_unit, e.engines),
    );
    row(
        "Catalog rating",
        format!(
            "{:.1} {} ({})",
            e.reference_rating, e.rating_unit, e.rating_basis
        ),
    );
    row(
        "Scaled mass",
        format!(
            "{:.0} kg (catalog {:.0} kg)",
            e.mass_kg, e.reference_mass_kg
        ),
    );
    if let (Some(l), Some(d)) = (e.length_m, e.diameter_m) {
        row("Scaled length x diameter", format!("{l:.2} m x {d:.2} m"));
    }
    row("SFC", format!("{:.2} {}", e.sfc, e.sfc_unit));
    row("Source", e.source.clone());
    h.push_str("</table>");
    for n in &e.notes {
        let _ = write!(h, "<p>{}</p>", esc(n));
    }
    h
}

/// Payload-range diagram: payload (kg) against range (km) through the corner points.
fn payload_range_svg(pr: &crate::performance::PayloadRange) -> String {
    let (w, h, ml, mr, mt, mb) = (640.0, 340.0, 60.0, 30.0, 20.0, 50.0);
    let rmax = pr.points.iter().map(|p| p.range_m).fold(1.0, f64::max) / 1000.0;
    let pmax = pr.points.iter().map(|p| p.payload_kg).fold(1.0, f64::max);
    let x = |r_km: f64| ml + r_km / (rmax * 1.1) * (w - ml - mr);
    let y = |pl: f64| h - mb - pl / (pmax * 1.15) * (h - mt - mb);
    let mut svg = format!("<svg viewBox='0 0 {w} {h}' xmlns='http://www.w3.org/2000/svg' font-family='sans-serif' font-size='11'>");
    let _ = write!(
        svg,
        "<rect x='{ml}' y='{mt}' width='{}' height='{}' fill='#fafafa' stroke='#999'/>",
        w - ml - mr,
        h - mt - mb
    );
    let mut pts: Vec<String> = pr
        .points
        .iter()
        .map(|p| format!("{:.1},{:.1}", x(p.range_m / 1000.0), y(p.payload_kg)))
        .collect();
    if let Some(last) = pr.points.last() {
        pts.push(format!("{:.1},{:.1}", x(last.range_m / 1000.0), y(0.0)));
    }
    let _ = write!(svg, "<polyline points='{}' fill='#4e79a7' fill-opacity='.15' stroke='#4e79a7' stroke-width='2'/>", pts.join(" "));
    for p in pr.points.iter().skip(1) {
        let _ = write!(svg, "<circle cx='{:.1}' cy='{:.1}' r='4' fill='#000'/><text x='{:.1}' y='{:.1}' text-anchor='middle'>{}</text>", x(p.range_m / 1000.0), y(p.payload_kg), x(p.range_m / 1000.0), y(p.payload_kg) - 8.0, esc(p.label.split(':').next().unwrap_or("")));
    }
    for i in 0..=5 {
        let r = rmax * 1.1 * i as f64 / 5.0;
        let _ = write!(
            svg,
            "<text x='{:.1}' y='{}' text-anchor='middle'>{:.0}</text>",
            x(r),
            h - mb + 15.0,
            r
        );
        let pl = pmax * 1.15 * i as f64 / 5.0;
        let _ = write!(
            svg,
            "<text x='{}' y='{:.1}' text-anchor='end'>{:.0}</text>",
            ml - 5.0,
            y(pl) + 4.0,
            pl
        );
    }
    let _ = write!(svg, "<text x='{}' y='{}' text-anchor='middle'>range (km)</text><text transform='translate(14 {}) rotate(-90)' text-anchor='middle'>payload (kg)</text></svg>", ml + (w - ml - mr) / 2.0, h - 10.0, mt + (h - mt - mb) / 2.0);
    svg
}

/// Ps map: filled cells over Mach (x) and altitude (y), blue where Ps >= 0 (darker is more),
/// red where negative, blank above the lift limit.
fn ps_map_svg(m: &crate::performance::PsMap) -> String {
    let (w, h, ml, mr, mt, mb) = (640.0, 380.0, 60.0, 70.0, 20.0, 50.0);
    let (nx, ny) = (m.machs.len(), m.altitudes_m.len());
    let (pw, ph) = (w - ml - mr, h - mt - mb);
    let (cw, ch) = (pw / nx as f64, ph / ny as f64);
    let vmax = m.ps.iter().flatten().copied().fold(1.0, f64::max);
    let vmin = m.ps.iter().flatten().copied().fold(-1.0, f64::min);
    let color = |v: f64| {
        let (c, t) = if v >= 0.0 {
            ((255.0, 255.0, 255.0), (31.0, 78.0, 121.0))
        } else {
            ((255.0, 255.0, 255.0), (200.0, 60.0, 60.0))
        };
        let f = if v >= 0.0 { v / vmax } else { v / vmin }.clamp(0.0, 1.0);
        format!(
            "rgb({:.0},{:.0},{:.0})",
            c.0 + (t.0 - c.0) * f,
            c.1 + (t.1 - c.1) * f,
            c.2 + (t.2 - c.2) * f
        )
    };
    let mut svg = format!("<svg viewBox='0 0 {w} {h}' xmlns='http://www.w3.org/2000/svg' font-family='sans-serif' font-size='11'>");
    for i in 0..ny {
        for j in 0..nx {
            if let Some(v) = m.ps[i * nx + j] {
                let _ = write!(svg, "<rect x='{:.1}' y='{:.1}' width='{:.1}' height='{:.1}' fill='{}'><title>M {:.2}, {:.1} km: Ps {:.0} m/s</title></rect>", ml + j as f64 * cw, h - mb - (i + 1) as f64 * ch, cw + 0.3, ch + 0.3, color(v), m.machs[j], m.altitudes_m[i] / 1000.0, v);
            }
        }
    }
    let _ = write!(
        svg,
        "<rect x='{ml}' y='{mt}' width='{pw}' height='{ph}' fill='none' stroke='#999'/>"
    );
    for k in 0..=5 {
        let f = k as f64 / 5.0;
        let mach = m.machs[0] + (m.machs[nx - 1] - m.machs[0]) * f;
        let _ = write!(
            svg,
            "<text x='{:.1}' y='{}' text-anchor='middle'>{:.2}</text>",
            ml + f * pw,
            h - mb + 15.0,
            mach
        );
        let alt = m.altitudes_m[ny - 1] * f;
        let _ = write!(
            svg,
            "<text x='{}' y='{:.1}' text-anchor='end'>{:.1}</text>",
            ml - 5.0,
            h - mb - f * ph + 4.0,
            alt / 1000.0
        );
    }
    let _ = write!(svg, "<text x='{}' y='{}' text-anchor='middle'>Mach</text><text transform='translate(14 {}) rotate(-90)' text-anchor='middle'>altitude (km)</text>", ml + pw / 2.0, h - 10.0, mt + ph / 2.0);
    // Colour key.
    let kx = w - mr + 15.0;
    for k in 0..20 {
        let v = vmax - (vmax - vmin) * k as f64 / 19.0;
        let _ = write!(
            svg,
            "<rect x='{kx}' y='{:.1}' width='14' height='{:.1}' fill='{}'/>",
            mt + k as f64 * ph / 20.0,
            ph / 20.0 + 0.3,
            color(v)
        );
    }
    let _ = write!(
        svg,
        "<text x='{}' y='{}'>{:.0}</text><text x='{}' y='{}'>{:.0} m/s</text></svg>",
        kx + 18.0,
        mt + 8.0,
        vmax,
        kx + 18.0,
        mt + ph,
        vmin
    );
    svg
}

/// "Performance charts" section: payload-range and the Ps map.
fn performance_html(perf: &crate::performance::Performance) -> String {
    let mut h = String::new();
    if let Some(pr) = &perf.payload_range {
        h.push_str("<h2>Payload-range</h2>");
        h.push_str(&payload_range_svg(pr));
        h.push_str("<table><tr><th>Point</th><th>Range (km)</th><th>Payload (kg)</th><th>Fuel (kg)</th><th>Takeoff (kg)</th></tr>");
        for p in &pr.points {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{:.0}</td><td>{:.0}</td><td>{:.0}</td><td>{:.0}</td></tr>",
                esc(&p.label),
                p.range_m / 1000.0,
                p.payload_kg,
                p.fuel_kg,
                p.takeoff_kg
            );
        }
        let _ = write!(h, "</table><p><i>Breguet cruise at {:.1} km and {:.0} m/s (first cruise segment, Raymer Eq. 17.23). Fixed and climb segments burn {:.1}% of takeoff weight. {}</i></p>", pr.altitude_m / 1000.0, pr.speed_ms, 100.0 * pr.overhead_fraction,
            if pr.tank_is_placeholder { format!("Max-fuel and ferry points assume a placeholder tank capacity of {} times the sized fuel; set [performance] tank_capacity.", crate::performance::TANK_CAPACITY_FACTOR) } else { format!("Max-fuel and ferry points use the tank capacity of {:.0} kg from [performance] tank_capacity.", pr.tank_kg) });
    }
    if let Some(m) = &perf.ps_map {
        h.push_str("<h2>Specific excess power</h2>");
        h.push_str(&ps_map_svg(m));
        let _ = write!(h, "<p><i>{}. Ps = V (T - D) / W at takeoff weight and sea-level static installed thrust or power with the project's lapse and drag polar (Raymer Eqs. 17.87 to 17.89). Blank cells are above the clean lift limit.</i></p>", esc(&m.summary()));
    }
    h
}

/// "Static stability" section: tail sizing, neutral point, static margin, derivatives, checks.
/// Summary of every section check, with the failing and warning ones listed first.
fn design_checks_html(d: &crate::checks::DesignChecks) -> String {
    use crate::checks::CheckStatus;
    let mut h = String::from("<h2>Design checks</h2>");
    let _ = write!(h, "<p id='design-checks'>{}.</p>", esc(&d.summary()));
    let mut rows: Vec<&crate::checks::DesignCheck> = d.checks.iter().collect();
    rows.sort_by_key(|c| match c.status {
        CheckStatus::Fail => 0,
        CheckStatus::Warn => 1,
        CheckStatus::Pass => 2,
    });
    h.push_str("<table><tr><th>Section</th><th>Check</th><th>Value</th><th>Expected</th><th>Status</th></tr>");
    for c in rows {
        let style = match c.status {
            CheckStatus::Fail => " style='color:#b00020;font-weight:bold'",
            CheckStatus::Warn => " style='color:#a05a00'",
            CheckStatus::Pass => "",
        };
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td{style}>{}</td></tr>",
            esc(&c.section),
            esc(&c.name),
            c.value_text(),
            esc(&c.range_text()),
            c.status.label()
        );
    }
    h.push_str("</table>");
    h
}

fn stability_html(s: &crate::stability::StabilityReport) -> String {
    let mut h = String::from("<h2>Static stability (design level)</h2><table>");
    for (k, v) in s.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
    for c in &s.checks {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
            esc(&c.note),
            esc(&c.name),
            c.value,
            c.range_text(),
            c.status_text()
        );
    }
    h.push_str("</table>");
    for n in &s.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Multi-mission envelope" section: one row per mission, the driving one marked.
fn multimission_html(m: &crate::multimission::MultiMissionReport) -> String {
    let mut h = String::from("<h2>Multi-mission envelope</h2><table><tr><th>Mission</th><th>W0 (kg)</th><th>Fuel (kg)</th><th>Payload (kg)</th><th>W0 / envelope</th><th>Status</th></tr>");
    for r in &m.rows {
        let f = |x: Option<f64>| x.map_or("-".into(), |x| format!("{x:.0}"));
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.0}</td><td>{}</td><td>{}</td></tr>",
            esc(&r.name),
            f(r.w0),
            f(r.fuel),
            r.payload,
            r.w0_ratio
                .map_or("-".into(), |x| format!("{:.1} %", 100.0 * x)),
            if r.drives {
                "drives the design"
            } else if r.w0.is_none() {
                "no closure"
            } else {
                "slack"
            }
        );
    }
    let _ = write!(
        h,
        "</table><p>Envelope: W0 {:.0} kg, wing area {:.2} m2, driven by {}. The design point (W/S, loading) is that of the primary solve.</p>",
        m.w0,
        m.wing_area,
        esc(&m.driver)
    );
    h
}

/// V-n diagram as an SVG: maneuver envelope, gust lines and the characteristic speeds.
pub fn vn_svg(v: &crate::loads::VnDiagram) -> String {
    let (w, hgt, ml, mr, mt, mb) = (640.0, 360.0, 52.0, 14.0, 12.0, 44.0);
    let x1 = v.vd * 1.08;
    let y1 = (v.n_max.max(v.n_limit_pos) * 1.12).max(1.5);
    let y0 = (v.n_min.min(v.n_limit_neg) * 1.12).min(-0.5);
    let sx = |x: f64| ml + x / x1 * (w - ml - mr);
    let sy = |y: f64| hgt - mb - (y - y0) / (y1 - y0) * (hgt - mt - mb);
    let mut svg = format!("<svg viewBox='0 0 {w} {hgt}' xmlns='http://www.w3.org/2000/svg' font-family='sans-serif' font-size='11' role='img' aria-label='V-n diagram'><rect x='{ml}' y='{mt}' width='{}' height='{}' fill='#fafafa' stroke='#999'/>", w - ml - mr, hgt - mt - mb);
    let pts = |l: &[crate::loads::VnPoint]| -> String {
        l.iter()
            .map(|p| format!("{:.1},{:.1} ", sx(p.v), sy(p.n)))
            .collect()
    };
    let (zx, zy) = (w - mr, sy(0.0));
    let _ = write!(
        svg,
        "<line x1='{ml}' x2='{zx}' y1='{zy:.1}' y2='{zy:.1}' stroke='#bbb'/>"
    );
    let _ = write!(
        svg,
        "<polygon points='{}' fill='#4e79a7' fill-opacity='.15' stroke='#4e79a7' stroke-width='2'><title>maneuver envelope</title></polygon>",
        pts(&v.maneuver)
    );
    for (l, name) in [
        (&v.gust_up, "positive gust"),
        (&v.gust_down, "negative gust"),
    ] {
        let _ = write!(svg, "<polyline points='{}' fill='none' stroke='#e15759' stroke-width='1.5' stroke-dasharray='6 4'><title>{name}</title></polyline>", pts(l));
    }
    for (x, name) in [
        (v.vs1, "Vs"),
        (v.va, "VA"),
        (v.vb, "VB"),
        (v.vc, "VC"),
        (v.vd, "VD"),
    ] {
        let _ = write!(svg, "<line x1='{0:.1}' x2='{0:.1}' y1='{mt}' y2='{1}' stroke='#999' stroke-dasharray='2 4'/><text x='{0:.1}' y='{2}' text-anchor='middle'>{name} {3:.0}</text>", sx(x), hgt - mb, hgt - mb + 14.0, x);
    }
    for k in 0..=4 {
        let n = y0 + (y1 - y0) * k as f64 / 4.0;
        let _ = write!(
            svg,
            "<text x='{}' y='{:.1}' text-anchor='end'>{:.1}</text>",
            ml - 5.0,
            sy(n) + 4.0,
            n
        );
    }
    let _ = write!(svg, "<text x='{:.1}' y='{}' text-anchor='middle'>Equivalent airspeed (m/s)</text><text transform='rotate(-90)' x='{:.1}' y='14' text-anchor='middle'>Load factor n</text></svg>", (ml + w - mr) / 2.0, hgt - 6.0, -(mt + hgt - mb) / 2.0);
    svg
}

/// Loads, structures, subsystems, installation, environment and aeroelastics sections.
fn depth_html(d: &crate::depth::Depth, u: UnitSystem) -> String {
    let mut h = String::new();
    for (title, _, tables) in d.groups_in(u) {
        let _ = write!(h, "<h2>{}</h2>", esc(title));
        if title.starts_with("Flight loads") {
            if let Some(v) = &d.loads {
                h.push_str(&vn_svg(v));
            }
        }
        for t in &tables {
            let _ = write!(h, "<h3>{}</h3><table>", esc(&t.title));
            if !t.header.is_empty() {
                h.push_str("<tr>");
                for c in &t.header {
                    let _ = write!(h, "<th>{}</th>", esc(c));
                }
                h.push_str("</tr>");
            }
            for row in &t.rows {
                h.push_str("<tr>");
                for c in row {
                    let _ = write!(h, "<td>{}</td>", esc(c));
                }
                h.push_str("</tr>");
            }
            h.push_str("</table>");
            for n in &t.notes {
                let _ = write!(h, "<p><i>{}</i></p>", esc(n));
            }
        }
    }
    for e in &d.errors {
        let _ = write!(h, "<p><b>Not evaluated:</b> {}</p>", esc(e));
    }
    h
}

/// "Supersonic first look" section: buildup rows, area-rule table, Mach table and checks.
fn supersonic_html(g: &crate::supersonic::SupersonicReport) -> String {
    let mut h = String::from("<h2>Supersonic first look</h2><table>");
    for (k, v) in g.rows().into_iter().take(8) {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><h3>Drag against Mach</h3><table><tr><th>Mach</th><th>Regime</th><th>CD wave</th><th>CD0</th><th>CD wave, ideal Sears-Haack</th></tr>");
    for m in &g.mach_table {
        let _ = write!(
            h,
            "<tr><td>{:.2}</td><td>{}</td><td>{:.4}</td><td>{:.4}</td><td>{:.4}</td></tr>",
            m.mach, m.regime, m.cd_wave, m.cd0, m.cd_wave_ideal
        );
    }
    h.push_str("</table><h3>Area-rule check</h3><table><tr><th>Station (m)</th><th>Area (m2)</th><th>Sears-Haack (m2)</th><th>Deviation</th></tr>");
    for s in &g.stations {
        let _ = write!(
            h,
            "<tr><td>{:.2}</td><td>{:.3}</td><td>{:.3}</td><td>{:.1} %</td></tr>",
            s.station,
            s.area,
            s.ideal_area,
            100.0 * s.deviation
        );
    }
    if let Some(o) = &g.optimization {
        h.push_str("</table><h3>Area-rule optimization</h3><table><tr><th>Station (m)</th><th>Wing (m2)</th><th>Body now (m2)</th><th>Body optimized (m2)</th><th>Total optimized (m2)</th></tr>");
        for s in &o.rows {
            let _ = write!(
                h,
                "<tr><td>{:.2}</td><td>{:.3}</td><td>{:.3}</td><td>{:.3}</td><td>{:.3}</td></tr>",
                s.station, s.wing, s.body, s.body_optimized, s.total_optimized
            );
        }
    }
    h.push_str("</table><table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
    for c in &g.checks {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
            esc(&c.note),
            esc(&c.name),
            c.value,
            c.range_text(),
            c.status_text()
        );
    }
    h.push_str("</table>");
    for n in &g.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Concept down-select" section: weights, AHP consistency and the ranked concepts.
fn concepts_html(c: &crate::concepts::ConceptsReport) -> String {
    let mut h = String::from("<h2>Concept down-select</h2><table>");
    for (k, v) in c.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Rank</th><th>Concept</th>");
    for f in &c.functions {
        let _ = write!(h, "<th>{}</th>", esc(f));
    }
    h.push_str("<th>+</th><th>-</th><th>S</th><th>Weighted</th></tr>");
    for r in c.concepts.iter().take(25) {
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}{}</td>",
            r.rank,
            esc(&r.id),
            if r.is_datum { " (datum)" } else { "" }
        );
        for o in &r.options {
            let _ = write!(h, "<td>{}</td>", esc(o));
        }
        let _ = write!(
            h,
            "<td>{}</td><td>{}</td><td>{}</td><td>{:+.3}</td></tr>",
            r.plus, r.minus, r.same, r.weighted_total
        );
    }
    h.push_str("</table>");
    if c.concepts.len() > 25 {
        let _ = write!(
            h,
            "<p><i>Top 25 of {} shown; all are in concepts.csv.</i></p>",
            c.concepts.len()
        );
    }
    for n in &c.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Requirements derivation (QFD)" section: need weights, ranked characteristics, roof conflicts.
fn qfd_html(q: &crate::qfd::QfdReport) -> String {
    let mut h = String::from("<h2>Requirements derivation (QFD)</h2><table>");
    for (k, v) in q.rows().into_iter().take(1) {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Customer need</th><th>Weight</th><th>Share</th></tr>");
    for n in &q.needs {
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{:.1} %</td></tr>",
            esc(&n.name),
            n.weight,
            100.0 * n.relative
        );
    }
    h.push_str(
        "</table><table><tr><th>Rank</th><th>Characteristic</th><th>Direction</th><th>Unit</th>\
         <th>Target</th><th>Maps to</th><th>Absolute</th><th>Relative</th>",
    );
    for n in &q.needs {
        let _ = write!(h, "<th>{}</th>", esc(&n.name));
    }
    h.push_str("</tr>");
    for &j in &q.ranked {
        let c = &q.characteristics[j];
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.1}</td><td>{:.1} %</td>",
            c.rank,
            esc(&c.name),
            c.direction.text(),
            esc(&c.unit),
            esc(&c.target),
            esc(&c.maps_to),
            c.absolute,
            100.0 * c.relative
        );
        for row in &q.matrix {
            let _ = write!(h, "<td>{}</td>", row[j]);
        }
        h.push_str("</tr>");
    }
    h.push_str("</table>");
    if !q.correlations.is_empty() {
        h.push_str(
            "<table><tr><th>Roof: characteristic</th><th>with</th><th>Correlation</th></tr>",
        );
        for c in &q.correlations {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{}</td><td>{}{}</td></tr>",
                esc(&c.a),
                esc(&c.b),
                c.label,
                if c.conflict { " (trade-off)" } else { "" }
            );
        }
        h.push_str("</table>");
    }
    for n in &q.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h.push_str("<p><i>Weights and matrix cells are judgement (Ullman Ch. 6); treat the ranking as guidance.</i></p>");
    h
}

/// "Aircraft family" section: one row per variant against the sized base.
fn family_html(f: &crate::family::FamilyReport) -> String {
    let mut h = format!(
        "<h2>Aircraft family</h2><p>Base: W0 {:.0} kg, wing area {:.2} m2, W/S {:.0} N/m2, loading {:.4}.</p><table><tr><th>Variant</th><th>Payload (kg)</th><th>W0 (kg)</th><th>W/S (N/m2)</th><th>Required T/W</th><th>Available T/W</th><th>Commonality</th><th>W0 vs dedicated</th><th>Fuel vs dedicated</th><th>Checks</th></tr>",
        f.base_w0, f.base_wing_area, f.base_ws, f.base_loading
    );
    let n = |x: Option<f64>, d: usize| x.map_or("-".into(), |x| format!("{x:.d$}"));
    let pc = |x: Option<f64>| x.map_or("-".into(), |x| format!("{:+.1} %", 100.0 * x));
    for r in &f.rows {
        let status = if r.w0.is_none() {
            "no closure"
        } else if !r.ws_ok {
            "W/S over limit"
        } else if !r.thrust_ok {
            "thrust short"
        } else {
            "ok"
        };
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{:.0}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&r.name),
            r.payload,
            n(r.w0, 0),
            n(r.ws, 0),
            n(r.required_loading, 4),
            n(r.available_loading, 4),
            r.commonality
                .map_or("-".into(), |x| format!("{:.1} %", 100.0 * x)),
            pc(r.w0_penalty),
            pc(r.fuel_penalty),
            status
        );
    }
    h.push_str("</table><p>Each variant is closed with the base weight model; the dedicated reference keeps the base W/S and T/W. Stretch mass, systems sharing and payload per seat are placeholder inputs.</p>");
    h
}

/// "Weight and balance" section: loading table, CG envelope plot, limits and checks.
fn balance_html(b: &crate::balance::BalanceReport, u: UnitSystem) -> String {
    let mut h = String::from("<h2>Weight and balance</h2><table>");
    for (k, v) in b.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table>");
    h.push_str(&balance_svg(b, u));
    h.push_str("<table><tr><th>Loading</th><th>Mass</th><th>CG station</th><th>CG</th></tr>");
    for st in &b.sequence {
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.1} % MAC</td></tr>",
            esc(&st.name),
            u.fmt(Dim::Mass, st.mass),
            u.fmt(Dim::Length, st.station),
            100.0 * st.cg_mac
        );
    }
    h.push_str("</table><table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
    for c in &b.checks {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
            esc(&c.note),
            esc(&c.name),
            c.value,
            c.range_text(),
            c.status_text()
        );
    }
    h.push_str("</table>");
    for n in &b.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Electric and hybrid powertrain" section: architecture comparison, segment power and checks.
fn powertrain_html(r: &crate::powertrain::PowertrainReport) -> String {
    let mut h = String::from("<h2>Electric and hybrid powertrain</h2><table>");
    for (k, v) in r.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Architecture</th><th>Takeoff mass</th><th>Change</th><th>Battery</th><th>Motor</th><th>Inverter</th><th>Engine</th><th>Fuel</th></tr>");
    for c in &r.cases {
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{:.0} kg</td><td>{:+.1} %</td><td>{:.0} kg</td><td>{:.0} kg</td><td>{:.0} kg</td><td>{:.0} kg</td><td>{:.0} kg</td></tr>",
            esc(&c.name),
            c.w0_kg,
            c.delta_w0_pct,
            c.battery_kg,
            c.motor_kg,
            c.inverter_kg,
            c.engine_kg + c.generator_kg,
            c.fuel_kg
        );
    }
    h.push_str("</table><table><tr><th>Segment</th><th>Time</th><th>L/D</th><th>Shaft power</th><th>Battery power</th><th>Battery energy</th></tr>");
    for s in &r.segments {
        let opt = |v: Option<f64>, f: &dyn Fn(f64) -> String| v.map_or("-".to_string(), f);
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.0} Wh</td></tr>",
            esc(&s.name),
            opt(s.duration_s, &|t| format!("{:.2} h", t / 3600.0)),
            opt(s.l_over_d, &|v| format!("{v:.1}")),
            opt(s.shaft_kw, &|v| format!("{v:.1} kW")),
            opt(s.battery_kw, &|v| format!("{v:.1} kW")),
            s.battery_wh
        );
    }
    h.push_str("</table><table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
    for c in &r.checks {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
            esc(&c.note),
            esc(&c.name),
            c.value,
            c.range_text(),
            c.status_text()
        );
    }
    h.push_str("</table>");
    for n in &r.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Solar energy balance" section: closure table, seasonal table and checks.
fn solar_html(r: &crate::solar::SolarReport) -> String {
    let mut h = String::from("<h2>Solar energy balance</h2><table>");
    for (k, v) in r.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Day</th><th>Day length</th><th>Solar energy</th><th>Margin</th><th>Cell coverage to close</th></tr>");
    for s in &r.seasonal {
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{:.1} h</td><td>{:.0} Wh</td><td>{}</td><td>{}</td></tr>",
            s.day_of_year,
            s.day_length_h,
            s.solar_wh,
            if s.margin > 1.0e5 {
                "no battery use".to_string()
            } else {
                format!("{:.2}", s.margin)
            },
            s.required_coverage
                .map_or("not possible".to_string(), |c| format!(
                    "{:.0} %",
                    100.0 * c
                ))
        );
    }
    h.push_str("</table><table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
    for c in &r.checks {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
            esc(&c.note),
            esc(&c.name),
            c.value,
            c.range_text(),
            c.status_text()
        );
    }
    h.push_str("</table>");
    for n in &r.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "IR signature" section: flight condition, band intensities, detection ranges and checks.
fn ir_signature_html(g: &crate::ir_signature::IrSignatureReport) -> String {
    let mut h = String::from("<h2>IR signature</h2><table>");
    for (k, v) in g.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table>");
    if !g.checks.is_empty() {
        h.push_str("<table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
        for c in &g.checks {
            let _ = write!(
                h,
                "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
                esc(&c.note),
                esc(&c.name),
                c.value,
                c.range_text(),
                c.status_text()
            );
        }
        h.push_str("</table>");
    }
    for n in &g.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Landing gear" section: layout rows and checks.
fn landing_gear_html(g: &crate::landing_gear::LandingGearReport) -> String {
    let mut h = String::from("<h2>Landing gear</h2><table>");
    for (k, v) in g.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
    for c in &g.checks {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
            esc(&c.note),
            esc(&c.name),
            c.value,
            c.range_text(),
            c.status_text()
        );
    }
    h.push_str("</table>");
    for n in &g.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Carrier and austere-field operations" section: rows, checks and notes.
fn carrier_html(g: &crate::carrier::CarrierReport) -> String {
    let mut h = String::from("<h2>Carrier and austere-field operations</h2><table>");
    for (k, v) in g.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Check</th><th>Value</th><th>Range</th><th>Result</th></tr>");
    for c in &g.checks {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.3}</td><td>{}</td><td>{}</td></tr>",
            esc(&c.note),
            esc(&c.name),
            c.value,
            c.range_text(),
            c.status_text()
        );
    }
    h.push_str("</table>");
    for n in &g.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Materials trade" section: baseline rows, one line per material and notes.
fn materials_html(m: &crate::materials::MaterialsReport) -> String {
    let mut h = String::from("<h2>Materials trade</h2><table>");
    for (k, v) in m.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Material</th><th>Density (kg/m3)</th><th>Ftu (MPa)</th><th>E (GPa)</th><th>Wing box (kg)</th><th>Fuselage (kg)</th><th>Structure (kg)</th><th>% of W0</th><th>Structure change (kg)</th><th>Takeoff mass change (kg)</th><th>Takeoff mass change</th><th>Relative cost index</th></tr>");
    for r in &m.rows {
        let _ = write!(
            h,
            "<tr title=\"{}\"><td>{}</td><td>{:.0}</td><td>{:.0}</td><td>{:.1}</td><td>{:.1}</td><td>{:.1}</td><td>{:.1}</td><td>{:.1}</td><td>{:+.1}</td><td>{:+.1}</td><td>{:+.1} %</td><td>{:.2}</td></tr>",
            esc(&r.source),
            esc(&r.label),
            r.density_kg_m3,
            r.ftu_mpa,
            r.modulus_mpa / 1000.0,
            r.wing_box_kg,
            r.fuselage_kg,
            r.structure_kg,
            100.0 * r.structure_fraction,
            r.delta_structure_kg,
            r.delta_w0_kg,
            r.delta_w0_pct,
            r.cost_index
        );
    }
    h.push_str("</table>");
    for n in &m.notes {
        let _ = write!(h, "<p><i>{}</i></p>", esc(n));
    }
    h
}

/// "Decision log" section: newest first.
fn decisions_html(d: &crate::decisions::DecisionLog) -> String {
    let mut h = String::from("<h2>Decision log</h2><table>");
    for (k, v) in d.rows() {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(&k), esc(&v));
    }
    h.push_str("</table><table><tr><th>Date</th><th>Status</th><th>Decision</th><th>Choice</th><th>Alternatives</th><th>Rationale</th><th>Affects</th></tr>");
    for r in &d.entries {
        let e = &r.entry;
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&e.date),
            e.status.label(),
            esc(&e.title),
            esc(&e.choice),
            esc(&e.alternatives.join("; ")),
            esc(&e.rationale),
            esc(&e.affects.join(", "))
        );
    }
    h.push_str("</table>");
    h
}

/// "Design space" section: range explored per variable and the best value per metric with the
/// constraint active there (from the trade-study candidates).
fn design_space_html(d: &crate::design_space::DesignSpace, u: UnitSystem) -> String {
    let mut h = format!(
        "<h2>Design space</h2><p>{} feasible candidates from the constraint diagram sweep.</p>",
        d.candidates
    );
    for (head, rows) in [d.variable_table(u), d.metric_table(u)] {
        h.push_str("<table><tr>");
        for c in &head {
            let _ = write!(h, "<th>{}</th>", esc(c));
        }
        h.push_str("</tr>");
        for r in &rows {
            h.push_str("<tr>");
            for c in r {
                let _ = write!(h, "<td>{}</td>", esc(c));
            }
            h.push_str("</tr>");
        }
        h.push_str("</table>");
    }
    h.push_str("<p><i>Ranges are limited to the [sweep] grid. A constraint is active when its requirement is within 0.5 % of the required loading (or W/S is within 0.5 % of a wing-loading limit).</i></p>");
    h
}

/// Weight-c.g. excursion diagram (Roskam Part II Fig. 10.2, Raymer Fig. 15.1): CG as a fraction
/// of the MAC on the horizontal axis, mass on the vertical, the loading sequence as a line, the
/// envelope of every loading state shaded and the forward and aft limits dashed.
fn balance_svg(b: &crate::balance::BalanceReport, u: UnitSystem) -> String {
    let (w, hgt, ml, mr, mt, mb) = (640.0, 360.0, 62.0, 14.0, 12.0, 44.0);
    let mut xs: Vec<f64> = b.envelope.iter().map(|p| p.0).collect();
    xs.extend(b.sequence.iter().map(|s| s.cg_mac));
    xs.extend(
        b.forward_limit
            .iter()
            .chain(b.aft_limit.iter())
            .map(|l| l.cg_mac),
    );
    let ms: Vec<f64> = b
        .envelope
        .iter()
        .map(|p| p.1)
        .chain(b.sequence.iter().map(|s| s.mass))
        .collect();
    let (x0, x1) = xs
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, c), v| (a.min(*v), c.max(*v)));
    let (m0, m1) = ms
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, c), v| (a.min(*v), c.max(*v)));
    let pad = ((x1 - x0) * 0.1).max(0.02);
    let (x0, x1) = (x0 - pad, x1 + pad);
    let (m0, m1) = ((m0 * 0.9).max(0.0), m1 * 1.05);
    let sx = |v: f64| ml + (v - x0) / (x1 - x0) * (w - ml - mr);
    let sy = |v: f64| hgt - mb - (v - m0) / (m1 - m0).max(1e-9) * (hgt - mt - mb);
    let mut svg = format!("<svg viewBox='0 0 {w} {hgt}' xmlns='http://www.w3.org/2000/svg' font-family='sans-serif' font-size='11'><rect x='{ml}' y='{mt}' width='{}' height='{}' fill='#fafafa' stroke='#999'/>", w - ml - mr, hgt - mt - mb);
    let poly: String = b
        .envelope
        .iter()
        .map(|p| format!("{:.1},{:.1} ", sx(p.0), sy(p.1)))
        .collect();
    let _ = write!(
        svg,
        "<polygon points='{poly}' fill='#4e79a7' fill-opacity='.18' stroke='#4e79a7'/>"
    );
    for (l, col, name) in [
        (&b.forward_limit, "#e15759", "forward limit"),
        (&b.aft_limit, "#e15759", "aft limit"),
    ] {
        if let Some(l) = l {
            let _ = write!(svg, "<line x1='{0:.1}' x2='{0:.1}' y1='{mt}' y2='{1}' stroke='{col}' stroke-width='2' stroke-dasharray='6 4'/><text x='{0:.1}' y='{2}' fill='{col}' text-anchor='middle'>{name} {3:.0}%</text>", sx(l.cg_mac), hgt - mb, hgt - mb + 28.0, 100.0 * l.cg_mac);
        }
    }
    let line: String = b
        .sequence
        .iter()
        .map(|s| format!("{:.1},{:.1} ", sx(s.cg_mac), sy(s.mass)))
        .collect();
    let _ = write!(
        svg,
        "<polyline points='{line}' fill='none' stroke='#f28e2b' stroke-width='2'/>"
    );
    for s in &b.sequence {
        let _ = write!(
            svg,
            "<circle cx='{:.1}' cy='{:.1}' r='3' fill='#f28e2b'><title>{}</title></circle>",
            sx(s.cg_mac),
            sy(s.mass),
            esc(&format!(
                "{}: {:.1} % MAC, {}",
                s.name,
                100.0 * s.cg_mac,
                u.fmt(Dim::Mass, s.mass)
            ))
        );
    }
    for k in 0..=4 {
        let v = x0 + (x1 - x0) * k as f64 / 4.0;
        let _ = write!(
            svg,
            "<text x='{:.1}' y='{}' text-anchor='middle'>{:.0}%</text>",
            sx(v),
            hgt - mb + 14.0,
            100.0 * v
        );
        let m = m0 + (m1 - m0) * k as f64 / 4.0;
        let _ = write!(
            svg,
            "<text x='{}' y='{:.1}' text-anchor='end'>{}</text>",
            ml - 4.0,
            sy(m) + 4.0,
            esc(&u.fmt(Dim::Mass, m))
        );
    }
    let _ = write!(svg, "<text x='{}' y='{}' text-anchor='middle'>CG, % MAC from the MAC leading edge (orange: loading sequence, blue: every loading state)</text></svg>", (ml + w - mr) / 2.0, hgt - 4.0);
    svg
}

pub fn html(p: &Project, s: &Solution, u: UnitSystem) -> String {
    html_with(p, s, u, None)
}

/// [`html`] plus the optional design-space section (computed from a trade study, so it is
/// not part of [`Solution`]).
pub fn html_with(
    p: &Project,
    s: &Solution,
    u: UnitSystem,
    design_space: Option<&crate::design_space::DesignSpace>,
) -> String {
    let mut h = String::new();
    let _ = write!(h, "<!doctype html><meta charset='utf-8'><title>{0}</title><style>body{{font:14px/1.4 sans-serif;max-width:900px;margin:24px auto;padding:0 12px}}table{{border-collapse:collapse;margin:8px 0}}td,th{{border:1px solid #ccc;padding:3px 8px;text-align:right}}th:first-child,td:first-child{{text-align:left}}h2{{margin-top:22px;border-bottom:1px solid #ddd}}</style><h1>{0}</h1>", esc(&s.name));
    let _ = write!(
        h,
        "<p>Objective: minimum {}. Units: {:?}. Generated by AVIDES {}.</p>",
        s.objective_label,
        u,
        env!("CARGO_PKG_VERSION")
    );
    if let Some(r) = &s.run_info {
        let _ = write!(h, "<p><small>Run: {}</small></p>", esc(&r.one_line()));
    }
    for n in &s.notes {
        let _ = write!(h, "<p><i>Note: {}</i></p>", esc(n));
    }
    if !s.design_checks.is_empty() {
        h.push_str(&design_checks_html(&s.design_checks));
    }
    h.push_str("<h2>Constraint diagram</h2>");
    h.push_str(&diagram_svg(p, s, u));
    match &s.design {
        None => h.push_str("<p><b>No feasible design point found.</b> Check constraints, weights and sweep range.</p>"),
        Some(d) => {
            let inst_dim = if p.propulsion.is_propeller() { "W" } else { "N" };
            let installed = if inst_dim == "W" { format!("{:.0} kW", d.installed / 1000.0) } else { u.fmt(Dim::Force, d.installed) };
            h.push_str("<h2>Design point</h2><table>");
            let _ = write!(h, "<tr><td>Wing loading</td><td>{}</td></tr>", u.fmt(Dim::WingLoading, d.ws));
            let _ = write!(h, "<tr><td>{}</td><td>{:.3}</td></tr>", esc(&s.axis_label), d.loading);
            let _ = write!(h, "<tr><td>Takeoff weight</td><td>{}</td></tr>", u.fmt(Dim::Mass, d.sized.w0));
            let _ = write!(h, "<tr><td>Wing area</td><td>{}</td></tr>", u.fmt(Dim::Area, d.wing_area));
            let _ = write!(h, "<tr><td>Sea-level static {}</td><td>{}</td></tr>", if inst_dim == "W" { "power" } else { "thrust" }, installed);
            let _ = write!(h, "<tr><td>Active constraints</td><td>{}</td></tr></table>", esc(&d.active.join(", ")));
            h.push_str("<h2>Weight buildup</h2>");
            h.push_str(&weight_bar(d, u));
            h.push_str("<table><tr><th>Item</th><th>Mass</th><th>Fraction</th></tr>");
            for (n, v) in [("Payload + crew", d.sized.payload), ("Fuel (incl. reserve)", d.sized.fuel), ("Wing", d.sized.wing), ("Engines", d.sized.engine), ("Fuselage, systems, other", d.sized.fixed), ("Weight growth margin", d.sized.growth), ("Takeoff total", d.sized.w0)].into_iter().filter(|(n, v)| *n != "Weight growth margin" || *v > 0.0) {
                let _ = write!(h, "<tr><td>{n}</td><td>{}</td><td>{:.1}%</td></tr>", u.fmt(Dim::Mass, v), 100.0 * v / d.sized.w0);
            }
            h.push_str("</table>");
            if let Some(b) = &s.component_weights {
                h.push_str(&buildup_html(b, d.sized.empty));
            }
            if let Some(st) = &s.stability {
                h.push_str(&stability_html(st));
            }
            if let Some(dp) = &s.depth {
                h.push_str(&depth_html(dp, u));
            }
            if let Some(perf) = &s.performance {
                h.push_str(&performance_html(perf));
            }
            if let Some(m) = &s.multimission {
                h.push_str(&multimission_html(m));
            }
            if let Some(f) = &s.family {
                h.push_str(&family_html(f));
            }
            if let Some(g) = &s.supersonic {
                h.push_str(&supersonic_html(g));
            }
            if let Some(m) = &s.materials {
                h.push_str(&materials_html(m));
            }
            if let Some(c) = &s.concepts {
                h.push_str(&concepts_html(c));
            }
            if let Some(d) = &s.decisions {
                h.push_str(&decisions_html(d));
            }
            if let Some(d) = design_space {
                h.push_str(&design_space_html(d, u));
            }
            if let Some(q) = &s.qfd {
                h.push_str(&qfd_html(q));
            }
            if let Some(b) = &s.balance {
                h.push_str(&balance_html(b, u));
            }
            if let Some(g) = &s.landing_gear {
                h.push_str(&landing_gear_html(g));
            }
            if let Some(g) = &s.ir_signature {
                h.push_str(&ir_signature_html(g));
            }
            if let Some(c) = &s.carrier {
                h.push_str(&carrier_html(c));
            }
            if let Some(sr) = &s.solar {
                h.push_str(&solar_html(sr));
            }
            if let Some(pt) = &s.powertrain {
                h.push_str(&powertrain_html(pt));
            }
            if let Some(e) = &s.engine {
                h.push_str(&engine_html(e));
            }
            h.push_str("<h2>Mission</h2><table><tr><th>Segment</th><th>Wf/Wi</th><th>L/D</th></tr>");
            for sg in &d.sized.mission.segments {
                let _ = write!(h, "<tr><td>{}</td><td>{:.4}</td><td>{}</td></tr>", esc(&sg.name), sg.fraction, sg.l_over_d.map_or("-".into(), |v| format!("{v:.1}")));
            }
            h.push_str("</table><h2>Constraints at the design point</h2><table><tr><th>Constraint</th><th>Required</th><th>Margin</th></tr>");
            for (n, v) in &d.per_constraint {
                match v {
                    Some(v) => {
                        let _ = write!(h, "<tr><td>{}</td><td>{:.3}</td><td>{:+.1}%</td></tr>", esc(n), v, 100.0 * (d.loading - v) / d.loading);
                    }
                    None => {
                        let _ = write!(h, "<tr><td>{}</td><td>unreachable</td><td>-</td></tr>", esc(n));
                    }
                }
            }
            h.push_str("</table>");
        }
    }
    h.push_str(&military_html(p, s));
    let rows = crate::compliance::matrix(p, s);
    if !rows.is_empty() {
        let (met, total) = crate::compliance::tally(&rows);
        let _ = write!(h, "<h2>Compliance matrix</h2><p>{met} of {total} requirements met at the design point.</p><table><tr><th>Requirement</th><th>Source</th><th>Basis</th><th>Required</th><th>Provided</th><th>Margin</th><th>Status</th></tr>");
        for r in &rows {
            let name = if r.requirement.is_empty() {
                r.constraint.clone()
            } else {
                format!("{} ({})", r.constraint, r.requirement)
            };
            let fmt = |v: Option<f64>| v.map(|v| format!("{v:.3}")).unwrap_or_else(|| "-".into());
            let _ = write!(h, "<tr><td style='text-align:left'>{}</td><td style='text-align:left'>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", esc(&name), esc(&r.source), r.basis, fmt(r.required), fmt(r.provided), crate::compliance::margin_text(r.margin), r.status.label());
        }
        h.push_str("</table><p><i>Required and provided are thrust or power loading (or W/S in N/m2 for wing-loading limits). Margin is provided over required. Basis: spec = value printed in the cited specification; derived = restated from spec values; program = defined by the program; regulation = named in the constraint; user = no citation.</i></p>");
    }
    h
}
