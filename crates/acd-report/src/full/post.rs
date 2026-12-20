//! Notation pass: maps the Symbol column to markup from the central symbol table and turns
//! unit exponents (m2, kg/m3) into superscripts, so every renderer shows proper notation.

use super::model::*;
use acd_core::symbols::{tex_of, GREEK};

/// `m2` to `m$^2$` and `m3` to `m$^3$` where they stand alone as a unit, outside `$...$`.
pub fn fix_units(s: &str) -> String {
    if !(s.contains("m2") || s.contains("m3")) {
        return s.to_string();
    }
    s.split('$')
        .enumerate()
        .map(|(i, seg)| {
            if i % 2 == 1 {
                return seg.to_string();
            }
            let c: Vec<char> = seg.chars().collect();
            let mut o = String::new();
            let mut k = 0;
            while k < c.len() {
                if c[k] == 'm' && k + 1 < c.len() && (c[k + 1] == '2' || c[k + 1] == '3') {
                    let prev_ok = k == 0 || !c[k - 1].is_alphanumeric();
                    let next_ok = k + 2 >= c.len() || !c[k + 2].is_alphanumeric();
                    if prev_ok && next_ok {
                        o.push_str(&format!("m$^{}$", c[k + 1]));
                        k += 2;
                        continue;
                    }
                }
                o.push(c[k]);
                k += 1;
            }
            o
        })
        .collect::<Vec<_>>()
        .join("$")
        .replace("$$", "")
}

/// Equation text to markup: Greek names and multi-letter symbols from the table become math.
fn eq_rich(t: &str) -> String {
    let mut out = String::new();
    let mut tok = String::new();
    let flush = |tok: &mut String, out: &mut String| {
        if tok.is_empty() {
            return;
        }
        if GREEK.iter().any(|g| g.0 == tok.as_str()) && tok.len() > 2 {
            out.push_str(&format!("${}{}$", "\\", tok));
        } else if tok.chars().count() > 1 {
            match tex_of(tok) {
                Some(x) => out.push_str(&format!("${x}$")),
                None => out.push_str(tok),
            }
        } else {
            out.push_str(tok);
        }
        tok.clear();
    };
    for ch in t.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            tok.push(ch);
        } else {
            flush(&mut tok, &mut out);
            out.push(ch);
        }
    }
    flush(&mut tok, &mut out);
    out
}

fn sym_cell(s: &str) -> String {
    match tex_of(s) {
        Some(t) => format!("${t}$"),
        None => s.to_string(),
    }
}

fn section(s: &mut Section) {
    for b in s.blocks.iter_mut() {
        match b {
            Block::Para(t) | Block::Hook(t) => *t = fix_units(t),
            Block::List(v) => v.iter_mut().for_each(|x| *x = fix_units(x)),
            Block::Table(t) => {
                let sym_col = t.header.get(1).map(|h| h == "Symbol").unwrap_or(false);
                t.caption = fix_units(&t.caption);
                t.note = fix_units(&t.note);
                t.header.iter_mut().for_each(|h| *h = fix_units(h));
                for r in t.rows.iter_mut() {
                    if sym_col && r.len() > 1 {
                        r[1] = sym_cell(&r[1]);
                    }
                    r.iter_mut().for_each(|c| *c = fix_units(c));
                }
            }
            Block::Fig(f) => {
                f.caption = fix_units(&f.caption);
                f.x_label = fix_units(&f.x_label);
                f.y_label = fix_units(&f.y_label);
            }
            Block::Eq { text, .. } => *text = eq_rich(text),
        }
    }
    for t in s.subs.iter_mut() {
        section(t);
    }
}

/// Take the placeholder blocks out of the body, so the text reads as finished, and return them
/// as (section title, note) pairs for the closing appendix.
fn take_hooks(s: &mut Section, out: &mut Vec<(String, String)>) {
    let title = s.title.clone();
    s.blocks.retain(|b| match b {
        Block::Hook(t) => {
            out.push((title.clone(), t.clone()));
            false
        }
        _ => true,
    });
    for t in s.subs.iter_mut() {
        take_hooks(t, out);
    }
}

pub fn apply(r: &mut Report) {
    let mut hooks = Vec::new();
    for s in r.sections.iter_mut() {
        take_hooks(s, &mut hooks);
    }
    if !hooks.is_empty() {
        let mut a = Section::new("Analyses not included in this report");
        a.p("These analyses are not part of this report because the project does not yet provide the data they need. Each entry says what to add to the project file to include it.");
        a.table(
            "Analyses left out and how to include them",
            &["Section", "What is not included, and how to include it"],
            hooks.into_iter().map(|(t, n)| vec![t, n]).collect(),
            "",
        );
        r.appendices.push(a);
    }
    for s in r.sections.iter_mut().chain(r.appendices.iter_mut()) {
        section(s);
    }
}
