//! One long-lived solve worker with a latest-wins request slot.
//!
//! The UI posts a `Request` whenever an input changes. The worker always solves the newest
//! request and drops older ones, so dragging a slider never queues stale solves. Each solve
//! itself is parallel (rayon) over the sweep grid and over the compared methods.

use acd_core::methods::Method;
use acd_core::{Project, Solution};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Condvar;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

pub struct Request {
    pub generation: u64,
    pub project: Project,
    /// Extra methods to solve for the overlay (the project's own method is always solved).
    pub overlay: Vec<Method>,
}

pub struct Response {
    pub generation: u64,
    /// Primary result first, then overlay results in request order.
    pub results: Vec<(Method, Solution)>,
    pub elapsed: Duration,
    /// True for the follow-up that adds the vortex-lattice stability cross-check to a live
    /// result (same generation, same numbers, `elapsed` of the live solve repeated).
    pub completed: bool,
}

#[derive(Default)]
struct Slot {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pending: Mutex<Option<Request>>,
    #[cfg(not(target_arch = "wasm32"))]
    wake: Condvar,
}

fn solve(req: Request) -> Response {
    let t0 = Instant::now();
    let mut methods = vec![req.project.method];
    for m in req.overlay {
        if !methods.contains(&m) {
            methods.push(m);
        }
    }
    // Live solve: no vortex-lattice cross-check (tens of ms); `complete` adds it afterwards.
    let results = acd_core::solve::solve_methods_live(&req.project, &methods);
    Response {
        generation: req.generation,
        results,
        elapsed: t0.elapsed(),
        completed: false,
    }
}

/// Add the stability cross-check to a live response (the diagram's Buildup card shows it).
#[cfg(not(target_arch = "wasm32"))]
fn complete(project: &Project, mut r: Response) -> Response {
    for (_, s) in &mut r.results {
        s.complete_stability(project);
    }
    r.completed = true;
    r
}

pub struct Worker {
    slot: Arc<Slot>,
    pub rx: mpsc::Receiver<Response>,
    #[cfg(target_arch = "wasm32")]
    tx: mpsc::Sender<Response>,
}

impl Worker {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn spawn(ctx: eframe::egui::Context) -> Worker {
        let slot = Arc::new(Slot::default());
        let (tx, rx) = mpsc::channel();
        let s = slot.clone();
        crate::plat::spawn("solve-worker", move || loop {
            let req = {
                let mut g = s.pending.lock().unwrap();
                while g.is_none() {
                    g = s.wake.wait(g).unwrap();
                }
                g.take().unwrap()
            };
            let project = req.project.clone();
            let live = solve(req);
            let (generation, elapsed) = (live.generation, live.elapsed);
            let has_vlm_work = project.stability.is_some();
            let results_for_completion = has_vlm_work.then(|| live.results.clone());
            if tx.send(live).is_err() {
                return;
            }
            ctx.request_repaint();
            // Finish the stability cross-check in the background, but only if no newer request
            // arrived meanwhile (it would be thrown away).
            if let Some(results) = results_for_completion {
                if s.pending.lock().unwrap().is_none() {
                    let done = complete(
                        &project,
                        Response {
                            generation,
                            results,
                            elapsed,
                            completed: false,
                        },
                    );
                    if tx.send(done).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        });
        Worker { slot, rx }
    }

    /// Browser build: no threads, so a request is solved right away on the UI thread.
    #[cfg(target_arch = "wasm32")]
    pub fn spawn(_ctx: eframe::egui::Context) -> Worker {
        let (tx, rx) = mpsc::channel();
        Worker {
            slot: Arc::new(Slot::default()),
            rx,
            tx,
        }
    }

    /// Replace any pending request with this one.
    pub fn post(&self, r: Request) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            *self.slot.pending.lock().unwrap() = Some(r);
            self.slot.wake.notify_one();
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = &self.slot;
            let _ = self.tx.send(solve(r));
        }
    }
}

/// Layout / OML design request: the solved project plus the designer's overrides.
pub struct OmlRequest {
    pub generation: u64,
    pub project: Project,
    pub solution: Solution,
    pub overrides: acd_oml::Overrides,
    /// Folder of the project file; `[oml] propeller` is read relative to it. None keeps discs.
    pub base_dir: Option<std::path::PathBuf>,
}

pub struct OmlResponse {
    pub generation: u64,
    /// `None` when the project has no feasible design point.
    pub design: Option<Box<acd_oml::Design>>,
    /// What the geometry check found on the design's exported mesh.
    pub issues: Vec<acd_oml::validity::MeshIssue>,
    pub elapsed: Duration,
}

#[derive(Default)]
struct OmlSlot {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pending: Mutex<Option<OmlRequest>>,
    #[cfg(not(target_arch = "wasm32"))]
    wake: Condvar,
}

