//! Surrogates tab: fit a Kriging or RBF model to a table of runs (CSV, or a demo set made with the
//! built-in vortex-lattice solver), see how far to trust it (cross-validation and, for the demo,
//! a separate held-out set), and query it with an uncertainty band. Native `acd_opt::surrogate`,
//! the same code as `acd surrogate`, so the browser build has it too.

use crate::{controls, theme, Ctx};
use acd_opt::surrogate::{
    cross_validate, in_training_range, latin_hypercube, metrics, KrigingOptions, Metrics, Model,
    ModelSpec, RbfKernel, RbfOptions,
};
use acd_vlm::{solve, Condition, Surface};
use eframe::egui::{self, RichText};
use egui_plot::{Line, PlotPoints, Points};

/// A table of runs: a header row and numeric rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<f64>>,
}

/// Parse CSV text with a header row. Blank lines and `#` comments are skipped; every cell of every
/// data row must be a number.
pub fn parse_csv(text: &str) -> Result<Table, String> {
    let mut lines = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let split = |l: &str| -> Vec<String> { l.split(',').map(|c| c.trim().to_string()).collect() };
    let header = split(lines.next().ok_or("the table is empty")?);
    if header.len() < 2 {
        return Err("need at least two columns (inputs and an output)".into());
    }
    let mut rows = Vec::new();
    for (i, l) in lines.enumerate() {
        let cells = split(l);
        if cells.len() != header.len() {
            return Err(format!(
                "row {} has {} cells, the header has {}",
                i + 2,
                cells.len(),
                header.len()
            ));
        }
        let mut r = Vec::with_capacity(cells.len());
        for (c, s) in cells.iter().enumerate() {
            r.push(s.parse::<f64>().map_err(|_| {
                format!(
                    "row {} column '{}' is not a number: '{s}'",
                    i + 2,
                    header[c]
                )
            })?);
        }
        rows.push(r);
    }
    if rows.len() < 4 {
        return Err(format!("need at least 4 runs, got {}", rows.len()));
    }
    Ok(Table { header, rows })
}

/// Input names, bounds and the demo wing: lattice runs of a straight-tapered wing of unit area.
pub const DEMO_INPUTS: [(&str, f64, f64); 4] = [
    ("AR", 4.0, 12.0),
    ("taper", 0.3, 1.0),
    ("sweep_le_deg", 0.0, 35.0),
    ("alpha_deg", 0.0, 8.0),
];

/// One vortex-lattice run of the demo wing: (CL, CDi, span efficiency).
pub fn demo_run(p: &[f64]) -> Result<(f64, f64, f64), String> {
    let (ar, taper, sweep, alpha) = (p[0], p[1], p[2], p[3]);
    let s = 1.0;
    let b = (ar * s).sqrt();
    let cr = 2.0 * s / (b * (1.0 + taper));
    let mut w = Surface::trapezoid("wing", b, cr, cr * taper, sweep, 0.0, 0.0, 0.0, 0.0);
    w.n_chord = 4;
    w.n_span = 12;
    let (mac, mac_le) = w.mac();
    let cond = Condition {
        alpha_deg: alpha,
        sref: s,
        cref: mac,
        bref: b,
        xref: [mac_le + 0.25 * mac, 0.0, 0.0],
    };
    let r = solve(&[w], &cond).map_err(|e| e.to_string())?;
    Ok((r.cl, r.cdi, r.span_efficiency))
}

/// A demo table of `n` Latin-hypercube vortex-lattice runs.
pub fn demo_table(n: usize, seed: u64) -> Result<Table, String> {
    let bounds: Vec<(f64, f64)> = DEMO_INPUTS.iter().map(|d| (d.1, d.2)).collect();
    let pts = latin_hypercube(n, &bounds, seed, false);
    let mut header: Vec<String> = DEMO_INPUTS.iter().map(|d| d.0.to_string()).collect();
    header.extend(["CL", "CDi", "e"].map(String::from));
    let mut rows = Vec::new();
    for p in pts {
        let (cl, cdi, e) = demo_run(&p)?;
        let mut r = p;
        r.extend([cl, cdi, e]);
        rows.push(r);
    }
    Ok(Table { header, rows })
}

