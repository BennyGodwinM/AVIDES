//! Project file (TOML) definition.
//!
//! Validation uses `!(x > 0.0)` on purpose: it also rejects NaN, which `x <= 0.0` would let through.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::constraints::{Aero, Constraint};
use crate::layout::{Layout, ResolvedLayout};
use crate::mission::Segment;
use crate::propulsion::Propulsion;
use crate::sizing::{Masses, Objective};
use crate::units::{UnitSystem, WingLoading};
use crate::weights::WeightModel;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub ws_min: WingLoading,
    pub ws_max: WingLoading,
    #[serde(default = "d_n")]
    pub n_ws: usize,
    /// Upper end of the T/W (or P/W) axis for the surface. Default: 1.4x the largest requirement.
    pub loading_max: Option<f64>,
    #[serde(default = "d_nl")]
    pub n_loading: usize,
}
fn d_n() -> usize {
    400
}
fn d_nl() -> usize {
    120
}

/// Newest project file format this build reads and writes.
pub const SCHEMA_VERSION: u32 = 1;
fn current_schema_version() -> u32 {
    SCHEMA_VERSION
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    /// Project file format version. Files without it are version 1; newer than this app is refused.
    #[serde(default = "current_schema_version")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default)]
    pub units: UnitSystem,
    #[serde(default)]
    pub objective: Objective,
    /// Textbook formulation used by `solve` (default Mattingly).
    #[serde(default)]
    pub method: crate::methods::Method,
    pub aero: Aero,
    /// Optional component drag buildup; when present its CD0 and K1 replace `aero.cd0` and `aero.k1`.
    #[serde(default)]
    pub aero_buildup: Option<crate::aero_buildup::AeroBuildupSpec>,
    /// Optional CFD polar (SU2 tool output); its CD0 and K1 win over `aero` and `aero_buildup`.
    #[serde(default)]
    pub aero_cfd: Option<crate::aero_cfd::AeroCfd>,
    /// Optional high-lift buildup (flap and slat CLmax, flap drag); with `from_high_lift = true` it replaces `aero.cl_max_takeoff/landing` and adds the flap drag to `delta_cd0_takeoff`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_lift: Option<crate::high_lift::HighLift>,
    /// Report-only community noise and emissions inputs (`acd environment`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<crate::environment::EnvironmentInputs>,
    pub propulsion: Propulsion,
    pub masses: Masses,
    /// Weight model; default `simple` keeps the original closure.
    #[serde(default)]
    pub weight_model: WeightModel,
    /// The `[mdo]` section as written (read by the Python engine); kept so it survives a round trip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mdo: Option<toml::Value>,
    /// The `[tools]` section as written (analysis-tool settings read by the Python engine); kept so it survives a round trip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<toml::Value>,
    /// The optional `[oml]` table: designer overrides for the automatic layout (read by `acd-oml`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oml: Option<toml::Value>,
    /// The optional `[configuration]` table: the component list of the configuration builder
    /// (wings, bodies, rotors, gear), read by `acd_oml::config`. When present it replaces the automatic layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<toml::Value>,
    /// Configuration layout (airframe arrangement and lift system); default conventional.
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub mission: Vec<Segment>,
    pub constraints: Vec<Constraint>,
    pub sweep: Sweep,
    /// Optional Tier 2 component weight buildup, reported next to the sized result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_weights: Option<crate::component_weights::ComponentWeights>,
    /// The `[uncertainty]` table as written (typed in the `acd-uncertainty` crate); kept so it survives a round trip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<toml::Value>,
    /// Optional report-only subsystems first look (`acd subsystems`): fuel, power, thermal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subsystems: Option<crate::subsystems::Subsystems>,
    /// Optional propulsion integration first look (report-only; `acd install`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installation: Option<crate::propulsion_install::Installation>,
    /// Optional flight-loads inputs (V-n diagram); report-only, never affects sizing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loads: Option<crate::loads::LoadsSpec>,
    /// Optional first-pass structural sizing (wing box bending material, fuselage shell); report-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structures: Option<crate::structures::StructuresSpec>,
    /// Optional detail strength checks (column, fastened joint, lug); report-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_checks: Option<crate::detail::DetailSpec>,
    /// Optional aeroelastics first look (divergence and flutter margin against VD); report-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aeroelastics: Option<crate::aeroelastics::AeroelasticsSpec>,
    /// A new project's assumed starting values and the inputs still to be set (see `draft.rs`); removed once nothing is assumed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<crate::draft::Draft>,
    /// Which optional app modules apply (vertical lift, propeller, supersonic, electric); overrides the inference from the project's content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modules: Option<crate::modules::ModulesSpec>,
    /// The Vertical lift tab's inputs (`[vtol]`), written once the user edits them there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vtol: Option<crate::rotorcraft::VtolProject>,
    /// Optional first-look radar and IR survivability estimate (report only, never feeds sizing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub survivability: Option<crate::survivability::Survivability>,
    /// Stores carried (report only: bay size, external drag, total mass).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stores: Vec<crate::stores::Store>,
    /// Layout and drag assumptions for the stores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_options: Option<crate::stores::StoreOptions>,
    /// Payload-range chart inputs, e.g. the usable tank capacity (`[performance]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performance: Option<crate::performance::PerformanceSpec>,
    /// Technology factors and weight-growth margin applied inside sizing (`[technology]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<crate::technology::Technology>,
    /// Optional design-level stability and tail sizing check, reported next to the sized result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stability: Option<crate::stability::StabilityInputs>,
    /// Optional weight and balance: component stations, loading cases, CG envelope and limits
    /// (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<crate::balance::BalanceInputs>,
    /// Optional solar / HALE energy balance at cruise power: day and night closure (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solar: Option<crate::solar::SolarInputs>,
    /// Optional electric and hybrid powertrain sizing: battery, motor, inverter and fuel mass
    /// over the primary mission (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub powertrain: Option<crate::powertrain::PowertrainInputs>,
    /// Alternate missions (ferry, strike, training ...): the aircraft is sized to the heaviest of
    /// these and the primary `[[mission]]` at the same design point (see `multimission.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt_mission: Vec<crate::multimission::AltMission>,
    /// Aircraft family: stretch and shared-wing variants evaluated against the sized base
    /// (report only, see `family.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<crate::family::Family>,
    /// Optional landing gear layout checks: load split, tip-over, clearance, tire sizing and
    /// flotation first look (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing_gear: Option<crate::landing_gear::LandingGearInputs>,
    /// Optional carrier and austere-field operations: catapult launch, wind-over-deck, deck run,
    /// arrested landing and soft-field ground roll and flotation (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<crate::carrier::CarrierInputs>,
    /// Optional concept generation and down-select: morphological matrix, Pugh matrix and AHP
    /// weights (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concepts: Option<crate::concepts::ConceptsInputs>,
    /// Optional decision log, `[[decision]]` entries recording why each choice was made (report
    /// only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decision: Vec<crate::decisions::DecisionEntry>,
    /// Optional requirements derivation (QFD house of quality): needs, characteristics,
    /// relationship matrix and ranked importances (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qfd: Option<crate::qfd::QfdInputs>,
    /// The app's edit history: who changed what and when, with an optional reason. Ignored by
    /// every analysis; the app moves it in and out of the project it edits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<crate::history::HistoryEntry>,
    /// Saved versions travelling with the file (the app keeps them in a side folder while editing).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snapshots: Vec<crate::history::EmbeddedSnapshot>,
    /// Optional supersonic first look: Sears-Haack wave drag, area-rule check, Mach drag-rise
    /// table and CD0 buildup (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersonic: Option<crate::supersonic::SupersonicInputs>,
    /// Optional infrared signature first look: exhaust plume, hot tailpipe and skin heating
    /// band intensities and a detection-range estimate (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ir_signature: Option<crate::ir_signature::IrSignatureInputs>,
    /// Optional materials trade (metal against composite) of the wing box and fuselage shell
    /// (report only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materials: Option<crate::materials::MaterialsInputs>,
    /// Optional programme details: who the design is for and the basis worked to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programme: Option<crate::programme::Programme>,
    /// Optional banner printed on every exported report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marking: Option<crate::marking::Marking>,
    /// Optional requirement targets, shown with their margins across baselines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets: Option<crate::targets::Targets>,
}

