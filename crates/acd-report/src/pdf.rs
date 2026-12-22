//! Design-summary (one page) and full buildup (multi-page) PDF reports.

use crate::full::pdf::ascii;
use crate::pdfw::{fit, text_width, Doc, Font, Page, Rgb, A4};
use crate::view::*;
use acd_core::solve::DesignPoint;

pub(crate) const INK: Rgb = Rgb(0.12, 0.16, 0.22);
pub(crate) const MUTED: Rgb = Rgb(0.42, 0.45, 0.50);
pub(crate) const RULE: Rgb = Rgb(0.82, 0.84, 0.86);
const GRID: Rgb = Rgb(0.92, 0.93, 0.94);
pub(crate) const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);
const GREEN: Rgb = Rgb(0.20, 0.55, 0.30);
pub(crate) const RED: Rgb = Rgb(0.75, 0.18, 0.18);
pub(crate) const STRIPE: Rgb = Rgb(0.965, 0.97, 0.98);
pub(crate) const MX: f64 = 36.0;

pub(crate) fn accent() -> Rgb {
    Rgb::hex(0x1f3a5f)
}
fn palette(k: usize) -> Rgb {
    const P: [u32; 8] = [
        0x4e79a7, 0xf28e2b, 0x59a14f, 0xe15759, 0xb07aa1, 0x76b7b2, 0xc9a227, 0x9c755f,
    ];
    Rgb::hex(P[k % 8])
}
fn weight_color(k: usize) -> Rgb {
    const P: [u32; 5] = [0x4e79a7, 0xf28e2b, 0x59a14f, 0xe15759, 0x9aa5b1];
    Rgb::hex(P[k % 5])
}

