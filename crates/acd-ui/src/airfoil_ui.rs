//! Airfoil design window: constrained section design with the `acd-airfoil` screening model
//! (issue 188). A window like the Sync page (Project > Airfoil design, the button on the Propeller
//! tab, or the command palette), not a tab: it does not depend on the open project and the tab bar
//! is already full.
//!
//! The design runs on a worker thread (`plat::spawn`). Everything that is not drawing (reading the
//! form, building the request, the constraint table, the .dat text) is plain code with unit tests.
//!
//! The aerodynamic numbers are a first-pass screening model, not validated: see
//! `acd_airfoil::model::ACCURACY`, shown in the window, and docs/airfoil.md.

use crate::controls::{self, Kind};
use crate::theme;
use acd_airfoil::design::{design_from, scr_sweep_from, DesignResult, DesignSpec, ScrRow};
use acd_airfoil::geometry::{cosine_stations, naca, Cst};
use acd_airfoil::inverse::{design_inverse, model_cp, InverseSpec, TargetCp};
use acd_airfoil::model::ACCURACY;
use eframe::egui::{self, RichText};
use egui_plot::{Legend, Line, PlotPoints};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StartKind {
    Naca,
    Cst,
}

/// What the user types. All values are dimensionless (lift and moment coefficients, chord fractions).
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub start: StartKind,
    pub naca: String,
    /// CST coefficients "u0,u1,...;l0,l1,..." (upper then lower, leading edge first).
    pub cst: String,
    pub cl: f64,
    pub t_c_min: f64,
    pub t_c_max: f64,
    pub cm_min: f64,
    pub re: f64,
    pub camber_max: f64,
    pub x_t_max: f64,
    /// Successive constraint release: sweep the moment floor from 0 to `cm_min` in `scr_steps`.
    pub scr: bool,
    pub scr_steps: usize,
    /// Inverse design (target pressure distribution) instead of the constrained design.
    pub inverse: bool,
    /// Target Cp text: one `x, cp_upper, cp_lower` row per line.
    pub inv_target: String,
    pub inv_alpha: f64,
    pub inv_fit_alpha: bool,
}

impl Default for Form {
    fn default() -> Self {
        let s = DesignSpec::default();
        Form {
            start: StartKind::Naca,
            naca: "2412".into(),
            cst: "0.17,0.19,0.18,0.2,0.16,0.18;-0.17,-0.13,-0.08,-0.1,-0.04,-0.03".into(),
            cl: 0.5,
            t_c_min: 0.13,
            t_c_max: 0.15,
            cm_min: -0.08,
            re: s.conditions.reynolds,
            camber_max: s.camber_max,
            x_t_max: s.x_t_max,
            scr: false,
            scr_steps: 5,
            inverse: false,
            inv_target: String::new(),
            inv_alpha: 2.0,
            inv_fit_alpha: false,
        }
    }
}

/// A validated design request: the spec and the starting CST vector (upper then lower).
#[derive(Clone, Debug)]
pub struct Request {
    pub spec: DesignSpec,
    pub x0: Vec<f64>,
    pub start_label: String,
    pub scr_steps: Option<usize>,
}

/// Parse "u0,u1,...;l0,l1,...".
pub fn parse_cst(text: &str) -> Result<(Vec<f64>, Vec<f64>), String> {
    let (u, l) = text
        .split_once(';')
        .ok_or("CST needs two lists separated by ';': upper coefficients, then lower")?;
    let p = |t: &str| -> Result<Vec<f64>, String> {
        t.split(',')
            .map(|v| {
                v.trim()
                    .parse::<f64>()
                    .map_err(|_| format!("`{}` is not a number", v.trim()))
            })
            .collect()
    };
    let (u, l) = (p(u)?, p(l)?);
    if u.len() != l.len() {
        return Err(format!(
            "the upper and lower lists need the same length ({} and {})",
            u.len(),
            l.len()
        ));
    }
    if !(2..=11).contains(&u.len()) {
        return Err("use 2 to 11 coefficients per surface".into());
    }
    Ok((u, l))
}

