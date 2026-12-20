//! Frame diagnostics: how long recent frames took on the CPU, and how often the app repaints while idle.
//!
//! The meter reads the frame time eframe already measures (no extra repaints), so looking at it does
//! not change what it shows.

use eframe::egui;
use std::collections::VecDeque;

/// Frames kept for the percentiles.
const KEEP: usize = 120;

#[derive(Default)]
pub struct Meter {
    /// CPU time of the last frames, in milliseconds (oldest first).
    ms: VecDeque<f32>,
    pub open: bool,
}

/// Percentiles over the kept frames.
#[derive(Debug, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub p50: f32,
    pub p95: f32,
    pub max: f32,
}

impl Meter {
    pub fn new(open: bool) -> Self {
        Meter {
            open,
            ..Default::default()
        }
    }

    /// Record the CPU time (seconds) of the previous frame, as reported by eframe.
    pub fn push(&mut self, cpu_seconds: Option<f32>) {
        if let Some(s) = cpu_seconds {
            if self.ms.len() == KEEP {
                self.ms.pop_front();
            }
            self.ms.push_back(s * 1000.0);
        }
    }

    pub fn summary(&self) -> Option<Summary> {
        if self.ms.is_empty() {
            return None;
        }
        let mut v: Vec<f32> = self.ms.iter().copied().collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let at = |q: f32| v[(((v.len() - 1) as f32) * q).round() as usize];
        Some(Summary {
            frames: v.len(),
            p50: at(0.5),
            p95: at(0.95),
            max: *v.last().unwrap(),
        })
    }

    /// The diagnostics window (palette: "Frame diagnostics").
    pub fn show(&mut self, ctx: &egui::Context, solve_ms: f64, threads: usize) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Frame diagnostics")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| match self.summary() {
                Some(s) => {
                    ui.label(format!("Last {} frames, CPU time per frame:", s.frames));
                    ui.monospace(format!(
                        "median {:.2} ms   95th percentile {:.2} ms   worst {:.2} ms",
                        s.p50, s.p95, s.max
                    ));
                    ui.add_space(4.0);
                    ui.label(format!("Live solve: {solve_ms:.2} ms on {threads} threads"));
                    ui.weak("Frames are only drawn when something changes, so idle time is not counted.");
                }
                None => {
                    ui.label("No frame timings yet.");
                }
            });
        self.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_over_a_known_series() {
        let mut m = Meter::default();
        for i in 1..=100 {
            m.push(Some(i as f32 / 1000.0));
        }
        let s = m.summary().unwrap();
        assert_eq!(s.frames, 100);
        assert!((s.p50 - 50.0).abs() <= 1.0, "{}", s.p50);
        assert!((s.p95 - 95.0).abs() <= 1.0, "{}", s.p95);
        assert!((s.max - 100.0).abs() < 1e-3);
    }

    #[test]
    fn keeps_only_the_last_frames() {
        let mut m = Meter::default();
        for _ in 0..500 {
            m.push(Some(0.001));
        }
        assert_eq!(m.summary().unwrap().frames, KEEP);
        assert!(Meter::default().summary().is_none());
    }
}
