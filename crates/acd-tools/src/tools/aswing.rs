//! ASWING (Mark Drela, MIT): aeroelastic beam model with extended lifting-line aerodynamics.
//!
//! Source for everything marked "documented" below: the ASWING Extended User Manual,
//! <https://web.mit.edu/drela/Public/web/aswing/ASWING_Extended_User_Manual.pdf> (the overview
//! page's `asw_doc.txt` is blocked to automated readers by robots.txt and was not used).
//! Only the first ~100 000 characters of the manual could be read in this build.
//!
//! **Verification level: Partial.** What the manual documents and this hook relies on:
//!
//! * the file is a series of blocks, each closed by `End`; `!` starts a comment, and lines
//!   starting with `#`, `%` or `!` are comment lines;
//! * global blocks `Name` (one line), `Unit` (lines `L`, `T`, `F`, optionally `M`, each
//!   `<letter> <magnitude> <unit name>`), `Constant` (one line: `g rhoSL VsoSL`), `Reference`
//!   (first line `Sref Cref Bref`, required) and `Ground` (lines `Nbeam t [KGtype]`, 0 = rigid);
//! * a beam block `Beam <logical> [physical]`, a name line, then distribution sub-blocks, each
//!   opened by a specifier line starting with the parameter `t` followed by the variables it
//!   defines (e.g. `t chord alpha`, `t x y z`), then data rows starting with `t`; the block
//!   ends with `End`; a beam with a `chord` distribution is a surface;
//! * `t` is an arbitrary increasing parameter; when a variable's first `t` is zero the
//!   negative-`t` side is mirrored automatically (for `y`: `y(-t) = 2 y(0) - y(t)`), so a half
//!   wing from `t = 0` defines the whole wing;
//! * variable names and units (`F` force, `L` length): `x y z` (L), `chord` (L), `alpha` (deg),
//!   `Xax`, `EIcc EInn` (F L^2), `GJ` (F L^2), `EA` (F), `mg` (F/L, a *weight* per length),
//!   `mgcc mgnn` (F L);
//! * `aswing xxx` starts the program and reads `xxx.asw`; the OPER and MODE menus exist, `!V 50`
//!   changes a constraint in OPER, `X` runs a point, MODE `N` computes eigenvalues, `-` lists
//!   them and `W` writes them to a text file.
//!
//! **Not verified (so not shipped as verified):**
//!
//! * whether distribution sub-blocks need their own terminator (blank lines are used here);
//! * the axis convention (here `y` spanwise, `x` aft, `z` up) and which of `EIcc`/`EInn` is
//!   vertical bending (here `EIcc` = vertical, `Xax` = elastic-axis fraction of chord);
//! * the meaning of `mgcc`/`mgnn` (here: weight per length times `h^2/12` and `w^2/12` of the
//!   rectangular box section);
//! * the complete interactive command sequence for a flutter or divergence sweep, the
//!   operating-point set-up (`.set`, `.pnt` files) and the layout of the eigenvalue file
//!   written by MODE `W`, so there is **no built-in eigenvalue parser**.
//!
//! Consequently the run is still refused until the user supplies the interactive command lines
//! (`[tools.aswing] commands = [...]`, `{{placeholders}}` allowed, including `{{vd_eas}}` when set; see `commands_text`) and
//! scan rules naming `flutter_speed_ms` / `divergence_speed_ms` for the number they read from
//! the program output (read as m/s equivalent airspeed at the `Constant` sea-level density).
//! A user template (`template = "file.asw"`) replaces the generated deck.
//! The generated deck covers only the wing structure (no point masses, engines, fuselage).

use crate::error::ToolError;
use crate::result::ToolResult;
use crate::tool::{Deck, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolConfig, ToolId};
use acd_core::atmosphere::G0;
use std::fmt::Write;
use std::path::Path;

pub struct Aswing;
pub const DECK: &str = "wing.asw";
/// Suggested (unverified) command lines, written next to the deck for the user to adapt.
pub const COMMANDS_FILE: &str = "wing.commands.txt";

impl Tool for Aswing {
    fn id(&self) -> ToolId {
        ToolId::Aswing
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["aswing", "ASWING"]
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let deck = match &cfg.template {
            Some(_) => super::primary_input(m, cfg, String::new)?,
            None => deck_text(m)?,
        };
        let stdin = if cfg.commands.is_empty() {
            format!(
                "# {} interactive ASWING commands go here, one per line (see {COMMANDS_FILE})\n",
                super::fill()
            )
        } else {
            let mut s = cfg
                .commands
                .iter()
                .map(|c| m.render_template(c))
                .collect::<Vec<_>>()
                .join("\n");
            s.push('\n');
            s
        };
        Ok(Deck {
            files: vec![
                (DECK.into(), deck),
                (COMMANDS_FILE.into(), commands_text(m)),
            ],
            steps: vec![Step {
                label: "aswing".into(),
                program: Program::Main,
                args: vec![DECK.into()],
                stdin: Some(stdin),
            }],
        })
    }

