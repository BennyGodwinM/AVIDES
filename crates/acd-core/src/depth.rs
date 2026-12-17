//! Report-only "depth" modules gathered for the reports: loads (V-n), structures, subsystems,
//! propulsion installation, environment and aeroelastics. Each part is present only when the
//! project has its table, and none of them affects sizing. A table that cannot be evaluated
//! contributes a line to `errors` instead of failing the report.

use crate::atmosphere::G0;
use crate::project::Project;
use crate::solve::Solution;
use crate::units::{Dim, UnitSystem};
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Depth {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loads: Option<crate::loads::VnDiagram>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structures: Option<crate::structures::StructuresResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subsystems: Option<crate::subsystems::SubsystemsReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installation: Option<crate::propulsion_install::Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<crate::environment::EnvironmentReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aeroelastics: Option<crate::aeroelastics::AeroelasticsResult>,
    /// Tables present in the project that could not be evaluated, with the reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

impl Depth {
    pub fn is_empty(&self) -> bool {
        self.loads.is_none()
            && self.structures.is_none()
            && self.subsystems.is_none()
            && self.installation.is_none()
            && self.environment.is_none()
            && self.aeroelastics.is_none()
            && self.errors.is_empty()
    }
}

/// Evaluate every depth module whose table the project has. `None` when it has none of them.
pub fn analyse(p: &Project, sol: &Solution) -> Option<Depth> {
    if p.loads.is_none()
        && p.structures.is_none()
        && p.subsystems.is_none()
        && p.installation.is_none()
        && p.environment.is_none()
        && p.aeroelastics.is_none()
    {
        return None;
    }
    let mut out = Depth::default();
    let Some(d) = sol.design.as_ref() else {
        out.errors.push(
            "No feasible design point: loads, structures and related first looks skipped.".into(),
        );
        return Some(out);
    };
    let w_n = d.sized.w0 * G0;
    let vn = p
        .loads
        .as_ref()
        .map(|l| l.vn(w_n, d.wing_area, p.aero.cl_max_clean, 0.8));
    let mut n_loads = None;
    let mut vd_loads = None;
    match vn {
        Some(Ok(v)) => {
            n_loads = Some(v.n_limit_pos);
            vd_loads = Some(v.vd);
            out.loads = Some(v);
        }
        Some(Err(e)) => out.errors.push(format!("[loads]: {e}")),
        None => {}
    }
    if let Some(s) = &p.structures {
        match s.size(d.sized.w0, d.wing_area, n_loads) {
            Ok(r) => out.structures = Some(r),
            Err(e) => out.errors.push(format!("[structures]: {e}")),
        }
    }
    if let Some(a) = &p.aeroelastics {
        match a.evaluate(d.sized.w0, d.wing_area, vd_loads) {
            Ok(r) => out.aeroelastics = Some(r),
            Err(e) => out.errors.push(format!("[aeroelastics]: {e}")),
        }
    }
    if let Some(ss) = &p.subsystems {
        let sizing = crate::subsystems::Sizing {
            w0_kg: Some(d.sized.w0),
            fuel_kg: Some(d.sized.fuel),
        };
        match ss.report(sizing) {
            Ok(r) => out.subsystems = Some(r),
            Err(e) => out.errors.push(format!("[subsystems]: {e}")),
        }
    }
    if p.installation.is_some() {
        match crate::propulsion_install::analyze(p, sol) {
            Ok(r) => out.installation = Some(r),
            Err(e) => out.errors.push(format!("[installation]: {e}")),
        }
    }
    if let Some(inp) = &p.environment {
        let facts = crate::environment::DesignFacts {
            mission: &p.mission,
            w0_kg: d.sized.w0,
            payload_kg: d.sized.payload,
            end_fraction: d.sized.mission.end_fraction,
            installed: d.installed,
            propulsion: &p.propulsion,
        };
        match crate::environment::evaluate(inp, &facts) {
            Ok(r) => out.environment = Some(r),
            Err(e) => out.errors.push(format!("[environment]: {e}")),
        }
    }
    Some(out)
}

/// A titled table of strings that every report format renders the same way.
#[derive(Clone, Debug)]
pub struct DepthTable {
    pub title: String,
    /// Empty for a two-column item/value list without a header row.
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub notes: Vec<String>,
}

impl DepthTable {
    fn kv(title: &str, rows: Vec<(String, String)>, notes: &[String]) -> Self {
        DepthTable {
            title: title.into(),
            header: Vec::new(),
            rows: rows.into_iter().map(|(k, v)| vec![k, v]).collect(),
            notes: notes.to_vec(),
        }
    }
    fn grid<S: AsRef<str>>(title: &str, header: &[S], rows: Vec<Vec<String>>) -> Self {
        DepthTable {
            title: title.into(),
            header: header.iter().map(|s| s.as_ref().to_string()).collect(),
            rows,
            notes: Vec::new(),
        }
    }
}

fn r(k: &str, v: String) -> (String, String) {
    (k.to_string(), v)
}

/// `value unit` in the display units, `prec` decimals.
fn q(u: UnitSystem, dim: Dim, si: f64, prec: usize) -> String {
    format!("{:.prec$} {}", u.show(dim, si).0, u.ascii(dim))
}

/// A thickness given in mm: mm in SI, inches in Imperial.
fn mm(u: UnitSystem, mm: f64, prec: usize) -> String {
    match u {
        UnitSystem::Si => format!("{mm:.prec$} mm"),
        UnitSystem::Imperial => format!("{:.prec$} in", mm / 25.4),
    }
}

/// Number only, in the display units.
fn n(u: UnitSystem, dim: Dim, si: f64, prec: usize) -> String {
    format!("{:.prec$}", u.show(dim, si).0)
}

/// Unit label.
fn l(u: UnitSystem, dim: Dim) -> &'static str {
    u.ascii(dim)
}