impl Form {
    pub fn build(&self) -> Result<Request, String> {
        let bad = |what: &str| Err(format!("{what} is out of range"));
        if !(-0.5..=2.5).contains(&self.cl) {
            return bad("Design lift coefficient (-0.5 to 2.5)");
        }
        if !(0.04..=0.40).contains(&self.t_c_min) || !(0.04..=0.40).contains(&self.t_c_max) {
            return bad("Thickness t/c (0.04 to 0.40 of chord)");
        }
        if self.t_c_min > self.t_c_max {
            return Err("The minimum t/c must not exceed the maximum t/c".into());
        }
        if !(-0.5..=0.0).contains(&self.cm_min) {
            return Err("The pitching-moment floor must be between -0.5 and 0 (cm about the quarter chord, no more negative than this)".into());
        }
        if !(1.0e5..=1.0e8).contains(&self.re) {
            return bad("Reynolds number (1e5 to 1e8)");
        }
        let mut spec = DesignSpec {
            cl: self.cl,
            t_c_min: self.t_c_min,
            t_c_max: self.t_c_max,
            cm_min: self.cm_min,
            camber_max: self.camber_max,
            x_t_max: self.x_t_max,
            ..DesignSpec::default()
        };
        spec.conditions.reynolds = self.re;
        let (x0, label) = match self.start {
            StartKind::Naca => {
                let code = self.naca.trim().to_string();
                let af = naca(&code, 80, true).map_err(|e| e.to_string())?;
                let c = Cst::fit(&af, spec.order).map_err(|e| e.to_string())?;
                spec.start = code.clone();
                let mut x = c.upper;
                x.extend(c.lower);
                (x, format!("NACA {code}"))
            }
            StartKind::Cst => {
                let (u, l) = parse_cst(&self.cst)?;
                spec.order = u.len() - 1;
                let mut x = u;
                x.extend(l);
                (x, "CST start".to_string())
            }
        };
        Ok(Request {
            spec,
            x0,
            start_label: label,
            scr_steps: self.scr.then_some(self.scr_steps.clamp(1, 12)),
        })
    }
}

/// One line of the constraint table. `start` and `design` are the values; `limit` says the bound.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstraintRow {
    pub name: &'static str,
    pub start: f64,
    pub design: f64,
    pub limit: String,
    pub start_ok: bool,
    pub design_ok: bool,
}

/// The constraints the optimizer was given, with start and design values and whether each holds
/// (the same tolerances as `acd_airfoil::design`).
pub fn constraint_rows(spec: &DesignSpec, d: &DesignResult) -> Vec<ConstraintRow> {
    let (i, r) = (&d.initial, &d.result);
    let tol = 2e-4;
    let row = |name, a: f64, b: f64, limit: String, ok: &dyn Fn(f64) -> bool| ConstraintRow {
        name,
        start: a,
        design: b,
        limit,
        start_ok: ok(a),
        design_ok: ok(b),
    };
    vec![
        row(
            "t/c",
            i.t_c,
            r.t_c,
            format!("{:.3} to {:.3}", spec.t_c_min, spec.t_c_max),
            &|v| v >= spec.t_c_min - tol && v <= spec.t_c_max + tol,
        ),
        row(
            "cm (c/4)",
            i.cm,
            r.cm,
            format!(">= {:.3}", d.cm_floor + 0.0),
            &|v| v >= d.cm_floor - 1e-3,
        ),
        row(
            "camber",
            i.camber,
            r.camber,
            format!("<= {:.3}", spec.camber_max),
            &|v| v <= spec.camber_max + 5e-4,
        ),
        row(
            "x/c of t_max",
            i.x_t,
            r.x_t,
            format!("<= {:.2}", spec.x_t_max),
            &|v| v <= spec.x_t_max + 5e-3,
        ),
        row(
            "surface gap",
            i.min_gap,
            r.min_gap,
            ">= 0 (no crossing)".into(),
            &|v| v >= -1e-4,
        ),
    ]
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub spec: DesignSpec,
    pub start_label: String,
    pub design: DesignResult,
    pub start_xy: Vec<[f64; 2]>,
    pub design_xy: Vec<[f64; 2]>,
    pub rows: Vec<ConstraintRow>,
    /// Selig-format coordinates of the designed section.
    pub dat: String,
    /// One row per moment floor tried, when successive constraint release was on.
    pub scr: Option<Vec<ScrRow>>,
}

/// Run the design (blocking; the window calls this on a worker thread).
pub fn run_design(req: &Request) -> Result<Outcome, String> {
    let k = req.x0.len() / 2;
    let (d, scr) = match req.scr_steps {
        Some(n) => {
            let (rows, best) = scr_sweep_from(&req.spec, n, &req.x0).map_err(|e| e.to_string())?;
            (best, Some(rows))
        }
        None => (
            design_from(&req.spec, req.spec.cm_min, &req.x0)
                .map_err(|e| e.to_string())?
                .0,
            None,
        ),
    };
    let xy = |c: &Cst, name: &str| -> Result<(Vec<[f64; 2]>, String), String> {
        let af = c.to_airfoil(name, 100).map_err(|e| e.to_string())?;
        Ok((
            af.x.iter().zip(&af.y).map(|(x, y)| [*x, *y]).collect(),
            af.to_dat(),
        ))
    };
    let start =
        Cst::new(req.x0[..k].to_vec(), req.x0[k..].to_vec(), 0.0).map_err(|e| e.to_string())?;
    let (start_xy, _) = xy(&start, "start")?;
    let (design_xy, dat) = xy(&d.cst, "Designed CST airfoil")?;
    Ok(Outcome {
        rows: constraint_rows(&req.spec, &d),
        spec: req.spec.clone(),
        start_label: req.start_label.clone(),
        design: d,
        start_xy,
        design_xy,
        dat,
        scr,
    })
}

