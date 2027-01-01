//! Software-projected 3D surface of the objective over (W/S, T/W).
//! Drag to rotate, scroll to zoom. Only the feasible region is drawn.

use acd_core::units::{Dim, UnitSystem};
use acd_core::Solution;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Sense, Shape, Stroke, Vec2};

pub struct View {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// Two-finger pan offset in screen points.
    pan: Vec2,
}

impl Default for View {
    fn default() -> Self {
        View {
            yaw: -0.9,
            pitch: 0.55,
            zoom: 1.1,
            pan: Vec2::ZERO,
        }
    }
}

fn colormap(t: f32) -> Color32 {
    // Blue (light) to orange (heavy).
    let t = t.clamp(0.0, 1.0);
    let lerp = |a: f32, b: f32| (a + (b - a) * t) as u8;
    Color32::from_rgb(lerp(60.0, 235.0), lerp(130.0, 110.0), lerp(200.0, 40.0))
}

pub fn show(
    ui: &mut egui::Ui,
    s: &Solution,
    units: UnitSystem,
    view: &mut View,
    pick: &mut Option<(f64, f64)>,
) {
    let shown = crate::tab_diagram::shown_solution(s, units);
    let s = &*shown;
    let size = ui.available_size();
    let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    // Two fingers: pinch zooms, drag pans. One finger (or the mouse) rotates.
    let multi = ui.input(|i| i.multi_touch());
    if let Some(mt) = multi {
        view.zoom = (view.zoom * mt.zoom_delta).clamp(0.3, 4.0);
        view.pan += mt.translation_delta;
    } else if resp.dragged() {
        let d = resp.drag_delta();
        view.yaw += d.x * 0.01;
        view.pitch = (view.pitch + d.y * 0.01).clamp(-1.5, 1.5);
    }
    if resp.double_clicked() && crate::touch::is_touch() {
        *view = View::default();
    }
    if resp.hovered() {
        let sc = ui.input(|i| i.smooth_scroll_delta.y);
        view.zoom = (view.zoom * (1.0 + sc * 0.002)).clamp(0.3, 4.0);
    }
    let nx = s.surface.ws.len();
    let ny = s.surface.loading.len();
    let vals: Vec<f64> = s.surface.objective.iter().flatten().copied().collect();
    if vals.is_empty() {
        painter.text(
            resp.rect.center(),
            Align2::CENTER_CENTER,
            "No feasible region",
            FontId::proportional(16.0),
            Color32::GRAY,
        );
        return;
    }
    let (zmin, zmax) = vals
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    // Clip the displayed height range to the 95th percentile so a steep wall does not flatten everything.
    let mut sorted = vals.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let zcap = sorted[(sorted.len() as f64 * 0.95) as usize].max(zmin + 1e-9);
    let (xmin, xmax) = (s.surface.ws[0], s.surface.ws[nx - 1]);
    let (ymin, ymax) = (s.surface.loading[0], s.surface.loading[ny - 1]);
    let norm = |ws: f64, l: f64, z: f64| -> [f32; 3] {
        [
            ((ws - xmin) / (xmax - xmin) - 0.5) as f32,
            ((l - ymin) / (ymax - ymin) - 0.5) as f32,
            (((z.min(zcap) - zmin) / (zcap - zmin)) - 0.5) as f32,
        ]
    };
    let (sy, cy) = view.yaw.sin_cos();
    let (sp, cp) = view.pitch.sin_cos();
    let scale = resp.rect.height().min(resp.rect.width()) * 0.55 * view.zoom;
    let center = resp.rect.center() + view.pan;
    // Returns (screen position, depth).
    let proj = |p: [f32; 3]| -> (Pos2, f32) {
        let x1 = p[0] * cy - p[1] * sy;
        let y1 = p[0] * sy + p[1] * cy;
        let y2 = y1 * sp - p[2] * cp;
        let z2 = y1 * cp + p[2] * sp;
        (Pos2::new(center.x + x1 * scale, center.y + y2 * scale), z2)
    };

    // Quads, decimated for speed.
    let step_x = (nx / 70).max(1);
    let step_y = (ny / 45).max(1);
    let at = |i: usize, j: usize| s.surface.objective[i * nx + j];
    let mut quads: Vec<(f32, [Pos2; 4], Color32)> = Vec::new();
    // Decimated vertices for click picking: (screen position, ws, loading, objective).
    let mut verts: Vec<(Pos2, f64, f64, f64)> = Vec::new();
    let mut i = 0;
    while i + step_y < ny {
        let mut j = 0;
        while j + step_x < nx {
            let corners = [
                (i, j),
                (i, j + step_x),
                (i + step_y, j + step_x),
                (i + step_y, j),
            ];
            let zs: Vec<Option<f64>> = corners.iter().map(|&(a, b)| at(a, b)).collect();
            if zs.iter().all(|z| z.is_some()) {
                let mut pts = [Pos2::ZERO; 4];
                let mut depth = 0.0;
                for (k, &(a, b)) in corners.iter().enumerate() {
                    let (p, d) = proj(norm(s.surface.ws[b], s.surface.loading[a], zs[k].unwrap()));
                    pts[k] = p;
                    verts.push((p, s.surface.ws[b], s.surface.loading[a], zs[k].unwrap()));
                    depth += d / 4.0;
                }
                let zavg = zs.iter().map(|z| z.unwrap()).sum::<f64>() / 4.0;
                quads.push((depth, pts, colormap(((zavg - zmin) / (zcap - zmin)) as f32)));
            }
            j += step_x;
        }
        i += step_y;
    }
    quads.sort_by(|a, b| b.0.total_cmp(&a.0));
    // A raw mesh avoids the edge feathering of convex_polygon, which spikes on edge-on quads.
    let mut mesh = egui::Mesh::default();
    for (_, pts, col) in quads {
        let base = mesh.vertices.len() as u32;
        for p in pts {
            mesh.colored_vertex(p, col);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    // Major and minor grid lines on the floor and the two back walls, drawn behind the surface.
    {
        let pl = crate::theme::pal(ui.ctx());
        let (kx, _) = units.show(Dim::WingLoading, 1.0);
        let (kz, _) = units.show(Dim::Mass, 1.0);
        let minor = Stroke::new(0.5_f32, pl.border.gamma_multiply(0.45));
        let major = Stroke::new(1.0_f32, pl.dim.gamma_multiply(0.55));
        // Tick positions in normalised [-0.5, 0.5] coordinates, as (position, is_major).
        let ticks = |lo: f64, hi: f64, k: f64, zcap_hi: f64| -> Vec<(f32, bool)> {
            let span = (hi - lo).abs() * k;
            let (maj, min) = crate::theme::nice_ticks(lo * k, zcap_hi * k, span / 6.0);
            let to = |v: f64| ((v / k - lo) / (zcap_hi - lo) - 0.5) as f32;
            let mut out: Vec<(f32, bool)> = min.into_iter().map(|v| (to(v), false)).collect();
            out.extend(maj.into_iter().map(|v| (to(v), true)));
            out
        };
        let tx = ticks(xmin, xmax, kx, xmax);
        let ty = ticks(ymin, ymax, 1.0, ymax);
        let tz = ticks(zmin, zmin.max(zcap), kz, zcap);
        let stroke = |m: bool| if m { major } else { minor };
        // Far side of each axis: the wall whose centre is deeper into the screen.
        let sx = if proj([0.5, 0.0, 0.0]).1 > proj([-0.5, 0.0, 0.0]).1 {
            0.5
        } else {
            -0.5
        };
        let sy = if proj([0.0, 0.5, 0.0]).1 > proj([0.0, -0.5, 0.0]).1 {
            0.5
        } else {
            -0.5
        };
        for &(t, m) in &tx {
            painter.line_segment([proj([t, -0.5, -0.5]).0, proj([t, 0.5, -0.5]).0], stroke(m));
            painter.line_segment([proj([t, sy, -0.5]).0, proj([t, sy, 0.5]).0], stroke(m));
        }
        for &(t, m) in &ty {
            painter.line_segment([proj([-0.5, t, -0.5]).0, proj([0.5, t, -0.5]).0], stroke(m));
            painter.line_segment([proj([sx, t, -0.5]).0, proj([sx, t, 0.5]).0], stroke(m));
        }
        for &(t, m) in &tz {
            painter.line_segment([proj([sx, -0.5, t]).0, proj([sx, 0.5, t]).0], stroke(m));
            painter.line_segment([proj([-0.5, sy, t]).0, proj([0.5, sy, t]).0], stroke(m));
        }
        // Tick values on the near floor edges, majors only.
        let font = FontId::proportional(10.0);
        for &(t, m) in tx.iter().filter(|t| t.1) {
            let v = (xmin + (t as f64 + 0.5) * (xmax - xmin)) * kx;
            painter.text(
                proj([t, -sy, -0.5]).0 + Vec2::new(0.0, 3.0),
                Align2::CENTER_TOP,
                format!("{v:.0}"),
                font.clone(),
                pl.dim,
            );
            let _ = m;
        }
        for &(t, _) in ty.iter().filter(|t| t.1) {
            let v = ymin + (t as f64 + 0.5) * (ymax - ymin);
            painter.text(
                proj([-sx, t, -0.5]).0 + Vec2::new(0.0, 3.0),
                Align2::CENTER_TOP,
                format!("{v:.2}"),
                font.clone(),
                pl.dim,
            );
        }
    }
    painter.add(Shape::mesh(mesh));

    // Base rectangle and corner posts for orientation.
    let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
    let base: Vec<Pos2> = corners.iter().map(|c| proj([c[0], c[1], -0.5]).0).collect();
    let grey = Stroke::new(1.0_f32, Color32::from_gray(110));
    painter.add(Shape::closed_line(base, grey));
    for c in corners {
        painter.line_segment(
            [proj([c[0], c[1], -0.5]).0, proj([c[0], c[1], 0.5]).0],
            grey,
        );
    }

    // Constraint envelope on the surface, then the design point.
    let line: Vec<Pos2> = s
        .curve
        .iter()
        .filter_map(|c| Some(proj(norm(c.ws, c.required?, c.objective?)).0))
        .collect();
    painter.add(Shape::line(line, Stroke::new(3.0_f32, Color32::WHITE)));
    if let Some(d) = &s.design {
        let (p, _) = proj(norm(d.ws, d.loading, d.objective));
        painter.circle(p, 7.0, Color32::WHITE, Stroke::new(3.0_f32, Color32::BLACK));
        let pl = crate::theme::pal(ui.ctx());
        crate::theme::pill_text(
            &painter,
            p + Vec2::new(-14.0, -14.0),
            Align2::RIGHT_BOTTOM,
            format!(
                "min {}: {}",
                s.objective_label,
                units.fmt(Dim::Mass, d.objective)
            ),
            FontId::proportional(14.0),
            pl.text,
            pl.panel,
        );
    }

    // Click to pick the nearest surface vertex and read its design variables.
    // Touch and Pencil pick against every grid vertex (not just the decimated mesh) for precision.
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if crate::touch::is_touch() {
                let mut best: Option<(f32, f64, f64)> = None;
                for i in 0..ny {
                    for j in 0..nx {
                        if let Some(z) = at(i, j) {
                            let d = proj(norm(s.surface.ws[j], s.surface.loading[i], z))
                                .0
                                .distance(pos);
                            if best.is_none_or(|b| d < b.0) {
                                best = Some((d, s.surface.ws[j], s.surface.loading[i]));
                            }
                        }
                    }
                }
                if let Some(b) = best {
                    *pick = Some((b.1, b.2));
                }
            } else if let Some(v) = verts
                .iter()
                .min_by(|a, b| a.0.distance(pos).total_cmp(&b.0.distance(pos)))
            {
                *pick = Some((v.1, v.2));
            }
        }
    }
    if let Some((pws, pl)) = *pick {
        // Re-find the value on the grid (the project may have changed since the click).
        let j = s
            .surface
            .ws
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - pws).abs().total_cmp(&(b.1 - pws).abs()))
            .map(|x| x.0);
        let i = s
            .surface
            .loading
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - pl).abs().total_cmp(&(b.1 - pl).abs()))
            .map(|x| x.0);
        if let (Some(i), Some(j)) = (i, j) {
            let (ws, l) = (s.surface.ws[j], s.surface.loading[i]);
            let (mark, text) = match s.surface.objective[i * nx + j] {
                Some(z) => (
                    proj(norm(ws, l, z)).0,
                    format!(
                        "W/S {}, {} {:.3}: {} {}",
                        units.fmt(Dim::WingLoading, ws),
                        s.axis_label,
                        l,
                        s.objective_label,
                        units.fmt(Dim::Mass, z)
                    ),
                ),
                None => (
                    proj(norm(ws, l, zmin)).0,
                    format!(
                        "W/S {}, {} {:.3}: infeasible (a constraint is not met)",
                        units.fmt(Dim::WingLoading, ws),
                        s.axis_label,
                        l
                    ),
                ),
            };
            painter.circle(
                mark,
                6.0,
                Color32::TRANSPARENT,
                Stroke::new(2.0_f32, Color32::from_rgb(255, 220, 0)),
            );
            painter.text(
                resp.rect.left_bottom() + Vec2::new(8.0, -8.0),
                Align2::LEFT_BOTTOM,
                format!("picked: {text}"),
                FontId::proportional(13.0),
                ui.visuals().text_color(),
            );
        }
    }

    // Axis labels at the base corners.
    let (_, wsu) = units.show(Dim::WingLoading, 1.0);
    let k = units.show(Dim::WingLoading, 1.0).0;
    let lab = |p: [f32; 3], t: String| {
        let pl = crate::theme::pal(ui.ctx());
        crate::theme::pill_text(
            &painter,
            proj(p).0 + Vec2::new(0.0, 6.0),
            Align2::CENTER_TOP,
            t,
            FontId::proportional(12.0),
            pl.text,
            pl.panel,
        );
    };
    lab([-0.5, -0.5, -0.5], format!("W/S {:.0} {wsu}", xmin * k));
    lab([0.5, -0.5, -0.5], format!("W/S {:.0} {wsu}", xmax * k));
    lab([-0.5, 0.5, -0.5], format!("{} {:.2}", s.axis_label, ymax));
    lab(
        [-0.5, -0.5, -0.5 - 0.06],
        format!("{} {:.2}", s.axis_label, ymin),
    );
    painter.text(
        resp.rect.left_top() + Vec2::new(8.0, 8.0),
        Align2::LEFT_TOP,
        format!(
            "height: {} (low {} to high {}); {}",
            s.objective_label,
            units.fmt(Dim::Mass, zmin),
            units.fmt(Dim::Mass, zcap.min(zmax)),
            if crate::touch::is_touch() {
                "drag to rotate, pinch to zoom, two fingers to pan, tap to pick"
            } else {
                "drag to rotate, scroll to zoom"
            }
        ),
        FontId::proportional(12.0),
        crate::theme::pal(ui.ctx()).dim,
    );
}
