//! `acd vlm`: native vortex-lattice screening of a wing and optional horizontal tail.
use acd_vlm::{lateral, solve, stability, to_vtk, Condition, Surface};
use clap::Args;

#[derive(Args)]
#[command(
    about = "Vortex-lattice screening: lift slope, induced drag, span efficiency, neutral point and static margin of a wing (+ tail)",
    long_about = "Native vortex-lattice method (horseshoe vortices, Trefftz-plane induced drag).\n\n\
Flat panels, incompressible, no fuselage and no viscous drag: a design-level screening of the\n\
lifting surfaces. Frame: x aft from the wing root leading edge. Use AVL (`acd tools run avl`) for\n\
detail. The neutral point and static margin are about the given --xcg."
)]
pub struct VlmArgs {
    /// Wing span (m).
    #[arg(long)]
    pub span: f64,
    /// Wing root chord (m).
    #[arg(long)]
    pub root_chord: f64,
    /// Taper ratio (tip/root chord).
    #[arg(long, default_value_t = 1.0)]
    pub taper: f64,
    /// Leading-edge sweep (deg).
    #[arg(long, allow_negative_numbers = true, default_value_t = 0.0)]
    pub sweep_le: f64,
    /// Dihedral (deg).
    #[arg(long, allow_negative_numbers = true, default_value_t = 0.0)]
    pub dihedral: f64,
    /// Tip twist, washout negative (deg).
    #[arg(long, allow_negative_numbers = true, default_value_t = 0.0)]
    pub twist: f64,
    /// Horizontal tail span (m); omit for wing only.
    #[arg(long)]
    pub tail_span: Option<f64>,
    /// Tail root chord (m).
    #[arg(long, default_value_t = 0.5)]
    pub tail_chord: f64,
    /// Tail taper ratio.
    #[arg(long, default_value_t = 0.6)]
    pub tail_taper: f64,
    /// Tail leading-edge x of the root (m, aft of the wing root leading edge).
    #[arg(long, default_value_t = 4.0)]
    pub tail_x: f64,
    /// Tail incidence relative to the wing (deg).
    #[arg(long, allow_negative_numbers = true, default_value_t = 0.0)]
    pub tail_incidence: f64,
    /// Vertical fin height (m); omit for no fin. Adds the lateral-directional derivatives of the fin.
    #[arg(long)]
    pub fin_height: Option<f64>,
    /// Fin root chord (m).
    #[arg(long, default_value_t = 0.8)]
    pub fin_chord: f64,
    /// Fin taper ratio.
    #[arg(long, default_value_t = 0.6)]
    pub fin_taper: f64,
    /// Fin leading-edge sweep (deg).
    #[arg(long, default_value_t = 25.0)]
    pub fin_sweep: f64,
    /// Fin root leading-edge x (m, aft of the wing root leading edge).
    #[arg(long, default_value_t = 4.0)]
    pub fin_x: f64,
    /// Centre of gravity x (m, aft of the wing root leading edge); default 25 % of the wing MAC.
    #[arg(long)]
    pub xcg: Option<f64>,
    /// Angle of attack (deg).
    #[arg(long, allow_negative_numbers = true, default_value_t = 2.0)]
    pub alpha: f64,
    /// Write the lattice with panel circulation and pressure jump as a legacy VTK file (ParaView, VisIt).
    #[arg(long)]
    pub vtk: Option<std::path::PathBuf>,
    /// Chordwise panels per surface.
    #[arg(long, default_value_t = 6)]
    pub n_chord: usize,
    /// Spanwise panels per half surface.
    #[arg(long, default_value_t = 20)]
    pub n_span: usize,
}

pub fn run(a: VlmArgs) -> Result<(), String> {
    if !(a.span > 0.0 && a.root_chord > 0.0 && a.taper > 0.0) {
        return Err("span, root chord and taper must be positive".into());
    }
    let mut wing = Surface::trapezoid(
        "wing",
        a.span,
        a.root_chord,
        a.root_chord * a.taper,
        a.sweep_le,
        a.dihedral,
        a.twist,
        0.0,
        0.0,
    );
    wing.n_chord = a.n_chord;
    wing.n_span = a.n_span;
    let (mac, mac_le) = wing.mac();
    let mut surfs = vec![wing.clone()];
    if let Some(ts) = a.tail_span {
        if !(ts > 0.0 && a.tail_chord > 0.0 && a.tail_taper > 0.0) {
            return Err("tail dimensions must be positive".into());
        }
        let mut t = Surface::trapezoid(
            "tail",
            ts,
            a.tail_chord,
            a.tail_chord * a.tail_taper,
            0.0,
            0.0,
            0.0,
            a.tail_x,
            0.0,
        );
        for s in &mut t.sections {
            s.twist_deg += a.tail_incidence;
        }
        t.n_chord = a.n_chord.min(4);
        t.n_span = (a.n_span / 2).max(4);
        surfs.push(t);
    }
    if let Some(h) = a.fin_height {
        if h <= 0.0 || a.fin_chord <= 0.0 || a.fin_taper <= 0.0 {
            return Err("fin dimensions must be positive".into());
        }
        let mut f = Surface::fin(
            "fin",
            h,
            a.fin_chord,
            a.fin_chord * a.fin_taper,
            a.fin_sweep,
            a.fin_x,
            0.0,
        );
        f.n_chord = a.n_chord.min(4);
        f.n_span = (a.n_span / 2).max(6);
        surfs.push(f);
    }
    let xcg = a.xcg.unwrap_or(mac_le + 0.25 * mac);
    let cond = Condition {
        alpha_deg: a.alpha,
        sref: wing.area(),
        cref: mac,
        bref: a.span,
        xref: [xcg, 0.0, 0.0],
    };
    let r = solve(&surfs, &cond).map_err(|e| e.to_string())?;
    let s = stability(&surfs, &cond).map_err(|e| e.to_string())?;
    println!(
        "Vortex-lattice screening ({} panels), alpha = {} deg",
        r.panels, a.alpha
    );
    println!(
        "  S_ref {:.3} m2   b {:.3} m   AR {:.2}   MAC {:.3} m (LE x {:.3})   x_cg {:.3}",
        cond.sref,
        a.span,
        a.span * a.span / cond.sref,
        mac,
        mac_le,
        xcg
    );
    println!(
        "  CL {:.4}   CDi {:.5}   Cm {:+.4}   e {:.3}",
        r.cl, r.cdi, r.cm, r.span_efficiency
    );
    for sr in &r.surfaces {
        println!("    {:<5} CL {:.4}  CDi {:.5}", sr.name, sr.cl, sr.cdi);
    }
    println!(
        "  CL_alpha {:.3}/rad   Cm_alpha {:+.3}/rad",
        s.cl_alpha, s.cm_alpha
    );
    println!(
        "  neutral point x {:.3} m ({:.1} % MAC)   static margin {:+.1} % MAC",
        s.x_np,
        100.0 * (s.x_np - mac_le) / mac,
        100.0 * s.static_margin
    );
    if let Some(path) = &a.vtk {
        std::fs::write(path, to_vtk(&r, "AVIDES vortex-lattice screening"))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("  wrote {} ({} panels)", path.display(), r.panels);
    }
    let l = lateral(&surfs, &cond).map_err(|e| e.to_string())?;
    println!(
        "  CY_beta {:+.4}/rad   Cl_beta {:+.4}/rad   Cn_beta {:+.4}/rad   (lifting surfaces only, no fuselage)",
        l.cy_beta, l.cl_beta, l.cn_beta
    );
    Ok(())
}