/// Target Cp text made from a NACA section's panel-method pressure distribution (a self-check:
/// the answer is known).
pub fn demo_target_text(code: &str, alpha_deg: f64) -> Result<String, String> {
    let af = naca(code.trim(), 120, true).map_err(|e| e.to_string())?;
    let xs: Vec<f64> = cosine_stations(40)
        .into_iter()
        .filter(|&x| (0.01..=0.95).contains(&x))
        .collect();
    let t = TargetCp {
        x_upper: xs.clone(),
        cp_upper: vec![],
        x_lower: xs.clone(),
        cp_lower: vec![],
    };
    let (u, l) = model_cp(&af, alpha_deg, &t).map_err(|e| e.to_string())?;
    let mut s = String::from("# x, cp_upper, cp_lower\n");
    for (i, x) in xs.iter().enumerate() {
        s += &format!("{x:.5}, {:.5}, {:.5}\n", u[i], l[i]);
    }
    Ok(s)
}

#[derive(Clone, Debug)]
pub struct InvOutcome {
    pub rms_start: f64,
    pub rms: f64,
    pub max_err: f64,
    pub alpha_deg: f64,
    pub iterations: usize,
    pub converged: bool,
    pub t_c: f64,
    pub x_t: f64,
    /// Cp curves `[x, cp]` (target and design, upper and lower).
    pub target_u: Vec<[f64; 2]>,
    pub target_l: Vec<[f64; 2]>,
    pub design_u: Vec<[f64; 2]>,
    pub design_l: Vec<[f64; 2]>,
    pub shape: Vec<[f64; 2]>,
    pub dat: String,
}

/// Run the inverse design (blocking; the window calls this on a worker thread).
pub fn run_inverse(f: &Form) -> Result<InvOutcome, String> {
    if !(-10.0..=20.0).contains(&f.inv_alpha) {
        return Err("Angle of attack is out of range (-10 to 20 deg)".into());
    }
    let target = TargetCp::from_text(&f.inv_target).map_err(|e| {
        format!("Target Cp: {e}. Paste rows of `x, cp_upper, cp_lower`, or press Fill from a NACA section.")
    })?;
    let mut spec = InverseSpec::new(target, f.inv_alpha);
    spec.fit_alpha = f.inv_fit_alpha;
    let r = design_inverse(&spec).map_err(|e| e.to_string())?;
    let af = r
        .cst
        .to_airfoil("Inverse design", 100)
        .map_err(|e| e.to_string())?;
    let m = af.metrics();
    let t = &spec.target;
    let pair = |x: &[f64], c: &[f64]| -> Vec<[f64; 2]> {
        x.iter().zip(c).map(|(a, b)| [*a, *b]).collect()
    };
    Ok(InvOutcome {
        rms_start: r.rms_start,
        rms: r.rms,
        max_err: r.max_err,
        alpha_deg: r.alpha_deg,
        iterations: r.iterations,
        converged: r.converged,
        t_c: m.t_c,
        x_t: m.x_t,
        target_u: pair(&t.x_upper, &t.cp_upper),
        target_l: pair(&t.x_lower, &t.cp_lower),
        design_u: pair(&t.x_upper, &r.cp_upper),
        design_l: pair(&t.x_lower, &r.cp_lower),
        shape: af.x.iter().zip(&af.y).map(|(x, y)| [*x, *y]).collect(),
        dat: af.to_dat(),
    })
}

pub struct State {
    pub open: bool,
    pub form: Form,
    outcome: Option<Result<Box<Outcome>, String>>,
    running: bool,
    tx: Sender<Result<Box<Outcome>, String>>,
    rx: Receiver<Result<Box<Outcome>, String>>,
    inv_outcome: Option<Result<Box<InvOutcome>, String>>,
    inv_tx: Sender<Result<Box<InvOutcome>, String>>,
    inv_rx: Receiver<Result<Box<InvOutcome>, String>>,
    demo_naca: String,
    export_path: String,
    status: String,
    content_h: f32,
    frames: u8,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = channel();
        let (inv_tx, inv_rx) = channel();
        State {
            open: false,
            form: Form::default(),
            outcome: None,
            running: false,
            tx,
            rx,
            inv_outcome: None,
            inv_tx,
            inv_rx,
            demo_naca: "4412".into(),
            export_path: default_export_path(),
            status: String::new(),
            content_h: 0.0,
            frames: 0,
        }
    }
}