impl Depth {
    /// (title, worksheet name, tables) in report order, with the tables of each: loads, structures, subsystems,
    /// installation, environment, aeroelastics.
    pub fn groups(&self) -> Vec<(&'static str, &'static str, Vec<DepthTable>)> {
        self.groups_in(UnitSystem::Si)
    }

    /// As [`Depth::groups`], with lengths, masses, forces, speeds and areas in the display
    /// units. Electrical, thermal, hydraulic and acoustic quantities (W, VA, K, L/min, dB) and
    /// the per-kilometre emission indices keep their conventional units in both systems.
    pub fn groups_in(&self, u: UnitSystem) -> Vec<(&'static str, &'static str, Vec<DepthTable>)> {
        let mut g = Vec::new();
        if let Some(v) = &self.loads {
            g.push(("Flight loads (V-n diagram)", "Loads", loads_tables(v, u)));
        }
        if let Some(s) = &self.structures {
            g.push((
                "Structures (wing box and fuselage shell)",
                "Structures",
                structures_tables(s, u),
            ));
        }
        if let Some(s) = &self.subsystems {
            g.push(("Subsystems", "Subsystems", subsystems_tables(s, u)));
        }
        if let Some(i) = &self.installation {
            g.push((
                "Propulsion installation",
                "Installation",
                install_tables(i, u),
            ));
        }
        if let Some(e) = &self.environment {
            g.push((
                "Environment (noise and emissions)",
                "Environment",
                env_tables(e, u),
            ));
        }
        if let Some(a) = &self.aeroelastics {
            g.push((
                "Aeroelastics (first look)",
                "Aeroelastics",
                aeroelastics_tables(a, u),
            ));
        }
        g
    }
}