pub(crate) fn wrap(s: &str, font: Font, size: f64, maxw: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let cand = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if text_width(&cand, font, size) > maxw && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

struct Col {
    head: String,
    w: f64,
    right: bool,
}
fn col(head: impl Into<String>, w: f64, right: bool) -> Col {
    Col {
        head: head.into(),
        w,
        right,
    }
}
struct Row {
    cells: Vec<String>,
    bold: bool,
    color: Option<Rgb>,
}
impl Row {
    fn new(cells: Vec<String>) -> Row {
        Row {
            cells,
            bold: false,
            color: None,
        }
    }
}

/// Draw a table; returns the y below it.
fn table(pg: &mut Page, x: f64, y: f64, cols: &[Col], rows: &[Row], rh: f64, size: f64) -> f64 {
    let total: f64 = cols.iter().map(|c| c.w).sum();
    pg.rect(x, y, total, rh + 1.0, Some(accent()), None);
    let mut cx = x;
    for c in cols {
        if c.right {
            pg.text_right(
                cx + c.w - 4.0,
                y + rh - 3.0,
                &c.head,
                Font::Bold,
                size,
                WHITE,
            );
        } else {
            pg.text(cx + 4.0, y + rh - 3.0, &c.head, Font::Bold, size, WHITE);
        }
        cx += c.w;
    }
    let mut yy = y + rh + 1.0;
    for (i, r) in rows.iter().enumerate() {
        if i % 2 == 1 {
            pg.rect(x, yy, total, rh, Some(STRIPE), None);
        }
        let mut cx = x;
        for (c, cell) in cols.iter().zip(&r.cells) {
            let f = if r.bold { Font::Bold } else { Font::Regular };
            let t = fit(cell, f, size, c.w - 8.0);
            let col = r.color.unwrap_or(INK);
            if c.right {
                pg.text_right(cx + c.w - 4.0, yy + rh - 3.0, &t, f, size, col);
            } else {
                pg.text(cx + 4.0, yy + rh - 3.0, &t, f, size, col);
            }
            cx += c.w;
        }
        yy += rh;
    }
    pg.line(x, yy, x + total, yy, RULE, 0.6);
    yy
}

pub(crate) fn section(pg: &mut Page, x: f64, y: f64, w: f64, title: &str) -> f64 {
    pg.text(x, y + 8.0, &title.to_uppercase(), Font::Bold, 8.0, accent());
    pg.line(x, y + 12.0, x + w, y + 12.0, RULE, 0.6);
    y + 18.0
}

fn tiles(pg: &mut Page, x: f64, y: f64, w: f64, items: &[(String, String)]) {
    let gap = 6.0;
    let tw = (w - gap * (items.len() as f64 - 1.0)) / items.len() as f64;
    for (i, (l, v)) in items.iter().enumerate() {
        let tx = x + i as f64 * (tw + gap);
        pg.rect(tx, y, tw, 40.0, Some(STRIPE), Some((RULE, 0.5)));
        pg.rect(tx, y, 3.0, 40.0, Some(palette(i)), None);
        pg.text(
            tx + 9.0,
            y + 13.0,
            &l.to_uppercase(),
            Font::Bold,
            6.5,
            MUTED,
        );
        pg.text(
            tx + 9.0,
            y + 31.0,
            &fit(v, Font::Bold, 12.5, tw - 12.0),
            Font::Bold,
            12.5,
            INK,
        );
    }
}

struct Plot {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}
impl Plot {
    fn px(&self, v: f64) -> f64 {
        self.x + (v - self.x0) / (self.x1 - self.x0) * self.w
    }
    fn py(&self, v: f64) -> f64 {
        self.y + self.h - (v - self.y0) / (self.y1 - self.y0) * self.h
    }
}

#[allow(clippy::too_many_arguments)]
fn axes(
    pg: &mut Page,
    pl: &Plot,
    xscale: f64,
    xdec: usize,
    ydec: usize,
    xlabel: &str,
    ylabel: &str,
    grid: bool,
) {
    let xt = nice_ticks(pl.x0 * xscale, pl.x1 * xscale, 6);
    let yt = nice_ticks(pl.y0, pl.y1, 5);
    for t in &xt {
        let x = pl.px(t / xscale);
        if grid {
            pg.line(x, pl.y, x, pl.y + pl.h, GRID, 0.5);
        }
        pg.line(x, pl.y + pl.h, x, pl.y + pl.h + 3.0, MUTED, 0.6);
        pg.text_center(
            x,
            pl.y + pl.h + 11.0,
            &num(*t, xdec),
            Font::Regular,
            7.0,
            MUTED,
        );
    }
    for t in &yt {
        let y = pl.py(*t);
        if grid {
            pg.line(pl.x, y, pl.x + pl.w, y, GRID, 0.5);
        }
        pg.line(pl.x - 3.0, y, pl.x, y, MUTED, 0.6);
        pg.text_right(
            pl.x - 5.0,
            y + 2.5,
            &num(*t, ydec),
            Font::Regular,
            7.0,
            MUTED,
        );
    }
    pg.rect(pl.x, pl.y, pl.w, pl.h, None, Some((MUTED, 0.7)));
    pg.text_center(
        pl.x + pl.w / 2.0,
        pl.y + pl.h + 23.0,
        xlabel,
        Font::Regular,
        7.5,
        INK,
    );
    pg.text_vertical(
        pl.x - 29.0,
        pl.y + pl.h / 2.0,
        ylabel,
        Font::Regular,
        7.5,
        INK,
    );
}

/// Constraint diagram. `(x, y, w, h)` is the full area including axis labels.
pub(crate) fn diagram(pg: &mut Page, r: &ReportInput, x: f64, y: f64, w: f64, h: f64) {
    let s = r.solution;
    let ws_min = s.curve.first().map_or(0.0, |c| c.ws);
    let ws_max = s.curve.last().map_or(1.0, |c| c.ws);
    let ymax = s.surface.loading.last().copied().unwrap_or(1.0).max(1e-9);
    let pl = Plot {
        x: x + 34.0,
        y: y + 4.0,
        w: w - 40.0,
        h: h - 32.0,
        x0: ws_min,
        x1: ws_max.max(ws_min * 1.0001),
        y0: 0.0,
        y1: ymax,
    };
    let (scale, unit) = r.ws(1.0);
    pg.rect(pl.x, pl.y, pl.w, pl.h, Some(WHITE), None);
    // Feasible region: above the envelope, split into contiguous runs.
    pg.save();
    pg.alpha(0.25);
    let mut run: Vec<(f64, f64)> = Vec::new();
    let flush = |pg: &mut Page, run: &mut Vec<(f64, f64)>| {
        if run.len() > 1 {
            let mut poly = run.clone();
            poly.push((run.last().unwrap().0, pl.y));
            poly.push((run[0].0, pl.y));
            pg.polygon(&poly, GREEN);
        }
        run.clear();
    };
    for c in &s.curve {
        match c.required {
            Some(v) => run.push((pl.px(c.ws), pl.py(v.min(ymax)))),
            None => flush(pg, &mut run),
        }
    }
    flush(pg, &mut run);
    pg.restore();
    axes(
        pg,
        &pl,
        scale,
        0,
        2,
        &format!("Wing loading W/S ({unit})"),
        &s.axis_label,
        true,
    );
    pg.save();
    pg.clip_rect(pl.x, pl.y, pl.w, pl.h);
    for k in 0..s.constraint_names.len() {
        let pts: Vec<(f64, f64)> = s
            .curve
            .iter()
            .filter_map(|c| {
                c.per_constraint
                    .get(k)
                    .copied()
                    .flatten()
                    .map(|v| (pl.px(c.ws), pl.py(v.min(ymax * 1.5))))
            })
            .collect();
        pg.polyline(&pts, palette(k), 1.3);
    }
    let env: Vec<(f64, f64)> = s
        .curve
        .iter()
        .filter_map(|c| c.required.map(|v| (pl.px(c.ws), pl.py(v.min(ymax * 1.5)))))
        .collect();
    pg.polyline(&env, INK, 0.8);
    for (name, lim) in &s.wing_loading_limits {
        if *lim <= ws_max * 1.0001 && *lim >= ws_min {
            let drv = Some(name) == s.wing_loading_driver.as_ref();
            let col = if drv { RED } else { MUTED };
            pg.dash(4.0, 3.0);
            pg.line(pl.px(*lim), pl.y, pl.px(*lim), pl.y + pl.h, col, 1.2);
            pg.dash(0.0, 0.0);
        }
    }
    pg.restore();
    for (name, lim) in &s.wing_loading_limits {
        if *lim <= ws_max * 1.0001 && *lim >= ws_min {
            let drv = Some(name) == s.wing_loading_driver.as_ref();
            pg.text_vertical(
                pl.px(*lim) - 5.0,
                pl.y + pl.h * 0.5,
                &fit(name, Font::Regular, 6.5, pl.h * 0.9),
                Font::Regular,
                6.5,
                if drv { RED } else { MUTED },
            );
        }
    }
    if let Some(d) = &s.design {
        let (dx, dy) = (pl.px(d.ws), pl.py(d.loading));
        pg.dash(2.0, 2.0);
        pg.line(dx, dy, dx, pl.y + pl.h, INK, 0.5);
        pg.line(pl.x, dy, dx, dy, INK, 0.5);
        pg.dash(0.0, 0.0);
        pg.circle(dx, dy, 5.0, WHITE, Some(INK));
        pg.circle(dx, dy, 2.6, INK, None);
        let label = format!(
            "W/S {}  {} {}",
            num(r.ws(d.ws).0, 1),
            if r.propeller() { "P/W" } else { "T/W" },
            num(d.loading, 3)
        );
        let lw = text_width(&label, Font::Bold, 7.0);
        let lx = if dx + 10.0 + lw > pl.x + pl.w {
            dx - 10.0 - lw
        } else {
            dx + 10.0
        };
        pg.rect(
            lx - 2.0,
            dy - 17.0,
            lw + 4.0,
            10.0,
            Some(WHITE),
            Some((RULE, 0.4)),
        );
        pg.text(lx, dy - 9.5, &label, Font::Bold, 7.0, INK);
    }
}

/// Legend for the diagram; returns its height.
pub(crate) fn diagram_legend(pg: &mut Page, r: &ReportInput, x: f64, y: f64, w: f64) -> f64 {
    let s = r.solution;
    let mut items: Vec<(Rgb, String, u8)> = s
        .constraint_names
        .iter()
        .enumerate()
        .map(|(k, n)| (palette(k), n.clone(), 0))
        .collect();
    items.push((GREEN, "Feasible region".into(), 1));
    if s.wing_loading_limits
        .iter()
        .any(|(_, l)| *l <= s.curve.last().map_or(0.0, |c| c.ws) * 1.0001)
    {
        items.push((MUTED, "Wing-loading limit".into(), 2));
    }
    items.push((INK, "Design point".into(), 3));
    let cw = w / 2.0;
    for (i, (c, name, kind)) in items.iter().enumerate() {
        let (col, row) = (i % 2, i / 2);
        let (ix, iy) = (x + col as f64 * cw, y + row as f64 * 10.5);
        match kind {
            0 => pg.rect(ix, iy + 2.0, 10.0, 2.5, Some(*c), None),
            1 => {
                pg.save();
                pg.alpha(0.25);
                pg.rect(ix, iy, 10.0, 7.0, Some(*c), None);
                pg.restore();
            }
            2 => {
                pg.dash(3.0, 2.0);
                pg.line(ix, iy + 3.0, ix + 10.0, iy + 3.0, *c, 1.2);
                pg.dash(0.0, 0.0);
            }
            _ => pg.circle(ix + 5.0, iy + 3.5, 3.0, *c, None),
        }
        pg.text(
            ix + 14.0,
            iy + 6.5,
            &fit(name, Font::Regular, 7.0, cw - 18.0),
            Font::Regular,
            7.0,
            INK,
        );
    }
    items.len().div_ceil(2) as f64 * 10.5
}

/// Stacked weight bar with a legend underneath; returns the height used.
fn weight_bar(pg: &mut Page, r: &ReportInput, d: &DesignPoint, x: f64, y: f64, w: f64) -> f64 {
    let items = weight_items(d);
    let total = d.sized.w0;
    let mut cx = x;
    for (k, v) in items.iter().enumerate() {
        let sw = v / total * w;
        pg.rect(cx, y, sw, 20.0, Some(weight_color(k)), None);
        let pct = format!("{:.0}%", 100.0 * v / total);
        if sw > 26.0 {
            pg.text_center(cx + sw / 2.0, y + 13.5, &pct, Font::Bold, 8.0, WHITE);
        }
        cx += sw;
    }
    pg.rect(x, y, w, 20.0, None, Some((WHITE, 0.8)));
    let cw = w / 5.0;
    for (k, v) in items.iter().enumerate() {
        let ix = x + k as f64 * cw;
        pg.rect(ix, y + 27.0, 7.0, 7.0, Some(weight_color(k)), None);
        pg.text(ix + 11.0, y + 33.5, WEIGHT_SHORT[k], Font::Bold, 7.5, INK);
        pg.text(
            ix + 11.0,
            y + 43.5,
            &format!("{}  ({:.1}%)", with_unit(r.mass(*v), 0), 100.0 * v / total),
            Font::Regular,
            7.5,
            MUTED,
        );
    }
    48.0
}

fn mission_rows(r: &ReportInput, d: &DesignPoint, cumulative: bool) -> Vec<Row> {
    let mut beta = 1.0;
    d.sized
        .mission
        .segments
        .iter()
        .map(|sg| {
            beta *= sg.fraction;
            let mut c = vec![
                sg.name.clone(),
                format!("{:.4}", sg.fraction),
                sg.l_over_d.map_or("-".into(), |v| format!("{v:.1}")),
            ];
            if cumulative {
                c.push(num(r.mass(d.sized.w0 * beta).0, 0));
            }
            Row::new(c)
        })
        .collect()
}

fn margin_table_rows(d: &DesignPoint) -> Vec<Row> {
    margin_rows(d)
        .into_iter()
        .map(|m| {
            let mut row = Row::new(vec![
                format!("{}{}", if m.active { "* " } else { "" }, m.name),
                m.required
                    .map_or("unreachable".into(), |v| format!("{v:.3}")),
                m.margin
                    .map_or("-".into(), |v| format!("{:+.1}%", v * 100.0)),
            ]);
            row.bold = m.active;
            if m.required.is_none() {
                row.color = Some(RED);
            }
            row
        })
        .collect()
}

fn key_value(pg: &mut Page, x: f64, y: f64, w: f64, rows: &[(String, String)], rh: f64) -> f64 {
    for (i, (k, v)) in rows.iter().enumerate() {
        let yy = y + i as f64 * rh;
        if i % 2 == 1 {
            pg.rect(x, yy, w, rh, Some(STRIPE), None);
        }
        let vw = text_width(v, Font::Bold, 7.8);
        pg.text(
            x + 3.0,
            yy + rh - 3.5,
            &fit(k, Font::Regular, 7.8, w - vw - 12.0),
            Font::Regular,
            7.8,
            MUTED,
        );
        pg.text_right(x + w - 3.0, yy + rh - 3.5, v, Font::Bold, 7.8, INK);
    }
    y + rows.len() as f64 * rh
}

fn design_kv(r: &ReportInput, d: &DesignPoint) -> Vec<(String, String)> {
    design_rows(r, d)
        .into_iter()
        .map(|(l, v, u, dec)| {
            (
                l,
                if u.is_empty() {
                    num(v, dec)
                } else {
                    format!("{} {u}", num(v, dec))
                },
            )
        })
        .collect()
}

fn model_kv(r: &ReportInput) -> Vec<(String, String)> {
    let p = r.project;
    let kind = serde_json::to_value(&p.propulsion)
        .ok()
        .and_then(|v| v.get("kind").and_then(|k| k.as_str().map(String::from)))
        .unwrap_or_default();
    vec![
        ("Propulsion".into(), kind.replace('_', " ")),
        (
            "CD0 / k1 / k2".into(),
            format!("{} / {} / {}", p.aero.cd0, p.aero.k1, p.aero.k2),
        ),
        (
            "CL max clean / TO / land".into(),
            format!(
                "{} / {} / {}",
                p.aero.cl_max_clean, p.aero.cl_max_takeoff, p.aero.cl_max_landing
            ),
        ),
        (
            "Payload + crew".into(),
            with_unit(r.mass(p.masses.payload.0), 0),
        ),
        (
            "Fixed mass fraction".into(),
            format!("{:.3}", p.masses.fixed_fraction),
        ),
        (
            "Wing mass per area".into(),
            format!("{} kg/m2", p.masses.wing_mass_per_area),
        ),
        (
            "Engine specific (T/W or P/W)".into(),
            format!("{}", p.masses.engine_specific),
        ),
        (
            "Fuel reserve factor".into(),
            format!("{}", p.masses.fuel_reserve_factor),
        ),
    ]
}

fn kpis(r: &ReportInput, d: &DesignPoint) -> Vec<(String, String)> {
    vec![
        ("Takeoff weight".into(), with_unit(r.mass(d.sized.w0), 0)),
        ("Empty weight".into(), with_unit(r.mass(d.sized.empty), 0)),
        ("Fuel weight".into(), with_unit(r.mass(d.sized.fuel), 0)),
        ("Wing area".into(), with_unit(r.area(d.wing_area), 1)),
        (
            "Wing loading".into(),
            with_unit(r.ws(d.ws), if r.ws(d.ws).0 >= 1000.0 { 0 } else { 1 }),
        ),
        (
            if r.propeller() {
                "SLS power"
            } else {
                "SLS thrust"
            }
            .into(),
            with_unit(r.installed(d.installed), 1),
        ),
    ]
}

fn title_band(pg: &mut Page, r: &ReportInput, kind: &str) {
    pg.rect(0.0, 0.0, pg.w, 58.0, Some(accent()), None);
    pg.text(
        MX,
        28.0,
        &fit(&r.solution.name, Font::Bold, 17.0, pg.w - 2.0 * MX - 120.0),
        Font::Bold,
        17.0,
        WHITE,
    );
    pg.text(
        MX,
        45.0,
        &format!(
            "{kind}  |  minimum {}  |  {} units",
            r.solution.objective_label,
            r.units_name()
        ),
        Font::Regular,
        8.5,
        Rgb::hex(0xc8d4e6),
    );
    pg.text_right(pg.w - MX, 28.0, "AVIDES", Font::Bold, 11.0, WHITE);
    pg.text_right(
        pg.w - MX,
        45.0,
        "Constraint analysis and sizing",
        Font::Regular,
        7.5,
        Rgb::hex(0xc8d4e6),
    );
}

fn no_design(pg: &mut Page, x: f64, y: f64, w: f64) {
    pg.rect(x, y, w, 30.0, Some(Rgb::hex(0xfdecea)), Some((RED, 0.6)));
    pg.text(
        x + 8.0,
        y + 19.0,
        "No feasible design point found. Check constraints, weights and the sweep range.",
        Font::Bold,
        9.0,
        RED,
    );
}

pub(crate) fn footer(doc: &mut Doc, label: &str) {
    let n = doc.pages.len();
    for (i, p) in doc.pages.iter_mut().enumerate() {
        let y = p.h - 22.0;
        p.line(MX, y - 8.0, p.w - MX, y - 8.0, RULE, 0.5);
        p.text(
            MX,
            y,
            &format!("AVIDES {}  |  {label}", env!("CARGO_PKG_VERSION")),
            Font::Regular,
            7.0,
            MUTED,
        );
        p.text_right(
            p.w - MX,
            y,
            &format!("Page {} of {n}", i + 1),
            Font::Regular,
            7.0,
            MUTED,
        );
    }
}

/// One-page design summary.
pub fn summary(r: &ReportInput) -> Vec<u8> {
    let mut doc = Doc::new(&format!("{} - design summary", r.solution.name));
    let mut pg = Page::new(A4.0, A4.1);
    let cw = pg.w - 2.0 * MX;
    title_band(&mut pg, r, "Design summary");
    let mut y = 68.0;
    if let Some(d) = &r.solution.design {
        tiles(&mut pg, MX, y, cw, &kpis(r, d));
    }
    y += 52.0;
    let left_w = 340.0;
    let rx = MX + left_w + 18.0;
    let rw = pg.w - MX - rx;
    section(&mut pg, MX, y, left_w, "Constraint diagram");
    diagram(&mut pg, r, MX, y + 20.0, left_w, 320.0);
    let lh = diagram_legend(&mut pg, r, MX + 34.0, y + 346.0, left_w - 34.0);
    let left_end = y + 346.0 + lh;
    match &r.solution.design {
        None => no_design(&mut pg, rx, y + 20.0, rw),
        Some(d) => {
            let mut ry = section(&mut pg, rx, y, rw, "Design point");
            ry = key_value(&mut pg, rx, ry, rw, &design_kv(r, d), 13.0) + 8.0;
            ry = section(&mut pg, rx, ry, rw, "Active constraints");
            let act = if d.active.is_empty() {
                "none".to_string()
            } else {
                d.active.join(", ")
            };
            for l in wrap(&act, Font::Bold, 7.8, rw - 4.0).iter().take(3) {
                pg.text(rx + 3.0, ry + 8.0, l, Font::Bold, 7.8, INK);
                ry += 10.0;
            }
            ry = section(&mut pg, rx, ry + 6.0, rw, "Model inputs");
            key_value(&mut pg, rx, ry, rw, &model_kv(r), 13.0);
        }
    }
    y = left_end.max(y + 20.0 + 320.0 + 10.0) + 14.0;
    if let Some(d) = &r.solution.design {
        y = section(&mut pg, MX, y, cw, "Weight buildup") + 2.0;
        y += weight_bar(&mut pg, r, d, MX, y, cw) + 10.0;
        let half = (cw - 18.0) / 2.0;
        let mx = MX + half + 18.0;
        let y1 = section(&mut pg, MX, y, half, "Mission");
        let y2 = section(&mut pg, mx, y, half, "Constraint margins at design point");
        let avail = ((pg.h - 40.0 - y1) / 12.5).floor() as usize - 2;
        let mut mrows = mission_rows(r, d, false);
        let extra = mrows.len().saturating_sub(avail.saturating_sub(1));
        if extra > 0 {
            mrows.truncate(avail.saturating_sub(2));
            mrows.push(Row::new(vec![
                format!("+ {} more segments (see buildup report)", extra + 1),
                String::new(),
                String::new(),
            ]));
        }
        mrows.push(Row {
            cells: vec![
                "Mission fuel fraction (with reserve)".into(),
                format!("{:.4}", d.sized.mission.fuel_fraction),
                String::new(),
            ],
            bold: true,
            color: None,
        });
        table(
            &mut pg,
            MX,
            y1,
            &[
                col("Segment", half - 100.0, false),
                col("Wf/Wi", 60.0, true),
                col("L/D", 40.0, true),
            ],
            &mrows,
            12.5,
            7.8,
        );
        let mut grows = margin_table_rows(d);
        let gavail = ((pg.h - 40.0 - y2) / 12.5).floor() as usize - 2;
        if grows.len() > gavail {
            let n = grows.len() - gavail + 1;
            grows.truncate(gavail - 1);
            grows.push(Row::new(vec![
                format!("+ {n} more (see buildup report)"),
                String::new(),
                String::new(),
            ]));
        }
        table(
            &mut pg,
            mx,
            y2,
            &[
                col("Constraint (* = active)", half - 110.0, false),
                col("Required", 60.0, true),
                col("Margin", 50.0, true),
            ],
            &grows,
            12.5,
            7.8,
        );
    }
    doc.pages.push(pg);
    footer(&mut doc, "Design summary");
    crate::stamp::Stamp::of(r).pdf(&mut doc);
    doc.finish()
}

// ---------------------------------------------------------------- full buildup

struct Builder {
    doc: Doc,
    y: f64,
    name: String,
}
impl Builder {
    fn page(&mut self) -> &mut Page {
        self.doc.pages.last_mut().unwrap()
    }
    fn new_page(&mut self) {
        let mut pg = Page::new(A4.0, A4.1);
        pg.rect(0.0, 0.0, pg.w, 30.0, Some(accent()), None);
        pg.text(
            MX,
            19.0,
            &fit(&self.name, Font::Bold, 9.0, 380.0),
            Font::Bold,
            9.0,
            WHITE,
        );
        pg.text_right(
            pg.w - MX,
            19.0,
            "Buildup report",
            Font::Regular,
            8.0,
            Rgb::hex(0xc8d4e6),
        );
        self.doc.pages.push(pg);
        self.y = 46.0;
    }
    fn ensure(&mut self, h: f64) {
        if self.y + h > A4.1 - 44.0 {
            self.new_page();
        }
    }
    fn section(&mut self, title: &str) {
        self.ensure(60.0);
        let y = self.y;
        self.y = section(self.page(), MX, y, A4.0 - 2.0 * MX, title) + 2.0;
    }
    /// Paginated full-width (or `w`-wide) table.
    fn table(&mut self, cols: &[Col], rows: &[Row], size: f64) {
        let rh = size + 4.5;
        let mut i = 0;
        while i < rows.len() || (i == 0 && rows.is_empty()) {
            self.ensure(rh * 3.0 + 4.0);
            let fit_rows = (((A4.1 - 44.0 - self.y) / rh).floor() as usize)
                .saturating_sub(2)
                .max(1);
            let end = (i + fit_rows).min(rows.len());
            let y = self.y;
            self.y = table(self.page(), MX, y, cols, &rows[i..end], rh, size) + 8.0;
            if end >= rows.len() {
                break;
            }
            i = end;
            self.new_page();
        }
    }
}

fn heatmap(pg: &mut Page, r: &ReportInput, x: f64, y: f64, w: f64, h: f64) {
    let s = r.solution;
    let sf = &s.surface;
    let (nx, ny) = (sf.ws.len(), sf.loading.len());
    let (min, max) = sf
        .objective
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| {
            (a.0.min(*v), a.1.max(*v))
        });
    let ymax = sf.loading.last().copied().unwrap_or(1.0);
    let pl = Plot {
        x: x + 34.0,
        y: y + 4.0,
        w: w - 80.0,
        h: h - 32.0,
        x0: sf.ws[0],
        x1: *sf.ws.last().unwrap(),
        y0: 0.0,
        y1: ymax,
    };
    pg.rect(pl.x, pl.y, pl.w, pl.h, Some(Rgb(0.97, 0.97, 0.97)), None);
    let ramp = |t: f64| -> Rgb {
        let (a, b, c) = (Rgb::hex(0xffffb2), Rgb::hex(0x41b6c4), Rgb::hex(0x253494));
        if t < 0.5 {
            a.mix(b, t * 2.0)
        } else {
            b.mix(c, (t - 0.5) * 2.0)
        }
    };
    let sx = nx.div_ceil(100).max(1);
    let sy = ny.div_ceil(70).max(1);
    let dx = (pl.w / nx as f64) * sx as f64;
    let dy = (pl.h / ny as f64) * sy as f64;
    for i in (0..ny).step_by(sy) {
        for j in (0..nx).step_by(sx) {
            if let Some(v) = sf.objective[i * nx + j] {
                let t = if max > min {
                    (v - min) / (max - min)
                } else {
                    0.0
                };
                let cx = pl.px(sf.ws[j]);
                let cy = pl.py(sf.loading[i]);
                pg.rect(
                    cx - dx / 2.0,
                    cy - dy / 2.0,
                    dx + 0.3,
                    dy + 0.3,
                    Some(ramp(t)),
                    None,
                );
            }
        }
    }
    pg.save();
    pg.clip_rect(pl.x, pl.y, pl.w, pl.h);
    let env: Vec<(f64, f64)> = s
        .curve
        .iter()
        .filter_map(|c| c.required.map(|v| (pl.px(c.ws), pl.py(v.min(ymax)))))
        .collect();
    pg.polyline(&env, INK, 1.0);
    pg.restore();
    let (sc, un) = r.ws(1.0);
    axes(
        pg,
        &pl,
        sc,
        0,
        2,
        &format!("Wing loading W/S ({un})"),
        &s.axis_label,
        false,
    );
    if let Some(d) = &s.design {
        pg.circle(pl.px(d.ws), pl.py(d.loading), 4.0, WHITE, Some(INK));
    }
    // Colour bar.
    let bx = pl.x + pl.w + 12.0;
    for k in 0..40 {
        let t = 1.0 - k as f64 / 39.0;
        pg.rect(
            bx,
            pl.y + k as f64 * pl.h / 40.0,
            9.0,
            pl.h / 40.0 + 0.3,
            Some(ramp(t)),
            None,
        );
    }
    pg.rect(bx, pl.y, 9.0, pl.h, None, Some((MUTED, 0.5)));
    pg.text(
        bx + 12.0,
        pl.y + 6.0,
        &num(r.mass(max).0, 0),
        Font::Regular,
        7.0,
        MUTED,
    );
    pg.text(
        bx + 12.0,
        pl.y + pl.h,
        &num(r.mass(min).0, 0),
        Font::Regular,
        7.0,
        MUTED,
    );
    pg.text(
        bx - 2.0,
        pl.y - 5.0,
        &format!("{} ({})", s.objective_label, r.mass(1.0).1),
        Font::Regular,
        6.5,
        MUTED,
    );
}

