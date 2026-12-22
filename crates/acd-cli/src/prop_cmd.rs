//! `acd prop`: propeller design, analysis and noise from a prop.toml file.
use acd_prop::analysis::analyze;
use acd_prop::config::PropFile;
use clap::Args;
use std::path::PathBuf;

#[derive(Args)]
pub struct PropArgs {
    /// Propeller file (see examples/propeller/light_single.toml).
    pub file: PathBuf,
    /// Print the full analysis as JSON instead of the summary.
    #[arg(long)]
    pub json: bool,
    /// Sweep diameter, rpm and blade count (the `[sweep]` table) and print efficiency, tip Mach and noise.
    #[arg(long)]
    pub sweep: bool,
    /// Write blade.csv (chord, twist), blade.json (3D sections for the OML, schema acd-prop-blade/1) and map.csv (efficiency map) into this directory.
    #[arg(long)]
    pub out: Option<PathBuf>,
}

pub fn run(a: PropArgs) -> Result<(), String> {
    let text = std::fs::read_to_string(&a.file)
        .map_err(|e| format!("cannot read {}: {e}", a.file.display()))?;
    let f = PropFile::from_toml(&text).map_err(|e| e.to_string())?;
    let dir = a.file.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let polar = f
        .polar(|p| std::fs::read_to_string(dir.join(p)))
        .map_err(|e| e.to_string())?;
    if a.sweep {
        let rows = acd_prop::sweep::sweep(&f, polar).map_err(|e| e.to_string())?;
        println!(
            "{:>3} {:>7} {:>6} {:>6} {:>7} {:>8} {:>7} note",
            "B", "D m", "rpm", "eta", "tip M", "dB(A)", "Pareto"
        );
        let mut sorted = rows.clone();
        sorted.sort_by(|x, y| y.eta.partial_cmp(&x.eta).unwrap());
        for r in &sorted {
            println!(
                "{:>3} {:>7.2} {:>6.0} {:>6.3} {:>7.2} {:>8.1} {:>7} {}",
                r.n_blades,
                r.diameter_m,
                r.rpm,
                r.eta,
                r.tip_mach,
                r.level_dba,
                if r.pareto { "*" } else { "" },
                r.note
            );
        }
        if let Some(out) = &a.out {
            std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
            let mut c = String::from(
                "blades,diameter_m,rpm,eta,thrust_n,power_w,tip_mach,level_dba,feasible,pareto\n",
            );
            for r in &rows {
                c += &format!(
                    "{},{},{},{:.4},{:.1},{:.1},{:.3},{:.2},{},{}\n",
                    r.n_blades,
                    r.diameter_m,
                    r.rpm,
                    r.eta,
                    r.thrust,
                    r.power,
                    r.tip_mach,
                    r.level_dba,
                    r.feasible,
                    r.pareto
                );
            }
            std::fs::write(out.join("sweep.csv"), c).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let r = analyze(&f, polar).map_err(|e| e.to_string())?;
    if let Some(out) = &a.out {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
        let mut b = String::from("r_m,chord_m,beta_deg,t_c\n");
        for s in &r.design.propeller.blade.stations {
            b += &format!("{:.5},{:.5},{:.3},{:.3}\n", s.r, s.chord, s.beta_deg, s.t_c);
        }
        std::fs::write(out.join("blade.csv"), b).map_err(|e| e.to_string())?;
        let info = serde_json::json!({ "record": r.record, "warnings": r.warnings });
        std::fs::write(
            out.join("run_info.json"),
            serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let ex = acd_prop::export::blade_export(&r.design.propeller);
        std::fs::write(
            out.join("blade.json"),
            serde_json::to_string_pretty(&ex).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let mut m = String::from("J,pitch_offset_deg,beta75_deg,CT,CP,eta\n");
        for p in &r.map {
            m += &format!(
                "{:.3},{:.2},{:.2},{:.5},{:.5},{:.4}\n",
                p.j, p.pitch_offset_deg, p.beta_75_deg, p.ct, p.cp, p.eta
            );
        }
        std::fs::write(out.join("map.csv"), m).map_err(|e| e.to_string())?;
        let fmt = |c: &[[f64; 2]]| {
            c.iter()
                .map(|p| format!("[{}, {}]", p[0], p[1]))
                .collect::<Vec<_>>()
                .join(", ")
        };
        std::fs::write(
            out.join("eta_curve.toml"),
            format!(
                "# Paste one line under [propulsion] of a propeller project.\n# Fixed pitch:\neta_curve = [{}]\n# Constant speed (variable pitch):\n# eta_curve = [{}]\n",
                fmt(&r.eta_fixed),
                fmt(&r.eta_constant_speed)
            ),
        )
        .map_err(|e| e.to_string())?;
    }
    if a.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    let d = &r.design;
    let bl = &d.propeller.blade;
    println!(
        "Design: {} blades, D = {:.3} m, solidity {:.3}, activity factor {:.0}, beta(0.75R) = {:.1} deg, zeta = {:.3}",
        bl.n_blades, bl.diameter(), bl.solidity(), bl.activity_factor(), bl.beta_75_deg(), d.zeta
    );
    println!(
        "{:<10} {:>7} {:>7} {:>8} {:>8} {:>8} {:>6} {:>6} {:>6}",
        "point", "V m/s", "rpm", "T N", "P kW", "CT", "CP", "J", "eta"
    );
    for p in &r.points {
        let q = &p.perf;
        println!(
            "{:<10} {:>7.1} {:>7.0} {:>8.0} {:>8.1} {:>8.4} {:>6.4} {:>6.3} {:>6.3}",
            p.name,
            p.speed,
            p.rpm,
            q.thrust,
            q.power / 1e3,
            q.ct,
            q.cp,
            q.j,
            q.eta
        );
    }
    let n = &r.noise;
    println!(
        "Noise at '{}', {:.0} m arc: tonal OASPL(90 deg) {:.1} dB, {:.1} dB(A); BPF {:.0} Hz",
        n.point, n.distance_m, n.tonal_90.oaspl, n.tonal_90.oaspl_a, n.tonal_90.bpf_hz
    );
    if let Some(l) = n.flyover_la_max {
        println!(
            "Flyover LAmax {:.1} dB(A), SEL {:.1} dB",
            l,
            n.flyover_sel.unwrap_or(0.0)
        );
    }
    for c in &n.compliance {
        println!(
            "  {}: limit {:.1} dB(A), margin {:+.1} dB -> {}",
            c.rule,
            c.limit,
            c.margin,
            if c.pass { "pass" } else { "FAIL" }
        );
    }
    for w in &r.warnings {
        println!("Warning: {w}");
    }
    println!("Run record: {}", r.record.lines().join(" | "));
    Ok(())
}

#[derive(Args)]
pub struct PolarsArgs {
    /// NACA 4- or 5-digit section, for example 4412.
    #[arg(long, default_value = "4412")]
    pub naca: String,
    /// Airfoil coordinates (Selig or Lednicer .dat) instead of a NACA section, for example the
    /// UIUC database's clarky.dat.
    #[arg(long)]
    pub dat: Option<PathBuf>,
    /// Reynolds numbers to run, comma separated (blade sections run 5e4 to 1e6).
    #[arg(long, value_delimiter = ',', default_value = "6e4,1.5e5,3e5,6e5,1.2e6")]
    pub re: Vec<f64>,
    /// Mach number held in every run (XFOIL is subsonic; the BEMT applies compressibility itself).
    #[arg(long, default_value_t = 0.0)]
    pub mach: f64,
    /// Transition amplification exponent (9 clean, 5 to 7 for a rough or noisy environment).
    #[arg(long, default_value_t = 9.0)]
    pub ncrit: f64,
    /// Angle-of-attack sweep in degrees: start, end, step.
    #[arg(long, value_delimiter = ',', default_values_t = [-6.0, 16.0, 0.5])]
    pub alpha: Vec<f64>,
    /// XFOIL executable (default: `xfoil` on the PATH).
    #[arg(long, default_value = "xfoil")]
    pub xfoil: String,
    /// Directory for the polar_re*.txt files and the [airfoil] snippet.
    #[arg(long, default_value = "polars")]
    pub out: PathBuf,
}

/// `acd prop-polars`: run XFOIL at several Reynolds numbers and write the files `[airfoil]
/// polar_files` reads.
pub fn run_polars(a: PolarsArgs) -> Result<(), String> {
    if a.alpha.len() != 3 || a.alpha[1] <= a.alpha[0] || a.alpha[2] <= 0.0 {
        return Err("--alpha needs start,end,step with end > start and step > 0".into());
    }
    if a.re.is_empty() || a.re.iter().any(|r| !(1.0e4..=1.0e8).contains(r)) {
        return Err("--re needs Reynolds numbers between 1e4 and 1e8".into());
    }
    std::fs::create_dir_all(&a.out).map_err(|e| e.to_string())?;
    if let Some(d) = &a.dat {
        let text =
            std::fs::read_to_string(d).map_err(|e| format!("cannot read {}: {e}", d.display()))?;
        std::fs::write(a.out.join("airfoil.dat"), to_selig(&text)?).map_err(|e| e.to_string())?;
    }
    let mut files = vec![];
    // The designation goes into the XFOIL command script: digits only (NACA 4, 5 or 6-digit).
    if a.dat.is_none() && !a.naca.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("--naca must be digits only, got {:?}", a.naca));
    }
    for re in &a.re {
        let name = format!("polar_re{:.0}.txt", re);
        let path = a.out.join(&name);
        let _ = std::fs::remove_file(&path);
        let mut s = String::from("PLOP\nG F\n\n");
        match &a.dat {
            Some(_) => s += "LOAD airfoil.dat\n\nPANE\nOPER\n",
            None => s += &format!("NACA {}\nPANE\nOPER\n", a.naca),
        }
        s += &format!("VISC {:.0}\n", re);
        if a.mach > 0.0 {
            s += &format!("MACH {:.4}\n", a.mach.min(0.7));
        }
        s += &format!("VPAR\nN {}\n\nITER 200\nPACC\n{}\n\n", a.ncrit, name);
        // Start at alpha = 0 and march outward so the boundary layer solution converges.
        s += &format!("ASEQ 0 {} {}\n", a.alpha[1], a.alpha[2]);
        s += "INIT\n";
        s += &format!("ASEQ 0 {} {}\n", a.alpha[0], -a.alpha[2]);
        s += "PACC\n\nQUIT\n";
        // XFOIL can hang on a case that will not converge: run it with a time limit.
        let spec = acd_tools::runner::RunSpec {
            program: a.xfoil.clone().into(),
            args: vec![],
            cwd: a.out.clone(),
            stdin: Some(s),
            timeout: std::time::Duration::from_secs(180),
            env: vec![],
        };
        let out = acd_tools::runner::run_process(
            &spec,
            &std::sync::atomic::AtomicBool::new(false),
            |_, _| {},
        )
        .map_err(|e| {
            format!(
                "cannot run {}: {e} (install XFOIL or pass --xfoil)",
                a.xfoil
            )
        })?;
        if out.ending == acd_tools::runner::Ending::TimedOut {
            return Err(format!(
                "XFOIL did not finish at Re {re:.3e} within 180 s; try --ncrit or a smaller --alpha range"
            ));
        }
        let text = std::fs::read_to_string(&path).map_err(|_| {
            format!("XFOIL wrote no polar at Re {re:.3e}; try --ncrit or a smaller --alpha range")
        })?;
        let p = acd_prop::polar::Polar::from_xfoil_text(&text)
            .map_err(|e| format!("Re {re:.3e}: {e}"))?;
        if let acd_prop::polar::Polar::Table(t) = &p {
            let cl_max = t.cl.iter().cloned().fold(f64::MIN, f64::max);
            let cd_min = t.cd.iter().cloned().fold(f64::MAX, f64::min);
            println!(
                "Re {re:>9.3e}: {} converged points, CLmax {cl_max:.2}, CDmin {cd_min:.4}",
                t.cl.len()
            );
        }
        files.push(name);
    }
    let snippet = format!(
        "[airfoil]\npolar_files = [{}]\n",
        files
            .iter()
            .map(|f| format!("\"{f}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    std::fs::write(a.out.join("airfoil.toml"), &snippet).map_err(|e| e.to_string())?;
    println!(
        "\nWrote {} polars to {}. Add to your prop file:\n{snippet}",
        files.len(),
        a.out.display()
    );
    Ok(())
}

/// Coordinates as XFOIL's Selig layout (trailing edge over the top to the leading edge and back
/// along the bottom). Lednicer files (a line with the two point counts, upper then lower surface
/// from the leading edge) are converted; Selig files pass through.
fn to_selig(text: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let nums = |l: &str| -> Vec<f64> {
        l.split_whitespace()
            .filter_map(|t| t.parse().ok())
            .collect()
    };
    let name = lines.first().copied().unwrap_or("airfoil").trim();
    let counts = lines.get(1).map(|l| nums(l)).unwrap_or_default();
    if counts.len() == 2 && counts[0] >= 3.0 && counts[1] >= 3.0 {
        let (nu, nl) = (counts[0] as usize, counts[1] as usize);
        let pts: Vec<Vec<f64>> = lines[2..]
            .iter()
            .map(|l| nums(l))
            .filter(|v| v.len() == 2)
            .collect();
        if pts.len() != nu + nl {
            return Err(format!(
                "Lednicer file lists {} points, expected {}",
                pts.len(),
                nu + nl
            ));
        }
        let mut out = format!("{name}\n");
        for p in pts[..nu].iter().rev().chain(pts[nu..].iter().skip(1)) {
            out += &format!("{:.7} {:.7}\n", p[0], p[1]);
        }
        return Ok(out);
    }
    Ok(text.to_string())
}
