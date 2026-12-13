//! Builds the full engineering design report from a solved project.
//!
//! Every section reads from the existing `acd-core` modules. Sections whose module has not
//! landed yet get a `Hook` block that names the module that fills it in.

use super::model::*;
use crate::view::ReportInput;
use acd_core::atmosphere::{isa, isa_offset, G0};
use acd_core::constraints::{ConstraintKind as K, Limit, StallConfig};
use acd_core::layout::LayoutKind;
use acd_core::methods::{self, Method};
use acd_core::mission::Segment;
use acd_core::pareto::Metric;
use acd_core::propulsion::Propulsion;
use acd_core::solve::{solve, DesignPoint};
use acd_core::units::Dim;
use acd_core::weights::{roskam_we_kg, RaymerClass, RoskamClass, WeightModel};
use acd_core::{Project, Solution};

type Rows = Vec<Vec<String>>;

pub fn g(v: f64) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if !(1.0e-3..1.0e6).contains(&a) {
        format!("{v:.3e}")
    } else if a >= 1000.0 {
        format!("{v:.0}")
    } else if a >= 100.0 {
        format!("{v:.1}")
    } else if a >= 10.0 {
        format!("{v:.2}")
    } else if a >= 1.0 {
        format!("{v:.3}")
    } else {
        format!("{v:.4}")
    }
}

fn item(name: &str, sym: &str, val: String, unit: &str, src: &str) -> Vec<String> {
    vec![name.into(), sym.into(), val, unit.into(), src.into()]
}
const ITEM_H: [&str; 5] = ["Item", "Symbol", "Value", "Unit", "Source / method"];

struct Cx<'a> {
    r: &'a ReportInput<'a>,
    p: &'a Project,
    s: &'a Solution,
    d: Option<&'a DesignPoint>,
    res: acd_core::project::Resolved,
}

impl<'a> Cx<'a> {
    fn u(&self, dim: Dim, si: f64) -> (String, &'static str) {
        let (v, u) = self.r.units.show(dim, si);
        (g(v), u)
    }
    fn prop(&self) -> bool {
        self.p.propulsion.is_propeller()
    }
    fn eta(&self) -> f64 {
        match &self.p.propulsion {
            Propulsion::Propeller { eta, .. } => *eta,
            _ => 1.0,
        }
    }
    /// Thrust available (N) and drag (N) at altitude h, speed v for the design aircraft.
    fn thrust_drag(&self, h: f64, v: f64) -> Option<(f64, f64, f64)> {
        let d = self.d?;
        let a = isa(h);
        let m = v / a.sound_speed;
        let alpha = self.p.propulsion.alpha_atm(&a, m);
        let w = d.sized.w0 * G0;
        let q = 0.5 * a.density * v * v;
        let cl = w / (q * d.wing_area);
        let aero = &self.res.aero;
        let cd = aero.cd0 + aero.k1 * cl * cl + aero.k2 * cl;
        let drag = q * d.wing_area * cd;
        let ta = if self.prop() {
            self.eta() * d.installed * alpha / v.max(1.0)
        } else {
            d.installed * alpha
        };
        Some((ta, drag, cl))
    }
    /// Best rate of climb (m/s) and speed (m/s) at altitude `h`.
    fn roc_max(&self, h: f64) -> Option<(f64, f64)> {
        let d = self.d?;
        let a = isa(h);
        let w = d.sized.w0 * G0;
        let vs = (2.0 * w / d.wing_area / (a.density * self.res.aero.cl_max_clean)).sqrt();
        let mut best = (f64::MIN, vs);
        for i in 0..200 {
            let v = vs * 1.05 + i as f64 * (a.sound_speed * 2.5 - vs * 1.05) / 200.0;
            if let Some((t, dr, _)) = self.thrust_drag(h, v) {
                let roc = (t - dr) * v / w;
                if roc > best.0 {
                    best = (roc, v);
                }
            }
        }
        Some(best)
    }
}

fn kind_name(k: &K) -> &'static str {
    match k {
        K::Cruise { .. } => "Cruise",
        K::Turn { .. } => "Sustained turn",
        K::Climb { .. } => "Climb rate",
        K::SpecificExcessPower { .. } => "Specific excess power",
        K::ClimbGradient { .. } => "Climb gradient",
        K::BalancedField { .. } => "Balanced field",
        K::TakeoffRoll { .. } => "Takeoff ground roll",
        K::LandingRoll { .. } => "Landing roll",
        K::Stall { .. } => "Stall speed",
    }
}

/// (altitude m, mach, speed m/s, n, description)
fn kind_cond(k: &K, a_sound: f64) -> (f64, Option<f64>, Option<f64>, f64, String) {
    let ms = |m: &Option<f64>, s: &Option<acd_core::units::Speed>| match (m, s) {
        (Some(m), _) => (Some(*m), Some(m * a_sound)),
        (None, Some(v)) => (Some(v.0 / a_sound), Some(v.0)),
        _ => (None, None),
    };
    match k {
        K::Cruise {
            altitude,
            mach,
            speed,
        } => {
            let (m, v) = ms(mach, speed);
            (
                altitude.0,
                m,
                v,
                1.0,
                "Steady level flight, dW/dt = 0, n = 1".into(),
            )
        }
        K::Turn {
            altitude,
            mach,
            speed,
            n,
        } => {
            let (m, v) = ms(mach, speed);
            (
                altitude.0,
                m,
                v,
                *n,
                format!("Sustained level turn at n = {n}, Ps = 0"),
            )
        }
        K::Climb {
            altitude,
            mach,
            speed,
            rate,
        } => {
            let (m, v) = ms(mach, speed);
            (
                altitude.0,
                m,
                v,
                1.0,
                format!("Steady climb at {:.2} m/s", rate.0),
            )
        }
        K::SpecificExcessPower {
            altitude,
            mach,
            speed,
            n,
            ps,
        } => {
            let (m, v) = ms(mach, speed);
            (
                altitude.0,
                m,
                v,
                *n,
                format!("Specific excess power {:.1} m/s at n = {n}", ps.0),
            )
        }
        K::ClimbGradient {
            altitude,
            gradient,
            speed_factor,
            configuration,
            ..
        } => (
            altitude.0,
            None,
            None,
            1.0,
            format!(
                "Climb gradient {:.2} % at {speed_factor} Vs ({})",
                gradient * 100.0,
                cfg(*configuration)
            ),
        ),
        K::BalancedField {
            altitude,
            distance,
            engines,
            ..
        } => (
            altitude.0,
            None,
            None,
            1.0,
            format!(
                "Balanced field length {:.0} m, {engines} engines",
                distance.0
            ),
        ),
        K::TakeoffRoll {
            altitude,
            distance,
            mu,
            ..
        } => (
            altitude.0,
            None,
            None,
            1.0,
            format!("Ground roll {:.0} m, rolling friction {mu}", distance.0),
        ),
        K::LandingRoll {
            altitude, distance, ..
        } => (
            altitude.0,
            None,
            None,
            1.0,
            format!("Landing roll {:.0} m", distance.0),
        ),
        K::Stall {
            altitude,
            speed,
            configuration,
        } => (
            altitude.0,
            None,
            Some(speed.0),
            1.0,
            format!("Stall speed {:.1} m/s ({})", speed.0, cfg(*configuration)),
        ),
    }
}
fn cfg(c: StallConfig) -> &'static str {
    match c {
        StallConfig::Clean => "clean",
        StallConfig::Takeoff => "takeoff flaps",
        StallConfig::Landing => "landing flaps",
    }
}

fn seg_desc(s: &Segment) -> (String, String) {
    match s {
        Segment::Fixed { name, fraction } => (name.clone(), format!("Fixed fraction {fraction}")),
        Segment::Cruise {
            name,
            range,
            altitude,
            mach,
            speed,
            sfc,
        } => (
            name.clone(),
            format!(
                "Breguet cruise {:.0} km at {:.0} m, {}, sfc {:.3} 1/h",
                range.0 / 1000.0,
                altitude.0,
                match (mach, speed) {
                    (Some(m), _) => format!("M {m}"),
                    (_, Some(v)) => format!("{:.0} m/s", v.0),
                    _ => "-".into(),
                },
                sfc.0 * 3600.0
            ),
        ),
        Segment::Loiter {
            name,
            endurance,
            sfc,
        } => (
            name.clone(),
            format!(
                "Loiter {:.2} h at best endurance, sfc {:.3} 1/h",
                endurance.0 / 3600.0,
                sfc.0 * 3600.0
            ),
        ),
        Segment::Climb { name, mach } => (
            name.clone(),
            format!("Climb and accelerate to M {mach} (Raymer Eqs. 6.9/6.10)"),
        ),
        Segment::Combat {
            name,
            duration,
            thrust_ratio,
            sfc,
        } => (
            name.clone(),
            format!(
                "Combat {:.1} min at T/W {thrust_ratio}, sfc {:.3} 1/h",
                duration.0 / 60.0,
                sfc.0 * 3600.0
            ),
        ),
        Segment::Hover {
            name,
            duration,
            thrust_ratio,
            sfc,
        } => (
            name.clone(),
            format!(
                "Hover {:.1} min at T/W {thrust_ratio}, sfc {:.3} 1/h",
                duration.0 / 60.0,
                sfc.0 * 3600.0
            ),
        ),
    }
}

/// Flatten a serde value into (dotted path, value) leaf rows.
fn flatten(v: &serde_json::Value, path: &str, out: &mut Vec<(String, String)>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, x) in m {
                flatten(
                    x,
                    &if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    },
                    out,
                );
            }
        }
        serde_json::Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                flatten(x, &format!("{path}[{}]", i + 1), out);
            }
        }
        serde_json::Value::Null => {}
        serde_json::Value::String(s) => out.push((path.into(), s.clone())),
        other => out.push((path.into(), other.to_string())),
    }
}

pub fn build(r: &ReportInput) -> Report {
    let p = r.project;
    let s = r.solution;
    let cx = Cx {
        r,
        p,
        s,
        d: s.design.as_ref(),
        res: p.resolve(),
    };
    let mut rep = Report {
        title: format!("{}: Conceptual Design Report", p.name),
        subtitle: "Constraint analysis, sizing, performance and trade study".into(),
        ..Default::default()
    };
    rep.meta = vec![
        ("Project".into(), p.name.clone()),
        (
            "Document".into(),
            "Engineering design report (generated)".into(),
        ),
        (
            "Generator".into(),
            format!("acd {}", env!("CARGO_PKG_VERSION")),
        ),
        (
            "Constraint method".into(),
            format!("{} ({})", p.method.label(), p.method.citation()),
        ),
        ("Units".into(), format!("{:?}", r.units)),
        ("Revision".into(), "A (generated, unreleased)".into()),
        (
            "Prepared by".into(),
            "acd report generator, reviewed by: ________".into(),
        ),
    ];
    rep.sections.push(exec_summary(&cx));
    rep.sections.push(intro(&cx));
    rep.sections.push(requirements(&cx));
    rep.sections.push(mission(&cx));
    rep.sections.push(configuration(&cx));
    rep.sections.push(constraint_analysis(&cx));
    rep.sections.push(sizing(&cx));
    rep.sections.push(aerodynamics(&cx));
    rep.sections.push(propulsion(&cx));
    rep.sections.push(weights(&cx));
    rep.sections.push(stability(&cx));
    rep.sections.push(performance(&cx));
    rep.sections.push(structures(&cx));
    rep.sections.push(geometry(&cx));
    rep.sections.push(subsystems(&cx));
    rep.sections.push(cost(&cx));
    rep.sections.push(mdo(&cx));
    rep.sections.push(trades(&cx));
    rep.sections.push(risk(&cx));
    rep.sections.push(verification(&cx));
    rep.appendices.push(app_inputs(&cx));
    rep.appendices.push(app_atmosphere(&cx));
    rep.appendices.push(app_notes(&cx));
    rep.refs = references(&cx);
    // Executive summary count goes in last, once every table exists.
    let n = rep.data_items();
    let (nt, nf) = (rep.tables().len(), rep.figures().len());
    if let Some(sec) = rep.sections.first_mut() {
        sec.blocks.insert(
            0,
            Block::Para(format!(
                "This report contains {nt} tables, {nf} figures and {n} tabulated design values, each with units and a source or method. The companion Excel workbook carries every table and figure series as data."
            )),
        );
    }
    let _ = solve; // keep import used in all cfgs
    rep
}

// ---------------------------------------------------------------- 1 executive summary
fn exec_summary(c: &Cx) -> Section {
    let mut sec = Section::new("Executive summary");
    let Some(d) = c.d else {
        sec.p("No feasible design point was found for this project: no (W/S, loading) pair satisfies every constraint and closes the weight. The tables that follow still document the inputs, the constraint curves and the requirements, so the limiting requirement can be identified.");
        sec.table(
            "Wing-loading ceilings",
            &["Constraint", "Max W/S (N/m2)"],
            c.s.wing_loading_limits
                .iter()
                .map(|(n, v)| vec![n.clone(), g(*v)])
                .collect(),
            "Upper limits on W/S from stall and landing requirements.",
        );
        return sec;
    };
    let z = &d.sized;
    let (ws, wsu) = c.u(Dim::WingLoading, d.ws);
    let mut rows: Rows = vec![];
    let m = |si: f64| c.u(Dim::Mass, si);
    for (n, sym, v, src) in [
        ("Takeoff mass", "W0", z.w0, "weight closure"),
        ("Empty mass", "We", z.empty, "weight closure"),
        (
            "Fuel mass (with reserve)",
            "Wf",
            z.fuel,
            "mission fuel fraction x reserve factor",
        ),
        ("Payload and crew mass", "Wp", z.payload, "project input"),
        ("Wing group mass", "Ww", z.wing, "weight model"),
        (
            "Engine group mass",
            "We_eng",
            z.engine,
            "installed loading / specific mass",
        ),
    ] {
        let (val, u) = m(v);
        rows.push(item(n, sym, val, u, src));
    }
    rows.push(item(
        "Wing loading",
        "W/S",
        ws,
        wsu,
        "minimum-objective design point",
    ));
    rows.push(item(
        &c.s.axis_label,
        if c.prop() { "P/W" } else { "T/W" },
        g(d.loading),
        if c.prop() { "W/N" } else { "-" },
        "constraint envelope at W/S",
    ));
    let (a, au) = c.u(Dim::Area, d.wing_area);
    rows.push(item("Wing area", "S", a, au, "W0 g / (W/S)"));
    if c.prop() {
        rows.push(item(
            "Installed power (SL static)",
            "P_SL",
            g(d.installed / 1000.0),
            "kW",
            "loading x W0 g",
        ));
    } else {
        rows.push(item(
            "Installed thrust (SL static)",
            "T_SL",
            g(d.installed / 1000.0),
            "kN",
            "loading x W0 g",
        ));
    }
    rows.push(item(
        "Mission fuel fraction",
        "Wf/W0",
        g(z.mission.fuel_fraction),
        "-",
        "mission analysis",
    ));
    rows.push(item(
        "Empty weight fraction",
        "We/W0",
        g(z.empty / z.w0),
        "-",
        "weight closure",
    ));
    rows.push(item(
        "Payload fraction",
        "Wp/W0",
        g(z.payload / z.w0),
        "-",
        "weight closure",
    ));
    rows.push(item(
        "Active constraints",
        "-",
        d.active.join(", "),
        "-",
        "design point",
    ));
    rows.push(item(
        "Constraint method",
        "-",
        c.p.method.label().into(),
        "-",
        c.p.method.citation(),
    ));
    rows.push(item(
        "Objective",
        "-",
        c.s.objective_label.clone(),
        "-",
        "project input",
    ));
    if let Some(st) = &c.s.stability {
        rows.push(item(
            "Static margin",
            "SM",
            g(st.static_margin * 100.0),
            "% MAC",
            "design-level stability",
        ));
    }
    sec.table(
        "Key results",
        &ITEM_H,
        rows,
        "All values are at the minimum-objective design point.",
    );
    let mut concl = vec![
        format!(
            "The design closes at {} takeoff mass with {} of fuel and {} of payload.",
            c.u(Dim::Mass, z.w0).0 + " " + c.u(Dim::Mass, z.w0).1,
            c.u(Dim::Mass, z.fuel).0 + " " + c.u(Dim::Mass, z.fuel).1,
            c.u(Dim::Mass, z.payload).0 + " " + c.u(Dim::Mass, z.payload).1
        ),
        format!(
            "The design point sits where {} are active, so those requirements size the aircraft.",
            d.active.join(" and ")
        ),
    ];
    let tight: Vec<String> = d
        .per_constraint
        .iter()
        .filter_map(|(n, v)| v.map(|v| (n, v)))
        .filter(|(_, v)| *v > 0.95 * d.loading)
        .map(|(n, _)| n.clone())
        .collect();
    if tight.len() > 1 {
        concl.push(format!(
            "{} constraints are within 5 % of the design loading: {}.",
            tight.len(),
            tight.join(", ")
        ));
    }
    sec.list(concl);
    sec
}