fn pareto_figure(
    pg: &mut Page,
    r: &ReportInput,
    pr: &acd_core::pareto::ParetoResult,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    if pr.objectives.len() < 2 || pr.front.is_empty() {
        return;
    }
    let (m0, m1) = (pr.objectives[0], pr.objectives[1]);
    let conv = |m: acd_core::pareto::Metric, v: f64| m.display(r.units, r.propeller(), v);
    let pts: Vec<(f64, f64)> = pr
        .front
        .iter()
        .map(|f| (conv(m0, f.values[0]).0, conv(m1, f.values[1]).0))
        .collect();
    let (xl, xh) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
        (a.0.min(p.0), a.1.max(p.0))
    });
    let (yl, yh) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, p| {
        (a.0.min(p.1), a.1.max(p.1))
    });
    let (px_, py_) = (
        (xh - xl).max(xl.abs() * 0.01 + 1e-9) * 0.08,
        (yh - yl).max(yl.abs() * 0.01 + 1e-9) * 0.08,
    );
    let pl = Plot {
        x: x + 44.0,
        y: y + 4.0,
        w: w - 52.0,
        h: h - 32.0,
        x0: xl - px_,
        x1: xh + px_,
        y0: yl - py_,
        y1: yh + py_,
    };
    let (u0, u1) = (conv(m0, 1.0).1, conv(m1, 1.0).1);
    axes(
        pg,
        &pl,
        1.0,
        0,
        0,
        &format!("{} ({u0})", m0.label()),
        &format!("{} ({u1})", m1.label()),
        true,
    );
    let line: Vec<(f64, f64)> = pts.iter().map(|p| (pl.px(p.0), pl.py(p.1))).collect();
    pg.save();
    pg.clip_rect(pl.x, pl.y, pl.w, pl.h);
    pg.polyline(&line, palette(0), 1.2);
    for (i, (a, b)) in line.iter().enumerate() {
        let best = pr.best_score == Some(i);
        pg.circle(
            *a,
            *b,
            if best { 4.0 } else { 1.8 },
            if best { Rgb::hex(0xe15759) } else { palette(0) },
            None,
        );
    }
    pg.restore();
}

