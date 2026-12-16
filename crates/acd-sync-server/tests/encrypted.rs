//! Client-side encryption against the real server over HTTP: two devices, and the server's own files are
//! read back from disk to show they hold ciphertext only.

use acd_sync::http::HttpTransport;
use acd_sync::*;
use acd_sync_server::{auth, serve, App};
use std::fs;
use std::path::Path;
use std::sync::Arc;

const T0: u64 = 1_796_000_000;
const SECRET_LINE: &str = "customer_codename = \"PROJECT-BLUEBIRD\"";

fn w(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}
fn r(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}
/// Every file under `dir`, as bytes.
fn all_files(dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            all_files(&p, out);
        } else {
            out.push((p.display().to_string(), fs::read(&p).unwrap()));
        }
    }
}
fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn two_devices_encrypted_server_stores_only_ciphertext() {
    let data = tempfile::tempdir().unwrap();
    let (tok_a, tok_b) = (
        auth::issue(data.path(), "laptop").unwrap().1,
        auth::issue(data.path(), "ipad").unwrap().1,
    );
    let app = Arc::new(App::open(data.path().to_path_buf()).unwrap());
    let running = serve("127.0.0.1:0", app, 4).unwrap();
    let url = format!("http://{}", running.addr());
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ta, tb) = (
        HttpTransport::new(&url, &tok_a),
        HttpTransport::new(&url, &tok_b),
    );
    let weak = Some(KdfParams::TEST_ONLY_WEAK);
    let mut a = Workspace::open(da.path(), Some("laptop")).unwrap();
    a.enable_encryption("correct horse battery", weak).unwrap();
    let mut b = Workspace::open(db.path(), Some("ipad")).unwrap();
    b.enable_encryption("correct horse battery", weak).unwrap();

    let project = format!("mtow_kg = 5.0\n{SECRET_LINE}\n");
    w(da.path(), "projects/uav.avides", &project);
    w(
        da.path(),
        "presets/loiter.toml",
        "endurance_h = 2 # BLUEBIRD-PRESET\n",
    );
    let rep = a.push(&ta, T0).unwrap();
    assert_eq!(rep.count(Outcome::UploadedNew), 2);
    b.pull(&tb, T0).unwrap();
    assert_eq!(r(db.path(), "projects/uav.avides"), project);

    // Edit on B, conflicting edit on A.
    w(
        db.path(),
        "projects/uav.avides",
        "mtow_kg = 6.0 # BLUEBIRD-B\n",
    );
    b.push(&tb, T0 + 10).unwrap();
    w(
        da.path(),
        "projects/uav.avides",
        "mtow_kg = 7.0 # BLUEBIRD-A\n",
    );
    let rep = a.push(&ta, T0 + 20).unwrap();
    assert_eq!(rep.conflicts(), 1, "{:?}", rep.events);
    b.pull(&tb, T0 + 30).unwrap();
    assert_eq!(
        r(
            db.path(),
            "projects/uav (conflict from laptop, 2026-11-30).avides"
        ),
        "mtow_kg = 7.0 # BLUEBIRD-A\n"
    );

    // What the server actually stored: read every file in its data directory.
    let mut files = Vec::new();
    all_files(data.path(), &mut files);
    let mut content_files = 0;
    for (name, bytes) in &files {
        for needle in ["BLUEBIRD", "mtow_kg", "endurance_h", "customer_codename"] {
            assert!(
                !contains(bytes, needle.as_bytes()),
                "{name} contains plaintext {needle:?}"
            );
        }
        if name.replace('\\', "/").ends_with("/content") {
            content_files += 1;
            assert!(bytes.starts_with(b"AVIDES-ENCRYPTED v1\n"), "{name}");
        }
    }
    assert!(
        content_files >= 3,
        "expected the project, preset and conflict copy: {content_files}"
    );
    // Names and kinds are visible to the server (and documented as such).
    let listed = ta.list(0).unwrap();
    assert!(listed
        .items
        .iter()
        .any(|m| m.name == "uav" && m.kind == ItemKind::Project));

    // A wrong passphrase on a third device fails with a clear error and writes nothing.
    let dc = tempfile::tempdir().unwrap();
    let mut c = Workspace::open(dc.path(), Some("phone")).unwrap();
    c.enable_encryption("not the passphrase", weak).unwrap();
    let e = c.pull(&ta, T0).unwrap_err();
    assert!(matches!(e, SyncError::WrongPassphrase), "{e:?}");
    assert!(!dc.path().join("projects").exists());
}
