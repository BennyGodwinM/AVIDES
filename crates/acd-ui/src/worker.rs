//! One long-lived solve worker with a latest-wins request slot.
//!
//! The UI posts a `Request` whenever an input changes. The worker always solves the newest
//! request and drops older ones, so dragging a slider never queues stale solves. Each solve
//! itself is parallel (rayon) over the sweep grid and over the compared methods.

use acd_core::methods::Method;
use acd_core::{Project, Solution};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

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
    pending: Mutex<Option<Request>>,
    wake: Condvar,
}

pub struct Worker {
    slot: Arc<Slot>,
    pub rx: mpsc::Receiver<Response>,
}

impl Worker {
    pub fn spawn(ctx: eframe::egui::Context) -> Worker {
        let slot = Arc::new(Slot::default());
        let (tx, rx) = mpsc::channel();
        let s = slot.clone();
        std::thread::Builder::new()
            .name("solve-worker".into())
            .spawn(move || loop {
                let req = {
                    let mut g = s.pending.lock().unwrap();
                    while g.is_none() {
                        g = s.wake.wait(g).unwrap();
                    }
                    g.take().unwrap()
                };
                let t0 = Instant::now();
                let mut methods = vec![req.project.method];
                for m in req.overlay {
                    if !methods.contains(&m) {
                        methods.push(m);
                    }
                }
                let results = acd_core::solve::solve_methods(&req.project, &methods);
                if tx
                    .send(Response {
                        generation: req.generation,
                        results,
                        elapsed: t0.elapsed(),
                    })
                    .is_err()
                {
                    return;
                }
                ctx.request_repaint();
            })
            .expect("spawn solve worker");
        Worker { slot, rx }
    }

    /// Replace any pending request with this one.
    pub fn post(&self, r: Request) {
        *self.slot.pending.lock().unwrap() = Some(r);
        self.slot.wake.notify_one();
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
    pending: Mutex<Option<OmlRequest>>,
    wake: Condvar,
}

/// Latest-wins background worker for the Layout / OML tab, same scheme as [`Worker`].
pub struct OmlWorker {
    slot: Arc<OmlSlot>,
    pub rx: mpsc::Receiver<OmlResponse>,
}

impl OmlWorker {
    pub fn spawn(ctx: eframe::egui::Context) -> OmlWorker {
        let slot = Arc::new(OmlSlot::default());
        let (tx, rx) = mpsc::channel();
        let s = slot.clone();
        std::thread::Builder::new()
            .name("oml-worker".into())
            .spawn(move || loop {
                let req = {
                    let mut g = s.pending.lock().unwrap();
                    while g.is_none() {
                        g = s.wake.wait(g).unwrap();
                    }
                    g.take().unwrap()
                };
                let t0 = Instant::now();
                let design =
                    acd_oml::OmlInputs::from_solution(&req.project, &req.solution, req.overrides)
                        .map(|i| Box::new(acd_oml::design(&i)));
                if tx
                    .send(OmlResponse {
                        generation: req.generation,
                        design,
                        elapsed: t0.elapsed(),
                    })
                    .is_err()
                {
                    return;
                }
                ctx.request_repaint();
            })
            .expect("spawn oml worker");
        OmlWorker { slot, rx }
    }

    pub fn post(&self, r: OmlRequest) {
        *self.slot.pending.lock().unwrap() = Some(r);
        self.slot.wake.notify_one();
    }
}
