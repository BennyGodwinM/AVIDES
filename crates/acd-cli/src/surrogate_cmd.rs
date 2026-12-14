//! `acd surrogate fit|predict`: surrogate models (RBF, Kriging) of a CSV run table, for example
//! the output of a CFD or FEA design of experiments from the Tools tab.

use acd_opt::surrogate::{
    cross_validate, in_training_range, metrics, KrigingOptions, Model, ModelSpec, RbfKernel,
    RbfOptions,
};
use clap::{Args, Subcommand, ValueEnum};
use std::fmt::Write as _;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, ValueEnum)]
pub enum ModelArg {
    Rbf,
    Kriging,
}

#[derive(Args)]
pub struct Common {
    /// Training table (CSV with a header row).
    pub csv: PathBuf,
    /// Comma-separated input column names.
    #[arg(long, value_delimiter = ',', required = true)]
    pub inputs: Vec<String>,
    /// Output column name to model.
    #[arg(long)]
    pub output: String,
    /// Model type.
    #[arg(long, value_enum, default_value = "kriging")]
    pub model: ModelArg,
    /// RBF only: ridge added to the kernel matrix (0 interpolates exactly; raise it for noisy data).
    #[arg(long, default_value_t = 0.0)]
    pub ridge: f64,
    /// Kriging only: relative nugget (noise fraction of the variance).
    #[arg(long, default_value_t = 1e-8)]
    pub nugget: f64,
}

#[derive(Subcommand)]
pub enum SurrogateCmd {
    /// Fit a surrogate to a run table and report its trust (training fit, optional cross-validation).
    Fit {
        #[command(flatten)]
        c: Common,
        /// Cross-validate: leave-one-out, or k-fold with --folds.
        #[arg(long)]
        cv: bool,
        /// Number of folds for --cv (default: leave-one-out).
        #[arg(long)]
        folds: Option<usize>,
        /// Write the cross-validation predictions to this CSV.
        #[arg(long)]
        cv_out: Option<PathBuf>,
    },
    /// Fit the surrogate and evaluate it at the points of another CSV (same input columns).
    Predict {
        #[command(flatten)]
        c: Common,
        /// CSV of points to evaluate.
        #[arg(long)]
        at: PathBuf,
        /// Write the predictions here (default: standard output).
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

fn spec(c: &Common) -> ModelSpec {
    match c.model {
        ModelArg::Rbf => ModelSpec::Rbf(RbfOptions {
            kernel: RbfKernel::Cubic,
            poly_degree: 1,
            ridge: c.ridge,
        }),
        ModelArg::Kriging => ModelSpec::Kriging(KrigingOptions {
            nugget: c.nugget,
            ..Default::default()
        }),
    }
}

/// Parse one CSV line (comma separated, optional double quotes, no embedded newlines).
fn split_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut quoted) = (String::new(), false);
    for ch in line.chars() {
        match ch {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(ch),
        }
    }
    out.push(cur.trim().to_string());
    out
}

struct Table {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn read_table(path: &Path) -> Result<Table, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut lines = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let header = split_line(lines.next().ok_or("empty CSV")?);
    Ok(Table {
        header,
        rows: lines.map(split_line).collect(),
    })
}

fn col(t: &Table, name: &str, path: &Path) -> Result<usize, String> {
    t.header.iter().position(|h| h == name).ok_or_else(|| {
        format!(
            "{}: no column '{name}' (columns: {})",
            path.display(),
            t.header.join(", ")
        )
    })
}

fn numbers(t: &Table, cols: &[usize], path: &Path) -> Result<Vec<Vec<f64>>, String> {
    t.rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            cols.iter()
                .map(|&c| {
                    r.get(c).and_then(|s| s.parse::<f64>().ok()).ok_or_else(|| {
                        format!(
                            "{}: row {} column '{}' is not a number",
                            path.display(),
                            i + 2,
                            t.header[c]
                        )
                    })
                })
                .collect()
        })
        .collect()
}

fn load_training(c: &Common) -> Result<(Vec<Vec<f64>>, Vec<f64>), String> {
    let t = read_table(&c.csv)?;
    let ic: Vec<usize> = c
        .inputs
        .iter()
        .map(|n| col(&t, n, &c.csv))
        .collect::<Result<_, _>>()?;
    let oc = col(&t, &c.output, &c.csv)?;
    let x = numbers(&t, &ic, &c.csv)?;
    let y: Vec<f64> = numbers(&t, &[oc], &c.csv)?
        .into_iter()
        .map(|r| r[0])
        .collect();
    Ok((x, y))
}

