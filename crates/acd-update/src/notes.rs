//! Turns a release's Markdown notes (the CHANGELOG section) into something an update dialog can
//! show: a plain-language headline, grouped change lists with one-line summaries, and helpers for
//! sizes and time estimates.

/// One change: `summary` is the first sentence (short, markup removed), `full` the whole entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub summary: String,
    pub full: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// "Added", "Changed", "Fixed", ...
    pub title: String,
    pub items: Vec<Change>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Notes {
    /// The user-facing opening paragraph (empty when the release has none).
    pub headline: String,
    pub sections: Vec<Section>,
}

impl Notes {
    pub fn total(&self) -> usize {
        self.sections.iter().map(|s| s.items.len()).sum()
    }
}

/// Remove inline Markdown (backticks, bold, links) so a summary reads as plain text.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '`' | '*' | '_' if chars[i] != '_' || i == 0 || !chars[i - 1].is_alphanumeric() => {}
            '[' => {
                // [text](url) -> text
                if let Some(close) = chars[i..].iter().position(|&c| c == ']') {
                    let j = i + close;
                    if chars.get(j + 1) == Some(&'(') {
                        if let Some(p) = chars[j..].iter().position(|&c| c == ')') {
                            out.extend(&chars[i + 1..j]);
                            i = j + p + 1;
                            continue;
                        }
                    }
                }
                out.push('[');
            }
            c => out.push(c),
        }
        i += 1;
    }
    out
}

/// First sentence of `s`, cut at a word boundary to at most `max` characters.
pub fn first_sentence(s: &str, max: usize) -> String {
    let s = plain(s);
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut end = s.len();
    let b = s.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'.' && (i + 1 == b.len() || b[i + 1] == b' ') {
            // not an abbreviation like "e.g." / "i.e." / a digit.digit
            let before = &s[..i];
            if before.ends_with("e.g") || before.ends_with("i.e") || before.ends_with("vs") {
                continue;
            }
            end = i + 1;
            break;
        }
    }
    let s = &s[..end];
    if s.chars().count() <= max {
        return s.trim_end_matches('.').to_string();
    }
    let cut: String = s.chars().take(max).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a);
    format!("{}…", cut.trim_end_matches([',', ';', ':', ' ']))
}

/// Parse a release body. The "Downloads attached" footer the release workflow appends is dropped.
pub fn parse(body: &str) -> Notes {
    let mut notes = Notes::default();
    let mut head: Vec<&str> = Vec::new();
    let mut cur: Option<Section> = None;
    let mut item: Option<String> = None;
    let flush = |cur: &mut Option<Section>, item: &mut Option<String>| {
        if let (Some(s), Some(t)) = (cur.as_mut(), item.take()) {
            let full = t.split_whitespace().collect::<Vec<_>>().join(" ");
            s.items.push(Change {
                summary: first_sentence(&full, 150),
                full: plain(&full),
            });
        }
    };
    for line in body.lines() {
        let t = line.trim_end();
        if t.starts_with("Downloads attached by the Release workflow") {
            break;
        }
        if let Some(h) = t.strip_prefix("### ") {
            flush(&mut cur, &mut item);
            if let Some(s) = cur.take() {
                notes.sections.push(s);
            }
            cur = Some(Section {
                title: h.trim().to_string(),
                items: vec![],
            });
        } else if t.starts_with("## ") || t.starts_with("# ") {
            continue;
        } else if cur.is_none() {
            head.push(t);
        } else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            flush(&mut cur, &mut item);
            item = Some(b.to_string());
        } else if t.trim().is_empty() {
            flush(&mut cur, &mut item);
        } else if let Some(i) = item.as_mut() {
            i.push(' ');
            i.push_str(t.trim());
        }
    }
    flush(&mut cur, &mut item);
    if let Some(s) = cur.take() {
        notes.sections.push(s);
    }
    notes.sections.retain(|s| !s.items.is_empty());
    notes.sections.sort_by_key(|s| match s.title.as_str() {
        "Added" => 0,
        "Changed" => 1,
        "Fixed" => 2,
        _ => 3,
    });
    notes.headline = plain(
        &head
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    );
    notes
}

