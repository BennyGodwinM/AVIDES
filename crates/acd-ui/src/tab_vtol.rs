//! "Vertical lift" tab: edit a `VtolProject`, re-size it live and show the disk-loading constraint diagram.
//!
//! The rotorcraft core is SI throughout; the tab can display SI or imperial (lb, psf, kt, ft, hp). The project is owned by this
//! tab (it is independent of the fixed-wing project in the sidebar), and presets come from `examples-vtol/`.

use crate::{controls, theme};
use acd_core::rotorcraft::{
    disk_loading_sweep, size, DiskLoadingPoint, RotorRole, VtolProject, VtolSolution,
};
use acd_core::{rotor_requirements, vtol_envelope};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Corner, Legend, Line, LineStyle, PlotPoint, PlotPoints, Points, VLine};
use std::sync::atomic::{AtomicBool, Ordering};

/// Display units for this tab. The project and the plots' data stay SI; only what is shown is converted.
static IMPERIAL: AtomicBool = AtomicBool::new(false);

fn imperial() -> bool {
    IMPERIAL.load(Ordering::Relaxed)
}

const KG_TO_LB: f64 = 2.204_622_621_8;
const PA_TO_PSF: f64 = 0.020_885_434_2;
const MS_TO_KT: f64 = 1.943_844_492_4;
const M_TO_FT: f64 = 3.280_839_895;
const M2_TO_FT2: f64 = 10.763_910_417;
const KW_TO_HP: f64 = 1.341_022_09;
const KM_TO_NMI: f64 = 0.539_956_803;

/// Factor from SI to the display unit of a slider suffix, and the displayed suffix.
fn suffix_units(suffix: &str) -> (f64, String) {
    if !imperial() {
        return (1.0, suffix.to_string());
    }
    match suffix {
        " N/m2" => (PA_TO_PSF, " psf".into()),
        " W/N" => (crate::tab_diagram::HP_PER_LBF_PER_W_PER_N, " hp/lbf".into()),
        " m" => (M_TO_FT, " ft".into()),
        " m/s" => (MS_TO_KT, " kt".into()),
        " kg" => (KG_TO_LB, " lb".into()),
        " km" => (KM_TO_NMI, " nmi".into()),
        " kg/kWh" => (KG_TO_LB / KW_TO_HP, " lb/hp h".into()),
        _ => (1.0, suffix.to_string()),
    }
}

/// Factor and unit for a power loading given in W/N.
fn pload_axis() -> (f64, &'static str) {
    if imperial() {
        (crate::tab_diagram::HP_PER_LBF_PER_W_PER_N, "hp/lbf")
    } else {
        (1.0, "W/N")
    }
}
fn pload(w_per_n: f64) -> String {
    let (k, unit) = pload_axis();
    if k == 1.0 {
        format!("{w_per_n:.0} {unit}")
    } else {
        format!("{:.3} {unit}", w_per_n * k)
    }
}
fn mass(kg: f64) -> String {
    if imperial() {
        format!("{:.0} lb", kg * KG_TO_LB)
    } else {
        format!("{kg:.0} kg")
    }
}
fn power(kw: f64) -> String {
    if imperial() {
        format!("{:.0} hp", kw * KW_TO_HP)
    } else {
        format!("{kw:.0} kW")
    }
}
fn length(m: f64) -> String {
    if imperial() {
        format!("{:.2} ft", m * M_TO_FT)
    } else {
        format!("{m:.2} m")
    }
}
fn area(m2: f64, dp: usize) -> String {
    if imperial() {
        format!("{:.*} ft2", dp, m2 * M2_TO_FT2)
    } else {
        format!("{:.*} m2", dp, m2)
    }
}
fn dloading(n_m2: f64) -> String {
    if imperial() {
        format!("{:.1} psf", n_m2 * PA_TO_PSF)
    } else {
        format!("{n_m2:.0} N/m2")
    }
}
/// (factor, label) for the disk-loading axis and for the mass axis of the plots.
fn dl_axis() -> (f64, &'static str) {
    if imperial() {
        (PA_TO_PSF, "Disk loading W/A (psf)")
    } else {
        (1.0, "Disk loading W/A (N/m2)")
    }
}
fn mass_axis() -> (f64, &'static str) {
    if imperial() {
        (KG_TO_LB, "Gross mass (lb)")
    } else {
        (1.0, "Gross mass (kg)")
    }
}

/// Bundled presets (the same files `acd vtol` takes).
const PRESETS: [(&str, &str, &str); 4] = [
    (
        "Helicopter",
        "Light single-engine utility helicopter",
        include_str!("../../../examples-vtol/helicopter.toml"),
    ),
    (
        "Tiltrotor",
        "Medium twin tiltrotor, OEI hover",
        include_str!("../../../examples-vtol/tiltrotor.toml"),
    ),
    (
        "eVTOL lift+cruise",
        "Battery lift+cruise, 8 lift rotors and a pusher",
        include_str!("../../../examples-vtol/evtol_lift_cruise.toml"),
    ),
    (
        "V-22 Osprey",
        "Bell Boeing V-22, published data, hover calibrated",
        include_str!("../../../examples-vtol/v22_osprey.toml"),
    ),
];

