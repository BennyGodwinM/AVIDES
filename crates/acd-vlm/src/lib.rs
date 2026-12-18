//! Native vortex-lattice method (VLM) for design-level aerodynamics.
//!
//! Horseshoe-vortex lattice with the bound vortex at the panel quarter chord and the control
//! point at the three-quarter chord (Katz & Plotkin, *Low-Speed Aerodynamics*, 2nd ed.,
//! Sec. 12.4), trailing legs straight along the body x axis tilted by the angle of attack (the AVL convention; no wake roll-up and no wake skew in sideslip, which would give a straight wing a spurious dihedral effect).
//! Lift and moments come from the Kutta-Joukowski force on every bound segment; induced drag
//! comes from the Trefftz plane (Katz & Plotkin Sec. 12.5; Drela, *Flight Vehicle
//! Aerodynamics*, Sec. 6.5), evaluated in the y-z plane, so it assumes moderate angles.
//! Panels are flat (no camber) and the flow is incompressible; apply Prandtl-Glauert to the lift
//! slope for subsonic Mach numbers if needed.
//!
//! Frame: x aft, y starboard, z up (same as AVL). Pitching moment is nose-up positive.
//!
//! This is an independent implementation of the textbook method written from the references
//! above. It is not derived from the source code of any other solver. It has no viscous drag,
//! no fuselage and no stall model: it is a screening tool for lift slope, span efficiency,
//! neutral point and static margin, to be compared with AVL (`acd tools run avl`) for detail.

use std::f64::consts::PI;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VlmError {
    #[error("a surface needs at least two sections")]
    TooFewSections,
    #[error("sections must have increasing y and positive chord")]
    BadSections,
    #[error("panel counts must be at least 1")]
    BadPanels,
    #[error("the linear system is singular (degenerate geometry)")]
    Singular,
}

/// One spanwise station. `y` is the station (>= 0 for a symmetric surface), `xle`/`z` the
/// leading-edge position, `twist_deg` the incidence (nose up positive).
#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub xle: f64,
    pub y: f64,
    pub z: f64,
    pub chord: f64,
    pub twist_deg: f64,
}

/// A lifting surface of piecewise-linear sections, mirrored about y = 0 when `symmetric`.
#[derive(Clone, Debug)]
pub struct Surface {
    pub name: String,
    pub sections: Vec<Section>,
    pub symmetric: bool,
    /// Vertical surface (fin): section `y` is the height above the section `z` (base), and the
    /// surface lies in the plane y = 0. Use with `symmetric = false`.
    pub vertical: bool,
    pub n_chord: usize,
    /// Spanwise panels per half (whole, if not symmetric), cosine-spaced within each segment.
    pub n_span: usize,
}

impl Surface {
    /// Straight-tapered wing with leading-edge sweep, dihedral and linear tip twist.
    #[allow(clippy::too_many_arguments)]
    pub fn trapezoid(
        name: &str,
        span: f64,
        root_chord: f64,
        tip_chord: f64,
        sweep_le_deg: f64,
        dihedral_deg: f64,
        tip_twist_deg: f64,
        xle_root: f64,
        z_root: f64,
    ) -> Self {
        let h = span / 2.0;
        let root = Section {
            xle: xle_root,
            y: 0.0,
            z: z_root,
            chord: root_chord,
            twist_deg: 0.0,
        };
        let tip = Section {
            xle: xle_root + h * sweep_le_deg.to_radians().tan(),
            y: h,
            z: z_root + h * dihedral_deg.to_radians().tan(),
            chord: tip_chord,
            twist_deg: tip_twist_deg,
        };
        Surface {
            name: name.into(),
            sections: vec![root, tip],
            symmetric: true,
            vertical: false,
            n_chord: 6,
            n_span: 16,
        }
    }