// ---------------------------------------------------------------- 2 introduction
fn intro(c: &Cx) -> Section {
    let mut sec = Section::new("Introduction and conventions");
    sec.p("This report documents the conceptual design of the aircraft named on the title page. It follows the structure of NASA conceptual design studies and AIAA design competition reports: requirements, mission, configuration, constraint analysis, sizing, discipline analyses, trades, risks and verification. Every number is given with units and with the source or method that produced it.");
    sec.p(format!("Calculations use SI units internally; tables show values in the project's display units ({:?}) and state the unit in a column. Atmosphere: ISA with the temperature offset stated per requirement. Gravitational acceleration g = {G0} m/s2.", c.r.units));
    let mut seen = std::collections::BTreeSet::new();
    let mut sym: Rows = vec![];
    let mut groups: Vec<&str> = vec![];
    for x in acd_core::symbols::SYMBOLS {
        if !groups.contains(&x.group) {
            groups.push(x.group);
        }
    }
    for gname in groups {
        for x in acd_core::symbols::SYMBOLS
            .iter()
            .filter(|x| x.group == gname)
        {
            if seen.insert((x.tex, x.name)) {
                sym.push(vec![
                    format!("${}$", x.tex),
                    x.name.into(),
                    x.unit.into(),
                    x.group.into(),
                    x.key.into(),
                ]);
            }
        }
    }
    let mut nom = Section::new("Nomenclature");
    nom.table("Nomenclature", &["Symbol", "Description", "Unit", "Group", "Name in files"], sym, "Notation follows NASA and AIAA convention: coefficients C with subscripts (C_D0 is the zero-lift drag coefficient), Greek letters for angles and ratios. The same table drives the application.");
    sec.sub(nom);
    sec
}

// ---------------------------------------------------------------- 3 requirements
fn requirements(c: &Cx) -> Section {
    let mut sec = Section::new("Requirements and concept of operations");
    sec.p("Each performance requirement of the project file becomes a numbered design requirement. The compliance matrix compares the loading each requirement demands at the selected wing loading with the loading the design provides.");
    let mut reqs: Rows = vec![];
    let mut matrix: Rows = vec![];
    let mut trace: Rows = vec![];
    let sound = isa(0.0).sound_speed;
    for (i, k) in c.res.constraints.iter().enumerate() {
        let id = format!("REQ-{:03}", i + 1);
        let (h, m, v, n, desc) = kind_cond(&k.kind, sound);
        reqs.push(vec![
            id.clone(),
            k.name.clone(),
            kind_name(&k.kind).into(),
            desc,
            g(h),
            m.map(g).unwrap_or("-".into()),
            v.map(g).unwrap_or("-".into()),
            g(n),
            g(k.beta),
            g(k.delta_isa),
            if k.enabled {
                "enabled".into()
            } else {
                "disabled".into()
            },
        ]);
        let req = c.d.and_then(|d| {
            d.per_constraint
                .iter()
                .find(|(nm, _)| *nm == k.name)
                .and_then(|(_, v)| *v)
        });
        let (status, marg, rq) = match (c.d, req) {
            (Some(d), Some(rq)) if !k.is_wing_loading_limit() => {
                let marg = (d.loading - rq) / d.loading * 100.0;
                (
                    if marg >= -1e-6 { "met" } else { "NOT MET" },
                    g(marg),
                    g(rq),
                )
            }
            (Some(d), _) if k.is_wing_loading_limit() => {
                let lim = c
                    .res
                    .constraints
                    .iter()
                    .position(|x| x.name == k.name)
                    .and_then(|_| {
                        c.s.wing_loading_limits
                            .iter()
                            .find(|(n, _)| *n == k.name)
                            .map(|(_, v)| *v)
                    });
                match lim {
                    Some(l) => (
                        if d.ws <= l * (1.0 + 1e-9) {
                            "met"
                        } else {
                            "NOT MET"
                        },
                        g((l - d.ws) / l * 100.0),
                        format!("W/S <= {}", g(l)),
                    ),
                    None => ("-", "-".into(), "-".into()),
                }
            }
            _ => ("not evaluated", "-".into(), "-".into()),
        };
        matrix.push(vec![
            id.clone(),
            k.name.clone(),
            rq,
            c.d.map(|d| g(d.loading)).unwrap_or("-".into()),
            marg,
            status.into(),
        ]);
        trace.push(vec![
            id,
            k.name.clone(),
            format!("Sec. 6 constraint analysis ({})", c.p.method.label()),
            "Sec. 3 compliance matrix".into(),
            "Analysis (this report), re-run `acd run`".into(),
            "Mission/constraint file".into(),
        ]);
    }
    sec.table("Design requirements", &["ID", "Name", "Type", "Statement", "Altitude (m)", "Mach", "Speed (m/s)", "n", "$\\beta$", "$\\Delta T_{ISA}$ (K)", "State"], reqs, "Derived from the `[[constraints]]` entries of the project file after layout-generated requirements are applied.");
    let mut comp = Section::new("Compliance matrix");
    comp.table("Compliance matrix", &["ID", "Requirement", "Required loading at W/S", "Design loading", "Margin (%)", "Status"], matrix, "Margin = (design loading - required) / design loading. Wing-loading ceilings show the ceiling and margin on W/S.");
    sec.sub(comp);
    let mut tr = Section::new("Requirements traceability");
    tr.table("Traceability matrix", &["ID", "Requirement", "Analysis", "Compliance", "Verification method", "Source"], trace, "Verification by analysis. Test and demonstration entries are added by the review-package module.");
    sec.sub(tr);
    let mut co = Section::new("Concept of operations");
    let mut lines = vec![format!(
        "Mission: {} segments, objective to minimise {}.",
        c.p.mission.len(),
        c.s.objective_label
    )];
    for sgm in &c.p.mission {
        let (n, d) = seg_desc(sgm);
        lines.push(format!("{n}: {d}."));
    }
    co.list(lines);
    co.hook("Operational scenarios, basing and support concept come from the mission editor and review-package module (PDR/CDR packages) when it lands; this section then links to those artefacts instead of repeating them.");
    sec.sub(co);
    sec
}

// ---------------------------------------------------------------- 4 mission
fn mission(c: &Cx) -> Section {
    let mut sec = Section::new("Mission profiles");
    sec.p("Mission fuel is found segment by segment with weight fractions. Cruise uses the Breguet range equation, loiter the best-endurance form, and fixed segments use handbook fractions.");
    sec.eq("\\frac{W_{i+1}}{W_i}=\\exp\\left(-\\frac{R\\,c}{V\\,(L/D)}\\right)\\;\\text{(cruise)},\\qquad \\frac{W_{i+1}}{W_i}=\\exp\\left(-\\frac{E\\,c}{(L/D)_{max}}\\right)\\;\\text{(loiter)}", "W(i+1)/W(i) = exp(-R c / (V L/D))   cruise\nW(i+1)/W(i) = exp(-E c / (L/D)max)   loiter");
    let Some(d) = c.d else {
        sec.hook("Mission table requires a feasible design point.");
        return sec;
    };
    let mut rows: Rows = vec![];
    let mut beta = 1.0;
    let mut pts = vec![(0.0, 1.0)];
    for (i, seg) in d.sized.mission.segments.iter().enumerate() {
        let desc =
            c.p.mission
                .get(i)
                .map(|x| seg_desc(x).1)
                .unwrap_or_default();
        let w_start = beta * d.sized.w0;
        beta *= seg.fraction;
        let w_end = beta * d.sized.w0;
        pts.push(((i + 1) as f64, beta));
        rows.push(vec![
            format!("{}", i + 1),
            seg.name.clone(),
            desc,
            g(seg.fraction),
            seg.l_over_d.map(g).unwrap_or("-".into()),
            g(w_start),
            g(w_end),
            g(w_start - w_end),
            g(beta),
        ]);
    }
    sec.table("Mission segment weight history", &["#", "Segment", "Definition", "$W_{i+1}/W_i$", "L/D", "Start mass (kg)", "End mass (kg)", "Burned (kg)", "$W/W_0$ end"], rows, "Burned fuel excludes the reserve factor; the reserve is added to the fuel mass in the weight closure.");
    sec.fig(Figure {
        caption: "Weight fraction through the mission".into(),
        x_label: "Segment boundary".into(),
        y_label: "W/W0".into(),
        series: vec![Series {
            name: "W/W0".into(),
            pts,
            marker: false,
        }],
        note: String::new(),
    });
    sec.table(
        "Mission totals",
        &ITEM_H,
        vec![
            item(
                "Product of segment fractions",
                "Wend/W0",
                g(d.sized.mission.end_fraction),
                "-",
                "mission analysis",
            ),
            item(
                "Fuel fraction with reserve",
                "Wf/W0",
                g(d.sized.mission.fuel_fraction),
                "-",
                "(1 - Wend/W0) x reserve factor",
            ),
            item(
                "Reserve factor",
                "-",
                g(c.p.masses.fuel_reserve_factor),
                "-",
                "project input",
            ),
            item(
                "Segments",
                "-",
                format!("{}", c.p.mission.len()),
                "-",
                "project input",
            ),
        ],
        "",
    );
    sec
}

// ---------------------------------------------------------------- 5 configuration
fn configuration(c: &Cx) -> Section {
    let mut sec = Section::new("Configuration selection");
    let l = &c.p.layout;
    sec.p(format!(
        "Selected arrangement: {} with lift system {}. {} Sources: {}.",
        l.kind.label(),
        l.lift_system.label(),
        l.kind.description(),
        l.kind.sources()
    ));
    sec.p(format!(
        "Propulsion: {}. Weight model: {}.",
        prop_label(&c.p.propulsion),
        c.p.weight_model.label()
    ));
    let mut rows: Rows = vec![];
    for k in LayoutKind::all() {
        let dl = k.deltas();
        rows.push(vec![
            k.label().into(),
            if *k == l.kind {
                "SELECTED".into()
            } else {
                "".into()
            },
            g(dl.cd0_factor),
            g(dl.k1_factor),
            g(dl.cl_max_clean_factor),
            g(dl.cl_max_takeoff_factor),
            g(dl.cl_max_landing_factor),
            g(dl.delta_cd0),
            g(dl.fixed_fraction_factor),
            g(dl.wing_mass_factor),
            g(dl.empty_weight_factor),
        ]);
    }
    sec.table("Arrangements considered and their model deltas", &["Arrangement", "Choice", "$C_{D_0}$ factor", "$K_1$ factor", "$C_{L_{max}}$ clean factor", "$C_{L_{max}}$ TO factor", "$C_{L_{max}}$ land factor", "$\\Delta C_{D_0}$", "Fixed frac factor", "Wing mass factor", "Empty frac factor"], rows, "Multipliers on the baseline polar and weights, from acd_core::layout (sources per arrangement in the references).");
    let mut al: Rows = vec![];
    for k in LayoutKind::all() {
        if *k == l.kind {
            continue;
        }
        let mut p2 = c.p.clone();
        p2.layout = acd_core::layout::Layout::new(*k, l.lift_system);
        let s2 = solve(&p2);
        al.push(match &s2.design {
            Some(d2) => vec![
                k.label().into(),
                g(d2.sized.w0),
                g(d2.sized.empty),
                g(d2.sized.fuel),
                g(d2.ws),
                g(d2.loading),
                g(d2.sized.w0 / c.d.map(|d| d.sized.w0).unwrap_or(d2.sized.w0) - 1.0),
            ],
            None => vec![
                k.label().into(),
                "infeasible".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
            ],
        });
    }
    if let Some(d) = c.d {
        al.insert(
            0,
            vec![
                format!("{} (selected)", l.kind.label()),
                g(d.sized.w0),
                g(d.sized.empty),
                g(d.sized.fuel),
                g(d.ws),
                g(d.loading),
                "0".into(),
            ],
        );
    }
    sec.table("Configuration trade: same requirements, every arrangement", &["Arrangement", "$W_0$ (kg)", "$W_e$ (kg)", "$W_f$ (kg)", "W/S (N/m2)", "Loading", "W0 vs selected"], al, "Each arrangement re-solved with the project's requirements and mission; this is the quantitative basis for the selection.");
    sec.hook("3-view, OML station layout and inboard profile from the OML design module; rotorcraft and tilt-rotor arrangements from the rotorcraft module.");
    sec
}

fn prop_label(p: &Propulsion) -> String {
    match p {
        Propulsion::HighBypass { throttle_ratio, .. } => format!("high-bypass turbofan, throttle ratio {throttle_ratio} (Mattingly Eq. 2.52)"),
        Propulsion::LowBypassDry { throttle_ratio, .. } => format!("low-bypass mixed-flow turbofan, dry, throttle ratio {throttle_ratio} (Mattingly Eq. 2.53)"),
        Propulsion::LowBypassMax { throttle_ratio, .. } => format!("low-bypass mixed-flow turbofan, maximum power, throttle ratio {throttle_ratio}"),
        Propulsion::Turbojet { throttle_ratio, military, .. } => format!("turbojet ({}), throttle ratio {throttle_ratio} (Mattingly Eq. 2.54)", if *military { "military" } else { "maximum" }),
        Propulsion::Propeller { eta, lapse, eta_curve, .. } => {
            let curve = if eta_curve.is_empty() { String::new() } else { format!(", efficiency curve of {} points", eta_curve.len()) };
            format!("propeller, efficiency {eta}{curve}, lapse {lapse:?}")
        }
    }
}

