//! OpenVSP (NASA, open source): parametric aircraft geometry, run as an external program only
//! (no OpenVSP code is copied or linked).
//!
//! The sizing result becomes an AngelScript file (`model.vspscript`) run as
//! `vspscript -script model.vspscript`. The script builds a wing, a horizontal tail, a fin and
//! a simple fuselage, calls `Update()`, runs `ComputeCompGeom` for the wetted area and volume
//! of each component, prints them as `ACD_WETTED <name> <area>` and `ACD_VOLUME <name> <vol>`
//! lines, writes `model.vsp3` and exports STEP (`model.stp`) and STL (`model.stl`).
//! The parser reads those log lines; if a CompGeom CSV (`model_CompGeom.csv`) is present it is
//! read by header name as a fallback. It reports `wetted_area_wing_m2`, `wetted_area_total_m2`
//! and `wetted_area_ratio` (S_wet / S_ref), a number to feed to `[aero_buildup]` later. The
//! ratio is not wired into sizing.
//!
//! Verification level: Partial. OpenVSP could not be installed where this hook was written, so
//! the script was NOT executed. Checked against the published API documentation
//! (<https://openvsp.org/api_docs/latest/>): `AddGeom`, `SetGeomName`, `SetParmVal(geom, parm,
//! group, value)`, `SetDriverGroup`, `AR_WSECT_DRIVER`/`ROOTC_WSECT_DRIVER`/`TIPC_WSECT_DRIVER`,
//! `Update`, `ComputeCompGeom(set, half_mesh, file_export_types)`, `FindLatestResultsID`,
//! `GetDoubleResults`, `WriteVSPFile`, `ExportFile`, `EXPORT_STEP`, `EXPORT_STL`, and the
//! results name `Comp_Geom` with the data name `Wet_Area`. Wing parameter names (`Root_Chord`,
//! `Tip_Chord`, `Span`, `Sweep`, `Sweep_Location`, `Dihedral`, group `XSec_1`) and fuselage
//! `Length`/`Design`, `Ellipse_Width`/`Ellipse_Height` come from public example scripts. Not
//! confirmed from the docs: `SPAN_WSECT_DRIVER`, the result name `Comp_Name` and
//! `Theo_Vol`/`Wet_Vol`, `COMP_GEOM_CSV_TYPE`, the transform group `XForm` parameter names,
//! the `Sym_Planar_Flag` name and the `Print` overloads. The script guards what it can
//! (a missing result array is printed as a warning rather than aborting).
//!
//! VSPAERO is deliberately left out: its API names (`SetAnalysisInputDefaults`,
//! `ExecAnalysis("VSPAEROComputeGeometry")`, ...) could not be confirmed from the docs.
//!
//! Units: OpenVSP geometry is unit-less numbers; the script is written in metres, so areas are
//! m2 and volumes m3.

use crate::error::ToolError;
use crate::result::ToolResult;
use crate::tool::{Deck, Program, Step, Tool, Verification};
use crate::{AircraftModel, ToolConfig, ToolId};
use std::fmt::Write;
use std::path::Path;

pub struct OpenVsp;
pub const SCRIPT: &str = "model.vspscript";
pub const VSP3: &str = "model.vsp3";
pub const STEP: &str = "model.stp";
pub const STL: &str = "model.stl";
pub const COMPGEOM_CSV: &str = "model_CompGeom.csv";

