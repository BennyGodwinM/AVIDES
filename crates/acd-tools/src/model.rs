//! High-level aircraft description handed to every tool's deck generator.

use crate::error::ToolError;
use crate::settings::ModelInputs;
use acd_core::atmosphere::G0;
use acd_core::Solution;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AircraftModel {
    pub name: String,
    /// Run ID of the sizing solution this was built from, recorded with each tool run.
    #[serde(default)]
    pub run_id: Option<String>,
    /// Full span (m).
    pub span: f64,
    /// Reference wing area (m2).
    pub area: f64,
    pub aspect_ratio: f64,
    pub taper: f64,
    pub sweep_le_deg: f64,
    pub root_chord: f64,
    pub tip_chord: f64,
    pub mac: f64,
    pub thickness_ratio: f64,
    pub box_width_frac: f64,
    pub elastic_axis: f64,
    // masses (kg)
    pub mass_total: f64,
    pub mass_wing: f64,
    pub mass_fuel: f64,
    pub mass_payload: f64,
    pub mass_engine: f64,
    pub mass_fixed: f64,
    /// Estimated CG x position from the wing root leading edge (m): wing quarter-MAC.
    pub cg_x: f64,
    // loads / flight condition
    pub load_factor: f64,
    pub speed_ms: f64,
    pub altitude_m: f64,
    pub air_density: f64,
    // material
    pub youngs_modulus_pa: f64,
    pub poisson: f64,
    pub material_density: f64,
    pub stiffness_factor: f64,
    pub n_elements: usize,
    // tails (sized from volume coefficients) and stability inputs
    pub dihedral_deg: f64,
    pub airfoil_naca: String,
    /// Tail arm: wing quarter-MAC to tail quarter-chord (m).
    pub tail_arm: f64,
    pub htail_area: f64,
    pub htail_aspect_ratio: f64,
    pub vtail_area: f64,
    pub vtail_aspect_ratio: f64,
    pub tail_taper: f64,
    /// CG as a fraction of the wing MAC from the MAC leading edge.
    pub cg_frac_mac: f64,
    /// Dive speed VD (m/s EAS) for flutter/divergence decks; set by the caller, `None` otherwise.
    #[serde(default)]
    pub vd_eas_ms: Option<f64>,
    /// Sizing-level mission and powerplant numbers; set by [`AircraftModel::from_project`]
    /// (only the Aviary cross-check reads them).
    #[serde(default)]
    pub mission: Option<MissionSummary>,
    /// Propeller blade and operating points for the CCBlade cross-check; set by
    /// [`AircraftModel::attach_propeller`], `None` otherwise.
    #[serde(default)]
    pub propeller: Option<crate::prop_case::PropCase>,
    /// The CPACS file of the AVIDES airframe and its numbers for the TiGL export; set by the
    /// caller (`acd_oml::export::cpacs::geometry_case`), `None` otherwise.
    #[serde(default)]
    pub geometry: Option<crate::tools::tigl::GeometryCase>,
    /// The airframe section outlines for the CadQuery solids; set by the caller
    /// (`acd_oml::export::cadquery::cad_case`), `None` otherwise.
    #[serde(default)]
    pub cad: Option<crate::tools::cadquery::CadCase>,
    /// The wing and its rotors for the FLOWUnsteady skeleton; set by the caller
    /// (`acd_oml::export::flowunsteady::project_flowu_case`), `None` otherwise.
    #[serde(default)]
    pub flowunsteady: Option<crate::tools::flowunsteady::FlowuCase>,
    /// The lifting surfaces of the AVIDES airframe (every station, real airfoils, control
    /// surfaces) for the AVL deck; set by the caller (`acd_oml::export::avl::lattice_case`). The
    /// deck falls back to the single-trapezoid wing and sized tails when `None`.
    #[serde(default)]
    pub lattice: Option<crate::tools::avl::LatticeCase>,
    /// The reference wing's real sections for the Gmsh geometry of SU2 and OpenFOAM (the
    /// scalar wing fields then describe the same wing); set by the caller
    /// (`acd_oml::export::cfd::apply_builder_wing`), `None` for the single-trapezoid wing.
    #[serde(default)]
    pub wing_loft: Option<WingLoft>,
}