fn loads_tables(v: &crate::loads::VnDiagram, u: UnitSystem) -> Vec<DepthTable> {
    vec![DepthTable::kv(
        "Design loads and speeds",
        vec![
            r("Weight", q(u, Dim::Weight, v.weight_n, 0)),
            r("Wing loading", q(u, Dim::WingLoading, v.wing_loading, 0)),
            r(
                "Design limit load factors",
                format!("{:+.2} / {:+.2}", v.n_max, v.n_min),
            ),
            r(
                "Stall speed, positive / negative",
                format!(
                    "{} / {} {} EAS",
                    n(u, Dim::Speed, v.vs1, 1),
                    n(u, Dim::Speed, v.vs_neg, 1),
                    l(u, Dim::Speed)
                ),
            ),
            r(
                "VA (maneuver)",
                format!("{} EAS", q(u, Dim::Speed, v.va, 1)),
            ),
            r(
                "VB (rough air)",
                format!("{} EAS", q(u, Dim::Speed, v.vb, 1)),
            ),
            r("VC (cruise)", format!("{} EAS", q(u, Dim::Speed, v.vc, 1))),
            r("VD (dive)", format!("{} EAS", q(u, Dim::Speed, v.vd, 1))),
            r(
                "Gust alleviation factor Kg / mass ratio",
                format!("{:.3} / {:.2}", v.kg, v.mass_ratio),
            ),
            r(
                "Gust dn at VB / VC / VD",
                format!(
                    "{:.2} / {:.2} / {:.2}",
                    v.dn_gust[0], v.dn_gust[1], v.dn_gust[2]
                ),
            ),
            r(
                "Limit load factor, positive",
                format!("{:+.2} g ({})", v.n_limit_pos, v.positive_driver),
            ),
            r(
                "Limit load factor, negative",
                format!("{:+.2} g ({})", v.n_limit_neg, v.negative_driver),
            ),
            r(
                "Ultimate load factor",
                format!("{:+.2} / {:+.2} g", v.n_ultimate_pos, v.n_ultimate_neg),
            ),
        ],
        &v.notes,
    )]
}

fn structures_tables(s: &crate::structures::StructuresResult, u: UnitSystem) -> Vec<DepthTable> {
    let w = &s.wing;
    let mut rows = vec![
        r("Limit load factor", format!("{:.2}", w.n_limit)),
        r("Span", q(u, Dim::Length, w.span_m, 2)),
        r("Root chord", q(u, Dim::Length, w.root_chord_m, 2)),
        r(
            "Root bending moment (limit)",
            q(u, Dim::MomentNm, w.root_moment_limit_nm, 0),
        ),
        r(
            "Root cap area, each cap",
            q(u, Dim::SmallArea, w.root_cap_area_m2, 1),
        ),
        r(
            "Bending material",
            q(u, Dim::Mass, w.bending_material_kg, 1),
        ),
        r("Wing box", q(u, Dim::Mass, w.box_kg, 1)),
    ];
    if let Some(f) = &s.fuselage {
        rows.push(r(
            "Fuselage shell thickness, bending",
            mm(u, f.t_bending_mm, 2),
        ));
        rows.push(r(
            "Fuselage shell thickness, pressure",
            mm(u, f.t_pressure_mm, 2),
        ));
        rows.push(r(
            "Fuselage shell thickness used",
            format!("{} ({})", mm(u, f.t_used_mm, 2), f.governs),
        ));
        rows.push(r("Fuselage shell", q(u, Dim::Mass, f.shell_kg, 1)));
    }
    rows.push(r(
        "Structural weight (box + shell)",
        q(u, Dim::Mass, s.total_kg, 1),
    ));
    let mut out = vec![DepthTable::kv("Structural sizing", rows, &s.notes)];
    if !w.stations.is_empty() {
        out.push(DepthTable::grid(
            "Wing stations",
            &[
                format!("y ({})", l(u, Dim::Length)),
                format!("Chord ({})", l(u, Dim::Length)),
                format!("Shear ({})", l(u, Dim::Weight)),
                format!("Moment ({})", l(u, Dim::MomentNm)),
                format!("Cap area ({})", l(u, Dim::SmallArea)),
                "Governs".to_string(),
            ],
            w.stations
                .iter()
                .map(|t| {
                    vec![
                        n(u, Dim::Length, t.y, 2),
                        n(u, Dim::Length, t.chord, 2),
                        n(u, Dim::Weight, t.shear_n, 0),
                        n(u, Dim::MomentNm, t.moment_nm, 0),
                        n(u, Dim::SmallArea, t.cap_area_m2, 1),
                        if t.yield_governs { "yield" } else { "ultimate" }.to_string(),
                    ]
                })
                .collect(),
        ));
    }
    out
}