impl Tool for OpenVsp {
    fn id(&self) -> ToolId {
        ToolId::Openvsp
    }
    fn executable_names(&self) -> &'static [&'static str] {
        &["vspscript"]
    }
    fn verification(&self) -> Verification {
        Verification::Partial
    }

    fn build_deck(&self, m: &AircraftModel, cfg: &ToolConfig) -> Result<Deck, ToolError> {
        let script = super::primary_input(m, cfg, || vsp_script(m))?;
        Ok(Deck {
            files: vec![(SCRIPT.to_string(), script)],
            steps: vec![Step {
                label: "vspscript (geometry, wetted area)".into(),
                program: Program::Main,
                args: vec!["-script".into(), SCRIPT.into()],
                stdin: None,
            }],
        })
    }

    fn parse_results(
        &self,
        dir: &Path,
        log: &[String],
        m: &AircraftModel,
    ) -> Result<ToolResult, ToolError> {
        let mut wetted = parse_lines(log, "ACD_WETTED");
        let mut volumes = parse_lines(log, "ACD_VOLUME");
        if wetted.is_empty() {
            if let Ok(text) = std::fs::read_to_string(dir.join(COMPGEOM_CSV)) {
                let (w, v) = parse_compgeom_csv(&text);
                wetted = w;
                volumes = v;
            }
        }
        if wetted.is_empty() {
            return Err(ToolError::Parse {
                tool: ToolId::Openvsp,
                msg: "no 'ACD_WETTED <name> <area>' lines in the log and no CompGeom CSV; \
                      did the script fail? See acd-run.log"
                    .into(),
            });
        }
        let mut r = ToolResult::new(ToolId::Openvsp);
        let is_total = |n: &str| n.to_ascii_lowercase().starts_with("total");
        let comps: Vec<&(String, f64)> = wetted.iter().filter(|(n, _)| !is_total(n)).collect();
        let total: f64 = comps.iter().map(|(_, a)| a).sum();
        let wing: f64 = comps
            .iter()
            .filter(|(n, _)| n.contains("ACD_Wing"))
            .map(|(_, a)| a)
            .sum();
        for (key, tag) in [
            ("wetted_area_wing_m2", "ACD_Wing"),
            ("wetted_area_htail_m2", "ACD_HTail"),
            ("wetted_area_vtail_m2", "ACD_VTail"),
            ("wetted_area_fuselage_m2", "ACD_Fuselage"),
        ] {
            let a: f64 = comps
                .iter()
                .filter(|(n, _)| n.contains(tag))
                .map(|(_, a)| a)
                .sum();
            if a > 0.0 {
                r.extra.insert(key.to_string(), a);
            }
        }
        if wing <= 0.0 {
            r.notes
                .push("no component named ACD_Wing in the CompGeom output".into());
        }
        r.extra.insert("wetted_area_total_m2".into(), total);
        if m.area > 0.0 {
            r.extra.insert("wetted_area_ratio".into(), total / m.area);
        }
        let vol: f64 = volumes
            .iter()
            .filter(|(n, _)| !is_total(n))
            .map(|(_, v)| v)
            .sum();
        if vol > 0.0 {
            r.extra.insert("volume_total_m3".into(), vol);
        }
        r.notes.push(
            "wetted_area_ratio = S_wet / S_ref; usable as the wetted-area ratio of [aero_buildup] \
             (not applied automatically)"
                .into(),
        );
        for f in [STEP, STL, VSP3] {
            let p = dir.join(f);
            if p.is_file() {
                r.artifacts.push(p);
            }
        }
        Ok(r)
    }
}

/// `<tag> <name possibly with spaces> <number>` lines of the script output.
fn parse_lines(log: &[String], tag: &str) -> Vec<(String, f64)> {
    log.iter()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix(tag)?.trim();
            let (name, num) = rest.rsplit_once(char::is_whitespace)?;
            let v: f64 = num.trim().parse().ok()?;
            Some((name.trim().to_string(), v))
        })
        .collect()
}

/// Read the CompGeom CSV by header name: the column holding "name" and the ones holding
/// "wet" + "area" and "wet"/"theo" + "vol".
type Named = Vec<(String, f64)>;

fn parse_compgeom_csv(text: &str) -> (Named, Named) {
    let mut wet = vec![];
    let mut vol = vec![];
    let mut cols: Option<(usize, Option<usize>, Option<usize>)> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        if cols.is_none() {
            let low: Vec<String> = f.iter().map(|s| s.to_ascii_lowercase()).collect();
            let name = low.iter().position(|h| h.contains("name"));
            let area = low
                .iter()
                .position(|h| h.contains("wet") && h.contains("area"));
            if let (Some(n), Some(_)) = (name, area) {
                let v = low
                    .iter()
                    .position(|h| h.contains("wet") && h.contains("vol"))
                    .or_else(|| {
                        low.iter()
                            .position(|h| h.contains("theo") && h.contains("vol"))
                    });
                cols = Some((n, area, v));
            }
            continue;
        }
        let Some((n, Some(a), v)) = cols else {
            continue;
        };
        let (Some(name), Some(av)) = (f.get(n), f.get(a).and_then(|s| s.parse::<f64>().ok()))
        else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        wet.push((name.to_string(), av));
        if let Some(vv) = v.and_then(|i| f.get(i)).and_then(|s| s.parse::<f64>().ok()) {
            vol.push((name.to_string(), vv));
        }
    }
    (wet, vol)
}

