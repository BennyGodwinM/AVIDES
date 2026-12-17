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
use acd_airfoil::geometry::{naca, Cst};
use acd_airfoil::model::ACCURACY;
use eframe::egui::{self, RichText};
use egui_plot::{Legend, Line, Plot, PlotPoints};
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

pub struct State {
    pub open: bool,
    pub form: Form,
    outcome: Option<Result<Box<Outcome>, String>>,
    running: bool,
    tx: Sender<Result<Box<Outcome>, String>>,
    rx: Receiver<Result<Box<Outcome>, String>>,
    export_path: String,
    status: String,
    content_h: f32,
    frames: u8,
}

impl Default for State {
    fn default() -> Self {
        let (tx, rx) = channel();
        State {
            open: false,
            form: Form::default(),
            outcome: None,
            running: false,
            tx,
            rx,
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
        matches!(self.outcome, Some(Ok(_)))
    }

    fn poll(&mut self) {
        while let Ok(r) = self.rx.try_recv() {
            self.outcome = Some(r);
            self.running = false;
        }
    }

    /// Validate the form and start the design on a worker thread.
    pub fn start(&mut self, ctx: &egui::Context) {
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
        let Some(Ok(o)) = &self.outcome else { return };
        #[cfg(target_arch = "wasm32")]
        {
            crate::plat::web::download("designed_airfoil.dat", o.dat.clone().into_bytes());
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
            self.status = match std::fs::write(&self.export_path, &o.dat) {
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
        ui.label(RichText::new("Constrained section design").strong());
        crate::help::tip(ui, "aero.airfoil");
    });
    ui.label(
        RichText::new("Start from a NACA section or a CST definition; the optimizer meets the lift, thickness and moment constraints with the lowest estimated drag. Screening model, not validated.")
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

fn inputs(ctx: &egui::Context, ui: &mut egui::Ui, st: &mut State, p: theme::Pal) {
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
        Plot::new("airfoil_shape")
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