fn table_text(v: Option<&VtolProject>) -> Option<String> {
    v.and_then(|v| serde_json::to_string(v).ok())
}

const DL_LO: f64 = 30.0;
const DL_HI: f64 = 1400.0;
const SWEEP_N: usize = 90;

pub struct State {
    proj: VtolProject,
    preset: Option<usize>,
    sol: Option<VtolSolution>,
    sweep: Vec<DiskLoadingPoint>,
    sweep_key: String,
    dirty: bool,
    err: Option<String>,
    dragging: bool,
    /// Show imperial units (the project itself stays SI).
    imperial: bool,
    path: String,
    status: String,
    /// The user changed the inputs since they were last handed to the project.
    edited: bool,
    /// The `[vtol]` table the tab last matched, to notice a load, undo or restore.
    synced: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        let idx = std::env::var("ACD_VTOL_PRESET")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|i| *i < PRESETS.len())
            .unwrap_or(0);
        let mut proj =
            VtolProject::from_toml(PRESETS[idx].2).expect("bundled VTOL preset is valid");
        let mut preset = Some(idx);
        // Screenshot aid: ACD_VTOL_FILE=<file.toml> starts with that vertical-lift project.
        if let Some(f) = std::env::var_os("ACD_VTOL_FILE") {
            if let Some(p) = std::fs::read_to_string(f)
                .ok()
                .and_then(|t| VtolProject::from_toml(&t).ok())
            {
                proj = p;
                preset = None;
            }
        }
        State {
            proj,
            preset,
            sol: None,
            sweep: Vec::new(),
            sweep_key: String::new(),
            dirty: true,
            err: None,
            dragging: false,
            imperial: std::env::var("ACD_VTOL_UNITS").is_ok_and(|v| v == "imperial"),
            path: String::new(),
            status: String::new(),
            edited: false,
            synced: None,
        }
    }
}

impl State {
    /// Follow the open project: its saved `[vtol]` inputs if it has them. Otherwise a tilt-rotor
    /// project opens the Tiltrotor preset and lift-plus-cruise the eVTOL preset, with the
    /// project's payload and name; other projects keep what the tab shows, unless that came from
    /// another project's `[vtol]`. Called whenever a project is loaded.
    pub fn adopt(&mut self, p: &acd_core::Project) {
        use acd_core::layout::LiftSystem;
        let had = self.synced.is_some();
        self.synced = table_text(p.vtol.as_ref());
        self.edited = false;
        if let Some(v) = &p.vtol {
            // Through the loader, so a hand-written table gets the same defaults and checks.
            match toml::to_string(v)
                .map_err(|e| e.to_string())
                .and_then(|t| VtolProject::from_toml(&t).map_err(|e| e.to_string()))
            {
                Ok(v) => {
                    self.proj = v;
                    self.preset = None;
                    self.dirty = true;
                    self.status = "Loaded from the project".into();
                }
                Err(e) => self.status = format!("The project's [vtol] table: {e}"),
            }
            return;
        }
        let idx = match p.layout.lift_system {
            LiftSystem::Tiltrotor => 1,
            LiftSystem::LiftPlusCruise => 2,
            _ => {
                if had {
                    self.load_preset(0);
                }
                return;
            }
        };
        self.load_preset(idx);
        self.proj.masses.payload = p.masses.payload.0;
        self.proj.name = format!("{} (vertical lift)", p.name);
        self.status = format!(
            "Started from the open project's {} configuration",
            PRESETS[idx].0
        );
    }

    /// Catch up if the project's `[vtol]` changed by other means (undo, restore).
    pub fn sync(&mut self, p: &acd_core::Project) {
        if table_text(p.vtol.as_ref()) != self.synced {
            self.adopt(p);
        }
    }

    /// The inputs to store in the project, once after the user changed them.
    pub fn take_edit(&mut self) -> Option<VtolProject> {
        if !std::mem::take(&mut self.edited) {
            return None;
        }
        self.synced = table_text(Some(&self.proj));
        Some(self.proj.clone())
    }

    fn load_preset(&mut self, i: usize) {
        if let Ok(p) = VtolProject::from_toml(PRESETS[i].2) {
            self.proj = p;
            self.preset = Some(i);
            self.dirty = true;
            self.status = format!("Loaded preset: {}", PRESETS[i].0);
        }
    }

    /// Load a project from its TOML text (the Learn tab's tutorials start this way).
    pub fn load_text(&mut self, text: &str, label: &str) -> Result<(), String> {
        let p = VtolProject::from_toml(text).map_err(|e| e.to_string())?;
        self.proj = p;
        self.preset = None;
        self.dirty = true;
        self.edited = true;
        self.status = format!("Loaded {label}");
        Ok(())
    }