/// V-n diagram: maneuver envelope (blue), gust lines (red) and the characteristic speeds.
fn vn_figure(pg: &mut Page, v: &acd_core::loads::VnDiagram, x: f64, y: f64, w: f64, h: f64) {
    let pl = Plot {
        x: x + 44.0,
        y: y + 4.0,
        w: w - 52.0,
        h: h - 32.0,
        x0: 0.0,
        x1: v.vd * 1.08,
        y0: (v.n_min.min(v.n_limit_neg) * 1.12).min(-0.5),
        y1: (v.n_max.max(v.n_limit_pos) * 1.12).max(1.5),
    };
    axes(
        pg,
        &pl,
        1.0,
        0,
        1,
        "Equivalent airspeed (m/s)",
        "Load factor n",
        true,
    );
    pg.save();
    pg.clip_rect(pl.x, pl.y, pl.w, pl.h);
    let map = |l: &[acd_core::loads::VnPoint]| -> Vec<(f64, f64)> {
        l.iter().map(|p| (pl.px(p.v), pl.py(p.n))).collect()
    };
    pg.polyline(&map(&v.maneuver), palette(0), 1.6);
    pg.polyline(&map(&v.gust_up), palette(3), 1.0);
    pg.polyline(&map(&v.gust_down), palette(3), 1.0);
    pg.line(pl.x, pl.py(0.0), pl.x + pl.w, pl.py(0.0), MUTED, 0.5);
    pg.restore();
    for (k, (name, sp)) in [
        ("Vs", v.vs1),
        ("VA", v.va),
        ("VB", v.vb),
        ("VC", v.vc),
        ("VD", v.vd),
    ]
    .into_iter()
    .enumerate()
    {
        let xx = pl.px(sp);
        pg.line(xx, pl.y + pl.h - 5.0, xx, pl.y + pl.h, INK, 0.8);
        pg.text_center(
            xx,
            pl.y + 8.0 + 8.0 * (k % 3) as f64,
            &format!("{name} {sp:.0}"),
            Font::Regular,
            6.5,
            MUTED,
        );
    }
}

