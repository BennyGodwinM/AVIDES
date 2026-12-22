//! Auto-generated design-review packages (PDR and CDR).
//!
//! The package is structured after the public NASA PDR template (NID 7120.99, "PDR Template v4":
//! project overview, system overview, preliminary design overview, success criteria, RIDs) and the
//! AFSC technical-review outcomes for PDR (paragraph 3.4) and CDR (paragraph 3.5). Every section
//! that the project data can fill is filled; what only people can supply (agreement with the
//! sponsor, interface definitions, signatures) is a clearly marked placeholder.
//!
//! The package is deterministic for identical input (no timestamps). Outputs: `review.md`,
//! `review.html` (diagram inlined), `review.pdf`, `constraint_diagram.svg`, `requirements_trace.csv`
//! and the existing `design_buildup.pdf`.

use crate::pdf::{self, accent, MUTED, MX, RULE, STRIPE, WHITE};
use crate::pdfw::{fit, Doc, Font, Page, Rgb, A4};
use crate::view::ReportInput;
use crate::ReportError;
use acd_core::constraints::{Constraint, ConstraintKind};
use acd_core::mission::Segment;
use acd_core::units::Dim;
use acd_requirements::{Library, Param};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Which review the package is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewKind {
    Pdr,
    Cdr,
}

impl ReviewKind {
    pub fn parse(s: &str) -> Option<ReviewKind> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pdr" => Some(ReviewKind::Pdr),
            "cdr" => Some(ReviewKind::Cdr),
            _ => None,
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            ReviewKind::Pdr => "PDR",
            ReviewKind::Cdr => "CDR",
        }
    }
    pub fn long(self) -> &'static str {
        match self {
            ReviewKind::Pdr => "Preliminary Design Review",
            ReviewKind::Cdr => "Critical Design Review",
        }
    }
}

/// Options for [`write_review`].
#[derive(Clone, Debug)]
pub struct ReviewOptions {
    pub kind: ReviewKind,
    /// Requirements-library class id (see `acd classes`) to trace against; `None` traces only the
    /// project's own constraints.
    pub class: Option<String>,
    /// Review date text; default is a placeholder (the package never reads the clock).
    pub date: Option<String>,
}

impl ReviewOptions {
    pub fn new(kind: ReviewKind) -> Self {
        ReviewOptions {
            kind,
            class: None,
            date: None,
        }
    }
}

// ------------------------------------------------------------------ document model

enum Block {
    H(u8, String),
    P(String),
    Bullets(Vec<String>),
    Table {
        head: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Diagram,
}

struct Pkg {
    title: String,
    blocks: Vec<Block>,
}

impl Pkg {
    fn h(&mut self, level: u8, t: &str) {
        self.blocks.push(Block::H(level, t.into()));
    }
    fn p(&mut self, t: impl Into<String>) {
        self.blocks.push(Block::P(t.into()));
    }
    fn bullets(&mut self, v: Vec<String>) {
        self.blocks.push(Block::Bullets(v));
    }
    fn table(&mut self, head: &[&str], rows: Vec<Vec<String>>) {
        self.blocks.push(Block::Table {
            head: head.iter().map(|s| s.to_string()).collect(),
            rows,
        });
    }
}

// ------------------------------------------------------------------ requirement mapping

type Matcher = fn(&Constraint) -> bool;

/// How a library requirement id maps to the sizing model (same mapping as the Requirements tab).
fn mapping(id: &str) -> (&'static str, Option<Matcher>) {
    match id {
        "takeoff_total_distance" => (
            "Takeoff roll constraint with a 50 ft obstacle",
            Some(|c| {
                matches!(
                    &c.kind,
                    ConstraintKind::TakeoffRoll {
                        obstacle_height: Some(_),
                        ..
                    }
                )
            }),
        ),
        "liftoff_speed" => (
            "Liftoff speed factor of the takeoff roll constraint",
            Some(|c| matches!(c.kind, ConstraintKind::TakeoffRoll { .. })),
        ),
        "landing_distance" => (
            "Landing roll constraint (limits wing loading)",
            Some(|c| matches!(c.kind, ConstraintKind::LandingRoll { .. })),
        ),
        "service_ceiling" | "cruise_ceiling" | "combat_ceiling" | "level_max_speed" => (
            "Specific excess power constraint at the stated altitude and Mach",
            Some(|c| matches!(c.kind, ConstraintKind::SpecificExcessPower { .. })),
        ),
        "sustained_turn" => (
            "Turn constraint at the load factor, Ps = 0",
            Some(|c| matches!(c.kind, ConstraintKind::Turn { .. })),
        ),
        "oei_takeoff_climb_gradient" | "go_around_gradient" | "carrier_approach_oei" => (
            "Climb gradient constraint",
            Some(|c| matches!(c.kind, ConstraintKind::ClimbGradient { .. })),
        ),
        "critical_field_length" => (
            "Balanced field length constraint",
            Some(|c| matches!(c.kind, ConstraintKind::BalancedField { .. })),
        ),
        "catapult_end_speed" => ("Not modelled: catapult launch", None),
        _ => (
            "Mission and fuel allowance, applied through the mission segments",
            None,
        ),
    }
}

fn param_text(p: &Param) -> String {
    let n = |v: f64| {
        if v.fract() == 0.0 && v.abs() < 1e9 {
            format!("{v:.0}")
        } else {
            format!("{v:.4}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        }
    };
    match p {
        Param::Num(v) => n(*v),
        Param::Qty(q) => format!("{} {}", n(q.value), q.unit),
        Param::Text(t) => t.strip_prefix("text: ").unwrap_or(t).to_string(),
    }
}

fn kind_label(c: &Constraint) -> String {
    serde_json::to_value(c)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str().map(String::from)))
        .unwrap_or_else(|| "constraint".into())
}

// ------------------------------------------------------------------ status / risks

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    /// The project data supports the item.
    Supported,
    /// The project data shows a gap.
    Open,
    /// Only the review team can decide.
    Team,
}

impl Status {
    fn text(self) -> &'static str {
        match self {
            Status::Supported => "Supported by project data",
            Status::Open => "OPEN",
            Status::Team => "Review team to assess",
        }
    }
    fn mark(self) -> &'static str {
        match self {
            Status::Supported => "[x]",
            Status::Open => "[ ]",
            Status::Team => "[?]",
        }
    }
}

