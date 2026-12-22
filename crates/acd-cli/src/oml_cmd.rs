//! `acd oml`: solve a project, design the airframe from the result, and write the model files.
use acd_core::{solve, Project};
use acd_oml::design::{design, Design};
use acd_oml::export::meta::ExportMeta;
use acd_oml::{AircraftClass, OmlInputs, Overrides};
use clap::Args;
use std::{fs, path::PathBuf};

#[derive(Args)]
pub struct OmlArgs {
    /// Project file (`.toml`); an optional `[oml]` table holds layout overrides.
    pub project: PathBuf,
    /// Output directory (created if missing).
    #[arg(long)]
    pub out: PathBuf,
    /// Aircraft class (e.g. jet_fighter, ga_twin, uav_male); overrides `[oml] class`.
    #[arg(long)]
    pub class: Option<String>,
    /// Comma-separated model formats to write (default: all available): see FORMATS.
    #[arg(long)]
    pub formats: Option<String>,
    /// Also print a step-by-step walkthrough of every chosen parameter and its source.
    #[arg(long)]
    pub guided: bool,
    /// Append the automatic layout as a `[configuration]` table to the project file (the
    /// Configuration builder then opens with it). Does nothing if the file already has one.
    #[arg(long)]
    pub write_configuration: bool,
}

type Writer = fn(&Design) -> Result<Vec<u8>, String>;

/// Format table: (name, file name, writer). Add one line per new format; `report` files
/// (`json`, `md`) are written separately below.
const FORMATS: &[(&str, &str, Writer)] = &[
    ("stl", "airframe.stl", |d| {
        Ok(acd_oml::export::stl::binary(&d.airframe, true, true))
    }),
    ("step", "airframe.step", |d| {
        Ok(acd_oml::export::step::step(&d.airframe, true, true).into_bytes())
    }),
    ("step-smooth", "airframe_smooth.step", |d| {
        Ok(acd_oml::export::step_smooth::step_smooth(&d.airframe, true, true).into_bytes())
    }),
    ("iges", "airframe.igs", |d| {
        Ok(acd_oml::export::iges::iges(&d.airframe, true, true).into_bytes())
    }),
    ("svg", "three-view.svg", |d| {
        Ok(
            acd_oml::export::svg::drawing(d, &acd_oml::export::svg::Options::default())
                .into_bytes(),
        )
    }),
    ("vsp3", "airframe.vsp3", |d| {
        Ok(acd_oml::export::vsp3::vsp3(&d.airframe).into_bytes())
    }),
    ("cpacs", "airframe.cpacs.xml", |d| {
        Ok(
            acd_oml::export::cpacs::cpacs(&d.airframe, &acd_oml::export::cpacs::iso_now())
                .into_bytes(),
        )
    }),
    ("vspscript", "airframe.vspscript", |d| {
        Ok(acd_oml::export::vsp::script(&d.airframe).into_bytes())
    }),
];

/// Formats that are produced by an external post-process; never part of the default set.
/// `step-united` fuses the solids of `step-smooth` into one with OpenCASCADE (`tools/occ/unite.py`).
const POST_FORMATS: &[&str] = &["step-united"];

/// Report-only formats, always handled by this module.
const REPORT_FORMATS: &[&str] = &["json", "md"];

fn known_formats() -> Vec<&'static str> {
    FORMATS
        .iter()
        .map(|f| f.0)
        .chain(REPORT_FORMATS.iter().copied())
        .chain(POST_FORMATS.iter().copied())
        .collect()
}

