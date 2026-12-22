//! Flowed PDF renderer built on the pure-Rust page writer: title page, TOC with page numbers,
//! numbered sections, wrapped tables with repeated headers, line-chart figures, references.

use super::html::{bounds, tick_label};
use super::model::*;
use crate::pdfw::{text_width, Doc, Font, Page, Rgb};

use acd_core::symbols::{runs, Run};

fn run_font(r: &Run, base: Font) -> Font {
    if r.greek {
        Font::Symbol
    } else if r.italic {
        Font::Italic
    } else if base == Font::Bold {
        Font::Bold
    } else {
        Font::Regular
    }
}

fn run_w(r: &Run, base: Font, size: f64) -> f64 {
    let sz = size * r.scale;
    if r.greek {
        0.62 * sz * r.text.chars().count() as f64
    } else {
        text_width(&r.text, run_font(r, base), sz)
    }
}

/// Width of text that may contain `$...$` math segments.
fn rw(s: &str, font: Font, size: f64) -> f64 {
    if !s.contains('$') {
        return text_width(s, font, size);
    }
    s.split('$')
        .enumerate()
        .map(|(i, p)| {
            if i % 2 == 1 {
                runs(p).iter().map(|r| run_w(r, font, size)).sum()
            } else {
                text_width(p, font, size)
            }
        })
        .sum()
}

/// Draw text with `$...$` math (sub/superscripts, Greek) starting at `x`; `y` is the baseline.
fn put(pg: &mut Page, x: f64, y: f64, s: &str, font: Font, size: f64, col: Rgb) {
    if !s.contains('$') {
        pg.text(x, y, s, font, size, col);
        return;
    }
    let mut x = x;
    for (i, p) in s.split('$').enumerate() {
        if i % 2 == 0 {
            pg.text(x, y, p, font, size, col);
            x += text_width(p, font, size);
        } else {
            for r in runs(p) {
                pg.text(
                    x,
                    y + r.dy * size,
                    &r.text,
                    run_font(&r, font),
                    size * r.scale,
                    col,
                );
                x += run_w(&r, font, size);
            }
        }
    }
}

const W: f64 = 612.0;
const H: f64 = 792.0;
const ML: f64 = 54.0;
const MR: f64 = 54.0;
const MT: f64 = 60.0;
const MB: f64 = 60.0;
const INK: Rgb = Rgb(0.1, 0.1, 0.1);
const MUT: Rgb = Rgb(0.4, 0.4, 0.4);

pub(crate) fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2013}' | '\u{2014}' => '-',
            c => c,
        })
        .collect()
}