/// Load the `[oml] propeller` file (a `prop.toml`, designed with `acd-prop`) and loft its blades
/// into the design. Without a known project folder the discs stay; a failure is added to the
/// design notes and also leaves the discs.
pub fn apply_propeller(d: &mut acd_oml::Design, base_dir: Option<&std::path::Path>) {
    let Some(rel) = d.inputs.overrides.propeller.clone() else {
        return;
    };
    let Some(base) = base_dir else {
        d.report.notes.push(format!(
            "Propeller blades `{rel}` not loaded: save the project to a file so its folder is known (rotor disks shown)."
        ));
        return;
    };
    let r = load_propeller(&base.join(&rel)).and_then(|set| d.set_propeller(set));
    if let Err(e) = r {
        d.report.notes.push(format!(
            "[oml] propeller `{rel}` not loaded: {e} (rotor disks shown)."
        ));
    }
}

/// Design the propeller in a `prop.toml` and return its blade stations for the OML.
pub fn load_propeller(path: &std::path::Path) -> Result<acd_oml::blades::BladeSet, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let f = acd_prop::config::PropFile::from_toml(&text).map_err(|e| e.to_string())?;
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let polar = f
        .polar(|p| std::fs::read_to_string(dir.join(p)))
        .map_err(|e| e.to_string())?;
    let r = acd_prop::analysis::analyze(&f, polar).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&acd_prop::export::blade_export(&r.design.propeller))
        .map_err(|e| e.to_string())?;
    acd_oml::blades::BladeSet::from_blade_json(&json)
}

fn oml_design(req: OmlRequest) -> OmlResponse {
    let t0 = Instant::now();
    let design =
        acd_oml::OmlInputs::from_solution(&req.project, &req.solution, req.overrides).map(|i| {
            let mut d = acd_oml::design(&i);
            apply_propeller(&mut d, req.base_dir.as_deref());
            Box::new(d)
        });
    let issues = design
        .as_ref()
        .map(|d| acd_oml::validity::check(&d.airframe))
        .unwrap_or_default();
    OmlResponse {
        issues,
        generation: req.generation,
        design,
        elapsed: t0.elapsed(),
    }
}

/// Latest-wins background worker for the Layout / OML tab, same scheme as [`Worker`]
/// (solved on the UI thread in the browser build, which has no threads).
pub struct OmlWorker {
    slot: Arc<OmlSlot>,
    pub rx: mpsc::Receiver<OmlResponse>,
    #[cfg(target_arch = "wasm32")]
    tx: mpsc::Sender<OmlResponse>,
}

impl OmlWorker {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn spawn(ctx: eframe::egui::Context) -> OmlWorker {
        let slot = Arc::new(OmlSlot::default());
        let (tx, rx) = mpsc::channel();
        let s = slot.clone();
        crate::plat::spawn("oml-worker", move || loop {
            let req = {
                let mut g = s.pending.lock().unwrap();
                while g.is_none() {
                    g = s.wake.wait(g).unwrap();
                }
                g.take().unwrap()
            };
            if tx.send(oml_design(req)).is_err() {
                return;
            }
            ctx.request_repaint();
        });
        OmlWorker { slot, rx }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn spawn(_ctx: eframe::egui::Context) -> OmlWorker {
        let (tx, rx) = mpsc::channel();
        OmlWorker {
            slot: Arc::new(OmlSlot::default()),
            rx,
            tx,
        }
    }

    pub fn post(&self, r: OmlRequest) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            *self.slot.pending.lock().unwrap() = Some(r);
            self.slot.wake.notify_one();
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = &self.slot;
            let _ = self.tx.send(oml_design(r));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acd_oml::{OmlInputs, Overrides};

    fn tiltrotor(propeller: Option<&str>) -> acd_oml::Design {
        let p = Project::from_toml(include_str!("../../../examples/layout_vtol_tiltrotor.toml"))
            .unwrap();
        let sol = acd_core::solve(&p);
        let ov = Overrides {
            propeller: propeller.map(String::from),
            ..Default::default()
        };
        acd_oml::design(&OmlInputs::from_solution(&p, &sol, ov).unwrap())
    }

    fn examples() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
    }

    #[test]
    fn propeller_file_lofts_blades_relative_to_the_project_folder() {
        let mut d = tiltrotor(Some("propeller/light_single.toml"));
        assert!(d.airframe.blades.is_none());
        apply_propeller(&mut d, Some(&examples()));
        let set = d.airframe.blades.as_ref().expect("blades loaded");
        assert!(set.sections.len() >= 2);
        assert!(d.report.notes.iter().any(|n| n.contains("lofted blades")));
        // The 2D views get a planform per blade.
        let r = &d.airframe.rotors[0];
        assert!(acd_oml::blades::planform(r, set, 0).len() >= 4);
    }

    #[test]
    fn unknown_project_folder_or_bad_file_keeps_discs_and_says_why() {
        let mut d = tiltrotor(Some("propeller/light_single.toml"));
        apply_propeller(&mut d, None);
        assert!(d.airframe.blades.is_none());
        assert!(d
            .report
            .notes
            .iter()
            .any(|n| n.contains("save the project")));
        let mut d = tiltrotor(Some("nope.toml"));
        apply_propeller(&mut d, Some(&examples()));
        assert!(d.airframe.blades.is_none());
        assert!(d.report.notes.iter().any(|n| n.contains("not loaded")));
        // No `[oml] propeller` at all: nothing happens, no note.
        let mut d = tiltrotor(None);
        let n = d.report.notes.len();
        apply_propeller(&mut d, None);
        assert_eq!(d.report.notes.len(), n);
    }
}
