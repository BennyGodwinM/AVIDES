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
        log.push(m.1);
    };
    loop {
        while let Ok(m) = rx.try_recv() {
            handle(m, &mut log);
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            ending = Some(Ending::Cancelled);
        } else if t0.elapsed() >= spec.timeout {
            let _ = child.kill();
            ending = Some(Ending::TimedOut);
        } else if let Some(st) = child
            .try_wait()
            .map_err(|e| ToolError::io("waiting for child", e))?
        {
            ending = Some(Ending::Exited(st.code()));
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
