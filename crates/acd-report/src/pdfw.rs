//! Minimal deterministic PDF 1.4 writer: pages of vector graphics and text using the
//! standard Helvetica fonts (no embedding, no compression, no timestamps or random ids,
//! so identical input gives byte-identical output).
//!
//! Coordinates are in points with the origin at the **top-left** of the page.

use std::fmt::Write;

pub const A4: (f64, f64) = (595.0, 842.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub f64, pub f64, pub f64);

impl Rgb {
    pub fn hex(h: u32) -> Rgb {
        Rgb(
            ((h >> 16) & 255) as f64 / 255.0,
            ((h >> 8) & 255) as f64 / 255.0,
            (h & 255) as f64 / 255.0,
        )
    }
    pub fn mix(self, o: Rgb, t: f64) -> Rgb {
        Rgb(
            self.0 + (o.0 - self.0) * t,
            self.1 + (o.1 - self.1) * t,
            self.2 + (o.2 - self.2) * t,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Font {
    Regular,
    Bold,
    Italic,
    /// Standard Symbol font (Greek letters); text must use the Symbol-font letters.
    Symbol,
}

impl Font {
    fn res(self) -> &'static str {
        match self {
            Font::Regular => "F1",
            Font::Bold => "F2",
            Font::Italic => "F3",
            Font::Symbol => "F4",
        }
    }
}

// Helvetica advance widths (1/1000 em) for ASCII 32..=126.
const W_REG: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const W_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// Map a Unicode char to a WinAnsi byte (`None` = unsupported).
fn win_ansi(c: char) -> Option<u8> {
    match c {
        ' '..='~' => Some(c as u8),
        '\u{A0}'..='\u{FF}' => Some(c as u32 as u8),
        '–' => Some(0x96),
        '—' => Some(0x97),
        '•' => Some(0x95),
        '≈' => Some(b'~'),
        '≤' => Some(b'<'),
        '≥' => Some(b'>'),
        'Δ' => Some(b'D'),
        '→' => Some(b'>'),
        _ => None,
    }
}

/// Text width in points.
pub fn text_width(s: &str, font: Font, size: f64) -> f64 {
    let t = if font == Font::Bold { &W_BOLD } else { &W_REG };
    s.chars()
        .map(|c| match win_ansi(c) {
            Some(b @ 32..=126) => t[(b - 32) as usize] as f64,
            Some(0xB7) | Some(0x95) => 350.0,
            Some(_) => 500.0,
            None => 556.0,
        })
        .sum::<f64>()
        * size
        / 1000.0
}

/// Truncate with an ellipsis so that the text fits in `max` points.
pub fn fit(s: &str, font: Font, size: f64, max: f64) -> String {
    if text_width(s, font, size) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        let cand = format!("{out}{c}...");
        if text_width(&cand, font, size) > max {
            break;
        }
        out.push(c);
    }
    format!("{out}...")
}

fn pdf_string(s: &str) -> String {
    let mut o = String::from("(");
    for c in s.chars() {
        let b = win_ansi(c).unwrap_or(b'?');
        match b {
            b'(' | b')' | b'\\' => {
                o.push('\\');
                o.push(b as char);
            }
            32..=126 => o.push(b as char),
            _ => {
                let _ = write!(o, "\\{b:03o}");
            }
        }
    }
    o.push(')');
    o
}

pub struct Page {
    pub w: f64,
    pub h: f64,
    ops: String,
}

fn n(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

impl Page {
    pub fn new(w: f64, h: f64) -> Page {
        Page {
            w,
            h,
            ops: String::new(),
        }
    }
    fn y(&self, y: f64) -> f64 {
        self.h - y
    }
    pub fn fill(&mut self, c: Rgb) {
        let _ = writeln!(self.ops, "{} {} {} rg", n(c.0), n(c.1), n(c.2));
    }
    pub fn stroke(&mut self, c: Rgb) {
        let _ = writeln!(self.ops, "{} {} {} RG", n(c.0), n(c.1), n(c.2));
    }
    pub fn width(&mut self, w: f64) {
        let _ = writeln!(self.ops, "{} w", n(w));
    }
    pub fn dash(&mut self, on: f64, off: f64) {
        if on <= 0.0 {
            self.ops.push_str("[] 0 d\n");
        } else {
            let _ = writeln!(self.ops, "[{} {}] 0 d", n(on), n(off));
        }
    }
    /// Fill opacity (0..1), quantised to the resources predefined in the document.
    pub fn alpha(&mut self, a: f64) {
        let k = if a >= 0.99 {
            0
        } else if a >= 0.4 {
            1
        } else if a >= 0.2 {
            2
        } else {
            3
        };
        let _ = writeln!(self.ops, "/GS{k} gs");
    }
    pub fn save(&mut self) {
        self.ops.push_str("q\n");
    }
    pub fn restore(&mut self) {
        self.ops.push_str("Q\n");
    }
    pub fn clip_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let _ = writeln!(
            self.ops,
            "{} {} {} {} re W n",
            n(x),
            n(self.y(y + h)),
            n(w),
            n(h)
        );
    }
    pub fn rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f64)>,
    ) {
        self.save();
        if let Some(c) = fill {
            self.fill(c);
        }
        if let Some((c, lw)) = stroke {
            self.stroke(c);
            self.width(lw);
        }
        let op = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            _ => "n",
        };
        let _ = writeln!(
            self.ops,
            "{} {} {} {} re {op}",
            n(x),
            n(self.y(y + h)),
            n(w),
            n(h)
        );
        self.restore();
    }
    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, c: Rgb, lw: f64) {
        self.polyline(&[(x1, y1), (x2, y2)], c, lw);
    }
    pub fn polyline(&mut self, pts: &[(f64, f64)], c: Rgb, lw: f64) {
        if pts.len() < 2 {
            return;
        }
        self.stroke(c);
        self.width(lw);
        self.ops.push_str("1 J 1 j\n"); // round caps and joins
        for (i, (x, y)) in pts.iter().enumerate() {
            let _ = writeln!(
                self.ops,
                "{} {} {}",
                n(*x),
                n(self.y(*y)),
                if i == 0 { "m" } else { "l" }
            );
        }
        self.ops.push_str("S\n");
    }
    pub fn polygon(&mut self, pts: &[(f64, f64)], c: Rgb) {
        if pts.len() < 3 {
            return;
        }
        self.fill(c);
        for (i, (x, y)) in pts.iter().enumerate() {
            let _ = writeln!(
                self.ops,
                "{} {} {}",
                n(*x),
                n(self.y(*y)),
                if i == 0 { "m" } else { "l" }
            );
        }
        self.ops.push_str("f\n");
    }
    pub fn circle(&mut self, cx: f64, cy: f64, r: f64, fill: Rgb, stroke: Option<Rgb>) {
        let k = 0.552_284_75 * r;
        let (x, y) = (cx, self.y(cy));
        self.fill(fill);
        if let Some(s) = stroke {
            self.stroke(s);
            self.width(1.0);
        }
        let _ = writeln!(
            self.ops,
            "{} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {}",
            n(x + r), n(y),
            n(x + r), n(y + k), n(x + k), n(y + r), n(x), n(y + r),
            n(x - k), n(y + r), n(x - r), n(y + k), n(x - r), n(y),
            n(x - r), n(y - k), n(x - k), n(y - r), n(x), n(y - r),
            n(x + k), n(y - r), n(x + r), n(y - k), n(x + r), n(y),
            if stroke.is_some() { "B" } else { "f" }
        );
    }
    /// Left-aligned text; `y` is the baseline.
    pub fn text(&mut self, x: f64, y: f64, s: &str, font: Font, size: f64, c: Rgb) {
        if s.is_empty() {
            return;
        }
        self.fill(c);
        let _ = writeln!(
            self.ops,
            "BT /{} {} Tf {} {} Td {} Tj ET",
            font.res(),
            n(size),
            n(x),
            n(self.y(y)),
            pdf_string(s)
        );
    }
    pub fn text_right(&mut self, x: f64, y: f64, s: &str, font: Font, size: f64, c: Rgb) {
        self.text(x - text_width(s, font, size), y, s, font, size, c);
    }
    pub fn text_center(&mut self, x: f64, y: f64, s: &str, font: Font, size: f64, c: Rgb) {
        self.text(x - text_width(s, font, size) / 2.0, y, s, font, size, c);
    }
    /// Text rotated 90 degrees counter-clockwise, centred on (x, y).
    pub fn text_vertical(&mut self, x: f64, y: f64, s: &str, font: Font, size: f64, c: Rgb) {
        self.fill(c);
        let w = text_width(s, font, size);
        let _ = writeln!(
            self.ops,
            "BT /{} {} Tf 0 1 -1 0 {} {} Tm {} Tj ET",
            font.res(),
            n(size),
            n(x),
            n(self.y(y) - w / 2.0),
            pdf_string(s)
        );
    }
}

