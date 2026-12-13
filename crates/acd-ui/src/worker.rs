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
    let results = acd_core::solve::solve_methods(&req.project, &methods);
    Response {
        generation: req.generation,
        results,
        elapsed: t0.elapsed(),
    }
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
            if tx.send(solve(req)).is_err() {
                return;
            }
            ctx.request_repaint();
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
}

pub struct OmlResponse {
    pub generation: u64,
    /// `None` when the project has no feasible design point.
    pub design: Option<Box<acd_oml::Design>>,
    pub elapsed: Duration,
}

#[derive(Default)]
struct OmlSlot {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pending: Mutex<Option<OmlRequest>>,
    #[cfg(not(target_arch = "wasm32"))]
    wake: Condvar,
}

fn oml_design(req: OmlRequest) -> OmlResponse {
    let t0 = Instant::now();
    let design = acd_oml::OmlInputs::from_solution(&req.project, &req.solution, req.overrides)
        .map(|i| Box::new(acd_oml::design(&i)));
    OmlResponse {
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
