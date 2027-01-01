//! Configuration choices: cited pros and cons, what AVIDES models for each, and a side-by-side
//! sizing of several configurations on the same requirements.
//!
//! The qualitative points live in `data/configurations/knowledge.toml`, each with a book and
//! section. The [`effects`] of a choice are computed from the sizing code so that they cannot
//! drift from it silently. [`compare`] applies each [`Choice`] to a copy of the project and solves
//! it with the same requirements and mission.

use crate::constraints::ConstraintKind;
use crate::layout::{wing_position_mass_factor, Deltas, Layout, LayoutKind, LiftSystem, Overrides};
use crate::project::Project;
use crate::propulsion::Propulsion;
use crate::solve::{solve, Solution};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// One qualitative statement and where it comes from.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Point {
    pub text: String,
    /// Key into [`Knowledge::books`].
    pub book: String,
    /// Section, table or chapter.
    pub loc: String,
}

/// One option of one configuration choice.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConfigOption {
    /// `arrangement`, `wing_position`, `tail`, `engine_mount`, `engine_count`, `lift_system`,
    /// `rotorcraft` or `variable_sweep`.
    pub group: String,
    pub id: String,
    pub name: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choose_when: Option<Point>,
    pub pros: Vec<Point>,
    pub cons: Vec<Point>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Knowledge {
    /// Book key to full title.
    pub books: BTreeMap<String, String>,
    #[serde(rename = "option")]
    pub options: Vec<ConfigOption>,
}

impl Knowledge {
    pub fn find(&self, group: &str, id: &str) -> Option<&ConfigOption> {
        self.options.iter().find(|o| o.group == group && o.id == id)
    }
    pub fn group<'a>(&'a self, group: &'a str) -> impl Iterator<Item = &'a ConfigOption> {
        self.options.iter().filter(move |o| o.group == group)
    }
    /// Group names in data order.
    pub fn groups(&self) -> Vec<&str> {
        let mut g: Vec<&str> = Vec::new();
        for o in &self.options {
            if !g.contains(&o.group.as_str()) {
                g.push(&o.group);
            }
        }
        g
    }
}

/// Said of the flying wing and blended wing body wherever their factors are shown.
const AIRLINER_TABLE: &str = "CD0 and induced-drag factors come from a Mach 0.85 airliner study (Torenbeek Table 5.2), so they are doubtful for small or slow aircraft.";

fn from_airliner_table(kind: LayoutKind) -> bool {
    matches!(kind, LayoutKind::FlyingWing | LayoutKind::BlendedWingBody)
}

const DATA: &str = include_str!("../../../data/configurations/knowledge.toml");

/// The built-in knowledge base.
pub fn knowledge() -> &'static Knowledge {
    static KB: OnceLock<Knowledge> = OnceLock::new();
    KB.get_or_init(|| toml::from_str(DATA).expect("built-in configuration data parses"))
}

/// What choosing an option changes in AVIDES, and what it leaves out.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Effects {
    pub modelled: Vec<String>,
    pub not_modelled: Vec<String>,
}

fn delta_lines(d: &Deltas) -> Vec<String> {
    let mut v = Vec::new();
    for (name, f) in [
        ("zero-lift drag CD0", d.cd0_factor),
        ("induced-drag factor K1", d.k1_factor),
        ("clean CLmax", d.cl_max_clean_factor),
        ("takeoff CLmax", d.cl_max_takeoff_factor),
        ("landing CLmax", d.cl_max_landing_factor),
        ("fixed mass fraction", d.fixed_fraction_factor),
        ("wing mass", d.wing_mass_factor),
        ("statistical empty weight", d.empty_weight_factor),
    ] {
        if (f - 1.0).abs() > 1e-9 {
            v.push(format!("{name} x{f}"));
        }
    }
    if d.delta_cd0 != 0.0 {
        v.push(format!("CD0 {:+}", d.delta_cd0));
    }
    v
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn parse_name<T: serde::de::DeserializeOwned>(id: &str) -> Option<T> {
    T::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(id)).ok()
}