pub struct Doc {
    pub title: String,
    pub pages: Vec<Page>,
}

impl Doc {
    pub fn new(title: &str) -> Doc {
        Doc {
            title: title.into(),
            pages: Vec::new(),
        }
    }

    pub fn finish(&self) -> Vec<u8> {
        let mut objs: Vec<String> = Vec::new(); // object bodies, index i => object i+1
        let np = self.pages.len();
        // 1 catalog, 2 pages, 3..5 fonts, 6 ExtGState dict, 7 info; then page/content pairs.
        objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
        let kids: Vec<String> = (0..np).map(|i| format!("{} 0 R", 9 + 2 * i)).collect();
        objs.push(format!(
            "<< /Type /Pages /Count {np} /Kids [{}] >>",
            kids.join(" ")
        ));
        for f in ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique"] {
            objs.push(format!(
                "<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>"
            ));
        }
        objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Symbol >>".into());
        objs.push("<< /GS0 << /ca 1 /CA 1 >> /GS1 << /ca 0.5 >> /GS2 << /ca 0.25 >> /GS3 << /ca 0.12 >> >>".into());
        objs.push(format!(
            "<< /Title {} /Producer (acd-report) /Creator (acd-report) >>",
            pdf_string(&self.title)
        ));
        for (i, p) in self.pages.iter().enumerate() {
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >> /ExtGState 7 0 R >> >>",
                n(p.w),
                n(p.h),
                10 + 2 * i
            ));
            objs.push(format!(
                "<< /Length {} >>\nstream\n{}endstream",
                p.ops.len(),
                p.ops
            ));
        }
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offs = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes(),
        );
        for o in offs {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}
