//! Background optimizer API for the UI: progress events, live design point and cancellation.
//!
//! [`run_live`] starts `python -m acd_mdo --stdin --live` and blocks the calling thread (call it
//! from a worker thread). The engine streams one JSON event per line on stderr, which are parsed
//! into [`Progress`] and handed to the callback on the calling thread. Setting the `cancel` flag
//! asks the engine to stop; it exits cleanly within a fraction of a second and the call returns
//! [`MdoError::Cancelled`]. A run that has not stopped five seconds after the request is killed.

use crate::{command, request, EngineConfig, MdoError};
use acd_core::solve::Solution;
use acd_core::Project;
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use web_time::Instant;

const PREFIX: &str = "ACD-PROGRESS ";
/// How long a cancelled run may take to stop before the process is killed.
pub const CANCEL_GRACE: Duration = Duration::from_secs(5);

/// How long to wait for the output pipes to close after the engine process has exited.
const PIPE_GRACE: Duration = Duration::from_millis(1500);

/// Kill the engine and its worker processes (a plain `kill` leaves the optimizer's pool workers running on Windows).
fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let mut taskkill = std::process::Command::new("taskkill");
        let _ = acd_core::process::hide_console(&mut taskkill)
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// One progress event from the engine. `seconds` is the time since the run started.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Progress {
    /// A new stage began (`optimize`, `multistart`, `analysis`, `derivative check`, `parametric study`, `pareto front`).
    Stage {
        name: String,
        index: usize,
        total: usize,
        seconds: f64,
    },
    /// One objective evaluation (throttled to about 10 per second): the current design point.
    Iteration {
        n: u64,
        objective: f64,
        #[serde(default)]
        ws: Option<f64>,
        #[serde(default)]
        loading: Option<f64>,
        #[serde(default)]
        stage: String,
        seconds: f64,
    },
    /// `done` of `total` parallel jobs of the current stage finished.
    Jobs {
        done: usize,
        total: usize,
        #[serde(default)]
        stage: String,
        seconds: f64,
    },
    /// The optimum of the main solve, available before the studies and checks finish (W/S in N/m2).
    Design {
        ws: f64,
        loading: f64,
        w0: f64,
        status: String,
        seconds: f64,
    },
    Done {
        seconds: f64,
    },
}

enum Msg {
    Event(Progress),
}