/// Top-level project tables (also the accepted names for a decision's `affects`).
pub const KNOWN_SECTIONS: &[&str] = &[
    "name",
    "units",
    "objective",
    "method",
    "aero",
    "propulsion",
    "masses",
    "weight_model",
    "layout",
    "mission",
    "constraints",
    "sweep",
    "mdo",
    "oml",
    "configuration",
    "tools",
    "component_weights",
    "stability",
    "aero_buildup",
    "aero_cfd",
    "high_lift",
    "uncertainty",
    "environment",
    "subsystems",
    "installation",
    "loads",
    "structures",
    "detail_checks",
    "aeroelastics",
    "survivability",
    "stores",
    "store_options",
    "technology",
    "performance",
    "balance",
    "solar",
    "powertrain",
    "history",
    "snapshots",
    "alt_mission",
    "family",
    "landing_gear",
    "carrier",
    "concepts",
    "qfd",
    "supersonic",
    "ir_signature",
    "modules",
    "draft",
    "materials",
    "decision",
    "marking",
    "targets",
    "vtol",
    "programme",
];

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("project file is not valid: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid project: {0}")]
    Invalid(String),
}

/// The project with its layout applied: what the solver actually evaluates.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub aero: Aero,
    /// User constraints followed by layout-generated constraints (STOL rolls).
    pub constraints: Vec<Constraint>,
    pub layout: ResolvedLayout,
}