/// Split on whitespace outside `$...$` math.
fn tokens(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    let mut math = false;
    for c in s.chars() {
        if c == '$' {
            math = !math;
        }
        if c.is_whitespace() && !math {
            if !cur.is_empty() {
                v.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        v.push(cur);
    }
    v
}

fn wrap(s: &str, font: Font, size: f64, max: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in tokens(s) {
        // Hard-split words wider than the column.
        let mut word = word.to_string();
        while !word.contains('$') && text_width(&word, font, size) > max && word.chars().count() > 1
        {
            let mut cut = String::new();
            for c in word.chars() {
                if text_width(&format!("{cut}{c}"), font, size) > max {
                    break;
                }
                cut.push(c);
            }
            let n = cut.chars().count().max(1);
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            lines.push(cut);
            word = word.chars().skip(n).collect();
        }
        let cand = if cur.is_empty() {
            word.clone()
        } else {
            format!("{cur} {word}")
        };
        if rw(&cand, font, size) <= max {
            cur = cand;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word;
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

struct Flow {
    pages: Vec<Page>,
    y: f64,
    heads: Vec<(String, String, usize, usize)>, // number, title, depth, body page index
}

impl Flow {
    fn new() -> Flow {
        Flow {
            pages: vec![Page::new(W, H)],
            y: MT,
            heads: Vec::new(),
        }
    }
    fn page(&mut self) -> &mut Page {
        self.pages.last_mut().unwrap()
    }
    fn need(&mut self, h: f64) {
        if self.y + h > H - MB {
            self.pages.push(Page::new(W, H));
            self.y = MT;
        }
    }
    fn para(&mut self, t: &str, font: Font, size: f64, indent: f64, col: Rgb) {
        let lines = wrap(&ascii(t), font, size, W - ML - MR - indent);
        for l in lines {
            self.need(size * 1.35);
            let y = self.y + size;
            put(self.page(), ML + indent, y, &l, font, size, col);
            self.y += size * 1.35;
        }
        self.y += 3.0;
    }
}

const PAD: f64 = 4.0;
const ACCENT: u32 = 0x0072B2;

fn is_blank(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || t == "-"
}

fn is_num(s: &str) -> bool {
    let t = s.trim().trim_end_matches('%');
    !t.is_empty() && t.parse::<f64>().is_ok()
}

/// Split a number at the decimal point into (integer part, ".fraction" part).
fn split_dec(s: &str) -> (&str, &str) {
    let t = s.trim();
    match t.find('.') {
        Some(i) => (&t[..i], &t[i..]),
        None => match t.find(['e', 'E']) {
            Some(i) => (&t[..i], &t[i..]),
            None => (t, ""),
        },
    }
}

/// A column is numeric when at least half of its non-blank cells are numbers.
pub(super) fn numeric_column(t: &Table, c: usize) -> bool {
    let cells: Vec<&str> = t
        .rows
        .iter()
        .filter_map(|r| r.get(c).map(|s| s.as_str()))
        .filter(|s| !is_blank(s))
        .collect();
    !cells.is_empty() && cells.iter().filter(|s| is_num(s)).count() * 2 >= cells.len()
}

fn table(f: &mut Flow, n: &str, t: &Table) {
    let size = 7.5;
    let lh = size * 1.3;
    let full = W - ML - MR;
    let nc = t.header.len().max(1);
    let numeric: Vec<bool> = (0..nc).map(|c| numeric_column(t, c)).collect();
    // Decimal-aligned numeric columns: widest integer and fraction parts.
    let dec: Vec<(f64, f64)> = (0..nc)
        .map(|c| {
            let (mut wi, mut wf) = (0.0f64, 0.0f64);
            if numeric[c] {
                for r in &t.rows {
                    if let Some(x) = r.get(c).filter(|x| is_num(x)) {
                        let (i, fr) = split_dec(x);
                        wi = wi.max(text_width(i, Font::Regular, size));
                        wf = wf.max(text_width(fr, Font::Regular, size));
                    }
                }
            }
            (wi, wf)
        })
        .collect();
    // Column widths from content, capped, then scaled to fit.
    let mut cw: Vec<f64> = (0..nc)
        .map(|c| {
            let mut m = rw(&ascii(&t.header[c]), Font::Bold, size);
            for r in &t.rows {
                if let Some(x) = r.get(c) {
                    if numeric[c] && is_num(x) {
                        continue;
                    }
                    m = m.max(rw(&ascii(x), Font::Regular, size));
                }
            }
            if numeric[c] {
                m = m.max(dec[c].0 + dec[c].1);
            }
            (m + 2.0 * PAD).min(full * 0.45)
        })
        .collect();
    // Minimum width: the longest unbreakable word in the column (header or body).
    let minw: Vec<f64> = (0..nc)
        .map(|c| {
            let mut m = 0.0f64;
            let words = t.header[c]
                .split_whitespace()
                .map(|w| (w, Font::Bold))
                .chain(
                    t.rows
                        .iter()
                        .filter_map(|r| r.get(c))
                        .flat_map(|x| x.split_whitespace().map(|w| (w, Font::Regular))),
                );
            for (w, f) in words {
                m = m.max(rw(&ascii(w), f, size));
            }
            if numeric[c] {
                m = m.max(dec[c].0 + dec[c].1);
            }
            (m + 2.0 * PAD).min(full * 0.3)
        })
        .collect();
    for _ in 0..8 {
        let tot: f64 = cw.iter().sum();
        let free: f64 = cw.iter().zip(&minw).map(|(w, m)| (w - m).max(0.0)).sum();
        if tot <= full + 0.01 {
            // Spare width goes to text columns; numeric columns keep their natural width.
            let extra = full - tot;
            let sum: f64 = (0..nc).filter(|&c| !numeric[c]).map(|c| cw[c]).sum();
            if sum > 0.0 {
                for c in (0..nc).filter(|&c| !numeric[c]) {
                    cw[c] += extra * cw[c] / sum;
                }
            } else {
                for w in cw.iter_mut() {
                    *w += extra * *w / tot;
                }
            }
            break;
        }
        let over = tot - full;
        let k = (1.0 - over / free.max(1.0)).max(0.0);
        for (w, m) in cw.iter_mut().zip(&minw) {
            *w = m + (*w - m).max(0.0) * k;
        }
    }
    let cap = wrap(
        &ascii(&format!("Table {n}. {}", t.caption)),
        Font::Bold,
        8.5,
        full,
    );
    f.need(lh * 7.0 + cap.len() as f64 * 11.0);
    for l in cap {
        let y = f.y + 8.5;
        put(f.page(), ML, y, &l, Font::Bold, 8.5, INK);
        f.y += 11.0;
    }
    f.y += 3.0;
    let head = |f: &mut Flow| {
        let y = f.y;
        let cells: Vec<Vec<String>> = t
            .header
            .iter()
            .enumerate()
            .map(|(i, h)| wrap(&ascii(h), Font::Bold, size, cw[i] - 2.0 * PAD))
            .collect();
        let hh = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f64 * lh + 5.0;
        f.page()
            .rect(ML, y, full, hh, Some(Rgb(0.94, 0.955, 0.975)), None);
        f.page().line(ML, y, ML + full, y, INK, 1.0);
        f.page().line(ML, y + hh, ML + full, y + hh, INK, 0.5);
        let mut x = ML;
        for (i, lines) in cells.iter().enumerate() {
            for (li, l) in lines.iter().enumerate() {
                let ty = y + size + 2.5 + li as f64 * lh;
                if numeric[i] {
                    put_right(f.page(), x + cw[i] - PAD, ty, l, Font::Bold, size, INK);
                } else {
                    put(f.page(), x + PAD, ty, l, Font::Bold, size, INK);
                }
            }
            x += cw[i];
        }
        f.y += hh;
    };
    head(f);
    for (ri, r) in t.rows.iter().enumerate() {
        let cells: Vec<Vec<String>> = (0..nc)
            .map(|c| {
                let s = r.get(c).map(|s| s.as_str()).unwrap_or("");
                if numeric[c] && is_num(s) {
                    vec![s.trim().to_string()]
                } else {
                    wrap(&ascii(s), Font::Regular, size, cw[c] - 2.0 * PAD)
                }
            })
            .collect();
        let h = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f64 * lh + 3.0;
        if f.y + h > H - MB {
            let y = f.y;
            f.page().line(ML, y, ML + full, y, INK, 0.8);
            f.pages.push(Page::new(W, H));
            f.y = MT;
            head(f);
        }
        let y = f.y;
        if ri % 2 == 1 {
            f.page()
                .rect(ML, y, full, h, Some(Rgb(0.972, 0.974, 0.978)), None);
        }
        let mut x = ML;
        for (c, lines) in cells.iter().enumerate() {
            let raw = r.get(c).map(|s| s.as_str()).unwrap_or("");
            for (li, l) in lines.iter().enumerate() {
                let ty = y + size + 1.5 + li as f64 * lh;
                let col = if is_blank(raw) { MUT } else { INK };
                if numeric[c] && is_num(raw) {
                    let (ip, _) = split_dec(l);
                    let dot_x = x + cw[c] - PAD - dec[c].1;
                    let iw = text_width(ip, Font::Regular, size);
                    f.page().text(dot_x - iw, ty, l, Font::Regular, size, col);
                } else if numeric[c] && l.chars().count() <= 3 {
                    f.page()
                        .text_right(x + cw[c] - PAD, ty, l, Font::Regular, size, col);
                } else {
                    put(f.page(), x + PAD, ty, l, Font::Regular, size, col);
                }
            }
            x += cw[c];
        }
        f.y += h;
    }
    let y = f.y;
    f.page().line(ML, y, ML + full, y, INK, 1.0);
    f.y += 4.0;
    if !t.note.is_empty() {
        f.para(&t.note, Font::Italic, 7.2, 0.0, MUT);
    }
    f.y += 8.0;
}

/// Right-aligned text that may contain `$...$` math.
fn put_right(pg: &mut Page, x: f64, y: f64, s: &str, font: Font, size: f64, col: Rgb) {
    put(pg, x - rw(s, font, size), y, s, font, size, col);
}

fn figure(f: &mut Flow, n: &str, fg: &Figure) {
    let full = W - ML - MR;
    let lm = 44.0;
    let bars = !fg.categories.is_empty();
    let bm = if bars { 46.0 } else { 34.0 };
    let (x0, x1, y0, y1) = bounds(fg);
    let avail_w = full - lm - 6.0;
    let (pw, ph) = if fg.equal {
        let s = (avail_w / (x1 - x0)).min(300.0 / (y1 - y0));
        ((x1 - x0) * s, ((y1 - y0) * s).max(40.0))
    } else {
        (avail_w, 200.0)
    };
    let legend: Vec<(usize, &Series)> = fg
        .series
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.no_legend)
        .collect();
    let legend_rows = legend.len().div_ceil(3) as f64;
    let cap = wrap(
        &ascii(&format!("Figure {n}. {}", fg.caption)),
        Font::Bold,
        8.5,
        full,
    );
    let total = ph + bm + legend_rows * 10.0 + cap.len() as f64 * 11.0 + 12.0;
    f.need(total);
    let top = f.y;
    let pl = ML + lm + (avail_w - pw) / 2.0;
    let (pr, pt, pb) = (pl + pw, top + 4.0, top + 4.0 + ph);
    let px = |x: f64| pl + (x - x0) / (x1 - x0) * (pr - pl);
    let py = |y: f64| pb - (y - y0) / (y1 - y0) * (pb - pt);
    let pg = f.page();
    let grid = Rgb(0.90, 0.91, 0.93);
    let axis = Rgb(0.45, 0.47, 0.5);
    if bars {
        let gw = (px(1.0) - px(0.0)).abs();
        for (i, c) in fg.categories.iter().enumerate() {
            let x = px(i as f64);
            pg.line(x, pb, x, pb + 2.5, axis, 0.6);
            for (k, l) in wrap(&ascii(c), Font::Regular, 6.3, gw * 0.95)
                .iter()
                .take(3)
                .enumerate()
            {
                pg.text_center(x, pb + 10.0 + k as f64 * 7.2, l, Font::Regular, 6.3, MUT);
            }
        }
    } else {
        for t in ticks(x0, x1, 7) {
            pg.line(px(t), pt, px(t), pb, Rgb(0.955, 0.96, 0.97), 0.4);
            pg.line(px(t), pb, px(t), pb + 2.5, axis, 0.6);
            pg.text_center(px(t), pb + 10.0, &tick_label(t), Font::Regular, 6.5, MUT);
        }
    }
    for t in ticks(y0, y1, 5) {
        pg.line(pl, py(t), pr, py(t), grid, 0.5);
        pg.text_right(
            pl - 3.0,
            py(t) + 2.3,
            &tick_label(t),
            Font::Regular,
            6.5,
            MUT,
        );
    }
    pg.text_center(
        (pl + pr) / 2.0,
        pb + bm - 2.0,
        &ascii(&acd_core::symbols::plain_text(&fg.x_label)),
        Font::Regular,
        7.5,
        INK,
    );
    pg.text_vertical(
        ML + 8.0,
        (pt + pb) / 2.0,
        &ascii(&acd_core::symbols::plain_text(&fg.y_label)),
        Font::Regular,
        7.5,
        INK,
    );
    pg.line(pl, pb, pr, pb, axis, 0.8);
    pg.line(pl, pt, pl, pb, axis, 0.8);
    pg.save();
    pg.clip_rect(pl - 2.0, pt - 2.0, pr - pl + 4.0, pb - pt + 4.0);
    let k = fg.series.len().max(1) as f64;
    for (i, s) in fg.series.iter().enumerate() {
        let col = Rgb::hex(PALETTE[i % 8]);
        if bars {
            let bw = 0.8 / k;
            for &(x, y) in &s.pts {
                let xa = px(x - 0.4 + i as f64 * bw);
                let xb = px(x - 0.4 + (i as f64 + 1.0) * bw);
                let (ya, yb) = (py(y.max(0.0)), py(y.min(0.0)));
                pg.rect(
                    xa,
                    ya,
                    (xb - xa - 0.6).max(0.5),
                    (yb - ya).max(0.3),
                    Some(col),
                    None,
                );
                if fg.categories.len() * fg.series.len() <= 14 {
                    pg.text_center(
                        (xa + xb) / 2.0,
                        ya - 2.5,
                        &tick_label(y),
                        Font::Regular,
                        6.3,
                        INK,
                    );
                }
            }
        } else if s.marker {
            for &(x, y) in &s.pts {
                pg.circle(px(x), py(y), 2.9, col, Some(Rgb(1.0, 1.0, 1.0)));
            }
        } else {
            let mut segs: Vec<Vec<(f64, f64)>> = vec![Vec::new()];
            for &(x, y) in &s.pts {
                if x.is_finite() && y.is_finite() {
                    segs.last_mut().unwrap().push((px(x), py(y)));
                } else if !segs.last().unwrap().is_empty() {
                    segs.push(Vec::new());
                }
            }
            for mut seg in segs {
                if s.fill && seg.len() > 2 {
                    pg.polygon(&seg, col.mix(Rgb(1.0, 1.0, 1.0), 0.82));
                    seg.push(seg[0]);
                }
                if s.dashed {
                    pg.dash(3.0, 2.0);
                }
                pg.polyline(&seg, col, if s.fill { 1.1 } else { 1.6 });
                if s.dashed {
                    pg.dash(0.0, 0.0);
                }
            }
        }
    }
    pg.restore();
    for (li, (i, s)) in legend.iter().enumerate() {
        let col = Rgb::hex(PALETTE[i % 8]);
        let lx = ML + lm + (li % 3) as f64 * (full - lm) / 3.0;
        let ly = pb + bm + 8.0 + (li / 3) as f64 * 10.0;
        if s.marker || bars || s.fill {
            pg.rect(lx + 1.0, ly - 5.0, 8.0, 6.0, Some(col), None);
        } else {
            pg.line(lx, ly - 2.3, lx + 10.0, ly - 2.3, col, 1.6);
        }
        pg.text(
            lx + 14.0,
            ly,
            &crate::pdfw::fit(
                &ascii(&s.name),
                Font::Regular,
                6.5,
                (full - lm) / 3.0 - 18.0,
            ),
            Font::Regular,
            6.5,
            INK,
        );
    }
    f.y = pb + bm + 8.0 + legend_rows * 10.0 + 2.0;
    for l in cap {
        let y = f.y + 8.5;
        put(f.page(), ML, y, &l, Font::Bold, 8.5, INK);
        f.y += 11.0;
    }
    f.y += 8.0;
}

fn ticks(lo: f64, hi: f64, n: usize) -> Vec<f64> {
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

pub fn render(r: &Report) -> Vec<u8> {
    let flat = r.flat();
    let mut f = Flow::new();
    let (mut tn, mut fnum) = (0, 0);
    for it in &flat {
        let size = match it.depth {
            0 => 15.0,
            1 => 11.5,
            _ => 10.0,
        };
        if it.depth == 0 && !f.pages.last().map(|_| f.y < MT + 1.0).unwrap_or(true) {
            f.pages.push(Page::new(W, H));
            f.y = MT;
        }
        f.need(size * 3.0 + 40.0);
        let label = if it.appendix && it.depth == 0 {
            format!("Appendix {}", it.number)
        } else {
            it.number.clone()
        };
        f.heads.push((
            label.clone(),
            it.section.title.clone(),
            it.depth,
            f.pages.len() - 1,
        ));
        f.y += if it.depth == 0 { 4.0 } else { 6.0 };
        let y = f.y + size;
        f.page().text(
            ML,
            y,
            &ascii(&format!("{label}  {}", it.section.title)),
            Font::Bold,
            size,
            INK,
        );
        f.y += size * 1.6;
        if it.depth == 0 {
            let y = f.y - 4.0;
            f.page().line(ML, y, W - MR, y, Rgb(0.7, 0.7, 0.7), 0.6);
        }
        for b in &it.section.blocks {
            match b {
                Block::Para(t) => f.para(t, Font::Regular, 9.0, 0.0, INK),
                Block::Eq { text, .. } => {
                    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
                    f.y += 2.0;
                    for l in lines {
                        for w in wrap(&ascii(&l), Font::Italic, 8.8, W - ML - MR - 40.0) {
                            f.need(13.0);
                            let y = f.y + 9.0;
                            put(f.page(), ML + 28.0, y, &w, Font::Italic, 8.8, INK);
                            f.y += 12.0;
                        }
                    }
                    f.y += 4.0;
                }
                Block::List(v) => {
                    for i in v {
                        let lines = wrap(&ascii(i), Font::Regular, 9.0, W - ML - MR - 14.0);
                        for (k, l) in lines.iter().enumerate() {
                            f.need(12.5);
                            let y = f.y + 9.0;
                            if k == 0 {
                                f.page().text(ML + 3.0, y, "-", Font::Regular, 9.0, INK);
                            }
                            put(f.page(), ML + 14.0, y, l, Font::Regular, 9.0, INK);
                            f.y += 12.2;
                        }
                    }
                    f.y += 3.0;
                }
                Block::Hook(t) => f.para(
                    &format!("[Pending module] {t}"),
                    Font::Italic,
                    8.5,
                    8.0,
                    MUT,
                ),
                Block::Table(t) => {
                    tn += 1;
                    table(&mut f, &tn.to_string(), t)
                }
                Block::Fig(g) => {
                    fnum += 1;
                    figure(&mut f, &fnum.to_string(), g)
                }
            }
        }
    }
    f.pages.push(Page::new(W, H));
    f.y = MT;
    f.heads
        .push(("".into(), "References".into(), 0, f.pages.len() - 1));
    let y = f.y + 15.0;
    f.page().text(ML, y, "References", Font::Bold, 15.0, INK);
    f.y += 28.0;
    for (i, rf) in r.refs.iter().enumerate() {
        f.para(
            &format!("[{}] {}", i + 1, rf.text),
            Font::Regular,
            8.3,
            0.0,
            INK,
        );
    }

    // Assemble: title page, TOC pages, body.
    let toc_lines = f.heads.len() + 2;
    let per_page = 56usize;
    let toc_pages = toc_lines.div_ceil(per_page).max(1);
    let mut doc = Doc::new(&ascii(&r.title));
    let mut tp = Page::new(W, H);
    let accent = Rgb::hex(ACCENT);
    tp.rect(0.0, 0.0, W, 16.0, Some(accent), None);
    tp.rect(0.0, 16.0, W, 2.5, Some(INK), None);
    tp.rect(ML, 168.0, 46.0, 3.0, Some(accent), None);
    tp.text(
        ML,
        190.0,
        "ENGINEERING DESIGN REPORT",
        Font::Bold,
        9.0,
        accent,
    );
    let mut y = 232.0;
    for l in wrap(&ascii(&r.title), Font::Bold, 28.0, W - ML - MR) {
        tp.text(ML, y, &l, Font::Bold, 28.0, INK);
        y += 34.0;
    }
    y -= 12.0;
    for l in wrap(&ascii(&r.subtitle), Font::Regular, 13.0, W - ML - MR) {
        tp.text(ML, y, &l, Font::Regular, 13.0, MUT);
        y += 17.0;
    }
    y = y.max(330.0) + 20.0;
    tp.line(ML, y - 12.0, W - MR, y - 12.0, Rgb(0.8, 0.82, 0.85), 0.6);
    for (k, v) in &r.meta {
        let lines = wrap(&ascii(v), Font::Regular, 9.5, W - ML - MR - 150.0);
        tp.text(ML, y, &ascii(k), Font::Bold, 9.5, MUT);
        for l in &lines {
            tp.text(ML + 150.0, y, l, Font::Regular, 9.5, INK);
            y += 13.0;
        }
        y += 4.0;
        tp.line(ML, y - 10.0, W - MR, y - 10.0, Rgb(0.9, 0.91, 0.93), 0.4);
    }
    tp.text(
        ML,
        y + 12.0,
        &format!(
            "{} tables, {} figures, {} tabulated data items",
            r.tables().len(),
            r.figures().len(),
            r.data_items()
        ),
        Font::Italic,
        9.0,
        MUT,
    );
    tp.rect(0.0, H - 6.0, W, 6.0, Some(accent), None);
    doc.pages.push(tp);
    let mut toc: Vec<Page> = (0..toc_pages).map(|_| Page::new(W, H)).collect();
    toc[0].text(ML, MT + 14.0, "Contents", Font::Bold, 15.0, INK);
    for (i, (num, title, depth, pg)) in f.heads.iter().enumerate() {
        let page_no = pg + 2 + toc_pages;
        let (pi, li) = ((i + 2) / per_page, (i + 2) % per_page);
        let y = MT + 14.0 + li as f64 * 11.8 + if pi == 0 { 10.0 } else { 0.0 };
        let ind = if *depth == 0 { 0.0 } else { 16.0 };
        let font = if *depth == 0 {
            Font::Bold
        } else {
            Font::Regular
        };
        let label = if num.is_empty() {
            title.clone()
        } else {
            format!("{num}  {title}")
        };
        let t = &mut toc[pi.min(toc_pages - 1)];
        t.text(
            ML + ind,
            y,
            &crate::pdfw::fit(&ascii(&label), font, 8.8, W - ML - MR - ind - 30.0),
            font,
            8.8,
            INK,
        );
        t.text_right(W - MR, y, &page_no.to_string(), Font::Regular, 8.8, MUT);
    }
    doc.pages.extend(toc);
    doc.pages.extend(f.pages);
    let total = doc.pages.len();
    for (i, p) in doc.pages.iter_mut().enumerate().skip(1) {
        p.text_center(
            W / 2.0,
            H - 30.0,
            &format!("{}", i + 1),
            Font::Regular,
            8.0,
            MUT,
        );
        p.line(ML, 40.0, W - MR, 40.0, Rgb(0.8, 0.82, 0.85), 0.5);
        p.line(ML, H - 40.0, W - MR, H - 40.0, Rgb(0.8, 0.82, 0.85), 0.5);
        p.text(ML, 34.0, &ascii(&r.title), Font::Regular, 7.5, MUT);
        p.text_right(
            W - MR,
            34.0,
            &format!("{} / {total}", i + 1),
            Font::Regular,
            7.5,
            MUT,
        );
    }
    r.stamp.pdf(&mut doc);
    doc.finish()
}
