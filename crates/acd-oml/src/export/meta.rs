//! What every exported model file says about itself (P-LAY-01): units, axes, origin, project,
//! run ID and AVIDES version. It goes into the STEP header, the STL header, the drawing and a JSON
//! companion next to the files.

use crate::validity::MeshIssue;
use acd_core::run_info::RunInfo;
use acd_core::Project;

pub const AXES: &str = "x aft, y to starboard, z up";
pub const ORIGIN: &str = "model datum: x = 0 at the nose, y = 0 on the centre line";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportMeta {
    pub project: String,
    pub run_id: String,
    pub version: String,
    /// The project's marking banner, when it has one.
    pub marking: Option<String>,
}

impl ExportMeta {
    pub fn of(p: &Project) -> ExportMeta {
        let run = RunInfo::for_project(p, p.method);
        ExportMeta {
            project: p.name.clone(),
            run_id: run.run_id(),
            version: run.version.to_string(),
            marking: p.marking.as_ref().and_then(|m| m.line()),
        }
    }

    fn stamp(&self) -> String {
        format!("AVIDES {} run {}", self.version, self.run_id)
    }

    /// Put the metadata into a finished export, by file extension. Formats without a place for it
    /// are returned unchanged and rely on the JSON companion.
    pub fn apply(&self, ext: &str, mut bytes: Vec<u8>) -> Vec<u8> {
        match ext {
            "step" => self.step(bytes),
            // Binary STL: an 80-byte free-text header.
            "stl" if bytes.len() >= 84 => {
                let mut head = [0u8; 80];
                let text = ascii(&format!("{} units mm, x aft y right z up", self.stamp()));
                let n = text.len().min(80);
                head[..n].copy_from_slice(&text.as_bytes()[..n]);
                bytes[..80].copy_from_slice(&head);
                bytes
            }
            "svg" => self.svg(bytes),
            _ => bytes,
        }
    }

    fn step(&self, bytes: Vec<u8>) -> Vec<u8> {
        let text = String::from_utf8_lossy(&bytes);
        // STEP strings: ASCII, quotes doubled, at most 256 characters.
        let s = |v: String| {
            let v: String = ascii(&v).chars().take(200).collect();
            format!("'{}'", v.replace('\\', "/").replace('\'', "''"))
        };
        let mut notes = vec![
            s(format!("project: {}", self.project)),
            s(format!("run: {}", self.run_id)),
            s("units: millimetres".into()),
            s(format!("axes: {AXES}")),
            s(format!("origin: {ORIGIN}")),
        ];
        if let Some(m) = &self.marking {
            notes.push(s(format!("marking: {m}")));
        }
        let tool = s(format!("AVIDES {}", self.version));
        let mut out = String::with_capacity(text.len() + 600);
        let mut in_header = true;
        for line in text.split_inclusive('\n') {
            if in_header && line.starts_with("FILE_DESCRIPTION((") {
                out += &format!("FILE_DESCRIPTION(({}),'2;1');\n", notes.join(","));
            } else if in_header && line.starts_with("FILE_NAME(") {
                out += &format!(
                    "FILE_NAME({},'',(''),(''),{tool},{tool},'');\n",
                    s(self.project.clone())
                );
            } else {
                in_header = in_header && !line.starts_with("DATA;");
                out += line;
            }
        }
        out.into_bytes()
    }

    /// Small print along the bottom of the drawing sheet, and the marking top and bottom.
    fn svg(&self, bytes: Vec<u8>) -> Vec<u8> {
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        let Some(end) = text.rfind("</svg>") else {
            return bytes;
        };
        let esc = |v: &str| {
            v.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        // The sheet is 420 x 297 units. Mid grey reads on both the light and the dark sheet.
        let line = |x: f64, y: f64, anchor: &str, size: f64, v: &str| {
            format!(
                "<text x=\"{x}\" y=\"{y}\" font-family=\"sans-serif\" font-size=\"{size}\" text-anchor=\"{anchor}\" fill=\"#808691\">{}</text>\n",
                esc(v)
            )
        };
        let mut add = line(
            405.0,
            293.5,
            "end",
            2.2,
            &format!("{} | {} | {AXES} | {ORIGIN}", self.stamp(), self.project),
        );
        if let Some(m) = &self.marking {
            add += &line(210.0, 6.0, "middle", 3.2, m);
            add += &line(210.0, 290.0, "middle", 3.2, m);
        }
        text.insert_str(end, &add);
        text.into_bytes()
    }

    /// The JSON companion written next to the exported files.
    pub fn companion(&self, files: &[String], issues: &[MeshIssue]) -> String {
        let v = serde_json::json!({
            "tool": "AVIDES",
            "version": self.version,
            "project": self.project,
            "run_id": self.run_id,
            "marking": self.marking,
            "length_units": { "stl": "mm", "step": "mm", "iges": "mm" },
            "axes": AXES,
            "origin": ORIGIN,
            "geometry_issues": issues,
            "files": files,
        });
        serde_json::to_string_pretty(&v).unwrap_or_default()
    }
}

/// Printable ASCII; anything else becomes `?`.
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                c
            } else {
                '?'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{design, OmlInputs, Overrides};

    #[test]
    fn step_stl_and_drawing_carry_the_metadata() {
        let p = Project::from_toml(include_str!("../../../../examples/fighter.toml")).unwrap();
        let sol = acd_core::solve(&p);
        let d = design(&OmlInputs::from_solution(&p, &sol, Overrides::default()).unwrap());
        let m = ExportMeta::of(&p);
        assert_eq!(m.run_id.len(), 12);

        let raw = crate::export::step::step(&d.airframe, true, true);
        let step = String::from_utf8(m.apply("step", raw.clone().into_bytes())).unwrap();
        for want in [
            m.run_id.as_str(),
            "millimetres",
            AXES,
            ORIGIN,
            m.version.as_str(),
        ] {
            assert!(step.contains(want), "{want}");
        }
        // Only the two header lines change.
        assert_eq!(
            step.split("DATA;").nth(1).unwrap(),
            raw.split("DATA;").nth(1).unwrap()
        );

        let stl = crate::export::stl::binary(&d.airframe, true, true);
        let out = m.apply("stl", stl.clone());
        assert!(String::from_utf8_lossy(&out[..80]).contains(&m.run_id));
        assert_eq!(out[80..], stl[80..]);

        let svg = crate::export::svg::drawing(&d, &Default::default());
        let out = String::from_utf8(m.apply("svg", svg.into_bytes())).unwrap();
        assert!(out.contains(&m.run_id) && out.trim_end().ends_with("</svg>"));

        let j: serde_json::Value = serde_json::from_str(&m.companion(&[], &[])).unwrap();
        assert_eq!(j["run_id"], m.run_id.as_str());
    }
}
