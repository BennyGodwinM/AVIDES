//! Child-process runner: streamed log capture, timeout, cancellation. `std::process` only.

use crate::error::ToolError;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Clone, Debug)]
pub struct RunSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// Text written to the child's stdin, which is then closed. `None`: stdin is null.
    pub stdin: Option<String>,
    pub timeout: Duration,
    /// Extra environment variables for the child (added to the inherited environment).
    pub env: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ending {
    Exited(Option<i32>),
    TimedOut,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct RunOutcome {
    pub ending: Ending,
    pub elapsed: Duration,
    /// All output lines (stdout and stderr interleaved in arrival order).
    pub log: Vec<String>,
}

impl RunOutcome {
    pub fn success(&self) -> bool {
        self.ending == Ending::Exited(Some(0))
    }
}

fn pump<R: Read + Send + 'static>(r: R, s: Stream, tx: mpsc::Sender<(Stream, String)>) {
    std::thread::spawn(move || {
        let mut rd = BufReader::new(r);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match rd.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf)
                        .trim_end_matches(['\n', '\r'])
                        .to_string();
                    if tx.send((s, line)).is_err() {
                        break;
                    }
                }
            }
        }
    });
}

fn spawn(spec: &RunSpec) -> Result<std::process::Child, ToolError> {
    let mut last = None;
    // A freshly written executable can briefly report "text file busy" (ETXTBSY) when another
    // thread forks at the same moment; retry a few times.
    for _ in 0..20 {
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .envs(spec.env.iter().map(|(k, v)| (k, v)))
            // Some programs (OpenFOAM) warn when $PWD is not the working directory.
            .env("PWD", &spec.cwd)
            .current_dir(&spec.cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(if spec.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            });
        // Own process group, so a timeout or cancel can stop mpirun / OpenFOAM wrappers and their
        // children together instead of orphaning them.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        acd_core::process::hide_console(&mut cmd);
        match cmd.spawn() {
            Ok(c) => return Ok(c),
            Err(e) if e.raw_os_error() == Some(26) => {
                last = Some(e);
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                return Err(ToolError::Spawn {
                    program: spec.program.clone(),
                    source: e,
                })
            }
        }
    }
    Err(ToolError::Spawn {
        program: spec.program.clone(),
        source: last.unwrap_or_else(|| std::io::Error::other("spawn failed")),
    })
}

/// Stop the child and everything it started: `taskkill /T` on Windows, a signal to the whole
/// process group on Unix (the child leads its own group, see `spawn`).
fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let _ = acd_core::process::hide_console(&mut Command::new("taskkill"))
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// Most output lines kept in the returned log; a long CFD run can print millions. The newest
/// lines are kept (every line still goes to `on_line`).
const MAX_LOG_LINES: usize = 20_000;

fn push_capped(log: &mut Vec<String>, line: String) {
    if log.len() >= MAX_LOG_LINES {
        log.drain(..MAX_LOG_LINES / 2);
        log.insert(0, "[earlier output omitted]".to_string());
    }
    log.push(line);
}

/// Run a child process to completion, timeout or cancellation, calling `on_line` for each
/// output line on the calling thread. The child is killed on timeout/cancel.
pub fn run_process(
    spec: &RunSpec,
    cancel: &AtomicBool,
    mut on_line: impl FnMut(Stream, &str),
) -> Result<RunOutcome, ToolError> {
    let t0 = Instant::now();
    let mut child = spawn(spec)?;
    let (tx, rx) = mpsc::channel();
    if let Some(o) = child.stdout.take() {
        pump(o, Stream::Stdout, tx.clone());
    }
    if let Some(e) = child.stderr.take() {
        pump(e, Stream::Stderr, tx.clone());
    }
    drop(tx);
    if let (Some(text), Some(mut si)) = (spec.stdin.clone(), child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = si.write_all(text.as_bytes());
        });
    }
    let mut log = Vec::new();
    let mut ending: Option<Ending> = None;
    let mut handle = |m: (Stream, String), log: &mut Vec<String>| {
        on_line(m.0, &m.1);
        push_capped(log, m.1);
    };
    loop {
        while let Ok(m) = rx.try_recv() {
            handle(m, &mut log);
        }
        if cancel.load(Ordering::Relaxed) {
            kill_tree(&mut child);
            ending = Some(Ending::Cancelled);
        } else if t0.elapsed() >= spec.timeout {
            kill_tree(&mut child);
            ending = Some(Ending::TimedOut);
        } else {
            match child.try_wait() {
                Ok(Some(st)) => ending = Some(Ending::Exited(st.code())),
                Ok(None) => {}
                Err(e) => {
                    kill_tree(&mut child);
                    let _ = child.wait();
                    return Err(ToolError::io("waiting for child", e));
                }
            }
        }
        if ending.is_some() {
            break;
        }
        if let Ok(m) = rx.recv_timeout(Duration::from_millis(15)) {
            handle(m, &mut log);
        }
    }
    let _ = child.wait();
    // Drain what the readers still hold (bounded: grandchildren may keep pipes open).
    let drain_until = Instant::now() + Duration::from_millis(400);
    while Instant::now() < drain_until {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(m) => handle(m, &mut log),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if matches!(ending, Some(Ending::Exited(_))) {
                    break;
                }
            }
        }
    }
    Ok(RunOutcome {
        ending: ending.unwrap_or(Ending::Exited(None)),
        elapsed: t0.elapsed(),
        log,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A timeout must stop the grandchildren too (mpirun / OpenFOAM wrappers start their own).
    #[test]
    fn timeout_kills_the_whole_process_group() {
        let spec = RunSpec {
            program: "sh".into(),
            args: vec!["-c".into(), "sleep 61.37 & sleep 61.37; wait".into()],
            cwd: std::env::temp_dir(),
            stdin: None,
            timeout: Duration::from_millis(500),
            env: vec![],
        };
        let out = run_process(&spec, &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(out.ending, Ending::TimedOut);
        std::thread::sleep(Duration::from_millis(300));
        let left = Command::new("pgrep")
            .args(["-f", "sleep 61.37"])
            .output()
            .map(|o| o.stdout.len())
            .unwrap_or(0);
        assert_eq!(left, 0, "grandchild sleep survived the timeout");
    }

    #[test]
    fn log_is_capped_and_keeps_the_newest_lines() {
        let mut log = Vec::new();
        for i in 0..(MAX_LOG_LINES * 2 + 5) {
            push_capped(&mut log, i.to_string());
        }
        assert!(log.len() <= MAX_LOG_LINES);
        assert_eq!(log.last().unwrap(), &(MAX_LOG_LINES * 2 + 4).to_string());
        assert_eq!(log[0], "[earlier output omitted]");
    }
}