fn default_export_path() -> String {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|h| {
            std::path::PathBuf::from(h)
                .join("designed_airfoil.dat")
                .display()
                .to_string()
        })
        .unwrap_or_else(|| "designed_airfoil.dat".into())
}

impl State {
    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn has_result(&self) -> bool {
        if self.form.inverse {
            matches!(self.inv_outcome, Some(Ok(_)))
        } else {
            matches!(self.outcome, Some(Ok(_)))
        }
    }

    fn poll(&mut self) {
        while let Ok(r) = self.rx.try_recv() {
            self.outcome = Some(r);
            self.running = false;
        }
        while let Ok(r) = self.inv_rx.try_recv() {
            self.inv_outcome = Some(r);
            self.running = false;
        }
    }

    /// Validate the form and start the design on a worker thread.
    pub fn start(&mut self, ctx: &egui::Context) {
        if self.form.inverse {
            self.running = true;
            let (tx, c, f) = (self.inv_tx.clone(), ctx.clone(), self.form.clone());
            crate::plat::spawn("airfoil-inverse", move || {
                let _ = tx.send(run_inverse(&f).map(Box::new));
                c.request_repaint();
            });
            return;
        }
        match self.form.build() {
            Err(e) => self.outcome = Some(Err(e)),
            Ok(req) => {
                self.running = true;
                let (tx, c) = (self.tx.clone(), ctx.clone());
                crate::plat::spawn("airfoil-design", move || {
                    let _ = tx.send(run_design(&req).map(Box::new));
                    c.request_repaint();
                });
            }
        }
    }

    fn export(&mut self) {
        let dat = if self.form.inverse {
            match &self.inv_outcome {
                Some(Ok(o)) => o.dat.clone(),
                _ => return,
            }
        } else {
            match &self.outcome {
                Some(Ok(o)) => o.dat.clone(),
                _ => return,
            }
        };
        #[cfg(target_arch = "wasm32")]
        {
            crate::plat::web::download("designed_airfoil.dat", dat.clone().into_bytes());
            self.status = "Downloaded designed_airfoil.dat".into();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            #[cfg(any(windows, target_os = "macos"))]
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("Airfoil coordinates", &["dat"])
                .set_file_name("designed_airfoil.dat")
                .save_file()
            {
                self.export_path = p.display().to_string();
            } else {
                return;
            }
            self.status = match std::fs::write(&self.export_path, &dat) {
                Ok(()) => format!("Wrote {}", self.export_path),
                Err(e) => format!("Could not write {}: {e}", self.export_path),
            };
        }
    }
}

pub fn show(ctx: &egui::Context, st: &mut State) {
    if !st.open {
        st.frames = 0;
        return;
    }
    if st.frames < 4 {
        st.frames += 1;
        ctx.request_repaint();
    }
    st.poll();
    if st.running {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    let mut open = true;
    let max_w = (ctx.content_rect().width() - 24.0).clamp(300.0, 900.0);
    egui::Window::new("Airfoil design")
        .open(&mut open)
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 56.0])
        .collapsible(false)
        .resizable(false)
        .default_width(max_w)
        .max_width(max_w)
        .show(ctx, |ui| {
            let avail = (ctx.content_rect().height() - 170.0).max(200.0);
            let h = st.content_h.clamp(120.0, avail);
            let out = egui::ScrollArea::vertical()
                .max_height(h)
                .min_scrolled_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| page(ctx, ui, st));
            let want = out.content_size.y + 6.0;
            if (want - st.content_h).abs() > 1.0 {
                st.content_h = want;
                ctx.request_repaint();
            }
        });
    if !open {
        st.open = false;
    }
}

fn row_num(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.label(label);
    controls::num_field(ui, v, "", range);
    ui.end_row();
}

fn page(ctx: &egui::Context, ui: &mut egui::Ui, st: &mut State) {
    let p = theme::pal(ctx);
    ui.set_max_width(ui.available_width());
    ui.horizontal(|ui| {
        let title = if st.form.inverse {
            "Inverse section design"
        } else {
            "Constrained section design"
        };
        ui.label(RichText::new(title).strong());
        crate::help::tip(ui, "aero.airfoil");
    });
    ui.label(
        RichText::new(if st.form.inverse {
            "Fits a section to a target pressure distribution with the same panel method (least squares over CST). Incompressible and inviscid; not Campbell's DISC. Screening model, not validated."
        } else {
            "Start from a NACA section or a CST definition; the optimizer meets the lift, thickness and moment constraints with the lowest estimated drag. Screening model, not validated."
        })
        .small()
        .color(p.dim),
    );
    ui.separator();
    // Wide window: inputs left, results right (so the plot and tables are visible without scrolling).
    let wide = ui.available_width() >= 700.0;
    if wide {
        let left_w = 300.0;
        let right_w = ui.available_width() - left_w - 34.0;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    inputs(ctx, ui, st, p);
                },
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_w);
                    outcome_view(ui, st, p);
                },
            );
        });
    } else {
        inputs(ctx, ui, st, p);
        ui.separator();
        outcome_view(ui, st, p);
    }
    ui.add_space(6.0);
    ui.label(RichText::new(ACCURACY).small().color(p.dim));
}