/// A fitted surrogate with its trust numbers.
pub struct Fit {
    pub model: Model,
    pub x: Vec<Vec<f64>>,
    pub y: Vec<f64>,
    pub inputs: Vec<String>,
    pub output: String,
    pub cv_pred: Vec<f64>,
    pub cv: Metrics,
    pub folds: usize,
    /// Held-out truth and prediction, when a separate test set exists.
    pub holdout: Option<(Vec<f64>, Vec<f64>, Metrics)>,
    pub length_scales: Option<Vec<f64>>,
}

/// Fit `output` against `inputs` of `t`, cross-validating (leave-one-out up to 60 runs, else
/// 10-fold) and scoring on `holdout` when given.
pub fn fit(
    t: &Table,
    inputs: &[usize],
    output: usize,
    spec: ModelSpec,
    holdout: Option<&Table>,
) -> Result<Fit, String> {
    if inputs.is_empty() {
        return Err("pick at least one input column".into());
    }
    if inputs.contains(&output) {
        return Err("the output column is also an input".into());
    }
    let pick = |t: &Table| -> (Vec<Vec<f64>>, Vec<f64>) {
        (
            t.rows
                .iter()
                .map(|r| inputs.iter().map(|&c| r[c]).collect())
                .collect(),
            t.rows.iter().map(|r| r[output]).collect(),
        )
    };
    let (x, y) = pick(t);
    let folds = if x.len() <= 60 { None } else { Some(10) };
    let cvr = cross_validate(&x, &y, spec, folds).map_err(|e| e.to_string())?;
    let model = Model::fit(&x, &y, spec).map_err(|e| e.to_string())?;
    let holdout = holdout.map(|h| {
        let (hx, hy) = pick(h);
        let pred: Vec<f64> = hx.iter().map(|p| model.predict(p).0).collect();
        let m = metrics(&hy, &pred);
        (hy, pred, m)
    });
    let length_scales = match &model {
        Model::Kriging(k) => Some(k.length_scales().to_vec()),
        _ => None,
    };
    Ok(Fit {
        model,
        cv_pred: cvr.predictions,
        cv: cvr.metrics,
        folds: cvr.folds,
        holdout,
        length_scales,
        inputs: inputs.iter().map(|&c| t.header[c].clone()).collect(),
        output: t.header[output].clone(),
        x,
        y,
    })
}

/// Verdict wording for an R2, the same rule of thumb as `acd surrogate fit`.
pub fn verdict(r2: f64) -> (&'static str, usize) {
    if r2 >= 0.9 {
        ("trustworthy inside the sampled range", 0)
    } else if r2 >= 0.5 {
        ("rough, use with care", 1)
    } else {
        ("not trustworthy", 2)
    }
}

const NUGGETS: [f64; 3] = [1e-8, 1e-4, 1e-2];

pub struct State {
    source: usize,
    csv_text: String,
    table: Option<Table>,
    holdout: Option<Table>,
    inputs_on: Vec<bool>,
    output: usize,
    model: usize,
    ridge: f64,
    nugget: f64,
    fit: Option<Result<Fit, String>>,
    query: Vec<f64>,
    slice_var: usize,
    status: String,
    #[cfg(target_arch = "wasm32")]
    inbox: crate::plat::web::Inbox,
}

impl Default for State {
    fn default() -> Self {
        State {
            source: 0,
            csv_text: String::new(),
            table: None,
            holdout: None,
            inputs_on: Vec::new(),
            output: 0,
            model: 0,
            ridge: 0.0,
            nugget: 1e-8,
            fit: None,
            query: Vec::new(),
            slice_var: 0,
            status: String::new(),
            #[cfg(target_arch = "wasm32")]
            inbox: Default::default(),
        }
    }
}