/// Sections of a half wing from the root (y = 0) to the tip, with the root leading edge at the
/// origin, for the CFD geometry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WingLoft {
    pub half: Vec<LoftRing>,
}

/// One section outline: the upper side from the trailing edge to the leading edge, and the
/// lower side from the leading edge back to the trailing edge (they share both ends).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LoftRing {
    pub upper: Vec<[f64; 3]>,
    pub lower: Vec<[f64; 3]>,
}

impl WingLoft {
    /// Half span, largest x and largest |z| of the sections.
    pub fn bounds(&self) -> (f64, f64, f64) {
        let (mut y, mut x, mut z) = (0.0f64, 0.0f64, 0.0f64);
        for r in &self.half {
            for p in r.upper.iter().chain(&r.lower) {
                y = y.max(p[1].abs());
                x = x.max(p[0]);
                z = z.max(p[2].abs());
            }
        }
        (y, x, z)
    }
}

/// What the AVIDES sizing says about the design mission, in SI units.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MissionSummary {
    /// Operating empty mass (kg) from the weight closure.
    pub empty_mass_kg: f64,
    /// Sea-level static thrust of the whole installation (N); `None` for propeller projects,
    /// whose sizing axis is power.
    pub thrust_n: Option<f64>,
    /// Sum of the `cruise` segment ranges (m); `None` without a cruise segment.
    pub range_m: Option<f64>,
    /// Altitude of the longest cruise segment (m).
    pub cruise_altitude_m: Option<f64>,
    /// Mach number of the longest cruise segment.
    pub cruise_mach: Option<f64>,
    /// Sum over the cruise segments of range / true airspeed (s). Climb, descent and loiter
    /// are fixed fuel fractions in the sizing and carry no time.
    pub cruise_time_s: Option<f64>,
    /// Fuel mass of the sized design including reserves (kg).
    pub fuel_mass_kg: f64,
    pub payload_mass_kg: f64,
    pub propeller: bool,
    /// Lift-to-drag ratio the sizing uses in its longest cruise segment.
    #[serde(default)]
    pub cruise_ld: Option<f64>,
    /// Sea-level static shaft power of the whole installation (W); `Some` for propeller
    /// projects only.
    pub power_w: Option<f64>,
}

/// One station of the half-wing beam reference line (y from the root).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub y: f64,
    pub chord: f64,
    /// Elastic-axis x position (m, from root leading edge).
    pub x_ea: f64,
}

