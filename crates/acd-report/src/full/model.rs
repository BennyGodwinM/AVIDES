//! Format-independent document model for the full engineering design report.

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub caption: String,
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Source / method note printed under the table.
    pub note: String,
}

#[derive(Clone, Debug, Default)]
pub struct Series {
    pub name: String,
    pub pts: Vec<(f64, f64)>,
    /// Draw markers only (a point such as the design point).
    pub marker: bool,
    /// Dashed line.
    pub dashed: bool,
    /// Closed outline filled with a light tint (airfoil, planform, body section).
    pub fill: bool,
    /// Keep out of the legend (outline pieces of a drawing).
    pub no_legend: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Figure {
    pub caption: String,
    pub x_label: String,
    pub y_label: String,
    pub series: Vec<Series>,
    pub note: String,
    /// Equal scale on both axes (drawings: airfoils, planform, 3-view).
    pub equal: bool,
    /// Category names: when set, each series is a set of bars (x = category index, y = value).
    pub categories: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum Block {
    Para(String),
    /// `tex` is LaTeX math, `text` is the plain ASCII rendering.
    Eq {
        tex: String,
        text: String,
    },
    Table(Table),
    Fig(Figure),
    List(Vec<String>),
    /// A placeholder where a module that is still being built fills in.
    Hook(String),
}

#[derive(Clone, Debug, Default)]
pub struct Section {
    pub title: String,
    pub blocks: Vec<Block>,
    pub subs: Vec<Section>,
}

impl Section {
    pub fn new(title: &str) -> Section {
        Section {
            title: title.into(),
            ..Default::default()
        }
    }
    pub fn p(&mut self, t: impl Into<String>) -> &mut Self {
        self.blocks.push(Block::Para(t.into()));
        self
    }
    pub fn eq(&mut self, tex: &str, text: &str) -> &mut Self {
        self.blocks.push(Block::Eq {
            tex: tex.into(),
            text: text.into(),
        });
        self
    }
    pub fn table<S: AsRef<str>>(
        &mut self,
        caption: &str,
        header: &[S],
        rows: Vec<Vec<String>>,
        note: &str,
    ) -> &mut Self {
        self.blocks.push(Block::Table(Table {
            caption: caption.into(),
            header: header.iter().map(|s| s.as_ref().to_string()).collect(),
            rows,
            note: note.into(),
        }));
        self
    }
    pub fn fig(&mut self, f: Figure) -> &mut Self {
        self.blocks.push(Block::Fig(f));
        self
    }
    pub fn list(&mut self, items: Vec<String>) -> &mut Self {
        self.blocks.push(Block::List(items));
        self
    }
    pub fn hook(&mut self, t: &str) -> &mut Self {
        self.blocks.push(Block::Hook(t.into()));
        self
    }
    pub fn sub(&mut self, s: Section) -> &mut Self {
        self.subs.push(s);
        self
    }
}

#[derive(Clone, Debug)]
pub struct Reference {
    pub key: String,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Run ID and marking applied to every rendered format.
    pub stamp: crate::stamp::Stamp,
    pub title: String,
    pub subtitle: String,
    pub meta: Vec<(String, String)>,
    pub sections: Vec<Section>,
    pub appendices: Vec<Section>,
    pub refs: Vec<Reference>,
}

/// One numbered item, in document order, for the renderers.
pub struct Numbered<'a> {
    pub number: String,
    pub section: &'a Section,
    pub depth: usize,
    pub appendix: bool,
}

impl Report {
    /// Flatten to (number, section) pairs: 1, 1.1, 1.1.1, ..., A, A.1.
    pub fn flat(&self) -> Vec<Numbered<'_>> {
        fn walk<'a>(
            s: &'a Section,
            num: String,
            depth: usize,
            app: bool,
            out: &mut Vec<Numbered<'a>>,
        ) {
            out.push(Numbered {
                number: num.clone(),
                section: s,
                depth,
                appendix: app,
            });
            for (j, t) in s.subs.iter().enumerate() {
                walk(t, format!("{num}.{}", j + 1), depth + 1, app, out);
            }
        }
        let mut v = Vec::new();
        for (i, s) in self.sections.iter().enumerate() {
            walk(s, format!("{}", i + 1), 0, false, &mut v);
        }
        for (i, s) in self.appendices.iter().enumerate() {
            let l = (b'A' + i as u8) as char;
            walk(s, format!("{l}"), 0, true, &mut v);
        }
        v
    }

    pub fn tables(&self) -> Vec<(String, &Table)> {
        let mut out = Vec::new();
        let mut n = 0;
        for it in self.flat() {
            for b in &it.section.blocks {
                if let Block::Table(t) = b {
                    n += 1;
                    out.push((format!("{n}"), t));
                }
            }
        }
        out
    }

    pub fn figures(&self) -> Vec<(String, &Figure)> {
        let mut out = Vec::new();
        let mut n = 0;
        for it in self.flat() {
            for b in &it.section.blocks {
                if let Block::Fig(f) = b {
                    n += 1;
                    out.push((format!("{n}"), f));
                }
            }
        }
        out
    }

    /// Number of individual tabulated values (table cells below the header, excluding the
    /// first column which holds labels).
    pub fn data_items(&self) -> usize {
        self.tables()
            .iter()
            .map(|(_, t)| {
                t.rows
                    .iter()
                    .map(|r| r.len().saturating_sub(1))
                    .sum::<usize>()
            })
            .sum()
    }
}

/// Okabe-Ito colour-blind-safe palette.
pub const PALETTE: [u32; 8] = [
    0x0072B2, 0xD55E00, 0x009E73, 0xCC79A7, 0xE69F00, 0x56B4E9, 0xF0E442, 0x000000,
];
