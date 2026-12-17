//! `acd airfoil`: generate NACA / CST sections, run the first-pass screening analysis, and run a
//! constrained design (Campbell, NASA TP-3260). See docs/airfoil.md.
use crate::airfoil_xfoil;
use acd_airfoil::design::{design, scr_sweep, DesignResult, DesignSpec};
use acd_airfoil::geometry::{naca, Airfoil, Cst};
use acd_airfoil::model::{polar, Analysis, Conditions, ACCURACY};
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Args)]
#[command(
    about = "Airfoil sections: generate NACA 4/5-digit and CST coordinates, screen aerodynamics, design to constraints",
    long_about = "Airfoil sections (issue #188, first slice).\n\n\
generate  write .dat coordinates for a NACA 4/5-digit section or a CST definition.\n\
analyse   first-pass screening estimate: cl_alpha, alpha_L0, cl_max, cd0, cm_ac and a polar CSV.\n\
design    constrained design over CST parameters: meet cl, thickness and pitching-moment\n\
          constraints while minimising the composite drag cd + c1|cm| (Campbell, NASA TP-3260,\n\
          Eq. 18), optionally with the successive-constraint-release sweep (--scr).\n\n\
The aerodynamic model is a screening model (incompressible panel method plus correlations);\n\
`acd airfoil analyse` prints its stated accuracy. Use XFOIL for anything that matters."
)]
pub struct AirfoilArgs {
    #[command(subcommand)]
    pub cmd: AirfoilCmd,
}

#[derive(Subcommand)]
pub enum AirfoilCmd {
    /// Write coordinates (.dat, Selig order) for a NACA section or a CST definition.
    Generate(GenArgs),
    /// Screening analysis (panel method + correlations): summary and polar CSV.
    Analyse(AnalyseArgs),
    /// Constrained design over CST parameters (Campbell, NASA TP-3260).
    Design(DesignArgs),
    /// Screening model next to XFOIL (run as a separate program) for NACA sections: a comparison with another model, not validation.
    Compare(CompareArgs),
    /// Inverse design: the section whose inviscid pressure distribution matches a target Cp.
    Inverse(InverseArgs),
}