// ---------------------------------------------------------------- 6 constraint analysis
fn constraint_analysis(c: &Cx) -> Section {
    let mut sec = Section::new("Constraint analysis");
    sec.p("The constraint diagram plots, against wing loading W/S, the sea-level static thrust loading (or power loading for propeller aircraft) that each requirement demands. The feasible region lies above every curve and left of every wing-loading ceiling; the design point is the minimum-objective point of that region.");
    sec.eq("\\frac{T_{SL}}{W_{TO}}=\\frac{\\beta}{\\alpha}\\left[\\frac{q}{\\beta\\,W_{TO}/S}\\left(K_1\\left(\\frac{n\\,\\beta\\,W_{TO}/S}{q}\\right)^2+K_2\\frac{n\\,\\beta\\,W_{TO}/S}{q}+C_{D0}+C_{DR}\\right)+\\frac{P_s}{V}\\right]", "T_SL/W_TO = (beta/alpha) [ q/(beta W/S) ( K1 (n beta W/S / q)^2 + K2 (n beta W/S / q) + CD0 + CDR ) + Ps/V ]\n(Mattingly, Heiser & Pratt, Aircraft Engine Design 2e, Eq. 2.10)");
    // Overlay of the project's constraints.
    let mut series: Vec<Series> = vec![];
    for (j, name) in c.s.constraint_names.iter().enumerate() {
        series.push(Series {
            name: name.clone(),
            pts: c
                .s
                .curve
                .iter()
                .map(|p| {
                    (
                        p.ws,
                        p.per_constraint
                            .get(j)
                            .copied()
                            .flatten()
                            .unwrap_or(f64::NAN),
                    )
                })
                .collect(),
            marker: false,
        });
    }
    series.push(Series {
        name: "Envelope".into(),
        pts: c
            .s
            .curve
            .iter()
            .map(|p| (p.ws, p.required.unwrap_or(f64::NAN)))
            .collect(),
        marker: false,
    });
    if let Some(d) = c.d {
        series.push(Series {
            name: "Design point".into(),
            pts: vec![(d.ws, d.loading)],
            marker: true,
        });
    }
    sec.fig(Figure { caption: format!("Constraint diagram ({})", c.p.method.label()), x_label: "W/S (N/m2)".into(), y_label: c.s.axis_label.clone(), series, note: "Curves of constraints that are not drawn are wing-loading ceilings (see the next table).".into() });
    sec.table(
        "Wing-loading ceilings",
        &[
            "Constraint",
            "Max W/S (N/m2)",
            "Max W/S (display)",
            "Display unit",
        ],
        c.s.wing_loading_limits
            .iter()
            .map(|(n, v)| {
                let (x, u) = c.u(Dim::WingLoading, *v);
                vec![n.clone(), g(*v), x, u.into()]
            })
            .collect(),
        "Stall and landing requirements limit wing loading from above.",
    );
    // Sampled curve table.
    let step = (c.s.curve.len() / 24).max(1);
    let mut head = vec!["W/S (N/m2)".to_string()];
    head.extend(c.s.constraint_names.iter().cloned());
    head.push("Envelope".into());
    head.push("Driver".into());
    head.push("Objective (kg)".into());
    let rows: Rows =
        c.s.curve
            .iter()
            .step_by(step)
            .map(|p| {
                let mut r = vec![g(p.ws)];
                r.extend(c.s.constraint_names.iter().enumerate().map(|(j, _)| {
                    p.per_constraint
                        .get(j)
                        .copied()
                        .flatten()
                        .map(g)
                        .unwrap_or("-".into())
                }));
                r.push(p.required.map(g).unwrap_or("-".into()));
                r.push(p.driver.clone().unwrap_or("-".into()));
                r.push(p.objective.map(g).unwrap_or("-".into()));
                r
            })
            .collect();
    let hs: Vec<&str> = head.iter().map(|s| s.as_str()).collect();
    sec.table(
        "Constraint curves (every nth sweep point)",
        &hs,
        rows,
        "The full sweep is in the Excel data workbook and curve.csv.",
    );

    // Methods overlaid.
    let mut m = Section::new("Textbook methods overlaid");
    let sols = acd_core::solve_methods(c.p, &Method::ALL);
    let mut rows: Rows = vec![];
    let mut series: Vec<Series> = vec![];
    for (meth, so) in &sols {
        series.push(Series {
            name: meth.label().into(),
            pts: so
                .curve
                .iter()
                .map(|p| (p.ws, p.required.unwrap_or(f64::NAN)))
                .collect(),
            marker: false,
        });
        rows.push(match &so.design {
            Some(d) => vec![
                meth.label().into(),
                g(d.ws),
                g(d.loading),
                g(d.sized.w0),
                g(d.sized.empty),
                g(d.sized.fuel),
                g(d.wing_area),
                g(d.installed / 1000.0),
                d.active.join(", "),
                meth.citation().into(),
            ],
            None => vec![
                meth.label().into(),
                "infeasible".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                meth.citation().into(),
            ],
        });
    }
    m.fig(Figure {
        caption: "Required loading envelope under each textbook method".into(),
        x_label: "W/S (N/m2)".into(),
        y_label: c.s.axis_label.clone(),
        series,
        note: "Same aircraft and requirements, different takeoff, landing and climb formulations."
            .into(),
    });
    m.table(
        "Design point under each method",
        &[
            "Method",
            "W/S (N/m2)",
            "Loading",
            "$W_0$ (kg)",
            "$W_e$ (kg)",
            "$W_f$ (kg)",
            "S (m2)",
            "Installed (kN or kW)",
            "Active",
            "Reference",
        ],
        rows,
        "Installed value is kN for jets and kW for propeller aircraft.",
    );
    sec.sub(m);

    // Per-constraint derivations at the design wing loading.
    let mut dv = Section::new("Per-requirement derivations at the design point");
    if let Some(d) = c.d {
        dv.p(format!("Each table evaluates one requirement at the design wing loading W/S = {} N/m2 using the {} formulation.", g(d.ws), c.p.method.label()));
        let aero = &c.res.aero;
        for (i, k) in c.res.constraints.iter().enumerate() {
            let atm = isa_offset(k.altitude_m(), k.delta_isa);
            let (h, mach, v, n, desc) = kind_cond(&k.kind, atm.sound_speed);
            let lim = methods::evaluate(c.p.method, k, aero, &c.p.propulsion, d.ws);
            let src = c.p.method.citation();
            let mut rows: Rows = vec![
                item(
                    "Requirement",
                    "-",
                    format!("REQ-{:03} {}", i + 1, k.name),
                    "-",
                    "project file",
                ),
                item("Statement", "-", desc, "-", "project file"),
                item("Altitude", "h", g(h), "m", "project file"),
                item(
                    "ISA temperature offset",
                    "dISA",
                    g(k.delta_isa),
                    "K",
                    "project file",
                ),
                item("Temperature", "T", g(atm.temperature), "K", "ISA"),
                item("Pressure", "p", g(atm.pressure), "Pa", "ISA"),
                item("Density", "rho", g(atm.density), "kg/m3", "ISA"),
                item("Speed of sound", "a", g(atm.sound_speed), "m/s", "ISA"),
                item("Weight fraction", "beta", g(k.beta), "-", "project file"),
                item("Extra drag", "CDR", g(k.cdr), "-", "project file"),
                item(
                    "Thrust factor",
                    "-",
                    g(k.thrust_available_factor()),
                    "-",
                    "engines_total / OEI rules",
                ),
            ];
            if let (Some(m), Some(v)) = (mach, v) {
                let q = 0.5 * atm.density * v * v;
                let alpha = c.p.propulsion.alpha_atm(&atm, m);
                let w = k.beta * d.ws;
                let ps = match &k.kind {
                    K::Climb { rate, .. } => rate.0,
                    K::SpecificExcessPower { ps, .. } => ps.0,
                    _ => 0.0,
                };
                let cl = n * w / q;
                let cd = aero.cd0 + k.cdr + aero.k1 * cl * cl + aero.k2 * cl;
                let tw = acd_core::constraints::thrust_to_weight_inst(aero, q, v, w, n, ps, k.cdr);
                rows.extend([
                    item("Mach number", "M", g(m), "-", "project file"),
                    item("True airspeed", "V", g(v), "m/s", "M x a"),
                    item("Dynamic pressure", "q", g(q), "Pa", "0.5 rho V^2"),
                    item("Load factor", "n", g(n), "-", "project file"),
                    item("Specific excess power", "Ps", g(ps), "m/s", "project file"),
                    item("Lift coefficient", "CL", g(cl), "-", "n beta (W/S) / q"),
                    item(
                        "Drag coefficient",
                        "CD",
                        g(cd),
                        "-",
                        "CD0 + CDR + K1 CL^2 + K2 CL",
                    ),
                    item("Lift to drag", "L/D", g(cl / cd), "-", "CL / CD"),
                    item(
                        "Instantaneous T/W",
                        "T/W|inst",
                        g(tw),
                        "-",
                        "master equation bracket",
                    ),
                    item("Lapse", "alpha", g(alpha), "-", "Mattingly lapse model"),
                    item(
                        "Required sea-level T/W",
                        "T_SL/W0",
                        g(beta_over(k.beta, alpha, tw)),
                        "-",
                        "(beta / alpha) x T/W|inst",
                    ),
                ]);
            }
            rows.push(item(
                "Method result",
                if c.prop() { "P/W" } else { "T/W" },
                match lim {
                    Limit::Loading(x) => g(x),
                    Limit::MaxWingLoading(x) => format!("W/S <= {}", g(x)),
                    Limit::Impossible => "impossible".into(),
                },
                if c.prop() { "W/N" } else { "-" },
                src,
            ));
            rows.push(item(
                "Margin to design loading",
                "-",
                match lim {
                    Limit::Loading(x) => g((d.loading - x) / d.loading * 100.0),
                    _ => "-".into(),
                },
                "%",
                "design - required",
            ));
            let mut sub = Section::new(&format!("REQ-{:03} {}", i + 1, k.name));
            sub.table(
                &format!("{} derivation inputs and results", k.name),
                &ITEM_H,
                rows,
                "",
            );
            dv.sub(sub);
        }
    } else {
        dv.hook("Derivations need a feasible design point.");
    }
    sec.sub(dv);
    sec
}

fn beta_over(beta: f64, alpha: f64, tw: f64) -> f64 {
    beta / alpha * tw
}

trait ConstraintAlt {
    fn altitude_m(&self) -> f64;
}
impl ConstraintAlt for acd_core::constraints::Constraint {
    fn altitude_m(&self) -> f64 {
        kind_cond(&self.kind, 340.0).0
    }
}

// ---------------------------------------------------------------- 7 sizing
fn sizing(c: &Cx) -> Section {
    let mut sec = Section::new("Sizing and weight closure");
    let m = &c.p.masses;
    sec.p("The takeoff mass closes when payload, fuel and empty mass add to W0. For the simple model each empty-mass group is a fraction of W0; for a statistical model We/W0 is a function of W0 and the closure is a fixed-point iteration.");
    sec.eq(
        "W_0=W_p+W_f+W_e,\\qquad W_0=\\frac{W_p}{1-W_f/W_0-W_e/W_0}",
        "W0 = Wp + Wf + We\nW0 = Wp / (1 - Wf/W0 - We/W0)",
    );
    sec.table(
        "Mass model inputs",
        &ITEM_H,
        vec![
            item(
                "Payload and crew",
                "Wp",
                g(m.payload.0),
                "kg",
                "project file",
            ),
            item(
                "Fixed mass fraction",
                "Wfix/W0",
                g(m.fixed_fraction),
                "-",
                "project file (simple model)",
            ),
            item(
                "Wing mass per area",
                "cw",
                g(m.wing_mass_per_area),
                "kg/m2",
                "project file",
            ),
            item(
                "Engine specific mass",
                "-",
                g(m.engine_specific),
                "(N/kg or W/kg)",
                "project file",
            ),
            item(
                "Fuel reserve factor",
                "-",
                g(m.fuel_reserve_factor),
                "-",
                "project file",
            ),
            item(
                "Weight model",
                "-",
                c.p.weight_model.label().into(),
                "-",
                "project file",
            ),
        ],
        "",
    );
    let Some(d) = c.d else {
        sec.hook("Closure needs a feasible design point.");
        return sec;
    };
    let z = &d.sized;
    let wf = z.mission.fuel_fraction;
    let lift_frac = z.lift_system / z.w0;
    let ef_star = z.empty / z.w0;
    // Fixed-point history of W0 = Wp / (1 - ff - ef(W0)).
    let ef = |w: f64| match c.p.weight_model.empty_fraction(w) {
        Some(f) => f + (ef_star - c.p.weight_model.empty_fraction(z.w0).unwrap_or(ef_star)),
        None => ef_star,
    };
    let mut w = 2.0 * z.payload;
    let mut hist: Rows = vec![];
    for k in 0..25 {
        let denom = 1.0 - wf - ef(w) - 0.0 * lift_frac;
        let next = if denom > 0.02 {
            z.payload / denom
        } else {
            f64::NAN
        };
        hist.push(vec![
            format!("{k}"),
            g(w),
            g(ef(w)),
            g(wf),
            g(next),
            g((next - w).abs() / w),
        ]);
        if (next - w).abs() < 1e-10 * w || !next.is_finite() {
            break;
        }
        w = next;
    }
    sec.table(
        "Weight closure iteration history",
        &[
            "Iteration",
            "$W_0$ in (kg)",
            "We/W0",
            "Wf/W0",
            "$W_0$ out (kg)",
            "Relative change",
        ],
        hist,
        "Fixed-point iteration starting at 2 x payload; converges to the design W0.",
    );
    let mut rows: Rows = vec![];
    for (n, sym, v) in [
        ("Takeoff", "W0", z.w0),
        ("Payload", "Wp", z.payload),
        ("Fuel with reserve", "Wf", z.fuel),
        ("Wing group", "Ww", z.wing),
        ("Engine group", "Weng", z.engine),
        (
            "Fixed equipment, structure and other empty",
            "Wfix",
            z.fixed,
        ),
        ("Lift-system hardware", "Wlift", z.lift_system),
        ("Empty", "We", z.empty),
    ] {
        let (val, unit) = c.u(Dim::Mass, v);
        rows.push(vec![
            n.into(),
            sym.into(),
            val,
            unit.into(),
            g(v / z.w0),
            g(v * G0),
        ]);
    }
    sec.table(
        "Closed mass breakdown",
        &[
            "Group",
            "Symbol",
            "Mass",
            "Unit",
            "Fraction of $W_0$",
            "Weight (N)",
        ],
        rows,
        "Sum of payload, fuel and empty equals W0 to numerical precision.",
    );
    sec.table(
        "Closure check",
        &ITEM_H,
        vec![
            item(
                "Sum of parts",
                "-",
                g(z.payload + z.fuel + z.empty),
                "kg",
                "Wp + Wf + We",
            ),
            item("Takeoff mass", "W0", g(z.w0), "kg", "closure"),
            item(
                "Residual",
                "-",
                format!("{:.2e}", z.payload + z.fuel + z.empty - z.w0),
                "kg",
                "numerical",
            ),
        ],
        "",
    );
    sec
}

