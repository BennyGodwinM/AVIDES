//! Self-contained HTML renderer: sidebar TOC, numbered sections, tables, SVG figures.

use super::model::*;
use std::fmt::Write;

/// Markup to HTML with `<sub>`, `<sup>` and Unicode Greek letters.
pub fn math(tex: &str) -> String {
    let mut o = String::new();
    for r in acd_core::symbols::runs(tex) {
        let depth = if r.scale >= 1.0 {
            0
        } else if r.scale > 0.6 {
            1
        } else {
            2
        };
        let tag = if r.dy < 0.0 { "sup" } else { "sub" };
        let mut t = esc(&r.unicode);
        if r.italic {
            t = format!("<i>{t}</i>");
        }
        for _ in 0..depth {
            t = format!("<{tag}>{t}</{tag}>");
        }
        o.push_str(&t);
    }
    format!("<span class='m'>{o}</span>")
}

/// Escape plain text and render `$...$` segments as math.
pub fn rich(s: &str) -> String {
    if !s.contains('$') {
        return esc(s);
    }
    s.split('$')
        .enumerate()
        .map(|(i, p)| if i % 2 == 1 { math(p) } else { esc(p) })
        .collect()
}

/// Escape text for a quoted HTML attribute value (also quotes, which `esc` leaves alone).
pub fn esc_attr(s: &str) -> String {
    esc(s).replace('\'', "&#39;").replace('"', "&quot;")
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn nice_ticks(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    if hi.partial_cmp(&lo) != Some(std::cmp::Ordering::Greater) {
        return vec![lo];
    }
    let raw = (hi - lo) / n as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let mut t = (lo / step).ceil() * step;
    let mut v = Vec::new();
    while t <= hi + 1e-9 * step {
        v.push(t);
        t += step;
    }
    v
}

pub fn tick_label(v: f64) -> String {
    if v.abs() < 1e-9 {
        return "0".into();
    }
    if v != 0.0 && (v.abs() >= 1e5 || v.abs() < 1e-3) {
        format!("{v:.1e}")
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn bounds(f: &Figure) -> (f64, f64, f64, f64) {
    if !f.categories.is_empty() {
        let n = f.categories.len() as f64;
        let (mut lo, mut hi) = (0.0f64, f64::MIN);
        for s in &f.series {
            for &(_, y) in &s.pts {
                if y.is_finite() {
                    lo = lo.min(y);
                    hi = hi.max(y);
                }
            }
        }
        if hi < lo {
            hi = lo + 1.0;
        }
        return (
            -0.5,
            n - 0.5,
            if lo < 0.0 { lo * 1.08 } else { 0.0 },
            hi * 1.08,
        );
    }
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for s in &f.series {
        for &(x, y) in &s.pts {
            if x.is_finite() && y.is_finite() {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x0 > x1 {
        return (0.0, 1.0, 0.0, 1.0);
    }
    let pad = |a: f64, b: f64| {
        if b - a < 1e-12 {
            (a - 0.5, b + 0.5)
        } else {
            (a, b)
        }
    };
    let (x0, x1) = pad(x0, x1);
    let (y0, y1) = pad(y0, y1);
    if f.equal {
        let (dx, dy) = ((x1 - x0) * 0.04, (y1 - y0) * 0.04);
        return (x0 - dx, x1 + dx, y0 - dy, y1 + dy);
    }
    let dy = (y1 - y0) * 0.05;
    let dx = (x1 - x0) * 0.02;
    (x0 - dx, x1 + dx, y0 - dy, y1 + dy)
}

pub fn svg(f: &Figure) -> String {
    let bars = !f.categories.is_empty();
    let (w, ml, mr, mt) = (720.0, 62.0, 16.0, 14.0);
    let (x0, x1, y0, y1) = bounds(f);
    let avail = w - ml - mr;
    let (pw, ph) = if f.equal {
        let sc = (avail / (x1 - x0)).min(420.0 / (y1 - y0));
        ((x1 - x0) * sc, ((y1 - y0) * sc).max(80.0))
    } else {
        (avail, 400.0 - mt - 70.0)
    };
    let legend: Vec<(usize, &Series)> = f
        .series
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.no_legend)
        .collect();
    let mb =
        if bars { 84.0 } else { 70.0 } + ((legend.len().div_ceil(3)) as f64 - 1.0).max(0.0) * 13.0;
    let h = mt + ph + mb;
    let pl = ml + (avail - pw) / 2.0;
    let pr = pl + pw;
    let px = |x: f64| pl + (x - x0) / (x1 - x0) * pw;
    let py = |y: f64| mt + ph - (y - y0) / (y1 - y0) * ph;
    let mut s = format!(
        "<svg viewBox='0 0 {w} {h}' xmlns='http://www.w3.org/2000/svg' role='img' aria-label='{}'>",
        esc_attr(&f.caption.replace('$', ""))
    );
    let _ = write!(
        s,
        "<rect x='{pl}' y='{mt}' width='{pw}' height='{ph}' class='plotbg'/>"
    );
    if bars {
        for (i, c) in f.categories.iter().enumerate() {
            let _ = write!(
                s,
                "<text x='{0:.1}' y='{1}' text-anchor='middle' class='tick'>{2}</text>",
                px(i as f64),
                mt + ph + 14.0,
                esc(c)
            );
        }
    } else {
        for t in nice_ticks(x0, x1, 8) {
            let _ = write!(s, "<line x1='{0:.1}' x2='{0:.1}' y1='{mt}' y2='{1}' class='grid'/><text x='{0:.1}' y='{2}' text-anchor='middle' class='tick'>{3}</text>", px(t), mt + ph, mt + ph + 14.0, tick_label(t));
        }
    }
    for t in nice_ticks(y0, y1, 6) {
        let _ = write!(s, "<line y1='{0:.1}' y2='{0:.1}' x1='{pl}' x2='{1}' class='grid'/><text x='{2}' y='{3:.1}' text-anchor='end' class='tick'>{4}</text>", py(t), pr, pl - 5.0, py(t) + 3.0, tick_label(t));
    }
    let _ = write!(
        s,
        "<text x='{}' y='{}' text-anchor='middle' class='axl'>{}</text>",
        (pl + pr) / 2.0,
        mt + ph + if bars { 44.0 } else { 32.0 },
        esc(&acd_core::symbols::plain_text(&f.x_label))
    );
    let _ = write!(
        s,
        "<text transform='translate(14 {}) rotate(-90)' text-anchor='middle' class='axl'>{}</text>",
        mt + ph / 2.0,
        esc(&acd_core::symbols::plain_text(&f.y_label))
    );
    let k = f.series.len().max(1) as f64;
    for (i, ser) in f.series.iter().enumerate() {
        let col = format!("#{:06X}", PALETTE[i % PALETTE.len()]);
        if bars {
            let bw = 0.8 / k;
            for &(x, y) in &ser.pts {
                let xa = px(x - 0.4 + i as f64 * bw);
                let xb = px(x - 0.4 + (i as f64 + 1.0) * bw);
                let (ya, yb) = (py(y.max(0.0)), py(y.min(0.0)));
                let _ = write!(s, "<rect x='{xa:.1}' y='{ya:.1}' width='{:.1}' height='{:.1}' fill='{col}'><title>{}: {}</title></rect>", (xb - xa - 0.8).max(0.5), (yb - ya).max(0.4), esc(&ser.name), tick_label(y));
                if f.categories.len() * f.series.len() <= 14 {
                    let _ = write!(
                        s,
                        "<text x='{:.1}' y='{:.1}' text-anchor='middle' class='tick'>{}</text>",
                        (xa + xb) / 2.0,
                        ya - 4.0,
                        tick_label(y)
                    );
                }
            }
        } else if ser.marker {
            for &(x, y) in &ser.pts {
                let _ = write!(s, "<circle cx='{:.1}' cy='{:.1}' r='5' fill='{col}' stroke='#fff' stroke-width='1.2'/>", px(x), py(y));
            }
        } else {
            let mut d = String::new();
            let mut pen = false;
            for &(x, y) in &ser.pts {
                if x.is_finite() && y.is_finite() {
                    let _ = write!(
                        d,
                        "{}{:.1},{:.1} ",
                        if pen { "L" } else { "M" },
                        px(x),
                        py(y)
                    );
                    pen = true;
                } else {
                    if pen && ser.fill {
                        d.push_str("Z ");
                    }
                    pen = false;
                }
            }
            if pen && ser.fill {
                d.push_str("Z ");
            }
            let dash = if ser.dashed || i >= 8 {
                " stroke-dasharray='5 3'"
            } else {
                ""
            };
            let fill = if ser.fill {
                format!("{col}' fill-opacity='.16")
            } else {
                "none".into()
            };
            let _ = write!(
                s,
                "<path d='{d}' fill='{fill}' stroke='{col}' stroke-width='1.8' stroke-linejoin='round'{dash}/>"
            );
        }
    }
    for (li, (i, ser)) in legend.iter().enumerate() {
        let col = format!("#{:06X}", PALETTE[i % PALETTE.len()]);
        let (lx, ly) = (
            ml + 8.0 + (li % 3) as f64 * 230.0,
            h - 12.0 - ((legend.len().div_ceil(3) - 1) as f64 - (li / 3) as f64) * 13.0,
        );
        let _ = write!(s, "<rect x='{lx}' y='{}' width='10' height='{}' fill='{col}' rx='1'/><text x='{}' y='{}' class='leg'>{}</text>", ly - 7.0, if ser.marker || bars || ser.fill { 8.0 } else { 3.0 }, lx + 14.0, ly, esc(&acd_core::symbols::plain_text(&ser.name)));
    }
    s.push_str("</svg>");
    s
}

pub fn render(r: &Report) -> String {
    let flat = r.flat();
    let mut h = String::new();
    let _ = write!(h, "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>{}</title><style>{CSS}</style></head><body>", esc(&r.title));
    h.push_str("<nav id='toc'><div class='tt'>Contents</div>");
    for it in &flat {
        let id = format!("s{}", it.number.replace('.', "_"));
        let _ = write!(
            h,
            "<a class='d{}' href='#{id}'>{} {}</a>",
            it.depth.min(2),
            it.number,
            esc(&it.section.title)
        );
    }
    h.push_str("<a class='d0' href='#refs'>References</a></nav><main>");
    let _ = write!(
        h,
        "<header class='cover'><h1>{}</h1><p class='sub'>{}</p><table class='meta'>",
        esc(&r.title),
        esc(&r.subtitle)
    );
    for (k, v) in &r.meta {
        let _ = write!(h, "<tr><th>{}</th><td>{}</td></tr>", esc(k), esc(v));
    }
    let _ = write!(
        h,
        "</table><p class='sub'>{} tables, {} figures, {} tabulated data items.</p></header>",
        r.tables().len(),
        r.figures().len(),
        r.data_items()
    );
    let (mut tn, mut fnum) = (0, 0);
    for it in &flat {
        let id = format!("s{}", it.number.replace('.', "_"));
        let lvl = match it.depth {
            0 => "h2",
            1 => "h3",
            _ => "h4",
        };
        let pre = if it.appendix && it.depth == 0 {
            "Appendix "
        } else {
            ""
        };
        let _ = write!(
            h,
            "<section id='{id}'><{lvl}>{pre}{} {}</{lvl}>",
            it.number,
            esc(&it.section.title)
        );
        for b in &it.section.blocks {
            match b {
                Block::Para(t) => {
                    let _ = write!(h, "<p>{}</p>", rich(t));
                }
                Block::Eq { text, .. } => {
                    let _ = write!(h, "<div class='eq'>{}</div>", rich(text));
                }
                Block::List(v) => {
                    h.push_str("<ul>");
                    for i in v {
                        let _ = write!(h, "<li>{}</li>", rich(i));
                    }
                    h.push_str("</ul>");
                }
                Block::Hook(t) => {
                    let _ = write!(
                        h,
                        "<div class='hook'><b>Pending module.</b> {}</div>",
                        esc(t)
                    );
                }
                Block::Table(t) => {
                    tn += 1;
                    let _ = write!(h, "<figure class='tbl'><figcaption><b>Table {tn}.</b> {}</figcaption><div class='scroll'><table><thead><tr>", rich(&t.caption));
                    for (i, c) in t.header.iter().enumerate() {
                        let cls = if super::pdf::numeric_column(t, i) {
                            " class='n'"
                        } else {
                            ""
                        };
                        let _ = write!(h, "<th{cls}>{}</th>", rich(c));
                    }
                    h.push_str("</tr></thead><tbody>");
                    for row in &t.rows {
                        h.push_str("<tr>");
                        for (i, c) in row.iter().enumerate() {
                            let cls = if i > 0 && c.parse::<f64>().is_ok() {
                                " class='n'"
                            } else {
                                ""
                            };
                            let _ = write!(h, "<td{cls}>{}</td>", rich(c));
                        }
                        h.push_str("</tr>");
                    }
                    h.push_str("</tbody></table></div>");
                    if !t.note.is_empty() {
                        let _ = write!(h, "<div class='note'>{}</div>", rich(&t.note));
                    }
                    h.push_str("</figure>");
                }
                Block::Fig(f) => {
                    fnum += 1;
                    let _ = write!(
                        h,
                        "<figure class='fig'>{}<figcaption><b>Figure {fnum}.</b> {}</figcaption>",
                        svg(f),
                        rich(&f.caption)
                    );
                    if !f.note.is_empty() {
                        let _ = write!(h, "<div class='note'>{}</div>", rich(&f.note));
                    }
                    h.push_str("</figure>");
                }
            }
        }
        h.push_str("</section>");
    }
    h.push_str("<section id='refs'><h2>References</h2><ol class='refs'>");
    for rf in &r.refs {
        let _ = write!(h, "<li id='ref-{}'>{}</li>", esc(&rf.key), esc(&rf.text));
    }
    h.push_str("</ol></section></main></body></html>");
    h
}

const CSS: &str = r#"
:root{--bg:#fff;--fg:#1a1a1a;--mut:#666;--line:#d8d8d8;--acc:#0072B2;--card:#f6f6f6}
@media(prefers-color-scheme:dark){:root{--bg:#000;--fg:#e6e6e6;--mut:#999;--line:#2a2a2a;--acc:#56B4E9;--card:#0d0d0d}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 Inter,system-ui,Segoe UI,sans-serif;display:flex}
#toc{position:sticky;top:0;height:100vh;overflow:auto;width:300px;flex:none;padding:14px;border-right:1px solid var(--line);font-size:13px}
#toc a{display:block;color:var(--fg);text-decoration:none;padding:2px 4px;border-radius:4px}#toc a:hover{background:var(--card);color:var(--acc)}
#toc a.d1{padding-left:18px;color:var(--mut)}#toc a.d2{padding-left:34px;color:var(--mut);font-size:12px}#toc .tt{font-weight:700;margin-bottom:8px}
main{max-width:1000px;padding:24px 36px 80px;min-width:0}
h1{font-size:30px;margin:0 0 4px}h2{margin-top:44px;border-bottom:1px solid var(--line);padding-bottom:4px}h3{margin-top:26px}
.sub{color:var(--mut)}table.meta th{text-align:left;padding-right:18px;color:var(--mut);font-weight:500}
table{border-collapse:collapse;font-size:12.5px;width:100%}th,td{border-bottom:1px solid var(--line);padding:3px 8px;text-align:left;vertical-align:top}
th{background:var(--card);position:sticky;top:0}th.n{text-align:right}td.n{text-align:right;font-family:'JetBrains Mono',ui-monospace,Consolas,monospace;font-size:12px;font-variant-numeric:tabular-nums}
figure{margin:16px 0}figcaption{font-size:13px;margin-bottom:4px}.scroll{overflow-x:auto;max-height:70vh;overflow-y:auto}
.note{font-size:12px;color:var(--mut);margin-top:3px}.eq{font-family:Cambria Math,Georgia,serif;background:var(--card);padding:8px 14px;margin:8px 0;border-left:3px solid var(--acc);overflow-x:auto;white-space:pre}
.hook{border:1px dashed var(--mut);padding:8px 12px;margin:10px 0;color:var(--mut);border-radius:6px}
span.m{font-family:Cambria Math,Georgia,serif;white-space:nowrap}sub,sup{font-size:.72em;line-height:0}svg{width:100%;height:auto}.plotbg{fill:var(--card)}.grid{stroke:var(--line)}.tick,.leg{font-size:10px;fill:var(--mut)}.axl{font-size:11px;fill:var(--fg)}
.refs li{margin:3px 0;font-size:13px}
@media(max-width:800px){#toc{display:none}main{padding:14px}}
@media print{#toc{display:none}.scroll{max-height:none}}
"#;

#[cfg(test)]
mod attr_tests {
    use super::*;

    #[test]
    fn caption_cannot_break_out_of_the_aria_label() {
        let f = Figure {
            caption: "x' onload='alert(1)\" $a_b$".into(),
            x_label: String::new(),
            y_label: String::new(),
            series: vec![],
            note: String::new(),
        };
        let s = svg(&f);
        assert!(!s.contains("onload='"), "{s}");
        assert!(s.contains("aria-label='x&#39; onload=&#39;alert(1)&quot; a_b'"));
    }
}