/// What AVIDES does with an option. `None` for an unknown group or id.
pub fn effects(group: &str, id: &str) -> Option<Effects> {
    knowledge().find(group, id)?;
    let (modelled, not_modelled) = match group {
        "arrangement" => {
            let k: LayoutKind = parse_name(id)?;
            let mut m = delta_lines(&k.deltas());
            if m.is_empty() {
                m.push("baseline: the project's own aero and mass inputs are used unchanged".into());
            } else if k.description().to_lowercase().contains("placeholder") {
                m.push(format!(
                    "some of these factors are placeholders, not book values ({})",
                    k.sources()
                ));
            }
            if from_airliner_table(k) {
                m.push(AIRLINER_TABLE.into());
            }
            (
                m,
                strings(&[
                    "trim drag and trim loads as a calculation",
                    "stall order, pitch-up and handling qualities",
                    "flutter, packaging, access and manufacturing cost",
                ]),
            )
        }
        "lift_system" => {
            let lift: LiftSystem = parse_name(id)?;
            let r = Layout::new(LayoutKind::Conventional, lift).resolve(&Propulsion::HighBypass {
                throttle_ratio: 1.07,
                engine: None,
            });
            let mut m = delta_lines(&r.deltas);
            if r.lift_system_fraction > 0.0 {
                m.push(format!(
                    "added lift-system mass of about {:.0}% of takeoff mass",
                    r.lift_system_fraction * 100.0
                ));
            }
            if r.hover_floor.is_some() {
                m.push("a hover requirement on installed thrust or power".into());
            }
            if !r.extra_constraints.is_empty() {
                m.push("takeoff and landing ground-roll limits".into());
            }
            if m.is_empty() {
                m.push("no lift-system effects".into());
            } else {
                m.push("all lift-system values are placeholders".into());
            }
            (
                m,
                strings(&[
                    "transition flight, engine-out in hover, downwash and ground effects",
                ]),
            )
        }
        "wing_position" => {
            let oml: toml::Value = toml::Value::Table(
                [("wing_position".to_string(), toml::Value::String(id.into()))]
                    .into_iter()
                    .collect(),
            );
            let f = wing_position_mass_factor(Some(&oml));
            let m = if f == 1.0 {
                "no sizing factor (baseline wing mass); the drawing moves the wing".to_string()
            } else {
                format!("wing mass x{f} (Sadraey Sec. 5.3.1); the drawing moves the wing")
            };
            (
                vec![m],
                strings(&[
                    "interference drag, fuselage and gear weight changes",
                    "ground clearance in sizing, visibility, dihedral effect",
                ]),
            )
        }
        "tail" => {
            let m = match id {
                "t_tail" => "stability check only: both tail volumes x0.95 and tail dynamic-pressure ratio 1.0",
                "twin_fin" => "stability check only: horizontal tail volume x0.95",
                "none" => "drawing only",
                _ => "stability check only, with the same tail volumes as a conventional tail",
            };
            (
                strings(&[m]),
                strings(&[
                    "tail weight and drag differences",
                    "deep stall, spin recovery, wake and propwash effects",
                ]),
            )
        }
        "engine_mount" => (
            strings(&["drawing only: the sizing numbers do not change"]),
            strings(&[
                "nacelle drag, wing bending relief and gear length",
                "engine-out yaw, noise, access and centre-of-gravity shift",
            ]),
        ),
        "engine_count" => (
            strings(&[
                "one-engine-out climb and balanced-field requirements that carry an engine count",
                "the number of engines drawn",
            ]),
            strings(&["engine weight, cost and reliability differences with engine count"]),
        ),
        "rotorcraft" => (
            strings(&[
                "sized by the rotorcraft model (`acd vtol`): momentum-theory rotor power and masses",
                "the type sets the default parasite drag and which wing and weight models apply",
            ]),
            strings(&[
                "transition dynamics, vibration and control-system weight",
                "side-by-side comparison of rotorcraft types in `acd config compare`",
            ]),
        ),
        "variable_sweep" => (
            strings(&[
                "builder sweep states: drag of each state can feed the constraints",
            ]),
            strings(&[
                "pivot and actuator weight, trim drag and centre-of-pressure travel",
            ]),
        ),
        _ => return None,
    };
    Some(Effects {
        modelled,
        not_modelled,
    })
}

/// Changes to make to a project for one comparison case. `None` keeps the project's own choice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub arrangement: Option<String>,
    pub lift_system: Option<String>,
    pub wing_position: Option<String>,
    pub tail: Option<String>,
    pub engine_mount: Option<String>,
    pub engines: Option<u32>,
}