struct Risk {
    id: String,
    level: &'static str,
    text: String,
    source: &'static str,
}

struct Trace {
    id: String,
    title: String,
    basis: String,
    values: String,
    source: String,
    model: String,
    matched: Vec<String>,
    modelled: bool,
}

struct Analysis {
    traces: Vec<Trace>,
    class_label: Option<String>,
    class_error: Option<String>,
    risks: Vec<Risk>,
    /// (name, required loading, margin fraction) per enabled constraint.
    margins: Vec<(String, f64, Option<f64>)>,
    min_margin: Option<f64>,
}

fn analyse(r: &ReportInput, o: &ReviewOptions) -> Analysis {
    let p = r.project;
    let s = r.solution;
    let mut a = Analysis {
        traces: Vec::new(),
        class_label: None,
        class_error: None,
        risks: Vec::new(),
        margins: Vec::new(),
        min_margin: None,
    };

    // Requirements traceability against the library class.
    if let Some(cid) = &o.class {
        match Library::bundled() {
            Err(e) => a.class_error = Some(format!("requirements library failed to load: {e}")),
            Ok(lib) => match lib.class(cid) {
                None => {
                    let ids: Vec<&str> = lib.classes.iter().map(|c| c.id.as_str()).collect();
                    a.class_error = Some(format!(
                        "unknown class '{cid}' (library classes: {})",
                        ids.join(", ")
                    ));
                }
                Some(cs) => {
                    a.class_label = Some(cs.label.clone());
                    for rq in &cs.requirement {
                        let (model, matcher) = mapping(&rq.id);
                        let matched: Vec<String> = match matcher {
                            Some(m) => p
                                .constraints
                                .iter()
                                .filter(|c| c.enabled && m(c))
                                .map(|c| c.name.clone())
                                .collect(),
                            None => Vec::new(),
                        };
                        let values = rq
                            .values
                            .iter()
                            .map(|(k, v)| format!("{} = {}", k.replace('_', " "), param_text(v)))
                            .collect::<Vec<_>>()
                            .join("; ");
                        let source = rq
                            .source
                            .iter()
                            .map(|c| {
                                if c.pdf_page > 0 {
                                    format!("{} para {} (p. {})", c.doc, c.para, c.pdf_page)
                                } else {
                                    format!("{} para {}", c.doc, c.para)
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("; ");
                        a.traces.push(Trace {
                            id: rq.id.clone(),
                            title: rq.title.clone(),
                            basis: format!("{:?}", rq.basis).to_lowercase(),
                            values,
                            source,
                            model: model.into(),
                            matched,
                            modelled: matcher.is_some(),
                        });
                    }
                }
            },
        }
    }

    // Margins: how far each enabled constraint sits below the design point's required loading.
    if let Some(d) = &s.design {
        for (name, v) in &d.per_constraint {
            let m = v.map(|v| (d.loading - v) / d.loading.max(1e-12));
            a.margins.push((name.clone(), v.unwrap_or(f64::NAN), m));
        }
        a.min_margin = a
            .margins
            .iter()
            .filter_map(|(_, _, m)| *m)
            .filter(|m| *m > 0.005)
            .fold(None, |acc: Option<f64>, m| {
                Some(acc.map_or(m, |x| x.min(m)))
            });
    }

    // Risks and open items.
    let mut n = 0;
    let mut add = |level: &'static str, text: String, source: &'static str| {
        n += 1;
        a.risks.push(Risk {
            id: format!("R-{n:02}"),
            level,
            text,
            source,
        });
    };
    match &s.design {
        None => add(
            "High",
            "No feasible design point: the constraint set, weight closure or sweep range cannot be satisfied together.".into(),
            "sizing",
        ),
        Some(d) => {
            if !d.active.is_empty() {
                add(
                    "Medium",
                    format!(
                        "Sizing is driven by {} (zero margin): any change to these requirements moves the design point directly.",
                        d.active.join(", ")
                    ),
                    "constraint diagram",
                );
            }
            for (name, _, m) in &a.margins {
                if let Some(m) = m {
                    if *m > 0.005 && *m < 0.05 {
                        add(
                            "Low",
                            format!("Thin margin on '{name}': {:.1}% below the governing loading.", m * 100.0),
                            "constraint diagram",
                        );
                    }
                }
            }
            let ff = d.sized.mission.fuel_fraction;
            if ff > 0.4 {
                add(
                    "Medium",
                    format!("Mission fuel fraction is {:.2}: weight growth is sensitive to sfc and L/D assumptions.", ff),
                    "mission",
                );
            }
            if let Some(b) = &s.component_weights {
                let e = d.sized.empty / 0.453_592_37;
                if e > 0.0 {
                    let dev = 100.0 * (b.total_lb() / e - 1.0);
                    if dev.abs() > 5.0 {
                        add(
                            "Medium",
                            format!("Component weight buildup differs from the sized empty weight by {dev:+.1}%; reconcile the weight model."),
                            "mass buildup",
                        );
                    }
                }
            } else {
                let lvl = if o.kind == ReviewKind::Cdr { "High" } else { "Medium" };
                add(
                    lvl,
                    "No component weight buildup in the project ([component_weights]); mass is a fraction-based estimate.".into(),
                    "mass buildup",
                );
            }
        }
    }
    if p.aero_buildup.is_none() && p.aero_cfd.is_none() {
        add(
            if o.kind == ReviewKind::Cdr {
                "High"
            } else {
                "Medium"
            },
            "Drag polar (CD0, K1) is an input assumption, not a component buildup or CFD result."
                .into(),
            "aerodynamics",
        );
    }
    if r.pareto.is_none() {
        add(
            "Low",
            "No trade study in this package; the selection of the design option is not demonstrated (run `acd run --pareto ...` data into the review).".into(),
            "trade study",
        );
    }
    for t in &a.traces {
        if t.modelled && t.matched.is_empty() {
            add(
                "Medium",
                format!(
                    "Requirement '{}' ({}) has no matching enabled constraint in the project.",
                    t.id, t.title
                ),
                "traceability",
            );
        }
        if t.basis == "typical" {
            add(
                "Low",
                format!("Requirement '{}' is program-defined: the value must be confirmed with the customer.", t.id),
                "traceability",
            );
        }
    }
    for note in &s.notes {
        add("Low", format!("Model limitation: {note}"), "model notes");
    }
    if let Some(e) = &a.class_error {
        add(
            "Medium",
            format!("Requirements trace not produced: {e}"),
            "traceability",
        );
    }
    a
}

// ------------------------------------------------------------------ content

fn mission_rows(r: &ReportInput) -> Vec<Vec<String>> {
    let u = r.units;
    let fractions: Vec<(f64, Option<f64>)> = r
        .solution
        .design
        .as_ref()
        .map(|d| {
            d.sized
                .mission
                .segments
                .iter()
                .map(|s| (s.fraction, s.l_over_d))
                .collect()
        })
        .unwrap_or_default();
    r.project
        .mission
        .iter()
        .enumerate()
        .map(|(i, seg)| {
            let (name, kind, detail) = match seg {
                Segment::Fixed { name, fraction } => (
                    name.clone(),
                    "fixed",
                    format!("W_end/W_start = {fraction:.4}"),
                ),
                Segment::Cruise {
                    name,
                    range,
                    altitude,
                    mach,
                    speed,
                    ..
                } => {
                    let v = match (mach, speed) {
                        (Some(m), _) => format!("Mach {m:.2}"),
                        (None, Some(s)) => u.fmt(Dim::Speed, s.0),
                        _ => "best range".into(),
                    };
                    (
                        name.clone(),
                        "cruise",
                        format!(
                            "range {} at {}, {v}",
                            u.fmt(Dim::Length, range.0),
                            u.fmt(Dim::Length, altitude.0)
                        ),
                    )
                }
                Segment::Loiter {
                    name, endurance, ..
                } => (
                    name.clone(),
                    "loiter",
                    format!("endurance {}", u.fmt(Dim::Time, endurance.0)),
                ),
                Segment::Climb { name, mach } => (
                    name.clone(),
                    "climb",
                    format!("climb and accelerate to Mach {mach:.2}"),
                ),
                Segment::Combat {
                    name,
                    duration,
                    thrust_ratio,
                    ..
                } => (
                    name.clone(),
                    "combat",
                    format!("{} at T/W {thrust_ratio:.2}", u.fmt(Dim::Time, duration.0)),
                ),
                Segment::Hover {
                    name,
                    duration,
                    thrust_ratio,
                    ..
                } => (
                    name.clone(),
                    "hover",
                    format!("{} at T/W {thrust_ratio:.2}", u.fmt(Dim::Time, duration.0)),
                ),
            };
            let (f, ld) = fractions
                .get(i)
                .map(|(f, l)| {
                    (
                        format!("{f:.4}"),
                        l.map_or("-".into(), |l| format!("{l:.1}")),
                    )
                })
                .unwrap_or(("-".into(), "-".into()));
            vec![(i + 1).to_string(), name, kind.into(), detail, f, ld]
        })
        .collect()
}

fn build(r: &ReportInput, o: &ReviewOptions, a: &Analysis) -> Pkg {
    let p = r.project;
    let s = r.solution;
    let u = r.units;
    let k = o.kind;
    let mut d = Pkg {
        title: format!("{} - {} package", s.name, k.short()),
        blocks: Vec::new(),
    };
    d.h(1, &format!("{}: {}", k.long(), s.name));
    d.table(
        &["Item", "Entry"],
        vec![
            vec!["Review".into(), format!("{} ({})", k.long(), k.short())],
            vec!["Project".into(), s.name.clone()],
            vec![
                "Review date".into(),
                o.date
                    .clone()
                    .unwrap_or_else(|| "[enter review date]".into()),
            ],
            vec!["Units".into(), r.units_name().into()],
            vec!["Sizing method".into(), p.method.label().into()],
            vec![
                "Requirement class".into(),
                a.class_label
                    .clone()
                    .unwrap_or_else(|| "none selected (project constraints only)".into()),
            ],
            vec![
                "Generated by".into(),
                format!("AVIDES {}", env!("CARGO_PKG_VERSION")),
            ],
            vec!["Decision authority / chair".into(), "[enter role]".into()],
        ],
    );
    d.p("Structure follows the public NASA PDR template (NID 7120.99, PDR Template v4: project overview, system overview, preliminary design overview, success criteria, review item discrepancies) and the AFSC technical-review outcomes (paragraph 3.4 PDR, 3.5 CDR). Items in [brackets] are placeholders for people to fill in; everything else is generated from the project file and its solution.");

    // 1. Purpose
    d.h(2, "1. Review purpose");
    match k {
        ReviewKind::Pdr => {
            d.p("The purpose of the PDR is to demonstrate that the preliminary design meets all system requirements with acceptable risk and within cost and schedule constraints, to establish the basis for proceeding with detailed design, and to show that the correct design option has been selected, interfaces have been identified and verification methods described.");
        }
        ReviewKind::Cdr => {
            d.p("The purpose of the CDR is to ensure that the detailed design can proceed into fabrication, integration and test, and can meet the stated performance requirements within cost, schedule, risk and other system constraints. It assesses design compatibility, risk areas, producibility and the adequacy of the operation and support documents.");
        }
    }
    d.p("Significant changes since the last review: [enter, or 'none'].");

    // 2. System overview
    d.h(2, "2. System overview");
    let mut kv = vec![
        vec!["Objective".into(), format!("minimum {}", s.objective_label)],
        vec![
            "Propulsion".into(),
            if r.propeller() {
                "propeller".into()
            } else {
                "jet".into()
            },
        ],
        vec![
            "Layout".into(),
            format!("{:?}", p.layout.kind).to_lowercase(),
        ],
        vec![
            "Constraints".into(),
            format!(
                "{} enabled of {}",
                p.constraints.iter().filter(|c| c.enabled).count(),
                p.constraints.len()
            ),
        ],
        vec!["Mission segments".into(), p.mission.len().to_string()],
    ];
    if let Some(d0) = &s.design {
        kv.push(vec!["Takeoff mass".into(), u.fmt(Dim::Mass, d0.sized.w0)]);
    }
    d.table(&["Parameter", "Value"], kv);

    // 3. Mission
    d.h(2, "3. Mission and operational concept");
    if p.mission.is_empty() {
        d.p(
            "No mission segments are defined in the project. [Operational concept to be supplied.]",
        );
    } else {
        d.table(
            &["#", "Segment", "Type", "Definition", "W fraction", "L/D"],
            mission_rows(r),
        );
        if let Some(dp) = &s.design {
            d.p(format!(
                "Mission end weight fraction {:.4}; fuel fraction including reserves {:.4}.",
                dp.sized.mission.end_fraction, dp.sized.mission.fuel_fraction
            ));
        }
    }
    d.p("Operational concept narrative, human factors and concept-of-operations flow-down: [enter].");

    // 4. Requirements traceability
    d.h(2, "4. Requirements traceability");
    if let Some(e) = &a.class_error {
        d.p(format!("Library trace not available: {e}."));
    }
    if !a.traces.is_empty() {
        d.p(format!(
            "Requirements library set '{}' traced to the project's constraints. 'Modelled' means the requirement maps to a constraint type of the sizing model; 'Not modelled' items are mission or fuel allowances or features the model does not yet carry.",
            a.class_label.clone().unwrap_or_default()
        ));
        let rows = a
            .traces
            .iter()
            .map(|t| {
                let status = if !t.modelled {
                    "Not a constraint".to_string()
                } else if t.matched.is_empty() {
                    "OPEN: no constraint".to_string()
                } else {
                    format!("Traced to {}", t.matched.join(", "))
                };
                vec![
                    t.id.clone(),
                    t.title.clone(),
                    t.values.clone(),
                    t.basis.clone(),
                    t.source.clone(),
                    status,
                ]
            })
            .collect();
        d.table(
            &[
                "Requirement",
                "Title",
                "Values",
                "Basis",
                "Source",
                "Project trace",
            ],
            rows,
        );
    } else if o.class.is_none() {
        d.p("No requirements class was selected; pass `--class <id>` (see `acd classes`) to trace the library requirements. The project's own constraints are listed below.");
    }
    d.h(3, "Project constraints and margins");
    let rows = p
        .constraints
        .iter()
        .map(|c| {
            let m = a.margins.iter().find(|(n, _, _)| *n == c.name);
            let (req, margin) = match m {
                Some((_, v, Some(mg))) if v.is_finite() => {
                    (format!("{v:.2}"), format!("{:.1}%", mg * 100.0))
                }
                Some(_) => ("-".into(), "-".into()),
                None => ("-".into(), "-".into()),
            };
            let active = s
                .design
                .as_ref()
                .is_some_and(|d| d.active.contains(&c.name));
            vec![
                c.name.clone(),
                kind_label(c),
                if c.enabled { "yes".into() } else { "no".into() },
                req,
                margin,
                if active {
                    "ACTIVE".into()
                } else {
                    String::new()
                },
            ]
        })
        .collect();
    d.table(
        &[
            "Constraint",
            "Type",
            "Enabled",
            &format!("Required {}", s.axis_label),
            "Margin",
            "Driver",
        ],
        rows,
    );
    d.p("Flow-down to subsystem and configuration-item specifications, and verification method per requirement (test, analysis, inspection, demonstration): [enter].");

    // 5. Constraint diagram
    d.h(2, "5. Constraint diagram");
    d.blocks.push(Block::Diagram);
    if !s.wing_loading_limits.is_empty() {
        let rows = s
            .wing_loading_limits
            .iter()
            .map(|(n, v)| vec![n.clone(), u.fmt(Dim::WingLoading, *v)])
            .collect();
        d.table(&["Wing-loading ceiling", "Value"], rows);
    }

    // 6. Sizing results
    d.h(2, "6. Sizing results");
    match &s.design {
        None => d.p(
            "No feasible design point was found. Check the constraints, weights and sweep range.",
        ),
        Some(dp) => {
            let (ins, insu) = r.installed(dp.installed);
            d.table(
                &["Quantity", "Value"],
                vec![
                    vec![
                        format!("Minimum {}", s.objective_label),
                        u.fmt(Dim::Mass, dp.objective),
                    ],
                    vec!["Wing loading W/S".into(), u.fmt(Dim::WingLoading, dp.ws)],
                    vec![s.axis_label.clone(), format!("{:.3}", dp.loading)],
                    vec!["Wing area".into(), u.fmt(Dim::Area, dp.wing_area)],
                    vec![
                        r.installed_name().into(),
                        format!("{} {insu}", crate::view::num(ins, 1)),
                    ],
                    vec![
                        "Active constraints".into(),
                        if dp.active.is_empty() {
                            "none".into()
                        } else {
                            dp.active.join(", ")
                        },
                    ],
                    vec![
                        "Lowest margin among non-active constraints".into(),
                        a.min_margin
                            .map_or("n/a".into(), |m| format!("{:.1}%", m * 100.0)),
                    ],
                ],
            );
        }
    }

    // 7. Mass buildup
    d.h(2, "7. Mass buildup");
    if let Some(dp) = &s.design {
        let z = &dp.sized;
        let pct = |v: f64| format!("{:.1}%", 100.0 * v / z.w0.max(1e-12));
        let mut rows = vec![
            vec![
                "Payload".into(),
                u.fmt(Dim::Mass, z.payload),
                pct(z.payload),
            ],
            vec!["Fuel".into(), u.fmt(Dim::Mass, z.fuel), pct(z.fuel)],
            vec!["Wing".into(), u.fmt(Dim::Mass, z.wing), pct(z.wing)],
            vec!["Engine".into(), u.fmt(Dim::Mass, z.engine), pct(z.engine)],
            vec![
                "Other (fixed fraction)".into(),
                u.fmt(Dim::Mass, z.fixed),
                pct(z.fixed),
            ],
        ];
        if z.growth > 0.0 {
            rows.push(vec![
                "Weight growth margin".into(),
                u.fmt(Dim::Mass, z.growth),
                pct(z.growth),
            ]);
        }
        if z.lift_system > 0.0 {
            rows.push(vec![
                "Lift system".into(),
                u.fmt(Dim::Mass, z.lift_system),
                pct(z.lift_system),
            ]);
        }
        rows.push(vec![
            "Takeoff total".into(),
            u.fmt(Dim::Mass, z.w0),
            "100.0%".into(),
        ]);
        rows.push(vec![
            "Empty weight".into(),
            u.fmt(Dim::Mass, z.empty),
            pct(z.empty),
        ]);
        d.table(&["Item", "Mass", "Share of takeoff"], rows);
    } else {
        d.p("No design point, so no sized mass buildup.");
    }
    if let Some(b) = &s.component_weights {
        d.h(3, &format!("Component weight buildup ({})", b.method));
        let total = b.total_lb();
        let mut rows = Vec::new();
        for g in b.grouped() {
            rows.push(vec![
                g.label.to_string(),
                String::new(),
                format!("{:.1}", g.lb),
                format!(
                    "{:.1}%",
                    if total > 0.0 {
                        100.0 * g.lb / total
                    } else {
                        0.0
                    }
                ),
            ]);
            if k == ReviewKind::Cdr {
                for c in &g.rows {
                    rows.push(vec![
                        String::new(),
                        c.name.clone(),
                        format!("{:.1}", c.lb),
                        format!(
                            "{:.1}%",
                            if total > 0.0 {
                                100.0 * c.lb / total
                            } else {
                                0.0
                            }
                        ),
                    ]);
                }
            }
        }
        rows.push(vec![
            "Total".into(),
            String::new(),
            format!("{total:.1}"),
            "100.0%".into(),
        ]);
        d.table(&["Group", "Component", "lb", "% of total"], rows);
    } else {
        d.p("No component weight buildup in the project. [Weights statement and CG/inertia: enter.]");
    }

    // 8. Trade study (if present)
    if let Some(pr) = r.pareto {
        d.h(2, "8. Trade study");
        d.p(format!(
            "{} non-dominated points from {} candidates evaluated; see the trade-study pages of the buildup report.",
            pr.front.len(),
            pr.candidates_evaluated
        ));
    }

    // 9. Risks
    let sec_risk = if r.pareto.is_some() { 9 } else { 8 };
    d.h(2, &format!("{sec_risk}. Risks and open items"));
    d.p("Generated from the sizing result and project completeness. Likelihood and consequence ratings and mitigations are for the review team.");
    let rows = a
        .risks
        .iter()
        .map(|x| {
            vec![
                x.id.clone(),
                x.level.into(),
                x.text.clone(),
                x.source.into(),
                "[owner / mitigation]".into(),
            ]
        })
        .collect();
    d.table(
        &["ID", "Level", "Description", "Source", "Mitigation"],
        rows,
    );

    // 10. Entry / exit criteria
    d.h(2, &format!("{}. Entry and exit criteria", sec_risk + 1));
    let n_open = |keys: &[&str]| a.risks.iter().filter(|x| keys.contains(&x.source)).count();
    let feasible = s.design.is_some();
    let trace_open = a.traces.iter().any(|t| t.modelled && t.matched.is_empty());
    let st = |ok: bool| if ok { Status::Supported } else { Status::Open };
    let mut entry: Vec<(String, Status, String)> = vec![
        (
            "Preliminary agenda, success criteria and charge to the review team issued".into(),
            Status::Team,
            "NID 7120.99 PDR entry criterion".into(),
        ),
        (
            "Top-level requirements documented and baselined".into(),
            if p.constraints.is_empty() {
                Status::Open
            } else {
                Status::Supported
            },
            format!("{} project constraints", p.constraints.len()),
        ),
        (
            "Sizing analysis complete and reproducible".into(),
            st(feasible),
            if feasible {
                "feasible design point found".into()
            } else {
                "no feasible design point".into()
            },
        ),
        (
            "Review package distributed to the team".into(),
            Status::Team,
            "this document".into(),
        ),
    ];
    if k == ReviewKind::Cdr {
        entry.push((
            "Preliminary design review closed, RIDs dispositioned".into(),
            Status::Team,
            "action items below".into(),
        ));
        entry.push((
            "Component weight buildup available".into(),
            st(s.component_weights.is_some()),
            "[component_weights]".into(),
        ));
    }
    d.h(3, "Entry criteria");
    d.table(
        &["Criterion", "Status", "Evidence"],
        entry
            .iter()
            .map(|(c, s_, e)| vec![format!("{} {c}", s_.mark()), s_.text().into(), e.clone()])
            .collect(),
    );

    let margin_ok = feasible && a.min_margin.is_none_or(|m| m >= 0.0);
    let mut exit: Vec<(String, Status, String)> = Vec::new();
    match k {
        ReviewKind::Pdr => {
            exit.push((
                "1. Agreement exists for the top-level requirements, including success criteria and sponsor-imposed constraints, consistent with the preliminary design".into(),
                Status::Team,
                format!("{} constraints in project", p.constraints.len()),
            ));
            exit.push((
                "2. The flow down of verifiable requirements is complete and proper, or an adequate plan exists to resolve open items; requirements are traceable to system goals".into(),
                if o.class.is_some() && a.class_error.is_none() { st(!trace_open) } else { Status::Team },
                if o.class.is_some() { format!("{} library requirements traced", a.traces.len()) } else { "no library class selected".into() },
            ));
            exit.push((
                "3. The preliminary design is expected to meet the requirements at an acceptable level of risk".into(),
                if feasible && n_open(&["sizing"]) == 0 { Status::Team } else { Status::Open },
                format!("{} risks listed", a.risks.len()),
            ));
            exit.push((
                "4. Definition of the technical interfaces is consistent with the overall technical maturity".into(),
                Status::Open,
                "interfaces are outside this tool: [enter ICD status]".into(),
            ));
            exit.push((
                "5. Adequate technical margins exist with respect to performance requirements"
                    .into(),
                st(margin_ok),
                a.min_margin.map_or("no margin data".into(), |m| {
                    format!("lowest non-active margin {:.1}%", m * 100.0)
                }),
            ));
            exit.push((
                "6. Any required new technology has been developed to an adequate state of readiness, or back-up options exist".into(),
                Status::Team,
                "[enter TRL assessment]".into(),
            ));
            exit.push((
                "7. The project risks are understood, and plans, process and resources exist to manage them".into(),
                Status::Team,
                format!("{} risks and open items generated", a.risks.len()),
            ));
            exit.push((
                "8. The operational concept is technically sound".into(),
                if p.mission.is_empty() {
                    Status::Open
                } else {
                    Status::Team
                },
                format!("{} mission segments defined", p.mission.len()),
            ));
        }
        ReviewKind::Cdr => {
            exit.push((
                "1. Detailed design compatibility among the configuration item and other equipment, facilities, software and personnel is established".into(),
                Status::Team,
                "[enter ICD / compatibility evidence]".into(),
            ));
            exit.push((
                "2. Configuration item risk areas are assessed on a technical, cost and schedule basis".into(),
                Status::Team,
                format!("{} risks listed", a.risks.len()),
            ));
            exit.push((
                "3. Results of the producibility analyses are assessed".into(),
                Status::Open,
                "[enter producibility results]".into(),
            ));
            exit.push((
                "4. Acceptability of the detailed design, performance and test characteristics; adequacy of operation and support documents".into(),
                st(margin_ok && s.component_weights.is_some()),
                "performance margins and component weights".into(),
            ));
            exit.push((
                "5. Final design captured in product specifications for each configuration item (product baseline)".into(),
                Status::Open,
                "[enter product-spec status]".into(),
            ));
            exit.push((
                "6. Requirements traceable and verified: every requirement has a verification method".into(),
                if o.class.is_some() && a.class_error.is_none() { st(!trace_open) } else { Status::Team },
                "traceability table".into(),
            ));
        }
    }
    d.h(
        3,
        if k == ReviewKind::Pdr {
            "Success criteria (NPR 7120.7 / NID 7120.99)"
        } else {
            "Exit criteria (AFSC 3.5 CDR outcomes)"
        },
    );
    d.table(
        &["Criterion", "Status", "Evidence"],
        exit.iter()
            .map(|(c, s_, e)| vec![format!("{} {c}", s_.mark()), s_.text().into(), e.clone()])
            .collect(),
    );
    d.p("Legend: [x] supported by project data; [ ] open gap found; [?] a person must decide. The tool never marks a criterion satisfied on behalf of the review team.");

    // 11. Action items
    d.h(
        2,
        &format!(
            "{}. Action items and review item discrepancies",
            sec_risk + 2
        ),
    );
    let rows = (1..=5)
        .map(|i| {
            vec![
                format!("AI-{i:02}"),
                "[describe]".into(),
                "[owner]".into(),
                "[due date]".into(),
                "Open".into(),
            ]
        })
        .collect();
    d.table(&["ID", "Action / RID", "Owner", "Due", "Status"], rows);

    // 12. Appendix
    d.h(
        2,
        &format!("{}. Appendix: assumptions and sources", sec_risk + 3),
    );
    let mut notes = s.notes.clone();
    notes.push(
        "Conceptual-design level sizing; not a substitute for detailed analysis or test.".into(),
    );
    d.bullets(notes);
    d.p("Public sources only: NASA NID 7120.99 PDR template, AFSC technical reviews and audits guide, and the requirement sources cited in the traceability table.");
    d.h(3, "Sign-off");
    d.table(
        &["Role", "Name", "Signature", "Date"],
        vec![
            vec![
                "Review chair".into(),
                "[ ]".into(),
                "[ ]".into(),
                "[ ]".into(),
            ],
            vec![
                "Chief engineer".into(),
                "[ ]".into(),
                "[ ]".into(),
                "[ ]".into(),
            ],
            vec![
                "Decision authority".into(),
                "[ ]".into(),
                "[ ]".into(),
                "[ ]".into(),
            ],
        ],
    );
    d
}

// ------------------------------------------------------------------ renderers

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn to_markdown(d: &Pkg) -> String {
    let mut o = String::new();
    for b in &d.blocks {
        match b {
            Block::H(l, t) => {
                let _ = writeln!(o, "\n{} {}\n", "#".repeat(*l as usize), t);
            }
            Block::P(t) => {
                let _ = writeln!(o, "{t}\n");
            }
            Block::Bullets(v) => {
                for i in v {
                    let _ = writeln!(o, "- {i}");
                }
                o.push('\n');
            }
            Block::Table { head, rows } => {
                let _ = writeln!(
                    o,
                    "| {} |",
                    head.iter()
                        .map(|h| md_cell(h))
                        .collect::<Vec<_>>()
                        .join(" | ")
                );
                let _ = writeln!(o, "|{}|", vec!["---"; head.len()].join("|"));
                for r in rows {
                    let _ = writeln!(
                        o,
                        "| {} |",
                        r.iter().map(|c| md_cell(c)).collect::<Vec<_>>().join(" | ")
                    );
                }
                o.push('\n');
            }
            Block::Diagram => {
                o.push_str("![Constraint diagram](constraint_diagram.svg)\n\n");
            }
        }
    }
    o
}

fn to_html(d: &Pkg, r: &ReportInput) -> String {
    use acd_core::report::esc;
    let mut o = format!(
        "<!doctype html><meta charset='utf-8'><title>{0}</title><style>body{{font:14px/1.45 sans-serif;max-width:980px;margin:24px auto;padding:0 12px;color:#1f2937}}table{{border-collapse:collapse;margin:8px 0;width:100%}}td,th{{border:1px solid #ccc;padding:3px 8px;text-align:left;vertical-align:top}}th{{background:#f1f4f8}}h2{{margin-top:26px;border-bottom:1px solid #ddd;color:#1f3a5f}}</style>",
        esc(&d.title)
    );
    for b in &d.blocks {
        match b {
            Block::H(l, t) => {
                let _ = write!(o, "<h{l}>{}</h{l}>", esc(t));
            }
            Block::P(t) => {
                let _ = write!(o, "<p>{}</p>", esc(t));
            }
            Block::Bullets(v) => {
                o.push_str("<ul>");
                for i in v {
                    let _ = write!(o, "<li>{}</li>", esc(i));
                }
                o.push_str("</ul>");
            }
            Block::Table { head, rows } => {
                o.push_str("<table><tr>");
                for h in head {
                    let _ = write!(o, "<th>{}</th>", esc(h));
                }
                o.push_str("</tr>");
                for row in rows {
                    o.push_str("<tr>");
                    for c in row {
                        let _ = write!(o, "<td>{}</td>", esc(c));
                    }
                    o.push_str("</tr>");
                }
                o.push_str("</table>");
            }
            Block::Diagram => {
                o.push_str(&acd_core::report::diagram_svg(
                    r.project, r.solution, r.units,
                ));
            }
        }
    }
    o
}

struct PdfB {
    doc: Doc,
    y: f64,
    name: String,
    label: String,
}

impl PdfB {
    fn new_page(&mut self) {
        let mut pg = Page::new(A4.0, A4.1);
        pg.rect(0.0, 0.0, pg.w, 30.0, Some(accent()), None);
        pg.text(
            MX,
            19.0,
            &fit(&self.name, Font::Bold, 9.0, 380.0),
            Font::Bold,
            9.0,
            WHITE,
        );
        pg.text_right(
            pg.w - MX,
            19.0,
            &self.label,
            Font::Regular,
            8.0,
            Rgb::hex(0xc8d4e6),
        );
        self.doc.pages.push(pg);
        self.y = 46.0;
    }
    fn ensure(&mut self, h: f64) {
        if self.doc.pages.is_empty() || self.y + h > A4.1 - 44.0 {
            self.new_page();
        }
    }
    fn page(&mut self) -> &mut Page {
        self.doc.pages.last_mut().unwrap()
    }
}

fn to_pdf(d: &Pkg, r: &ReportInput, kind: ReviewKind) -> Vec<u8> {
    let cw = A4.0 - 2.0 * MX;
    let mut b = PdfB {
        doc: Doc::new(&d.title),
        y: 0.0,
        name: r.solution.name.clone(),
        label: format!("{} package", kind.short()),
    };
    for blk in &d.blocks {
        match blk {
            Block::H(l, t) => {
                let size = match l {
                    1 => 15.0,
                    2 => 11.0,
                    _ => 9.0,
                };
                b.ensure(60.0);
                let y = b.y;
                if *l == 2 {
                    b.y = pdf::section(b.page(), MX, y + 6.0, cw, t) + 4.0;
                } else {
                    b.page().text(
                        MX,
                        y + size + 2.0,
                        &fit(t, Font::Bold, size, cw),
                        Font::Bold,
                        size,
                        if *l == 1 { accent() } else { pdf::INK },
                    );
                    b.y += size + 10.0;
                }
            }
            Block::P(t) => {
                for line in pdf::wrap(t, Font::Regular, 8.5, cw) {
                    b.ensure(14.0);
                    let y = b.y;
                    b.page()
                        .text(MX, y + 9.0, &line, Font::Regular, 8.5, pdf::INK);
                    b.y += 11.5;
                }
                b.y += 4.0;
            }
            Block::Bullets(v) => {
                for i in v {
                    for (k, line) in pdf::wrap(i, Font::Regular, 8.5, cw - 12.0)
                        .iter()
                        .enumerate()
                    {
                        b.ensure(14.0);
                        let y = b.y;
                        if k == 0 {
                            b.page()
                                .text(MX + 2.0, y + 9.0, "-", Font::Regular, 8.5, pdf::INK);
                        }
                        b.page()
                            .text(MX + 12.0, y + 9.0, line, Font::Regular, 8.5, pdf::INK);
                        b.y += 11.5;
                    }
                }
                b.y += 4.0;
            }
            Block::Table { head, rows } => pdf_table(&mut b, head, rows, cw),
            Block::Diagram => {
                let h = 330.0;
                b.ensure(h + 20.0);
                let y = b.y;
                pdf::diagram(b.page(), r, MX, y, cw, h);
                let lh = pdf::diagram_legend(b.page(), r, MX + 34.0, y + h + 6.0, cw - 34.0);
                b.y = y + h + 6.0 + lh + 10.0;
            }
        }
    }
    let name = r.solution.name.clone();
    pdf::footer(&mut b.doc, &name);
    crate::stamp::Stamp::of(r).pdf(&mut b.doc);
    b.doc.finish()
}

fn pdf_table(b: &mut PdfB, head: &[String], rows: &[Vec<String>], cw: f64) {
    let size = 7.5;
    let lh = 9.0;
    let n = head.len().max(1);
    // Column widths proportional to the longest content, bounded.
    let mut wts: Vec<f64> = (0..n)
        .map(|i| {
            let m = rows
                .iter()
                .filter_map(|r| r.get(i))
                .map(|c| c.chars().count())
                .chain(std::iter::once(head[i].chars().count()))
                .max()
                .unwrap_or(4) as f64;
            m.clamp(5.0, 70.0).sqrt()
        })
        .collect();
    let tot: f64 = wts.iter().sum();
    for w in &mut wts {
        *w = *w / tot * cw;
    }
    let draw_head = |b: &mut PdfB| {
        b.ensure(30.0);
        let y = b.y;
        let pg = b.page();
        pg.rect(MX, y, cw, 13.0, Some(STRIPE), Some((RULE, 0.4)));
        let mut x = MX;
        for (i, h) in head.iter().enumerate() {
            pg.text(
                x + 3.0,
                y + 9.5,
                &fit(h, Font::Bold, size, wts[i] - 6.0),
                Font::Bold,
                size,
                accent(),
            );
            x += wts[i];
        }
        b.y += 13.0;
    };
    draw_head(b);
    for row in rows {
        let cells: Vec<Vec<String>> = (0..n)
            .map(|i| {
                let t = row.get(i).map(String::as_str).unwrap_or("");
                let mut w = pdf::wrap(t, Font::Regular, size, wts[i] - 6.0);
                if w.is_empty() {
                    w.push(String::new());
                }
                w
            })
            .collect();
        let lines = cells.iter().map(Vec::len).max().unwrap_or(1);
        let h = lines as f64 * lh + 4.0;
        if b.y + h > A4.1 - 44.0 {
            b.new_page();
            draw_head(b);
        }
        let y = b.y;
        let pg = b.page();
        pg.rect(MX, y, cw, h, None, Some((RULE, 0.3)));
        let mut x = MX;
        for (i, c) in cells.iter().enumerate() {
            for (k, line) in c.iter().enumerate() {
                let bold = line.starts_with("OPEN") || line == "ACTIVE";
                pg.text(
                    x + 3.0,
                    y + 8.5 + k as f64 * lh,
                    line,
                    if bold { Font::Bold } else { Font::Regular },
                    size,
                    if bold { pdf::RED } else { pdf::INK },
                );
            }
            x += wts[i];
        }
        b.y += h;
    }
    b.y += 8.0;
    let _ = MUTED;
}

fn trace_csv(a: &Analysis) -> String {
    let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let mut s = String::from(
        "requirement,title,values,basis,source,model_mapping,project_constraints,status\n",
    );
    for t in &a.traces {
        let status = if !t.modelled {
            "not_a_constraint"
        } else if t.matched.is_empty() {
            "open_no_constraint"
        } else {
            "traced"
        };
        let _ = writeln!(
            s,
            "{},{},{},{},{},{},{},{}",
            q(&t.id),
            q(&t.title),
            q(&t.values),
            q(&t.basis),
            q(&t.source),
            q(&t.model),
            q(&t.matched.join("; ")),
            status
        );
    }
    s
}

/// Markdown text of the review package (no files written).
pub fn review_markdown(r: &ReportInput, o: &ReviewOptions) -> String {
    let a = analyse(r, o);
    to_markdown(&build(r, o, &a))
}

/// Write the review package into `dir`: `review.md`, `review.html`, `review.pdf`,
/// `constraint_diagram.svg`, `requirements_trace.csv` (when a class is traced) and
/// `design_buildup.pdf` (the full buildup report as the supporting analysis).
pub fn write_review(
    r: &ReportInput,
    o: &ReviewOptions,
    dir: &Path,
) -> Result<Vec<PathBuf>, ReportError> {
    std::fs::create_dir_all(dir)?;
    let a = analyse(r, o);
    let pkg = build(r, o, &a);
    let mut out = Vec::new();
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), ReportError> {
        let p = dir.join(name);
        std::fs::write(&p, bytes)?;
        out.push(p);
        Ok(())
    };
    let mark = crate::stamp::Stamp::of(r);
    let md = match &mark.banner {
        Some(b) => format!(
            "**{b}**\n\n{}\n**{b}**\n\n{}\n",
            to_markdown(&pkg),
            mark.run
        ),
        None => format!("{}\n{}\n", to_markdown(&pkg), mark.run),
    };
    put("review.md", md.as_bytes())?;
    put("review.html", mark.html(&to_html(&pkg, r)).as_bytes())?;
    put("review.pdf", &to_pdf(&pkg, r, o.kind))?;
    put(
        "constraint_diagram.svg",
        acd_core::report::diagram_svg(r.project, r.solution, r.units).as_bytes(),
    )?;
    if !a.traces.is_empty() {
        put(
            "requirements_trace.csv",
            mark.csv(&trace_csv(&a)).as_bytes(),
        )?;
    }
    put("design_buildup.pdf", &crate::buildup_pdf(r))?;
    put("run_info.json", crate::stamp::sidecar(r)?.as_bytes())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use acd_core::{solve, Project};

    fn fighter() -> (Project, acd_core::Solution) {
        let p = Project::from_toml(include_str!("../../../examples/fighter.toml")).unwrap();
        let s = solve(&p);
        (p, s)
    }

    #[test]
    fn markdown_has_all_sections_and_is_deterministic() {
        let (p, s) = fighter();
        let r = ReportInput::new(&p, &s, p.units);
        let mut o = ReviewOptions::new(ReviewKind::Pdr);
        o.class = Some("fighter".into());
        let md = review_markdown(&r, &o);
        for h in [
            "Preliminary Design Review",
            "## 1. Review purpose",
            "## 3. Mission",
            "## 4. Requirements traceability",
            "## 5. Constraint diagram",
            "## 6. Sizing results",
            "## 7. Mass buildup",
            "Risks and open items",
            "Entry and exit criteria",
            "Action items",
            "AI-01",
        ] {
            assert!(md.contains(h), "missing {h}");
        }
        assert!(md.contains("takeoff_total_distance") || md.contains("Traced to"));
        assert_eq!(md, review_markdown(&r, &o));
    }

    #[test]
    fn cdr_differs_and_unknown_class_is_reported() {
        let (p, s) = fighter();
        let r = ReportInput::new(&p, &s, p.units);
        let mut o = ReviewOptions::new(ReviewKind::Cdr);
        o.class = Some("nonesuch".into());
        let md = review_markdown(&r, &o);
        assert!(md.contains("Critical Design Review"));
        assert!(md.contains("unknown class 'nonesuch'"));
        assert!(md.contains("producibility"));
    }

    #[test]
    fn package_files_written() {
        let (p, s) = fighter();
        let r = ReportInput::new(&p, &s, p.units);
        let dir = std::env::temp_dir().join(format!("acd_review_test_{}", std::process::id()));
        let mut o = ReviewOptions::new(ReviewKind::Pdr);
        o.class = Some("fighter".into());
        let files = write_review(&r, &o, &dir).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into())
            .collect();
        for n in [
            "review.md",
            "review.html",
            "review.pdf",
            "constraint_diagram.svg",
            "requirements_trace.csv",
            "design_buildup.pdf",
        ] {
            assert!(names.iter().any(|x| x == n), "missing {n}");
        }
        let pdf = std::fs::read(dir.join("review.pdf")).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        let html = std::fs::read_to_string(dir.join("review.html")).unwrap();
        assert!(html.contains("<svg") && html.contains("<table"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn infeasible_design_is_flagged_open() {
        let (mut p, _) = fighter();
        p.masses.fuel_reserve_factor = 1.0;
        for seg in &mut p.mission {
            if let Segment::Cruise { range, .. } = seg {
                range.0 *= 1000.0;
            }
        }
        let s = solve(&p);
        assert!(s.design.is_none());
        let r = ReportInput::new(&p, &s, p.units);
        let md = review_markdown(&r, &ReviewOptions::new(ReviewKind::Pdr));
        assert!(md.contains("No feasible design point"));
        assert!(md.contains("OPEN"));
    }
}