    /// Vertical fin on the centreline: `height` above `z_base`, leading-edge sweep, root at `xle_root`.
    pub fn fin(
        name: &str,
        height: f64,
        root_chord: f64,
        tip_chord: f64,
        sweep_le_deg: f64,
        xle_root: f64,
        z_base: f64,
    ) -> Self {
        let root = Section {
            xle: xle_root,
            y: 0.0,
            z: z_base,
            chord: root_chord,
            twist_deg: 0.0,
        };
        let tip = Section {
            xle: xle_root + height * sweep_le_deg.to_radians().tan(),
            y: height,
            z: z_base,
            chord: tip_chord,
            twist_deg: 0.0,
        };
        Surface {
            name: name.into(),
            sections: vec![root, tip],
            symmetric: false,
            vertical: true,
            n_chord: 4,
            n_span: 8,
        }
    }

    /// Planform area (both halves for a symmetric surface).
    pub fn area(&self) -> f64 {
        let half: f64 = self
            .sections
            .windows(2)
            .map(|w| 0.5 * (w[0].chord + w[1].chord) * (w[1].y - w[0].y))
            .sum();
        if self.symmetric {
            2.0 * half
        } else {
            half
        }
    }

    /// Span (tip to tip).
    pub fn span(&self) -> f64 {
        let (a, b) = (self.sections[0].y, self.sections.last().unwrap().y);
        if self.symmetric {
            2.0 * b.abs().max(a.abs())
        } else {
            b - a
        }
    }

    /// Mean aerodynamic chord and the x of its leading edge.
    pub fn mac(&self) -> (f64, f64) {
        let (mut c2, mut xc, mut s) = (0.0, 0.0, 0.0);
        for w in self.sections.windows(2) {
            let (c1, c2e, dy) = (w[0].chord, w[1].chord, w[1].y - w[0].y);
            c2 += dy * (c1 * c1 + c1 * c2e + c2e * c2e) / 3.0;
            // chord-weighted LE position of the segment (linear LE: exact for the c * xle moment)
            xc += dy * (c1 * (2.0 * w[0].xle + w[1].xle) + c2e * (w[0].xle + 2.0 * w[1].xle)) / 6.0;
            s += 0.5 * (c1 + c2e) * dy;
        }
        // MAC = int c^2 / int c; its LE x is the area-weighted mean of the segment LE at the MAC
        // chord, approximated by the area-weighted mean LE (exact for a single trapezoid up to
        // the usual MAC-position formula, error << MAC for design use).
        (c2 / s, xc / s)
    }
}

type V3 = [f64; 3];
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

const CORE: f64 = 1e-12;

/// Velocity at `p` per unit circulation from the finite segment a -> b (Biot-Savart).
fn seg(p: V3, a: V3, b: V3, rc: f64) -> V3 {
    let (r1, r2) = (sub(p, a), sub(p, b));
    let c = cross(r1, r2);
    let r0 = sub(b, a);
    // vortex core: keeps the velocity finite when a control point lies on or near the line
    let c2 = dot(c, c) + rc * rc * dot(r0, r0);
    if c2 < CORE {
        return [0.0; 3];
    }
    let k = dot(r0, sub(mul(r1, 1.0 / norm(r1)), mul(r2, 1.0 / norm(r2)))) / (4.0 * PI * c2);
    mul(c, k)
}

/// Semi-infinite leg from `a` along unit `d`; circulation runs along +d when `outward`.
fn leg(p: V3, a: V3, d: V3, outward: bool, rc: f64) -> V3 {
    let r = sub(p, a);
    let c = cross(d, r);
    let c2 = dot(c, c) + rc * rc;
    if c2 < CORE {
        return [0.0; 3];
    }
    let v = mul(c, (1.0 + dot(r, d) / norm(r)) / (4.0 * PI * c2));
    if outward {
        v
    } else {
        mul(v, -1.0)
    }
}