// ---------------------------------------------------------------- 8 aerodynamics
fn aerodynamics(c: &Cx) -> Section {
    let mut sec = Section::new("Aerodynamics");
    let a = &c.res.aero;
    sec.p("The drag polar is parabolic, CD = CD0 + K2 CL + K1 CL^2, with the layout deltas already applied. A component drag buildup, when given, replaces the entered CD0 and K1; a CFD polar replaces both.");
    sec.table(
        "Polar and lift inputs",
        &ITEM_H,
        vec![
            item(
                "Zero-lift drag (effective)",
                "CD0",
                g(a.cd0),
                "-",
                if c.p.aero_cfd.is_some() {
                    "CFD polar"
                } else if c.p.aero_buildup.is_some() {
                    "component drag buildup"
                } else {
                    "project file"
                },
            ),
            item("Induced drag factor", "K1", g(a.k1), "-", "as above"),
            item("Linear drag term", "K2", g(a.k2), "-", "project file"),
            item(
                "Max lift, clean",
                "CLmax",
                g(a.cl_max_clean),
                "-",
                "project file x layout",
            ),
            item(
                "Max lift, takeoff flaps",
                "CLmax,TO",
                g(a.cl_max_takeoff),
                "-",
                "project file x layout",
            ),
            item(
                "Max lift, landing flaps",
                "CLmax,L",
                g(a.cl_max_landing),
                "-",
                "project file x layout",
            ),
            item(
                "Takeoff drag increment",
                "dCD0,TO",
                g(a.delta_cd0_takeoff),
                "-",
                "project file",
            ),
            item(
                "Best L/D",
                "(L/D)max",
                g(1.0 / (2.0 * (a.cd0 * a.k1).sqrt() + a.k2)),
                "-",
                "1 / (2 sqrt(CD0 K1) + K2)",
            ),
            item(
                "CL at best L/D",
                "CL*",
                g(((a.cd0) / a.k1).sqrt()),
                "-",
                "sqrt(CD0 / K1)",
            ),
            item(
                "Minimum drag coefficient",
                "CDmin",
                g(2.0 * a.cd0),
                "-",
                "2 CD0 at CL*",
            ),
        ],
        "Layout multipliers per arrangement are listed in the configuration section.",
    );
    // Polar sweep.
    let n = 26;
    let cl_hi = a.cl_max_clean;
    let mut rows: Rows = vec![];
    let (mut pol, mut ld) = (vec![], vec![]);
    for i in 0..n {
        let cl = -0.2 + (cl_hi + 0.2) * i as f64 / (n - 1) as f64;
        let cd = a.cd0 + a.k1 * cl * cl + a.k2 * cl;
        rows.push(vec![
            g(cl),
            g(cd),
            g(cl / cd),
            g(cl.powf(1.5) / cd),
            g(cl.powf(0.5) / cd),
        ]);
        pol.push((cd, cl));
        ld.push((cl, cl / cd));
    }
    sec.table(
        "Drag polar",
        &[
            "$C_L$",
            "$C_D$",
            "L/D",
            "$C_L^{3/2}/C_D$ (endurance)",
            "$C_L^{1/2}/C_D$ (jet range)",
        ],
        rows,
        "Clean configuration, parabolic polar.",
    );
    sec.fig(Figure {
        caption: "Drag polar".into(),
        x_label: "CD".into(),
        y_label: "CL".into(),
        series: vec![Series {
            name: "Clean".into(),
            pts: pol,
            marker: false,
        }],
        note: String::new(),
    });
    sec.fig(Figure {
        caption: "Lift to drag ratio versus lift coefficient".into(),
        x_label: "CL".into(),
        y_label: "L/D".into(),
        series: vec![Series {
            name: "L/D".into(),
            pts: ld,
            marker: false,
        }],
        note: String::new(),
    });
    // High lift and stall speeds.
    if let Some(d) = c.d {
        let w = d.sized.w0 * G0;
        let mut rows: Rows = vec![];
        for (nm, cl) in [
            ("Clean", a.cl_max_clean),
            ("Takeoff flaps", a.cl_max_takeoff),
            ("Landing flaps", a.cl_max_landing),
        ] {
            let vs = (2.0 * w / d.wing_area / (isa(0.0).density * cl)).sqrt();
            let (vv, vu) = c.u(Dim::Speed, vs);
            rows.push(vec![
                nm.into(),
                g(cl),
                g(cl - a.cl_max_clean),
                g(vs),
                vv,
                vu.into(),
                g(1.2 * vs),
                g(1.3 * vs),
            ]);
        }
        sec.table("High-lift requirement and stall speeds at W0, sea level", &["Configuration", "$C_{L_{max}}$", "Increment over clean", "$V_s$ (m/s)", "Vs (display)", "Unit", "1.2 Vs (m/s)", "1.3 Vs (m/s)"], rows, "Vs = sqrt(2 W / (rho S CLmax)). The increment over clean is the delta CLmax the flap system must supply.");
    }
    // Component buildup.
    if let Some(b) = &c.p.aero_buildup {
        if let Some(d) = c.d {
            let pd = b.buildup.parasite(d.wing_area, b.mach, b.altitude_m, 0.0);
            let rows: Rows = pd
                .components
                .iter()
                .map(|x| {
                    vec![
                        x.name.clone(),
                        format!("{:.3e}", x.reynolds),
                        format!("{:.5}", x.cf),
                        g(x.form_factor),
                        format!("{:.5}", x.cd0),
                        g(x.cd0 / pd.cd0 * 100.0),
                    ]
                })
                .collect();
            let mut s = Section::new("Parasite drag buildup by component");
            let mut rows = rows;
            rows.push(vec![
                "Miscellaneous".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                format!("{:.5}", pd.misc),
                g(pd.misc / pd.cd0 * 100.0),
            ]);
            rows.push(vec![
                "Leakage and protuberances".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                format!("{:.5}", pd.leakage),
                g(pd.leakage / pd.cd0 * 100.0),
            ]);
            rows.push(vec![
                "Total".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                format!("{:.5}", pd.cd0),
                "100".into(),
            ]);
            s.table(&format!("Component drag at M {} and {} m", b.mach, g(b.altitude_m)), &["Component", "Re", "$C_f$", "Form factor", "$C_{D_0}$ contribution", "Share (%)"], rows, "Flat-plate skin friction with form factors and interference (Raymer ch. 12, Nicolai ch. 13).");
            sec.sub(s);
        }
    }
    if let Some(h) = &c.p.high_lift {
        let b = h.buildup(c.p.aero.cl_max_clean);
        let mut s = Section::new("High-lift buildup");
        let row = |a: &str, sym: &str, v: String, note: &str| {
            vec![a.to_string(), sym.to_string(), v, note.to_string()]
        };
        s.table(
            if h.from_high_lift {
                "High-lift buildup (feeds the constraints)"
            } else {
                "High-lift buildup (report only: from_high_lift is false)"
            },
            &["Item", "Symbol", "Value", "Source"],
            vec![
                row("Clean wing CLmax", "CLmax", g(b.cl_max_clean), if h.cl_max_section.is_some() { "0.9 clmax cos(sweep c/4), Raymer Eq. 12.15" } else { "aero.cl_max_clean" }),
                row("Flap increment, takeoff", "dCLmax,TO", g(b.flap_dcl_max_takeoff), "Raymer Eq. 12.21, Table 12.2, deflection scaling"),
                row("Flap increment, landing", "dCLmax,L", g(b.flap_dcl_max_landing), "Raymer Eq. 12.21, Table 12.2"),
                row("Leading-edge device increment", "dCLmax,LE", g(b.le_dcl_max), "Raymer Eq. 12.21, Table 12.2"),
                row("Takeoff CLmax", "CLmax,TO", g(b.cl_max_takeoff), "clean + flap + LE"),
                row("Landing CLmax", "CLmax,L", g(b.cl_max_landing), "clean + flap + LE"),
                row("Flap profile drag, takeoff", "dCD0,TO", format!("{:.5}", b.flap_cd0_takeoff), "Raymer Eq. 12.61 (added to delta_cd0_takeoff)"),
                row("Flap profile drag, landing", "dCD0,L", format!("{:.5}", b.flap_cd0_landing), "Raymer Eq. 12.61 (not used by the constraints)"),
                row("Flap induced drag at dCLmax, takeoff", "dCDi,TO", format!("{:.5}", b.flap_cdi_takeoff), "Raymer Eq. 12.62 (report only)"),
                row("Flap induced drag at dCLmax, landing", "dCDi,L", format!("{:.5}", b.flap_cdi_landing), "Raymer Eq. 12.62 (report only)"),
                row("Zero-lift angle shift, takeoff (deg)", "d alpha0L,TO", g(b.dalpha0_takeoff_deg), "Raymer Eq. 12.22"),
                row("Zero-lift angle shift, landing (deg)", "d alpha0L,L", g(b.dalpha0_landing_deg), "Raymer Eq. 12.22"),
            ],
            "Conceptual-level estimate; calibrate against test data for a similar flap geometry when possible.",
        );
        sec.sub(s);
    }
    if let Some(cfd) = &c.p.aero_cfd {
        let mut kv = vec![];
        if let Ok(v) = serde_json::to_value(cfd) {
            flatten(&v, "", &mut kv);
        }
        let mut s = Section::new("CFD polar");
        s.table(
            "CFD polar data",
            &["Item", "Value"],
            kv.into_iter().map(|(a, b)| vec![a, b]).collect(),
            "SU2 tool output replaces CD0 and K1 when present.",
        );
        sec.sub(s);
    } else {
        sec.hook("CFD polars, VSPAERO/AVL derivatives and XFOIL section data appear here when the corresponding analysis tools have been run on the project.");
    }
    sec
}

// ---------------------------------------------------------------- 9 propulsion
fn propulsion(c: &Cx) -> Section {
    let mut sec = Section::new("Propulsion");
    sec.p(format!("Propulsion model: {}. The lapse alpha is the installed thrust (power) at flight conditions divided by the sea-level static value.", prop_label(&c.p.propulsion)));
    let alts = [0.0, 3000.0, 6000.0, 9000.0, 12000.0, 15000.0];
    let machs = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 1.2, 1.6, 2.0];
    let mut head = vec!["Altitude (m)".to_string()];
    head.extend(machs.iter().map(|m| format!("M {m}")));
    let hs: Vec<&str> = head.iter().map(|s| s.as_str()).collect();
    let rows: Rows = alts
        .iter()
        .map(|h| {
            let mut r = vec![g(*h)];
            r.extend(machs.iter().map(|m| g(c.p.propulsion.alpha(*h, *m))));
            r
        })
        .collect();
    sec.table(
        "Thrust or power lapse map alpha(h, M)",
        &hs,
        rows,
        "Mattingly, Heiser & Pratt, Aircraft Engine Design 2e, Sec. 2.3.2.",
    );
    let series: Vec<Series> = alts
        .iter()
        .take(5)
        .map(|h| Series {
            name: format!("{h:.0} m"),
            pts: (0..=40)
                .map(|i| {
                    let m = 2.0 * i as f64 / 40.0;
                    (m, c.p.propulsion.alpha(*h, m))
                })
                .collect(),
            marker: false,
        })
        .collect();
    sec.fig(Figure {
        caption: "Lapse versus Mach at several altitudes".into(),
        x_label: "Mach".into(),
        y_label: "alpha".into(),
        series,
        note: String::new(),
    });
    if let Some(d) = c.d {
        let mut rows = vec![
            item(
                "Installed loading",
                if c.prop() { "P/W" } else { "T/W" },
                g(d.loading),
                if c.prop() { "W/N" } else { "-" },
                "design point",
            ),
            item(
                if c.prop() {
                    "Installed power SL static"
                } else {
                    "Installed thrust SL static"
                },
                if c.prop() { "P_SL" } else { "T_SL" },
                g(d.installed / 1000.0),
                if c.prop() { "kW" } else { "kN" },
                "loading x W0 g",
            ),
        ];
        if c.prop() {
            rows.push(item(
                "Propeller efficiency",
                "eta",
                g(c.eta()),
                "-",
                "project file",
            ));
            rows.push(item(
                "Installed power",
                "P_SL",
                g(d.installed / 745.7),
                "hp",
                "unit conversion",
            ));
        } else {
            rows.push(item(
                "Installed thrust",
                "T_SL",
                g(d.installed / 4.44822),
                "lbf",
                "unit conversion",
            ));
        }
        rows.push(item(
            "Engine mass (specific-mass model)",
            "Weng",
            g(d.sized.engine),
            "kg",
            "loading / engine_specific",
        ));
        for sg in &c.p.mission {
            if let Segment::Cruise { name, sfc, .. }
            | Segment::Loiter { name, sfc, .. }
            | Segment::Combat { name, sfc, .. }
            | Segment::Hover { name, sfc, .. } = sg
            {
                rows.push(item(
                    &format!("sfc, {name}"),
                    "c",
                    g(sfc.0 * 3600.0),
                    "1/h",
                    "project file",
                ));
            }
        }
        sec.table("Installed propulsion", &ITEM_H, rows, "");
        let mut sa = Section::new("Installed thrust and drag versus speed");
        let hs = [0.0, 3000.0, 6000.0, 9000.0, 12000.0];
        let mut series = vec![];
        for h in hs {
            let a = isa(h);
            let vs = (2.0 * d.sized.w0 * G0 / d.wing_area / (a.density * c.res.aero.cl_max_clean))
                .sqrt();
            let v_hi = a.sound_speed * 1.6;
            let mut ta = vec![];
            let mut dr = vec![];
            for i in 0..=60 {
                let v = vs + (v_hi - vs) * i as f64 / 60.0;
                if let Some((t, dd, _)) = c.thrust_drag(h, v) {
                    ta.push((v, t / 1000.0));
                    dr.push((v, dd / 1000.0));
                }
            }
            series.push(Series {
                name: format!("Available {h:.0} m"),
                pts: ta,
                marker: false,
            });
            series.push(Series {
                name: format!("Required {h:.0} m"),
                pts: dr,
                marker: false,
            });
        }
        sa.fig(Figure {
            caption: "Thrust available and required (at W0)".into(),
            x_label: "True airspeed (m/s)".into(),
            y_label: "Force (kN)".into(),
            series,
            note: "Solid pairs share an altitude; intersections are maximum level speed.".into(),
        });
        sec.sub(sa);
    }
    if let Some(sub) = depth_sub(c, "Installation") {
        sec.sub(sub);
    } else {
        sec.hook("Add an `[installation]` table to report installed performance with inlet and nozzle losses; engine decks and propeller maps come from the engine catalog and propeller design modules.");
    }
    sec
}

