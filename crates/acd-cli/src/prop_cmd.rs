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
    let r = analyze(&f, polar).map_err(|e| e.to_string())?;
    if let Some(out) = &a.out {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
        let mut b = String::from("r_m,chord_m,beta_deg,t_c\n");
        for s in &r.design.propeller.blade.stations {
            b += &format!("{:.5},{:.5},{:.3},{:.3}\n", s.r, s.chord, s.beta_deg, s.t_c);
        }
        std::fs::write(out.join("blade.csv"), b).map_err(|e| e.to_string())?;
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
    Ok(())
}