fn weights_rows(w: &[(String, f64)], u: UnitSystem) -> Vec<Vec<String>> {
    w.iter()
        .map(|(k, v)| vec![k.clone(), n(u, Dim::Mass, *v, 1)])
        .collect()
}

/// Header of the two-column weight-estimate tables.
fn weight_head(u: UnitSystem) -> [String; 2] {
    [
        "Method".to_string(),
        format!("Weight ({})", l(u, Dim::Mass)),
    ]
}

fn subsystems_tables(s: &crate::subsystems::SubsystemsReport, u: UnitSystem) -> Vec<DepthTable> {
    let mut out = Vec::new();
    if let Some(f) = &s.fuel {
        out.push(DepthTable::kv(
            "Fuel system",
            vec![
                r(
                    "Fuel",
                    format!(
                        "{} at {} = {}",
                        q(u, Dim::Mass, f.fuel_kg, 1),
                        q(u, Dim::Density, f.density_kg_m3, 0),
                        q(u, Dim::Volume, f.fuel_volume_m3, 3)
                    ),
                ),
                r(
                    "Trapped / burnable",
                    format!(
                        "{} / {}",
                        n(u, Dim::Mass, f.trapped_kg, 1),
                        q(u, Dim::Mass, f.burnable_kg, 1)
                    ),
                ),
                r(
                    "Usable volume required (with expansion)",
                    q(u, Dim::Volume, f.required_usable_m3, 3),
                ),
                r(
                    "Usable volume available",
                    q(u, Dim::Volume, f.available_usable_m3, 3),
                ),
                r("Volume margin", format!("{:.2}", f.volume_margin)),
                r(
                    "Fuel CG range",
                    format!(
                        "{} to {}",
                        n(u, Dim::Length, f.cg_min_m, 3),
                        q(u, Dim::Length, f.cg_max_m, 3)
                    ),
                ),
            ],
            &f.notes,
        ));
        if !f.tanks.is_empty() {
            out.push(DepthTable::grid(
                "Fuel tanks",
                &[
                    "Tank".to_string(),
                    format!("Volume ({})", l(u, Dim::Volume)),
                    "Usable".to_string(),
                    format!("Capacity ({})", l(u, Dim::Mass)),
                    format!("x_cg ({})", l(u, Dim::Length)),
                    "Burn group".to_string(),
                ],
                f.tanks
                    .iter()
                    .map(|t| {
                        vec![
                            t.name.clone(),
                            n(u, Dim::Volume, t.volume_m3, 3),
                            format!("{:.0}%", t.usable_fraction * 100.0),
                            n(u, Dim::Mass, t.capacity_kg, 1),
                            n(u, Dim::Length, t.x_cg_m, 3),
                            t.burn_group.to_string(),
                        ]
                    })
                    .collect(),
            ));
        }
        if !f.weights.is_empty() {
            out.push(DepthTable::grid(
                "Fuel system weight estimates",
                &weight_head(u),
                weights_rows(&f.weights, u),
            ));
        }
    }
    if let Some(e) = &s.electrical {
        out.push(DepthTable::kv(
            "Electrical system",
            vec![
                r(
                    "Peak load",
                    format!("{:.1} VA ({})", e.peak_va, e.peak_phase.label()),
                ),
                r("Essential load", format!("{:.1} VA", e.essential_va)),
                r(
                    "Generator rating after derating",
                    format!("{:.1} kVA", e.unit_kva),
                ),
                r(
                    "Generators for peak / installed",
                    format!("{} / {}", e.generators_for_peak, e.generators_installed),
                ),
                r("Installed capacity", format!("{:.1} kVA", e.installed_kva)),
                r(
                    "One generator carries essential load",
                    if e.one_generator_carries_essential {
                        "yes"
                    } else {
                        "no"
                    }
                    .into(),
                ),
                r(
                    "Battery",
                    format!(
                        "{:.0} Wh, {}",
                        e.battery_wh,
                        q(u, Dim::Mass, e.battery_kg, 1)
                    ),
                ),
            ],
            &e.notes,
        ));
        if !e.weights.is_empty() {
            out.push(DepthTable::grid(
                "Electrical weight estimates",
                &weight_head(u),
                weights_rows(&e.weights, u),
            ));
        }
    }
    if let Some(h) = &s.hydraulics {
        out.push(DepthTable::kv(
            "Hydraulic system",
            vec![
                r(
                    "Peak flow",
                    format!("{:.1} L/min ({})", h.peak_flow_l_min, h.peak_phase.label()),
                ),
                r("Pump flow, each", format!("{:.1} L/min", h.pump_flow_l_min)),
                r(
                    "Hydraulic power at peak",
                    format!("{:.2} kW", h.hydraulic_kw),
                ),
                r(
                    "Shaft power",
                    format!("{:.2} kW ({:.2} hp)", h.shaft_kw, h.shaft_hp),
                ),
                r(
                    "Pump shaft power, each",
                    format!("{:.2} kW", h.pump_shaft_kw_each),
                ),
            ],
            &h.notes,
        ));
        if !h.weights.is_empty() {
            out.push(DepthTable::grid(
                "Hydraulic weight estimates",
                &weight_head(u),
                weights_rows(&h.weights, u),
            ));
        }
    }
    if let Some(t) = &s.thermal {
        let mut rows = vec![
            r("Heat to reject", format!("{:.0} W", t.heat_w)),
            r(
                "Air static / total temperature",
                format!("{:.1} / {:.1} K", t.air_static_k, t.air_total_k),
            ),
            r("Coolant temperature", format!("{:.1} K", t.coolant_k)),
            r(
                "Air mass flow",
                q(u, Dim::MassFlow, t.air_mass_flow_kg_s, 3),
            ),
            r("Heat exchanger UA", format!("{:.1} W/K", t.ua_w_k)),
            r("Face area", q(u, Dim::Area, t.face_area_m2, 4)),
            r(
                "Cooling drag",
                format!(
                    "{} ({:.0} W)",
                    q(u, Dim::Weight, t.cooling_drag_n, 1),
                    t.cooling_drag_power_w
                ),
            ),
            r("Fan power without ram", format!("{:.0} W", t.fan_power_w)),
        ];
        if let Some(a) = t.capture_area_m2 {
            rows.push(r("Inlet capture area", q(u, Dim::Area, a, 4)));
        }
        if let (Some(k), Some(s)) = (t.pack_rise_k, t.pack_time_to_limit_s) {
            rows.push(r(
                "Pack heat-up over the leg / time to limit",
                format!("{k:.1} K / {s:.0} s"),
            ));
        }
        out.push(DepthTable::kv("Thermal management", rows, &t.notes));
        if !t.sources.is_empty() {
            out.push(DepthTable::grid(
                "Heat sources",
                &["Source", "Heat (W)"],
                t.sources
                    .iter()
                    .map(|(k, v)| vec![k.clone(), format!("{v:.0}")])
                    .collect(),
            ));
        }
    }
    out
}

