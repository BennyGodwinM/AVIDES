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

fn put_right(pg: &mut Page, xr: f64, y: f64, s: &str, font: Font, size: f64, col: Rgb) {
    let w = rw(s, font, size);
    put(pg, xr - w, y, s, font, size, col);
}

const W: f64 = 612.0;
const H: f64 = 792.0;
const ML: f64 = 54.0;
const MR: f64 = 54.0;
const MT: f64 = 60.0;
const MB: f64 = 60.0;
const INK: Rgb = Rgb(0.1, 0.1, 0.1);
const MUT: Rgb = Rgb(0.4, 0.4, 0.4);

fn ascii(s: &str) -> String {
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

fn table(f: &mut Flow, n: &str, t: &Table) {
    let size = 7.2;
    let lh = size * 1.3;
    let full = W - ML - MR;
    let nc = t.header.len().max(1);
    // Column widths from content, capped, then scaled to fit.
    let mut cw: Vec<f64> = (0..nc)
        .map(|c| {
            let mut m = rw(&ascii(&t.header[c]), Font::Bold, size);
            for r in &t.rows {
                if let Some(x) = r.get(c) {
                    m = m.max(rw(&ascii(x), Font::Regular, size));
                }
            }
            (m + 8.0).min(full * 0.45)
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
            (m + 6.0).min(full * 0.3)
        })
        .collect();
    for _ in 0..8 {
        let tot: f64 = cw.iter().sum();
        let free: f64 = cw.iter().zip(&minw).map(|(w, m)| (w - m).max(0.0)).sum();
        if tot <= full + 0.01 {
            let extra = (full - tot) / nc as f64;
            for w in cw.iter_mut() {
                *w += extra;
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
    f.need(lh * 4.0 + cap.len() as f64 * 11.0);
    for l in cap {
        let y = f.y + 8.5;
        put(f.page(), ML, y, &l, Font::Bold, 8.5, INK);
        f.y += 11.0;
    }
    f.y += 2.0;
    let head = |f: &mut Flow| {
        let y = f.y;
        let cells: Vec<Vec<String>> = t
            .header
            .iter()
            .enumerate()
            .map(|(i, h)| wrap(&ascii(h), Font::Bold, size, cw[i] - 4.0))
            .collect();
        let hh = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f64 * lh + 2.0;
        f.page()
            .rect(ML, y, full, hh, Some(Rgb(0.89, 0.91, 0.94)), None);
        let mut x = ML;
        for (i, lines) in cells.iter().enumerate() {
            for (li, l) in lines.iter().enumerate() {
                put(
                    f.page(),
                    x + 2.0,
                    y + size + 1.0 + li as f64 * lh,
                    l,
                    Font::Bold,
                    size,
                    INK,
                );
            }
            x += cw[i];
        }
        f.y += hh;
    };
    head(f);
    for (ri, r) in t.rows.iter().enumerate() {
        let cells: Vec<Vec<String>> = (0..nc)
            .map(|c| {
                wrap(
                    &ascii(r.get(c).map(|s| s.as_str()).unwrap_or("")),
                    Font::Regular,
                    size,
                    cw[c] - 4.0,
                )
            })
            .collect();
        let h = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f64 * lh + 1.5;
        if f.y + h > H - MB {
            f.pages.push(Page::new(W, H));
            f.y = MT;
            head(f);
        }
        let y = f.y;
        if ri % 2 == 1 {
            f.page()
                .rect(ML, y, full, h, Some(Rgb(0.965, 0.965, 0.965)), None);
        }
        let mut x = ML;
        for (c, lines) in cells.iter().enumerate() {
            let numeric = c > 0 && r.get(c).map(|s| s.parse::<f64>().is_ok()).unwrap_or(false);
            for (li, l) in lines.iter().enumerate() {
                let ty = y + size + li as f64 * lh;
                if numeric {
                    f.page()
                        .text_right(x + cw[c] - 2.0, ty, l, Font::Regular, size, INK);
                } else {
                    put(f.page(), x + 2.0, ty, l, Font::Regular, size, INK);
                }
            }
            x += cw[c];
        }
        f.y += h;
    }
    let y = f.y;
    f.page().line(ML, y, ML + full, y, MUT, 0.5);
    f.y += 3.0;
    if !t.note.is_empty() {
        f.para(&t.note, Font::Italic, 7.2, 0.0, MUT);
    }
    f.y += 6.0;
}

fn figure(f: &mut Flow, n: &str, fg: &Figure) {
    let full = W - ML - MR;
    let (ph, lm, bm) = (200.0, 44.0, 34.0);
    let legend_rows = fg.series.len().div_ceil(3) as f64;
    let cap = wrap(
        &ascii(&format!("Figure {n}. {}", fg.caption)),
        Font::Bold,
        8.5,
        full,
    );
    let total = ph + bm + legend_rows * 10.0 + cap.len() as f64 * 11.0 + 12.0;
    f.need(total);
    let (x0, x1, y0, y1) = bounds(fg);
    let top = f.y;
    let (pl, pr, pt, pb) = (ML + lm, ML + full - 6.0, top + 4.0, top + ph);
    let px = |x: f64| pl + (x - x0) / (x1 - x0) * (pr - pl);
    let py = |y: f64| pb - (y - y0) / (y1 - y0) * (pb - pt);
    let pg = f.page();
    pg.rect(
        pl,
        pt,
        pr - pl,
        pb - pt,
        Some(Rgb(0.975, 0.975, 0.975)),
        Some((Rgb(0.6, 0.6, 0.6), 0.5)),
    );
    let tx = ticks(x0, x1, 7);
    for t in tx {
        pg.line(px(t), pt, px(t), pb, Rgb(0.88, 0.88, 0.88), 0.3);
        pg.text_center(px(t), pb + 9.0, &tick_label(t), Font::Regular, 6.5, MUT);
    }
    for t in ticks(y0, y1, 5) {
        pg.line(pl, py(t), pr, py(t), Rgb(0.88, 0.88, 0.88), 0.3);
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
        pb + 19.0,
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
    pg.save();
    pg.clip_rect(pl, pt, pr - pl, pb - pt);
    for (i, s) in fg.series.iter().enumerate() {
        let c = PALETTE[i % 8];
        let col = Rgb::hex(c);
        if s.marker {
            for &(x, y) in &s.pts {
                pg.circle(px(x), py(y), 3.2, col, Some(Rgb(1.0, 1.0, 1.0)));
            }
        } else {
            let mut seg: Vec<(f64, f64)> = Vec::new();
            for &(x, y) in &s.pts {
                if x.is_finite() && y.is_finite() {
                    seg.push((px(x), py(y)));
                } else if !seg.is_empty() {
                    pg.polyline(&seg, col, 1.1);
                    seg.clear();
                }
            }
            if seg.len() > 1 {
                pg.polyline(&seg, col, 1.1);
            }
        }
    }
    pg.restore();
    for (i, s) in fg.series.iter().enumerate() {
        let col = Rgb::hex(PALETTE[i % 8]);
        let lx = ML + lm + (i % 3) as f64 * (full - lm) / 3.0;
        let ly = pb + 30.0 + (i / 3) as f64 * 10.0;
        pg.rect(lx, ly - 4.0, 8.0, 3.0, Some(col), None);
        pg.text(
            lx + 11.0,
            ly,
            &crate::pdfw::fit(
                &ascii(&s.name),
                Font::Regular,
                6.5,
                (full - lm) / 3.0 - 14.0,
            ),
            Font::Regular,
            6.5,
            INK,
        );
    }
    f.y = pb + 30.0 + legend_rows * 10.0 + 4.0;
    for l in cap {
        let y = f.y + 8.5;
        put(f.page(), ML, y, &l, Font::Bold, 8.5, INK);
        f.y += 11.0;
    }
    f.y += 8.0;
}

fn ticks(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    if !(hi > lo) {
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
    tp.rect(0.0, 0.0, W, 8.0, Some(Rgb::hex(0x0072B2)), None);
    tp.text(ML, 200.0, &ascii(&r.title), Font::Bold, 26.0, INK);
    for (i, l) in wrap(&ascii(&r.subtitle), Font::Regular, 13.0, W - ML - MR)
        .iter()
        .enumerate()
    {
        tp.text(ML, 228.0 + i as f64 * 17.0, l, Font::Regular, 13.0, MUT);
    }
    let mut y = 300.0;
    for (k, v) in &r.meta {
        tp.text(ML, y, &ascii(k), Font::Bold, 9.5, MUT);
        tp.text(
            ML + 150.0,
            y,
            &crate::pdfw::fit(&ascii(v), Font::Regular, 9.5, W - ML - MR - 150.0),
            Font::Regular,
            9.5,
            INK,
        );
        y += 15.0;
    }
    tp.text(
        ML,
        y + 20.0,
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
    doc.finish()
}
