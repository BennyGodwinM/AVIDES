//! `acd snapshot ...` and `acd diff`: design versioning from the command line.

use acd_core::units::UnitSystem;
use acd_core::Project;
use acd_versions::baseline;
use acd_versions::result::{format_delta, format_metric};
use acd_versions::store::{split_ref, Snapshot, Store};
use acd_versions::{attribute, compare, markdown, summarize, Comparison, ResultSummary};
use clap::{Args, Subcommand, ValueEnum};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, ValueEnum)]
pub enum Units {
    Si,
    Imperial,
}

fn sys(u: Option<Units>, fallback: UnitSystem) -> UnitSystem {
    match u {
        Some(Units::Si) => UnitSystem::Si,
        Some(Units::Imperial) => UnitSystem::Imperial,
        None => fallback,
    }
}

#[derive(Args)]
pub struct SnapshotArgs {
    #[command(subcommand)]
    cmd: SnapCmd,
}

#[derive(Subcommand)]
enum SnapCmd {
    /// Save the project file as a named snapshot in `<project>.acd-snapshots/`.
    Save {
        project: PathBuf,
        /// Snapshot name (default v1, v2, ...).
        #[arg(long)]
        name: Option<String>,
        /// Free-text note (why this version matters).
        #[arg(long, default_value = "")]
        note: String,
        /// Also tag the snapshot (a tag names one snapshot, like a git tag).
        #[arg(long)]
        tag: Option<String>,
    },
    /// Save the project file as a baseline: a snapshot that cannot be changed or deleted.
    Baseline {
        project: PathBuf,
        #[arg(long)]
        name: String,
        /// Review gate, for example SRR, SFR, PDR or CDR.
        #[arg(long)]
        gate: String,
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Check the hash of every baseline; exits non-zero when one was changed.
    Verify { project: PathBuf },
    /// Difference report between two baselines (Markdown): inputs, results and requirement status.
    Report {
        project: PathBuf,
        a: String,
        b: String,
        /// Write to this file instead of the terminal.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, value_enum)]
        units: Option<Units>,
    },
    /// List the snapshots, newest first, with their lineage and headline result.
    List {
        project: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Show one snapshot (id, name, tag or `latest`/`head`): note, lineage and result.
    Show {
        project: PathBuf,
        snapshot: String,
        /// Print the stored project TOML as well.
        #[arg(long)]
        toml: bool,
        #[arg(long)]
        json: bool,
    },
    /// Write a snapshot back over the project file. Unsaved work in the file is kept as an
    /// automatic snapshot first, so nothing is lost.
    Restore { project: PathBuf, snapshot: String },
    /// Delete a snapshot; its children are re-attached to its parent.
    Delete { project: PathBuf, snapshot: String },
    /// Rename a snapshot.
    Rename {
        project: PathBuf,
        snapshot: String,
        new_name: String,
    },
    /// Tag a snapshot, or remove the tag with --remove.
    Tag {
        project: PathBuf,
        snapshot: String,
        tag: String,
        #[arg(long)]
        remove: bool,
    },
    /// Re-solve a snapshot and refresh its stored result (after an engine or method change).
    Resolve { project: PathBuf, snapshot: String },
}

#[derive(Args)]
pub struct DiffArgs {
    /// `a.toml`, or `project.toml@name` for a snapshot (id, name, tag, `latest`, `head`).
    a: String,
    /// Second side, same syntax. Default: the current project file of A.
    b: Option<String>,
    /// Machine-readable output (comparison plus attribution with --why).
    #[arg(long)]
    json: bool,
    /// Markdown report (headings and tables), reusable in reports.
    #[arg(long)]
    markdown: bool,
    /// Attribute the result change to the changed inputs (replays each change; takes a moment).
    #[arg(long)]
    why: bool,
    /// Re-solve both sides instead of using the result stored in a snapshot.
    #[arg(long)]
    resolve: bool,
    #[arg(long, value_enum)]
    units: Option<Units>,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn read_project(path: &Path) -> Result<(String, Project), String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let p = Project::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((text, p))
}

fn when(s: &Snapshot) -> String {
    acd_versions::time::format_utc(s.created)
}

fn headline(s: &Snapshot) -> String {
    match s.summary.as_ref().and_then(|m| m.objective.map(|o| (m, o))) {
        Some((m, o)) => format!(
            "{} {}",
            m.objective_label,
            format_metric(
                acd_versions::result::MetricKind::Mass,
                o,
                UnitSystem::Si,
                false
            )
        ),
        None => "infeasible or not solved".into(),
    }
}

pub fn run_snapshot(a: SnapshotArgs) -> Result<(), String> {
    match a.cmd {
        SnapCmd::Save {
            project,
            name,
            note,
            tag,
        } => {
            let (text, _) = read_project(&project)?;
            let st = Store::for_project(&project);
            let mut s = st.save(&text, name.as_deref(), &note).map_err(err)?;
            if let Some(t) = tag {
                s = st.tag(&s.id, &t).map_err(err)?;
            }
            println!(
                "saved {} \"{}\" ({}) in {}",
                s.id,
                s.name,
                headline(&s),
                st.dir().display()
            );
            Ok(())
        }
        SnapCmd::Baseline {
            project,
            name,
            gate,
            note,
        } => {
            let (text, _) = read_project(&project)?;
            let s = Store::for_project(&project)
                .baseline(&text, &name, &gate, &note)
                .map_err(err)?;
            let b = s.baseline.as_ref().expect("just made");
            println!(
                "baseline {} \"{}\" ({}) locked, sha256 {}",
                s.id, s.name, b.gate, b.sha256
            );
            Ok(())
        }
        SnapCmd::Verify { project } => {
            let st = Store::for_project(&project);
            let all = st.list().map_err(err)?;
            let base = st.baselines().map_err(err)?;
            if base.is_empty() {
                println!("no baselines");
            }
            let mut bad = 0;
            for s in &base {
                match baseline::verify(s, &all) {
                    Ok(()) => println!("{} \"{}\": verified", s.id, s.name),
                    Err(e) => {
                        bad += 1;
                        println!("{} \"{}\": FAILED, {e}", s.id, s.name);
                    }
                }
            }
            if bad == 0 {
                Ok(())
            } else {
                Err(format!("{bad} baseline(s) failed the check"))
            }
        }
        SnapCmd::Report {
            project,
            a,
            b,
            out,
            units,
        } => {
            let st = Store::for_project(&project);
            let all = st.list().map_err(err)?;
            let (a, b) = (st.get(&a).map_err(err)?, st.get(&b).map_err(err)?);
            for s in [&a, &b] {
                if s.baseline.is_none() {
                    return Err(format!("'{}' is not a baseline", s.name));
                }
            }
            let u = sys(units, b.project().map_err(err)?.units);
            let text = baseline::report(&a, &b, &all, u).map_err(err)?;
            match out {
                Some(f) => {
                    fs::write(&f, text).map_err(|e| format!("{}: {e}", f.display()))?;
                    println!("wrote {}", f.display());
                }
                None => print!("{text}"),
            }
            Ok(())
        }
        SnapCmd::List { project, json } => {
            let st = Store::for_project(&project);
            let all = st.list().map_err(err)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&all).map_err(err)?);
                return Ok(());
            }
            if all.is_empty() {
                println!(
                    "no snapshots yet; `acd snapshot save {}` creates one",
                    project.display()
                );
                return Ok(());
            }
            let head = st.head();
            for row in st.lineage().map_err(err)? {
                let s = &all[row.index];
                let graph: String = (0..=row.lane)
                    .map(|l| if l == row.lane { '*' } else { '|' })
                    .collect::<Vec<_>>()
                    .iter()
                    .flat_map(|c| [*c, ' '])
                    .collect();
                let locked = s
                    .baseline
                    .as_ref()
                    .map_or(String::new(), |b| format!("  [baseline {}]", b.gate));
                println!(
                    "{graph}{} {:<22} {}{}{}{locked}  {}{}",
                    s.id,
                    s.name,
                    when(s),
                    if head.as_deref() == Some(&s.id) {
                        "  <- head"
                    } else {
                        ""
                    },
                    if s.tags.is_empty() {
                        String::new()
                    } else {
                        format!("  [{}]", s.tags.join(", "))
                    },
                    headline(s),
                    s.parent
                        .as_ref()
                        .map_or(String::new(), |p| format!("  (from {p})")),
                );
            }
            Ok(())
        }
        SnapCmd::Show {
            project,
            snapshot,
            toml,
            json,
        } => {
            let st = Store::for_project(&project);
            let s = st.get(&snapshot).map_err(err)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&s).map_err(err)?);
                return Ok(());
            }
            println!(
                "{} \"{}\"{}",
                s.id,
                s.name,
                s.auto
                    .as_ref()
                    .map_or(String::new(), |r| format!("  (automatic: {r})"))
            );
            println!("saved   {}", when(&s));
            println!("parent  {}", s.parent.as_deref().unwrap_or("(none)"));
            if !s.tags.is_empty() {
                println!("tags    {}", s.tags.join(", "));
            }
            if !s.note.is_empty() {
                println!("note    {}", s.note);
            }
            if let Some(m) = &s.summary {
                print_summary(m);
            }
            if toml {
                println!("\n{}", s.toml);
            }
            Ok(())
        }
        SnapCmd::Restore { project, snapshot } => {
            let st = Store::for_project(&project);
            let s = st.restore_to_file(&snapshot, &project).map_err(err)?;
            println!(
                "restored {} \"{}\" into {}",
                s.id,
                s.name,
                project.display()
            );
            if st
                .list()
                .map_err(err)?
                .iter()
                .any(|x| x.is_auto() && x.auto.as_deref() == Some("before restore"))
            {
                println!("unsaved changes in the file were kept as an automatic snapshot (see `acd snapshot list`)");
            }
            Ok(())
        }
        SnapCmd::Delete { project, snapshot } => {
            let st = Store::for_project(&project);
            let s = st.delete(&snapshot).map_err(err)?;
            println!("deleted {} \"{}\"", s.id, s.name);
            Ok(())
        }
        SnapCmd::Rename {
            project,
            snapshot,
            new_name,
        } => {
            let s = Store::for_project(&project)
                .rename(&snapshot, &new_name)
                .map_err(err)?;
            println!("{} is now \"{}\"", s.id, s.name);
            Ok(())
        }
        SnapCmd::Tag {
            project,
            snapshot,
            tag,
            remove,
        } => {
            let st = Store::for_project(&project);
            let s = if remove {
                st.untag(&snapshot, &tag)
            } else {
                st.tag(&snapshot, &tag)
            }
            .map_err(err)?;
            println!("{} \"{}\" tags: [{}]", s.id, s.name, s.tags.join(", "));
            Ok(())
        }
        SnapCmd::Resolve { project, snapshot } => {
            let s = Store::for_project(&project)
                .resummarize(&snapshot)
                .map_err(err)?;
            println!("re-solved {} \"{}\": {}", s.id, s.name, headline(&s));
            Ok(())
        }
    }
}