impl AircraftModel {
    /// Build from explicit numbers (span from area and aspect ratio).
    pub fn new(
        name: &str,
        area: f64,
        mass_total: f64,
        inp: &ModelInputs,
    ) -> Result<AircraftModel, ToolError> {
        let bad = |m: &str| Err(ToolError::Model(m.to_string()));
        if !(area > 0.0 && mass_total > 0.0) {
            return bad("area and mass must be positive");
        }
        if inp.aspect_ratio <= 0.0 || inp.taper <= 0.0 || inp.taper > 1.5 {
            return bad("aspect_ratio must be > 0 and taper in (0, 1.5]");
        }
        if inp.n_elements < 2 || inp.n_elements > 500 {
            return bad("n_elements must be within 2..=500");
        }
        if inp.tail_arm_span_frac <= 0.0 || inp.htail_volume < 0.0 || inp.vtail_volume < 0.0 {
            return bad("tail_arm_span_frac must be positive and tail volumes non-negative");
        }
        if !(inp.airfoil_naca.trim().is_empty()
            || (inp.airfoil_naca.trim().len() == 4
                && inp.airfoil_naca.trim().chars().all(|c| c.is_ascii_digit())))
        {
            return bad("airfoil_naca must be a four-digit NACA code such as \"2412\"");
        }
        if inp.thickness_ratio <= 0.0 || inp.box_width_frac <= 0.0 || inp.youngs_modulus_pa <= 0.0 {
            return bad("thickness, box width and modulus must be positive");
        }
        let span = (inp.aspect_ratio * area).sqrt();
        let root_chord = 2.0 * area / (span * (1.0 + inp.taper));
        let tip_chord = root_chord * inp.taper;
        let l = inp.taper;
        let mac = root_chord * 2.0 / 3.0 * (1.0 + l + l * l) / (1.0 + l);
        let tan_le = inp.sweep_le_deg.to_radians().tan();
        // spanwise MAC location
        let y_mac = span / 6.0 * (1.0 + 2.0 * l) / (1.0 + l);
        let cg_x = y_mac * tan_le + 0.25 * mac;
        let tail_arm = inp.tail_arm_span_frac * span;
        let naca = if inp.airfoil_naca.trim().is_empty() {
            format!("00{:02}", (inp.thickness_ratio * 100.0).round() as i64)
        } else {
            inp.airfoil_naca.trim().to_string()
        };
        Ok(AircraftModel {
            name: name.to_string(),
            run_id: None,
            span,
            area,
            aspect_ratio: inp.aspect_ratio,
            taper: inp.taper,
            sweep_le_deg: inp.sweep_le_deg,
            root_chord,
            tip_chord,
            mac,
            thickness_ratio: inp.thickness_ratio,
            box_width_frac: inp.box_width_frac,
            elastic_axis: inp.elastic_axis,
            mass_total,
            mass_wing: 0.0,
            mass_fuel: 0.0,
            mass_payload: 0.0,
            mass_engine: 0.0,
            mass_fixed: 0.0,
            cg_x,
            load_factor: inp.load_factor,
            speed_ms: inp.speed_ms,
            altitude_m: inp.altitude_m,
            air_density: isa_density(inp.altitude_m),
            youngs_modulus_pa: inp.youngs_modulus_pa,
            poisson: inp.poisson,
            material_density: inp.material_density,
            stiffness_factor: inp.stiffness_factor,
            n_elements: inp.n_elements,
            dihedral_deg: inp.dihedral_deg,
            airfoil_naca: naca,
            tail_arm,
            htail_area: inp.htail_volume * area * mac / tail_arm,
            htail_aspect_ratio: inp.htail_aspect_ratio,
            vtail_area: inp.vtail_volume * area * span / tail_arm,
            vtail_aspect_ratio: inp.vtail_aspect_ratio,
            tail_taper: inp.tail_taper,
            cg_frac_mac: inp.cg_frac_mac,
            vd_eas_ms: None,
            mission: None,
            propeller: None,
            geometry: None,
            cad: None,
            flowunsteady: None,
            lattice: None,
            wing_loft: None,
        })
    }

    /// Build from the sizing solution's optimal design point.
    pub fn from_solution(
        name: &str,
        sol: &Solution,
        inp: &ModelInputs,
    ) -> Result<AircraftModel, ToolError> {
        let d = sol
            .design
            .as_ref()
            .ok_or_else(|| ToolError::Model("the project has no feasible design point".into()))?;
        let mut m = AircraftModel::new(name, d.wing_area, d.sized.w0, inp)?;
        m.mass_wing = d.sized.wing;
        m.mass_fuel = d.sized.fuel;
        m.mass_payload = d.sized.payload;
        m.mass_engine = d.sized.engine;
        m.mass_fixed = d.sized.fixed;
        Ok(m)
    }