fn install_tables(i: &crate::propulsion_install::Report, u: UnitSystem) -> Vec<DepthTable> {
    let mut out = vec![DepthTable::grid(
        "Installed thrust by condition",
        &[
            "Condition".to_string(),
            format!("Alt ({})", l(u, Dim::Length)),
            "Mach".to_string(),
            "Recovery".to_string(),
            "Installed / uninstalled".to_string(),
            format!("Installed ({})", l(u, Dim::Force)),
            format!("Nozzle drag ({})", l(u, Dim::Weight)),
            "SFC ratio".to_string(),
        ],
        i.conditions
            .iter()
            .map(|c| {
                vec![
                    c.name.clone(),
                    n(u, Dim::Length, c.altitude_m, 0),
                    format!("{:.2}", c.mach),
                    format!("{:.3}", c.recovery),
                    format!("{:.3}", c.installed_fraction),
                    n(u, Dim::Force, c.installed_thrust_n, 2),
                    n(u, Dim::Weight, c.nozzle_drag_n, 0),
                    format!("{:.3}", c.sfc_ratio),
                ]
            })
            .collect(),
    )];
    out[0].notes = i.notes.clone();
    let mut rows = vec![
        r("Engines", format!("{:.0}", i.engines)),
        r(
            "Sea-level static thrust per engine",
            q(u, Dim::Force, i.thrust_per_engine_n, 2),
        ),
    ];
    if let Some(e) = &i.rubber {
        rows.push(r("Rubber engine", e.name.clone()));
        rows.push(r("Scale factor", format!("{:.3}", e.scale_factor)));
        rows.push(r(
            "Engine mass / length / diameter",
            format!(
                "{} / {} / {}",
                q(u, Dim::Mass, e.mass_kg, 0),
                q(u, Dim::Length, e.length_m, 2),
                q(u, Dim::Length, e.diameter_m, 2)
            ),
        ));
        rows.push(r("SFC", q(u, Dim::SfcMass, e.sfc_mg_per_ns, 2)));
        rows.push(r(
            "Mass flow / thrust-to-weight",
            format!(
                "{} / {:.2}",
                q(u, Dim::MassFlow, e.mass_flow_kg_s, 1),
                e.thrust_to_weight
            ),
        ));
    }
    if let Some(n) = &i.inlet {
        rows.push(r(
            "Inlet design point",
            format!(
                "Mach {:.2} at {}",
                n.design_mach,
                q(u, Dim::Length, n.design_altitude_m, 0)
            ),
        ));
        rows.push(r(
            "Total mass flow",
            q(u, Dim::MassFlow, n.total_mass_flow_kg_s, 1),
        ));
        rows.push(r(
            "Capture area / diameter",
            format!(
                "{} / {}",
                q(u, Dim::Area, n.capture_area_m2, 3),
                q(u, Dim::Length, n.capture_diameter_m, 3)
            ),
        ));
        rows.push(r("Face area", q(u, Dim::Area, n.face_area_m2, 3)));
        rows.push(r(
            "Nozzle exit area / diameter",
            format!(
                "{} / {}",
                q(u, Dim::Area, n.nozzle_exit_area_m2, 3),
                q(u, Dim::Length, n.nozzle_exit_diameter_m, 3)
            ),
        ));
    }
    out.insert(0, DepthTable::kv("Engines and inlet", rows, &[]));
    out
}