    fn load_file(&mut self) {
        let path = self.path.trim().to_string();
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| VtolProject::from_toml(&t).map_err(|e| e.to_string()))
        {
            Ok(p) => {
                self.proj = p;
                self.preset = None;
                self.dirty = true;
                self.edited = true;
                self.status = format!("Loaded {path}");
            }
            Err(e) => self.status = format!("Could not load: {e}"),
        }
    }

    /// Re-size after an edit; the (costlier) sweep only reruns when something other than the disk loading changed.
    fn refresh(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        match size(&self.proj) {
            Ok(s) => {
                self.sol = Some(s);
                self.err = None;
            }
            Err(e) => self.err = Some(e.to_string()),
        }
        let mut q = self.proj.clone();
        q.disk_loading = 0.0;
        let key = format!("{q:?}");
        if key != self.sweep_key {
            self.sweep = disk_loading_sweep(&self.proj, DL_LO, DL_HI, SWEEP_N);
            self.sweep_key = key;
        }
    }
}

pub fn show(st: &mut State, ui: &mut egui::Ui) {
    IMPERIAL.store(st.imperial, Ordering::Relaxed);
    st.refresh();
    let p = theme::pal(ui.ctx());
    egui::SidePanel::left("vtol_controls")
        .resizable(false)
        .exact_width(268.0)
        .frame(egui::Frame::NONE)
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("vtol_ctl_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width() - 10.0);
                    controls(st, ui);
                });
        });
    egui::ScrollArea::vertical()
        .id_salt("vtol_main_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            presets_row(st, ui, &p);
            if let Some(e) = &st.err {
                ui.colored_label(p.bad, format!("Cannot size this design: {e}"));
            }
            let Some(sol) = st.sol.clone() else { return };
            trust_card(ui, &st.proj, &p);
            ui.add_space(8.0);
            kpis(ui, &sol, &st.proj, &p);
            ui.add_space(8.0);
            theme::caption(
                ui,
                "Power per weight each flight case needs at every disk loading. The thick green line is what the powerplant must install; drag the orange dot to move the design.",
                "vtol.reading",
            );
            diagram(st, ui, &sol, &p);
            ui.add_space(6.0);
            mass_plot(st, ui, &sol, &p);
            ui.add_space(8.0);
            buildup(ui, &sol, &st.proj, &p);
        });
}

fn presets_row(st: &mut State, ui: &mut egui::Ui, p: &theme::Pal) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Preset").weak());
        for (i, (name, desc, _)) in PRESETS.iter().enumerate() {
            if ui
                .selectable_label(st.preset == Some(i), *name)
                .on_hover_text(*desc)
                .clicked()
            {
                st.load_preset(i);
                st.edited = true;
            }
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Units").weak());
        if ui.selectable_label(!st.imperial, "SI").clicked() {
            st.imperial = false;
        }
        if ui.selectable_label(st.imperial, "Imperial").clicked() {
            st.imperial = true;
        }
        ui.add_space(10.0);
        ui.add(
            egui::TextEdit::singleline(&mut st.path)
                .hint_text("path to a VTOL .toml")
                .desired_width(220.0),
        );
        if ui.button("Load").clicked() {
            st.load_file();
        }
        if !st.status.is_empty() {
            ui.label(RichText::new(&st.status).small().color(p.dim));
        }
    });
    ui.add_space(4.0);
    let note = match st.preset {
        Some(3) => "Published V-22 data, hover calibrated (see the preset's source notes).",
        Some(_) => "Example values, not a real aircraft: replace them with your own rotor, engine and mass data.",
        None => "Your own vertical-lift project.",
    };
    ui.label(RichText::new(note).small().weak());
}

/// Label above a full-width slider. Returns true when edited.
fn sl(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
) -> bool {
    ui.add_space(2.0);
    ui.label(RichText::new(label).small());
    // Leave room for the value box: touch mode widens the default slider track and clipped the number.
    ui.spacing_mut().slider_width = (ui.available_width() - 112.0).clamp(40.0, 220.0);
    let (f, suffix) = suffix_units(suffix);
    if f == 1.0 {
        return ui
            .add_sized(
                [ui.available_width(), 18.0],
                egui::Slider::new(v, range)
                    .suffix(suffix)
                    .clamping(egui::SliderClamping::Never),
            )
            .changed();
    }
    // Edit a converted copy so the project itself stays SI.
    let mut x = *v * f;
    let r = (*range.start() * f)..=(*range.end() * f);
    let changed = ui
        .add_sized(
            [ui.available_width(), 18.0],
            egui::Slider::new(&mut x, r)
                .suffix(suffix)
                .clamping(egui::SliderClamping::Never),
        )
        .changed();
    if changed {
        *v = x / f;
    }
    changed
}