    /// Like [`AircraftModel::from_solution`], and also record the design mission (cruise range,
    /// Mach, altitude), thrust and empty mass from the project and its solution.
    pub fn from_project(
        project: &acd_core::Project,
        sol: &Solution,
        inp: &ModelInputs,
    ) -> Result<AircraftModel, ToolError> {
        use acd_core::atmosphere::isa;
        use acd_core::mission::Segment;
        let mut m = AircraftModel::from_solution(&project.name, sol, inp)?;
        // the app's live solve leaves the manifest out, so build it as the reports do
        m.run_id = Some(
            sol.run_info
                .clone()
                .unwrap_or_else(|| {
                    acd_core::run_info::RunInfo::for_project(project, project.method)
                })
                .run_id(),
        );
        let d = sol
            .design
            .as_ref()
            .ok_or_else(|| ToolError::Model("the project has no feasible design point".into()))?;
        let (mut range, mut time, mut best) = (0.0, 0.0, None::<(f64, f64, f64, String)>);
        let mut any = false;
        for seg in &project.mission {
            if let Segment::Cruise {
                name,
                range: r,
                altitude,
                mach,
                speed,
                ..
            } = seg
            {
                let a = isa(altitude.0).sound_speed;
                let (mach, v) = match (mach, speed) {
                    (Some(mc), _) => (*mc, mc * a),
                    (None, Some(sp)) => (sp.0 / a, sp.0),
                    (None, None) => continue,
                };
                any = true;
                range += r.0;
                time += r.0 / v;
                if best.as_ref().is_none_or(|b| r.0 > b.0) {
                    best = Some((r.0, altitude.0, mach, name.clone()));
                }
            }
        }
        let propeller = project.propulsion.is_propeller();
        m.mission = Some(MissionSummary {
            empty_mass_kg: d.sized.empty,
            thrust_n: (!propeller).then_some(d.installed),
            range_m: any.then_some(range),
            cruise_altitude_m: best.as_ref().map(|b| b.1),
            cruise_mach: best.as_ref().map(|b| b.2),
            cruise_time_s: any.then_some(time),
            fuel_mass_kg: d.sized.fuel,
            payload_mass_kg: d.sized.payload,
            propeller,
            cruise_ld: best.as_ref().and_then(|b| {
                d.sized
                    .mission
                    .segments
                    .iter()
                    .find(|x| x.name == b.3)
                    .and_then(|x| x.l_over_d)
            }),
            power_w: propeller.then_some(d.installed),
        });
        Ok(m)
    }

    /// Spanwise position of the wing MAC (m from the root).
    pub fn y_mac(&self) -> f64 {
        let l = self.taper;
        self.span / 6.0 * (1.0 + 2.0 * l) / (1.0 + l)
    }

    /// x of the wing MAC leading edge (m from the root leading edge).
    pub fn x_mac_le(&self) -> f64 {
        if let Some(l) = self.lattice.as_ref().filter(|l| l.s_ref > 0.0) {
            return l.x_mac_le;
        }
        self.y_mac() * self.sweep_le_deg.to_radians().tan()
    }

    /// x of the centre of gravity used for stability (m from the root leading edge).
    pub fn cg_stability_x(&self) -> f64 {
        let mac = match &self.lattice {
            Some(l) if l.s_ref > 0.0 => l.mac,
            _ => self.mac,
        };
        self.x_mac_le() + self.cg_frac_mac * mac
    }

    /// Total weight (N).
    pub fn weight_n(&self) -> f64 {
        self.mass_total * G0
    }

    pub fn chord_at(&self, y: f64) -> f64 {
        self.root_chord * (1.0 - (1.0 - self.taper) * (2.0 * y / self.span))
    }

    /// Half-wing stations from root (y = 0) to tip (y = span/2).
    pub fn stations(&self) -> Vec<Station> {
        let n = self.n_elements;
        let tan_le = self.sweep_le_deg.to_radians().tan();
        (0..=n)
            .map(|i| {
                let y = 0.5 * self.span * i as f64 / n as f64;
                let c = self.chord_at(y);
                Station {
                    y,
                    chord: c,
                    x_ea: y * tan_le + self.elastic_axis * c,
                }
            })
            .collect()
    }

    /// Nodal vertical forces (N) on the half wing, proportional to the tributary chord
    /// (area) of each station; the sum is `n * W / 2`.
    pub fn nodal_lift(&self) -> Vec<f64> {
        let st = self.stations();
        let n = st.len();
        let mut w = vec![0.0; n];
        for i in 0..n - 1 {
            let dy = st[i + 1].y - st[i].y;
            let a = 0.5 * (st[i].chord + st[i + 1].chord) * dy;
            w[i] += 0.5 * a;
            w[i + 1] += 0.5 * a;
        }
        let tot: f64 = w.iter().sum();
        let lift = self.load_factor * self.weight_n() / 2.0;
        w.iter().map(|x| x / tot * lift).collect()
    }