impl State {
    fn set_table(&mut self, t: Table, holdout: Option<Table>, demo: bool) {
        let n = t.header.len();
        self.inputs_on = (0..n).map(|i| i + 1 < n).collect();
        self.output = n - 1;
        if demo {
            self.output = DEMO_INPUTS.len(); // CL
            self.inputs_on = (0..n).map(|i| i < DEMO_INPUTS.len()).collect();
        }
        self.table = Some(t);
        self.holdout = holdout;
        self.fit = None;
    }

    fn spec(&self) -> ModelSpec {
        if self.model == 0 {
            ModelSpec::Kriging(KrigingOptions {
                nugget: self.nugget,
                ..Default::default()
            })
        } else {
            ModelSpec::Rbf(RbfOptions {
                kernel: RbfKernel::Cubic,
                poly_degree: 1,
                ridge: self.ridge,
            })
        }
    }

    fn run_fit(&mut self) {
        let Some(t) = &self.table else { return };
        let ins: Vec<usize> = (0..t.header.len())
            .filter(|&i| self.inputs_on.get(i).copied().unwrap_or(false))
            .collect();
        // The held-out set only applies when it has the same columns.
        let ho = self.holdout.as_ref().filter(|h| h.header == t.header);
        let r = fit(t, &ins, self.output, self.spec(), ho);
        if let Ok(f) = &r {
            self.query = (0..f.inputs.len())
                .map(|d| {
                    let (lo, hi) = col_range(&f.x, d);
                    0.5 * (lo + hi)
                })
                .collect();
            self.slice_var = 0;
        }
        self.fit = Some(r);
    }

    fn load_text(&mut self, text: &str) {
        match parse_csv(text) {
            Ok(t) => {
                self.status = format!("Loaded {} runs, {} columns.", t.rows.len(), t.header.len());
                self.set_table(t, None, false);
                self.run_fit();
            }
            Err(e) => {
                self.status = format!("Could not read the table: {e}");
                self.table = None;
                self.fit = None;
            }
        }
    }

    fn load_demo(&mut self) {
        match (demo_table(40, 1), demo_table(25, 2)) {
            (Ok(t), Ok(h)) => {
                self.status = "Demo: 40 vortex-lattice runs of a tapered wing for training, 25 separate runs held out.".into();
                self.set_table(t, Some(h), true);
                self.run_fit();
            }
            (Err(e), _) | (_, Err(e)) => self.status = format!("Demo failed: {e}"),
        }
    }
}

fn col_range(x: &[Vec<f64>], d: usize) -> (f64, f64) {
    let lo = x.iter().map(|r| r[d]).fold(f64::INFINITY, f64::min);
    let hi = x.iter().map(|r| r[d]).fold(f64::NEG_INFINITY, f64::max);
    (lo, hi)
}