fn controls(st: &mut State, ui: &mut egui::Ui) {
    let mut ch = false;
    let pr = &mut st.proj;
    ui.label(RichText::new(&pr.name).strong());
    ui.label(RichText::new(format!("{:?}", pr.kind)).small().weak());
    ui.add_space(4.0);
    egui::CollapsingHeader::new("Design point")
        .default_open(true)
        .show(ui, |ui| {
            ch |= sl(
                ui,
                "Disk loading W/A",
                &mut pr.disk_loading,
                DL_LO..=DL_HI,
                " N/m2",
            );
            if let Some(w) = pr.wing.as_mut() {
                ch |= sl(
                    ui,
                    "Wing loading W/S",
                    &mut w.wing_loading,
                    300.0..=6000.0,
                    " N/m2",
                );
            }
        });
    egui::CollapsingHeader::new("Rotors")
        .default_open(true)
        .show(ui, |ui| {
            for r in pr.rotors.iter_mut() {
                ui.label(
                    RichText::new(format!("{} x{} ({:?})", r.name, r.count, r.role))
                        .small()
                        .strong(),
                );
                if r.role != RotorRole::Cruise {
                    ch |= sl(ui, "Figure of merit", &mut r.figure_of_merit, 0.4..=0.9, "");
                    ch |= sl(ui, "Solidity", &mut r.solidity, 0.04..=0.2, "");
                    ch |= sl(ui, "Tip speed", &mut r.tip_speed, 100.0..=300.0, " m/s");
                }
                if r.role != RotorRole::Lift {
                    ch |= sl(
                        ui,
                        "Propeller efficiency",
                        &mut r.prop_efficiency,
                        0.5..=0.95,
                        "",
                    );
                }
                ui.add_space(2.0);
            }
        });
    if let Some(w) = pr.wing.as_mut() {
        egui::CollapsingHeader::new("Wing")
            .default_open(false)
            .show(ui, |ui| {
                ch |= sl(ui, "Zero-lift drag CD0", &mut w.cd0, 0.015..=0.06, "");
                ch |= sl(ui, "Induced factor K", &mut w.k, 0.03..=0.1, "");
                ch |= sl(
                    ui,
                    "Cruise lift fraction",
                    &mut w.cruise_lift_fraction,
                    0.0..=1.0,
                    "",
                );
                ch |= sl(
                    ui,
                    "Download fraction",
                    &mut w.download_fraction,
                    0.0..=1.0,
                    "",
                );
            });
    }
    egui::CollapsingHeader::new("Requirements")
        .default_open(true)
        .show(ui, |ui| {
            ch |= set_picker(ui, pr);
            let q = &mut pr.requirements;
            ch |= sl(
                ui,
                "Hover altitude",
                &mut q.hover_altitude,
                0.0..=4000.0,
                " m",
            );
            ch |= sl(
                ui,
                "Hover ISA offset",
                &mut q.hover_delta_isa,
                -20.0..=40.0,
                " K",
            );
            ch |= sl(
                ui,
                "Hover thrust margin",
                &mut q.hover_margin,
                1.0..=1.2,
                "",
            );
            ch |= sl(
                ui,
                "Vertical climb rate",
                &mut q.vertical_climb_rate,
                0.0..=10.0,
                " m/s",
            );
            ch |= sl(
                ui,
                "OEI hover fraction",
                &mut q.oei_hover_fraction,
                0.0..=1.0,
                "",
            );
            ch |= sl(
                ui,
                "Cruise speed",
                &mut q.cruise_speed,
                20.0..=220.0,
                " m/s",
            );
            ch |= sl(
                ui,
                "Cruise altitude",
                &mut q.cruise_altitude,
                0.0..=6000.0,
                " m",
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new("Engines").small());
                ch |= ui
                    .add(egui::DragValue::new(&mut q.engines).range(1..=16))
                    .changed();
            });
        });
    egui::CollapsingHeader::new("Masses and mission")
        .default_open(true)
        .show(ui, |ui| {
            let m = &mut pr.masses;
            ch |= sl(ui, "Payload", &mut m.payload, 50.0..=6000.0, " kg");
            ch |= sl(
                ui,
                "Structure fraction",
                &mut m.empty_fraction,
                0.2..=0.6,
                "",
            );
            ch |= sl(
                ui,
                "Powerplant specific power",
                &mut m.powerplant_specific,
                60.0..=800.0,
                " W/N",
            );
            if let Some(e) = m.energy_density.as_mut() {
                ch |= sl(ui, "Battery energy density", e, 120.0..=500.0, " Wh/kg");
            }
            if let Some(c) = m.specific_fuel_consumption.as_mut() {
                ch |= sl(ui, "Specific fuel consumption", c, 0.2..=0.5, " kg/kWh");
            }
            ch |= sl(ui, "Hover time", &mut m.hover_time, 0.0..=900.0, " s");
            let mut km = m.cruise_range / 1000.0;
            if sl(ui, "Cruise range", &mut km, 0.0..=1500.0, " km") {
                m.cruise_range = km * 1000.0;
                ch = true;
            }
            ch |= sl(
                ui,
                "Energy reserve factor",
                &mut m.reserve_factor,
                1.0..=1.6,
                "",
            );
        });
    if ch {
        st.dirty = true;
        st.edited = true;
    }
}