fn inverse_inputs(ctx: &egui::Context, ui: &mut egui::Ui, st: &mut State, p: theme::Pal) {
    ui.label(
        RichText::new("Target pressure distribution: one row per station, x/c, Cp on the upper surface, Cp on the lower (comma separated).")
            .small()
            .color(p.dim),
    );
    egui::ScrollArea::vertical()
        .id_salt("airfoil-inv-target")
        .max_height(120.0)
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut st.form.inv_target)
                    .desired_rows(5)
                    .desired_width(f32::INFINITY)
                    .code_editor(),
            );
        });
    ui.horizontal(|ui| {
        ui.label("Fill from NACA");
        controls::text_field(ui, &mut st.demo_naca, 70.0, controls::FieldState::Normal);
        if controls::button(ui, "Fill", Kind::Secondary)
            .on_hover_text("Write the panel-method Cp of this NACA section at the angle below: a target whose answer is known")
            .clicked()
        {
            match demo_target_text(&st.demo_naca, st.form.inv_alpha) {
                Ok(t) => st.form.inv_target = t,
                Err(e) => st.inv_outcome = Some(Err(e)),
            }
        }
    });
    egui::Grid::new("airfoil-inv-fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            row_num(
                ui,
                "Angle of attack (deg)",
                &mut st.form.inv_alpha,
                -10.0..=20.0,
            );
        });
    ui.horizontal(|ui| {
        controls::switch(ui, &mut st.form.inv_fit_alpha);
        ui.label("Fit the angle of attack too");
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let go = ui.add_enabled(
            !st.running && !st.form.inv_target.trim().is_empty(),
            egui::Button::new(RichText::new("Run inverse design").strong()),
        );
        if go.clicked() {
            st.start(ctx);
        }
        if st.running {
            ui.spinner();
            ui.label(RichText::new("fitting, a few seconds").small().color(p.dim));
        }
    });
}

fn inverse_view(ui: &mut egui::Ui, st: &mut State, p: theme::Pal) {
    let Some(res) = &st.inv_outcome else {
        ui.label(RichText::new("Paste a target (or press Fill) and run. The fitted shape, the Cp curves against the target and the mismatch appear here.").color(p.dim));
        return;
    };
    let o = match res {
        Err(e) => {
            ui.colored_label(p.bad, e.as_str());
            return;
        }
        Ok(o) => o.clone(),
    };
    ui.horizontal(|ui| {
        let (txt, col) = if o.rms < 0.02 {
            ("Target matched", p.good)
        } else {
            ("Target fitted, not matched: see the mismatch", p.warn)
        };
        controls::badge(ui, txt, col);
        ui.label(
            RichText::new(format!(
                "Cp rms {:.4} (start {:.4}), largest {:.3}; alpha {:.2} deg; {} iterations ({})",
                o.rms,
                o.rms_start,
                o.max_err,
                o.alpha_deg,
                o.iterations,
                if o.converged {
                    "converged"
                } else {
                    "iteration limit"
                }
            ))
            .small()
            .color(p.dim),
        );
    });
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("airfoil_inv_shape")
            .height(120.0)
            .data_aspect(1.0)
            .x_axis_label("x/c")
            .y_axis_label("y/c")
            .show(ui, |pu| {
                pu.line(
                    Line::new("Fitted section", PlotPoints::from(o.shape.clone()))
                        .color(p.accent)
                        .width(2.0_f32),
                );
            });
    });
    theme::plot_scope(ui, |ui| {
        // -Cp up, the usual way to draw a pressure distribution
        let flip =
            |v: &Vec<[f64; 2]>| -> Vec<[f64; 2]> { v.iter().map(|q| [q[0], -q[1]]).collect() };
        crate::theme::gplot("airfoil_inv_cp")
            .height(170.0)
            .legend(Legend::default())
            .x_axis_label("x/c")
            .y_axis_label("-Cp")
            .show(ui, |pu| {
                // the target is drawn wider underneath so a good match shows as a thin line on a band
                for t in [&o.target_u, &o.target_l] {
                    pu.line(
                        Line::new("Target", PlotPoints::from(flip(t)))
                            .color(p.dim)
                            .width(4.0_f32),
                    );
                }
                for d in [&o.design_u, &o.design_l] {
                    pu.line(
                        Line::new("Design", PlotPoints::from(flip(d)))
                            .color(p.accent)
                            .width(1.6_f32),
                    );
                }
            });
    });
    ui.label(
        RichText::new(format!(
            "Fitted section: t/c {:.4} at x/c {:.3}. Incompressible, inviscid panel method.",
            o.t_c, o.x_t
        ))
        .small()
        .color(p.dim),
    );
    ui.horizontal_wrapped(|ui| {
        #[cfg(not(any(target_arch = "wasm32", windows, target_os = "macos")))]
        {
            ui.label("File");
            controls::text_field(ui, &mut st.export_path, 260.0, controls::FieldState::Normal);
        }
        if controls::button(ui, "Export .dat", Kind::Secondary).clicked() {
            st.export();
        }
    });
    if !st.status.is_empty() {
        ui.label(RichText::new(&st.status).small().color(p.dim));
    }
}