pub fn show(st: &mut State, ui: &mut egui::Ui, _c: &Ctx) {
    // Test aid: ACD_UI_SURROGATE_DEMO=1 loads the demo runs on first view (screenshots, QA).
    if st.table.is_none()
        && st.status.is_empty()
        && std::env::var_os("ACD_UI_SURROGATE_DEMO").is_some()
    {
        st.load_demo();
    }
    #[cfg(target_arch = "wasm32")]
    {
        let files: Vec<_> = st.inbox.lock().unwrap().drain(..).collect();
        for (_, bytes) in files {
            let t = String::from_utf8_lossy(&bytes).into_owned();
            st.csv_text = t.clone();
            st.load_text(&t);
        }
    }
    let p = theme::pal(ui.ctx());
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.heading("Surrogate models");
            crate::help::tip(ui, "surrogate.overview");
        });
        ui.label(
            RichText::new(
                "Fit a cheap model to a few expensive runs (CFD, FEA, lattice) and see how far to trust it before an optimizer uses it.",
            )
            .weak(),
        );
        ui.add_space(8.0);

        theme::card(ui, "1. Runs", |ui| {
            controls::segmented(ui, &mut st.source, &["Demo: vortex-lattice wing", "Your CSV"]);
            ui.add_space(4.0);
            if st.source == 0 {
                ui.label(
                    "Latin-hypercube runs of the built-in vortex-lattice solver on a unit-area tapered wing: aspect ratio, taper, leading-edge sweep and angle of attack in; CL, induced drag and span efficiency out.",
                );
                if controls::button(ui, "Generate demo runs", controls::Kind::Primary).clicked() {
                    st.load_demo();
                }
            } else {
                ui.label("Paste a table with a header row (one column per input and per result), or open a file.");
                ui.add(
                    egui::TextEdit::multiline(&mut st.csv_text)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("aoa,mach,cl\n2.0,0.30,0.412\n..."),
                );
                ui.horizontal(|ui| {
                    if controls::button(ui, "Fit pasted table", controls::Kind::Primary).clicked() {
                        let t = st.csv_text.clone();
                        st.load_text(&t);
                    }
                    if controls::button(ui, "Open CSV file", controls::Kind::Secondary).clicked() {
                        #[cfg(target_arch = "wasm32")]
                        crate::plat::web::pick(st.inbox.clone(), ui.ctx().clone(), &["csv", "txt"]);
                        #[cfg(any(windows, target_os = "macos"))]
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Run table", &["csv", "txt"])
                            .pick_file()
                        {
                            match std::fs::read_to_string(&path) {
                                Ok(t) => {
                                    st.csv_text = t.clone();
                                    st.load_text(&t);
                                }
                                Err(e) => st.status = format!("Cannot read {}: {e}", path.display()),
                            }
                        }
                    }
                });
            }
            if !st.status.is_empty() {
                ui.label(RichText::new(&st.status).small().color(p.dim));
            }
        });

        let Some(t) = st.table.clone() else {
            return;
        };
        ui.add_space(8.0);
        let mut refit = false;
        theme::card(ui, "2. Model", |ui| {
            ui.label(RichText::new("Inputs").weak());
            ui.horizontal_wrapped(|ui| {
                for (i, h) in t.header.iter().enumerate() {
                    if i == st.output {
                        continue;
                    }
                    let mut on = st.inputs_on.get(i).copied().unwrap_or(false);
                    if ui.checkbox(&mut on, h).changed() {
                        if let Some(v) = st.inputs_on.get_mut(i) {
                            *v = on;
                        }
                        refit = true;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Output").weak());
                egui::ComboBox::from_id_salt("sg_out")
                    .selected_text(t.header[st.output].clone())
                    .show_ui(ui, |ui| {
                        for (i, h) in t.header.iter().enumerate() {
                            if ui.selectable_value(&mut st.output, i, h).changed() {
                                if let Some(v) = st.inputs_on.get_mut(i) {
                                    *v = false;
                                }
                                refit = true;
                            }
                        }
                    });
                refit |= controls::segmented(ui, &mut st.model, &["Kriging", "RBF"]);
            });
            ui.horizontal(|ui| {
                if st.model == 0 {
                    ui.label(RichText::new("Run noise").weak());
                    let mut sel = NUGGETS.iter().position(|n| *n == st.nugget).unwrap_or(0);
                    if controls::segmented(ui, &mut sel, &["exact (1e-8)", "slight (1e-4)", "noisy (1e-2)"]) {
                        st.nugget = NUGGETS[sel];
                        refit = true;
                    }
                } else {
                    ui.label(RichText::new("Ridge").weak());
                    controls::num_field(ui, &mut st.ridge, "", 0.0..=10.0);
                }
                if controls::button(ui, "Fit", controls::Kind::Primary).clicked() {
                    refit = true;
                }
            });
        });
        if refit {
            st.run_fit();
        }
        let Some(res) = &st.fit else { return };
        let f = match res {
            Ok(f) => f,
            Err(e) => {
                ui.add_space(8.0);
                ui.colored_label(p.bad, format!("Could not fit: {e}"));
                return;
            }
        };

        ui.add_space(8.0);
        theme::card(ui, "3. How far to trust it", |ui| {
            let (what, level) = verdict(f.cv.r2);
            let col = [p.good, p.warn, p.bad][level];
            ui.horizontal(|ui| {
                controls::badge(ui, what, col);
                crate::help::tip(ui, "surrogate.overview");
            });
            let cvname = if f.folds == f.x.len() {
                "leave-one-out".to_string()
            } else {
                format!("{}-fold", f.folds)
            };
            egui::Grid::new("sg_metrics").num_columns(4).striped(true).show(ui, |ui| {
                for h in ["Check", "R2", "RMSE", "Worst error"] {
                    ui.label(RichText::new(h).weak());
                }
                ui.end_row();
                ui.label(format!("Cross-validation ({cvname}, {} runs)", f.cv.n));
                ui.label(format!("{:.4}", f.cv.r2));
                ui.label(theme::fmt_num(f.cv.rmse));
                ui.label(theme::fmt_num(f.cv.max_error));
                ui.end_row();
                if let Some((_, _, m)) = &f.holdout {
                    ui.label(format!("Held-out runs ({} never seen)", m.n));
                    ui.label(format!("{:.4}", m.r2));
                    ui.label(theme::fmt_num(m.rmse));
                    ui.label(theme::fmt_num(m.max_error));
                    ui.end_row();
                }
            });
            if let Some(ls) = &f.length_scales {
                let parts: Vec<String> = f
                    .inputs
                    .iter()
                    .zip(ls)
                    .map(|(n, l)| format!("{n} {:.2}", l))
                    .collect();
                ui.label(
                    RichText::new(format!(
                        "Length scales (unit-cube inputs; small = the output reacts strongly): {}",
                        parts.join(", ")
                    ))
                    .small()
                    .color(p.dim),
                );
            }
            theme::caption(
                ui,
                "Points on the diagonal are perfect predictions. Cross-validation leaves each run out in turn and predicts it from the rest.",
                "surrogate.overview",
            );
            let (truth, pred, name, idx): (&[f64], &[f64], &str, usize) = (&f.y, &f.cv_pred, "cross-validation", 0);
            let hold = f.holdout.as_ref();
            let lo = f.y.iter().cloned().fold(f64::INFINITY, f64::min);
            let hi = f.y.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            theme::plot_scope(ui, |ui| {
                crate::theme::gplot("sg_parity")
                    .height(240.0)
                    .x_axis_label(format!("actual {}", f.output))
                    .y_axis_label("predicted")
                    .legend(egui_plot::Legend::default())
                    .show(ui, |pl| {
                        pl.line(
                            Line::new("ideal", PlotPoints::from(vec![[lo, lo], [hi, hi]]))
                                .color(p.dim),
                        );
                        pl.points(
                            Points::new(
                                name,
                                PlotPoints::from_iter(
                                    truth.iter().zip(pred).map(|(a, b)| [*a, *b]),
                                ),
                            )
                            .color(theme::series_color(idx))
                            .radius(3.0_f32),
                        );
                        if let Some((ht, hp, _)) = hold {
                            pl.points(
                                Points::new(
                                    "held out",
                                    PlotPoints::from_iter(ht.iter().zip(hp).map(|(a, b)| [*a, *b])),
                                )
                                .color(theme::series_color(1))
                                .radius(3.0_f32),
                            );
                        }
                    });
            });
        });

        ui.add_space(8.0);
        theme::card(ui, "4. Ask the model", |ui| {
            let n = f.inputs.len();
            for d in 0..n {
                let (lo, hi) = col_range(&f.x, d);
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 18.0], egui::Label::new(f.inputs[d].clone()));
                    let q = &mut st.query[d];
                    ui.add(egui::Slider::new(q, lo..=hi).clamping(egui::SliderClamping::Never));
                });
            }
            let (mean, var) = f.model.predict(&st.query);
            let sd = var.map(|v| v.max(0.0).sqrt());
            let inside = in_training_range(&f.x, &st.query);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} =", f.output)).strong());
                ui.label(RichText::new(theme::fmt_num(mean)).strong());
                if let Some(s) = sd {
                    ui.label(format!("± {} (1 sd)", theme::fmt_num(s)));
                }
                if inside {
                    controls::badge(ui, "inside the runs", p.good);
                } else {
                    controls::badge(ui, "extrapolating: do not trust", p.bad);
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Slice along").weak());
                egui::ComboBox::from_id_salt("sg_slice")
                    .selected_text(f.inputs[st.slice_var.min(n - 1)].clone())
                    .show_ui(ui, |ui| {
                        for (i, nm) in f.inputs.iter().enumerate() {
                            ui.selectable_value(&mut st.slice_var, i, nm);
                        }
                    });
            });
            let sv = st.slice_var.min(n - 1);
            let (lo, hi) = col_range(&f.x, sv);
            let mut mid = Vec::new();
            let mut up = Vec::new();
            let mut dn = Vec::new();
            for k in 0..=60 {
                let v = lo + (hi - lo) * k as f64 / 60.0;
                let mut q = st.query.clone();
                q[sv] = v;
                let (m, var) = f.model.predict(&q);
                let s = var.map_or(0.0, |v| v.max(0.0).sqrt());
                mid.push([v, m]);
                up.push([v, m + 2.0 * s]);
                dn.push([v, m - 2.0 * s]);
            }
            let slice_name = f.inputs[sv].clone();
            theme::plot_scope(ui, |ui| {
                crate::theme::gplot("sg_slice_plot")
                    .height(220.0)
                    .x_axis_label(slice_name)
                    .y_axis_label(f.output.clone())
                    .legend(egui_plot::Legend::default())
                    .show(ui, |pl| {
                        let c = theme::series_color(0);
                        pl.line(Line::new("prediction", PlotPoints::from(mid)).color(c));
                        if f.length_scales.is_some() {
                            pl.line(
                                Line::new("±2 sd", PlotPoints::from(up))
                                    .color(c.gamma_multiply(0.5))
                                    .style(egui_plot::LineStyle::dashed_loose()),
                            );
                            pl.line(
                                Line::new("±2 sd (lower)", PlotPoints::from(dn))
                                    .color(c.gamma_multiply(0.5))
                                    .style(egui_plot::LineStyle::dashed_loose()),
                            );
                        }
                        pl.points(
                            Points::new(
                                "runs",
                                PlotPoints::from_iter(
                                    f.x.iter().zip(&f.y).map(|(x, y)| [x[sv], *y]),
                                ),
                            )
                            .color(p.dim)
                            .radius(2.5_f32),
                        );
                    });
            });
            theme::caption(
                ui,
                "The slice holds the other inputs at the slider values; the dots are the runs (their other inputs differ, so they scatter around the line). Kriging also draws a ±2 sd band.",
                "surrogate.overview",
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parses_and_rejects_bad_rows() {
        let t = parse_csv("# c\na,b,y\n1,2,3\n2,3,5\n3,4,7\n4,5,9\n").unwrap();
        assert_eq!(t.header, ["a", "b", "y"]);
        assert_eq!(t.rows.len(), 4);
        assert!(parse_csv("a,y\n1,x\n2,3\n3,4\n4,5")
            .unwrap_err()
            .contains("not a number"));
        assert!(parse_csv("a,y\n1\n2,3\n3,4\n4,5")
            .unwrap_err()
            .contains("cells"));
        assert!(parse_csv("a,y\n1,2\n").unwrap_err().contains("at least 4"));
    }

    /// The demo wing: Kriging trained on 40 lattice runs predicts 25 unseen runs of CL well, and
    /// the held-out error is of the same order as the cross-validated one.
    #[test]
    fn demo_cl_is_predicted_on_held_out_runs() {
        let t = demo_table(40, 1).unwrap();
        let h = demo_table(25, 2).unwrap();
        let spec = ModelSpec::Kriging(KrigingOptions::default());
        let f = fit(&t, &[0, 1, 2, 3], 4, spec, Some(&h)).unwrap();
        let (_, _, m) = f.holdout.as_ref().unwrap();
        assert!(m.r2 > 0.98, "held-out R2 {}", m.r2);
        assert!(f.cv.r2 > 0.98, "CV R2 {}", f.cv.r2);
        assert_eq!(verdict(m.r2).1, 0);
    }
}