// ---------------------------------------------------------------- 10 weights
fn weights(c: &Cx) -> Section {
    let mut sec = Section::new("Weights, balance and loading");
    let Some(d) = c.d else {
        sec.hook("Weights need a feasible design point.");
        return sec;
    };
    let z = &d.sized;
    sec.p("Class I weights come from the sizing closure. Statistical regressions of empty-weight fraction are compared below at the design takeoff mass; a Class II component buildup is added when the project carries a `[component_weights]` section.");
    let mut rows: Rows = vec![];
    for cl in RaymerClass::all() {
        let m = WeightModel::Raymer {
            class: *cl,
            composite: false,
            variable_sweep: false,
            adjust: Default::default(),
        };
        if let Some(f) = m.empty_fraction(z.w0) {
            let (_, a, cc) = cl.coefficients();
            rows.push(vec![
                "Raymer Table 3.1".into(),
                cl.label().into(),
                g(a),
                g(cc),
                g(f),
                g(f * z.w0),
                g((f * z.w0 - z.empty) / z.empty * 100.0),
            ]);
        }
    }
    for cl in RoskamClass::all() {
        let (a, b) = cl.coefficients();
        let we = roskam_we_kg(z.w0, a, b);
        rows.push(vec![
            "Roskam Part I Table 2.15".into(),
            cl.label().into(),
            g(a),
            g(b),
            g(we / z.w0),
            g(we),
            g((we - z.empty) / z.empty * 100.0),
        ]);
    }
    sec.table("Statistical empty-weight fraction by textbook class", &["Source", "Class", "A", "C or B", "We/W0", "$W_e$ (kg)", "Difference from sized We (%)"], rows, "Raymer: We/W0 = A W0^C (W0 in kg). Roskam: log10 W0 = A + B log10 We (lb). The sized We is the design-point value.");
    // Loading conditions.
    let rf = c.p.masses.fuel_reserve_factor;
    let burned = z.fuel / rf;
    let land = z.empty + z.payload + (z.fuel - burned);
    let mut cases: Rows = vec![];
    for (n, w) in [
        ("Empty (operating empty, no crew or payload)", z.empty),
        ("Empty plus payload", z.empty + z.payload),
        ("Empty plus full fuel (ferry, no payload)", z.empty + z.fuel),
        ("Maximum takeoff", z.w0),
        ("Landing at end of mission, reserve fuel on board", land),
        ("Zero fuel", z.empty + z.payload),
    ] {
        let (v, u) = c.u(Dim::Mass, w);
        cases.push(vec![
            n.into(),
            v,
            u.into(),
            g(w * G0),
            g(w / z.w0),
            g(w * G0 / d.wing_area),
        ]);
    }
    sec.table(
        "Loading conditions",
        &[
            "Condition",
            "Mass",
            "Unit",
            "Weight (N)",
            "Fraction of $W_0$",
            "Wing loading (N/m2)",
        ],
        cases,
        "Mission fuel burned excludes the reserve; landing weight keeps the reserve on board.",
    );
    if let Some(b) = &c.s.component_weights {
        let total = b.total_lb();
        let mut rows: Rows = vec![];
        for gr in b.grouped() {
            let sub: f64 = gr.rows.iter().map(|x| x.lb).sum();
            for cm in &gr.rows {
                rows.push(vec![
                    gr.label.into(),
                    cm.name.clone(),
                    g(cm.lb),
                    g(cm.lb * 0.45359237),
                    g(cm.lb / total * 100.0),
                    cm.source.clone(),
                ]);
            }
            rows.push(vec![
                format!("{} subtotal", gr.label),
                "".into(),
                g(sub),
                g(sub * 0.45359237),
                g(sub / total * 100.0),
                "sum".into(),
            ]);
        }
        rows.push(vec![
            "Total".into(),
            b.method.clone(),
            g(total),
            g(total * 0.45359237),
            "100".into(),
            "sum".into(),
        ]);
        let mut s = Section::new("Class II component buildup");
        s.table(
            &format!("Component weights ({})", b.method),
            &[
                "Group",
                "Component",
                "Mass (lb)",
                "Mass (kg)",
                "Share (%)",
                "Source",
            ],
            rows,
            &format!("Compare with sized empty mass {} kg.", g(z.empty)),
        );
        s.table(
            "Class II versus Class I",
            &ITEM_H,
            vec![
                item(
                    "Class II total",
                    "We,II",
                    g(total * 0.45359237),
                    "kg",
                    &b.method,
                ),
                item(
                    "Class I sized empty",
                    "We,I",
                    g(z.empty),
                    "kg",
                    "weight closure",
                ),
                item(
                    "Difference",
                    "-",
                    g((total * 0.45359237 - z.empty) / z.empty * 100.0),
                    "%",
                    "(II - I) / I",
                ),
            ],
            "",
        );
        sec.sub(s);
    } else {
        sec.hook("Component buildups by Raymer, Roskam Part V, Nicolai and Torenbeek appear here when the project adds `[component_weights]` with geometry inputs.");
    }
    if let Some(st) = &c.s.stability {
        let mut s = Section::new("Centre of gravity");
        s.table(
            "CG and balance",
            &ITEM_H,
            vec![
                item(
                    "CG position",
                    "x_cg",
                    g(st.cg_mac * 100.0),
                    "% MAC",
                    "stability inputs",
                ),
                item(
                    "Neutral point",
                    "x_np",
                    g(st.neutral_point_mac * 100.0),
                    "% MAC",
                    "stability analysis",
                ),
                item(
                    "Aft CG limit",
                    "x_cg,aft",
                    g(st.aft_cg_limit_mac * 100.0),
                    "% MAC",
                    "minimum static margin",
                ),
                item(
                    "CG margin to aft limit",
                    "-",
                    g((st.aft_cg_limit_mac - st.cg_mac) * 100.0),
                    "% MAC",
                    "limit - CG",
                ),
            ],
            "Loading-dependent CG travel needs component positions from the OML module.",
        );
        sec.sub(s);
    }
    sec
}

// ---------------------------------------------------------------- 11 stability
fn stability(c: &Cx) -> Section {
    let mut sec = Section::new("Stability and tail sizing");
    let Some(st) = &c.s.stability else {
        sec.hook("Add a `[stability]` section (tail class, aspect ratio, tail volumes, CG) to the project to size tails and report neutral point, static margin and derivatives here.");
        return sec;
    };
    sec.p("Design-level static stability: neutral point from wing and tail lift slopes and downwash, static margin against the class band, and tail sizing from volume coefficients. VSPAERO or AVL derivatives replace these estimates when the tools are run.");
    sec.eq("x_{np}=\\frac{x_{ac,w}+\\frac{C_{L\\alpha,t}}{C_{L\\alpha,w}}\\left(1-\\frac{d\\varepsilon}{d\\alpha}\\right)\\eta_t\\frac{S_t}{S}x_{ac,t}}{1+\\frac{C_{L\\alpha,t}}{C_{L\\alpha,w}}\\left(1-\\frac{d\\varepsilon}{d\\alpha}\\right)\\eta_t\\frac{S_t}{S}},\\qquad SM=\\frac{x_{np}-x_{cg}}{\\bar c}", "x_np = [x_acw + (CLa_t/CLa_w)(1 - de/da) eta_t (St/S) x_act] / [1 + (CLa_t/CLa_w)(1 - de/da) eta_t (St/S)]\nSM = (x_np - x_cg) / MAC");
    let mut rows: Rows = vec![
        item("Wing area", "S", g(st.wing_area), "m2", "design point"),
        item("Span", "b", g(st.span), "m", "sqrt(AR S)"),
        item(
            "Mean aerodynamic chord",
            "MAC",
            g(st.mac),
            "m",
            "taper and area",
        ),
        item(
            "Tail arm",
            "lt",
            g(st.tail_arm),
            "m",
            "fuselage length fraction",
        ),
        item(
            "Horizontal tail area",
            "St",
            g(st.htail_area),
            "m2",
            "Vh S MAC / lt",
        ),
        item(
            "Vertical tail area",
            "Sv",
            g(st.vtail_area),
            "m2",
            "Vv S b / lt",
        ),
        item(
            "Horizontal tail volume",
            "Vh",
            g(st.htail_volume),
            "-",
            "Raymer Table 6.4 or input",
        ),
        item(
            "Vertical tail volume",
            "Vv",
            g(st.vtail_volume),
            "-",
            "Raymer Table 6.4 or input",
        ),
        item(
            "Wing lift slope",
            "CLa,w",
            g(st.cl_alpha_wing),
            "1/rad",
            "Helmbold / DATCOM",
        ),
        item(
            "Tail lift slope",
            "CLa,t",
            g(st.cl_alpha_tail),
            "1/rad",
            "Helmbold / DATCOM",
        ),
        item(
            "Downwash gradient",
            "de/da",
            g(st.downwash_gradient),
            "-",
            "Roskam / DATCOM",
        ),
        item(
            "Aircraft lift slope",
            "CLa",
            g(st.cl_alpha_total),
            "1/rad",
            "sum of contributions",
        ),
        item(
            "Neutral point",
            "x_np",
            g(st.neutral_point_mac * 100.0),
            "% MAC",
            "analysis",
        ),
        item("CG", "x_cg", g(st.cg_mac * 100.0), "% MAC", "input"),
        item(
            "Static margin",
            "SM",
            g(st.static_margin * 100.0),
            "% MAC",
            "(x_np - x_cg)/MAC",
        ),
        item(
            "Aft CG limit",
            "x_cg,aft",
            g(st.aft_cg_limit_mac * 100.0),
            "% MAC",
            "minimum margin",
        ),
        item(
            "Pitch stiffness",
            "Cm_alpha",
            g(st.cm_alpha),
            "1/rad",
            "-CLa SM",
        ),
        item(
            "Directional stability",
            "Cn_beta",
            g(st.cn_beta),
            "1/rad",
            "vertical tail",
        ),
        item(
            "Dihedral effect",
            "Cl_beta",
            g(st.cl_beta),
            "1/rad",
            "dihedral only",
        ),
    ];
    for (k, v) in st.rows() {
        let _ = (&k, &v);
    }
    rows.shrink_to_fit();
    sec.table("Stability and tail results", &ITEM_H, rows, "");
    sec.table(
        "Stability checks",
        &["Check", "Value", "Expected range", "Result", "Note"],
        st.checks
            .iter()
            .map(|k| {
                vec![
                    k.name.clone(),
                    g(k.value),
                    k.range_text(),
                    k.status_text().into(),
                    k.note.clone(),
                ]
            })
            .collect(),
        "",
    );
    if !st.notes.is_empty() {
        sec.list(st.notes.clone());
    }
    // CG sweep figure: static margin versus CG position.
    let pts: Vec<(f64, f64)> = (0..=20)
        .map(|i| {
            let x = st.neutral_point_mac - 0.4 + 0.5 * i as f64 / 20.0;
            (x * 100.0, (st.neutral_point_mac - x) * 100.0)
        })
        .collect();
    sec.fig(Figure {
        caption: "Static margin versus CG position".into(),
        x_label: "CG (% MAC)".into(),
        y_label: "Static margin (% MAC)".into(),
        series: vec![
            Series {
                name: "SM".into(),
                pts,
                marker: false,
            },
            Series {
                name: "Design CG".into(),
                pts: vec![(st.cg_mac * 100.0, st.static_margin * 100.0)],
                marker: true,
            },
        ],
        note: String::new(),
    });
    sec
}