fn inputs(ctx: &egui::Context, ui: &mut egui::Ui, st: &mut State, p: theme::Pal) {
    let mut mode = usize::from(st.form.inverse);
    ui.horizontal(|ui| {
        ui.label("Method");
        if controls::segmented(ui, &mut mode, &["Constrained", "Inverse (target Cp)"]) {
            st.form.inverse = mode == 1;
        }
    });
    ui.add_space(4.0);
    if st.form.inverse {
        inverse_inputs(ctx, ui, st, p);
        return;
    }
    let f = &mut st.form;
    let mut kind = usize::from(f.start == StartKind::Cst);
    ui.horizontal(|ui| {
        ui.label("Starting shape");
        if controls::segmented(ui, &mut kind, &["NACA section", "CST"]) {
            f.start = if kind == 0 {
                StartKind::Naca
            } else {
                StartKind::Cst
            };
        }
    });
    ui.add_space(4.0);
    match f.start {
        StartKind::Naca => {
            ui.horizontal(|ui| {
                ui.label("NACA 4 or 5 digits");
                controls::text_field(ui, &mut f.naca, 80.0, controls::FieldState::Normal);
            });
        }
        StartKind::Cst => {
            ui.label(
                RichText::new("CST coefficients: upper ; lower (leading edge first)")
                    .small()
                    .color(p.dim),
            );
            ui.add(
                egui::TextEdit::multiline(&mut f.cst)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .code_editor(),
            );
        }
    }
    ui.add_space(4.0);
    egui::Grid::new("airfoil-fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            row_num(ui, "Design lift cl", &mut f.cl, -0.5..=2.5);
            row_num(ui, "Minimum t/c", &mut f.t_c_min, 0.04..=0.40);
            row_num(ui, "Maximum t/c", &mut f.t_c_max, 0.04..=0.40);
            row_num(ui, "Moment floor cm (c/4)", &mut f.cm_min, -0.5..=0.0);
            row_num(ui, "Reynolds number", &mut f.re, 1.0e5..=1.0e8);
        });
    egui::CollapsingHeader::new("More limits")
        .default_open(false)
        .show(ui, |ui| {
            egui::Grid::new("airfoil-more")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    row_num(ui, "Maximum camber", &mut f.camber_max, 0.0..=0.15);
                    row_num(ui, "Max thickness at x/c <=", &mut f.x_t_max, 0.25..=0.6);
                });
        });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        controls::switch(ui, &mut f.scr);
        ui.label("Successive constraint release");
        crate::help::tip(ui, "aero.airfoil");
    });
    if f.scr {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Steps").small().color(p.dim));
            const STEPS: [usize; 4] = [3, 5, 8, 12];
            let mut i = STEPS.iter().position(|&n| n == f.scr_steps).unwrap_or(1);
            if controls::segmented(ui, &mut i, &["3", "5", "8", "12"]) {
                f.scr_steps = STEPS[i];
            }
        });
        ui.label(
            RichText::new("Moment floor starts at 0 and is released toward the floor above; stops when cd~ stops falling (Campbell).")
                .small()
                .color(p.dim),
        );
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let go = ui.add_enabled(
            !st.running,
            egui::Button::new(RichText::new("Run design").strong()),
        );
        if go.clicked() {
            st.start(ctx);
        }
        if st.running {
            ui.spinner();
            ui.label(
                RichText::new("optimizing, a few seconds")
                    .small()
                    .color(p.dim),
            );
        }
        if controls::button(ui, "Reset", Kind::Ghost).clicked() {
            st.form = Form::default();
        }
    });
}

fn outcome_view(ui: &mut egui::Ui, st: &mut State, p: theme::Pal) {
    if st.form.inverse {
        inverse_view(ui, st, p);
        return;
    }
    match &st.outcome {
        None => {
            ui.label(RichText::new("Press Run design. The shape plot, the start and design numbers and the constraint table appear here.").color(p.dim));
        }
        Some(Err(e)) => {
            ui.colored_label(p.bad, e.as_str());
        }
        Some(Ok(o)) => {
            let o = o.clone();
            results(ui, st, &o, p);
        }
    }
}

