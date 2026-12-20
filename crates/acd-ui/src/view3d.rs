//! Orbit 3D view of an airframe: shaded triangles from `acd_oml::mesh`, depth-sorted and drawn
//! with the egui painter (no GPU API, so it runs the same in the desktop and web builds).
//!
//! Drag rotates, scroll or pinch zooms, a secondary drag or two-finger drag pans, a click picks the
//! component under the pointer, double-click resets the view.

use crate::theme;
use acd_oml::mesh::{airframe_parts, Part, PartKind};
use acd_oml::model::Airframe;
use eframe::egui::{
    self, epaint::Vertex, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2,
};

pub struct View3d {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan: Vec2,
    pub wire: bool,
    pub grid: bool,
    /// Parts of the airframe at low resolution, rebuilt when `rev` changes.
    cache: Option<(u64, Vec<Part>)>,
}

impl Default for View3d {
    fn default() -> Self {
        View3d {
            yaw: 0.65,
            pitch: 0.38,
            zoom: 1.0,
            pan: Vec2::ZERO,
            wire: false,
            grid: true,
            cache: None,
        }
    }
}

impl View3d {
    pub fn reset(&mut self) {
        let (w, g) = (self.wire, self.grid);
        *self = View3d::default();
        self.wire = w;
        self.grid = g;
    }
    /// Standard views: 0 isometric, 1 top, 2 side, 3 front.
    pub fn preset(&mut self, which: usize) {
        self.pan = Vec2::ZERO;
        self.zoom = 1.0;
        (self.yaw, self.pitch) = match which {
            1 => (0.0, std::f32::consts::FRAC_PI_2 - 0.001),
            2 => (0.0, 0.0),
            3 => (std::f32::consts::FRAC_PI_2, 0.0),
            _ => (0.65, 0.38),
        };
    }
}

struct Tri {
    depth: f32,
    p: [Pos2; 3],
    color: Color32,
    part: usize,
}