// ---------------------------------------------------------------- 12 performance
fn performance(c: &Cx) -> Section {
    let mut sec = Section::new("Performance");
    let Some(d) = c.d else {
        sec.hook("Performance needs a feasible design point.");
        return sec;
    };
    let w = d.sized.w0 * G0;
    let a = &c.res.aero;
    sec.p("Performance is evaluated at takeoff mass with the sized installed thrust (power) and the parabolic polar. Climb and speed results are for clean configuration, standard day.");
    // Takeoff and landing.
    let rho0 = isa(0.0).density;
    let mut rows: Rows = vec![];
    for (nm, cl, f) in [
        ("Takeoff", a.cl_max_takeoff, 1.2),
        ("Landing approach", a.cl_max_landing, 1.3),
        ("Clean", a.cl_max_clean, 1.0),
    ] {
        let vs = (2.0 * w / d.wing_area / (rho0 * cl)).sqrt();
        rows.push(vec![
            nm.into(),
            g(cl),
            g(vs),
            g(f * vs),
            g(rho0 * (f * vs).powi(2) / 2.0),
        ]);
    }
    sec.table(
        "Reference speeds, sea level, W0",
        &[
            "Configuration",
            "CLmax",
            "$V_s$ (m/s)",
            "Reference speed (m/s)",
            "q at reference (Pa)",
        ],
        rows,
        "Reference factor 1.2 Vs (takeoff), 1.3 Vs (approach).",
    );
    let mut fl: Rows = vec![];
    for (i, k) in c.res.constraints.iter().enumerate() {
        match &k.kind {
            K::TakeoffRoll {
                distance, altitude, ..
            }
            | K::LandingRoll {
                distance, altitude, ..
            }
            | K::BalancedField {
                distance, altitude, ..
            } => {
                fl.push(vec![
                    format!("REQ-{:03}", i + 1),
                    k.name.clone(),
                    kind_name(&k.kind).into(),
                    g(altitude.0),
                    g(distance.0),
                    g(distance.0 / 0.3048),
                ]);
            }
            _ => {}
        }
    }
    if !fl.is_empty() {
        sec.table(
            "Field-length requirements",
            &[
                "ID",
                "Requirement",
                "Type",
                "Altitude (m)",
                "Distance (m)",
                "Distance (ft)",
            ],
            fl,
            "Constraint distances are met by the sized design (see compliance matrix).",
        );
    }
    // Climb versus altitude.
    let mut rows: Rows = vec![];
    let (mut rocs, mut vbest) = (vec![], vec![]);
    let (mut abs_ceil, mut svc_ceil) = (None, None);
    let mut h = 0.0;
    while h <= 22000.0 {
        if let Some((roc, v)) = c.roc_max(h) {
            if roc > 0.0 && abs_ceil.is_none() || roc > 0.0 {
                abs_ceil = Some(h);
            }
            if roc > 0.508 {
                svc_ceil = Some(h);
            }
            if (h as i64) % 2000 == 0 {
                let a = isa(h);
                rows.push(vec![
                    g(h),
                    g(h / 0.3048),
                    g(roc),
                    g(roc / 0.00508),
                    g(v),
                    g(v / a.sound_speed),
                ]);
            }
            rocs.push((roc, h / 1000.0));
            vbest.push((v, h / 1000.0));
        }
        h += 250.0;
    }
    sec.table(
        "Best rate of climb versus altitude",
        &[
            "Altitude (m)",
            "Altitude (ft)",
            "Max ROC (m/s)",
            "Max ROC (ft/min)",
            "Speed (m/s)",
            "Mach",
        ],
        rows,
        "ROC = (T - D) V / W maximised over speed, at W0 and clean configuration.",
    );
    sec.fig(Figure {
        caption: "Maximum rate of climb versus altitude".into(),
        x_label: "ROC (m/s)".into(),
        y_label: "Altitude (km)".into(),
        series: vec![Series {
            name: "Max ROC".into(),
            pts: rocs,
            marker: false,
        }],
        note: String::new(),
    });
    sec.table(
        "Ceilings",
        &ITEM_H,
        vec![
            item(
                "Service ceiling (ROC 0.508 m/s)",
                "h_serv",
                g(svc_ceil.unwrap_or(f64::NAN)),
                "m",
                "250 m scan",
            ),
            item(
                "Absolute ceiling (ROC > 0)",
                "h_abs",
                g(abs_ceil.unwrap_or(f64::NAN)),
                "m",
                "250 m scan",
            ),
        ],
        "Scan stops at 22 km; the ISA model clamps above 32 km.",
    );
    // Maximum speed.
    let mut rows: Rows = vec![];
    for h in [0.0, 3000.0, 6000.0, 9000.0, 12000.0] {
        let a = isa(h);
        let mut vmax = 0.0;
        for i in 0..800 {
            let v = 40.0 + i as f64 * (a.sound_speed * 2.5 - 40.0) / 800.0;
            if let Some((t, dr, _)) = c.thrust_drag(h, v) {
                if t >= dr {
                    vmax = v;
                }
            }
        }
        rows.push(vec![g(h), g(vmax), g(vmax / a.sound_speed), g(vmax * 3.6)]);
    }
    sec.table(
        "Maximum level speed (full power)",
        &["Altitude (m)", "Vmax (m/s)", "Mach", "Vmax (km/h)"],
        rows,
        "Largest speed where thrust available exceeds drag at W0; scan limited to Mach 2.5.",
    );
    // Ps map and envelope.
    let machs = [0.2, 0.4, 0.6, 0.8, 0.9, 1.0, 1.2, 1.5, 2.0];
    let alts = [0.0, 3000.0, 6000.0, 9000.0, 12000.0, 15000.0];
    let mut head = vec!["Altitude (m)".to_string()];
    head.extend(machs.iter().map(|m| format!("M {m}")));
    let hs: Vec<&str> = head.iter().map(|s| s.as_str()).collect();
    let rows: Rows = alts
        .iter()
        .map(|h| {
            let at = isa(*h);
            let mut r = vec![g(*h)];
            r.extend(
                machs
                    .iter()
                    .map(|m| match c.thrust_drag(*h, m * at.sound_speed) {
                        Some((t, dr, _)) => g((t - dr) * m * at.sound_speed / w),
                        None => "-".into(),
                    }),
            );
            r
        })
        .collect();
    sec.table(
        "Specific excess power Ps (m/s) at n = 1, W0",
        &hs,
        rows,
        "Energy-maneuverability map input; negative values are outside the sustained envelope.",
    );
    let series: Vec<Series> = [0.0, 6000.0, 12000.0]
        .iter()
        .map(|h| {
            let at = isa(*h);
            Series {
                name: format!("Ps at {h:.0} m"),
                pts: (0..=40)
                    .map(|i| {
                        let m = 0.2 + 1.8 * i as f64 / 40.0;
                        (
                            m,
                            c.thrust_drag(*h, m * at.sound_speed)
                                .map(|(t, dr, _)| (t - dr) * m * at.sound_speed / w)
                                .unwrap_or(f64::NAN),
                        )
                    })
                    .collect(),
                marker: false,
            }
        })
        .collect();
    sec.fig(Figure {
        caption: "Specific excess power versus Mach".into(),
        x_label: "Mach".into(),
        y_label: "$P_s$ (m/s)".into(),
        series,
        note: String::new(),
    });
    let env: Vec<(f64, f64)> = (0..=36)
        .map(|i| {
            let m = 0.2 + 1.8 * i as f64 / 36.0;
            let mut top = f64::NAN;
            let mut h = 0.0;
            while h <= 22000.0 {
                let at = isa(h);
                if let Some((t, dr, cl)) = c.thrust_drag(h, m * at.sound_speed) {
                    if t >= dr && cl <= a.cl_max_clean {
                        top = h;
                    }
                }
                h += 250.0;
            }
            (m, top / 1000.0)
        })
        .collect();
    sec.fig(Figure {
        caption: "Level-flight envelope (Ps = 0 boundary, clean CLmax limit)".into(),
        x_label: "Mach".into(),
        y_label: "Altitude (km)".into(),
        series: vec![Series {
            name: "Envelope".into(),
            pts: env,
            marker: false,
        }],
        note: "No structural or aerothermal limit is applied.".into(),
    });
    // Range / endurance.
    let mut rows: Rows = vec![];
    let mut cruise: Option<(f64, f64, f64)> = None;
    for (i, sg) in c.p.mission.iter().enumerate() {
        if let Segment::Cruise {
            name,
            range,
            altitude,
            mach,
            speed,
            sfc,
        } = sg
        {
            let at = isa(altitude.0);
            let v = match (mach, speed) {
                (Some(m), _) => m * at.sound_speed,
                (_, Some(v)) => v.0,
                _ => 0.0,
            };
            let ld = d
                .sized
                .mission
                .segments
                .get(i)
                .and_then(|x| x.l_over_d)
                .unwrap_or(f64::NAN);
            if cruise.is_none() {
                cruise = Some((v, ld, sfc.0));
            }
            rows.push(vec![
                name.clone(),
                g(range.0 / 1000.0),
                g(v),
                g(ld),
                g(sfc.0 * 3600.0),
                g(v * ld / sfc.0 / 1000.0),
            ]);
        }
    }
    if !rows.is_empty() {
        sec.table(
            "Cruise segments",
            &[
                "Segment",
                "Range (km)",
                "V (m/s)",
                "L/D",
                "sfc (1/h)",
                "Breguet range factor V L/D / c (km)",
            ],
            rows,
            "",
        );
    }
    if let Some((v, ld, cc)) = cruise {
        let z = &d.sized;
        let burn = |f: f64| f / c.p.masses.fuel_reserve_factor;
        let mut pr: Rows = vec![];
        let mut pts = vec![];
        for f in [1.0, 0.75, 0.5, 0.25, 0.0] {
            let pay = z.payload * f;
            let fuel = z.fuel + (z.payload - pay);
            let range = v * ld / cc * (z.w0 / (z.w0 - burn(fuel))).ln() / 1000.0;
            pr.push(vec![g(f * 100.0), g(pay), g(fuel), g(z.w0), g(range)]);
            pts.push((range, pay));
        }
        sec.table("Payload-range (cruise-only Breguet, W0 held at design value)", &["Payload (%)", "Payload (kg)", "Fuel (kg)", "$W_0$ (kg)", "Range (km)"], pr, "Trading payload for fuel at constant W0. Climb, descent and reserve segments are not subtracted, so ranges are an upper bound.");
        sec.fig(Figure {
            caption: "Payload-range diagram".into(),
            x_label: "Range (km)".into(),
            y_label: "Payload (kg)".into(),
            series: vec![Series {
                name: "Payload-range".into(),
                pts,
                marker: false,
            }],
            note: String::new(),
        });
    }
    sec
}

/// Subsections for the report-only depth modules (loads, structures, subsystems, installation,
/// environment, aeroelastics) the project has tables for. `sheet` selects the module.
fn depth_sub(c: &Cx, sheet: &str) -> Option<Section> {
    let dp = c.s.depth.as_ref()?;
    let (title, _, tables) = dp.groups().into_iter().find(|g| g.1 == sheet)?;
    let mut sub = Section::new(title);
    if let (Some(v), "Loads") = (&dp.loads, sheet) {
        let pts = |l: &[acd_core::loads::VnPoint]| l.iter().map(|p| (p.v, p.n)).collect::<Vec<_>>();
        sub.fig(Figure {
            caption: "V-n diagram".into(),
            x_label: "Equivalent airspeed (m/s)".into(),
            y_label: "Load factor n".into(),
            series: vec![
                Series {
                    name: "Maneuver envelope".into(),
                    pts: pts(&v.maneuver),
                    marker: false,
                },
                Series {
                    name: "Positive gust".into(),
                    pts: pts(&v.gust_up),
                    marker: false,
                },
                Series {
                    name: "Negative gust".into(),
                    pts: pts(&v.gust_down),
                    marker: false,
                },
            ],
            note: format!(
                "VA {:.1}, VB {:.1}, VC {:.1}, VD {:.1} m/s EAS; limit load factors {:+.2} g ({}) and {:+.2} g ({}).",
                v.va, v.vb, v.vc, v.vd, v.n_limit_pos, v.positive_driver, v.n_limit_neg, v.negative_driver
            ),
        });
    }
    for t in &tables {
        let header: Vec<&str> = if t.header.is_empty() {
            vec!["Item", "Value"]
        } else {
            t.header.iter().map(|h| h.as_str()).collect()
        };
        sub.table(&t.title, &header, t.rows.clone(), &t.notes.join(" "));
    }
    Some(sub)
}

/// Report lines for report-only tables that were present but could not be evaluated.
fn depth_errors(c: &Cx, sec: &mut Section) {
    if let Some(dp) = &c.s.depth {
        for e in &dp.errors {
            sec.p(format!("Not evaluated: {e}"));
        }
    }
}

// ---------------------------------------------------------------- 13 structures
fn structures(c: &Cx) -> Section {
    let mut sec = Section::new("Structures and loads");
    let Some(d) = c.d else {
        sec.hook("Structural sizing needs a feasible design point.");
        return sec;
    };
    if c.s.depth.as_ref().is_some_and(|dp| dp.loads.is_some()) {
        // The loads module supplies the V-n diagram, so the first-cut estimate below is not needed.
        sec.p("The V-n diagram, limit and ultimate load factors come from the project's `[loads]` table (CS-23 / FAR 23 style maneuver and gust envelope). Structural sizing and the aeroelastic first look follow when their tables are present.");
        for m in ["Loads", "Structures", "Aeroelastics"] {
            if let Some(sub) = depth_sub(c, m) {
                sec.sub(sub);
            }
        }
        depth_errors(c, &mut sec);
        return sec;
    }
    let w = d.sized.w0 * G0;
    let a = &c.res.aero;
    let n_req = c
        .res
        .constraints
        .iter()
        .filter_map(|k| match &k.kind {
            K::Turn { n, .. } | K::SpecificExcessPower { n, .. } => Some(*n),
            _ => None,
        })
        .fold(1.0f64, f64::max);
    let n_lim = n_req.max(2.5);
    let vs = (2.0 * w / d.wing_area / (isa(0.0).density * a.cl_max_clean)).sqrt();
    let vc = c
        .res
        .constraints
        .iter()
        .filter_map(|k| {
            let at = isa(kind_cond(&k.kind, 340.0).0);
            kind_cond(&k.kind, at.sound_speed).2
        })
        .fold(vs * 1.8, f64::max);
    let va = vs * n_lim.sqrt();
    let vd = 1.25 * vc;
    sec.p("Load factors come from the maneuver requirements; the design limit factor is the larger of the highest requirement and 2.5. A first V-n diagram and wing root bending moment follow; the full loads and structures module replaces these when it lands.");
    sec.table(
        "Design loads",
        &ITEM_H,
        vec![
            item(
                "Highest required load factor",
                "n_req",
                g(n_req),
                "-",
                "turn and Ps requirements",
            ),
            item(
                "Limit load factor",
                "n_lim",
                g(n_lim),
                "-",
                "max(n_req, 2.5)",
            ),
            item(
                "Negative limit load factor",
                "n_neg",
                g(-0.4 * n_lim),
                "-",
                "0.4 n_lim (FAR 23 style)",
            ),
            item(
                "Ultimate load factor",
                "n_ult",
                g(1.5 * n_lim),
                "-",
                "factor of safety 1.5",
            ),
            item(
                "Stall speed, clean, SL",
                "Vs1",
                g(vs),
                "m/s",
                "sqrt(2 W/(rho S CLmax))",
            ),
            item("Maneuver speed", "VA", g(va), "m/s", "Vs sqrt(n_lim)"),
            item(
                "Design cruise speed",
                "VC",
                g(vc),
                "m/s",
                "fastest requirement",
            ),
            item("Design dive speed", "VD", g(vd), "m/s", "1.25 VC"),
            item(
                "Limit load",
                "n_lim W",
                g(n_lim * w / 1000.0),
                "kN",
                "n_lim W0 g",
            ),
            item(
                "Ultimate load",
                "n_ult W",
                g(1.5 * n_lim * w / 1000.0),
                "kN",
                "1.5 n_lim W0 g",
            ),
        ],
        "Speeds are equivalent airspeeds at sea level.",
    );
    let mut pos = vec![];
    let mut neg = vec![];
    for i in 0..=30 {
        let v = va * i as f64 / 30.0;
        pos.push((v, (v / vs).powi(2).min(n_lim)));
        neg.push((v, -((v / vs).powi(2) * 0.5).min(0.4 * n_lim)));
    }
    pos.push((vd, n_lim));
    pos.push((vd, 0.0));
    neg.push((vd, -0.4 * n_lim));
    neg.push((vd, 0.0));
    sec.fig(Figure {
        caption: "V-n maneuver envelope".into(),
        x_label: "Equivalent airspeed (m/s)".into(),
        y_label: "Load factor n".into(),
        series: vec![
            Series {
                name: "Positive".into(),
                pts: pos,
                marker: false,
            },
            Series {
                name: "Negative".into(),
                pts: neg,
                marker: false,
            },
        ],
        note: "Gust lines require the lift-curve slope and are added with the loads module.".into(),
    });
    let ar =
        c.s.stability
            .as_ref()
            .map(|s| s.span * s.span / s.wing_area)
            .or(c.p.aero_buildup.as_ref().map(|b| b.aspect_ratio));
    if let Some(ar) = ar {
        let b = (ar * d.wing_area).sqrt();
        let m = n_lim * w * b / (3.0 * std::f64::consts::PI);
        sec.table(
            "Wing root bending",
            &ITEM_H,
            vec![
                item(
                    "Aspect ratio",
                    "AR",
                    g(ar),
                    "-",
                    "stability or drag-buildup input",
                ),
                item("Span", "b", g(b), "m", "sqrt(AR S)"),
                item(
                    "Limit root bending moment",
                    "M_root",
                    g(m / 1000.0),
                    "kN m",
                    "elliptical lift, n W b / (3 pi), no inertia relief",
                ),
                item(
                    "Ultimate root bending moment",
                    "M_ult",
                    g(1.5 * m / 1000.0),
                    "kN m",
                    "1.5 x limit",
                ),
            ],
            "Conservative: wing and fuel inertia relief ignored.",
        );
    }
    let mut any = false;
    for m in ["Structures", "Aeroelastics"] {
        if let Some(sub) = depth_sub(c, m) {
            sec.sub(sub);
            any = true;
        }
    }
    depth_errors(c, &mut sec);
    if !any {
        sec.hook("Add `[loads]` (V-n diagram), `[structures]` (wing box and fuselage shell) and `[aeroelastics]` tables to the project to replace the first-cut estimate above with the full loads and structures modules.");
    }
    sec
}

