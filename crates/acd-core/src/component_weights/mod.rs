//! Tier 2 component weight buildups (Class II), kept apart from the statistical empty-weight
//! fractions in [`crate::weights`].
//!
//! Each submodule is one published method and returns a [`Buildup`]: a list of named components
//! in pounds, grouped (structure, propulsion, systems, equipment). Equations are transcribed
//! from the books; the source and equation number of every line is in the code.
//!
//! * [`raymer_ga`]: Raymer, *Aircraft Design: A Conceptual Approach*, 6th ed., section 15.3.3,
//!   Eqs. 15.46 to 15.59 (general aviation).
//! * [`raymer_transport`]: section 15.3.2, Eqs. 15.25 to 15.45 (cargo/transport).
//! * [`raymer_fighter`]: section 15.3.1, Eqs. 15.1 to 15.24 (fighter/attack).
//! * [`nicolai`]: Nicolai and Carichner, *Fundamentals of Aircraft and Airship Design* Vol. 1, chapter 20,
//!   section 20.2.1 (Eqs. 20.1 to 20.68, conventional metal aircraft) and 20.2.2 (Eqs. 20.69 to 20.81,
//!   light utility aircraft).
//! * [`roskam_part5`]: Roskam, *Airplane Design Part V*, chapter 5, Eqs. 5.2 to 5.43 (structure weights
//!   for twin propeller, jet transport and fighter airplanes).
//! * [`torenbeek`]: Torenbeek, *Advanced Aircraft Design* (2013), chapter 8, Eqs. 8.1 to 8.10 (jet transport
//!   empty weight, SI inputs) and the closed-form thrust and fuel relations of section 8.5.

pub mod nicolai;
pub mod raymer_fighter;
pub mod raymer_ga;
pub mod raymer_transport;
pub mod roskam_part5;
pub mod structures;
pub mod torenbeek;

use serde::{Deserialize, Serialize};

/// Component group in the buildup report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Structure,
    Propulsion,
    Systems,
    Equipment,
    /// Weight-growth margin from `[technology]` (Raymer sec. 15.3), added to the empty weight.
    Margin,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub name: String,
    pub group: Group,
    /// Weight in pounds (the books' unit). Convert at the boundary.
    pub lb: f64,
    /// Equation reference, e.g. "Raymer Eq. 15.46".
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Buildup {
    pub method: String,
    pub components: Vec<Component>,
}

impl Buildup {
    pub fn new(method: &str) -> Self {
        Buildup {
            method: method.into(),
            components: Vec::new(),
        }
    }

    pub fn push(&mut self, name: &str, group: Group, lb: f64, source: &str) {
        self.components.push(Component {
            name: name.into(),
            group,
            lb,
            source: source.into(),
        });
    }

    /// Apply `[technology]`: structure, propulsion and systems groups are scaled by their
    /// factors and a growth-margin line (a fraction of the scaled total) is appended.
    pub fn apply_technology(&mut self, t: &crate::technology::Technology) {
        if t.is_identity() {
            return;
        }
        for c in &mut self.components {
            c.lb *= match c.group {
                Group::Structure => t.structure_factor,
                Group::Propulsion => t.propulsion_factor,
                Group::Systems => t.systems_factor,
                _ => 1.0,
            };
        }
        if t.growth_margin > 0.0 {
            let lb = t.growth_margin * self.total_lb();
            self.push(
                "Weight growth margin",
                Group::Margin,
                lb,
                "Raymer sec. 15.3 (MIL-STD-1374 / SAWE-8)",
            );
        }
    }

    pub fn total_lb(&self) -> f64 {
        self.components.iter().map(|c| c.lb).sum()
    }

    pub fn group_lb(&self, g: Group) -> f64 {
        self.components
            .iter()
            .filter(|c| c.group == g)
            .map(|c| c.lb)
            .sum()
    }

    pub fn get(&self, name: &str) -> Option<f64> {
        self.components
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.lb)
    }
}

/// Which published method a `[component_weights]` section uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CwMethod {
    RaymerGa,
    RaymerTransport,
    RaymerFighter,
    RoskamPart5,
    Torenbeek,
    /// Nicolai section 20.2.1 (transport, fighter, bomber).
    Nicolai,
    /// Nicolai section 20.2.2 (light utility aircraft).
    NicolaiLightUtility,
    /// Wing box and fuselage shell from `structures.rs` (first pass, structure items only).
    Structures,
}

impl CwMethod {
    pub fn name(self) -> &'static str {
        match self {
            CwMethod::RaymerGa => "raymer_ga",
            CwMethod::RaymerTransport => "raymer_transport",
            CwMethod::RaymerFighter => "raymer_fighter",
            CwMethod::RoskamPart5 => "roskam_part5",
            CwMethod::Torenbeek => "torenbeek",
            CwMethod::Nicolai => "nicolai",
            CwMethod::NicolaiLightUtility => "nicolai_light_utility",
            CwMethod::Structures => "structures",
        }
    }
}