/// Largest clean/takeoff/landing CLmax accepted (mechanical high-lift systems stay below about 4.5; blown systems below about 10).
pub const MAX_PLAUSIBLE_CL_MAX: f64 = 10.0;

impl Project {
    /// The user's polar, with `cd0` and `k1` taken from the drag buildup when one is given.
    pub fn effective_aero(&self) -> Aero {
        let mut a = self.aero.clone();
        if let Some(b) = &self.aero_buildup {
            let p = b.polar();
            a.cd0 = p.cd0;
            a.k1 = p.k1;
        }
        if let Some(c) = &self.aero_cfd {
            a.cd0 = c.cd0;
            a.k1 = c.k1;
        }
        if let Some(h) = self.high_lift.as_ref().filter(|h| h.from_high_lift) {
            let b = h.buildup(a.cl_max_clean);
            a.cl_max_clean = b.cl_max_clean;
            a.cl_max_takeoff = b.cl_max_takeoff;
            a.cl_max_landing = b.cl_max_landing;
            a.delta_cd0_takeoff += b.flap_cd0_takeoff;
        }
        a
    }

    /// Store layout options, defaults when `[store_options]` is absent.
    pub fn store_opts(&self) -> crate::stores::StoreOptions {
        self.store_options.clone().unwrap_or_default()
    }

    /// First-look survivability estimate, when `[survivability]` is present.
    pub fn survivability_estimate(&self) -> Option<crate::survivability::Estimate> {
        self.survivability
            .as_ref()
            .map(|s| crate::survivability::estimate(s, &self.stores))
    }

    /// Apply the layout to the aero model and constraint list.
    pub fn resolve(&self) -> Resolved {
        let mut layout = self.layout.resolve(&self.propulsion);
        if self.layout.overrides.wing_mass_factor.is_none() {
            layout.deltas.wing_mass_factor *=
                crate::layout::wing_position_mass_factor(self.oml.as_ref());
        }
        layout.tech = self.technology.unwrap_or_default();
        layout.structures = crate::structures_weight::StructuresSizing::from_project(self);
        let mut constraints: Vec<Constraint> = self
            .constraints
            .iter()
            .filter(|c| c.enabled)
            .cloned()
            .collect();
        constraints.extend(layout.extra_constraints.iter().cloned());
        Resolved {
            aero: layout.apply_aero(&self.effective_aero()),
            constraints,
            layout,
        }
    }

    /// Cost inputs from `[mdo.cost]` (defaults when absent).
    pub fn cost_inputs(&self) -> Result<crate::cost::CostInputs, ProjectError> {
        match self.mdo.as_ref().and_then(|m| m.get("cost")) {
            Some(v) => v
                .clone()
                .try_into()
                .map_err(|e| ProjectError::Invalid(format!("[mdo.cost]: {e}"))),
            None => Ok(Default::default()),
        }
    }

    /// Writes `[mdo.cost]`, keeping the other `[mdo]` keys.
    pub fn set_cost_inputs(&mut self, c: &crate::cost::CostInputs) -> Result<(), ProjectError> {
        let v = toml::Value::try_from(c)
            .map_err(|e| ProjectError::Invalid(format!("[mdo.cost]: {e}")))?;
        let mdo = self
            .mdo
            .get_or_insert_with(|| toml::Value::Table(Default::default()));
        match mdo {
            toml::Value::Table(t) => {
                t.insert("cost".into(), v);
                Ok(())
            }
            _ => Err(ProjectError::Invalid("[mdo] must be a table".into())),
        }
    }