fn print_summary(m: &ResultSummary) {
    println!("method  {}", m.method);
    match &m.design {
        None => println!("result  infeasible"),
        Some(d) => {
            let kg = |v: f64| format!("{v:.0} kg");
            println!(
                "result  {}: takeoff {}, empty {}, fuel {}; W/S {:.0} N/m2, loading {:.3}",
                m.objective_label,
                kg(d.w0),
                kg(d.empty),
                kg(d.fuel),
                d.ws,
                d.loading
            );
            if !m.active.is_empty() {
                println!("driver  {}", m.active.join(", "));
            }
        }
    }
}

/// One side of a diff: the project, its result and a label.
struct Side {
    label: String,
    project: Project,
    summary: ResultSummary,
}

fn side(spec: &str, resolve: bool) -> Result<Side, String> {
    let (path, r) = split_ref(spec);
    let path = Path::new(path);
    match r {
        Some(r) if !r.eq_ignore_ascii_case("current") => {
            let st = Store::for_project(path);
            let s = st.get(r).map_err(err)?;
            let project = s.project().map_err(err)?;
            let summary = match (&s.summary, resolve) {
                (Some(m), false) => m.clone(),
                _ => summarize(&project),
            };
            Ok(Side {
                label: format!("{}@{}", file_name(path), s.name),
                project,
                summary,
            })
        }
        _ => {
            let (_, project) = read_project(path)?;
            let label = if r.is_some() {
                format!("{} (current)", file_name(path))
            } else {
                file_name(path)
            };
            let summary = summarize(&project);
            Ok(Side {
                label,
                project,
                summary,
            })
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

pub fn run_diff(a: DiffArgs) -> Result<(), String> {
    let sa = side(&a.a, a.resolve)?;
    let sb = match &a.b {
        Some(b) => side(b, a.resolve)?,
        None => {
            // Compare a snapshot with the current working file.
            let (path, r) = split_ref(&a.a);
            if r.is_none() {
                return Err("give two things to compare, or `project.toml@snapshot` against its current file".into());
            }
            side(&format!("{path}@current"), a.resolve)?
        }
    };
    let c: Comparison = compare(
        &sa.label,
        &sa.project,
        &sa.summary,
        &sb.label,
        &sb.project,
        &sb.summary,
    );
    let units = sys(a.units, sa.project.units);
    let at = a
        .why
        .then(|| attribute(&sa.project, &sb.project, &sa.summary, &sb.summary));
    if a.json {
        let v = serde_json::json!({ "comparison": c, "attribution": at });
        println!("{}", serde_json::to_string_pretty(&v).map_err(err)?);
    } else if a.markdown {
        print!("{}", markdown::render(&c, at.as_ref(), units));
    } else {
        print_text(&c, at.as_ref(), units);
    }
    Ok(())
}

fn print_text(c: &Comparison, at: Option<&acd_versions::Attribution>, sys: UnitSystem) {
    println!("{}  ->  {}", c.a_label, c.b_label);
    if c.params.is_empty() && c.result.is_empty() {
        println!("identical inputs and results");
        return;
    }
    let prop = c.result.propeller;
    for key in ["objective", "w0", "empty", "fuel", "ws", "loading"] {
        let Some(m) = c.result.metric(key) else {
            continue;
        };
        let (Some(x), Some(y), Some(d)) = (m.a, m.b, m.delta) else {
            continue;
        };
        println!(
            "  {:<24} {:>12} -> {:<12} {:>12} {:>8}",
            m.label,
            format_metric(m.kind, x, sys, prop),
            format_metric(m.kind, y, sys, prop),
            format_delta(m.kind, d, sys, prop),
            m.pct.map_or("-".into(), |p| format!("{p:+.1}%")),
        );
    }
    for d in &c.result.drivers {
        println!(
            "  driver: {} {}",
            d.name,
            if d.now_active {
                "now binds"
            } else {
                "no longer binds"
            }
        );
    }
    println!("\n{} input change(s)", c.params.changes.len());
    for ch in &c.params.changes {
        println!(
            "  {:<44} {} -> {}",
            ch.label(),
            ch.old_text(sys),
            ch.new_text(sys)
        );
    }
    if let Some(at) = at {
        if let Some(n) = &at.note {
            println!("\n{n}");
        } else if let Some(m) = at.metric("objective") {
            println!("\nwhat caused the change in {}:", m.label.to_lowercase());
            for k in m.sorted() {
                let v = k
                    .value
                    .map_or("infeasible".into(), |v| format_delta(m.kind, v, sys, prop));
                println!("  {:<44} {v}", k.label);
            }
            println!(
                "  {:<44} {}",
                "(interaction between inputs)",
                format_delta(m.kind, m.residual, sys, prop)
            );
        }
    }
}