pub fn run(cmd: SurrogateCmd) -> Result<(), String> {
    match cmd {
        SurrogateCmd::Fit {
            c,
            cv,
            folds,
            cv_out,
        } => fit(&c, cv, folds, cv_out),
        SurrogateCmd::Predict { c, at, out } => predict(&c, &at, out),
    }
}

fn fit(c: &Common, cv: bool, folds: Option<usize>, cv_out: Option<PathBuf>) -> Result<(), String> {
    let (x, y) = load_training(c)?;
    let sp = spec(c);
    let m = Model::fit(&x, &y, sp).map_err(|e| e.to_string())?;
    let mut s = String::new();
    let kind = match c.model {
        ModelArg::Rbf => "RBF (cubic, linear tail)",
        ModelArg::Kriging => "Kriging (anisotropic squared exponential)",
    };
    let _ = writeln!(
        s,
        "{kind}: {} points, inputs {}, output {}",
        x.len(),
        c.inputs.join(", "),
        c.output
    );
    if let Model::Kriging(k) = &m {
        let _ = writeln!(s, "length scales (unit cube; small = sensitive input):");
        for (n, l) in c.inputs.iter().zip(k.length_scales()) {
            let _ = writeln!(s, "  {n:<16} {l:.4}");
        }
        let _ = writeln!(s, "log marginal likelihood {:.3}", k.log_likelihood());
    }
    let pred: Vec<f64> = x.iter().map(|p| m.predict(p).0).collect();
    let tr = metrics(&y, &pred);
    let _ = writeln!(
        s,
        "training fit: RMSE {:.6e}  max error {:.6e}  R2 {:.6}",
        tr.rmse, tr.max_error, tr.r2
    );
    if cv {
        let r = cross_validate(&x, &y, sp, folds).map_err(|e| e.to_string())?;
        let label = if r.folds == x.len() {
            "leave-one-out".to_string()
        } else {
            format!("{}-fold", r.folds)
        };
        let _ = writeln!(
            s,
            "{label} cross-validation: RMSE {:.6e}  max error {:.6e}  R2 {:.6}",
            r.metrics.rmse, r.metrics.max_error, r.metrics.r2
        );
        let verdict = if r.metrics.r2 >= 0.9 {
            "trustworthy inside the sampled range"
        } else if r.metrics.r2 >= 0.5 {
            "rough: add points or restrict the range before optimising on it"
        } else {
            "NOT trustworthy: it predicts held-out points barely better than the mean"
        };
        let _ = writeln!(s, "verdict: {verdict}");
        if let Some(p) = cv_out {
            let mut csv = String::from("index,actual,predicted,error\n");
            for (i, (a, b)) in y.iter().zip(&r.predictions).enumerate() {
                let _ = writeln!(csv, "{},{a},{b},{}", i + 1, b - a);
            }
            fs::write(&p, csv).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
        }
    }
    print!("{s}");
    Ok(())
}

fn predict(c: &Common, at: &Path, out: Option<PathBuf>) -> Result<(), String> {
    let (x, y) = load_training(c)?;
    let m = Model::fit(&x, &y, spec(c)).map_err(|e| e.to_string())?;
    let t = read_table(at)?;
    let ic: Vec<usize> = c
        .inputs
        .iter()
        .map(|n| col(&t, n, at))
        .collect::<Result<_, _>>()?;
    let pts = numbers(&t, &ic, at)?;
    let kriging = matches!(c.model, ModelArg::Kriging);
    let mut csv = c.inputs.join(",");
    let _ = write!(csv, ",{}", c.output);
    if kriging {
        let _ = write!(csv, ",{}_std", c.output);
    }
    csv.push_str(",in_range\n");
    let mut outside = 0;
    for p in &pts {
        let (v, var) = m.predict(p);
        let ok = in_training_range(&x, p);
        outside += usize::from(!ok);
        let vals: Vec<String> = p.iter().map(|v| v.to_string()).collect();
        let _ = write!(csv, "{},{v}", vals.join(","));
        if let Some(var) = var {
            let _ = write!(csv, ",{}", var.sqrt());
        }
        let _ = writeln!(csv, ",{}", if ok { "yes" } else { "no" });
    }
    if outside > 0 {
        eprintln!(
            "warning: {outside} of {} points lie outside the training range; the surrogate extrapolates there",
            pts.len()
        );
    }
    match out {
        Some(p) => fs::write(&p, csv).map_err(|e| format!("cannot write {}: {e}", p.display())),
        None => {
            print!("{csv}");
            Ok(())
        }
    }
}