fn base_color(kind: PartKind, pal: &theme::Pal) -> Color32 {
    match kind {
        PartKind::Surface => pal.dim.lerp_to_gamma(pal.accent, 0.5),
        PartKind::Body => pal.dim,
        PartKind::Rotor => theme::series_color(2),
        PartKind::Gear => pal.border,
        PartKind::Control => theme::series_color(3),
    }
}

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| ((v as f32) * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

/// Draw the view into the available space. Returns the name of the part that was clicked.
/// `rev` must change whenever the airframe changes (it keys the mesh cache).
pub fn show(
    ui: &mut egui::Ui,
    v: &mut View3d,
    af: &Airframe,
    rev: u64,
    selected: Option<&str>,
    height: f32,
) -> Option<String> {
    let pal = theme::pal(ui.ctx());
    let size = egui::vec2(ui.available_width(), height);
    let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    let rect = resp.rect;
    painter.rect_filled(rect, 8.0, pal.card);
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0_f32, pal.border),
        egui::StrokeKind::Inside,
    );
    let painter = painter.with_clip_rect(rect);

    // Input.
    if let Some(mt) = ui.input(|i| i.multi_touch()) {
        v.zoom = (v.zoom * mt.zoom_delta).clamp(0.2, 8.0);
        v.pan += mt.translation_delta;
    } else if resp.dragged_by(egui::PointerButton::Primary) {
        let d = resp.drag_delta();
        v.yaw += d.x * 0.01;
        v.pitch = (v.pitch + d.y * 0.01).clamp(-1.55, 1.55);
    } else if resp.dragged_by(egui::PointerButton::Secondary)
        || resp.dragged_by(egui::PointerButton::Middle)
    {
        v.pan += resp.drag_delta();
    }
    if resp.hovered() {
        let sc = ui.input(|i| i.smooth_scroll_delta.y);
        if sc != 0.0 {
            v.zoom = (v.zoom * (1.0 + sc * 0.002)).clamp(0.2, 8.0);
        }
    }
    if resp.double_clicked() {
        v.reset();
    }

    if af.surfaces.is_empty() && af.bodies.is_empty() && af.rotors.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Add a component to see it here",
            FontId::proportional(14.0),
            pal.dim,
        );
        return None;
    }

    // Meshes at modest resolution; rebuilt only after an edit.
    if v.cache.as_ref().map(|c| c.0) != Some(rev) {
        v.cache = Some((rev, build_parts(af)));
    }
    let parts = &v.cache.as_ref().unwrap().1;

    // Centre and scale from the bounding box.
    let (x0, x1, yh, z0, z1) = crate::tab_oml_view::bbox(af);
    let c = [0.5 * (x0 + x1) as f32, 0.0f32, 0.5 * (z0 + z1) as f32];
    let diag = (((x1 - x0).powi(2) + (2.0 * yh).powi(2) + (z1 - z0).powi(2)) as f32).sqrt();
    let scale = rect.width().min(rect.height()) * 1.25 / diag.max(1e-3) * v.zoom;
    let origin = rect.center() + v.pan;
    let (sy, cy) = v.yaw.sin_cos();
    let (sp, cp) = v.pitch.sin_cos();
    // Screen right = aircraft x (aft) turned by the yaw; up = z lifted by the pitch.
    let proj = |p: [f64; 3]| -> (Pos2, f32) {
        let (x, y, z) = (p[0] as f32 - c[0], p[1] as f32 - c[1], p[2] as f32 - c[2]);
        let xr = x * cy - y * sy;
        let yr = x * sy + y * cy;
        let up = z * cp + yr * sp;
        let depth = yr * cp - z * sp;
        (
            Pos2::new(origin.x + xr * scale, origin.y - up * scale),
            depth,
        )
    };

    // Ground grid.
    if v.grid {
        let gz = z0 - 0.02 * diag as f64;
        let n = 10;
        let half = (0.7 * diag as f64).max(1.0);
        let step = half / n as f64 * 2.0;
        let gc = pal.border.gamma_multiply(0.7);
        let cx = 0.5 * (x0 + x1);
        for i in 0..=n {
            let t = -half + i as f64 * step;
            let (a, _) = proj([cx - half, t, gz]);
            let (b, _) = proj([cx + half, t, gz]);
            painter.line_segment([a, b], Stroke::new(0.6_f32, gc));
            let (a, _) = proj([cx + t, -half, gz]);
            let (b, _) = proj([cx + t, half, gz]);
            painter.line_segment([a, b], Stroke::new(0.6_f32, gc));
        }
    }

    // Triangles: flat shading with a fixed light in view space, drawn far to near.
    // Light direction in view space: (right, up, toward the viewer).
    let light = norm3([-0.35, 0.55, 0.75]);
    let mut tris: Vec<Tri> = Vec::new();
    for (pi, part) in parts.iter().enumerate() {
        let sel = selected == Some(base_name(&part.name));
        let base = if sel && part.kind != PartKind::Control {
            pal.warn
        } else {
            base_color(part.kind, &pal)
        };
        let pts: Vec<(Pos2, f32)> = part.mesh.v.iter().map(|q| proj(*q)).collect();
        // A control surface is a thin shell on the wing: draw only its viewer-facing side so the
        // far side does not show through between the triangles of the near side.
        let cen = if part.kind == PartKind::Control && !part.mesh.v.is_empty() {
            let n = part.mesh.v.len() as f64;
            part.mesh.v.iter().fold([0.0; 3], |a, q| {
                [a[0] + q[0] / n, a[1] + q[1] / n, a[2] + q[2] / n]
            })
        } else {
            [0.0; 3]
        };
        for t in &part.mesh.t {
            let (a, b, cc) = (
                part.mesh.v[t[0] as usize],
                part.mesh.v[t[1] as usize],
                part.mesh.v[t[2] as usize],
            );
            let n = cross3(sub3(b, a), sub3(cc, a));
            let n = norm3_f(n);
            // View-space normal: rotate like the points (right, up, away from the viewer).
            let yr = n[0] * sy + n[1] * cy;
            let nv = [
                n[0] * cy - n[1] * sy,
                n[2] * cp + yr * sp,
                -(yr * cp - n[2] * sp),
            ];
            if part.kind == PartKind::Control {
                let mid = [
                    (a[0] + b[0] + cc[0]) / 3.0 - cen[0],
                    (a[1] + b[1] + cc[1]) / 3.0 - cen[1],
                    (a[2] + b[2] + cc[2]) / 3.0 - cen[2],
                ];
                let out = n[0] as f64 * mid[0] + n[1] as f64 * mid[1] + n[2] as f64 * mid[2];
                let away = if out >= 0.0 { nv[2] } else { -nv[2] };
                if away > 0.0 {
                    continue;
                }
            }
            let k = (0.35 + 0.65 * (nv[0] * light[0] + nv[1] * light[1] + nv[2] * light[2]).abs())
                .clamp(0.2, 1.1);
            let (pa, da) = pts[t[0] as usize];
            let (pb, db) = pts[t[1] as usize];
            let (pc, dc) = pts[t[2] as usize];
            // Control surfaces sit on the wing skin: draw them just in front of it.
            let bias = if part.kind == PartKind::Control {
                0.03 * diag
            } else {
                0.0
            };
            tris.push(Tri {
                depth: (da + db + dc) / 3.0 - bias,
                p: [pa, pb, pc],
                color: shade(base, k),
                part: pi,
            });
        }
    }
    tris.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let mut mesh = egui::Mesh::default();
    let white = egui::epaint::WHITE_UV;
    for t in &tris {
        let i = mesh.vertices.len() as u32;
        for q in t.p {
            mesh.vertices.push(Vertex {
                pos: q,
                uv: white,
                color: t.color,
            });
        }
        mesh.indices.extend_from_slice(&[i, i + 1, i + 2]);
    }
    painter.add(egui::Shape::mesh(mesh));
    if v.wire {
        let st = Stroke::new(0.5_f32, pal.text.gamma_multiply(0.35));
        for t in &tris {
            painter.add(egui::Shape::closed_line(t.p.to_vec(), st));
        }
    }

    // Axes triad.
    let o = Pos2::new(rect.left() + 34.0, rect.bottom() - 30.0);
    for (i, (dir, label)) in [
        ([1.0, 0.0, 0.0], "x aft"),
        ([0.0, 1.0, 0.0], "y"),
        ([0.0, 0.0, 1.0], "z"),
    ]
    .iter()
    .enumerate()
    {
        let (xr, yr, z) = (dir[0] * cy - dir[1] * sy, dir[0] * sy + dir[1] * cy, dir[2]);
        let up = z * cp + yr * sp;
        let e = Pos2::new(o.x + xr * 22.0, o.y - up * 22.0);
        let col = theme::series_color(i);
        painter.line_segment([o, e], Stroke::new(1.6_f32, col));
        painter.text(
            e + Vec2::new(3.0, -3.0),
            Align2::LEFT_BOTTOM,
            *label,
            FontId::proportional(10.0),
            col,
        );
    }

    // Pick: the nearest triangle under a click (a drag that moved is not a click).
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            for t in tris.iter().rev() {
                if in_tri(pos, t.p) {
                    return Some(base_name(&parts[t.part].name).to_string());
                }
            }
        }
    }
    let _ = Rect::NOTHING;
    None
}

