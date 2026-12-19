//! Small in-memory retrieval over help topics, symbols and the user guide. TF-IDF style scoring
//! with a title boost; no network and no embeddings, so it works offline and in the browser.

use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Doc {
    /// Stable key the model can pass to `read_doc`.
    pub key: String,
    pub title: String,
    pub text: String,
    /// Where the content came from: `help`, `symbol`, `guide`, `book`.
    pub kind: &'static str,
}

pub struct Index {
    docs: Vec<Doc>,
    /// Token -> number of documents containing it.
    df: HashMap<String, u32>,
}

fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.len() > 1)
        .map(|w| w.to_lowercase())
        .collect()
}

impl Index {
    pub fn new(docs: Vec<Doc>) -> Index {
        let mut df: HashMap<String, u32> = HashMap::new();
        for d in &docs {
            let mut seen: Vec<String> = tokens(&format!("{} {}", d.title, d.text));
            seen.sort();
            seen.dedup();
            for t in seen {
                *df.entry(t).or_default() += 1;
            }
        }
        Index { docs, df }
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn get(&self, key: &str) -> Option<&Doc> {
        self.docs.iter().find(|d| d.key == key)
    }

    /// Best matches for `query`, highest score first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<(&Doc, f64)> {
        let q = tokens(query);
        if q.is_empty() {
            return Vec::new();
        }
        let n = self.docs.len().max(1) as f64;
        let mut out: Vec<(&Doc, f64)> = self
            .docs
            .iter()
            .filter_map(|d| {
                let title = tokens(&d.title);
                let key = d.key.to_lowercase();
                let body = tokens(&d.text);
                let mut score = 0.0;
                for w in &q {
                    let df = *self.df.get(w).unwrap_or(&0) as f64;
                    let idf = ((n + 1.0) / (df + 1.0)).ln() + 1.0;
                    let tf = body.iter().filter(|t| *t == w).count() as f64;
                    let mut s = (1.0 + tf).ln() * idf;
                    if title.contains(w) {
                        s += 3.0 * idf;
                    }
                    if key == *w {
                        s += 6.0 * idf;
                    }
                    score += s;
                }
                (score > 0.0).then_some((d, score))
            })
            .collect();
        out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        out.truncate(limit);
        out
    }
}

/// The part of `text` around the best-matching line, at most `max` characters.
pub fn excerpt(text: &str, query: &str, max: usize) -> String {
    let q = tokens(query);
    let lines: Vec<&str> = text.lines().collect();
    let best = lines
        .iter()
        .enumerate()
        .max_by_key(|(_, l)| {
            let t = tokens(l);
            q.iter().filter(|w| t.contains(w)).count()
        })
        .map(|(i, _)| i)
        .unwrap_or(0);
    let mut out = String::new();
    for l in &lines[best.saturating_sub(1)..] {
        if out.len() + l.len() > max {
            break;
        }
        out.push_str(l);
        out.push('\n');
    }
    if out.is_empty() {
        out = text.chars().take(max).collect();
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_topic_words() {
        let idx = Index::new(vec![
            Doc {
                key: "wing_loading".into(),
                title: "Wing loading".into(),
                text: "W/S in N/m2 sets stall speed".into(),
                kind: "help",
            },
            Doc {
                key: "tw".into(),
                title: "Thrust to weight".into(),
                text: "T/W sizes the engine; takeoff and climb drive it".into(),
                kind: "help",
            },
        ]);
        let r = idx.search("what sets the stall speed", 3);
        assert_eq!(r[0].0.key, "wing_loading");
        assert!(idx.search("zzz", 3).is_empty());
        assert!(excerpt("a\nb stall\nc", "stall", 100).contains("stall"));
    }
}