    fn parse_results(
        &self,
        dir: &Path,
        _log: &[String],
        _m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        let mut r = ToolResult::new(ToolId::Aswing);
        r.notes.push(
            "ASWING results are read only through [[tools.aswing.scan]] rules (name them \
             flutter_speed_ms / divergence_speed_ms, m/s EAS); the eigenvalue file format is not \
             documented in the sources available here, so there is no built-in parser"
                .into(),
        );
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_file()
                && p.file_name()
                    .is_some_and(|n| n != DECK && n != COMMANDS_FILE && n != "acd-run.log")
            {
                r.artifacts.push(p);
            }
        }
        r.artifacts.sort();
        Ok(r)
    }
}

/// Rectangular box section at a chord: (height, width), as the other beam hooks use.
fn section_at(m: &AircraftModel, chord: f64) -> (f64, f64) {
    (m.thickness_ratio * chord, m.box_width_frac * chord)
}

/// The `.asw` text: global blocks plus one half-wing beam (mirrored by ASWING about `t = 0`).
pub fn deck_text(m: &AircraftModel) -> Result<String, ToolError> {
    if m.mass_wing <= 0.0 {
        return Err(ToolError::Model(
            "the ASWING deck needs a wing mass (mass_wing > 0) for the mass distribution".into(),
        ));
    }
    let st = m.stations();
    let e = m.youngs_modulus_pa * m.stiffness_factor;
    let g_mod = e / (2.0 * (1.0 + m.poisson));
    let tan_dih = m.dihedral_deg.to_radians().tan();
    // wing weight per span proportional to chord, integrating to half the wing weight
    let half_weight = 0.5 * m.mass_wing * G0;
    let int_chord: f64 = st
        .windows(2)
        .map(|w| 0.5 * (w[0].chord + w[1].chord) * (w[1].y - w[0].y))
        .sum();
    let k_mg = half_weight / int_chord;

    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(w, "# {} - ASWING deck generated by acd-tools", m.name);
    let _ = writeln!(
        w,
        "# PARTLY VERIFIED: block layout and variable names follow the ASWING Extended User Manual;"
    );
    let _ = writeln!(
        w,
        "# unverified: sub-block terminator (blank line used), axis convention, EIcc/EInn and"
    );
    let _ = writeln!(
        w,
        "# mgcc/mgnn assignment, Xax meaning. Check against the manual before trusting results."
    );
    let _ = writeln!(
        w,
        "# Wing structure only: no point masses, engines or fuselage."
    );
    let _ = writeln!(
        w,
        "# SI units: L m, T s, F N (mg is weight per length, N/m)."
    );
    let _ = writeln!(w, "Name\n{}\nEnd\n", m.name);
    let _ = writeln!(w, "Unit\nL 1.0 m\nT 1.0 s\nF 1.0 N\nEnd\n");
    let _ = writeln!(
        w,
        "Constant\n# g  rhoSL  VsoSL\n{G0:.5} {:.5} 340.294\nEnd\n",
        1.225
    );
    let _ = writeln!(
        w,
        "Reference\n# Sref  Cref  Bref\n{:.6} {:.6} {:.6}\nEnd\n",
        m.area, m.mac, m.span
    );
    let _ = writeln!(w, "Ground\n# Nbeam  t  KGtype (0 = rigid)\n1 0.0 0\nEnd\n");
    let _ = writeln!(w, "Beam 1\nWing");
    let _ = writeln!(w, "# half wing, t = spanwise distance from the root (m)");
    let _ = writeln!(w, "t x y z");
    for p in &st {
        let _ = writeln!(
            w,
            "{:.6} {:.6} {:.6} {:.6}",
            p.y,
            p.x_ea,
            p.y,
            p.y * tan_dih
        );
    }
    let _ = writeln!(w, "\nt chord alpha Xax");
    for p in &st {
        let _ = writeln!(w, "{:.6} {:.6} 0.0 {:.6}", p.y, p.chord, m.elastic_axis);
    }
    let _ = writeln!(w, "\nt EIcc EInn GJ EA");
    for p in &st {
        let (h, b) = section_at(m, p.chord);
        let _ = writeln!(
            w,
            "{:.6} {:.6e} {:.6e} {:.6e} {:.6e}",
            p.y,
            e * b * h.powi(3) / 12.0,
            e * h * b.powi(3) / 12.0,
            g_mod * crate::tools::mystran::rect_torsion_j(h, b),
            e * h * b
        );
    }
    let _ = writeln!(w, "\nt mg mgcc mgnn");
    for p in &st {
        let (h, b) = section_at(m, p.chord);
        let mg = k_mg * p.chord;
        let _ = writeln!(
            w,
            "{:.6} {:.6e} {:.6e} {:.6e}",
            p.y,
            mg,
            mg * h * h / 12.0,
            mg * b * b / 12.0
        );
    }
    let _ = writeln!(w, "End");
    Ok(s)
}