/// Horseshoe a -> b with trailing legs along `d`; velocity per unit circulation at `p`.
fn horseshoe(p: V3, a: V3, b: V3, d: V3, rc: f64) -> V3 {
    add(
        add(leg(p, a, d, false, rc), seg(p, a, b, rc)),
        leg(p, b, d, true, rc),
    )
}

struct Panel {
    a: V3,
    b: V3,
    cp: V3,
    n: V3,
    surf: usize,
    /// Panel corners: leading edge inboard, leading edge outboard, trailing edge outboard,
    /// trailing edge inboard.
    corners: [V3; 4],
    /// Spanwise strip index (shared by the chordwise panels of one strip).
    strip: usize,
    /// Chordwise length of the panel (m).
    chord_len: f64,
}

/// Per-panel result for plotting and VTK export.
#[derive(Clone, Debug)]
pub struct PanelOut {
    pub surface: usize,
    pub strip: usize,
    /// Corners: leading edge inboard, leading edge outboard, trailing edge outboard, trailing
    /// edge inboard (x aft, y starboard, z up).
    pub corners: [[f64; 3]; 4],
    /// Circulation per unit free-stream speed (m).
    pub gamma: f64,
    /// Pressure coefficient jump across the panel, `dp / q`.
    pub dcp: f64,
}

/// Spanwise strip result: local section lift coefficient.
#[derive(Clone, Debug)]
pub struct StripOut {
    pub surface: usize,
    /// Spanwise station of the strip centre: y for wings, height z for fins.
    pub station: f64,
    /// Local chord (m) and strip width (m).
    pub chord: f64,
    pub width: f64,
    /// Section lift coefficient `cl` (strip lift over q c dy).
    pub cl: f64,
}

fn cosine_stations(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|i| a + (b - a) * 0.5 * (1.0 - (PI * i as f64 / n as f64).cos()))
        .collect()
}