pub fn run(a: OmlArgs) -> Result<(), String> {
    let wanted: Vec<String> = match &a.formats {
        Some(l) => l
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect(),
        None => known_formats()
            .iter()
            .filter(|f| !POST_FORMATS.contains(f))
            .map(|s| s.to_string())
            .collect(),
    };
    let known = known_formats();
    for w in &wanted {
        if !known.contains(&w.as_str()) {
            return Err(format!(
                "unknown format `{w}` (available: {})",
                known.join(", ")
            ));
        }
    }
    let text = fs::read_to_string(&a.project)
        .map_err(|e| format!("cannot read {}: {e}", a.project.display()))?;
    let p = Project::from_toml(&text).map_err(|e| e.to_string())?;
    let mut ov = Overrides::from_project(&p)?;
    if let Some(c) = &a.class {
        ov.class = Some(c.parse::<AircraftClass>()?);
    }
    let sol = solve(&p);
    let inp = OmlInputs::from_solution(&p, &sol, ov).ok_or(
        "no feasible design point: cannot lay out an airframe (run `acd run` for details)",
    )?;
    let mut d = design(&inp);
    if a.write_configuration {
        write_configuration(&a.project, &text, &p, &d)?;
    }
    if let Some(rel) = inp.overrides.propeller.clone() {
        let base = a
            .project
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let set = load_propeller(&base.join(&rel)).map_err(|e| format!("[oml] propeller: {e}"))?;
        d.set_propeller(set)?;
    }
    fs::create_dir_all(&a.out).map_err(|e| format!("cannot create {}: {e}", a.out.display()))?;
    let meta = ExportMeta::of(&p);
    let issues = acd_oml::validity::check(&d.airframe);
    let mut written = Vec::new();
    for (name, file, w) in FORMATS {
        if wanted.iter().any(|x| x == name) {
            let bytes = w(&d).map_err(|e| format!("{name}: {e}"))?;
            let ext = file.rsplit('.').next().unwrap_or_default();
            let bytes = meta.apply(ext, bytes);
            fs::write(a.out.join(file), bytes).map_err(|e| format!("{file}: {e}"))?;
            written.push(file.to_string());
        }
    }
    if wanted.iter().any(|x| x == "step-united") {
        match unite(&d, &a.out) {
            Ok(f) => written.push(f),
            Err(e) => eprintln!("step-united skipped: {e}"),
        }
    }
    // The report files are always written: they document how the other files came about.
    let json = serde_json::to_string_pretty(&report_json(&d)).map_err(|e| e.to_string())?;
    fs::write(a.out.join("oml-report.json"), json).map_err(|e| e.to_string())?;
    fs::write(a.out.join("oml-report.md"), report_md(&d)).map_err(|e| e.to_string())?;
    written.push("oml-report.json".into());
    written.push("oml-report.md".into());
    let info = meta.companion(&written, &issues);
    fs::write(a.out.join("oml-export.json"), info).map_err(|e| e.to_string())?;
    written.push("oml-export.json".into());
    println!(
        "{}: {} airframe, W0 {:.0} kg, static margin {:.1} % MAC (aft CG)",
        inp.name,
        inp.class.label(),
        inp.w0,
        d.report.stability.margin_aft * 100.0
    );
    for f in &written {
        println!("  wrote {}", a.out.join(f).display());
    }
    if issues.is_empty() {
        println!("Geometry check: passed (every part is a closed solid)");
    } else {
        println!("Geometry check: {} problem(s)", issues.len());
        for i in &issues {
            println!("  {i}");
        }
    }
    if a.guided {
        println!("\n{}", guided(&d));
    }
    Ok(())
}

/// Append the automatic layout of `d` to the project file as a `[configuration]` table.
fn write_configuration(
    path: &std::path::Path,
    text: &str,
    p: &Project,
    d: &Design,
) -> Result<(), String> {
    if p.configuration.is_some() {
        println!(
            "{}: already has a [configuration]; left as is",
            path.display()
        );
        return Ok(());
    }
    let cfg = acd_oml::config::Configuration::from_airframe(&d.airframe);
    let value = toml::Value::try_from(&cfg).map_err(|e| e.to_string())?;
    let mut table = toml::map::Map::new();
    table.insert("configuration".into(), value);
    let body = toml::to_string(&toml::Value::Table(table)).map_err(|e| e.to_string())?;
    let mut out = text.trim_end().to_string();
    out.push_str("\n\n# The automatic layout as editable components (Configuration builder).\n");
    out.push_str(&body);
    fs::write(path, out).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!(
        "{}: wrote [configuration] ({} components)",
        path.display(),
        cfg.components.len()
    );
    Ok(())
}

/// Folders searched for `tools/occ/unite.py`: `ACD_OCC_TOOLS` (the `tools/occ` folder itself), next to the
/// executable (also `../Resources` in a macOS bundle), a checkout around a `target/` folder, the working directory.
fn find_unite_script() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("ACD_OCC_TOOLS") {
        c.push(PathBuf::from(d));
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
    {
        c.push(dir.join("tools/occ"));
        if let Some(p) = dir.parent() {
            c.push(p.join("Resources/tools/occ"));
        }
        c.extend(dir.ancestors().skip(1).take(4).map(|a| a.join("tools/occ")));
    }
    #[cfg(debug_assertions)]
    c.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/occ"));
    c.push(PathBuf::from("tools/occ"));
    c.into_iter()
        .map(|d| d.join("unite.py"))
        .find(|f| f.is_file())
}