/// Suggested interactive command sequence. Only fragments are documented (menus `OPER` and
/// `MODE`, `!V <speed>` to change the speed constraint, `X` to run a point, MODE `N` / `-` / `W`
/// for eigenvalues); the order, the prompts and the operating-point set-up are not, so this is
/// written as comments and never sent to the program.
pub fn commands_text(m: &AircraftModel) -> String {
    let v = m.vd_eas_ms.unwrap_or(m.speed_ms);
    format!(
        "# NOT SENT TO ASWING. Unverified starting point for [tools.aswing] commands.\n\
         # Documented pieces: menus OPER and MODE; '!V <speed>' changes the speed constraint;\n\
         # 'X' runs the point; in MODE 'N' computes eigenvalues, '-' lists them, 'W' writes them.\n\
         # Not documented in the sources read: prompt order, operating-point (.set/.pnt) set-up,\n\
         # the eigenvalue file layout. Sweep the speed yourself and scan the printed flutter speed\n\
         # with [[tools.aswing.scan]] name = \"flutter_speed_ms\".\n\
         # OPER\n# !V {v:.3}\n# X\n# (quit to the top menu)\n# MODE\n# N\n# -\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keywords and variable names documented in the Extended User Manual.
    const GLOBAL_BLOCKS: [&str; 5] = ["Name", "Unit", "Constant", "Reference", "Ground"];
    const VARIABLES: [&str; 17] = [
        "t", "x", "y", "z", "twist", "chord", "alpha", "Xax", "EIcc", "EInn", "GJ", "EA", "mg",
        "mgcc", "mgnn", "radius", "Cm",
    ];

    fn deck() -> String {
        deck_text(&crate::model::tests::sample()).unwrap()
    }

    fn data_lines(s: &str) -> Vec<&str> {
        s.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .collect()
    }

    #[test]
    fn global_blocks_use_documented_keywords_and_end() {
        let d = deck();
        let lines = data_lines(&d);
        for b in GLOBAL_BLOCKS {
            assert!(lines.contains(&b), "missing block {b}");
        }
        // every block opener is a documented keyword and every block is closed by End
        let opens = lines
            .iter()
            .filter(|l| GLOBAL_BLOCKS.contains(l) || l.starts_with("Beam "))
            .count();
        assert_eq!(opens, 6);
        assert_eq!(lines.iter().filter(|l| **l == "End").count(), 6);
        assert!(d.contains("L 1.0 m") && d.contains("T 1.0 s") && d.contains("F 1.0 N"));
        assert!(lines.contains(&"Beam 1"));
    }

    #[test]
    fn distribution_headers_use_documented_variables() {
        let d = deck();
        let heads: Vec<&str> = d
            .lines()
            .filter(|l| l.starts_with("t ") && !l.starts_with('#'))
            .collect();
        assert_eq!(heads.len(), 4);
        for h in heads {
            for v in h.split_whitespace() {
                assert!(VARIABLES.contains(&v), "undocumented variable {v}");
            }
        }
    }

    #[test]
    fn half_wing_starts_at_zero_and_weight_is_conserved() {
        let m = crate::model::tests::sample();
        let d = deck_text(&m).unwrap();
        let mg_block: Vec<Vec<f64>> = d
            .split("t mg mgcc mgnn\n")
            .nth(1)
            .unwrap()
            .lines()
            .take_while(|l| *l != "End")
            .map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect())
            .collect();
        assert_eq!(
            mg_block[0][0], 0.0,
            "mirroring needs the first t to be zero"
        );
        let w: f64 = mg_block
            .windows(2)
            .map(|p| 0.5 * (p[0][1] + p[1][1]) * (p[1][0] - p[0][0]))
            .sum();
        assert!((w - 0.5 * m.mass_wing * G0).abs() < 1e-6 * w, "{w}");
        // one side of the symmetric wing: weight per length is positive and tapers
        assert!(mg_block[0][1] > mg_block.last().unwrap()[1]);
    }

    #[test]
    fn needs_wing_mass() {
        let mut m = crate::model::tests::sample();
        m.mass_wing = 0.0;
        assert!(deck_text(&m).is_err());
    }

    #[test]
    fn run_is_refused_without_commands_and_partial() {
        let m = crate::model::tests::sample();
        let d = Aswing.build_deck(&m, &ToolConfig::default()).unwrap();
        assert!(d.first_incomplete());
        assert_eq!(Aswing.verification(), Verification::Partial);
        let cfg = ToolConfig {
            commands: vec!["OPER".into(), "!V {{speed}}".into()],
            ..Default::default()
        };
        let d = Aswing.build_deck(&m, &cfg).unwrap();
        assert!(!d.first_incomplete());
        assert_eq!(d.steps[0].stdin.as_deref(), Some("OPER\n!V 60.000000\n"));
    }
}
