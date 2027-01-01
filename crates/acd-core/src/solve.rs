//! Constraint-diagram sweep and minimum-objective design-point search.

use crate::methods::{boundary, max_wing_loading, Method};
use crate::project::Project;
use crate::sizing::{size_with, Sized};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct CurvePoint {
    pub ws: f64,
    /// Required loading from the constraints (None: infeasible).
    pub required: Option<f64>,
    pub driver: Option<String>,
    /// Per-constraint requirement, same order as the project's thrust constraints.
    pub per_constraint: Vec<Option<f64>>,
    pub objective: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DesignPoint {
    pub ws: f64,
    pub loading: f64,
    pub objective: f64,
    pub sized: Sized,
    /// Takeoff wing area (m2).
    pub wing_area: f64,
    /// Sea-level static thrust (N) or power (W).
    pub installed: f64,
    pub active: Vec<String>,
    pub per_constraint: Vec<(String, Option<f64>)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Surface {
    pub ws: Vec<f64>,
    pub loading: Vec<f64>,
    /// `objective[i * ws.len() + j]` for `loading[i]`, `ws[j]`; null where infeasible.
    pub objective: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Solution {
    pub name: String,
    pub axis_label: String,
    pub objective_label: String,
    pub constraint_names: Vec<String>,
    pub wing_loading_limit: f64,
    pub wing_loading_driver: Option<String>,
    /// Every wing-loading ceiling (name, N/m2), e.g. stall and landing.
    pub wing_loading_limits: Vec<(String, f64)>,
    pub curve: Vec<CurvePoint>,
    pub surface: Surface,
    pub design: Option<DesignPoint>,
    /// Assumptions and limitations that apply to this result.
    pub notes: Vec<String>,
    /// Run manifest (tool version, input hash, method, units). Set by [`solve_with`]; the live
    /// solves leave it empty because hashing the project would dominate their cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_info: Option<crate::run_info::RunInfo>,
    /// Tier 2 component weight buildup when the project has `[component_weights]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_weights: Option<crate::component_weights::Buildup>,
    /// Static stability and tail sizing when the project has `[stability]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stability: Option<crate::stability::StabilityReport>,
    /// Weight and balance envelope when the project has `[balance]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<crate::balance::BalanceReport>,
    /// Solar day and night energy balance when the project has `[solar]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solar: Option<crate::solar::SolarReport>,
    /// Electric and hybrid powertrain sizing when the project has `[powertrain]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub powertrain: Option<crate::powertrain::PowertrainReport>,
    /// Per-mission sizing table and envelope when the project has `[[alt_mission]]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multimission: Option<crate::multimission::MultiMissionReport>,
    /// Family variant table when the project has `[family]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<crate::family::FamilyReport>,
    /// Landing gear layout checks when the project has `[landing_gear]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing_gear: Option<crate::landing_gear::LandingGearReport>,
    /// Carrier and austere-field operations when the project has `[carrier]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<crate::carrier::CarrierReport>,
    /// Concept down-select (morphological matrix, Pugh, AHP) when the project has `[concepts]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concepts: Option<crate::concepts::ConceptsReport>,
    /// Decision log, newest first, when the project has `[[decision]]` entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decisions: Option<crate::decisions::DecisionLog>,
    /// Requirements derivation (QFD) when the project has `[qfd]`.
    pub qfd: Option<crate::qfd::QfdReport>,
    /// Supersonic wave drag, area-rule check and Mach drag table when the project has
    /// `[supersonic]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersonic: Option<crate::supersonic::SupersonicReport>,
    /// Infrared signature first look when the project has `[ir_signature]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_signature: Option<crate::ir_signature::IrSignatureReport>,
    /// Metal-against-composite structural mass, takeoff mass and cost trade when the project
    /// has `[materials]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materials: Option<crate::materials::MaterialsReport>,
    /// Catalog engine scaled to the sized rating when `[propulsion] engine` is set (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<crate::engine_catalog::EngineReport>,
    /// Payload-range and Ps charts of the sized design (see `performance.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performance: Option<crate::performance::Performance>,
    /// Loads, structures, subsystems, installation, environment and aeroelastics first looks
    /// (report only) for the tables the project has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<crate::depth::Depth>,
    /// Every check of every report-only section in one list (see `checks.rs`). Report only.
    #[serde(default)]
    pub design_checks: crate::checks::DesignChecks,
}

fn linspace(a: f64, b: f64, n: usize) -> Vec<f64> {
    if n <= 1 {
        return vec![a; n];
    }
    (0..n)
        .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
        .collect()
}

/// The stability inputs with the tail arrangement taken from `[oml] tail` when `[stability]`
/// does not set `tail_type`.
fn with_oml_tail(
    st: &crate::stability::StabilityInputs,
    p: &Project,
) -> crate::stability::StabilityInputs {
    use crate::stability::TailType;
    let mut st = st.clone();
    if st.tail_type.is_none() {
        st.tail_type = match p
            .oml
            .as_ref()
            .and_then(|o| o.get("tail"))
            .and_then(|v| v.as_str())
        {
            Some("t_tail") => Some(TailType::TTail),
            Some("v_tail") => Some(TailType::VTail),
            Some("cruciform") => Some(TailType::Cruciform),
            Some("twin_fin" | "h_tail") => Some(TailType::TwinFin),
            Some("conventional") => Some(TailType::Conventional),
            _ => None,
        };
    }
    st
}

/// The `[stability]` method is a wing with an aft tail. For any other arrangement the report has
/// to say that first, because its numbers come out the same whatever the arrangement.
fn flag_arrangement(r: &mut crate::stability::StabilityReport, kind: crate::layout::LayoutKind) {
    if !crate::configurations::has_aft_tail(kind) {
        r.notes.insert(0, stability_does_not_apply(kind));
    }
}

fn stability_does_not_apply(kind: crate::layout::LayoutKind) -> String {
    format!(
        "Stability check does not apply to this arrangement ({}): it assumes a wing with an aft tail, so ignore its tail areas, neutral point and static margin.",
        kind.label()
    )
}

/// Solve with the method stored in the project (`p.method`).
pub fn solve(p: &Project) -> Solution {
    solve_with(p, p.method)
}

/// Evaluate the same project under several methods in parallel, for overlaying on one diagram.
/// Results are in the order of `methods`; each solution has its own per-constraint curves.
pub fn solve_methods(p: &Project, methods: &[Method]) -> Vec<(Method, Solution)> {
    methods.par_iter().map(|&m| (m, solve_with(p, m))).collect()
}

/// Solve under an explicit method (ignoring `p.method`). With `[supersonic] feed_constraints`
/// the wave drag of the area distribution is added to the high-speed constraints and the wing
/// area is iterated (see `solve_fed`).
pub fn solve_with(p: &Project, method: Method) -> Solution {
    let mut sol = solve_live_with(p, method);
    sol.complete_stability(p);
    sol.run_info = Some(crate::run_info::RunInfo::for_project(p, method));
    sol
}

/// [`solve`] without the vortex-lattice stability cross-check: for sliders, sweeps and
/// optimizer inner loops. Call [`Solution::complete_stability`] to add it.
pub fn solve_live(p: &Project) -> Solution {
    solve_live_with(p, p.method)
}

/// [`solve_methods`] without the stability cross-check; see [`solve_live`].
pub fn solve_methods_live(p: &Project, methods: &[Method]) -> Vec<(Method, Solution)> {
    methods
        .par_iter()
        .map(|&m| (m, solve_live_with(p, m)))
        .collect()
}

/// [`solve_with`] without the stability cross-check; see [`solve_live`].
pub fn solve_live_with(p: &Project, method: Method) -> Solution {
    match p.supersonic.as_ref().filter(|s| s.feed_constraints) {
        Some(s) => solve_fed(p, method, s),
        None => solve_core(p, method),
    }
}

/// Fixed-point loop for `[supersonic] feed_constraints`: the wave-drag coefficient is the drag
/// area `D/q` over the wing area, and the wing area comes from the sized design, so solve,
/// evaluate `CD_wave(M)` of every Mach-bearing constraint on that wing area, add it to the
/// constraint's `cdr` and solve again until the wing area settles.
fn solve_fed(p: &Project, method: Method, s: &crate::supersonic::SupersonicInputs) -> Solution {
    let (_, mut sol, note) = feed_loop(p, method, s);
    sol.notes.push(note);
    sol
}

/// The project with the wave drag of `[supersonic] feed_constraints` baked into the `cdr` of
/// each Mach-bearing constraint (at the wing area of the baseline sized design) and the flag
/// cleared, plus a one-line description. Optimizers that move the wing area (MDO) use these
/// coefficients as they are, frozen at the baseline design. `None` when the feed is off.
pub fn bake_supersonic_feed(p: &Project) -> Option<(Project, String)> {
    let s = p.supersonic.as_ref().filter(|s| s.feed_constraints)?;
    let (mut q, _, note) = feed_loop(p, p.method, s);
    if let Some(sup) = q.supersonic.as_mut() {
        sup.feed_constraints = false;
        sup.feed_optimized = false;
    }
    Some((q, note))
}

fn feed_loop(
    p: &Project,
    method: Method,
    s: &crate::supersonic::SupersonicInputs,
) -> (Project, Solution, String) {
    let mut sol = solve_core(p, method);
    let mut best = p.clone();
    let mut applied: Vec<(String, f64, f64)> = vec![];
    let mut settled = false;
    let mut last_area = sol.design.as_ref().map(|d| d.wing_area);
    for _ in 0..8 {
        let Some(area) = last_area else { break };
        let mut full = s.clone();
        full.ref_area = Some(crate::units::Qty(area));
        // One analysis for the optimized-to-input E_WD ratio; the Mach points come from `mach`.
        let ratio = if s.feed_optimized {
            match crate::supersonic::analyse(
                &full,
                &crate::supersonic::SupersonicContext { wing_area: area },
            ) {
                Ok(r) => r.optimization.map_or(1.0, |o| o.ewd_optimized / s.ewd),
                Err(_) => 1.0,
            }
        } else {
            1.0
        };
        let mut q = p.clone();
        applied.clear();
        for c in q.constraints.iter_mut().filter(|c| c.enabled) {
            let Some(m) = c.flight_mach() else { continue };
            let mut one = s.clone();
            one.optimize = None;
            one.feed_optimized = false;
            one.mach = vec![m];
            one.ref_area = Some(crate::units::Qty(area));
            let Ok(r) = crate::supersonic::analyse(
                &one,
                &crate::supersonic::SupersonicContext { wing_area: area },
            ) else {
                break;
            };
            let cd = r.mach_table.first().map_or(0.0, |t| t.cd_wave) * ratio;
            if cd > 0.0 {
                c.cdr += cd;
                applied.push((c.name.clone(), m, cd));
            }
        }
        sol = solve_core(&q, method);
        best = q;
        let new_area = sol.design.as_ref().map(|d| d.wing_area);
        settled = matches!((new_area, last_area), (Some(a), Some(b)) if (a - b).abs() <= 1e-4 * b);
        last_area = new_area;
        if settled || new_area.is_none() {
            break;
        }
    }
    let note = if applied.is_empty() {
        "Supersonic feed: no constraint has a Mach number with wave drag, so the diagram is unchanged.".to_string()
    } else {
        let list: Vec<String> = applied
            .iter()
            .map(|(n, m, cd)| format!("{n} (Mach {m:.2}, +{cd:.4})"))
            .collect();
        format!(
            "Supersonic wave drag added to the drag of {} constraint(s) at the sized wing area{}: {}.{}",
            applied.len(),
            if s.feed_optimized { ", with the optimized body's E_WD" } else { "" },
            list.join("; "),
            if settled { "" } else { " The wing area did not settle within 8 passes." }
        )
    };
    (best, sol, note)
}

fn solve_core(p: &Project, method: Method) -> Solution {
    // Layout applied once: effective aero, constraints (+ STOL rolls) and weight deltas.
    let res = p.resolve();
    let (aero, cons, lay) = (&res.aero, &res.constraints, &res.layout);
    let bound = |ws: f64| lay.apply_floor(boundary(method, cons, aero, &p.propulsion, ws));
    let size = |ws: f64, loading: f64| {
        size_with(
            &p.masses,
            &p.weight_model,
            lay,
            &p.mission,
            aero,
            ws,
            loading,
        )
    };
    let (ws_cap, cap_driver) = max_wing_loading(method, cons, aero, &p.propulsion);
    let ws_hi = p.sweep.ws_max.0.min(ws_cap);
    let ws_grid = linspace(
        p.sweep.ws_min.0,
        ws_hi.max(p.sweep.ws_min.0 * 1.0001),
        p.sweep.n_ws,
    );

    let mut names: Vec<String> = cons
        .iter()
        .filter(|c| !c.is_wing_loading_limit())
        .map(|c| c.name.clone())
        .collect();
    if let Some((n, _)) = &lay.hover_floor {
        names.push(n.clone());
    }

    let eval_obj = |ws: f64, req: Option<f64>| -> Option<f64> {
        let r = req?;
        size(ws, r).map(|s| s.objective(p.objective))
    };
    // The mission depends only on W/S: integrate it once per wing-loading column.
    let fuel_fracs: Vec<f64> = ws_grid
        .par_iter()
        .map(|&ws| {
            crate::mission::fuel_fraction(&p.mission, aero, ws, p.masses.fuel_reserve_factor)
                .fuel_fraction
        })
        .collect();

    // Boundary curve (parallel over wing loading).
    let curve: Vec<CurvePoint> = ws_grid
        .par_iter()
        .map(|&ws| {
            let b = bound(ws);
            CurvePoint {
                ws,
                required: b.required,
                driver: b.driver,
                per_constraint: b.per_constraint.iter().map(|(_, v)| *v).collect(),
                objective: eval_obj(ws, b.required),
            }
        })
        .collect();

    // Surface over (loading, ws).
    let max_req = curve
        .iter()
        .filter_map(|c| c.required)
        .fold(0.0_f64, f64::max);
    let l_max = p
        .sweep
        .loading_max
        .unwrap_or(if max_req > 0.0 { 1.4 * max_req } else { 1.0 });
    let l_grid = linspace(l_max / p.sweep.n_loading as f64, l_max, p.sweep.n_loading);
    // Indexed parallel collect writes every cell straight into the output buffer (no serial
    // zero-fill, no per-row allocation); `with_min_len` keeps tasks coarse enough to pay for themselves.
    let nx = ws_grid.len();
    let cells = nx * l_grid.len();
    let grid: Vec<Option<f64>> = (0..cells)
        .into_par_iter()
        .with_min_len(4096)
        .map(|k| {
            let (i, j) = (k / nx, k % nx);
            let l = l_grid[i];
            match curve[j].required {
                Some(r) if l >= r => crate::sizing::size_core(
                    &p.masses,
                    &p.weight_model,
                    lay,
                    fuel_fracs[j],
                    aero,
                    ws_grid[j],
                    l,
                )
                .map(|s| s.objective(p.objective)),
                _ => None,
            }
        })
        .collect();
    let surface = Surface {
        ws: ws_grid.clone(),
        loading: l_grid,
        objective: grid,
    };

    // Minimum along the boundary, refined with golden-section search.
    let f = |ws: f64| -> f64 {
        let b = bound(ws);
        eval_obj(ws, b.required).unwrap_or(f64::INFINITY)
    };
    let best_i = curve
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.objective.map(|o| (i, o)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i);

    let wing_loading_limits: Vec<(String, f64)> = cons
        .iter()
        .filter_map(
            |c| match crate::methods::evaluate(method, c, aero, &p.propulsion, 1.0) {
                crate::constraints::Limit::MaxWingLoading(w) => Some((c.name.clone(), w)),
                _ => None,
            },
        )
        .collect();
    let design = best_i.and_then(|i| {
        let lo = ws_grid[i.saturating_sub(1)];
        let hi = ws_grid[(i + 1).min(ws_grid.len() - 1)];
        let (mut a, mut b) = (lo, hi);
        let gr = 0.618_033_988_749_895;
        let (mut c, mut d) = (b - gr * (b - a), a + gr * (b - a));
        let (mut fc, mut fd) = (f(c), f(d));
        // The feasible region can end inside the bracket (a ceiling or lift-coefficient limit that
        // goes impossible beyond some wing loading), with the best design right at that edge. The
        // search then converges onto the edge, and its final midpoint can land just past it, so the
        // best feasible point seen along the way is kept rather than only the last midpoint.
        let mut best = (ws_grid[i], curve[i].objective.unwrap_or(f64::INFINITY));
        for (x, fx) in [(c, fc), (d, fd)] {
            if fx < best.1 {
                best = (x, fx);
            }
        }
        for _ in 0..80 {
            if fc < fd {
                b = d;
                d = c;
                fd = fc;
                c = b - gr * (b - a);
                fc = f(c);
                if fc < best.1 {
                    best = (c, fc);
                }
            } else {
                a = c;
                c = d;
                fc = fd;
                d = a + gr * (b - a);
                fd = f(d);
                if fd < best.1 {
                    best = (d, fd);
                }
            }
        }
        let mid = 0.5 * (a + b);
        // The converged midpoint, unless something seen along the way was better (or it fell
        // outside the feasible region).
        let ws = if f(mid) <= best.1 { mid } else { best.0 };
        let bd = bound(ws);
        let req = bd.required?;
        let sized = size(ws, req)?;
        // Thrust or power constraints at the required loading, then the wing-loading limits the
        // design point sits on (stall, landing): both stop the design from improving.
        let active = bd
            .per_constraint
            .iter()
            .filter(|(_, v)| v.is_some_and(|v| v >= req * 0.995))
            .map(|(n, _)| n.clone())
            .chain(
                wing_loading_limits
                    .iter()
                    .filter(|(_, limit)| ws >= limit * 0.995)
                    .map(|(n, _)| n.clone()),
            )
            .collect();
        let w_n = sized.w0 * crate::atmosphere::G0;
        Some(DesignPoint {
            ws,
            loading: req,
            objective: sized.objective(p.objective),
            wing_area: w_n / ws,
            installed: req * w_n,
            active,
            per_constraint: bd.per_constraint,
            sized,
        })
    });

    let mut notes = Vec::new();
    if let Some(c) = &p.aero_cfd {
        notes.extend(c.notes());
    }
    if let Some(b) = &p.aero_buildup {
        notes.extend(crate::aero_buildup::oswald_note(
            b.aspect_ratio,
            b.le_sweep_deg,
        ));
    }
    {
        use crate::method_registry as reg;
        let mut warn = Vec::new();
        if let Some(hb) = p.aero.ground_effect_h_over_b {
            warn.extend(reg::check_range(
                reg::GROUND_EFFECT,
                &[("ground_effect_h_over_b", hb)],
            ));
        }
        if p.aero_buildup.is_some() {
            let top = p
                .constraints
                .iter()
                .filter(|c| c.enabled)
                .filter_map(|c| c.flight_mach())
                .fold(f64::NEG_INFINITY, f64::max);
            if top.is_finite() {
                warn.extend(reg::check_range(reg::WAVE_DRAG, &[("mach", top)]));
            }
        }
        if let (crate::weights::WeightModel::Fitted { class, .. }, Some(d)) =
            (&p.weight_model, &design)
        {
            let id = match class {
                crate::weights::FittedClass::JetAirliner => "weight_fitted_airliner",
                crate::weights::FittedClass::JetTrainer => "weight_fitted_trainer",
                crate::weights::FittedClass::SingleTurboprop => "weight_fitted_turboprop",
            };
            warn.extend(reg::check_range(id, &[("w0_kg", d.sized.w0)]));
        }
        if let (crate::weights::WeightModel::TorenbeekTransport(_), Some(d)) =
            (&p.weight_model, &design)
        {
            warn.extend(reg::check_range(
                reg::TRANSPORT_BUILDUP,
                &[("w0_kg", d.sized.w0)],
            ));
        }
        notes.extend(
            warn.into_iter()
                .map(|w| format!("Range warning: {}", w.message)),
        );
    }
    if let Some(d) = &design {
        notes.extend(crate::weight_confidence::notes(
            p, lay, aero, d.ws, d.loading, &d.sized,
        ));
    }
    if p.layout.kind != crate::layout::LayoutKind::Conventional
        && p.layout
            .kind
            .description()
            .to_lowercase()
            .contains("placeholder")
    {
        notes.push(format!(
            "Placeholder values: the {} layout factors are partly placeholders (see the Layout tab for sources). Treat results as a first look, not a validated trade.",
            p.layout.kind.label().to_lowercase()
        ));
    }
    if p.propulsion.is_propeller()
        && p.constraints.iter().any(|c| {
            c.enabled
                && matches!(
                    c.kind,
                    crate::constraints::ConstraintKind::TakeoffRoll { .. }
                )
        })
    {
        notes.push("Takeoff power uses the cruise propeller efficiency at 0.7 V_TO. Static and low-speed efficiency is lower, so the takeoff power loading is optimistic.".to_string());
    }
    if let Some(t) = &p.technology {
        if t.has_component_factors()
            && !p.weight_model.is_simple()
            && !matches!(
                p.weight_model,
                crate::weights::WeightModel::TorenbeekTransport(_)
            )
        {
            notes.push("Technology component factors apply to the simple weight model and to the reference-loading corrections only; the statistical regression already carries its own technology level. The growth margin applies to every model.".to_string());
        }
    }
    if let (Some(t), Some(d)) = (&p.technology, &design) {
        if t.growth_margin > 0.0 {
            notes.push(format!(
                "Empty weight includes a {:.1} percent weight-growth margin ({:.0} kg), Raymer sec. 15.3; PDF and Excel weight tables show it inside \"other empty\".",
                100.0 * t.growth_margin,
                d.sized.growth
            ));
        }
    }
    let component_weights = p.component_weights.as_ref().and_then(|cw| {
        let cw = match (&design, cw.from_sizing) {
            (Some(d), _) => cw.with_sizing(d.sized.w0, d.wing_area, d.installed, p.propulsion.is_propeller()),
            (None, true) => {
                notes.push("Component weight buildup skipped: no feasible design point to take weight and area from.".to_string());
                return None;
            }
            (None, false) => cw.clone(),
        };
        let mut cw = cw;
        if cw.method == crate::component_weights::CwMethod::Structures {
            // The structures entry reads the project's [structures] and [loads] tables unless the
            // method inputs carry their own, and the design's clean CLmax for the gust line.
            if let (Some(s), false) = (&p.structures, cw.inputs.contains_key("structures")) {
                if let Ok(v) = toml::Value::try_from(s) {
                    cw.inputs.insert("structures".into(), v);
                }
            }
            if let (Some(l), false) = (&p.loads, cw.inputs.contains_key("loads")) {
                if let Ok(v) = toml::Value::try_from(l) {
                    cw.inputs.insert("loads".into(), v);
                }
            }
            if cw.from_sizing {
                cw.inputs
                    .insert("cl_max".into(), toml::Value::Float(aero.cl_max_clean));
            }
        }
        match cw.estimate() {
            Ok(mut b) => {
                b.apply_technology(&p.technology.unwrap_or_default());
                Some(b)
            }
            Err(e) => {
                notes.push(format!("Component weight buildup failed: {e}"));
                None
            }
        }
    });
    let stability = p.stability.as_ref().and_then(|st| match &design {
        Some(d) => match crate::stability::analyse_live(&with_oml_tail(st, p), d.wing_area) {
            Ok(r) => Some(r),
            Err(e) => {
                notes.push(format!("Stability check failed: {e}"));
                None
            }
        },
        None => {
            notes.push(
                "Stability check skipped: no feasible design point to take the wing area from."
                    .to_string(),
            );
            None
        }
    });
    let stability = stability.map(|mut r| {
        flag_arrangement(&mut r, p.layout.kind);
        r
    });
    if stability.is_some() && !crate::configurations::has_aft_tail(p.layout.kind) {
        notes.push(stability_does_not_apply(p.layout.kind));
    }
    let balance = p.balance.as_ref().and_then(|b| match &design {
        Some(d) => {
            let ctx = crate::balance::BalanceContext {
                empty_kg: d.sized.empty,
                payload_kg: d.sized.payload,
                fuel_kg: d.sized.fuel,
                fuel_reserve_factor: p.masses.fuel_reserve_factor,
                cl_max_landing: aero.cl_max_landing,
                wing_area: d.wing_area,
                stability: match (&p.stability, &stability) {
                    (Some(si), Some(sr)) => Some((si, sr)),
                    _ => None,
                },
            };
            match crate::balance::analyse(b, &ctx) {
                Ok(r) => Some(r),
                Err(e) => {
                    notes.push(format!("Weight and balance failed: {e}"));
                    None
                }
            }
        }
        None => {
            notes.push(
                "Weight and balance skipped: no feasible design point to take the masses from."
                    .to_string(),
            );
            None
        }
    });
    let solar = p.solar.as_ref().and_then(|s| match &design {
        Some(d) => {
            let ctx = crate::solar::SolarContext {
                w0_kg: d.sized.w0,
                fuel_kg: d.sized.fuel,
                wing_area: d.wing_area,
                cd0: aero.cd0,
                k1: aero.k1,
                k2: aero.k2,
                cl_max_clean: aero.cl_max_clean,
            };
            match crate::solar::analyse(s, &ctx) {
                Ok(r) => Some(r),
                Err(e) => {
                    notes.push(format!("Solar energy balance failed: {e}"));
                    None
                }
            }
        }
        None => {
            notes.push(
                "Solar energy balance skipped: no feasible design point to take the mass and wing area from."
                    .to_string(),
            );
            None
        }
    });
    let multimission = design.as_ref().and_then(|d| {
        crate::multimission::analyse(
            &p.mission,
            &p.alt_mission,
            &p.masses,
            &p.weight_model,
            lay,
            aero,
            d.ws,
            d.loading,
        )
    });
    let family = p.family.as_ref().zip(design.as_ref()).map(|(f, d)| {
        let base = crate::family::Base {
            ws: d.ws,
            loading: d.loading,
            sized: &d.sized,
        };
        crate::family::analyse(
            f,
            &p.mission,
            &p.masses,
            &p.weight_model,
            lay,
            aero,
            &base,
            ws_cap,
            &|ws| bound(ws).required,
        )
    });
    let landing_gear = p.landing_gear.as_ref().and_then(|g| match &design {
        Some(d) => {
            let ctx = crate::landing_gear::LandingGearContext {
                weight_kg: d.sized.w0,
                balance_cg: balance
                    .as_ref()
                    .map(|b| (b.forward_most.station, b.aft_most.station)),
                span: stability.as_ref().map(|s| s.span),
            };
            match crate::landing_gear::analyse(g, &ctx) {
                Ok(r) => Some(r),
                Err(e) => {
                    notes.push(format!("Landing gear check failed: {e}"));
                    None
                }
            }
        }
        None => {
            notes.push(
                "Landing gear check skipped: no feasible design point to take the mass from."
                    .to_string(),
            );
            None
        }
    });
    let carrier = p.carrier.as_ref().and_then(|c| match &design {
        Some(d) => {
            let (thrust_n, power_w) = if p.propulsion.is_propeller() {
                (None, d.installed)
            } else {
                (Some(d.installed), 0.0)
            };
            let ctx = crate::carrier::CarrierContext {
                weight_kg: d.sized.w0,
                wing_area: d.wing_area,
                thrust_n,
                power_w,
                prop_eta: p.propulsion.eta_at(0.0),
                cd0_takeoff: aero.cd0 + aero.delta_cd0_takeoff,
                k1: aero.k1,
                k2: aero.k2,
                cl_max_takeoff: aero.cl_max_takeoff,
                cl_max_landing: aero.cl_max_landing,
                gear_main_wheel_design_kg: landing_gear.as_ref().map(|g| g.main_wheel_design_kg),
                gear_tire_pressure_kpa: p.landing_gear.as_ref().map(|g| g.main_tire_pressure_kpa),
                gear_stroke_m: p
                    .landing_gear
                    .as_ref()
                    .and_then(|g| g.strut_stroke.map(|s| s.0)),
                gear_overturn_deg: landing_gear.as_ref().map(|g| g.overturn_deg),
            };
            match crate::carrier::analyse(c, &ctx) {
                Ok(r) => Some(r),
                Err(e) => {
                    notes.push(format!("Carrier operations check failed: {e}"));
                    None
                }
            }
        }
        None => {
            notes.push(
                "Carrier operations check skipped: no feasible design point to take the mass from."
                    .to_string(),
            );
            None
        }
    });
    let decisions = crate::decisions::report(&p.decision);
    let concepts = p
        .concepts
        .as_ref()
        .and_then(|c| match crate::concepts::analyse(c) {
            Ok(r) => Some(r),
            Err(e) => {
                notes.push(format!("Concept down-select failed: {e}"));
                None
            }
        });
    let qfd = p.qfd.as_ref().and_then(|q| match crate::qfd::analyse(q) {
        Ok(r) => Some(r),
        Err(e) => {
            notes.push(format!("QFD derivation failed: {e}"));
            None
        }
    });
    let supersonic = p.supersonic.as_ref().and_then(|s| {
        let wing_area = match (&design, s.ref_area) {
            (Some(d), _) => d.wing_area,
            (None, Some(a)) => a.0,
            (None, None) => {
                notes.push(
                    "Supersonic check skipped: no feasible design point to take the wing area from."
                        .to_string(),
                );
                return None;
            }
        };
        match crate::supersonic::analyse(s, &crate::supersonic::SupersonicContext { wing_area }) {
            Ok(r) => Some(r),
            Err(e) => {
                notes.push(format!("Supersonic check failed: {e}"));
                None
            }
        }
    });
    let ir_signature = p.ir_signature.as_ref().and_then(|s| {
        let cruise = p.mission.iter().find_map(|seg| match seg {
            crate::mission::Segment::Cruise {
                altitude,
                mach,
                speed,
                ..
            } => {
                let m = mach.or_else(|| {
                    speed.map(|v| v.0 / crate::atmosphere::isa(altitude.0).sound_speed)
                })?;
                Some((altitude.0, m))
            }
            _ => None,
        });
        let (sls_thrust_n, weight_kg) = match &design {
            Some(d) => (
                (!p.propulsion.is_propeller()).then_some(d.installed),
                d.sized.w0,
            ),
            None => (None, 0.0),
        };
        let ctx = crate::ir_signature::IrSignatureContext {
            cruise,
            engines: p.installation.as_ref().map(|i| i.engines),
            sls_thrust_n,
            weight_kg,
        };
        match crate::ir_signature::analyse(s, &ctx) {
            Ok(r) => Some(r),
            Err(e) => {
                notes.push(format!("IR signature check failed: {e}"));
                None
            }
        }
    });
    let powertrain = p.powertrain.as_ref().and_then(|t| match &design {
        Some(d) => {
            let ctx = crate::powertrain::PowertrainContext {
                w0_kg: d.sized.w0,
                empty_kg: d.sized.empty,
                engine_kg: d.sized.engine,
                payload_kg: d.sized.payload,
                fuel_kg: d.sized.fuel,
                ws: d.ws,
                installed_w: d.installed,
                fuel_reserve_factor: p.masses.fuel_reserve_factor,
                aero,
                propulsion: &p.propulsion,
                segments: &p.mission,
                baseline: &d.sized.mission,
            };
            match crate::powertrain::analyse(t, &ctx) {
                Ok(r) => Some(r),
                Err(e) => {
                    notes.push(format!("Powertrain sizing failed: {e}"));
                    None
                }
            }
        }
        None => {
            notes.push(
                "Powertrain sizing skipped: no feasible design point to take the masses and power from."
                    .to_string(),
            );
            None
        }
    });
    let engine = crate::engine_catalog::report(p, design.as_ref()).and_then(|r| match r {
        Ok(r) => Some(r),
        Err(e) => {
            notes.push(format!("Engine selection: {e}"));
            None
        }
    });
    let performance = design.as_ref().map(|d| {
        crate::performance::analyse(
            &p.mission,
            p.masses.fuel_reserve_factor,
            aero,
            &p.propulsion,
            d,
            p.performance.as_ref(),
            &mut notes,
        )
    });
    let mut sol = Solution {
        name: p.name.clone(),
        performance,
        depth: None,
        design_checks: Default::default(),
        notes,
        run_info: None,
        component_weights,
        stability,
        balance,
        solar,
        powertrain,
        multimission,
        family,
        landing_gear,
        carrier,
        concepts,
        decisions,
        qfd,
        supersonic,
        ir_signature,
        materials: None,
        engine,
        axis_label: p.propulsion.axis_label().to_string(),
        objective_label: p.objective.label().to_string(),
        constraint_names: names,
        wing_loading_limit: ws_cap,
        wing_loading_driver: cap_driver,
        wing_loading_limits,
        curve,
        surface,
        design,
    };
    for r in crate::infeasible::why(&sol) {
        sol.notes.push(format!("No feasible design: {r}"));
    }
    sol.depth = crate::depth::analyse(p, &sol);
    match materials_report(p, &sol) {
        Some(Ok(r)) => sol.materials = Some(r),
        Some(Err(e)) => sol.notes.push(format!("Materials trade failed: {e}")),
        None => {}
    }
    sol.design_checks = crate::checks::collect(&sol);
    sol
}

/// Materials trade for the sized design; needs the V-n limit load factor from `[loads]` when
/// `[structures]` does not give `n_limit`.
fn materials_report(
    p: &Project,
    sol: &Solution,
) -> Option<Result<crate::materials::MaterialsReport, String>> {
    let inp = p.materials.as_ref()?;
    let Some(d) = sol.design.as_ref() else {
        return Some(Err("no feasible design point to take the mass from".into()));
    };
    let default_spec;
    let spec = match &p.structures {
        Some(s) => s,
        None => {
            default_spec = crate::structures::StructuresSpec::default();
            &default_spec
        }
    };
    let n_limit = p
        .loads
        .as_ref()
        .and_then(|l| {
            l.vn(
                d.sized.w0 * crate::atmosphere::G0,
                d.wing_area,
                p.aero.cl_max_clean,
                0.8,
            )
            .ok()
        })
        .map(|v| v.n_limit_pos);
    let ctx = crate::materials::MaterialsContext {
        w0_kg: d.sized.w0,
        payload_kg: d.sized.payload,
        wing_area_m2: d.wing_area,
        n_limit,
        structures: spec,
        structures_given: p.structures.is_some(),
    };
    Some(crate::materials::analyse(inp, &ctx))
}

impl Solution {
    /// Add the vortex-lattice cross-check to the stability report of a live solve (see
    /// [`solve_live`]). The lattice runs at the sized design's wing area and is memoised per
    /// geometry. Does nothing when there is no stability table, no design, or the report
    /// already has the cross-check.
    pub fn complete_stability(&mut self, p: &Project) {
        let (Some(st), Some(d)) = (&p.stability, &self.design) else {
            return;
        };
        if self.stability.as_ref().is_none_or(|r| r.vlm.is_some()) {
            return;
        }
        if let Ok(mut full) = crate::stability::analyse(&with_oml_tail(st, p), d.wing_area) {
            flag_arrangement(&mut full, p.layout.kind);
            self.stability = Some(full);
        }
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    fn project() -> Project {
        Project::from_toml(include_str!("../../../examples/aero_buildup_fighter.toml")).unwrap()
    }

    #[test]
    fn live_solve_skips_the_lattice_and_completion_adds_it() {
        let p = project();
        let mut live = solve_live(&p);
        let st = live.stability.as_ref().expect("fighter has [stability]");
        assert!(st.vlm.is_none(), "live solve must not run the lattice");
        let full = solve(&p);
        let fst = full.stability.as_ref().unwrap();
        assert!(fst.vlm.is_some(), "solve keeps the cross-check");
        live.complete_stability(&p);
        assert_eq!(live.stability, full.stability);
        // Same design either way.
        assert_eq!(
            live.design.as_ref().map(|d| d.sized.w0),
            full.design.as_ref().map(|d| d.sized.w0)
        );
    }
}