/// Fuse the smooth STEP's airframe solids with OpenCASCADE through Python. Returns the file name written,
/// or an explanation of why it was skipped (no Python, no `cadquery-ocp`, no script, or a failed fuse).
fn unite(d: &Design, out: &std::path::Path) -> Result<String, String> {
    use std::process::Command;
    let py = acd_mdo::find_python(&acd_mdo::EngineConfig::default()).ok_or(
        "no Python 3.10+ found (set ACD_PYTHON); install it and `pip install cadquery-ocp` to unite solids",
    )?;
    let has_ocp = Command::new(&py)
        .args(["-I", "-c", "import OCP"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_ocp {
        return Err(format!(
            "the OpenCASCADE Python package is missing for {}; run `pip install cadquery-ocp` (or set ACD_PYTHON to an interpreter that has it)",
            py.display()
        ));
    }
    let script = find_unite_script()
        .ok_or("tools/occ/unite.py not found (set ACD_OCC_TOOLS to the tools/occ folder)")?;
    let src = out.join("airframe_smooth.step");
    let dst = out.join("airframe_united.step");
    let keep_src = src.is_file();
    if !keep_src {
        let bytes = acd_oml::export::step_smooth::step_smooth(&d.airframe, true, true);
        fs::write(&src, bytes).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    let res = Command::new(&py)
        .arg("-I")
        .arg(&script)
        .arg(&src)
        .arg(&dst)
        .output();
    if !keep_src {
        let _ = fs::remove_file(&src);
    }
    let o = res.map_err(|e| format!("cannot run {}: {e}", py.display()))?;
    let stdout = String::from_utf8_lossy(&o.stdout);
    for l in stdout.lines().filter(|l| {
        [
            "input solids",
            "united solids",
            "airframe solid",
            "kept separate",
        ]
        .iter()
        .any(|p| l.starts_with(p))
    }) {
        println!("  unite: {l}");
    }
    match o.status.code() {
        Some(0) => Ok("airframe_united.step".into()),
        Some(2) if dst.is_file() => {
            eprintln!(
                "warning: airframe_united.step was written but OpenCASCADE reports a solid invalid, or part of the airframe could not be fused"
            );
            Ok("airframe_united.step".into())
        }
        _ => Err(format!(
            "boolean union failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )),
    }
}

/// Design the propeller in a `prop.toml` and return its blade stations for the OML.
fn load_propeller(path: &std::path::Path) -> Result<acd_oml::blades::BladeSet, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let f = acd_prop::config::PropFile::from_toml(&text).map_err(|e| e.to_string())?;
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let polar = f
        .polar(|p| fs::read_to_string(dir.join(p)))
        .map_err(|e| e.to_string())?;
    let r = acd_prop::analysis::analyze(&f, polar).map_err(|e| e.to_string())?;
    let ex = acd_prop::export::blade_export(&r.design.propeller);
    let json = serde_json::to_string(&ex).map_err(|e| e.to_string())?;
    acd_oml::blades::BladeSet::from_blade_json(&json)
}

fn report_json(d: &Design) -> serde_json::Value {
    let r = &d.report;
    serde_json::json!({
        "name": d.inputs.name,
        "class": d.inputs.class,
        "overrides": d.inputs.overrides,
        "parameters": r.lines,
        "notes": r.notes,
        "cg_cases": r.cg_cases,
        "stability": r.stability,
        "fuel": r.fuel,
        "gear": r.gear,
        "gear_checks": r.gear.items,
        "area_rule": r.area_rule,
        "extents_m": [r.extents.0, r.extents.1, r.extents.2],
        "wing_airfoil": r.wing_airfoil,
    })
}

fn report_md(d: &Design) -> String {
    use std::fmt::Write;
    let r = &d.report;
    let mut s = String::new();
    let _ = writeln!(s, "# OML report: {}\n", d.inputs.name);
    let _ = writeln!(
        s,
        "Class: {}. Wing airfoil: {}. Extents (x, y, z): {:.2} x {:.2} x {:.2} m.\n",
        d.inputs.class.label(),
        r.wing_airfoil,
        r.extents.0,
        r.extents.1,
        r.extents.2
    );
    let _ = writeln!(s, "## Parameters\n");
    let _ = writeln!(s, "| Group | Parameter | Value | Unit | Source |");
    let _ = writeln!(s, "| --- | --- | ---: | --- | --- |");
    for l in &r.lines {
        let _ = writeln!(
            s,
            "| {} | {} | {:.4} | {} | {} |",
            l.group, l.name, l.value, l.unit, l.source
        );
    }
    let _ = writeln!(s, "\n## Centre of gravity cases\n");
    let _ = writeln!(s, "| Case | Mass (kg) | x CG (m) | % MAC | Static margin |");
    let _ = writeln!(s, "| --- | ---: | ---: | ---: | ---: |");
    for c in &r.cg_cases {
        let _ = writeln!(
            s,
            "| {} | {:.1} | {:.3} | {:.1} | {:.3} |",
            c.name, c.mass, c.x_cg, c.pct_mac, c.static_margin
        );
    }
    let st = &r.stability;
    let _ = writeln!(
        s,
        "\n## Stability\n\nNeutral point {:.3} m, MAC {:.3} m. Target margin {:.3}; aft-CG margin {:.3}, forward-CG margin {:.3}. \
         Tail volume coefficients: horizontal {:.3}, vertical {:.3}; tail arm {:.2} m.",
        st.x_np, st.mac, st.target_margin, st.margin_aft, st.margin_fwd, st.tail_volume_h,
        st.tail_volume_v, st.tail_arm
    );
    let f = &r.fuel;
    let _ = writeln!(
        s,
        "\n## Fuel volume\n\nRequired {:.3} m3; wing {:.3} m3 of {:.3} m3, fuselage {:.3} m3 of {:.3} m3. {}",
        f.required_m3, f.wing_m3, f.wing_capacity_m3, f.fuselage_m3, f.fuselage_capacity_m3,
        if f.ok { "Fits." } else { "DOES NOT FIT." }
    );
    let g = &r.gear;
    let _ = writeln!(
        s,
        "\n## Landing gear\n\nWheelbase {:.2} m, track {:.2} m, height {:.2} m. Tip-back {:.1} deg (needs {:.1}), \
         overturn {:.1} deg, tail strike {:.1} deg, rotation {:.1} deg. Nose load {:.1} % (aft CG) to {:.1} % (fwd CG). {}",
        g.wheelbase, g.track, g.height, g.tipback_deg, g.tipback_required_deg, g.overturn_deg,
        g.tail_strike_deg, g.rotation_deg, 100.0 * g.nose_load_aft_cg, 100.0 * g.nose_load_fwd_cg,
        if g.ok { "Checks pass." } else { "Checks FAILED." }
    );
    for n in &g.notes {
        let _ = writeln!(s, "- {n}");
    }
    let _ = writeln!(
        s,
        "\n### Gear checks\n\nGround clearance of the airframe parts in several gear states and attitudes (bank angle {:.0} deg), \
         with the textbook placement checks. Rows marked rule of thumb use an engineering limit or model, not a printed rule.\n",
        g.bank_deg
    );
    let _ = writeln!(
        s,
        "| Group | Item | Value | Limit | Margin | Pass | Source |\n| --- | --- | ---: | ---: | ---: | --- | --- |"
    );
    for i in &g.items {
        let _ = writeln!(
            s,
            "| {} | {} | {:.2} {} | {} {:.2} | {:+.2} | {} | {}{} |",
            i.group,
            i.item,
            i.value,
            i.unit,
            i.sense,
            i.limit,
            i.margin,
            if i.pass {
                "yes"
            } else if i.infeasible {
                "NO (infeasible)"
            } else {
                "NO"
            },
            i.source,
            if i.rule_of_thumb {
                " (rule of thumb)"
            } else {
                ""
            }
        );
    }
    if !g.fixes.is_empty() {
        let _ = writeln!(s, "\nAutomatic fixes applied by the design pass:\n");
        for f in &g.fixes {
            let _ = writeln!(
                s,
                "- {}: {:.2} to {:.2} {} ({}).",
                f.change, f.from, f.to, f.unit, f.reason
            );
        }
    }
    let _ = writeln!(s, "\n## Area rule\n");
    match &r.area_rule {
        Some(a) => {
            let _ = writeln!(
                s,
                "Applied. Ideal-body wave drag area D/q {:.4} m2 (CDw {:.5}), RMS deviation from ideal {:.1} % of peak area.",
                a.ideal_cdw * d.inputs.wing_area,
                a.ideal_cdw,
                a.deviation * 100.0
            );
        }
        None => {
            let _ = writeln!(s, "Not applied (design Mach below 0.95 or disabled).");
        }
    }
    let _ = writeln!(s, "\n## Notes\n");
    for n in &r.notes {
        let _ = writeln!(s, "- {n}");
    }
    s
}

fn guided(d: &Design) -> String {
    let mut s =
        String::from("Guided walkthrough: each parameter, its value and where it came from\n");
    let mut group = "";
    for l in &d.report.lines {
        if l.group != group {
            s.push_str(&format!("\n[{}]\n", l.group));
            group = &l.group;
        }
        s.push_str(&format!(
            "  {:<32} {:>12.4} {:<6} {}\n",
            l.name, l.value, l.unit, l.source
        ));
    }
    if !d.report.notes.is_empty() {
        s.push_str("\nNotes\n");
        for n in &d.report.notes {
            s.push_str(&format!("  - {n}\n"));
        }
    }
    s
}