/// Parts keep their component's name; mirrored halves and tilt pivots are suffixed.
fn base_name(n: &str) -> &str {
    n.strip_suffix(" (mirror)")
        .or_else(|| {
            n.strip_prefix("Tilt pivot (")
                .and_then(|s| s.strip_suffix(')'))
        })
        .unwrap_or(n)
}

fn build_parts(af: &Airframe) -> Vec<Part> {
    use acd_oml::mesh::{body_mesh, rotor_mesh, surface_mesh, tire_mesh};
    let mut out = Vec::new();
    for s in &af.surfaces {
        out.push(Part {
            name: s.name.clone(),
            kind: PartKind::Surface,
            mesh: surface_mesh(s, 24, 14),
        });
    }
    for b in &af.bodies {
        for (i, m) in body_mesh(b, 28).into_iter().enumerate() {
            out.push(Part {
                name: if i == 0 {
                    b.name.clone()
                } else {
                    format!("{} (mirror)", b.name)
                },
                kind: PartKind::Body,
                mesh: m,
            });
        }
    }
    for r in &af.rotors {
        out.push(Part {
            name: r.name.clone(),
            kind: PartKind::Rotor,
            mesh: rotor_mesh(r, 40),
        });
    }
    for g in &af.gear {
        out.push(Part {
            name: g.name.clone(),
            kind: PartKind::Gear,
            mesh: tire_mesh(g.wheel, g.tire_diameter, g.tire_width * g.wheels as f64, 20),
        });
    }
    out.extend(acd_oml::mesh::control_parts(af));
    let _ = airframe_parts;
    out
}

fn in_tri(p: Pos2, t: [Pos2; 3]) -> bool {
    let s = |a: Pos2, b: Pos2, c: Pos2| (a.x - c.x) * (b.y - c.y) - (b.x - c.x) * (a.y - c.y);
    let (d1, d2, d3) = (s(p, t[0], t[1]), s(p, t[1], t[2]), s(p, t[2], t[0]));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm3_f(a: [f64; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-12);
    [(a[0] / l) as f32, (a[1] / l) as f32, (a[2] / l) as f32]
}
fn norm3(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_in_triangle() {
        let t = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(0.0, 10.0),
        ];
        assert!(in_tri(Pos2::new(2.0, 2.0), t));
        assert!(!in_tri(Pos2::new(8.0, 8.0), t));
    }

    #[test]
    fn mirrored_and_pivot_parts_map_to_their_component() {
        assert_eq!(base_name("Nacelle (mirror)"), "Nacelle");
        assert_eq!(base_name("Tilt pivot (Rotor 1)"), "Rotor 1");
        assert_eq!(base_name("Wing"), "Wing");
    }
}