/// Combine the notes of several releases (newest first): the newest headline, and every change
/// grouped by section. Used when the user is more than one version behind.
pub fn merge(all: &[Notes]) -> Notes {
    let mut out = Notes {
        headline: all.first().map(|n| n.headline.clone()).unwrap_or_default(),
        sections: vec![],
    };
    for n in all {
        for s in &n.sections {
            match out.sections.iter_mut().find(|o| o.title == s.title) {
                Some(o) => o.items.extend(s.items.iter().cloned()),
                None => out.sections.push(s.clone()),
            }
        }
    }
    out
}

/// Markdown that `parse` reads back to the same notes.
pub fn to_markdown(n: &Notes) -> String {
    let mut s = format!("{}\n", n.headline);
    for sec in &n.sections {
        s.push_str(&format!("\n### {}\n", sec.title));
        for i in &sec.items {
            s.push_str(&format!("- {}\n", i.full));
        }
    }
    s
}

/// "182 MB", "1.4 GB", "850 KB".
pub fn fmt_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.0} KB", b / 1e3)
    }
}

/// "about 40 seconds", "about 3 minutes", "1 hour 5 minutes".
pub fn fmt_duration(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s < 10 {
        "a few seconds".into()
    } else if s < 90 {
        format!("about {} seconds", (s + 2) / 5 * 5)
    } else if s < 3600 {
        format!("about {} minutes", (s + 30) / 60)
    } else {
        format!("{} h {} min", s / 3600, (s % 3600 + 30) / 60)
    }
}

/// Typical download rate assumed before the real one has been measured (about 25 Mbit/s).
pub const ASSUMED_BYTES_PER_SEC: f64 = 3.0e6;

/// Seconds the installer step takes after the download (MSI with UAC prompt, zip unpack, dmg copy).
pub fn install_secs(kind: crate::Kind) -> f64 {
    match kind {
        crate::Kind::Msi => 45.0,
        crate::Kind::Zip => 20.0,
        crate::Kind::Dmg => 25.0,
    }
}

/// Total time estimate: download at `rate` plus verify and install.
pub fn total_secs(size: u64, rate: f64, kind: crate::Kind) -> f64 {
    size as f64 / rate.max(1.0) + 3.0 + install_secs(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BODY: &str = "v0.7.0 makes saving faster and fixes a crash.\n\n### Fixed\n- Fixed the crash when opening a `.avides` file with no [mdo] table. More detail here.\n\n### Added\n- Added **dark mode** for the [report](https://x.y/z) tab,\n  continued on a second line.\n- Second item.\n\nDownloads attached by the Release workflow: foo\n";
    #[test]
    fn parses_sections_in_order() {
        let n = parse(BODY);
        assert_eq!(n.headline, "v0.7.0 makes saving faster and fixes a crash.");
        assert_eq!(n.sections[0].title, "Added");
        assert_eq!(n.sections[0].items.len(), 2);
        assert_eq!(
            n.sections[0].items[0].full,
            "Added dark mode for the report tab, continued on a second line."
        );
        assert_eq!(n.sections[1].title, "Fixed");
        assert_eq!(
            n.sections[1].items[0].summary,
            "Fixed the crash when opening a .avides file with no [mdo] table"
        );
        assert_eq!(n.total(), 3);
    }
    #[test]
    fn long_summary_is_cut_at_a_word() {
        let s = first_sentence(&"word ".repeat(100), 40);
        assert!(s.ends_with('…') && s.chars().count() <= 41, "{s}");
    }
    #[test]
    fn sizes_and_durations() {
        assert_eq!(fmt_size(182_400_000), "182 MB");
        assert_eq!(fmt_size(1_400_000_000), "1.4 GB");
        assert_eq!(fmt_duration(4.0), "a few seconds");
        assert_eq!(fmt_duration(41.0), "about 40 seconds");
        assert_eq!(fmt_duration(200.0), "about 3 minutes");
        assert_eq!(fmt_duration(3900.0), "1 h 5 min");
        assert!(total_secs(180_000_000, ASSUMED_BYTES_PER_SEC, crate::Kind::Msi) > 100.0);
    }
    #[test]
    fn merge_and_round_trip() {
        let a = parse(BODY);
        let b = parse("Older.\n\n### Added\n- Old thing.\n");
        let m = merge(&[a.clone(), b]);
        assert_eq!(m.headline, a.headline);
        assert_eq!(m.sections[0].items.len(), 3);
        assert_eq!(parse(&to_markdown(&m)).total(), 4);
    }
    #[test]
    fn empty_body() {
        assert_eq!(parse(""), Notes::default());
    }
}