/// Apply a bundled requirement set; each entry says whether its values are verified.
fn set_picker(ui: &mut egui::Ui, pr: &mut VtolProject) -> bool {
    let current = pr.requirements.set.clone();
    let mut pick = None;
    ui.label(RichText::new("Requirement set").small());
    egui::ComboBox::from_id_salt("vtol_set")
        .width(ui.available_width() - 8.0)
        .selected_text(current.as_deref().unwrap_or("none applied"))
        .show_ui(ui, |ui| {
            for set in rotor_requirements::sets().unwrap_or_default() {
                for c in &set.classes {
                    let spec = format!("{}:{}", set.id, c.id);
                    let label = if c.basis == "verified" {
                        spec.clone()
                    } else {
                        format!("{spec} (unverified)")
                    };
                    if ui
                        .selectable_label(current.as_deref() == Some(&spec), label)
                        .on_hover_text(&c.description)
                        .clicked()
                    {
                        pick = Some(spec);
                    }
                }
            }
        });
    pick.is_some_and(|s| rotor_requirements::apply_set(pr, &s).is_ok())
}

/// Requirement basis, range warnings and the run record, above the results.
fn trust_card(ui: &mut egui::Ui, pr: &VtolProject, p: &theme::Pal) {
    let set = pr.requirements.set.as_deref();
    let warnings = vtol_envelope::warnings(pr);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "How far to trust this");
        if let Some(spec) = set {
            let ok = rotor_requirements::basis_of(spec).is_some_and(|b| b.0);
            let (text, color) = if ok {
                ("source verified", p.good)
            } else {
                ("unverified", p.warn)
            };
            ui.horizontal_wrapped(|ui| {
                controls::badge(ui, text, color);
                ui.label(RichText::new(rotor_requirements::basis_line(spec)).small());
            });
        }
        for w in &warnings {
            ui.colored_label(p.warn, w);
        }
        let record = vtol_envelope::RunRecord::of(pr);
        egui::CollapsingHeader::new("What was run")
            .id_salt("vtol_run_record")
            .show(ui, |ui| {
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(record.line());
                }
                ui.label(RichText::new(record.line()).monospace().size(12.0));
            });
    });
}

fn kpi(ui: &mut egui::Ui, w: f32, title: &str, value: String, sub: String, accent: Color32) {
    ui.allocate_ui_with_layout(
        egui::vec2(w, 74.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            let frame = theme::card_frame(ui.ctx());
            // The frame's margins and stroke are outside the inner width, so subtract them (a fixed 26 px
            // let five cards run past the right edge of a 1024 px window).
            let inner = (w - frame.total_margin().sum().x - 1.0).max(40.0);
            frame.show(ui, |ui| {
                ui.set_width(inner);
                ui.set_height(48.0);
                theme::card_title(ui, title);
                ui.label(RichText::new(value).size(20.0).strong().color(accent));
                ui.label(RichText::new(sub).small().weak());
            });
        },
    );
}

fn lift_rotor_count(pr: &VtolProject) -> u32 {
    pr.rotors
        .iter()
        .filter(|r| r.role != RotorRole::Cruise)
        .map(|r| r.count)
        .sum()
}

fn kpis(ui: &mut egui::Ui, s: &VtolSolution, pr: &VtolProject, p: &theme::Pal) {
    let n = lift_rotor_count(pr);
    let gap = ui.spacing().item_spacing.x;
    // Five cards across when there is room, otherwise fewer per row (at 600 px the text broke letter by letter).
    let cols = (((ui.available_width() + gap) / (130.0 + gap)).floor() as usize).clamp(1, 5);
    let w = ((ui.available_width() - (cols as f32 - 1.0) * gap) / cols as f32).floor();
    let cards: [(&str, String, String, Color32); 5] = [
        (
            "Gross mass",
            mass(s.gross_mass_kg),
            format!("payload {}", mass(s.payload_mass_kg)),
            p.accent,
        ),
        (
            "Installed power",
            power(s.installed_power_w / 1000.0),
            format!(
                "{}, set by {}",
                pload(s.installed_power_to_weight),
                short(&s.driving_case)
            ),
            p.good,
        ),
        (
            "Rotor radius",
            length(s.rotor_radius_m),
            format!(
                "{n} rotor{}, {} disk",
                if n == 1 { "" } else { "s" },
                area(s.disk_area_m2, 1)
            ),
            p.text,
        ),
        (
            "Wing area",
            if s.wing_area_m2 > 0.0 {
                area(s.wing_area_m2, 1)
            } else {
                "no wing".into()
            },
            format!("cruise L/D {:.1}", s.cruise_lift_to_drag),
            p.text,
        ),
        (
            "Hover loading",
            if imperial() {
                format!(
                    "{:.2} lb/hp",
                    s.hover_power_loading_n_per_kw * 0.224_809 / KW_TO_HP
                )
            } else {
                format!("{:.1} N/kW", s.hover_power_loading_n_per_kw)
            },
            format!("cruise {}", power(s.cruise_power_w / 1000.0)),
            p.warn,
        ),
    ];
    for row in cards.chunks(cols) {
        ui.horizontal_top(|ui| {
            for (title, value, sub, accent) in row {
                kpi(ui, w, title, value.clone(), sub.clone(), *accent);
            }
        });
    }
}