impl Choice {
    /// Parse `arrangement=canard,tail=t_tail,engines=2`.
    pub fn parse(s: &str) -> Result<Choice, String> {
        let mut c = Choice::default();
        for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (key, value) = part
                .split_once('=')
                .ok_or_else(|| format!("`{part}` is not written as key=value"))?;
            let (key, value) = (key.trim(), value.trim());
            if key == "engines" {
                let n: u32 = value
                    .parse()
                    .ok()
                    .filter(|n| (1..=12).contains(n))
                    .ok_or_else(|| format!("engines must be 1 to 12, not `{value}`"))?;
                c.engines = Some(n);
                continue;
            }
            let slot = match key {
                "arrangement" => &mut c.arrangement,
                "lift_system" => &mut c.lift_system,
                "wing_position" => &mut c.wing_position,
                "tail" => &mut c.tail,
                "engine_mount" => &mut c.engine_mount,
                _ => {
                    return Err(format!(
                        "unknown key `{key}`: use arrangement, lift_system, wing_position, tail, engine_mount or engines"
                    ))
                }
            };
            if knowledge().find(key, value).is_none() {
                let ids: Vec<&str> = knowledge().group(key).map(|o| o.id.as_str()).collect();
                return Err(format!(
                    "unknown {key} `{value}`: use one of {}",
                    ids.join(", ")
                ));
            }
            *slot = Some(value.to_string());
        }
        if c == Choice::default() {
            return Err("empty configuration".into());
        }
        Ok(c)
    }

    /// The options of the knowledge base this choice selects.
    pub fn options(&self) -> Vec<&'static ConfigOption> {
        let kb = knowledge();
        let engines = self.engines.map(|n| match n {
            1 => "single",
            2 => "twin",
            _ => "three_or_more",
        });
        [
            ("arrangement", self.arrangement.as_deref()),
            ("lift_system", self.lift_system.as_deref()),
            ("wing_position", self.wing_position.as_deref()),
            ("tail", self.tail.as_deref()),
            ("engine_mount", self.engine_mount.as_deref()),
            ("engine_count", engines),
        ]
        .into_iter()
        .filter_map(|(g, id)| kb.find(g, id?))
        .collect()
    }

    pub fn label(&self) -> String {
        let mut v: Vec<String> = self
            .options()
            .iter()
            .filter(|o| o.group != "engine_count")
            .map(|o| o.name.clone())
            .collect();
        if let Some(n) = self.engines {
            v.push(format!("{n} engine{}", if n == 1 { "" } else { "s" }));
        }
        v.join(" + ")
    }

    /// A copy of `base` with this choice applied, and notes on anything the user should know.
    pub fn apply(&self, base: &Project) -> Result<(Project, Vec<String>), String> {
        let mut p = base.clone();
        let mut notes = Vec::new();
        if let Some(id) = &self.arrangement {
            let kind: LayoutKind =
                parse_name(id).ok_or_else(|| format!("unknown arrangement `{id}`"))?;
            if kind != p.layout.kind && p.layout.overrides != Overrides::default() {
                p.layout.overrides = Overrides::default();
                notes.push(
                    "The project's own [layout] factors belong to its arrangement and were left out."
                        .to_string(),
                );
            }
            p.layout.kind = kind;
        }
        if let Some(id) = &self.lift_system {
            p.layout.lift_system =
                parse_name(id).ok_or_else(|| format!("unknown lift system `{id}`"))?;
        }
        let mut oml = match p.oml.take() {
            Some(toml::Value::Table(t)) => t,
            _ => toml::Table::new(),
        };
        for (key, value) in [
            ("wing_position", &self.wing_position),
            ("tail", &self.tail),
            ("engine_mount", &self.engine_mount),
        ] {
            if let Some(v) = value {
                oml.insert(key.into(), toml::Value::String(v.clone()));
            }
        }
        // `[stability] tail_type` wins over `[oml] tail`, so it has to follow the choice too.
        if let (Some(t), Some(st)) = (&self.tail, p.stability.as_mut()) {
            st.tail_type = parse_name(t);
        }
        if self.wing_position.is_some() && p.layout.overrides.wing_mass_factor.is_some() {
            notes.push(
                "The project sets [layout] wing_mass_factor, so wing position does not change wing mass."
                    .to_string(),
            );
        }
        if let Some(n) = self.engines {
            oml.insert("n_engines".into(), toml::Value::Integer(i64::from(n)));
            let mut changed = 0;
            for c in &mut p.constraints {
                if let ConstraintKind::BalancedField { engines, .. } = &mut c.kind {
                    *engines = n.max(2);
                    changed += 1;
                } else if c.engines_total.is_some() {
                    c.engines_total = Some(n.max(2));
                    changed += 1;
                }
            }
            if changed == 0 {
                notes.push(
                    "No requirement carries an engine count, so the engine number does not change the sizing."
                        .to_string(),
                );
            } else if n == 1 {
                notes.push(
                    "A single engine cannot meet one-engine-out requirements; they are kept at two engines."
                        .to_string(),
                );
            }
        }
        if !oml.is_empty() {
            p.oml = Some(toml::Value::Table(oml));
        }
        // Builder geometry would keep drawing the old airframe.
        let redraws = self.arrangement.is_some()
            || self.wing_position.is_some()
            || self.tail.is_some()
            || self.engine_mount.is_some()
            || self.engines.is_some();
        if redraws && p.configuration.take().is_some() {
            notes.push(
                "The builder geometry was set aside, so the drawing would follow this choice."
                    .to_string(),
            );
        }
        Ok((p, notes))
    }
}