/// Loads, structures, subsystems, installation, environment and aeroelastics sections.
fn depth_pdf(
    b: &mut Builder,
    dp: &acd_core::depth::Depth,
    cw: f64,
    units: acd_core::units::UnitSystem,
) {
    for (title, _, tables) in dp.groups_in(units) {
        if title.starts_with("Flight loads") && dp.loads.is_some() {
            b.ensure(310.0);
        }
        b.section(title);
        if title.starts_with("Flight loads") {
            if let Some(v) = &dp.loads {
                b.ensure(250.0);
                let y = b.y;
                vn_figure(b.page(), v, MX, y, cw, 230.0);
                b.y += 244.0;
            }
        }
        for t in &tables {
            b.ensure(40.0);
            let y = b.y;
            b.page()
                .text(MX, y + 8.0, &ascii(&t.title), Font::Bold, 8.5, INK);
            b.y += 14.0;
            let (cols, size): (Vec<Col>, f64) = if t.header.is_empty() {
                (
                    vec![col("Item", cw - 260.0, false), col("Value", 260.0, true)],
                    8.0,
                )
            } else {
                let n = t.header.len();
                let first = if n > 2 { cw * 0.22 } else { cw - 120.0 };
                let rest = (cw - first) / (n - 1) as f64;
                let mut c = vec![col(ascii(&t.header[0]), first, false)];
                for hd in &t.header[1..] {
                    c.push(col(ascii(hd), rest, true));
                }
                (c, 7.5)
            };
            let rows: Vec<Row> = t
                .rows
                .iter()
                .map(|r| Row::new(r.iter().map(|c| ascii(c)).collect()))
                .collect();
            b.table(&cols, &rows, size);
            for n in &t.notes {
                for line in wrap(&ascii(n), Font::Italic, 7.0, cw) {
                    b.ensure(12.0);
                    let y = b.y;
                    b.page().text(MX, y + 7.0, &line, Font::Italic, 7.0, MUTED);
                    b.y += 9.0;
                }
            }
            b.y += 4.0;
        }
    }
    for e in &dp.errors {
        b.ensure(14.0);
        let y = b.y;
        b.page().text(
            MX,
            y + 8.0,
            &ascii(&format!("Not evaluated: {e}")),
            Font::Italic,
            7.5,
            INK,
        );
        b.y += 12.0;
    }
}