/// Shorten "Vertical climb 2.5 m/s" style case names for subtitles.
fn short(name: &str) -> String {
    let n = name.to_lowercase();
    if n.starts_with("vertical") {
        "climb".into()
    } else if n.starts_with("hover") {
        "hover".into()
    } else if n.starts_with("oei") {
        "OEI hover".into()
    } else if n.starts_with("cruise") {
        "cruise".into()
    } else {
        name.into()
    }
}

fn diagram(st: &mut State, ui: &mut egui::Ui, sol: &VtolSolution, p: &theme::Pal) {
    let dl = st.proj.disk_loading;
    let (fx, xlabel) = dl_axis();
    // Low disk loading blows the cruise power up; clip so the interesting region keeps the scale.
    let ycap = 2.0 * sol.installed_power_to_weight;
    let sweep = &st.sweep;
    let (pk, punit) = pload_axis();
    let line = |name: &str, f: &dyn Fn(&DiskLoadingPoint) -> Option<f64>, i: usize, w: f32| {
        let pts: Vec<[f64; 2]> = sweep
            .iter()
            .filter_map(|d| {
                f(d).filter(|v| *v <= ycap)
                    .map(|v| [d.disk_loading * fx, v * pk])
            })
            .collect();
        (!pts.is_empty()).then(|| {
            Line::new(name.to_string(), PlotPoints::from(pts))
                .color(theme::series_color(i))
                .width(w)
        })
    };
    let dlabel = format!(
        "design: {} at {}",
        pload(sol.installed_power_to_weight),
        dloading(dl)
    );
    let installed: Vec<[f64; 2]> = sweep
        .iter()
        .filter(|d| d.installed_w_per_n <= ycap)
        .map(|d| [d.disk_loading * fx, d.installed_w_per_n * pk])
        .collect();
    let h = 330.0;
    let resp = theme::plot_scope(ui, |ui| {
        crate::theme::gplot("vtol_diagram")
            .height(h)
            .legend(Legend::default().position(Corner::RightBottom))
            .x_axis_label(xlabel)
            .y_axis_label(format!("Power per weight ({punit})"))
            .y_axis_min_width(46.0)
            .include_y(0.0)
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .link_axis("vtol_x", [true, false])
            .link_cursor("vtol_x", [true, false])
            .show(ui, |pu| {
                if let Some(l) = line("hover", &|d| Some(d.hover_w_per_n), 0, 1.6_f32) {
                    pu.line(l);
                }
                if let Some(l) = line("vertical climb", &|d| d.climb_w_per_n, 1, 1.6_f32) {
                    pu.line(l);
                }
                if let Some(l) = line("OEI hover (installed)", &|d| d.oei_w_per_n, 2, 1.6_f32) {
                    pu.line(l);
                }
                if let Some(l) = line("cruise", &|d| Some(d.cruise_w_per_n), 3, 1.6_f32) {
                    pu.line(l);
                }
                pu.line(
                    Line::new("installed envelope", PlotPoints::from(installed))
                        .color(p.good)
                        .width(3.2_f32),
                );
                pu.vline(
                    VLine::new(dlabel.clone(), dl * fx)
                        .color(p.warn.gamma_multiply(0.5))
                        .style(LineStyle::dashed_dense()),
                );
                pu.points(
                    Points::new(
                        dlabel.clone(),
                        vec![[dl * fx, sol.installed_power_to_weight * pk]],
                    )
                    .radius(7.5_f32)
                    .color(p.warn),
                );
            })
    });
    drag_design(st, ui, &resp, sol, fx);
}