/// AngelScript for `vspscript`. All lengths in metres.
fn vsp_script(m: &AircraftModel) -> String {
    let f = |x: f64| format!("{x:.6}");
    // Tail geometry from the sizing model: single-side span from area and aspect ratio.
    let h_b = (m.htail_aspect_ratio * m.htail_area).sqrt();
    let h_cr = 2.0 * m.htail_area / (h_b * (1.0 + m.tail_taper));
    let h_ct = h_cr * m.tail_taper;
    let v_b = (m.vtail_aspect_ratio * m.vtail_area).sqrt();
    let v_cr = 2.0 * m.vtail_area / (v_b * (1.0 + m.tail_taper));
    let v_ct = v_cr * m.tail_taper;
    // Tail quarter-chord one tail arm behind the wing quarter-MAC.
    let x_qc_wing = m.x_mac_le() + 0.25 * m.mac;
    let x_h = x_qc_wing + m.tail_arm - 0.25 * h_cr;
    let x_v = x_qc_wing + m.tail_arm - 0.25 * v_cr;
    // Fuselage: nose a fifth of a root chord ahead of the wing root, ends past the tail root.
    let x_nose = -0.2 * m.root_chord;
    let x_end = x_h.max(x_v) + h_cr.max(v_cr) * 1.05;
    let length = x_end - x_nose;
    let diameter = (length / 8.0).max(0.1);
    let (naca_t, naca_cam) = naca_digits(&m.airfoil_naca);

    let mut s = String::new();
    let _ = writeln!(s, "// {} - OpenVSP script generated by acd-tools", m.name);
    let _ = writeln!(
        s,
        "// Run: vspscript -script {SCRIPT}. Written against the OpenVSP API docs, not executed"
    );
    let _ = writeln!(
        s,
        "// by the author (Verification::Partial). Lengths in metres."
    );
    let _ = writeln!(
        s,
        "// Wing section: NACA {} (thickness {naca_t}, camber {naca_cam}).",
        m.airfoil_naca
    );
    s.push_str(
        r#"
void SetP( string g, string parm, string grp, double v )
{
    string id = FindParm( g, parm, grp );
    if ( id == "" ) { Print( "ACD_WARN missing parm " + parm + " in " + grp ); return; }
    SetParmVal( id, v );
}

string MakeWing( string name, double span_half, double c_root, double c_tip, double sweep_le, double dihedral )
{
    string g = AddGeom( "WING", "" );
    SetGeomName( g, name );
    // Section 1 driven by span, root chord and tip chord.
    SetDriverGroup( g, 1, SPAN_WSECT_DRIVER, ROOTC_WSECT_DRIVER, TIPC_WSECT_DRIVER );
    SetP( g, "Span", "XSec_1", span_half );
    SetP( g, "Root_Chord", "XSec_1", c_root );
    SetP( g, "Tip_Chord", "XSec_1", c_tip );
    SetP( g, "Sweep_Location", "XSec_1", 0.0 );   // sweep measured at the leading edge
    SetP( g, "Sweep", "XSec_1", sweep_le );
    SetP( g, "Dihedral", "XSec_1", dihedral );
    return g;
}

void Place( string g, double x, double z, double rot_x )
{
    SetP( g, "X_Rel_Location", "XForm", x );
    SetP( g, "Z_Rel_Location", "XForm", z );
    SetP( g, "X_Rel_Rotation", "XForm", rot_x );
}

void Report( string res, string tag, string valname )
{
    array<double> @vals = GetDoubleResults( res, valname );
    array<string> @names = GetStringResults( res, "Comp_Name" );
    for ( int i = 0; i < int( vals.size() ); i++ )
    {
        string n = "comp" + i;
        if ( int( names.size() ) > i ) { n = names[i]; }
        Print( tag + " " + n + " " + vals[i] );
    }
}

void main()
{
"#,
    );
    let _ = writeln!(
        s,
        "    string wing = MakeWing( \"ACD_Wing\", {}, {}, {}, {}, {} );",
        f(m.span / 2.0),
        f(m.root_chord),
        f(m.tip_chord),
        f(m.sweep_le_deg),
        f(m.dihedral_deg)
    );
    let _ = writeln!(
        s,
        "    string htail = MakeWing( \"ACD_HTail\", {}, {}, {}, 0.0, 0.0 );",
        f(h_b / 2.0),
        f(h_cr),
        f(h_ct)
    );
    let _ = writeln!(s, "    Place( htail, {}, 0.0, 0.0 );", f(x_h));
    let _ = writeln!(
        s,
        "    string vtail = MakeWing( \"ACD_VTail\", {}, {}, {}, 0.0, 0.0 );",
        f(v_b),
        f(v_cr),
        f(v_ct)
    );
    let _ = writeln!(
        s,
        "    SetP( vtail, \"Sym_Planar_Flag\", \"Sym\", 0.0 );   // one fin, no mirror image"
    );
    let _ = writeln!(
        s,
        "    Place( vtail, {}, 0.0, 90.0 );   // rotated 90 deg about X",
        f(x_v)
    );
    let _ = writeln!(
        s,
        "    string fus = AddGeom( \"FUSELAGE\", \"\" );\n    SetGeomName( fus, \"ACD_Fuselage\" );\n    SetP( fus, \"Length\", \"Design\", {} );\n    Place( fus, {}, 0.0, 0.0 );",
        f(length),
        f(x_nose)
    );
    let _ = writeln!(
        s,
        "    string fus_surf = GetXSecSurf( fus, 0 );\n    for ( int i = 1; i < GetNumXSec( fus_surf ) - 1; i++ )\n    {{\n        SetP( fus, \"Ellipse_Width\", \"XSecCurve_\" + i, {d} );\n        SetP( fus, \"Ellipse_Height\", \"XSecCurve_\" + i, {d} );\n    }}",
        d = f(diameter)
    );
    s.push_str(&format!(
        r#"
    Update();

    // Wetted area and volume per component (documented: ComputeCompGeom, Comp_Geom, Wet_Area).
    SetComputationFileName( COMP_GEOM_CSV_TYPE, "{COMPGEOM_CSV}" );
    string mesh = ComputeCompGeom( SET_ALL, false, COMP_GEOM_CSV_TYPE );
    string res = FindLatestResultsID( "Comp_Geom" );
    Report( res, "ACD_WETTED", "Wet_Area" );
    Report( res, "ACD_VOLUME", "Wet_Vol" );

    WriteVSPFile( "{VSP3}", SET_ALL );
    ExportFile( "{STEP}", SET_ALL, EXPORT_STEP );
    ExportFile( "{STL}", SET_ALL, EXPORT_STL );
    Print( "ACD_DONE" );
}}
"#
    ));
    s
}