/// Horizontal tornado bars of the takeoff-mass change: input lowered (blue) and raised (orange).
fn tornado_figure(
    pg: &mut Page,
    r: &ReportInput,
    rows: &[&acd_trades::TornadoEntry],
    x: f64,
    y: f64,
    w: f64,
) -> f64 {
    use acd_trades::Out;
    let lw = 190.0;
    let rw = 60.0;
    let bw = w - lw - rw;
    let rel = |v: Option<f64>, base: f64| v.map(|v| 100.0 * (v / base - 1.0));
    let mx = rows
        .iter()
        .flat_map(|e| {
            let f = e.effect(Out::W0);
            [rel(f.low, f.base), rel(f.high, f.base)]
        })
        .flatten()
        .fold(1.0_f64, |a, v| a.max(v.abs()));
    let mx = [2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0]
        .into_iter()
        .find(|s| *s >= mx)
        .unwrap_or(mx);
    let cx = x + lw + bw / 2.0;
    let k = bw / 2.0 / mx;
    let rh = 15.0;
    for t in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        let gx = cx + t * mx * k;
        pg.line(
            gx,
            y + 10.0,
            gx,
            y + 12.0 + rows.len() as f64 * rh,
            GRID,
            0.5,
        );
        pg.text_center(
            gx,
            y + 6.0,
            &format!("{:+.0}%", t * mx).replace("+0%", "0%"),
            Font::Regular,
            6.5,
            MUTED,
        );
    }
    for (i, e) in rows.iter().enumerate() {
        let ry = y + 12.0 + i as f64 * rh;
        let f = e.effect(Out::W0);
        pg.text(
            x,
            ry + 10.0,
            &fit(&e.param.label, Font::Regular, 7.5, lw - 56.0),
            Font::Regular,
            7.5,
            INK,
        );
        pg.text_right(
            x + lw - 6.0,
            ry + 10.0,
            &fit(
                &r.param_text(e.param.dim, e.param.value),
                Font::Regular,
                7.0,
                52.0,
            ),
            Font::Regular,
            7.0,
            MUTED,
        );
        for (v, col) in [
            (rel(f.low, f.base), palette(0)),
            (rel(f.high, f.base), palette(1)),
        ] {
            if let Some(v) = v {
                let wbar = v * k;
                let (bx, bwid) = if wbar >= 0.0 {
                    (cx, wbar)
                } else {
                    (cx + wbar, -wbar)
                };
                pg.rect(bx, ry + 2.5, bwid.max(0.6), rh - 6.0, Some(col), None);
            }
        }
        pg.text_right(
            x + w,
            ry + 10.0,
            &f.elasticity.map_or("-".into(), |e| format!("e {e:+.2}")),
            Font::Regular,
            7.0,
            INK,
        );
    }
    pg.line(
        cx,
        y + 10.0,
        cx,
        y + 12.0 + rows.len() as f64 * rh,
        MUTED,
        0.6,
    );
    y + 12.0 + rows.len() as f64 * rh + 4.0
}

