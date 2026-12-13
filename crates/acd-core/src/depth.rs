//! Report-only "depth" modules gathered for the reports: loads (V-n), structures, subsystems,
//! propulsion installation, environment and aeroelastics. Each part is present only when the
//! project has its table, and none of them affects sizing. A table that cannot be evaluated
//! contributes a line to `errors` instead of failing the report.

use crate::atmosphere::G0;
use crate::project::Project;
use crate::solve::Solution;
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
    fn grid(title: &str, header: &[&str], rows: Vec<Vec<String>>) -> Self {
        DepthTable {
            title: title.into(),
            header: header.iter().map(|s| s.to_string()).collect(),
            rows,
            notes: Vec::new(),
        }
    }
}

fn r(k: &str, v: String) -> (String, String) {
    (k.to_string(), v)
}

impl Depth {
    /// (title, worksheet name, tables) in report order, with the tables of each: loads, structures, subsystems,
    /// installation, environment, aeroelastics.
    pub fn groups(&self) -> Vec<(&'static str, &'static str, Vec<DepthTable>)> {
        let mut g = Vec::new();
        if let Some(v) = &self.loads {
            g.push(("Flight loads (V-n diagram)", "Loads", loads_tables(v)));
        }
        if let Some(s) = &self.structures {
            g.push((
                "Structures (wing box and fuselage shell)",
                "Structures",
                structures_tables(s),
            ));
        }
        if let Some(s) = &self.subsystems {
            g.push(("Subsystems", "Subsystems", subsystems_tables(s)));
        }
        if let Some(i) = &self.installation {
            g.push(("Propulsion installation", "Installation", install_tables(i)));
        }
        if let Some(e) = &self.environment {
            g.push((
                "Environment (noise and emissions)",
                "Environment",
                env_tables(e),
            ));
        }
        if let Some(a) = &self.aeroelastics {
            g.push((
                "Aeroelastics (first look)",
                "Aeroelastics",
                aeroelastics_tables(a),
            ));
        }
        g
    }
}