const LB_PER_KG: f64 = 1.0 / 0.453_592_37;
const FT2_PER_M2: f64 = 1.0 / 0.092_903_04;
const LBF_PER_N: f64 = 1.0 / 4.448_221_615;
const HP_PER_W: f64 = 1.0 / 745.699_872;
const G0: f64 = 9.806_65;

/// Optional `[component_weights]` project section: a Tier 2 component buildup reported next to the
/// sized result. It never feeds back into sizing.
///
/// ```toml
/// [component_weights]
/// method = "raymer_ga"
/// from_sizing = true
/// [component_weights.inputs]
/// n_z = 5.7
/// ```
///
/// `inputs` is deserialised into the method's `Inputs` struct (unknown fields are rejected). Inputs
/// stay in the books' units (lb, ft2; Torenbeek in N and m2). With `from_sizing = true` the
/// design point of the solve overwrites these fields, so they need not be given:
///
/// | method | gross weight | wing area | thrust / power |
/// |---|---|---|---|
/// | `raymer_ga` | `w_dg` (lb) | `sw` (ft2) | none |
/// | `raymer_transport` | `w_dg` (lb) | `sw` (ft2) | none |
/// | `raymer_fighter` | `w_dg` (lb) | `sw` (ft2) | `thrust` (lbf, total), `thrust_per_engine` if `n_en` > 0 |
/// | `roskam_part5` | `w_to` (lb) | `s` (ft2) | `p_to` (hp) for propeller, `t_to` (lbf) for jet |
/// | `torenbeek` | `w_mto` (N) | `s_w` (m2) | `t_to` (N, jet only) |
/// | `nicolai` | `w_to` (lb) | `s_w` (ft2) | none |
/// | `nicolai_light_utility` | `w_to` (lb) | `s_w` (ft2) | none |
/// | `structures` | `w_to` (lb) | `s_w` (ft2) | none |
///
/// Thrust is `T/W * W0` at sea-level static; power is `P/W * W0`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentWeights {
    pub method: CwMethod,
    /// Overwrite gross weight, wing area and thrust/power inputs from the solved design point.
    #[serde(default)]
    pub from_sizing: bool,
    /// Method inputs (see the method's `Inputs` struct).
    #[serde(default = "empty_table")]
    pub inputs: toml::Table,
}

fn empty_table() -> toml::Table {
    toml::Table::new()
}

/// Group subtotal for display.
#[derive(Clone, Debug)]
pub struct GroupRows<'a> {
    pub group: Group,
    pub label: &'static str,
    pub lb: f64,
    /// Percent of the buildup total.
    pub pct: f64,
    pub rows: Vec<&'a Component>,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Structure => "Structure",
            Group::Propulsion => "Propulsion",
            Group::Systems => "Systems",
            Group::Equipment => "Equipment",
            Group::Margin => "Growth margin",
        }
    }
}

impl Buildup {
    /// Non-empty groups in fixed order with subtotals and percent of total.
    pub fn grouped(&self) -> Vec<GroupRows<'_>> {
        let total = self.total_lb();
        [
            Group::Structure,
            Group::Propulsion,
            Group::Systems,
            Group::Equipment,
            Group::Margin,
        ]
        .into_iter()
        .filter_map(|g| {
            let rows: Vec<&Component> = self.components.iter().filter(|c| c.group == g).collect();
            if rows.is_empty() {
                return None;
            }
            let lb = rows.iter().map(|c| c.lb).sum::<f64>();
            Some(GroupRows {
                group: g,
                label: g.label(),
                lb,
                pct: if total > 0.0 { 100.0 * lb / total } else { 0.0 },
                rows,
            })
        })
        .collect()
    }

    /// Plain-text grouped table with subtotals, percent of total and, when given, a comparison to
    /// the sized empty weight (kg).
    pub fn format_table(&self, sized_empty_kg: Option<f64>) -> String {
        let total = self.total_lb();
        let pct = |lb: f64| if total > 0.0 { 100.0 * lb / total } else { 0.0 };
        let mut s = format!("Component weight buildup ({})\n", self.method);
        for g in self.grouped() {
            s += &format!("  {:<34}{:>10.1} lb {:>6.1} %\n", g.label, g.lb, g.pct);
            for c in g.rows {
                s += &format!(
                    "    {:<32}{:>10.1} lb {:>6.1} %   {}\n",
                    c.name,
                    c.lb,
                    pct(c.lb),
                    c.source
                );
            }
        }
        s += &format!("  {:<34}{:>10.1} lb\n", "Total", total);
        if let Some(e) = sized_empty_kg {
            let e_lb = e * LB_PER_KG;
            if e_lb > 0.0 {
                s += &format!(
                    "  Sized empty weight               {:>10.1} lb  (buildup is {:+.1} %)\n",
                    e_lb,
                    100.0 * (total / e_lb - 1.0)
                );
            }
        }
        s
    }
}