/// Grab the design point (or its vertical line) and move the disk loading with the pointer.
fn drag_design(
    st: &mut State,
    ui: &egui::Ui,
    resp: &egui_plot::PlotResponse<()>,
    sol: &VtolSolution,
    fx: f64,
) {
    let tr = &resp.transform;
    let down = ui.input(|i| i.pointer.primary_down());
    let Some(pos) = ui.input(|i| i.pointer.hover_pos()) else {
        st.dragging &= down;
        return;
    };
    let dp = tr.position_from_point(&PlotPoint::new(
        st.proj.disk_loading * fx,
        sol.installed_power_to_weight * pload_axis().0,
    ));
    if !down {
        st.dragging = false;
    } else if !st.dragging
        && resp.response.hovered()
        && ui.input(|i| i.pointer.press_origin()).is_some_and(|o| {
            (o.x - dp.x).abs() < 18.0 && (o.y - dp.y).abs() < 26.0 || (o.x - dp.x).abs() < 6.0
        })
    {
        st.dragging = true;
    }
    if resp.response.hovered() && (pos - dp).length() < 14.0 {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    if st.dragging {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let x = (tr.value_from_position(pos).x / fx).clamp(DL_LO, DL_HI);
        if (x - st.proj.disk_loading).abs() > 1e-6 {
            st.proj.disk_loading = x;
            st.dirty = true;
        }
    }
}

fn mass_plot(st: &mut State, ui: &mut egui::Ui, sol: &VtolSolution, p: &theme::Pal) {
    let dl = st.proj.disk_loading;
    let (fx, xlabel) = dl_axis();
    let (fy, ylabel) = mass_axis();
    let pts: Vec<[f64; 2]> = st
        .sweep
        .iter()
        .filter(|d| d.gross_mass_kg <= 2.0 * sol.gross_mass_kg)
        .map(|d| [d.disk_loading * fx, d.gross_mass_kg * fy])
        .collect();
    let dlabel = format!("design: {}", mass(sol.gross_mass_kg));
    let best = st
        .sweep
        .iter()
        .min_by(|a, b| a.gross_mass_kg.total_cmp(&b.gross_mass_kg))
        .map(|d| (d.disk_loading, d.gross_mass_kg));
    theme::plot_scope(ui, |ui| {
        crate::theme::gplot("vtol_mass")
            .height(170.0)
            .legend(Legend::default().position(Corner::RightBottom))
            .x_axis_label(xlabel)
            .y_axis_label(ylabel)
            .y_axis_min_width(46.0)
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .link_axis("vtol_x", [true, false])
            .link_cursor("vtol_x", [true, false])
            .show(ui, |pu| {
                pu.line(
                    Line::new("gross mass", PlotPoints::from(pts))
                        .color(p.accent)
                        .width(2.4_f32),
                );
                pu.vline(
                    VLine::new(dlabel.clone(), dl * fx)
                        .color(p.warn.gamma_multiply(0.5))
                        .style(LineStyle::dashed_dense()),
                );
                if let Some((x, y)) = best {
                    pu.points(
                        Points::new(
                            format!("lightest: {} at {}", mass(y), dloading(x)),
                            vec![[x * fx, y * fy]],
                        )
                        .radius(5.0_f32)
                        .color(p.good),
                    );
                }
                pu.points(
                    Points::new(dlabel.clone(), vec![[dl * fx, sol.gross_mass_kg * fy]])
                        .radius(6.5_f32)
                        .color(p.warn),
                );
            })
    });
    if let Some((x, y)) = best {
        let d = 100.0 * (sol.gross_mass_kg / y - 1.0);
        ui.label(
            RichText::new(format!(
                "Lightest aircraft: {} at {}. The design is {d:+.1}% from it.",
                mass(y),
                dloading(x),
            ))
            .small()
            .color(p.dim),
        );
    }
}

fn bar(ui: &mut egui::Ui, w: f32, f: f32, c: Color32, p: &theme::Pal) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 12.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 3.0, p.dim.gamma_multiply(0.2));
    ui.painter().rect_filled(
        egui::Rect::from_min_size(r.min, egui::vec2(r.width() * f.clamp(0.0, 1.0), r.height())),
        3.0,
        c,
    );
}