/// Run the OpenMDAO engine in the background-friendly mode. `on_event` is called on this thread.
#[allow(clippy::too_many_arguments)]
pub fn run_live(
    project: &Project,
    options: serde_json::Value,
    reference: Option<&Solution>,
    out: Option<&Path>,
    units: Option<&str>,
    cfg: &EngineConfig,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(Progress),
) -> Result<serde_json::Value, MdoError> {
    let baked = crate::baked_feed(project);
    let feed_note = baked.as_ref().map(|b| b.1.clone());
    let project = baked.as_ref().map_or(project, |b| &b.0);
    let mut options = options;
    let (native, note) = crate::choose_engine(project, &mut options)?;
    if native {
        let started = Instant::now();
        let mut cb = |n: usize, f: f64, ws: f64, loading: f64| {
            on_event(Progress::Iteration {
                n: n as u64,
                objective: f,
                ws: Some(ws),
                loading: Some(loading),
                stage: "optimize".into(),
                seconds: started.elapsed().as_secs_f64(),
            });
            !cancel.load(Ordering::Relaxed)
        };
        let mut r = crate::native::run_native(project, &options, Some(&mut cb))?;
        r["summary_text"] =
            crate::outputs::summary(&r, &project.name, crate::native_units(project, units)).into();
        let d = &r["design"];
        on_event(Progress::Design {
            ws: d["ws"].as_f64().unwrap_or(0.0),
            loading: d["loading"].as_f64().unwrap_or(0.0),
            w0: d["w0"].as_f64().unwrap_or(0.0),
            status: r["status"].as_str().unwrap_or("").into(),
            seconds: started.elapsed().as_secs_f64(),
        });
        on_event(Progress::Done {
            seconds: started.elapsed().as_secs_f64(),
        });
        return Ok(crate::tag_feed(r, feed_note));
    }
    let (mut cmd, py) = command(cfg)?;
    let mut body = serde_json::to_vec(&request(project, options, reference, out, units))
        .map_err(|e| MdoError::Output(e.to_string()))?;
    body.push(b'\n');
    let mut child = cmd
        .args(["-m", "acd_mdo", "--stdin", "--live"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| MdoError::Spawn(py.clone(), e))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    stdin
        .write_all(&body)
        .and_then(|_| stdin.flush())
        .map_err(|e| MdoError::Spawn(py.clone(), e))?;

    let stdout = child.stdout.take().expect("piped stdout");
    let (out_tx, out_rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        // The engine ends its single JSON result with a newline, so read one line instead of waiting for EOF:
        // worker processes that outlive the engine can hold the pipe open long after the result is complete.
        let mut s = String::new();
        let _ = BufReader::new(stdout).read_line(&mut s);
        let _ = out_tx.send(s);
    });
    let stderr = child.stderr.take().expect("piped stderr");
    let (tx, rx) = mpsc::channel::<Msg>();
    let (err_tx, err_rx) = mpsc::channel::<Vec<String>>();
    std::thread::spawn(move || {
        let mut other = Vec::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            match line
                .strip_prefix(PREFIX)
                .map(serde_json::from_str::<Progress>)
            {
                Some(Ok(p)) => {
                    let _ = tx.send(Msg::Event(p));
                }
                Some(Err(_)) => {}
                None => other.push(line),
            }
        }
        let _ = err_tx.send(other);
    });

    let mut cancel_sent: Option<Instant> = None;
    let status = loop {
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(Msg::Event(p)) => on_event(p),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(Duration::from_millis(40))
            }
        }
        if cancel.load(Ordering::Relaxed) && cancel_sent.is_none() {
            let _ = stdin.write_all(b"cancel\n").and_then(|_| stdin.flush());
            cancel_sent = Some(Instant::now());
        }
        if cancel_sent.is_some_and(|t| t.elapsed() > CANCEL_GRACE) {
            kill_tree(&mut child);
        }
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {}
            Err(e) => return Err(MdoError::Spawn(py, e)),
        }
    };
    drop(stdin);
    // A worker process that outlives the engine can keep the pipes open, so never wait for them without a limit.
    let stdout = out_rx.recv_timeout(PIPE_GRACE).unwrap_or_default();
    let other = err_rx
        .recv_timeout(Duration::from_millis(300))
        .unwrap_or_default();
    while let Ok(Msg::Event(p)) = rx.try_recv() {
        on_event(p);
    }
    let value: Result<serde_json::Value, _> = serde_json::from_str(stdout.trim());
    match value {
        Ok(v) if v.get("cancelled").and_then(|c| c.as_bool()) == Some(true) => {
            Err(MdoError::Cancelled)
        }
        Ok(v) => match v.get("error").and_then(|e| e.as_str()) {
            Some(e) => Err(MdoError::Engine(e.to_string())),
            None => Ok(crate::tag_feed(crate::with_note(v, note), feed_note)),
        },
        Err(_) if cancel.load(Ordering::Relaxed) => Err(MdoError::Cancelled),
        Err(_) => {
            let tail = other
                .iter()
                .rev()
                .take(12)
                .rev()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            Err(MdoError::Engine(if tail.is_empty() {
                format!("exit status {status}")
            } else {
                tail
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_parse() {
        let p: Progress = serde_json::from_str(r#"{"event":"iteration","n":3,"objective":1.5,"ws":2000.0,"loading":0.4,"stage":"optimize","seconds":0.5}"#).unwrap();
        assert_eq!(
            p,
            Progress::Iteration {
                n: 3,
                objective: 1.5,
                ws: Some(2000.0),
                loading: Some(0.4),
                stage: "optimize".into(),
                seconds: 0.5
            }
        );
        let s: Progress = serde_json::from_str(
            r#"{"event":"stage","name":"pareto front","index":4,"total":5,"seconds":2.0}"#,
        )
        .unwrap();
        assert!(matches!(
            s,
            Progress::Stage {
                index: 4,
                total: 5,
                ..
            }
        ));
        let j: Progress = serde_json::from_str(
            r#"{"event":"jobs","stage":"multistart","done":2,"total":8,"seconds":1.0}"#,
        )
        .unwrap();
        assert!(matches!(
            j,
            Progress::Jobs {
                done: 2,
                total: 8,
                ..
            }
        ));
    }
}