/// Headline numbers of one sized configuration, in SI units.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Metrics {
    /// Takeoff mass, kg.
    pub takeoff_mass: f64,
    pub empty_mass: f64,
    pub fuel_mass: f64,
    /// Wing area, m2.
    pub wing_area: f64,
    /// Wing loading, N/m2.
    pub wing_loading: f64,
    /// Sea-level static thrust (N) or shaft power (W).
    pub installed: f64,
    /// Tail areas from the `[stability]` check, m2.
    pub htail_area: Option<f64>,
    pub vtail_area: Option<f64>,
}

/// Arrangements with a wing and an aft horizontal tail, which is what the `[stability]` check
/// assumes. Its tail areas mean nothing for the others.
pub fn has_aft_tail(kind: LayoutKind) -> bool {
    matches!(
        kind,
        LayoutKind::Conventional | LayoutKind::TwinBoom | LayoutKind::ThreeSurface
    )
}

fn metrics(p: &Project, s: &Solution) -> Option<Metrics> {
    let d = s.design.as_ref()?;
    let tail = s.stability.as_ref().filter(|_| has_aft_tail(p.layout.kind));
    Some(Metrics {
        takeoff_mass: d.sized.w0,
        empty_mass: d.sized.empty,
        fuel_mass: d.sized.fuel,
        wing_area: d.wing_area,
        wing_loading: d.ws,
        installed: d.installed,
        htail_area: tail.map(|r| r.htail_area),
        vtail_area: tail.map(|r| r.vtail_area),
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct Case {
    pub label: String,
    pub choice: Choice,
    /// `None` when no design meets every requirement.
    pub metrics: Option<Metrics>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Comparison {
    /// The project as written.
    pub baseline: Case,
    pub cases: Vec<Case>,
}

/// Relative change of `v` against `base`, in percent.
pub fn percent_change(v: f64, base: f64) -> Option<f64> {
    (base.abs() > 1e-12).then_some((v / base - 1.0) * 100.0)
}

fn unchanged(a: &Metrics, b: &Metrics) -> bool {
    let same = |x: f64, y: f64| (x - y).abs() <= 1e-9 * x.abs().max(1.0);
    same(a.takeoff_mass, b.takeoff_mass)
        && same(a.wing_area, b.wing_area)
        && same(a.installed, b.installed)
        && a.htail_area == b.htail_area
        && a.vtail_area == b.vtail_area
}

/// Size the project as written and once per choice, on the same requirements and mission.
pub fn compare(base: &Project, choices: &[Choice]) -> Result<Comparison, String> {
    let baseline = Case {
        label: "As designed".into(),
        choice: Choice::default(),
        metrics: metrics(base, &solve(base)),
        notes: Vec::new(),
    };
    let mut cases = Vec::new();
    for choice in choices {
        let (p, mut notes) = choice.apply(base)?;
        p.layout.validate()?;
        let sol = solve(&p);
        let m = metrics(&p, &sol);
        if choice.arrangement.is_some() {
            if p.layout
                .kind
                .description()
                .to_lowercase()
                .contains("placeholder")
            {
                notes.push(
                    "Some factors of this arrangement are placeholders, so treat the change as a first look."
                        .to_string(),
                );
            }
            if from_airliner_table(p.layout.kind) {
                notes.push(AIRLINER_TABLE.to_string());
            }
            if sol.stability.is_some() && !has_aft_tail(p.layout.kind) {
                notes.push(
                    "Tail areas are left out: the stability check assumes a wing with an aft tail."
                        .to_string(),
                );
            }
        }
        match (&m, &baseline.metrics) {
            (Some(a), Some(b)) if choice.arrangement.is_none() && unchanged(a, b) => notes.push(
                "AVIDES gives the same numbers for this choice; weigh it on its pros and cons."
                    .to_string(),
            ),
            (None, _) => notes.push("No design meets every requirement.".to_string()),
            _ => {}
        }
        cases.push(Case {
            label: choice.label(),
            choice: choice.clone(),
            metrics: m,
            notes,
        });
    }
    Ok(Comparison { baseline, cases })
}