fn loads_tables(v: &crate::loads::VnDiagram) -> Vec<DepthTable> {
    vec![DepthTable::kv(
        "Design loads and speeds",
        vec![
            r("Weight", format!("{:.0} N", v.weight_n)),
            r("Wing loading", format!("{:.0} N/m2", v.wing_loading)),
            r(
                "Design limit load factors",
                format!("{:+.2} / {:+.2}", v.n_max, v.n_min),
            ),
            r(
                "Stall speed, positive / negative",
                format!("{:.1} / {:.1} m/s EAS", v.vs1, v.vs_neg),
            ),
            r("VA (maneuver)", format!("{:.1} m/s EAS", v.va)),
            r("VB (rough air)", format!("{:.1} m/s EAS", v.vb)),
            r("VC (cruise)", format!("{:.1} m/s EAS", v.vc)),
            r("VD (dive)", format!("{:.1} m/s EAS", v.vd)),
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

fn structures_tables(s: &crate::structures::StructuresResult) -> Vec<DepthTable> {
    let w = &s.wing;
    let mut rows = vec![
        r("Limit load factor", format!("{:.2}", w.n_limit)),
        r("Span", format!("{:.2} m", w.span_m)),
        r("Root chord", format!("{:.2} m", w.root_chord_m)),
        r(
            "Root bending moment (limit)",
            format!("{:.0} N m", w.root_moment_limit_nm),
        ),
        r(
            "Root cap area, each cap",
            format!("{:.1} cm2", w.root_cap_area_m2 * 1.0e4),
        ),
        r(
            "Bending material",
            format!("{:.1} kg", w.bending_material_kg),
        ),
        r("Wing box", format!("{:.1} kg", w.box_kg)),
    ];
    if let Some(f) = &s.fuselage {
        rows.push(r(
            "Fuselage shell thickness, bending",
            format!("{:.2} mm", f.t_bending_mm),
        ));
        rows.push(r(
            "Fuselage shell thickness, pressure",
            format!("{:.2} mm", f.t_pressure_mm),
        ));
        rows.push(r(
            "Fuselage shell thickness used",
            format!("{:.2} mm ({})", f.t_used_mm, f.governs),
        ));
        rows.push(r("Fuselage shell", format!("{:.1} kg", f.shell_kg)));
    }
    rows.push(r(
        "Structural weight (box + shell)",
        format!("{:.1} kg", s.total_kg),
    ));
    let mut out = vec![DepthTable::kv("Structural sizing", rows, &s.notes)];
    if !w.stations.is_empty() {
        out.push(DepthTable::grid(
            "Wing stations",
            &[
                "y (m)",
                "Chord (m)",
                "Shear (N)",
                "Moment (N m)",
                "Cap area (cm2)",
                "Governs",
            ],
            w.stations
                .iter()
                .map(|t| {
                    vec![
                        format!("{:.2}", t.y),
                        format!("{:.2}", t.chord),
                        format!("{:.0}", t.shear_n),
                        format!("{:.0}", t.moment_nm),
                        format!("{:.1}", t.cap_area_m2 * 1.0e4),
                        if t.yield_governs { "yield" } else { "ultimate" }.to_string(),
                    ]
                })
                .collect(),
        ));
    }
    out
}

fn weights_rows(w: &[(String, f64)]) -> Vec<Vec<String>> {
    w.iter()
        .map(|(k, v)| vec![k.clone(), format!("{v:.1}")])
        .collect()
}

fn subsystems_tables(s: &crate::subsystems::SubsystemsReport) -> Vec<DepthTable> {
    let mut out = Vec::new();
    if let Some(f) = &s.fuel {
        out.push(DepthTable::kv(
            "Fuel system",
            vec![
                r(
                    "Fuel",
                    format!(
                        "{:.1} kg at {:.0} kg/m3 = {:.3} m3",
                        f.fuel_kg, f.density_kg_m3, f.fuel_volume_m3
                    ),
                ),
                r(
                    "Trapped / burnable",
                    format!("{:.1} / {:.1} kg", f.trapped_kg, f.burnable_kg),
                ),
                r(
                    "Usable volume required (with expansion)",
                    format!("{:.3} m3", f.required_usable_m3),
                ),
                r(
                    "Usable volume available",
                    format!("{:.3} m3", f.available_usable_m3),
                ),
                r("Volume margin", format!("{:.2}", f.volume_margin)),
                r(
                    "Fuel CG range",
                    format!("{:.3} to {:.3} m", f.cg_min_m, f.cg_max_m),
                ),
            ],
            &f.notes,
        ));
        if !f.tanks.is_empty() {
            out.push(DepthTable::grid(
                "Fuel tanks",
                &[
                    "Tank",
                    "Volume (m3)",
                    "Usable",
                    "Capacity (kg)",
                    "x_cg (m)",
                    "Burn group",
                ],
                f.tanks
                    .iter()
                    .map(|t| {
                        vec![
                            t.name.clone(),
                            format!("{:.3}", t.volume_m3),
                            format!("{:.0}%", t.usable_fraction * 100.0),
                            format!("{:.1}", t.capacity_kg),
                            format!("{:.3}", t.x_cg_m),
                            t.burn_group.to_string(),
                        ]
                    })
                    .collect(),
            ));
        }
        if !f.weights.is_empty() {
            out.push(DepthTable::grid(
                "Fuel system weight estimates",
                &["Method", "Weight (kg)"],
                weights_rows(&f.weights),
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
                    format!("{:.0} Wh, {:.1} kg", e.battery_wh, e.battery_kg),
                ),
            ],
            &e.notes,
        ));
        if !e.weights.is_empty() {
            out.push(DepthTable::grid(
                "Electrical weight estimates",
                &["Method", "Weight (kg)"],
                weights_rows(&e.weights),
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
                &["Method", "Weight (kg)"],
                weights_rows(&h.weights),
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
            r("Air mass flow", format!("{:.3} kg/s", t.air_mass_flow_kg_s)),
            r("Heat exchanger UA", format!("{:.1} W/K", t.ua_w_k)),
            r("Face area", format!("{:.4} m2", t.face_area_m2)),
            r(
                "Cooling drag",
                format!(
                    "{:.1} N ({:.0} W)",
                    t.cooling_drag_n, t.cooling_drag_power_w
                ),
            ),
            r("Fan power without ram", format!("{:.0} W", t.fan_power_w)),
        ];
        if let Some(a) = t.capture_area_m2 {
            rows.push(r("Inlet capture area", format!("{a:.4} m2")));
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

fn install_tables(i: &crate::propulsion_install::Report) -> Vec<DepthTable> {
    let mut out = vec![DepthTable::grid(
        "Installed thrust by condition",
        &[
            "Condition",
            "Alt (m)",
            "Mach",
            "Recovery",
            "Installed / uninstalled",
            "Installed (kN)",
            "Nozzle drag (N)",
            "SFC ratio",
        ],
        i.conditions
            .iter()
            .map(|c| {
                vec![
                    c.name.clone(),
                    format!("{:.0}", c.altitude_m),
                    format!("{:.2}", c.mach),
                    format!("{:.3}", c.recovery),
                    format!("{:.3}", c.installed_fraction),
                    format!("{:.2}", c.installed_thrust_n / 1000.0),
                    format!("{:.0}", c.nozzle_drag_n),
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
            format!("{:.2} kN", i.thrust_per_engine_n / 1000.0),
        ),
    ];
    if let Some(e) = &i.rubber {
        rows.push(r("Rubber engine", e.name.clone()));
        rows.push(r("Scale factor", format!("{:.3}", e.scale_factor)));
        rows.push(r(
            "Engine mass / length / diameter",
            format!(
                "{:.0} kg / {:.2} m / {:.2} m",
                e.mass_kg, e.length_m, e.diameter_m
            ),
        ));
        rows.push(r("SFC", format!("{:.2} mg/(N s)", e.sfc_mg_per_ns)));
        rows.push(r(
            "Mass flow / thrust-to-weight",
            format!("{:.1} kg/s / {:.2}", e.mass_flow_kg_s, e.thrust_to_weight),
        ));
    }
    if let Some(n) = &i.inlet {
        rows.push(r(
            "Inlet design point",
            format!("Mach {:.2} at {:.0} m", n.design_mach, n.design_altitude_m),
        ));
        rows.push(r(
            "Total mass flow",
            format!("{:.1} kg/s", n.total_mass_flow_kg_s),
        ));
        rows.push(r(
            "Capture area / diameter",
            format!(
                "{:.3} m2 / {:.3} m",
                n.capture_area_m2, n.capture_diameter_m
            ),
        ));
        rows.push(r("Face area", format!("{:.3} m2", n.face_area_m2)));
        rows.push(r(
            "Nozzle exit area / diameter",
            format!(
                "{:.3} m2 / {:.3} m",
                n.nozzle_exit_area_m2, n.nozzle_exit_diameter_m
            ),
        ));
    }
    out.insert(0, DepthTable::kv("Engines and inlet", rows, &[]));
    out
}

fn env_tables(e: &crate::environment::EnvironmentReport) -> Vec<DepthTable> {
    let m = &e.emissions;
    let opt = |v: Option<f64>| v.map_or("-".to_string(), |x| format!("{x:.3}"));
    let mut rows = vec![
        r("Fuel burned", format!("{:.1} kg", m.fuel_burned_kg)),
        r("CO2", format!("{:.1} kg", m.co2_kg)),
        r("Range", format!("{:.0} km", m.range_m / 1000.0)),
        r("Payload", format!("{:.0} kg", m.payload_kg)),
        r("Fuel per km", format!("{:.3} kg/km", m.fuel_kg_per_km)),
        r(
            "Fuel per tonne-km",
            format!("{} kg", opt(m.fuel_kg_per_tonne_km)),
        ),
        r(
            "CO2 per tonne-km",
            format!("{} kg", opt(m.co2_kg_per_tonne_km)),
        ),
        r("LTO cycle NOx", format!("{:.3} kg", e.lto_nox_kg)),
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
                "Mode",
                "Minutes",
                "Fuel flow (kg/s)",
                "Fuel (kg)",
                "EI NOx (g/kg)",
                "NOx (kg)",
            ],
            e.lto
                .iter()
                .map(|l| {
                    vec![
                        l.mode.clone(),
                        format!("{:.1}", l.minutes),
                        format!("{:.3}", l.fuel_flow_kg_s),
                        format!("{:.1}", l.fuel_kg),
                        format!("{:.1}", l.ei_nox_g_per_kg),
                        format!("{:.3}", l.nox_kg),
                    ]
                })
                .collect(),
        ));
    }
    out
}

fn aeroelastics_tables(a: &crate::aeroelastics::AeroelasticsResult) -> Vec<DepthTable> {
    let mut rows = vec![
        r("Span", format!("{:.2} m", a.span_m)),
        r(
            "Root / tip chord",
            format!("{:.2} / {:.2} m", a.root_chord_m, a.tip_chord_m),
        ),
        r("VD", format!("{:.1} m/s EAS", a.vd_eas_ms)),
        r(
            "Required margin speed",
            format!("{:.1} m/s EAS", a.required_eas_ms),
        ),
    ];
    if let Some(x) = a.frequency_ratio_bending_to_torsion {
        rows.push(r("Bending / torsion frequency ratio", format!("{x:.2}")));
    }
    if let Some(d) = &a.divergence {
        rows.push(r(
            "Divergence dynamic pressure",
            format!("{:.0} Pa", d.q_divergence_pa),
        ));
        rows.push(r(
            "Divergence speed",
            format!(
                "{:.1} m/s EAS = {:.2} x VD",
                d.v_divergence_eas_ms, d.ratio_to_vd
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
        rows.push(r("Root semichord", format!("{:.3} m", f.root_semichord_m)));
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
            rows.push(r("Flutter speed", format!("{v:.1} m/s EAS = {x:.2} x VD")));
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