fn env_tables(e: &crate::environment::EnvironmentReport, u: UnitSystem) -> Vec<DepthTable> {
    let m = &e.emissions;
    let opt = |v: Option<f64>| v.map_or("-".to_string(), |x| format!("{x:.3}"));
    let mut rows = vec![
        r("Fuel burned", q(u, Dim::Mass, m.fuel_burned_kg, 1)),
        r("CO2", q(u, Dim::Mass, m.co2_kg, 1)),
        r("Range", q(u, Dim::Range, m.range_m, 0)),
        r("Payload", q(u, Dim::Mass, m.payload_kg, 0)),
        // Per-distance indices stay in kg per km and kg per tonne-km (the emission-reporting convention).
        r("Fuel per km", format!("{:.3} kg/km", m.fuel_kg_per_km)),
        r(
            "Fuel per tonne-km",
            format!("{} kg", opt(m.fuel_kg_per_tonne_km)),
        ),
        r(
            "CO2 per tonne-km",
            format!("{} kg", opt(m.co2_kg_per_tonne_km)),
        ),
        r("LTO cycle NOx", q(u, Dim::Mass, e.lto_nox_kg, 3)),
    ];
    if let Some(j) = &e.jet_noise {
        rows.push(r("Jet exit Mach", format!("{:.2}", j.exit_mach)));
        rows.push(r(
            "Jet acoustic power level",
            format!("{:.1} dB", j.power_level_db),
        ));
        rows.push(r("Peak frequency", format!("{:.0} Hz", j.peak_freq_hz)));
        rows.push(r(
            "Sound pressure level at observer",
            format!("{:.1} dB ({:.1} dBA)", j.spl_db, j.dba),
        ));
    }
    let mut out = vec![DepthTable::kv("Emissions and noise", rows, &e.notes)];
    if !e.lto.is_empty() {
        out.push(DepthTable::grid(
            "LTO cycle",
            &[
                "Mode".to_string(),
                "Minutes".to_string(),
                format!("Fuel flow ({})", l(u, Dim::MassFlow)),
                format!("Fuel ({})", l(u, Dim::Mass)),
                "EI NOx (g/kg)".to_string(),
                format!("NOx ({})", l(u, Dim::Mass)),
            ],
            e.lto
                .iter()
                .map(|l| {
                    vec![
                        l.mode.clone(),
                        format!("{:.1}", l.minutes),
                        n(u, Dim::MassFlow, l.fuel_flow_kg_s, 3),
                        n(u, Dim::Mass, l.fuel_kg, 1),
                        format!("{:.1}", l.ei_nox_g_per_kg),
                        n(u, Dim::Mass, l.nox_kg, 3),
                    ]
                })
                .collect(),
        ));
    }
    out
}