fn naca_digits(code: &str) -> (String, String) {
    let c: Vec<char> = code.chars().collect();
    if c.len() == 4 {
        (c[2..].iter().collect(), c[..1].iter().collect())
    } else {
        ("?".into(), "?".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_has_documented_calls() {
        let m = crate::model::tests::sample();
        let d = OpenVsp.build_deck(&m, &ToolConfig::default()).unwrap();
        assert!(!d.first_incomplete());
        let t = &d.files[0].1;
        for k in [
            "AddGeom( \"WING\"",
            "AddGeom( \"FUSELAGE\"",
            "ComputeCompGeom( SET_ALL",
            "WriteVSPFile",
            "ExportFile( \"model.stp\"",
            "Update();",
        ] {
            assert!(t.contains(k), "{k}");
        }
        assert_eq!(d.steps[0].args, vec!["-script", SCRIPT]);
    }

    #[test]
    fn parses_log_lines() {
        let m = crate::model::tests::sample();
        let log: Vec<String> = [
            "ACD_WETTED ACD_Wing_Surf0 31.5",
            "ACD_WETTED ACD_HTail_Surf0 4.0",
            "ACD_WETTED ACD_Fuselage 20.5",
            "ACD_WETTED Totals 99",
            "ACD_VOLUME ACD_Wing_Surf0 1.2",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let d = std::env::temp_dir();
        let r = OpenVsp.parse_results(&d, &log, &m).unwrap();
        assert_eq!(r.extra["wetted_area_wing_m2"], 31.5);
        assert_eq!(r.extra["wetted_area_total_m2"], 56.0);
        assert!((r.extra["wetted_area_ratio"] - 56.0 / m.area).abs() < 1e-12);
        assert_eq!(r.extra["volume_total_m3"], 1.2);
    }

    #[test]
    fn csv_by_header_name() {
        let csv = "Name,Theo_Area,Wet_Area,Theo_Vol,Wet_Vol\nACD_Wing_Surf0,1,10.5,0.5,0.4\nACD_HTail,1,2.5,0.1,0.1\n";
        let (w, v) = parse_compgeom_csv(csv);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].1, 10.5);
        assert_eq!(v[1].1, 0.1);
    }

    #[test]
    fn no_output_is_an_error() {
        let m = crate::model::tests::sample();
        assert!(OpenVsp
            .parse_results(&std::env::temp_dir().join("acd-no-such-dir"), &[], &m)
            .is_err());
    }
}