fn build_panels(surfs: &[Surface]) -> Result<Vec<Panel>, VlmError> {
    let mut out = Vec::new();
    let mut n_strips = 0usize;
    for (si, s) in surfs.iter().enumerate() {
        if s.sections.len() < 2 {
            return Err(VlmError::TooFewSections);
        }
        if s.n_chord == 0 || s.n_span == 0 {
            return Err(VlmError::BadPanels);
        }
        if s.sections.windows(2).any(|w| w[1].y <= w[0].y)
            || s.sections.iter().any(|c| c.chord <= 0.0)
        {
            return Err(VlmError::BadSections);
        }
        let nseg = s.sections.len() - 1;
        let ytot = s.sections[nseg].y - s.sections[0].y;
        // panels per segment in proportion to its width, at least one each
        let mut counts: Vec<usize> = s
            .sections
            .windows(2)
            .map(|w| (((w[1].y - w[0].y) / ytot * s.n_span as f64).round() as usize).max(1))
            .collect();
        if counts.is_empty() {
            counts.push(1);
        }
        let mut ys = vec![s.sections[0].y];
        for (w, &n) in s.sections.windows(2).zip(&counts) {
            ys.extend_from_slice(&cosine_stations(w[0].y, w[1].y, n)[1..]);
        }
        let interp = |y: f64| -> (f64, f64, f64, f64) {
            let k = s
                .sections
                .windows(2)
                .position(|w| y <= w[1].y + 1e-12)
                .unwrap_or(nseg - 1);
            let (p, q) = (s.sections[k], s.sections[k + 1]);
            let t = ((y - p.y) / (q.y - p.y)).clamp(0.0, 1.0);
            let l = |u: f64, v: f64| u + t * (v - u);
            (
                l(p.xle, q.xle),
                l(p.z, q.z),
                l(p.chord, q.chord),
                l(p.twist_deg, q.twist_deg).to_radians(),
            )
        };
        let mirrors: &[f64] = if s.symmetric { &[1.0, -1.0] } else { &[1.0] };
        for &m in mirrors {
            let strip_base = n_strips;
            n_strips += ys.len() - 1;
            for (jstrip, jw) in ys.windows(2).enumerate() {
                let (y1, y2) = (jw[0], jw[1]);
                for ic in 0..s.n_chord {
                    let f0 = ic as f64 / s.n_chord as f64;
                    let f1 = (ic + 1) as f64 / s.n_chord as f64;
                    let pt = |y: f64, f: f64| -> V3 {
                        let (xle, z, c, tw) = interp(y);
                        if s.vertical {
                            [xle + f * c * tw.cos(), f * c * tw.sin(), z + y]
                        } else {
                            [xle + f * c * tw.cos(), m * y, z - f * c * tw.sin()]
                        }
                    };
                    let fq = |q: f64| f0 + q * (f1 - f0);
                    let (qa, qb) = (pt(y1, fq(0.25)), pt(y2, fq(0.25)));
                    let cp = mul(add(pt(y1, fq(0.75)), pt(y2, fq(0.75))), 0.5);
                    let mut n = cross(sub(pt(y2, f1), pt(y1, f0)), sub(pt(y2, f0), pt(y1, f1)));
                    if m < 0.0 {
                        n = mul(n, -1.0);
                    }
                    let n = mul(n, (if n[2] < 0.0 { -1.0 } else { 1.0 }) / norm(n));
                    // bound vortex runs toward +y so that positive circulation gives lift
                    let (a, b) = if m > 0.0 { (qa, qb) } else { (qb, qa) };
                    let corners = [pt(y1, f0), pt(y2, f0), pt(y2, f1), pt(y1, f1)];
                    let (_, _, cmid, _) = interp(0.5 * (y1 + y2));
                    out.push(Panel {
                        a,
                        b,
                        cp,
                        n,
                        surf: si,
                        corners,
                        strip: strip_base + jstrip,
                        chord_len: (f1 - f0) * cmid,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Flight condition and reference values.
#[derive(Clone, Copy, Debug)]
pub struct Condition {
    pub alpha_deg: f64,
    pub sref: f64,
    pub cref: f64,
    pub bref: f64,
    /// Moment reference point (x, y, z), usually the CG.
    pub xref: [f64; 3],
}

#[derive(Clone, Debug, Default)]
pub struct SurfaceResult {
    pub name: String,
    pub cl: f64,
    pub cdi: f64,
}

#[derive(Clone, Debug, Default)]
pub struct VlmResult {
    pub cl: f64,
    pub cdi: f64,
    /// Pitching moment about `xref`, nose-up positive.
    pub cm: f64,
    /// Side force coefficient (positive toward starboard).
    pub cy: f64,
    /// Rolling moment coefficient about the x axis through `xref` (right wing down positive).
    pub cl_roll: f64,
    /// Yawing moment coefficient (nose right positive).
    pub cn: f64,
    pub surfaces: Vec<SurfaceResult>,
    /// Span efficiency e = CL^2 / (pi AR CDi) with AR = bref^2 / sref.
    pub span_efficiency: f64,
    pub panels: usize,
    /// Panel circulation and pressure jump (for plots and VTK export).
    pub detail: Vec<PanelOut>,
    /// Spanwise section lift coefficients.
    pub strips: Vec<StripOut>,
}

/// Solve the lattice for the given surfaces and condition.
pub fn solve(surfs: &[Surface], cond: &Condition) -> Result<VlmResult, VlmError> {
    solve_beta(surfs, cond, 0.0)
}

/// As [`solve`] with a sideslip angle `beta_deg` (positive: wind from starboard, nose left of the
/// relative wind). The side force and the rolling and yawing moments are in the usual aircraft
/// sense (rolling moment right-wing-down positive, yawing moment nose-right positive).
pub fn solve_beta(
    surfs: &[Surface],
    cond: &Condition,
    beta_deg: f64,
) -> Result<VlmResult, VlmError> {
    let panels = build_panels(surfs)?;
    let n = panels.len();
    let al = cond.alpha_deg.to_radians();
    let be = beta_deg.to_radians();
    let vinf: V3 = [al.cos() * be.cos(), -be.sin(), al.sin() * be.cos()];
    let vleg: V3 = [al.cos(), 0.0, al.sin()];
    // core radius: a tenth of the smallest panel chord
    let core = 0.1
        * panels
            .iter()
            .map(|p| p.chord_len)
            .fold(f64::INFINITY, f64::min);
    let mut a = vec![0.0; n * n];
    let mut rhs = vec![0.0; n];
    for i in 0..n {
        for j in 0..n {
            a[i * n + j] = dot(
                horseshoe(panels[i].cp, panels[j].a, panels[j].b, vleg, core),
                panels[i].n,
            );
        }
        rhs[i] = -dot(vinf, panels[i].n);
    }
    let g = gauss(&mut a, &mut rhs, n)?;

    let lift_dir: V3 = [-al.sin(), 0.0, al.cos()];
    // Vortex core for the Trefftz wash: legs of different surfaces can land almost on top of a
    // segment midpoint, which would make the point-vortex wash (and the drag) jump with the grid.
    // The core is a fraction of the smallest panel width; it only softens near-coincident legs.
    let min_dy = panels
        .iter()
        .map(|p| (p.b[1] - p.a[1]).hypot(p.b[2] - p.a[2]))
        .fold(f64::INFINITY, f64::min);
    let rc2 = (0.5 * min_dy).powi(2);
    let mut l_s = vec![0.0; surfs.len()];
    let mut d_s = vec![0.0; surfs.len()];
    let mut m_tot = 0.0;
    let (mut f_tot, mut mom_tot) = ([0.0; 3], [0.0; 3]);
    for (i, p) in panels.iter().enumerate() {
        let mid = mul(add(p.a, p.b), 0.5);
        let dl = sub(p.b, p.a);
        // force per (rho V^2) on the bound segment: Gamma (V x l)
        let f = mul(cross(vinf, dl), g[i]);
        l_s[p.surf] += dot(f, lift_dir);
        let mv = cross(sub(mid, cond.xref), f);
        m_tot += mv[1];
        f_tot = add(f_tot, f);
        mom_tot = add(mom_tot, mv);
        // Trefftz plane: flux of the wake wash through the segment's y-z projection (n ds =
        // (-dz, dy)). Legs of the same surface use the wash at the segment midpoint, which is
        // smooth along one sheet. Legs of another surface use the exact flux of a line vortex
        // through the segment, (gamma / 4 pi) ln(r_b^2 / r_a^2), which stays smooth when a leg of
        // the other surface lands near the segment (the point-vortex midpoint wash does not).
        let (mut wy, mut wz, mut cross_flux) = (0.0, 0.0, 0.0);
        for (j, pj) in panels.iter().enumerate() {
            for (pt, sgn) in [(pj.a, -1.0), (pj.b, 1.0)] {
                if pj.surf == p.surf {
                    let (dy, dz) = (mid[1] - pt[1], mid[2] - pt[2]);
                    let k = sgn * g[j] / (2.0 * PI * (dy * dy + dz * dz + rc2));
                    wy -= k * dz;
                    wz += k * dy;
                } else {
                    let ra2 = (p.a[1] - pt[1]).powi(2) + (p.a[2] - pt[2]).powi(2) + rc2;
                    let rb2 = (p.b[1] - pt[1]).powi(2) + (p.b[2] - pt[2]).powi(2) + rc2;
                    cross_flux += sgn * g[j] / (4.0 * PI) * (rb2 / ra2).ln();
                }
            }
        }
        d_s[p.surf] += -0.5 * g[i] * (wy * (-dl[2]) + wz * dl[1] + cross_flux);
    }
    // Per-panel and per-strip output. Normal force per panel (per rho V^2) is Gamma (V x l) . n;
    // dp/q = 2 F_n / area; strip cl = 2 sum(lift) / (chord dy).
    let mut detail = Vec::with_capacity(n);
    let n_strips = panels.iter().map(|p| p.strip + 1).max().unwrap_or(0);
    let mut strip_l = vec![0.0; n_strips];
    let mut strip_c = vec![0.0; n_strips];
    let mut strip_w = vec![0.0; n_strips];
    let mut strip_y = vec![0.0; n_strips];
    let mut strip_s = vec![0usize; n_strips];
    for (i, p) in panels.iter().enumerate() {
        let dl = sub(p.b, p.a);
        let f = mul(cross(vinf, dl), g[i]);
        let width = dl[1].hypot(dl[2]);
        let area = (p.chord_len * width).max(1e-30);
        detail.push(PanelOut {
            surface: p.surf,
            strip: p.strip,
            corners: p.corners,
            gamma: g[i],
            dcp: 2.0
                * dot(
                    f,
                    if surfs[p.surf].vertical {
                        [0.0, 1.0, 0.0]
                    } else {
                        p.n
                    },
                )
                / area,
        });
        strip_l[p.strip] += dot(f, lift_dir);
        strip_c[p.strip] += p.chord_len;
        strip_w[p.strip] = width;
        strip_y[p.strip] = if surfs[p.surf].vertical {
            0.5 * (p.a[2] + p.b[2])
        } else {
            0.5 * (p.a[1] + p.b[1])
        };
        strip_s[p.strip] = p.surf;
    }
    let strips = (0..n_strips)
        .map(|k| StripOut {
            surface: strip_s[k],
            station: strip_y[k],
            chord: strip_c[k],
            width: strip_w[k],
            cl: 2.0 * strip_l[k] / (strip_c[k] * strip_w[k]).max(1e-30),
        })
        .collect();
    let ar = cond.bref * cond.bref / cond.sref;
    let k = 2.0 / cond.sref;
    let cl = k * l_s.iter().sum::<f64>();
    let cdi = k * d_s.iter().sum::<f64>();
    let surfaces = surfs
        .iter()
        .enumerate()
        .map(|(i, s)| SurfaceResult {
            name: s.name.clone(),
            cl: k * l_s[i],
            cdi: k * d_s[i],
        })
        .collect();
    Ok(VlmResult {
        cl,
        cdi,
        cm: k * m_tot / cond.cref,
        cy: k * f_tot[1],
        // body frame here is x aft, z up: standard rolling/yawing moments change sign
        cl_roll: -k * mom_tot[0] / cond.bref,
        cn: -k * mom_tot[2] / cond.bref,
        surfaces,
        span_efficiency: if cdi.abs() > 1e-12 {
            cl * cl / (PI * ar * cdi)
        } else {
            f64::NAN
        },
        panels: n,
        detail,
        strips,
    })
}

fn gauss(a: &mut [f64], b: &mut [f64], n: usize) -> Result<Vec<f64>, VlmError> {
    for k in 0..n {
        let p = (k..n)
            .max_by(|&i, &j| a[i * n + k].abs().total_cmp(&a[j * n + k].abs()))
            .unwrap();
        if a[p * n + k].abs() < 1e-14 {
            return Err(VlmError::Singular);
        }
        if p != k {
            for c in 0..n {
                a.swap(k * n + c, p * n + c);
            }
            b.swap(k, p);
        }
        for i in k + 1..n {
            let f = a[i * n + k] / a[k * n + k];
            if f != 0.0 {
                for c in k..n {
                    a[i * n + c] -= f * a[k * n + c];
                }
                b[i] -= f * b[k];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|c| a[i * n + c] * x[c]).sum();
        x[i] = (b[i] - s) / a[i * n + i];
    }
    Ok(x)
}

/// Longitudinal summary from central differences in angle of attack.
#[derive(Clone, Debug)]
pub struct Stability {
    /// dCL/dalpha per radian.
    pub cl_alpha: f64,
    /// dCm/dalpha per radian about `xref`; negative is stable.
    pub cm_alpha: f64,
    /// Neutral-point x (same frame as the geometry).
    pub x_np: f64,
    /// Static margin (x_np - x_cg) / cref; positive is stable.
    pub static_margin: f64,
    pub span_efficiency: f64,
}

/// Sideslip derivatives per radian (stability-axis approximation: body axes at the trim alpha).
#[derive(Clone, Debug)]
pub struct Lateral {
    /// dCY/dbeta, negative for a normal aircraft.
    pub cy_beta: f64,
    /// dCl/dbeta, negative (dihedral effect) is stable.
    pub cl_beta: f64,
    /// dCn/dbeta, positive (weathercock) is stable.
    pub cn_beta: f64,
}

/// Central differences in sideslip about beta = 0. Surfaces carry no fuselage, so the result is
/// the lifting-surface contribution only; fuselage and wing-body interference are not included.
pub fn lateral(surfs: &[Surface], cond: &Condition) -> Result<Lateral, VlmError> {
    let h = 2.0_f64;
    let (p, m) = (solve_beta(surfs, cond, h)?, solve_beta(surfs, cond, -h)?);
    let d = 2.0 * h.to_radians();
    Ok(Lateral {
        cy_beta: (p.cy - m.cy) / d,
        cl_beta: (p.cl_roll - m.cl_roll) / d,
        cn_beta: (p.cn - m.cn) / d,
    })
}

pub fn stability(surfs: &[Surface], cond: &Condition) -> Result<Stability, VlmError> {
    let h = 1.0_f64;
    let at = |da: f64| {
        solve(
            surfs,
            &Condition {
                alpha_deg: cond.alpha_deg + da,
                ..*cond
            },
        )
    };
    let (hi, lo, mid) = (at(h)?, at(-h)?, at(0.0)?);
    let d = 2.0 * h.to_radians();
    let cla = (hi.cl - lo.cl) / d;
    let cma = (hi.cm - lo.cm) / d;
    let x_np = cond.xref[0] - cond.cref * cma / cla;
    Ok(Stability {
        cl_alpha: cla,
        cm_alpha: cma,
        x_np,
        static_margin: (x_np - cond.xref[0]) / cond.cref,
        span_efficiency: mid.span_efficiency,
    })
}

/// Legacy ASCII VTK polydata of the lattice (one quad per panel, points not shared) with cell
/// data `gamma`, `dcp` and `surface`, for ParaView or VisIt. Coordinates are x aft, y starboard,
/// z up, in the units of the geometry.
pub fn to_vtk(result: &VlmResult, title: &str) -> String {
    use std::fmt::Write;
    let n = result.detail.len();
    let mut s = String::new();
    let _ = writeln!(s, "# vtk DataFile Version 3.0");
    let _ = writeln!(s, "{}", title.replace('\n', " "));
    let _ = writeln!(s, "ASCII\nDATASET POLYDATA");
    let _ = writeln!(s, "POINTS {} double", 4 * n);
    for p in &result.detail {
        for c in &p.corners {
            let _ = writeln!(s, "{:.9e} {:.9e} {:.9e}", c[0], c[1], c[2]);
        }
    }
    let _ = writeln!(s, "POLYGONS {} {}", n, 5 * n);
    for i in 0..n {
        let _ = writeln!(s, "4 {} {} {} {}", 4 * i, 4 * i + 1, 4 * i + 2, 4 * i + 3);
    }
    let _ = writeln!(s, "CELL_DATA {n}");
    for (name, f) in [
        ("gamma", (|p: &PanelOut| p.gamma) as fn(&PanelOut) -> f64),
        ("dcp", |p: &PanelOut| p.dcp),
        ("surface", |p: &PanelOut| p.surface as f64),
    ] {
        let _ = writeln!(s, "SCALARS {name} double 1\nLOOKUP_TABLE default");
        for p in &result.detail {
            let _ = writeln!(s, "{:.9e}", f(p));
        }
    }
    s
}