#[derive(Args)]
pub struct InverseArgs {
    /// Target Cp file: one `x, cp_upper, cp_lower` row per line (CSV, `#` comments, header allowed).
    pub target: Option<PathBuf>,
    /// Instead of a file, take the target from this NACA section (panel-method Cp at --alpha): a self-check, since the answer is known.
    #[arg(long, conflicts_with = "target")]
    pub demo_naca: Option<String>,
    /// Angle of attack of the target (deg); the starting value with --fit-alpha.
    #[arg(long, allow_negative_numbers = true, default_value_t = 0.0)]
    pub alpha: f64,
    /// Fit the angle of attack as well.
    #[arg(long)]
    pub fit_alpha: bool,
    /// CST Bernstein order per surface.
    #[arg(long, default_value_t = 7)]
    pub order: usize,
    /// NACA designation of the starting shape.
    #[arg(long, default_value = "0012")]
    pub start: String,
    /// Output directory for designed.dat and inverse_cp.csv.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Args)]
pub struct CompareArgs {
    /// NACA 4- or 5-digit designations, comma separated.
    #[arg(long, value_delimiter = ',', default_values_t = ["0012".to_string(), "2412".to_string(), "23012".to_string()])]
    pub naca: Vec<String>,
    /// Chord Reynolds numbers, comma separated.
    #[arg(long, value_delimiter = ',', default_values_t = [3.0e6, 6.0e6])]
    pub re: Vec<f64>,
    /// Laminar fraction of the chord for the screening model's drag (XFOIL predicts its own transition, e^N 9).
    #[arg(long, default_value_t = 0.35)]
    pub x_tr: f64,
    /// XFOIL executable (default: search PATH for `xfoil`).
    #[arg(long)]
    pub xfoil_path: Option<PathBuf>,
    /// Output directory for comparison.csv and the raw XFOIL polars.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Args)]
pub struct ShapeArgs {
    /// NACA 4- or 5-digit designation, e.g. 2412 or 23012.
    #[arg(long)]
    pub naca: Option<String>,
    /// CST coefficients as "u0,u1,...;l0,l1,..." (upper then lower; Kulfan class/shape transformation).
    #[arg(long)]
    pub cst: Option<String>,
    /// Read coordinates from a Selig-format .dat file.
    #[arg(long)]
    pub dat: Option<PathBuf>,
    /// Points per surface.
    #[arg(long, default_value_t = 100)]
    pub points: usize,
    /// Leave the NACA trailing edge open (original -0.1015 coefficient) instead of closing it.
    #[arg(long)]
    pub open_te: bool,
}

#[derive(Args)]
pub struct GenArgs {
    #[command(flatten)]
    pub shape: ShapeArgs,
    /// Also write a CST fit of this Bernstein order next to the coordinates (NACA input only).
    #[arg(long)]
    pub fit_cst: Option<usize>,
    /// Output directory for <name>.dat (default: print to stdout).
    #[arg(long)]
    pub out: Option<PathBuf>,
}

#[derive(Args)]
pub struct AnalyseArgs {
    #[command(flatten)]
    pub shape: ShapeArgs,
    /// Chord Reynolds number.
    #[arg(long, default_value_t = 3.0e6)]
    pub re: f64,
    /// Laminar fraction of the chord for the drag estimate (0 = fully turbulent / rough).
    #[arg(long, default_value_t = 0.35)]
    pub x_tr: f64,
    /// Polar angles: start, stop, step in degrees.
    #[arg(long, num_args = 3, value_names = ["START", "STOP", "STEP"], default_values_t = [-4.0, 12.0, 1.0])]
    pub alpha: Vec<f64>,
    /// Output directory for polar.csv.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Print JSON instead of the table.
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct DesignArgs {
    /// Design TOML (see examples/airfoil/trainer_root.toml); flags override its values.
    pub spec: Option<PathBuf>,
    /// Design lift coefficient.
    #[arg(long)]
    pub cl: Option<f64>,
    /// Minimum and maximum t/c (chord fraction).
    #[arg(long)]
    pub t_c_min: Option<f64>,
    #[arg(long)]
    pub t_c_max: Option<f64>,
    /// Pitching-moment floor: cm (quarter chord) must be no more negative than this.
    #[arg(long, allow_negative_numbers = true)]
    pub cm_min: Option<f64>,
    /// Trim-drag weight c1 in cd~ = cd + c1 |cm| (Campbell Eq. 18; about 0.01).
    #[arg(long)]
    pub c1: Option<f64>,
    /// Minimum estimated cl_max (placeholder correlation, see docs).
    #[arg(long)]
    pub cl_max_min: Option<f64>,
    /// Maximum camber (chord fraction) and maximum-thickness position limits (default 0.05 and 0.45).
    #[arg(long)]
    pub camber_max: Option<f64>,
    #[arg(long)]
    pub x_t_max: Option<f64>,
    #[arg(long)]
    pub re: Option<f64>,
    #[arg(long)]
    pub x_tr: Option<f64>,
    /// CST Bernstein order per surface (coefficients per surface = order + 1).
    #[arg(long)]
    pub order: Option<usize>,
    /// NACA designation of the starting shape.
    #[arg(long)]
    pub start: Option<String>,
    /// Run the successive constraint release sweep (Campbell pp. 15-17) with this many steps.
    #[arg(long)]
    pub scr: Option<usize>,
    /// Output directory for designed.dat, design.csv and polar.csv.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

pub fn run(a: AirfoilArgs) -> Result<(), String> {
    match a.cmd {
        AirfoilCmd::Generate(g) => generate(g),
        AirfoilCmd::Analyse(g) => analyse(g),
        AirfoilCmd::Design(g) => design_cmd(g),
        AirfoilCmd::Compare(g) => compare_cmd(g),
        AirfoilCmd::Inverse(g) => inverse_cmd(g),
    }
}

fn load(s: &ShapeArgs) -> Result<Airfoil, String> {
    let n = s.points.max(10);
    match (&s.naca, &s.cst, &s.dat) {
        (Some(c), None, None) => naca(c, n, !s.open_te).map_err(|e| e.to_string()),
        (None, Some(c), None) => {
            let (u, l) = c
                .split_once(';')
                .ok_or("--cst needs \"u0,u1,...;l0,l1,...\"")?;
            let p = |t: &str| -> Result<Vec<f64>, String> {
                t.split(',')
                    .map(|v| v.trim().parse::<f64>().map_err(|e| format!("`{v}`: {e}")))
                    .collect()
            };
            Cst::new(p(u)?, p(l)?, 0.0)
                .and_then(|c| c.to_airfoil("CST", n))
                .map_err(|e| e.to_string())
        }
        (None, None, Some(f)) => {
            let t = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
            Airfoil::from_dat(&t).map_err(|e| e.to_string())
        }
        _ => Err("give exactly one of --naca, --cst, --dat".into()),
    }
}

fn file_name(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .to_lowercase()
}

fn write(dir: &Path, name: &str, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let p = dir.join(name);
    std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    println!("wrote {}", p.display());
    Ok(())
}

fn generate(g: GenArgs) -> Result<(), String> {
    let af = load(&g.shape)?;
    match &g.out {
        Some(d) => {
            write(d, &format!("{}.dat", file_name(&af.name)), &af.to_dat())?;
            if let Some(order) = g.fit_cst {
                let c = Cst::fit(&af, order).map_err(|e| e.to_string())?;
                write(d, &format!("{}_cst.csv", file_name(&af.name)), &cst_csv(&c))?;
            }
        }
        None => {
            print!("{}", af.to_dat());
            if let Some(order) = g.fit_cst {
                let c = Cst::fit(&af, order).map_err(|e| e.to_string())?;
                eprint!("{}", cst_csv(&c));
            }
        }
    }
    Ok(())
}

fn cst_csv(c: &Cst) -> String {
    let mut s = String::from("surface,index,coefficient\n");
    for (i, a) in c.upper.iter().enumerate() {
        s += &format!("upper,{i},{a:.6}\n");
    }
    for (i, a) in c.lower.iter().enumerate() {
        s += &format!("lower,{i},{a:.6}\n");
    }
    s
}

fn summary(a: &Analysis, re: f64, x_tr: f64) -> String {
    format!(
        "t/c            {:.4} at x/c {:.3}\ncamber         {:.4}\nalpha_L0       {:.2} deg\ncl_alpha       {:.4} /deg  (inviscid panel {:.4}, {:.3} /rad)\ncl at 0 deg    {:.3}\ncm_ac          {:.4}\ncd0            {:.5}  (Re {:.2e}, laminar to x/c {:.2})\ncl_max         {:.2}  (placeholder correlation)\nstall angle    {:.1} deg\n",
        a.t_c, a.x_t, a.camber, a.alpha_l0_deg, a.cl_alpha, a.cl_alpha_inviscid,
        a.cl_alpha * 180.0 / std::f64::consts::PI, a.cl0, a.cm_ac, a.cd0, re, x_tr, a.cl_max,
        a.alpha_stall_deg
    )
}

fn analyse(g: AnalyseArgs) -> Result<(), String> {
    let af = load(&g.shape)?;
    let c = Conditions {
        reynolds: g.re,
        x_transition: g.x_tr.clamp(0.0, 1.0),
    };
    if g.alpha.len() != 3 || g.alpha[2] <= 0.0 || g.alpha[1] < g.alpha[0] {
        return Err("--alpha needs START STOP STEP with STEP > 0 and STOP >= START".into());
    }
    let mut alphas = vec![];
    let mut a = g.alpha[0];
    while a <= g.alpha[1] + 1e-9 {
        alphas.push(a);
        a += g.alpha[2];
    }
    let (an, rows) = polar(&af, &c, &alphas).map_err(|e| e.to_string())?;
    if g.json {
        println!(
            "{{\"name\":\"{}\",\"t_c\":{},\"alpha_l0_deg\":{},\"cl_alpha_per_deg\":{},\"cm_ac\":{},\"cd0\":{},\"cl_max\":{},\"accuracy\":\"{}\"}}",
            af.name, an.t_c, an.alpha_l0_deg, an.cl_alpha, an.cm_ac, an.cd0, an.cl_max, ACCURACY
        );
    } else {
        println!("{}\n{}", af.name, summary(&an, g.re, g.x_tr));
        println!("{:>7} {:>8} {:>9} {:>8}", "alpha", "cl", "cd", "cm_c/4");
        for r in &rows {
            println!(
                "{:>7.2} {:>8.3} {:>9.5} {:>8.4}",
                r.alpha_deg, r.cl, r.cd, r.cm_c4
            );
        }
        println!("\nAccuracy: {ACCURACY}");
    }
    if let Some(d) = &g.out {
        let mut s = String::from("alpha_deg,cl,cd,cm_c4\n");
        for r in &rows {
            s += &format!("{},{:.4},{:.6},{:.5}\n", r.alpha_deg, r.cl, r.cd, r.cm_c4);
        }
        write(d, "polar.csv", &s)?;
    }
    Ok(())
}

fn compare_cmd(g: CompareArgs) -> Result<(), String> {
    let work = g.out.as_ref().map(|d| d.join("xfoil_runs"));
    if let Some(w) = &work {
        std::fs::create_dir_all(w).map_err(|e| e.to_string())?;
    }
    let rows = airfoil_xfoil::compare(
        &g.naca,
        &g.re,
        g.x_tr,
        g.xfoil_path.as_deref(),
        work.as_deref(),
    )?;
    println!("Screening model vs XFOIL (alpha -4 to 20 deg, e^N 9, incompressible).");
    println!("This compares two models; XFOIL is not an experiment.\n");
    print!("{}", airfoil_xfoil::table(&rows));
    println!("\nAccuracy of the screening model: {ACCURACY}");
    if let Some(d) = &g.out {
        write(d, "comparison.csv", &airfoil_xfoil::csv(&rows))?;
    }
    Ok(())
}

fn spec_from(g: &DesignArgs) -> Result<DesignSpec, String> {
    let mut s = DesignSpec::default();
    if let Some(p) = &g.spec {
        let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let v: toml::Table = t.parse().map_err(|e| format!("{}: {e}", p.display()))?;
        let f = |k: &str| {
            v.get(k)
                .and_then(|x| x.as_float().or(x.as_integer().map(|i| i as f64)))
        };
        for k in v.keys() {
            if ![
                "cl",
                "t_c_min",
                "t_c_max",
                "cm_min",
                "c1",
                "cl_max_min",
                "camber_max",
                "x_t_max",
                "re",
                "x_tr",
                "order",
                "start",
                "scr",
            ]
            .contains(&k.as_str())
            {
                return Err(format!("{}: unknown key `{k}`", p.display()));
            }
        }
        s.cl = f("cl").unwrap_or(s.cl);
        s.t_c_min = f("t_c_min").unwrap_or(s.t_c_min);
        s.t_c_max = f("t_c_max").unwrap_or(s.t_c_max);
        s.cm_min = f("cm_min").unwrap_or(s.cm_min);
        s.c1 = f("c1").unwrap_or(s.c1);
        s.cl_max_min = f("cl_max_min").or(s.cl_max_min);
        s.camber_max = f("camber_max").unwrap_or(s.camber_max);
        s.x_t_max = f("x_t_max").unwrap_or(s.x_t_max);
        s.conditions.reynolds = f("re").unwrap_or(s.conditions.reynolds);
        s.conditions.x_transition = f("x_tr").unwrap_or(s.conditions.x_transition);
        if let Some(o) = v.get("order").and_then(|x| x.as_integer()) {
            s.order = o as usize;
        }
        if let Some(o) = v.get("start").and_then(|x| x.as_str()) {
            s.start = o.to_string();
        }
    }
    s.cl = g.cl.unwrap_or(s.cl);
    s.t_c_min = g.t_c_min.unwrap_or(s.t_c_min);
    s.t_c_max = g.t_c_max.unwrap_or(s.t_c_max);
    s.cm_min = g.cm_min.unwrap_or(s.cm_min);
    s.c1 = g.c1.unwrap_or(s.c1);
    s.cl_max_min = g.cl_max_min.or(s.cl_max_min);
    s.camber_max = g.camber_max.unwrap_or(s.camber_max);
    s.x_t_max = g.x_t_max.unwrap_or(s.x_t_max);
    s.conditions.reynolds = g.re.unwrap_or(s.conditions.reynolds);
    s.conditions.x_transition = g.x_tr.unwrap_or(s.conditions.x_transition);
    s.order = g.order.unwrap_or(s.order);
    if let Some(o) = &g.start {
        s.start = o.clone();
    }
    if !(1..=10).contains(&s.order) {
        return Err("order must be 1 to 10".into());
    }
    Ok(s)
}

fn design_cmd(g: DesignArgs) -> Result<(), String> {
    let spec = spec_from(&g)?;
    let scr_steps = g.scr.or_else(|| {
        g.spec
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| t.parse::<toml::Table>().ok())
            .and_then(|v| v.get("scr").and_then(|x| x.as_integer()))
            .map(|i| i as usize)
    });
    println!(
        "Design: cl {} | t/c {}..{} | cm >= {} | c1 {} | Re {:.2e} | start NACA {} | CST order {}",
        spec.cl,
        spec.t_c_min,
        spec.t_c_max,
        spec.cm_min,
        spec.c1,
        spec.conditions.reynolds,
        spec.start,
        spec.order
    );
    let d: DesignResult = match scr_steps.filter(|s| *s > 0) {
        Some(steps) => {
            let (rows, best) = scr_sweep(&spec, steps).map_err(|e| e.to_string())?;
            println!("\nSuccessive constraint release (Campbell, NASA TP-3260 pp. 15-17):");
            println!(
                "{:>9} {:>10} {:>10} {:>8} {:>9}",
                "cm floor", "cd~", "cd", "cm", "feasible"
            );
            for r in &rows {
                println!(
                    "{:>9.3} {:>10.5} {:>10.5} {:>8.4} {:>9}",
                    r.cm_floor, r.cd_tilde, r.cd, r.cm, r.feasible
                );
            }
            best
        }
        None => design(&spec).map_err(|e| e.to_string())?,
    };
    let (i, r) = (&d.initial, &d.result);
    println!("\n{:<14} {:>10} {:>10}", "", "start", "design");
    println!(
        "{:<14} {:>10.4} {:>10.4}  (constraint {}..{})",
        "t/c", i.t_c, r.t_c, spec.t_c_min, spec.t_c_max
    );
    println!(
        "{:<14} {:>10.4} {:>10.4}  (constraint >= {})",
        "cm (c/4)", i.cm, r.cm, d.cm_floor
    );
    println!(
        "{:<14} {:>10.4} {:>10.4}  (constraint <= {})",
        "camber", i.camber, r.camber, spec.camber_max
    );
    println!(
        "{:<14} {:>10.3} {:>10.3}  (constraint <= {})",
        "x/c of t_max", i.x_t, r.x_t, spec.x_t_max
    );
    println!(
        "{:<14} {:>10.2} {:>10.2}  (solved so that cl = {})",
        "alpha (deg)", i.alpha_deg, r.alpha_deg, spec.cl
    );
    println!("{:<14} {:>10.5} {:>10.5}", "cd", i.cd, r.cd);
    println!(
        "{:<14} {:>10.5} {:>10.5}  (Eq. 18: cd + c1 |cm|)",
        "cd~", i.cd_tilde, r.cd_tilde
    );
    println!(
        "{:<14} {:>10.2} {:>10.2}  (placeholder correlation)",
        "cl_max", i.cl_max, r.cl_max
    );
    println!(
        "optimizer: {} after {} iterations, {} evaluations; constraints {}",
        d.status,
        d.iterations,
        d.n_eval,
        if d.feasible {
            "MET"
        } else {
            "NOT MET (relax them)"
        }
    );
    println!("\nAccuracy: {ACCURACY}");
    if let Some(dir) = &g.out {
        let af = d
            .airfoil("Designed CST airfoil", g.shape_points())
            .map_err(|e| e.to_string())?;
        write(dir, "designed.dat", &af.to_dat())?;
        let mut s = String::from("name,value\n");
        for (k, v) in [
            ("cl", spec.cl),
            ("alpha_deg", r.alpha_deg),
            ("t_c", r.t_c),
            ("x_t", r.x_t),
            ("cm_c4", r.cm),
            ("cd", r.cd),
            ("cd_tilde", r.cd_tilde),
            ("cl_max", r.cl_max),
            ("feasible", f64::from(d.feasible)),
        ] {
            s += &format!("{k},{v:.6}\n");
        }
        for (k, a) in d.cst.upper.iter().enumerate() {
            s += &format!("cst_upper_{k},{a:.6}\n");
        }
        for (k, a) in d.cst.lower.iter().enumerate() {
            s += &format!("cst_lower_{k},{a:.6}\n");
        }
        write(dir, "design.csv", &s)?;
        let alphas: Vec<f64> = (-4..=12).map(f64::from).collect();
        let (_, rows) = polar(&af, &spec.conditions, &alphas).map_err(|e| e.to_string())?;
        let mut p = String::from("alpha_deg,cl,cd,cm_c4\n");
        for r in &rows {
            p += &format!("{},{:.4},{:.6},{:.5}\n", r.alpha_deg, r.cl, r.cd, r.cm_c4);
        }
        write(dir, "polar.csv", &p)?;
    }
    if d.feasible {
        Ok(())
    } else {
        Err("design constraints could not all be met".into())
    }
}

impl DesignArgs {
    fn shape_points(&self) -> usize {
        100
    }
}

fn inverse_cmd(g: InverseArgs) -> Result<(), String> {
    use acd_airfoil::inverse::{design_inverse, model_cp, InverseSpec, TargetCp};
    let target = match (&g.target, &g.demo_naca) {
        (Some(f), None) => {
            let t = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
            TargetCp::from_text(&t).map_err(|e| e.to_string())?
        }
        (None, Some(code)) => {
            let af = naca(code, 120, true).map_err(|e| e.to_string())?;
            let xs: Vec<f64> = acd_airfoil::geometry::cosine_stations(40)
                .into_iter()
                .filter(|&x| (0.01..=0.95).contains(&x))
                .collect();
            let mut t = TargetCp {
                x_upper: xs.clone(),
                cp_upper: vec![],
                x_lower: xs,
                cp_lower: vec![],
            };
            let (u, l) = model_cp(&af, g.alpha, &t).map_err(|e| e.to_string())?;
            t.cp_upper = u;
            t.cp_lower = l;
            t
        }
        _ => return Err("give a target file or --demo-naca".into()),
    };
    let mut spec = InverseSpec::new(target, g.alpha);
    spec.fit_alpha = g.fit_alpha;
    spec.order = g.order;
    spec.start = g.start.clone();
    let r = design_inverse(&spec).map_err(|e| e.to_string())?;
    println!(
        "Inverse design: {} target points, start NACA {}, CST order {}",
        spec.target.len(),
        g.start,
        g.order
    );
    println!(
        "Cp mismatch (rms): start {:.4}, design {:.4}; largest {:.4}; {} iterations ({})",
        r.rms_start,
        r.rms,
        r.max_err,
        r.iterations,
        if r.converged {
            "converged"
        } else {
            "iteration limit"
        }
    );
    println!("Angle of attack: {:.3} deg", r.alpha_deg);
    let af = r
        .cst
        .to_airfoil("Inverse design", 100)
        .map_err(|e| e.to_string())?;
    let m = af.metrics();
    println!("Designed section: t/c {:.4} at x/c {:.3}", m.t_c, m.x_t);
    println!(
        "Incompressible, inviscid (panel method); a target that no section produces is fitted as closely as possible, see the mismatch."
    );
    if let Some(d) = &g.out {
        write(d, "designed.dat", &af.to_dat())?;
        let t = &spec.target;
        let mut csv = String::from("surface,x,cp_target,cp_design\n");
        for (i, x) in t.x_upper.iter().enumerate() {
            csv += &format!("upper,{x:.5},{:.5},{:.5}\n", t.cp_upper[i], r.cp_upper[i]);
        }
        for (i, x) in t.x_lower.iter().enumerate() {
            csv += &format!("lower,{x:.5},{:.5},{:.5}\n", t.cp_lower[i], r.cp_lower[i]);
        }
        write(d, "inverse_cp.csv", &csv)?;
    }
    Ok(())
}
