//! What a tool run actually executed (P-TOOLS-01): program, version, hashes of the program and of
//! every input, full command line, times and exit codes, so an external result can be checked and
//! run again. Also written as `avides-provenance.json` in the work directory, including for runs
//! that fail.

use crate::ToolId;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FILE_NAME: &str = "avides-provenance.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InputFile {
    pub name: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct StepRecord {
    pub label: String,
    /// Program followed by its arguments, exactly as started.
    pub argv: Vec<String>,
    /// SHA-256 of the program file; `None` if it could not be read.
    pub program_sha256: Option<String>,
    /// SHA-256 of the text fed to the program's standard input, if any.
    pub stdin_sha256: Option<String>,
    /// Variables added to the inherited environment (the inherited one is not recorded).
    pub env: Vec<(String, String)>,
    /// `None` while running, or when the step timed out, was cancelled or was killed.
    pub exit_code: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Provenance {
    pub tool: ToolId,
    pub avides_version: String,
    /// Run ID of the sizing solution the input was built from.
    pub avides_run_id: Option<String>,
    pub executable: PathBuf,
    pub executable_sha256: Option<String>,
    /// First line the program prints for its version flag; `None` if it has no such flag or did
    /// not answer.
    pub version: Option<String>,
    pub inputs: Vec<InputFile>,
    pub steps: Vec<StepRecord>,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub started_utc: String,
    pub finished_utc: Option<String>,
}

impl Provenance {
    /// Human-readable lines for the Tools tab, the command line and the clipboard.
    pub fn lines(&self) -> Vec<String> {
        let or = |x: &Option<String>| x.clone().unwrap_or_else(|| "not available".into());
        let mut v = vec![
            format!("tool: {} (AVIDES {})", self.tool, self.avides_version),
            format!("AVIDES run ID: {}", or(&self.avides_run_id)),
            format!("executable: {}", self.executable.display()),
            format!("executable sha256: {}", or(&self.executable_sha256)),
            format!(
                "version: {}",
                self.version.as_deref().unwrap_or("not reported")
            ),
            format!(
                "started {}, finished {}",
                self.started_utc,
                or(&self.finished_utc)
            ),
        ];
        for f in &self.inputs {
            v.push(format!("input {} sha256: {}", f.name, f.sha256));
        }
        for s in &self.steps {
            v.push(format!("step \"{}\": {}", s.label, s.argv.join(" ")));
            if let Some(h) = &s.stdin_sha256 {
                v.push(format!("  stdin sha256: {h}"));
            }
            for (k, val) in &s.env {
                v.push(format!("  env {k}={val}"));
            }
            if s.argv
                .first()
                .is_some_and(|p| Path::new(p) != self.executable)
            {
                v.push(format!("  program sha256: {}", or(&s.program_sha256)));
            }
            v.push(format!(
                "  exit code: {}",
                s.exit_code.map_or("none".to_string(), |c| c.to_string())
            ));
        }
        v
    }

    /// Write the record into the work directory. A failure to write does not stop the run.
    pub fn save(&self, dir: &Path) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join(FILE_NAME), t);
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256_text(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// SHA-256 of a file read in pieces (solvers can be large).
pub fn sha256_file(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        match f.read(&mut buf).ok()? {
            0 => return Some(hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

pub fn now_utc() -> String {
    utc(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()))
}

/// Unix seconds as `YYYY-MM-DDTHH:MM:SSZ`.
fn utc(secs: u64) -> String {
    let (days, s) = ((secs / 86_400) as i64, secs % 86_400);
    // civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn hashes_match_known_value() {
        // SHA-256 of "abc" (FIPS 180-2 appendix B.1)
        let want = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_text("abc"), want);
        let p = std::env::temp_dir().join(format!("acd-hash-{}", std::process::id()));
        std::fs::write(&p, "abc").unwrap();
        assert_eq!(sha256_file(&p).as_deref(), Some(want));
        let _ = std::fs::remove_file(&p);
    }
}