impl ComponentWeights {
    /// A copy with the solved gross weight, wing area and thrust/power written into `inputs`
    /// (only when `from_sizing`). `w0_kg`, `s_m2`, `installed` (N, or W for propeller aircraft).
    pub fn with_sizing(
        &self,
        w0_kg: f64,
        s_m2: f64,
        installed: f64,
        propeller: bool,
    ) -> ComponentWeights {
        let mut c = self.clone();
        if !self.from_sizing {
            return c;
        }
        let lb = w0_kg * LB_PER_KG;
        let ft2 = s_m2 * FT2_PER_M2;
        let lbf = installed * LBF_PER_N;
        let hp = installed * HP_PER_W;
        let n = w0_kg * G0;
        let mut set = |k: &str, v: f64| {
            c.inputs.insert(k.into(), toml::Value::Float(v));
        };
        match self.method {
            CwMethod::RaymerGa | CwMethod::RaymerTransport => {
                set("w_dg", lb);
                set("sw", ft2);
            }
            CwMethod::RaymerFighter => {
                set("w_dg", lb);
                set("sw", ft2);
                if !propeller {
                    set("thrust", lbf);
                    let n_en = self
                        .inputs
                        .get("n_en")
                        .and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)))
                        .unwrap_or(0.0);
                    if n_en > 0.0 {
                        set("thrust_per_engine", lbf / n_en);
                    }
                }
            }
            CwMethod::RoskamPart5 => {
                set("w_to", lb);
                set("s", ft2);
                if propeller {
                    set("p_to", hp);
                } else {
                    set("t_to", lbf);
                }
            }
            CwMethod::Torenbeek => {
                set("w_mto", n);
                set("s_w", s_m2);
                if !propeller {
                    set("t_to", installed);
                }
            }
            CwMethod::Nicolai | CwMethod::NicolaiLightUtility | CwMethod::Structures => {
                set("w_to", lb);
                set("s_w", ft2);
            }
        }
        c
    }

    fn run<T: serde::de::DeserializeOwned>(
        &self,
        f: impl Fn(&T) -> Buildup,
    ) -> Result<Buildup, String> {
        let i: T = toml::Value::Table(self.inputs.clone())
            .try_into()
            .map_err(|e| {
                format!(
                    "[component_weights.inputs] for method `{}`: {e}",
                    self.method.name()
                )
            })?;
        Ok(f(&i))
    }

    fn run_try<T: serde::de::DeserializeOwned>(
        &self,
        f: impl Fn(&T) -> Result<Buildup, String>,
    ) -> Result<Buildup, String> {
        let i: T = toml::Value::Table(self.inputs.clone())
            .try_into()
            .map_err(|e| {
                format!(
                    "[component_weights.inputs] for method `{}`: {e}",
                    self.method.name()
                )
            })?;
        f(&i)
    }

    /// Evaluate the buildup on the inputs as they stand (apply [`Self::with_sizing`] first).
    pub fn estimate(&self) -> Result<Buildup, String> {
        let b = match self.method {
            CwMethod::RaymerGa => self.run(raymer_ga::estimate)?,
            CwMethod::RaymerTransport => self.run(raymer_transport::estimate)?,
            CwMethod::RaymerFighter => self.run(raymer_fighter::estimate)?,
            CwMethod::RoskamPart5 => self.run(roskam_part5::estimate)?,
            CwMethod::Torenbeek => self.run(torenbeek::estimate)?,
            CwMethod::Nicolai => self.run(nicolai::estimate)?,
            CwMethod::NicolaiLightUtility => self.run(nicolai::estimate_light_utility)?,
            CwMethod::Structures => self.run_try(structures::estimate)?,
        };
        if !b.total_lb().is_finite() {
            return Err(format!(
                "component weight method `{}` gave a non-finite total; check the inputs",
                self.method.name()
            ));
        }
        Ok(b)
    }

    /// Check at load time that `inputs` deserialise (with placeholder sizing values if `from_sizing`).
    pub fn check(&self) -> Result<(), String> {
        let c = self.with_sizing(1000.0, 10.0, 1000.0, false);
        match c.method {
            CwMethod::RaymerGa => c.run::<raymer_ga::Inputs>(|_| Buildup::default()).map(drop),
            CwMethod::RaymerTransport => c
                .run::<raymer_transport::Inputs>(|_| Buildup::default())
                .map(drop),
            CwMethod::RaymerFighter => c
                .run::<raymer_fighter::Inputs>(|_| Buildup::default())
                .map(drop),
            CwMethod::RoskamPart5 => c
                .run::<roskam_part5::Inputs>(|_| Buildup::default())
                .map(drop),
            CwMethod::Torenbeek => c.run::<torenbeek::Inputs>(|_| Buildup::default()).map(drop),
            CwMethod::Nicolai => c.run::<nicolai::Inputs>(|_| Buildup::default()).map(drop),
            CwMethod::NicolaiLightUtility => c
                .run::<nicolai::LightUtilityInputs>(|_| Buildup::default())
                .map(drop),
            CwMethod::Structures => c
                .run::<structures::Inputs>(|_| Buildup::default())
                .map(drop),
        }
    }
}