    /// Equivalent solid rectangle (vertical height h, horizontal width w) of element `i`.
    pub fn section(&self, i: usize) -> (f64, f64) {
        let st = self.stations();
        let c = 0.5 * (st[i].chord + st[i + 1].chord);
        (self.thickness_ratio * c, self.box_width_frac * c)
    }

    /// Key/value table used by `{{placeholder}}` template substitution.
    pub fn placeholders(&self) -> Vec<(&'static str, String)> {
        let f = |x: f64| format!("{x:.6}");
        let mut v = self.base_placeholders(&f);
        if let Some(vd) = self.vd_eas_ms {
            v.push(("vd_eas", f(vd)));
        }
        v
    }

    fn base_placeholders(&self, f: &dyn Fn(f64) -> String) -> Vec<(&'static str, String)> {
        vec![
            ("name", self.name.clone()),
            ("span", f(self.span)),
            ("half_span", f(self.span / 2.0)),
            ("area", f(self.area)),
            ("aspect_ratio", f(self.aspect_ratio)),
            ("taper", f(self.taper)),
            ("sweep_le_deg", f(self.sweep_le_deg)),
            ("root_chord", f(self.root_chord)),
            ("tip_chord", f(self.tip_chord)),
            ("mac", f(self.mac)),
            ("mass_total", f(self.mass_total)),
            ("mass_wing", f(self.mass_wing)),
            ("mass_fuel", f(self.mass_fuel)),
            ("mass_payload", f(self.mass_payload)),
            ("weight_n", f(self.weight_n())),
            ("cg_x", f(self.cg_x)),
            ("load_factor", f(self.load_factor)),
            ("speed", f(self.speed_ms)),
            ("altitude", f(self.altitude_m)),
            ("density", f(self.air_density)),
            ("youngs_modulus", format!("{:.6e}", self.youngs_modulus_pa)),
            ("poisson", f(self.poisson)),
            ("material_density", f(self.material_density)),
        ]
    }

    /// Replace `{{key}}` occurrences; unknown keys are left untouched.
    pub fn render_template(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (k, v) in self.placeholders() {
            out = out.replace(&format!("{{{{{k}}}}}"), &v);
        }
        out
    }
}

/// ISA density (kg/m3) from the shared atmosphere model (-5 to 32 km, the same one the sizing uses).
pub fn isa_density(h: f64) -> f64 {
    acd_core::atmosphere::isa(h).density
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn sample() -> AircraftModel {
        let mut m = AircraftModel::new(
            "Sample",
            16.0,
            1200.0,
            &ModelInputs {
                n_elements: 4,
                ..Default::default()
            },
        )
        .unwrap();
        m.mass_wing = 150.0;
        m
    }

    #[test]
    fn geometry_is_consistent() {
        let m = sample();
        assert!((m.span - 128f64.sqrt()).abs() < 1e-9);
        assert!((0.5 * (m.root_chord + m.tip_chord) * m.span - m.area).abs() < 1e-9);
        assert!((m.chord_at(m.span / 2.0) - m.tip_chord).abs() < 1e-12);
    }

    #[test]
    fn lift_sums_to_half_weight() {
        let m = sample();
        let s: f64 = m.nodal_lift().iter().sum();
        assert!((s - m.weight_n() / 2.0).abs() < 1e-6);
    }

    #[test]
    fn template_substitution() {
        let m = sample();
        assert!(m
            .render_template("b={{span}} {{nope}}")
            .contains("{{nope}}"));
        assert!(m.render_template("{{area}}").starts_with("16.0"));
    }

    #[test]
    fn isa() {
        assert!((isa_density(0.0) - 1.225).abs() < 1e-3);
        assert!((isa_density(11000.0) - 0.3639).abs() < 2e-3);
        // The old private ISA clamped at 20 km (0.0880 kg/m3); the 1976 standard atmosphere gives 0.03947 at 25 km.
        assert!((isa_density(25_000.0) - 0.03947).abs() < 1e-4);
        assert!(isa_density(-1000.0) > 1.225);
    }
}