fn buildup(ui: &mut egui::Ui, s: &VtolSolution, pr: &VtolProject, p: &theme::Pal) {
    let battery = pr.masses.specific_fuel_consumption.is_none();
    let items = [
        ("Payload", s.payload_mass_kg, p.accent),
        ("Structure and systems", s.structure_mass_kg, p.dim),
        ("Powerplant", s.powerplant_mass_kg, p.bad),
        (
            if battery { "Battery" } else { "Fuel" },
            s.energy_mass_kg,
            p.warn,
        ),
    ];
    let total: f64 = items.iter().map(|x| x.1).sum::<f64>().max(1e-9);
    let half = (ui.available_width() - 10.0) / 2.0;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(half, 10.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                theme::card_frame(ui.ctx()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::card_title(
                        ui,
                        &format!("Mass buildup, gross {}", mass(s.gross_mass_kg)),
                    );
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 22.0),
                        egui::Sense::hover(),
                    );
                    let mut x = rect.left();
                    for (_, v, c) in &items {
                        let w = rect.width() * (*v / total) as f32;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(x, rect.top()),
                                egui::vec2(w, rect.height()),
                            ),
                            2.0,
                            *c,
                        );
                        x += w;
                    }
                    ui.add_space(6.0);
                    egui::Grid::new("vtol_mass_tbl")
                        .num_columns(4)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for (n, v, c) in &items {
                                ui.colored_label(*c, "\u{25A0}");
                                ui.label(*n);
                                ui.label(RichText::new(mass(*v)).strong());
                                ui.label(
                                    RichText::new(format!("{:.1}%", 100.0 * v / total))
                                        .color(p.dim),
                                );
                                ui.end_row();
                            }
                        });
                });
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(half, 10.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                theme::card_frame(ui.ctx()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::card_title(
                        ui,
                        "Power cases (installed = what the powerplant must supply)",
                    );
                    let maxp = s
                        .cases
                        .iter()
                        .map(|c| c.installed_power)
                        .fold(1e-9, f64::max);
                    egui::Grid::new("vtol_cases")
                        .num_columns(4)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            for h in ["Case", pload_axis().1, "Installed", ""] {
                                ui.label(RichText::new(h).small().color(p.dim));
                            }
                            ui.end_row();
                            for c in &s.cases {
                                let drv = c.name == s.driving_case;
                                let col = if drv { p.good } else { p.text };
                                ui.label(RichText::new(&c.name).color(col).strong());
                                let (k, _) = pload_axis();
                                let digits = if k == 1.0 { 0 } else { 3 };
                                ui.label(format!("{:.digits$}", c.power_per_weight * k));
                                ui.label(power(c.installed_power / 1000.0));
                                bar(
                                    ui,
                                    90.0,
                                    (c.installed_power / maxp) as f32,
                                    if drv { p.good } else { p.dim },
                                    p,
                                );
                                ui.end_row();
                            }
                        });
                });
            },
        );
    });
    ui.add_space(8.0);
    theme::card_frame(ui.ctx()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::card_title(ui, "Geometry and performance");
        let n = lift_rotor_count(pr);
        let mut rows: Vec<(&str, String)> = vec![
            ("Lifting rotors", format!("{n}")),
            (
                "Rotor radius",
                format!(
                    "{} (diameter {})",
                    length(s.rotor_radius_m),
                    length(2.0 * s.rotor_radius_m)
                ),
            ),
            ("Total disk area", area(s.disk_area_m2, 1)),
            (
                "Disk loading",
                if imperial() {
                    dloading(pr.disk_loading)
                } else {
                    format!(
                        "{:.0} N/m2 ({:.1} kg/m2)",
                        pr.disk_loading,
                        pr.disk_loading / 9.80665
                    )
                },
            ),
        ];
        if s.wing_area_m2 > 0.0 {
            rows.push(("Wing area", area(s.wing_area_m2, 2)));
            rows.push(("Cruise L/D", format!("{:.1}", s.cruise_lift_to_drag)));
        }
        rows.push((
            "Installed power",
            format!(
                "{} ({}, {})",
                power(s.installed_power_w / 1000.0),
                pload(s.installed_power_to_weight),
                s.driving_case
            ),
        ));
        rows.push(("Cruise shaft power", power(s.cruise_power_w / 1000.0)));
        rows.push(("Weight closure", format!("{} iterations", s.iterations)));
        egui::Grid::new("vtol_geom")
            .num_columns(4)
            .spacing([18.0, 6.0])
            .show(ui, |ui| {
                for (i, (k, v)) in rows.iter().enumerate() {
                    ui.label(RichText::new(*k).color(p.dim));
                    ui.label(RichText::new(v).strong());
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_are_saved_with_the_project_and_come_back() {
        let example = include_str!("../../../examples/class_transport.toml");
        let mut project = acd_core::Project::from_toml(example).unwrap();
        let mut st = State::default();
        st.adopt(&project);
        assert!(st.take_edit().is_none(), "loading a project is not an edit");
        st.proj.disk_loading = 612.0;
        st.edited = true;
        project.vtol = st.take_edit();
        let text = toml::to_string_pretty(&project).unwrap();
        let back = acd_core::Project::from_toml(&text).unwrap();
        let mut again = State::default();
        again.adopt(&back);
        assert_eq!(again.proj.disk_loading, 612.0);
        // another project, or an undo, must not keep these inputs
        project.vtol = None;
        again.sync(&project);
        assert_ne!(again.proj.disk_loading, 612.0);
    }

    #[test]
    fn unit_helpers_convert_and_label() {
        IMPERIAL.store(true, Ordering::Relaxed);
        assert_eq!(mass(1000.0), "2205 lb");
        assert_eq!(power(100.0), "134 hp");
        assert_eq!(dloading(500.0), "10.4 psf");
        assert_eq!(suffix_units(" m/s").1, " kt");
        assert!((suffix_units(" km").0 - 0.539957).abs() < 1e-5);
        IMPERIAL.store(false, Ordering::Relaxed);
        assert_eq!(mass(1000.0), "1000 kg");
        assert_eq!(suffix_units(" m/s").0, 1.0);
    }

    #[test]
    fn presets_size_and_sweep() {
        for (name, _, toml) in PRESETS {
            let p = VtolProject::from_toml(toml).unwrap();
            let s = size(&p).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(s.gross_mass_kg > 0.0 && s.rotor_radius_m > 0.0);
            assert!(disk_loading_sweep(&p, DL_LO, DL_HI, SWEEP_N).len() > SWEEP_N / 2);
        }
    }
}