fn results(ui: &mut egui::Ui, st: &mut State, o: &Outcome, p: theme::Pal) {
    let d = &o.design;
    let (txt, col) = if d.feasible {
        ("All constraints met", p.good)
    } else {
        ("Constraints NOT all met: relax them", p.bad)
    };
    ui.horizontal(|ui| {
        controls::badge(ui, txt, col);
        ui.label(
            RichText::new(format!(
                "{} after {} iterations, {} evaluations",
                d.status, d.iterations, d.n_eval
            ))
            .small()
            .color(p.dim),
        );
    });
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("airfoil_shape")
            .height(150.0)
            .data_aspect(1.0)
            .legend(Legend::default())
            .x_axis_label("x/c")
            .y_axis_label("y/c")
            .show(ui, |pu| {
                pu.line(
                    Line::new(o.start_label.clone(), PlotPoints::from(o.start_xy.clone()))
                        .color(p.dim)
                        .width(1.3_f32),
                );
                pu.line(
                    Line::new("Design", PlotPoints::from(o.design_xy.clone()))
                        .color(p.accent)
                        .width(2.0_f32),
                );
            });
    });
    ui.add_space(4.0);
    let (i, r) = (&d.initial, &d.result);
    egui::Grid::new("airfoil-numbers")
        .num_columns(3)
        .spacing([14.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            ui.label(RichText::new("").small());
            ui.label(RichText::new(&o.start_label).small().color(p.dim));
            ui.label(RichText::new("Design").small().color(p.dim));
            ui.end_row();
            for (n, a, b, prec) in [
                ("alpha for cl (deg)", i.alpha_deg, r.alpha_deg, 2),
                ("cd (estimate)", i.cd, r.cd, 5),
                ("cd~ = cd + c1 |cm|", i.cd_tilde, r.cd_tilde, 5),
                ("cl_max (placeholder correlation)", i.cl_max, r.cl_max, 2),
            ] {
                ui.label(n);
                ui.label(format!("{a:.prec$}"));
                ui.label(RichText::new(format!("{b:.prec$}")).strong());
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    theme::card_title(ui, "Constraints");
    egui::Grid::new("airfoil-constraints")
        .num_columns(5)
        .spacing([12.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for h in ["", "limit", "start", "design", ""] {
                ui.label(RichText::new(h).small().color(p.dim));
            }
            ui.end_row();
            ui.label("cl (alpha solved)");
            ui.label(format!("= {:.2}", o.spec.cl));
            ui.label("");
            ui.label("met");
            ui.label("");
            ui.end_row();
            for c in &o.rows {
                let mark = |ok: bool| {
                    if ok {
                        RichText::new("met").color(p.good)
                    } else {
                        RichText::new("VIOLATED").color(p.bad).strong()
                    }
                };
                ui.label(c.name);
                ui.label(&c.limit);
                ui.label(
                    RichText::new(format!("{:.4}", c.start)).color(if c.start_ok {
                        p.text
                    } else {
                        p.warn
                    }),
                );
                ui.label(RichText::new(format!("{:.4}", c.design)).strong());
                ui.label(mark(c.design_ok));
                ui.end_row();
            }
        });
    if let Some(rows) = &o.scr {
        ui.add_space(6.0);
        theme::card_title(ui, "Successive constraint release");
        egui::Grid::new("airfoil-scr")
            .num_columns(5)
            .spacing([12.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for h in ["cm floor", "cd~", "cd", "cm", "feasible"] {
                    ui.label(RichText::new(h).small().color(p.dim));
                }
                ui.end_row();
                for r in rows {
                    ui.label(format!("{:.3}", r.cm_floor + 0.0));
                    ui.label(format!("{:.5}", r.cd_tilde));
                    ui.label(format!("{:.5}", r.cd));
                    ui.label(format!("{:.3}", r.cm));
                    ui.label(if r.feasible {
                        RichText::new("yes").color(p.good)
                    } else {
                        RichText::new("no").color(p.bad)
                    });
                    ui.end_row();
                }
            });
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        #[cfg(not(any(target_arch = "wasm32", windows, target_os = "macos")))]
        {
            ui.label("File");
            controls::text_field(ui, &mut st.export_path, 260.0, controls::FieldState::Normal);
        }
        if controls::button(ui, "Export .dat", Kind::Secondary)
            .on_hover_text("Write the designed section as Selig-format coordinates, trailing edge over the top to the leading edge and back along the bottom")
            .clicked()
        {
            st.export();
        }
    });
    if !st.status.is_empty() {
        ui.label(RichText::new(&st.status).small().color(p.dim));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cst_accepts_and_rejects() {
        let (u, l) = parse_cst("0.1, 0.2,0.3;-0.1,-0.2,-0.1").unwrap();
        assert_eq!((u.len(), l.len()), (3, 3));
        assert!(parse_cst("0.1,0.2").unwrap_err().contains("separated"));
        assert!(parse_cst("0.1,x;0.1,0.2")
            .unwrap_err()
            .contains("not a number"));
        assert!(parse_cst("0.1,0.2;0.1")
            .unwrap_err()
            .contains("same length"));
        assert!(parse_cst("0.1;0.1").unwrap_err().contains("2 to 11"));
    }

    #[test]
    fn form_validation() {
        let mut f = Form::default();
        assert!(f.build().is_ok());
        f.t_c_min = 0.2;
        assert!(f.build().unwrap_err().contains("must not exceed"));
        let f = Form {
            cm_min: 0.1,
            ..Form::default()
        };
        assert!(f.build().unwrap_err().contains("moment"));
        let f = Form {
            naca: "99".into(),
            ..Form::default()
        };
        assert!(f.build().is_err());
        let f = Form {
            re: 10.0,
            ..Form::default()
        };
        assert!(f.build().unwrap_err().contains("Reynolds"));
    }

    #[test]
    fn cst_start_sets_order_from_the_list() {
        let f = Form {
            start: StartKind::Cst,
            ..Form::default()
        };
        let r = f.build().unwrap();
        assert_eq!(r.spec.order, 5);
        assert_eq!(r.x0.len(), 12);
    }

    #[test]
    fn design_runs_and_meets_the_constraints() {
        let o = run_design(&Form::default().build().unwrap()).unwrap();
        assert!(o.design.feasible, "{:?}", o.rows);
        assert!(o.rows.iter().all(|r| r.design_ok), "{:?}", o.rows);
        assert_eq!(o.rows.len(), 5);
        // the exported text is a Selig .dat the geometry reader accepts
        let af = acd_airfoil::geometry::Airfoil::from_dat(&o.dat).unwrap();
        assert!(af.x.len() > 100);
        assert!(!o.start_xy.is_empty() && !o.design_xy.is_empty());
        // thickness stays inside the requested range
        assert!((0.13 - 2e-4..=0.15 + 2e-4).contains(&o.design.result.t_c));
    }

    #[test]
    fn scr_sweep_reports_rows_and_keeps_feasibility() {
        let f = Form {
            scr: true,
            scr_steps: 3,
            ..Form::default()
        };
        let o = run_design(&f.build().unwrap()).unwrap();
        let rows = o.scr.as_ref().unwrap();
        assert!(!rows.is_empty() && rows.len() <= 4);
        assert!((rows[0].cm_floor).abs() < 1e-12);
        assert!(o.design.feasible);
        assert!(run_design(&Form::default().build().unwrap())
            .unwrap()
            .scr
            .is_none());
    }

    #[test]
    fn inverse_from_a_naca_target_recovers_the_section() {
        let f = Form {
            inverse: true,
            inv_alpha: 2.0,
            inv_target: demo_target_text("4412", 2.0).unwrap(),
            ..Form::default()
        };
        let o = run_inverse(&f).unwrap();
        assert!(o.rms < 0.01 && o.rms < 0.2 * o.rms_start, "{o:?}");
        assert!((o.t_c - 0.12).abs() < 0.005, "{}", o.t_c);
        assert!(acd_airfoil::geometry::Airfoil::from_dat(&o.dat).is_ok());
        // bad input is a message, not a panic
        let bad = Form {
            inv_target: "0.1, x".into(),
            ..f.clone()
        };
        assert!(run_inverse(&bad).is_err());
        assert!(run_inverse(&Form {
            inv_alpha: 90.0,
            ..f
        })
        .is_err());
        assert!(demo_target_text("99", 0.0).is_err());
    }

    #[test]
    fn constraint_flags_follow_the_numbers() {
        // a thin start (NACA 0006) violates the minimum thickness; the design fixes it
        let f = Form {
            naca: "0006".into(),
            ..Form::default()
        };
        let o = run_design(&f.build().unwrap()).unwrap();
        let t = &o.rows[0];
        assert!(!t.start_ok && t.design_ok, "{t:?}");
    }

    #[test]
    fn infeasible_request_is_reported_not_hidden() {
        // lift 2.4 with a thin section and no moment allowance cannot be met
        let f = Form {
            cl: 2.4,
            t_c_min: 0.04,
            t_c_max: 0.05,
            cm_min: -0.01,
            ..Form::default()
        };
        if let Ok(o) = run_design(&f.build().unwrap()) {
            assert_eq!(o.design.feasible, o.rows.iter().all(|r| r.design_ok));
        }
    }
}