// ---------------------------------------------------------------- 14 geometry
fn geometry(c: &Cx) -> Section {
    let mut sec = Section::new("Geometry and outer mold line");
    let Some(d) = c.d else {
        sec.hook("Geometry needs a feasible design point.");
        return sec;
    };
    let mut rows: Rows = vec![];
    let (a, au) = c.u(Dim::Area, d.wing_area);
    rows.push(item("Wing reference area", "S", a, au, "W0 g / (W/S)"));
    rows.push(item(
        "Wing reference area",
        "S",
        g(d.wing_area),
        "m2",
        "same, SI",
    ));
    if let Some(st) = &c.s.stability {
        let ar = st.span * st.span / st.wing_area;
        let taper = c.p.stability.as_ref().map(|i| i.taper).unwrap_or(1.0);
        let cr = 2.0 * st.wing_area / (st.span * (1.0 + taper));
        rows.extend([
            item("Span", "b", g(st.span), "m", "sqrt(AR S)"),
            item("Aspect ratio", "AR", g(ar), "-", "input"),
            item("Taper ratio", "lambda", g(taper), "-", "input"),
            item("Root chord", "c_r", g(cr), "m", "2 S / (b (1 + lambda))"),
            item("Tip chord", "c_t", g(cr * taper), "m", "lambda c_r"),
            item(
                "Mean aerodynamic chord",
                "MAC",
                g(st.mac),
                "m",
                "stability analysis",
            ),
            item(
                "Horizontal tail area",
                "St",
                g(st.htail_area),
                "m2",
                "tail sizing",
            ),
            item(
                "Vertical tail area",
                "Sv",
                g(st.vtail_area),
                "m2",
                "tail sizing",
            ),
        ]);
        if let Some(i) = &c.p.stability {
            rows.extend([
                item(
                    "Quarter-chord sweep",
                    "Lambda_c/4",
                    g(i.sweep_quarter_deg),
                    "deg",
                    "input",
                ),
                item("Dihedral", "Gamma", g(i.dihedral_deg), "deg", "input"),
                item(
                    "Fuselage length",
                    "l_f",
                    g(i.fuselage_length_m),
                    "m",
                    "input",
                ),
                item(
                    "Fuselage diameter",
                    "d_f",
                    g(i.fuselage_diameter_m),
                    "m",
                    "input",
                ),
                item(
                    "Fineness ratio",
                    "l/d",
                    g(i.fuselage_length_m / i.fuselage_diameter_m),
                    "-",
                    "l_f / d_f",
                ),
            ]);
        }
    } else if let Some(b) = &c.p.aero_buildup {
        let bspan = (b.aspect_ratio * d.wing_area).sqrt();
        rows.push(item(
            "Aspect ratio",
            "AR",
            g(b.aspect_ratio),
            "-",
            "drag buildup input",
        ));
        rows.push(item("Span", "b", g(bspan), "m", "sqrt(AR S)"));
        rows.push(item(
            "Leading-edge sweep",
            "Lambda_LE",
            g(b.le_sweep_deg),
            "deg",
            "drag buildup input",
        ));
        rows.push(item(
            "Mean chord",
            "c_bar",
            g(d.wing_area / bspan),
            "m",
            "S / b",
        ));
    }
    let rho_f = if matches!(
        &c.p.propulsion,
        Propulsion::Propeller {
            lapse: acd_core::propulsion::PropLapse::Piston,
            ..
        }
    ) {
        720.0
    } else {
        800.0
    };
    rows.push(item(
        "Fuel density assumed",
        "rho_f",
        g(rho_f),
        "kg/m3",
        if rho_f < 750.0 {
            "avgas"
        } else {
            "Jet A / JP-8"
        },
    ));
    rows.push(item(
        "Fuel volume required",
        "V_f",
        g(d.sized.fuel / rho_f),
        "m3",
        "Wf / rho_f",
    ));
    rows.push(item(
        "Fuel volume required",
        "V_f",
        g(d.sized.fuel / rho_f * 264.172),
        "US gal",
        "unit conversion",
    ));
    rows.push(item("Wing loading", "W/S", g(d.ws), "N/m2", "design point"));
    sec.table("Dimensions and volumes", &ITEM_H, rows, "");
    if let Some(b) = &c.p.aero_buildup {
        let rows: Rows = b
            .buildup
            .components
            .iter()
            .map(|x| {
                vec![
                    x.name.clone(),
                    g(x.s_wet),
                    g(x.s_wet * d.wing_area),
                    g(x.length),
                    g(x.q),
                    g(x.laminar),
                ]
            })
            .collect();
        sec.table(
            "Component wetted areas (from the drag buildup)",
            &[
                "Component",
                "Swet/S",
                "Swet (m2)",
                "Length (m)",
                "Interference q",
                "Laminar fraction",
            ],
            rows,
            "Wetted areas are ratios to the wing area in the project file.",
        );
    }
    sec.hook("3-view drawings, lofted surfaces, STEP/IGES/.vsp3/STL exports, area-ruling and volume distributions from the OML design module.");
    sec
}

// ---------------------------------------------------------------- 15 subsystems
fn subsystems(c: &Cx) -> Section {
    let mut sec = Section::new("Subsystems");
    sec.p("Subsystem mass and power are carried at the level the project provides: fixed equipment as a fraction of W0 in the simple model, or the Class II groups when a component buildup exists.");
    if let Some(d) = c.d {
        let z = &d.sized;
        sec.table(
            "Subsystem-related masses",
            &ITEM_H,
            vec![
                item(
                    "Fixed equipment, structure and other empty",
                    "Wfix",
                    g(z.fixed),
                    "kg",
                    "weight closure",
                ),
                item(
                    "Lift-system hardware (VTOL / STOL)",
                    "Wlift",
                    g(z.lift_system),
                    "kg",
                    "layout",
                ),
                item("Engine group", "Weng", g(z.engine), "kg", "weight closure"),
            ],
            "",
        );
    }
    let mut any = false;
    for m in ["Subsystems", "Environment"] {
        if let Some(sub) = depth_sub(c, m) {
            sec.sub(sub);
            any = true;
        }
    }
    if !any {
        sec.hook("Add a `[subsystems]` table (fuel, electrical, hydraulics, thermal) and an `[environment]` table to the project to report those first looks here.");
    }
    sec
}

// ---------------------------------------------------------------- 16 cost
fn cost(c: &Cx) -> Section {
    let mut sec = Section::new("Cost");
    let Some(d) = c.d else {
        sec.hook("Cost needs a feasible design point.");
        return sec;
    };
    let ci = c.p.cost_inputs().unwrap_or_default();
    let cons = &c.res.constraints;
    let est = |q: f64| {
        let mut i = ci.clone();
        i.quantity = q;
        acd_core::cost::estimate(
            &i,
            d.sized.empty,
            acd_core::cost::max_speed_kmh(cons),
            acd_core::cost::max_mach(cons),
            d.installed,
            c.prop(),
        )
    };
    let b = est(ci.quantity);
    sec.p("Development, tooling and production cost use the Raymer DAPCA IV regressions (1.7 of Aircraft Design, ch. 18) with the project's wrap rates and escalation.");
    sec.table(
        "Cost inputs",
        &ITEM_H,
        vec![
            item(
                "Production quantity",
                "Q",
                g(ci.quantity),
                "aircraft",
                "project file or default",
            ),
            item(
                "Flight test aircraft",
                "FTA",
                g(ci.flight_test_aircraft),
                "aircraft",
                "project file or default",
            ),
            item(
                "Engines per aircraft",
                "Neng",
                g(ci.engines),
                "-",
                "project file or default",
            ),
            item(
                "Material factor",
                "Fmat",
                g(ci.material_factor),
                "-",
                "project file or default",
            ),
            item(
                "Escalation",
                "-",
                g(ci.escalation),
                "-",
                "project file or default",
            ),
            item(
                "Fastest requirement speed",
                "Vmax",
                g(acd_core::cost::max_speed_kmh(cons)),
                "km/h",
                "constraints",
            ),
        ],
        "",
    );
    let rows: Rows = [
        ("Engineering", b.engineering),
        ("Tooling", b.tooling),
        ("Manufacturing", b.manufacturing),
        ("Quality control", b.quality_control),
        ("Development support", b.development_support),
        ("Flight test", b.flight_test),
        ("Materials", b.materials),
        ("Engines", b.engines),
        ("Avionics", b.avionics),
        ("Total programme", b.total),
        ("Per aircraft", b.per_aircraft),
    ]
    .iter()
    .map(|(n, v)| vec![n.to_string(), g(*v / 1.0e6), g(v / b.total * 100.0)])
    .collect();
    sec.table(
        "Cost breakdown",
        &["Item", "Cost (USD million)", "Share of programme (%)"],
        rows,
        "Escalated USD per Raymer DAPCA IV.",
    );
    let rows: Rows = [10.0, 50.0, 100.0, 250.0, 500.0, 1000.0]
        .iter()
        .map(|q| {
            let e = est(*q);
            vec![g(*q), g(e.total / 1.0e6), g(e.per_aircraft / 1.0e6)]
        })
        .collect();
    sec.table(
        "Cost versus production quantity",
        &[
            "Quantity",
            "Programme (USD million)",
            "Per aircraft (USD million)",
        ],
        rows,
        "Learning-curve effects are inside DAPCA IV.",
    );
    sec
}