/// Full multi-page buildup report.
pub fn buildup(r: &ReportInput) -> Vec<u8> {
    let s = r.solution;
    let mut b = Builder {
        doc: Doc::new(&format!("{} - buildup report", s.name)),
        y: 0.0,
        name: s.name.clone(),
    };
    let mut pg = Page::new(A4.0, A4.1);
    title_band(&mut pg, r, "Full design buildup");
    b.doc.pages.push(pg);
    let cw = A4.0 - 2.0 * MX;
    b.y = 68.0;
    if let Some(d) = &s.design {
        let y = b.y;
        tiles(b.page(), MX, y, cw, &kpis(r, d));
    }
    b.y += 52.0;
    b.section("Constraint diagram");
    let y = b.y;
    diagram(b.page(), r, MX, y, cw, 360.0);
    let lh = {
        let y2 = y + 366.0;
        diagram_legend(b.page(), r, MX + 34.0, y2, cw - 34.0)
    };
    b.y = y + 366.0 + lh + 10.0;
    let Some(d) = s.design.clone() else {
        let y = b.y;
        no_design(b.page(), MX, y, cw);
        footer(&mut b.doc, &s.name);
        crate::stamp::Stamp::of(r).pdf(&mut b.doc);
        return b.doc.finish();
    };
    b.section("Design point");
    let kv = design_kv(r, &d);
    let half = (cw - 18.0) / 2.0;
    let y = b.y;
    let n1 = kv.len().div_ceil(2);
    key_value(b.page(), MX, y, half, &kv[..n1], 13.0);
    let e = key_value(b.page(), MX + half + 18.0, y, half, &kv[n1..], 13.0);
    b.y = e.max(y + n1 as f64 * 13.0) + 8.0;
    let act = if d.active.is_empty() {
        "none".to_string()
    } else {
        d.active.join(", ")
    };
    let y = b.y;
    b.page().text(
        MX,
        y + 8.0,
        &fit(&format!("Active constraints: {act}"), Font::Bold, 8.0, cw),
        Font::Bold,
        8.0,
        INK,
    );
    b.y += 16.0;

    b.new_page();
    b.section("Weight buildup");
    let y = b.y;
    let used = weight_bar(b.page(), r, &d, MX, y, cw);
    b.y += used + 10.0;
    let unit = r.mass(1.0).1;
    let items = weight_items(&d);
    let mut rows: Vec<Row> = (0..5)
        .map(|k| {
            Row::new(vec![
                WEIGHT_NAMES[k].into(),
                num(r.mass(items[k]).0, 0),
                format!("{:.1}%", 100.0 * items[k] / d.sized.w0),
            ])
        })
        .collect();
    rows.push(Row::new(vec![
        "Empty weight (wing + engines + other)".into(),
        num(r.mass(d.sized.empty).0, 0),
        format!("{:.1}%", 100.0 * d.sized.empty / d.sized.w0),
    ]));
    rows.push(Row {
        cells: vec![
            "Takeoff total".into(),
            num(r.mass(d.sized.w0).0, 0),
            "100.0%".into(),
        ],
        bold: true,
        color: None,
    });
    let mass_head = if unit == "kg" {
        "Mass (kg)"
    } else {
        "Mass (lb)"
    };
    b.table(
        &[
            col("Item", cw - 200.0, false),
            col(mass_head, 110.0, true),
            col("Fraction of W0", 90.0, true),
        ],
        &rows,
        8.5,
    );
    b.section("Takeoff weight over the design space");
    let y = b.y;
    heatmap(b.page(), r, MX, y, cw, 250.0);
    b.y += 262.0;
    let yy = b.y - 2.0;
    b.page().text(MX, yy, "Colour: objective value on feasible cells (light = lower). Black line: constraint boundary; circle: design point.", Font::Italic, 7.0, MUTED);
    b.y += 10.0;

    b.section("Mission");
    let mrows = {
        let mut m = mission_rows(r, &d, true);
        m.push(Row {
            cells: vec![
                "Mission fuel fraction incl. reserve".into(),
                format!("{:.4}", d.sized.mission.fuel_fraction),
                String::new(),
                String::new(),
            ],
            bold: true,
            color: None,
        });
        m
    };
    let wend = if unit == "kg" {
        "Weight at end (kg)"
    } else {
        "Weight at end (lb)"
    };
    b.table(
        &[
            col("Segment", cw - 270.0, false),
            col("Wf/Wi", 80.0, true),
            col("L/D", 70.0, true),
            col(wend, 120.0, true),
        ],
        &mrows,
        8.5,
    );
    if let Some(bu) = &s.component_weights {
        b.section(&format!("Component weight buildup ({})", bu.method));
        let total = bu.total_lb();
        let mut rows = Vec::new();
        for g in bu.grouped() {
            rows.push(Row {
                cells: vec![
                    g.label.to_string(),
                    num(g.lb, 1),
                    format!("{:.1} %", g.pct),
                    String::new(),
                ],
                bold: true,
                color: None,
            });
            for c in g.rows {
                rows.push(Row::new(vec![
                    format!("   {}", c.name),
                    num(c.lb, 1),
                    format!(
                        "{:.1} %",
                        if total > 0.0 {
                            100.0 * c.lb / total
                        } else {
                            0.0
                        }
                    ),
                    c.source.clone(),
                ]));
            }
        }
        rows.push(Row {
            cells: vec![
                "Total".into(),
                num(total, 1),
                "100.0 %".into(),
                String::new(),
            ],
            bold: true,
            color: None,
        });
        let e = d.sized.empty / 0.453_592_37;
        if e > 0.0 {
            rows.push(Row::new(vec![
                "Sized empty weight".into(),
                num(e, 1),
                format!("{:+.1} %", 100.0 * (total / e - 1.0)),
                "buildup vs sized".into(),
            ]));
        }
        b.table(
            &[
                col("Component", cw - 290.0, false),
                col("Weight (lb)", 90.0, true),
                col("% of total", 70.0, true),
                col("Source", 130.0, false),
            ],
            &rows,
            8.0,
        );
    }
    if let Some(st) = &s.stability {
        b.section("Static stability (design level)");
        let rows: Vec<Row> = st
            .rows()
            .into_iter()
            .map(|(k, v)| Row::new(vec![k, v]))
            .collect();
        b.table(
            &[col("Item", cw - 260.0, false), col("Value", 260.0, true)],
            &rows,
            8.5,
        );
        let crows: Vec<Row> = st
            .checks
            .iter()
            .map(|c| {
                Row::new(vec![
                    c.name.clone(),
                    num(c.value, 3),
                    c.range_text(),
                    c.status_text().to_string(),
                ])
            })
            .collect();
        b.table(
            &[
                col("Check", cw - 330.0, false),
                col("Value", 70.0, true),
                col("Range", 120.0, true),
                col("Result", 140.0, true),
            ],
            &crows,
            8.0,
        );
    }
    if let Some(dp) = &s.depth {
        depth_pdf(&mut b, dp, cw, r.units);
    }
    b.section("Constraint margins at the design point");
    b.table(
        &[
            col("Constraint (* = active)", cw - 220.0, false),
            col(
                if r.propeller() {
                    "Required P/W"
                } else {
                    "Required T/W"
                },
                110.0,
                true,
            ),
            col("Margin", 110.0, true),
        ],
        &margin_table_rows(&d),
        8.5,
    );

    let comp = acd_core::compliance::matrix(r.project, r.solution);
    if !comp.is_empty() {
        let (met, total) = acd_core::compliance::tally(&comp);
        b.section(&format!(
            "Compliance matrix ({met} of {total} requirements met)"
        ));
        let fmt = |v: Option<f64>| v.map(|v| format!("{v:.3}")).unwrap_or_else(|| "-".into());
        let rows: Vec<Row> = comp
            .iter()
            .map(|t| {
                Row::new(vec![
                    t.constraint.clone(),
                    t.source.clone(),
                    t.basis.clone(),
                    fmt(t.required),
                    fmt(t.provided),
                    acd_core::compliance::margin_text(t.margin),
                    t.status.label().to_string(),
                ])
            })
            .collect();
        b.table(
            &[
                col("Requirement", cw * 0.32, false),
                col("Source", cw * 0.22, false),
                col("Basis", cw * 0.08, false),
                col("Required", cw * 0.10, true),
                col("Provided", cw * 0.10, true),
                col("Margin", cw * 0.08, true),
                col("Status", cw * 0.10, false),
            ],
            &rows,
            8.0,
        );
    }

    b.section("Model inputs (SI, as stored in the project)");
    let inputs = flatten_inputs(r.project);
    let half_n = inputs.len().div_ceil(2);
    let colw = (cw - 14.0) / 2.0;
    let mut i = 0;
    while i < half_n {
        b.ensure(30.0);
        let rows_fit = (((A4.1 - 44.0 - b.y) / 11.0).floor() as usize)
            .max(1)
            .min(half_n - i);
        let y = b.y;
        let pg = b.page();
        for k in 0..rows_fit {
            for (side, idx) in [(0usize, i + k), (1, half_n + i + k)] {
                if let Some((key, val)) = inputs.get(idx) {
                    let x = MX + side as f64 * (colw + 14.0);
                    let yy = y + k as f64 * 11.0;
                    if (i + k) % 2 == 1 {
                        pg.rect(x, yy, colw, 11.0, Some(STRIPE), None);
                    }
                    let vw = text_width(val, Font::Bold, 7.0).min(colw * 0.45);
                    pg.text(
                        x + 2.0,
                        yy + 8.0,
                        &fit(key, Font::Regular, 7.0, colw - vw - 10.0),
                        Font::Regular,
                        7.0,
                        MUTED,
                    );
                    pg.text_right(
                        x + colw - 2.0,
                        yy + 8.0,
                        &fit(val, Font::Bold, 7.0, colw * 0.45),
                        Font::Bold,
                        7.0,
                        INK,
                    );
                }
            }
        }
        b.y += rows_fit as f64 * 11.0 + 6.0;
        i += rows_fit;
        if i < half_n {
            b.new_page();
        }
    }

    // Constraint curve table.
    b.new_page();
    b.section("Constraint curves (sampled)");
    let names = &s.constraint_names;
    let ncon = names.len().min(6);
    let (sc, un) = r.ws(1.0);
    let ws_head = format!("W/S ({un})");
    let cwid = (cw - 170.0 - 70.0) / ncon.max(1) as f64;
    let mut cols = vec![col(ws_head, 70.0, true)];
    for n in names.iter().take(ncon) {
        cols.push(col(fit(n, Font::Bold, 7.5, cwid - 8.0), cwid, true));
    }
    cols.push(col("Required", 70.0, true));
    cols.push(col("Driver", 100.0, false));
    let rows: Vec<Row> = sample_indices(s.curve.len(), 36)
        .into_iter()
        .map(|i| {
            let c = &s.curve[i];
            let mut cells = vec![num(c.ws * sc, 1)];
            for k in 0..ncon {
                cells.push(
                    c.per_constraint
                        .get(k)
                        .copied()
                        .flatten()
                        .map_or("-".into(), |v| format!("{v:.3}")),
                );
            }
            cells.push(
                c.required
                    .map_or("infeasible".into(), |v| format!("{v:.3}")),
            );
            cells.push(c.driver.clone().unwrap_or_default());
            Row::new(cells)
        })
        .collect();
    b.table(&cols, &rows, 7.5);

    if let Some(pr) = r.pareto.filter(|p| !p.front.is_empty()) {
        b.new_page();
        b.section(&format!(
            "Trade study: {}",
            pr.objectives
                .iter()
                .map(|m| m.label())
                .collect::<Vec<_>>()
                .join(" vs ")
        ));
        if pr.objectives.len() >= 2 {
            let y = b.y;
            pareto_figure(b.page(), r, pr, MX, y, cw, 230.0);
            b.y += 244.0;
        }
        let mut cols = vec![
            col("#", 28.0, true),
            col("W/S", 70.0, true),
            col(if r.propeller() { "P/W" } else { "T/W" }, 60.0, true),
        ];
        let heads: Vec<String> = pr
            .objectives
            .iter()
            .map(|m| {
                format!(
                    "{} ({})",
                    m.label(),
                    m.display(r.units, r.propeller(), 1.0).1
                )
            })
            .collect();
        let vw = (cw - 158.0 - 60.0) / pr.objectives.len() as f64;
        for h in heads {
            cols.push(col(h, vw, true));
        }
        cols.push(col("Score", 60.0, true));
        let rows: Vec<Row> = sample_indices(pr.front.len(), 24)
            .into_iter()
            .map(|i| {
                let f = &pr.front[i];
                let mut c = vec![
                    (i + 1).to_string(),
                    num(r.ws(f.candidate.ws).0, 1),
                    format!("{:.3}", f.candidate.loading),
                ];
                for (m, v) in pr.objectives.iter().zip(&f.values) {
                    c.push(num(m.display(r.units, r.propeller(), *v).0, 0));
                }
                c.push(f.score.map_or("-".into(), |v| format!("{v:.3}")));
                let mut row = Row::new(c);
                row.bold = pr.best_score == Some(i);
                row
            })
            .collect();
        b.table(&cols, &rows, 7.5);
        let y = b.y;
        b.page().text(MX, y, &format!("{} non-dominated designs of {} feasible candidates. Bold row: best weighted-sum score.", pr.front.len(), pr.candidates_evaluated), Font::Italic, 7.0, MUTED);
    }
    if let Some(t) = r.tornado {
        use acd_trades::Out;
        b.new_page();
        b.section(&format!(
            "Sensitivity: every input changed by -{0:.0}% and +{0:.0}% (takeoff mass)",
            t.delta * 100.0
        ));
        let rows = tornado_top(t, 14);
        let y = b.y;
        let end = tornado_figure(b.page(), r, &rows, MX, y, cw);
        b.y = end + 6.0;
        let m = |o: Out, v: f64| {
            let (x, u) = r.out(o, v);
            format!("{} {u}", sig3(x)).trim().to_string()
        };
        let cols = vec![
            col("Input", 170.0, false),
            col("Baseline", 70.0, true),
            col("W0 (input low)", 82.0, true),
            col("W0 (input high)", 82.0, true),
            col("Elast. W0", 50.0, true),
            col("Elast. fuel", 50.0, true),
        ];
        let trs: Vec<Row> = rows
            .iter()
            .map(|e| {
                let f = e.effect(Out::W0);
                Row::new(vec![
                    e.param.label.clone(),
                    r.param_text(e.param.dim, e.param.value),
                    f.low.map_or("n/a".into(), |v| m(Out::W0, v)),
                    f.high.map_or("n/a".into(), |v| m(Out::W0, v)),
                    f.elasticity.map_or("-".into(), |v| format!("{v:+.3}")),
                    e.effect(Out::Fuel)
                        .elasticity
                        .map_or("-".into(), |v| format!("{v:+.3}")),
                ])
            })
            .collect();
        b.table(&cols, &trs, 7.5);
        let y = b.y;
        b.page().text(
            MX,
            y,
            "Elasticity e = d ln y / d ln x: percent change of the output for 1 percent change of the input. Design point re-optimised for every case.",
            Font::Italic,
            7.0,
            MUTED,
        );
        b.y += 12.0;
        if let Some(g) = r.growth {
            b.section("What drives takeoff weight (growth factors)");
            let cols = vec![
                col("Driver", 120.0, false),
                col("Change of W0", 90.0, true),
                col("Per", 230.0, false),
                col("Elasticity", 62.0, true),
            ];
            let grs: Vec<Row> = growth_rows(r, g)
                .into_iter()
                .map(|c| Row::new(c.to_vec()))
                .collect();
            b.table(&cols, &grs, 7.5);
            let y = b.y;
            b.page().text(
                MX,
                y,
                "Partials of the weight closure at the design point (Roskam, Airplane Design Part I, Sec. 2.7; Raymer, Sec. 19.5), sorted by absolute elasticity.",
                Font::Italic,
                7.0,
                MUTED,
            );
        }
    }
    footer(&mut b.doc, &s.name);
    crate::stamp::Stamp::of(r).pdf(&mut b.doc);
    b.doc.finish()
}