    pub fn from_toml(text: &str) -> Result<Project, ProjectError> {
        // Top-level keys are checked by name; sections owned by other crates are allowed.
        if let Ok(toml::Value::Table(t)) = toml::from_str::<toml::Value>(text) {
            if let Some(v) = t.get("schema_version") {
                match v.as_integer() {
                    Some(n) if (1..=i64::from(SCHEMA_VERSION)).contains(&n) => {}
                    Some(n) if n > i64::from(SCHEMA_VERSION) => {
                        return Err(ProjectError::Invalid(format!(
                            "this project uses file format version {n}, but this AVIDES reads up to version {SCHEMA_VERSION}; update AVIDES to open it"
                        )))
                    }
                    _ => {
                        return Err(ProjectError::Invalid(
                            "`schema_version` must be a whole number of 1 or more".into(),
                        ))
                    }
                }
            }
            if let Some(k) = t
                .keys()
                .find(|k| *k != "schema_version" && !KNOWN_SECTIONS.contains(&k.as_str()))
            {
                return Err(ProjectError::Invalid(format!(
                    "unknown top-level key `{k}` (expected one of: {})",
                    KNOWN_SECTIONS.join(", ")
                )));
            }
        }
        // Class starting values were once tagged "(PLACEHOLDER)" in constraint names. Saved
        // projects still carry it, so reword it wherever a name is quoted.
        let text = text.replace(" (PLACEHOLDER)\"", " (typical, no source)\"");
        let mut p: Project = toml::from_str(&text)?;
        if p.propulsion.is_propeller() {
            // Propeller loiter flies at 0.866 (L/D)max (Raymer p. 41); say so in the segment itself.
            for s in &mut p.mission {
                if let Segment::Loiter { propeller, .. } = s {
                    propeller.get_or_insert(true);
                }
            }
        }
        p.validate()?;
        if let Some(i) = &p.installation {
            i.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(cw) = &p.component_weights {
            cw.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(t) = &p.technology {
            t.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(pf) = &p.performance {
            pf.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(ss) = &p.subsystems {
            ss.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(st) = &p.stability {
            st.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(b) = &p.balance {
            b.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(s) = &p.solar {
            s.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(t) = &p.powertrain {
            t.check().map_err(ProjectError::Invalid)?;
        }
        crate::multimission::check(&p.alt_mission).map_err(ProjectError::Invalid)?;
        if let Some(f) = &p.family {
            crate::family::check(f).map_err(ProjectError::Invalid)?;
        }
        if let Some(g) = &p.landing_gear {
            g.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(c) = &p.carrier {
            c.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(c) = &p.concepts {
            c.check().map_err(ProjectError::Invalid)?;
        }
        crate::decisions::check(&p.decision, KNOWN_SECTIONS).map_err(ProjectError::Invalid)?;
        if let Some(q) = &p.qfd {
            q.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(s) = &p.supersonic {
            s.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(s) = &p.ir_signature {
            s.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(m) = &p.materials {
            m.check().map_err(ProjectError::Invalid)?;
        }
        Ok(p)
    }

    pub fn validate(&self) -> Result<(), ProjectError> {
        self.cost_inputs()?;
        if let Some(e) = &self.environment {
            e.validate().map_err(ProjectError::Invalid)?;
        }
        crate::engine_catalog::check_selection(&self.propulsion).map_err(ProjectError::Invalid)?;
        if let Some(l) = &self.loads {
            l.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(h) = &self.high_lift {
            h.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(l) = &self.structures {
            l.check().map_err(ProjectError::Invalid)?;
            if l.use_in_sizing {
                crate::structures_weight::check_sizing(l, self.loads.as_ref())
                    .map_err(ProjectError::Invalid)?;
            }
        }
        if let Some(l) = &self.aeroelastics {
            l.check().map_err(ProjectError::Invalid)?;
        }
        if let Some(c) = &self.aero_cfd {
            c.validate().map_err(ProjectError::Invalid)?;
        }
        if let Some(sv) = &self.survivability {
            sv.validate().map_err(ProjectError::Invalid)?;
        }
        crate::stores::validate(
            &self.stores,
            &self.store_options.clone().unwrap_or_default(),
        )
        .map_err(ProjectError::Invalid)?;
        let bad = |m: &str| Err(ProjectError::Invalid(m.to_string()));
        if !self.constraints.iter().any(|c| c.enabled) {
            return bad("at least one enabled constraint is required");
        }
        if !(self.sweep.ws_min.0.is_finite() && self.sweep.ws_max.0.is_finite()) {
            return bad("sweep.ws_min and ws_max must be finite numbers");
        }
        if self.sweep.ws_min.0 <= 0.0 || self.sweep.ws_max.0 <= self.sweep.ws_min.0 {
            return bad("sweep needs 0 < ws_min < ws_max");
        }
        if self.sweep.n_ws < 5 || self.sweep.n_loading < 5 {
            return bad("sweep grids need at least 5 points");
        }
        if self.aero.k1 <= 0.0 || self.aero.cd0 <= 0.0 {
            return bad("aero.cd0 and aero.k1 must be positive");
        }
        if !(self.aero.cd0.is_finite() && self.aero.k1.is_finite()) {
            return bad("aero.cd0 and aero.k1 must be finite numbers");
        }
        if !(self.masses.payload.0.is_finite()
            && self.masses.engine_specific.is_finite()
            && self.masses.wing_mass_per_area.is_finite())
        {
            return bad(
                "masses.payload, engine_specific and wing_mass_per_area must be finite numbers",
            );
        }
        if !(self.masses.payload.0 > 0.0) {
            return bad("masses.payload must be positive");
        }
        if !(self.masses.engine_specific > 0.0) {
            return bad("masses.engine_specific must be positive");
        }
        if !(self.masses.fixed_fraction >= 0.0 && self.masses.fixed_fraction < 1.0) {
            return bad("masses.fixed_fraction must be in [0, 1)");
        }
        if !(self.aero.cl_max_clean > 0.0
            && self.aero.cl_max_takeoff > 0.0
            && self.aero.cl_max_landing > 0.0)
        {
            return bad("aero.cl_max_* values must be positive");
        }
        if !(self.masses.wing_mass_per_area > 0.0) {
            return bad("masses.wing_mass_per_area must be positive");
        }
        if !(self.masses.fuel_reserve_factor >= 1.0) {
            return bad("masses.fuel_reserve_factor must be at least 1 (1.06 = 6 % reserve)");
        }
        for (k, v) in [
            ("cl_max_clean", self.aero.cl_max_clean),
            ("cl_max_takeoff", self.aero.cl_max_takeoff),
            ("cl_max_landing", self.aero.cl_max_landing),
        ] {
            if v > MAX_PLAUSIBLE_CL_MAX {
                return bad(&format!("aero.{k} = {v} is not physical (more than {MAX_PLAUSIBLE_CL_MAX}); powered lift is modelled through the layout lift system"));
            }
        }
        if let crate::propulsion::Propulsion::Propeller { eta, eta_curve, .. } = &self.propulsion {
            if !(*eta > 0.0 && *eta <= 1.0) {
                return bad("propulsion.eta must be in (0, 1]");
            }
            if eta_curve
                .iter()
                .any(|p| !(p[0] >= 0.0 && p[1] > 0.0 && p[1] <= 1.0))
            {
                return bad("propulsion.eta_curve points must be [speed >= 0 m/s, eta in (0, 1]]");
            }
            if eta_curve.windows(2).any(|w| w[1][0] <= w[0][0]) {
                return bad("propulsion.eta_curve speeds must increase");
            }
        }
        for sg in &self.mission {
            use crate::mission::Segment;
            match sg {
                Segment::Fixed { name, fraction } => {
                    if !(*fraction > 0.0 && *fraction <= 1.0) {
                        return bad(&format!(
                            "mission segment '{name}': fraction must be in (0, 1], got {fraction}"
                        ));
                    }
                }
                Segment::Cruise {
                    name,
                    range,
                    sfc,
                    mach,
                    speed,
                    ..
                } => {
                    if let Some(m) = mach {
                        if !(*m > 0.0) {
                            return bad(&format!("mission segment '{name}' needs mach > 0"));
                        }
                    }
                    if let Some(v) = speed {
                        if !(v.0 > 0.0) {
                            return bad(&format!("mission segment '{name}' needs speed > 0"));
                        }
                    }
                    if mach.is_none() && speed.is_none() {
                        return bad(&format!(
                            "mission segment '{name}' needs a cruise mach or speed"
                        ));
                    }
                    if !(range.0 >= 0.0) || !(sfc.0 > 0.0) {
                        return bad(&format!(
                            "mission segment '{name}' needs range >= 0 and sfc > 0"
                        ));
                    }
                }
                Segment::Loiter {
                    name,
                    endurance,
                    sfc,
                    ..
                } => {
                    if !(endurance.0 >= 0.0) || !(sfc.0 > 0.0) {
                        return bad(&format!(
                            "mission segment '{name}' needs endurance >= 0 and sfc > 0"
                        ));
                    }
                }
                Segment::Climb { name, mach } => {
                    if !(*mach > 0.0 && *mach < 5.0) {
                        return bad(&format!("mission segment '{name}' needs 0 < mach < 5"));
                    }
                }
                Segment::Combat {
                    name,
                    duration,
                    thrust_ratio,
                    sfc,
                }
                | Segment::Hover {
                    name,
                    duration,
                    thrust_ratio,
                    sfc,
                } => {
                    if !(duration.0 >= 0.0) || !(sfc.0 > 0.0) || !(*thrust_ratio > 0.0) {
                        return bad(&format!(
                            "mission segment '{name}' needs duration >= 0, thrust_ratio > 0 and sfc > 0"
                        ));
                    }
                }
            }
        }
        self.weight_model
            .validate()
            .map_err(ProjectError::Invalid)?;
        self.layout.validate().map_err(ProjectError::Invalid)?;
        for c in &self.constraints {
            if !(c.beta > 0.0 && c.beta <= 1.2) {
                return bad(&format!("constraint '{}' has an unreasonable beta", c.name));
            }
            if c.enabled {
                if let Some(m) = constraint_input_error(c) {
                    return bad(&format!("constraint '{}': {m}", c.name));
                }
            }
        }
        {
            use crate::propulsion::Propulsion as P;
            if let P::HighBypass { throttle_ratio, .. }
            | P::LowBypassDry { throttle_ratio, .. }
            | P::LowBypassMax { throttle_ratio, .. }
            | P::Turbojet { throttle_ratio, .. } = &self.propulsion
            {
                if !(*throttle_ratio > 0.0 && throttle_ratio.is_finite()) {
                    return bad("propulsion.throttle_ratio must be positive");
                }
            }
        }
        for sg in &self.mission {
            if let crate::mission::Segment::Cruise { name, altitude, .. } = sg {
                if !plausible_altitude(altitude.0) {
                    return bad(&format!(
                        "mission segment '{name}': altitude must be between -5 and 86 km"
                    ));
                }
            }
        }
        if !(self.aero.delta_cd0_takeoff >= 0.0 && self.aero.delta_cd0_takeoff.is_finite()) {
            return bad("aero.delta_cd0_takeoff must be 0 or more");
        }
        if !self.aero.k2.is_finite() {
            return bad("aero.k2 must be a finite number");
        }
        Ok(())
    }
}

/// The atmosphere model covers these geopotential altitudes (m).
fn plausible_altitude(h: f64) -> bool {
    (-5_000.0..=86_000.0).contains(&h)
}

/// First impossible input of a constraint, in words for the user.
fn constraint_input_error(c: &crate::constraints::Constraint) -> Option<&'static str> {
    use crate::constraints::ConstraintKind as K;
    let pos = |v: f64| v > 0.0 && v.is_finite();
    let non_neg = |v: f64| v >= 0.0 && v.is_finite();
    let first = |checks: &[(bool, &'static str)]| checks.iter().find(|c| !c.0).map(|c| c.1);
    if let Some(m) = first(&[
        (c.cdr.is_finite(), "cdr must be a finite number"),
        (c.delta_isa.is_finite(), "delta_isa must be a finite number"),
        (pos(c.thrust_factor), "thrust_factor must be positive"),
    ]) {
        return Some(m);
    }
    let altitude = match &c.kind {
        K::Cruise { altitude, .. }
        | K::Turn { altitude, .. }
        | K::Climb { altitude, .. }
        | K::SpecificExcessPower { altitude, .. }
        | K::ClimbGradient { altitude, .. }
        | K::BalancedField { altitude, .. }
        | K::TakeoffRoll { altitude, .. }
        | K::LandingRoll { altitude, .. }
        | K::Stall { altitude, .. } => altitude.0,
    };
    if !plausible_altitude(altitude) {
        return Some("altitude must be between -5 and 86 km");
    }
    if let K::Cruise { mach, speed, .. }
    | K::Turn { mach, speed, .. }
    | K::Climb { mach, speed, .. }
    | K::SpecificExcessPower { mach, speed, .. } = &c.kind
    {
        if !mach.is_none_or(pos) {
            return Some("mach must be positive");
        }
        if !speed.is_none_or(|v| pos(v.0)) {
            return Some("speed must be positive");
        }
    }
    match &c.kind {
        K::Cruise { .. } => None,
        K::Turn { n, .. } => first(&[(pos(*n), "load factor n must be positive")]),
        K::Climb { rate, .. } => first(&[(rate.0.is_finite(), "rate must be a finite number")]),
        K::SpecificExcessPower { n, ps, .. } => first(&[
            (pos(*n), "load factor n must be positive"),
            (ps.0.is_finite(), "ps must be a finite number"),
        ]),
        K::ClimbGradient {
            gradient,
            speed_factor,
            ..
        } => first(&[
            (gradient.is_finite(), "gradient must be a finite number"),
            (pos(*speed_factor), "speed_factor must be positive"),
        ]),
        K::BalancedField {
            distance,
            v2_speed_factor,
            run_factor,
            ..
        } => first(&[
            (pos(distance.0), "distance must be positive"),
            (pos(*v2_speed_factor), "v2_speed_factor must be positive"),
            (pos(*run_factor), "run_factor must be positive"),
        ]),
        K::TakeoffRoll {
            distance,
            mu,
            liftoff_speed_factor,
            rotation_time,
            obstacle_height,
            ..
        } => first(&[
            (pos(distance.0), "distance must be positive"),
            (non_neg(*mu), "friction mu must be 0 or more"),
            (
                pos(*liftoff_speed_factor),
                "liftoff_speed_factor must be positive",
            ),
            (non_neg(*rotation_time), "rotation_time must be 0 or more"),
            (
                obstacle_height.is_none_or(|h| non_neg(h.0)),
                "obstacle_height must be 0 or more",
            ),
        ]),
        K::LandingRoll {
            distance,
            decel_g,
            touchdown_speed_factor,
            free_roll_time,
            braking_mu,
            reverse_thrust,
            chute_cd,
            ..
        } => first(&[
            (pos(distance.0), "distance must be positive"),
            (pos(*decel_g), "decel_g must be positive"),
            (
                pos(*touchdown_speed_factor),
                "touchdown_speed_factor must be positive",
            ),
            (non_neg(*free_roll_time), "free_roll_time must be 0 or more"),
            (non_neg(*braking_mu), "braking_mu must be 0 or more"),
            (non_neg(*reverse_thrust), "reverse_thrust must be 0 or more"),
            (non_neg(*chute_cd), "chute_cd must be 0 or more"),
        ]),
        K::Stall { speed, .. } => first(&[(pos(speed.0), "stall speed must be positive")]),
    }
}

#[cfg(test)]
mod aero_cfd_tests {
    use super::*;

    #[test]
    fn loiter_inherits_propeller_from_the_propulsion_block() {
        let base = include_str!("../../../examples/class_transport.toml");
        let p = Project::from_toml(base).unwrap();
        assert!(!p.propulsion.is_propeller());
        let prop = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/male_uav.toml"
        ))
        .unwrap();
        let p = Project::from_toml(&prop).unwrap();
        assert!(p.propulsion.is_propeller());
        let loiters: Vec<_> = p
            .mission
            .iter()
            .filter_map(|s| match s {
                Segment::Loiter { propeller, .. } => Some(*propeller),
                _ => None,
            })
            .collect();
        assert!(!loiters.is_empty(), "male_uav has a loiter segment");
        assert!(loiters.iter().all(|l| *l == Some(true)));
    }

    #[test]
    fn schema_version_defaults_round_trips_and_refuses_newer() {
        let base = include_str!("../../../examples/class_transport.toml");
        let p = Project::from_toml(base).unwrap();
        assert_eq!(p.schema_version, SCHEMA_VERSION);
        let saved = toml::to_string_pretty(&p).unwrap();
        assert!(saved.starts_with("schema_version = 1"));
        let again = Project::from_toml(&saved).unwrap();
        assert_eq!(toml::to_string_pretty(&again).unwrap(), saved);
        let newer = format!("schema_version = 99\n{base}");
        let e = Project::from_toml(&newer).unwrap_err().to_string();
        assert!(e.contains("version 99"), "{e}");
        let bad = format!("schema_version = 0\n{base}");
        assert!(Project::from_toml(&bad).is_err());
    }

    #[test]
    fn cfd_polar_replaces_cd0_and_k1() {
        let base = include_str!("../../../examples/fighter.toml");
        let plain = Project::from_toml(base).unwrap();
        let text = include_str!("../../../examples/aero_cfd_fighter.toml");
        let p = Project::from_toml(text).unwrap();
        let a = p.effective_aero();
        assert_eq!((a.cd0, a.k1), (0.0185, 0.118));
        assert_eq!(a.cl_max_clean, plain.aero.cl_max_clean);
        let bad = text.replace("k1 = 0.118", "k1 = -1.0");
        assert!(Project::from_toml(&bad).is_err());
    }
}

#[cfg(test)]
mod military_tests {
    use super::*;

    #[test]
    fn military_example_loads_and_does_not_change_sizing() {
        let base = include_str!("../../../examples/fighter.toml");
        let text = include_str!("../../../examples/military_extras_fighter.toml");
        let p = Project::from_toml(text).unwrap();
        let plain = Project::from_toml(base).unwrap();
        let (a, b) = (p.effective_aero(), plain.effective_aero());
        assert_eq!((a.cd0, a.k1), (b.cd0, b.k1));
        assert!(p.survivability_estimate().is_some());
        assert_eq!(p.stores.len(), 4);
        // round trip keeps the sections
        let again = Project::from_toml(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(again.stores, p.stores);
        assert_eq!(again.survivability, p.survivability);
    }

    #[test]
    fn bad_military_sections_are_rejected() {
        let text = include_str!("../../../examples/military_extras_fighter.toml");
        assert!(
            Project::from_toml(&text.replace("frequency_ghz = 10.0", "frequency_ghz = -1.0"))
                .is_err()
        );
        assert!(Project::from_toml(&text.replace("count = 4", "count = 0")).is_err());
    }
}

#[cfg(test)]
mod cruise_speed_tests {
    use super::*;

    #[test]
    fn non_positive_or_missing_cruise_speed_is_rejected() {
        let base = include_str!("../../../examples/c172.toml");
        assert!(Project::from_toml(base).is_ok());
        for (from, to) in [
            ("speed = \"124 kt\"", "speed = \"-124 kt\""),
            ("speed = \"124 kt\"", "speed = \"0 kt\""),
        ] {
            assert!(base.contains(from));
            let e = Project::from_toml(&base.replace(from, to)).unwrap_err();
            assert!(e.to_string().contains("speed > 0"), "{e}");
        }
    }
}

#[cfg(test)]
mod impossible_input_tests {
    use super::Project;

    const LIGHT: &str = include_str!("../../../examples/class_light.toml");

    fn error_with(line: &str, value: &str) -> String {
        let key = line.split(" =").next().unwrap();
        let mut done = false;
        let text: String = LIGHT
            .lines()
            .map(|l| {
                if !done && l.starts_with(line) {
                    done = true;
                    format!("{key} = {value}\n")
                } else {
                    format!("{l}\n")
                }
            })
            .collect();
        assert!(done, "no line starting {line}");
        Project::from_toml(&text)
            .err()
            .unwrap_or_else(|| panic!("{key} = {value} was accepted"))
            .to_string()
    }

    #[test]
    fn impossible_inputs_are_refused_by_name() {
        for (line, value, word) in [
            ("distance =", "\"-1500 ft\"", "distance"),
            ("decel_g =", "-0.3", "decel_g"),
            ("mu =", "-0.04", "friction"),
            ("beta =", "nan", "beta"),
            ("cdr =", "nan", "cdr"),
            ("speed = \"55 kt\"", "\"-55 kt\"", "speed"),
            ("delta_cd0_takeoff =", "-0.01", "delta_cd0_takeoff"),
            ("sweep_quarter_deg =", "nan", "[stability]"),
            ("cg_mac =", "inf", "[stability]"),
            ("aspect_ratio =", "inf", "[stability]"),
        ] {
            let e = error_with(line, value);
            assert!(e.contains(word), "{line} {value}: {e}");
        }
    }
}