fn aeroelastics_tables(
    a: &crate::aeroelastics::AeroelasticsResult,
    u: UnitSystem,
) -> Vec<DepthTable> {
    let mut rows = vec![
        r("Span", q(u, Dim::Length, a.span_m, 2)),
        r(
            "Root / tip chord",
            format!(
                "{} / {}",
                n(u, Dim::Length, a.root_chord_m, 2),
                q(u, Dim::Length, a.tip_chord_m, 2)
            ),
        ),
        r("VD", format!("{} EAS", q(u, Dim::Speed, a.vd_eas_ms, 1))),
        r(
            "Required margin speed",
            format!("{} EAS", q(u, Dim::Speed, a.required_eas_ms, 1)),
        ),
    ];
    if let Some(x) = a.frequency_ratio_bending_to_torsion {
        rows.push(r("Bending / torsion frequency ratio", format!("{x:.2}")));
    }
    if let Some(d) = &a.divergence {
        rows.push(r(
            "Divergence dynamic pressure",
            q(u, Dim::Pressure, d.q_divergence_pa, 0),
        ));
        rows.push(r(
            "Divergence speed",
            format!(
                "{} EAS = {:.2} x VD",
                q(u, Dim::Speed, d.v_divergence_eas_ms, 1),
                d.ratio_to_vd
            ),
        ));
        rows.push(r(
            "Divergence requirement",
            if d.meets_requirement {
                "met"
            } else {
                "BELOW requirement"
            }
            .into(),
        ));
    }
    if let Some(f) = &a.flutter {
        rows.push(r(
            "Root semichord",
            q(u, Dim::Length, f.root_semichord_m, 3),
        ));
        rows.push(r(
            "Mass ratio at sea level",
            format!("{:.1}", f.mass_ratio_at_sea_level),
        ));
        rows.push(r(
            "Flutter speed index required",
            format!("{:.3}", f.fsi_required),
        ));
        if let (Some(g), Some(v), Some(x), Some(ok)) = (
            f.fsi_given,
            f.v_flutter_eas_ms,
            f.ratio_to_vd,
            f.meets_requirement,
        ) {
            rows.push(r("Flutter speed index given", format!("{g:.3}")));
            rows.push(r(
                "Flutter speed",
                format!("{} EAS = {x:.2} x VD", q(u, Dim::Speed, v, 1)),
            ));
            rows.push(r(
                "Flutter requirement",
                if ok { "met" } else { "BELOW requirement" }.into(),
            ));
        }
    }
    vec![DepthTable::kv(
        "Divergence and flutter margins",
        rows,
        &a.notes,
    )]
}