// ---------------------------------------------------------------- 17 MDO
fn mdo(c: &Cx) -> Section {
    let mut sec = Section::new("Multidisciplinary design optimisation");
    sec.p(format!("The sizing problem is a constrained optimisation: minimise {} over wing loading and thrust (power) loading subject to every requirement. The grid sweep used here is exact for two variables; the OpenMDAO and native optimisers extend the same model to geometry variables.", c.s.objective_label));
    sec.table(
        "Problem statement",
        &ITEM_H,
        vec![
            item(
                "Objective",
                "J",
                c.s.objective_label.clone(),
                "-",
                "project file",
            ),
            item(
                "Design variable 1",
                "W/S",
                format!("{} to {}", g(c.p.sweep.ws_min.0), g(c.p.sweep.ws_max.0)),
                "N/m2",
                "sweep",
            ),
            item(
                "Design variable 2",
                "T/W or P/W",
                format!(
                    "0 to {}",
                    c.p.sweep
                        .loading_max
                        .map(g)
                        .unwrap_or("1.4 x max requirement".into())
                ),
                "-",
                "sweep",
            ),
            item(
                "Constraints",
                "-",
                format!("{}", c.res.constraints.len()),
                "-",
                "project file + layout",
            ),
            item(
                "Sweep resolution",
                "-",
                format!("{} x {}", c.p.sweep.n_ws, c.p.sweep.n_loading),
                "points",
                "project file",
            ),
        ],
        "",
    );
    if let Some(m) = &c.p.mdo {
        let mut kv = vec![];
        if let Ok(v) = serde_json::to_value(m) {
            flatten(&v, "", &mut kv);
        }
        sec.table(
            "Optimiser settings from the `[mdo]` section",
            &["Item", "Value"],
            kv.into_iter().map(|(a, b)| vec![a, b]).collect(),
            "Read by the Python/OpenMDAO engine and the native optimiser.",
        );
    }
    if let Some(d) = c.d {
        let pf = c.r.pareto.cloned().unwrap_or_else(|| {
            acd_core::pareto::pareto_front(c.p, c.s, &[Metric::TakeoffWeight, Metric::Cost], None)
        });
        let m = |v: f64| v;
        let rows: Rows = pf
            .front
            .iter()
            .step_by((pf.front.len() / 25).max(1))
            .map(|f| {
                vec![
                    g(f.candidate.ws),
                    g(f.candidate.loading),
                    g(m(f.candidate.w0)),
                    g(f.candidate.empty),
                    g(f.candidate.fuel),
                    g(f.candidate.wing_area),
                    g(f.candidate.installed / 1000.0),
                    g(f.candidate.cost / 1.0e6),
                ]
            })
            .collect();
        let mut s = Section::new("Pareto front");
        s.table(
            &format!(
                "Non-dominated designs ({} evaluated)",
                pf.candidates_evaluated
            ),
            &[
                "W/S (N/m2)",
                "Loading",
                "$W_0$ (kg)",
                "$W_e$ (kg)",
                "$W_f$ (kg)",
                "S (m2)",
                "Installed (kN or kW)",
                "Cost (USD million)",
            ],
            rows,
            &format!(
                "Objectives: {}.",
                pf.objectives
                    .iter()
                    .map(|o| o.label())
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
        );
        let pts: Vec<(f64, f64)> = pf
            .front
            .iter()
            .map(|f| (f.candidate.w0, f.candidate.cost / 1.0e6))
            .collect();
        s.fig(Figure {
            caption: "Pareto front, takeoff mass versus cost".into(),
            x_label: "$W_0$ (kg)".into(),
            y_label: "Cost per aircraft (USD million)".into(),
            series: vec![Series {
                name: "Front".into(),
                pts,
                marker: false,
            }],
            note: String::new(),
        });
        sec.sub(s);
        let mut o = Section::new("Optimum");
        o.table(
            "Optimum design",
            &ITEM_H,
            vec![
                item(
                    "Minimum objective",
                    "J*",
                    g(d.objective),
                    "kg",
                    &c.s.objective_label,
                ),
                item("Wing loading", "W/S*", g(d.ws), "N/m2", "design point"),
                item("Loading", "T/W*", g(d.loading), "-", "design point"),
                item(
                    "Active constraints",
                    "-",
                    d.active.join(", "),
                    "-",
                    "design point",
                ),
            ],
            "",
        );
        sec.sub(o);
    }
    sec
}

// ---------------------------------------------------------------- 18 trades and uncertainty
fn w0_of(p: &Project) -> Option<f64> {
    let mut q = p.clone();
    q.sweep.n_loading = 2;
    solve(&q).design.map(|d| d.sized.w0)
}

type Tweak = (&'static str, Box<dyn Fn(&mut Project, f64)>);

fn tweaks(p: &Project) -> Vec<Tweak> {
    let mut v: Vec<Tweak> = vec![];
    if p.aero_buildup.is_none() && p.aero_cfd.is_none() {
        v.push(("CD0", Box::new(|p, f| p.aero.cd0 *= f)));
        v.push(("K1 (induced drag)", Box::new(|p, f| p.aero.k1 *= f)));
    }
    v.push(("CLmax clean", Box::new(|p, f| p.aero.cl_max_clean *= f)));
    v.push(("CLmax takeoff", Box::new(|p, f| p.aero.cl_max_takeoff *= f)));
    v.push(("CLmax landing", Box::new(|p, f| p.aero.cl_max_landing *= f)));
    v.push(("Payload", Box::new(|p, f| p.masses.payload.0 *= f)));
    v.push((
        "Fixed mass fraction",
        Box::new(|p, f| p.masses.fixed_fraction *= f),
    ));
    v.push((
        "Wing mass per area",
        Box::new(|p, f| p.masses.wing_mass_per_area *= f),
    ));
    v.push((
        "Engine specific mass",
        Box::new(|p, f| p.masses.engine_specific *= f),
    ));
    v.push((
        "Fuel reserve factor",
        Box::new(|p, f| {
            p.masses.fuel_reserve_factor = 1.0 + (p.masses.fuel_reserve_factor - 1.0) * f
        }),
    ));
    v
}

fn trades(c: &Cx) -> Section {
    let mut sec = Section::new("Trade studies and uncertainty");
    let Some(d) = c.d else {
        sec.hook("Trades need a feasible design point.");
        return sec;
    };
    let base = d.sized.w0;
    sec.p("Sensitivities re-solve the whole design (constraints, sweep, closure) for each perturbed input, so the result includes the shift of the design point. Uncertainty propagation samples the same inputs uniformly within a band and reports the spread of takeoff mass.");
    let tw = tweaks(c.p);
    let mut rows: Rows = vec![];
    let mut bars: Vec<(f64, f64)> = vec![];
    for (i, (n, f)) in tw.iter().enumerate() {
        let (mut lo, mut hi) = (c.p.clone(), c.p.clone());
        f(&mut lo, 0.9);
        f(&mut hi, 1.1);
        let (a, b) = (w0_of(&lo), w0_of(&hi));
        rows.push(vec![
            n.to_string(),
            a.map(g).unwrap_or("infeasible".into()),
            g(base),
            b.map(g).unwrap_or("infeasible".into()),
            match (a, b) {
                (Some(a), Some(b)) => g((b - a) / base * 100.0 / 0.2),
                _ => "-".into(),
            },
            match (a, b) {
                (Some(a), Some(b)) => g((b - a).abs()),
                _ => "-".into(),
            },
        ]);
        if let (Some(a), Some(b)) = (a, b) {
            bars.push((i as f64, (b - a) / base * 100.0 / 0.2));
        }
    }
    sec.table(
        "Takeoff mass sensitivity to +-10 % input changes",
        &[
            "Input",
            "W0 at -10 % (kg)",
            "W0 base (kg)",
            "W0 at +10 % (kg)",
            "Elasticity (% W0 per % input)",
            "Swing (kg)",
        ],
        rows,
        "Elasticity from the central difference. Layout multipliers apply on top.",
    );
    sec.fig(Figure {
        caption: "Elasticity of W0 by input (index as in the table)".into(),
        x_label: "Input index".into(),
        y_label: "% W0 per % input".into(),
        series: vec![Series {
            name: "Elasticity".into(),
            pts: bars,
            marker: true,
        }],
        note: String::new(),
    });
    // Monte Carlo.
    let n = 120usize;
    let mut seed: u64 = 0x2545F4914F6CDD1D;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut samples: Vec<f64> = vec![];
    for _ in 0..n {
        let mut q = c.p.clone();
        for (_, f) in &tw {
            f(&mut q, 0.95 + 0.1 * rnd());
        }
        if let Some(w) = w0_of(&q) {
            samples.push(w);
        }
    }
    if samples.len() > 10 {
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let k = samples.len() as f64;
        let mean = samples.iter().sum::<f64>() / k;
        let sd = (samples.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (k - 1.0)).sqrt();
        let pc = |q: f64| samples[((q * (k - 1.0)).round() as usize).min(samples.len() - 1)];
        let mut u = Section::new("Uncertainty propagation");
        u.table(
            "Takeoff mass distribution under +-5 % input uncertainty",
            &ITEM_H,
            vec![
                item(
                    "Samples",
                    "N",
                    format!("{}", samples.len()),
                    "-",
                    "xorshift64, fixed seed",
                ),
                item("Mean", "mu", g(mean), "kg", "sample"),
                item("Standard deviation", "sigma_sd", g(sd), "kg", "sample"),
                item("5th percentile", "P05", g(pc(0.05)), "kg", "sample"),
                item("Median", "P50", g(pc(0.5)), "kg", "sample"),
                item("95th percentile", "P95", g(pc(0.95)), "kg", "sample"),
                item(
                    "Coefficient of variation",
                    "CV",
                    g(sd / mean * 100.0),
                    "%",
                    "sigma / mu",
                ),
                item("Base design", "-", g(base), "kg", "deterministic"),
            ],
            "Every adjustable mass and aero input is varied independently and uniformly.",
        );
        let (lo, hi) = (samples[0], samples[samples.len() - 1]);
        let nb = 12;
        let mut hist = vec![0.0; nb];
        for x in &samples {
            hist[(((x - lo) / (hi - lo + 1e-9)) * nb as f64) as usize] += 1.0;
        }
        u.fig(Figure {
            caption: "Distribution of takeoff mass".into(),
            x_label: "$W_0$ (kg)".into(),
            y_label: "Samples".into(),
            series: vec![Series {
                name: "Histogram".into(),
                pts: hist
                    .iter()
                    .enumerate()
                    .map(|(i, h)| (lo + (hi - lo) * (i as f64 + 0.5) / nb as f64, *h))
                    .collect(),
                marker: false,
            }],
            note: String::new(),
        });
        sec.sub(u);
    }
    // Mission trades.
    let mut t = Section::new("Payload and requirement trades");
    let mut rows: Rows = vec![];
    for f in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
        let mut q = c.p.clone();
        q.masses.payload.0 *= f;
        rows.push(match solve(&q).design {
            Some(x) => vec![
                g(f * c.p.masses.payload.0),
                g(x.sized.w0),
                g(x.sized.empty),
                g(x.sized.fuel),
                g(x.ws),
                g(x.loading),
                g(x.sized.w0 / x.sized.payload),
            ],
            None => vec![
                g(f * c.p.masses.payload.0),
                "infeasible".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
                "-".into(),
            ],
        });
    }
    t.table(
        "Growth with payload",
        &[
            "Payload (kg)",
            "$W_0$ (kg)",
            "$W_e$ (kg)",
            "$W_f$ (kg)",
            "W/S (N/m2)",
            "Loading",
            "W0 / payload",
        ],
        rows,
        "Same requirements and mission, payload scaled.",
    );
    sec.sub(t);
    sec
}

// ---------------------------------------------------------------- 19 risk
fn risk(c: &Cx) -> Section {
    let mut sec = Section::new("Risk assessment");
    sec.p("Risks are scored automatically from design margins: likelihood from the margin to the limit, consequence from the weight sensitivity or the requirement type. The register is a starting point for the programme risk review, not a substitute for it.");
    let mut rows: Rows = vec![];
    let lik = |m: f64| {
        if m < 2.0 {
            "high"
        } else if m < 8.0 {
            "medium"
        } else {
            "low"
        }
    };
    if let Some(d) = c.d {
        for (n, v) in &d.per_constraint {
            if let Some(v) = v {
                let m = (d.loading - v) / d.loading * 100.0;
                rows.push(vec![
                    format!("Requirement {n} margin"),
                    g(m),
                    lik(m).into(),
                    if d.active.contains(n) {
                        "high (sizes the aircraft)".into()
                    } else {
                        "medium".into()
                    },
                    "Keep margin under growth; re-check after each weight update".into(),
                ]);
            }
        }
        let mf = d.sized.mission.fuel_fraction;
        rows.push(vec![
            "Mission fuel fraction".into(),
            g(mf * 100.0),
            if mf > 0.45 {
                "high".into()
            } else if mf > 0.3 {
                "medium".into()
            } else {
                "low".into()
            },
            "high (W0 growth is amplified)".into(),
            "Check sfc, L/D and range assumptions".into(),
        ]);
        let growth = 1.0 / (1.0 - mf - d.sized.empty / d.sized.w0);
        rows.push(vec![
            "Weight growth leverage".into(),
            g(growth),
            if growth > 3.5 {
                "high".into()
            } else {
                "medium".into()
            },
            "high".into(),
            "Each kg of empty mass grows W0 by this factor".into(),
        ]);
    }
    if let Some(st) = &c.s.stability {
        for k in st
            .checks
            .iter()
            .filter(|k| k.status != acd_core::stability::Status::Ok)
        {
            rows.push(vec![
                format!("Stability: {}", k.name),
                g(k.value),
                "high".into(),
                "medium".into(),
                k.note.clone(),
            ]);
        }
    }
    if c.p.aero_buildup.is_none() && c.p.aero_cfd.is_none() {
        rows.push(vec![
            "Drag polar is an entered estimate".into(),
            "-".into(),
            "medium".into(),
            "high".into(),
            "Add a component buildup or CFD polar".into(),
        ]);
    }
    rows.push(vec![
        "Statistical weight scatter".into(),
        "-".into(),
        "medium".into(),
        "medium".into(),
        "Compare Class I regressions and add Class II buildup".into(),
    ]);
    let ids: Rows = rows
        .into_iter()
        .enumerate()
        .map(|(i, mut r)| {
            r.insert(0, format!("R{:02}", i + 1));
            r
        })
        .collect();
    sec.table(
        "Risk register",
        &[
            "ID",
            "Risk",
            "Margin or value",
            "Likelihood",
            "Consequence",
            "Mitigation",
        ],
        ids,
        "Margins are percent of design loading unless noted.",
    );
    sec
}

// ---------------------------------------------------------------- 20 verification
fn verification(c: &Cx) -> Section {
    let _ = c;
    let mut sec = Section::new("Verification against textbook examples");
    sec.p("The calculation chain is checked against worked examples published in the reference books. The checks run in the `acd-validation` crate (`cargo test -p acd-validation`) on every build; the table lists what each one covers.");
    let rows: Rows = [
        ("mattingly_aaf.rs", "Mattingly, Heiser & Pratt, Aircraft Engine Design 2e, ch. 2", "Constraint analysis of the advanced attack fighter: master equation, lapse, takeoff, landing"),
        ("mattingly_takeoff.rs", "Mattingly et al., ch. 2", "Takeoff roll and obstacle distance"),
        ("aaf_design_point.rs", "Mattingly et al., ch. 2", "Design point of the AAF example"),
        ("nicolai_examples.rs", "Nicolai & Carichner, Fundamentals of Aircraft and Airship Design Vol. 1, ch. 6", "Constraint equations 6.3 and 6.5"),
        ("raymer_asw.rs", "Raymer, Aircraft Design 6th ed., ch. 5-6", "Anti-submarine aircraft takeoff curve and sizing"),
        ("roskam_part1_ch2.rs", "Roskam, Airplane Design Part I, ch. 2", "Weight sizing regressions"),
        ("roskam_part1_ch3.rs", "Roskam, Airplane Design Part I, ch. 3", "Performance constraint sizing"),
        ("roskam_part5_examples.rs", "Roskam, Airplane Design Part V", "Component weight examples"),
        ("sadraey_example_4_4.rs", "Sadraey, Aircraft Design: A Systems Engineering Approach, ex. 4.4", "Wing loading and thrust loading"),
        ("torenbeek_ch9.rs", "Torenbeek, Advanced Aircraft Design 2013, ch. 9", "Performance-based preliminary sizing"),
        ("parallel_determinism.rs", "-", "Parallel sweep gives identical results on every run"),
    ].iter().map(|(t, b, w)| vec![t.to_string(), b.to_string(), w.to_string(), "automated test".into()]).collect();
    sec.table(
        "Validation suite",
        &["Test file", "Book", "What is checked", "Status"],
        rows,
        "Textbook values are reproduced within the tolerances stated in each test.",
    );
    sec.hook("Results of the end-to-end real-aircraft benchmarks (published designs versus sized results) land here from the benchmark module.");
    sec
}

// ---------------------------------------------------------------- appendices
fn app_inputs(c: &Cx) -> Section {
    let mut sec = Section::new("Complete input listing");
    sec.p("Every input of the project file after defaults, as read by the solver.");
    let mut kv = vec![];
    if let Ok(v) = serde_json::to_value(c.p) {
        flatten(&v, "", &mut kv);
    }
    let rows: Rows = kv
        .into_iter()
        .map(|(a, b)| vec![a, b, "project file (or default)".into()])
        .collect();
    sec.table(
        "All project inputs",
        &["Path", "Value (SI)", "Source"],
        rows,
        "Lengths in m, speeds in m/s, masses in kg, wing loading in N/m2, sfc in 1/s.",
    );
    sec.table(
        "Layout-resolved aerodynamics",
        &ITEM_H,
        vec![
            item("CD0", "CD0", g(c.res.aero.cd0), "-", "after layout"),
            item("K1", "K1", g(c.res.aero.k1), "-", "after layout"),
            item("K2", "K2", g(c.res.aero.k2), "-", "after layout"),
            item(
                "CLmax clean",
                "CLmax",
                g(c.res.aero.cl_max_clean),
                "-",
                "after layout",
            ),
            item(
                "CLmax takeoff",
                "CLmax,TO",
                g(c.res.aero.cl_max_takeoff),
                "-",
                "after layout",
            ),
            item(
                "CLmax landing",
                "CLmax,L",
                g(c.res.aero.cl_max_landing),
                "-",
                "after layout",
            ),
            item(
                "Lift-system mass fraction",
                "-",
                g(c.res.layout.lift_system_fraction),
                "-",
                "layout",
            ),
            item(
                "Layout-added requirements",
                "-",
                format!("{}", c.res.layout.extra_constraints.len()),
                "-",
                "layout",
            ),
        ],
        "",
    );
    sec
}

fn app_atmosphere(_c: &Cx) -> Section {
    let mut sec = Section::new("Atmosphere table");
    let rows: Rows = (0..=20)
        .map(|i| {
            let h = i as f64 * 1000.0;
            let a = isa(h);
            vec![
                g(h),
                g(h / 0.3048),
                g(a.temperature),
                g(a.pressure),
                g(a.density),
                g(a.sound_speed),
                g(a.theta),
                g(a.delta),
                g(a.sigma),
            ]
        })
        .collect();
    sec.table(
        "International Standard Atmosphere",
        &[
            "Altitude (m)",
            "Altitude (ft)",
            "T (K)",
            "p (Pa)",
            "rho (kg/m3)",
            "a (m/s)",
            "theta",
            "delta",
            "sigma",
        ],
        rows,
        "ICAO / ISO 2533.",
    );
    sec
}

fn app_notes(c: &Cx) -> Section {
    let mut sec = Section::new("Assumptions and limitations");
    if c.s.notes.is_empty() {
        sec.p("No solver notes were recorded.");
    } else {
        sec.list(c.s.notes.clone());
    }
    sec.list(vec![
        "Conceptual-level accuracy: statistical and handbook methods; expect tens of percent on weights and tens of counts on drag before detailed analysis.".into(),
        "Performance results use W0 and clean configuration unless stated.".into(),
        "Sections marked as pending modules are filled in automatically when those modules supply data.".into(),
    ]);
    sec
}

fn references(c: &Cx) -> Vec<Reference> {
    let mut v: Vec<(&str, String)> = vec![];
    for m in Method::ALL {
        v.push(("m", m.citation().into()));
    }
    v.push((
        "l",
        format!(
            "Layout deltas, {}: {}",
            c.p.layout.kind.label(),
            c.p.layout.kind.sources()
        ),
    ));
    v.extend([
        ("b", "Raymer, D. P., Aircraft Design: A Conceptual Approach, 6th ed., AIAA, 2018.".into()),
        ("b", "Nicolai, L. M. and Carichner, G. E., Fundamentals of Aircraft and Airship Design, Vol. 1, AIAA, 2010.".into()),
        ("b", "Torenbeek, E., Advanced Aircraft Design, Wiley, 2013.".into()),
        ("b", "Torenbeek, E., Synthesis of Subsonic Airplane Design, Delft University Press, 1982.".into()),
        ("b", "Roskam, J., Airplane Design, Parts I to VIII, DARcorporation, 1985-2002.".into()),
        ("b", "Mattingly, J. D., Heiser, W. H. and Pratt, D. T., Aircraft Engine Design, 2nd ed., AIAA, 2002.".into()),
        ("b", "Sadraey, M., Aircraft Design: A Systems Engineering Approach, Wiley, 2013.".into()),
        ("b", "Kundu, A. K., Aircraft Design, Cambridge University Press, 2010.".into()),
        ("b", "Scholz, D., Aircraft Design lecture notes, HAW Hamburg.".into()),
        ("b", "Loftin, L. K., Subsonic Aircraft: Evolution and the Matching of Size to Performance, NASA RP-1060, 1980.".into()),
        ("b", "NASA NPR 7123.1 and NID 7120.99-04 PDR template (review package structure).".into()),
        ("b", "MIL-STD-3013, Aircraft Performance Requirements; JSSG-2001B, Air Vehicle.".into()),
        ("b", "ISO 2533:1975, Standard Atmosphere.".into()),
    ]);
    if let Some(b) = &c.s.component_weights {
        for cm in b
            .components
            .iter()
            .map(|x| x.source.clone())
            .collect::<std::collections::BTreeSet<_>>()
        {
            v.push(("w", format!("Component weight source: {cm}")));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    v.into_iter()
        .filter(|(_, t)| seen.insert(t.clone()))
        .enumerate()
        .map(|(i, (_, t))| Reference {
            key: format!("ref{}", i + 1),
            text: t,
        })
        .collect()
}
