//! Two simulated devices against the real server over HTTP: push, pull, a conflict, a delete and a
//! settings merge. Run with `--nocapture` to see the transcript.

use acd_sync::http::HttpTransport;
use acd_sync::*;
use acd_sync_server::{auth, serve, App};
use std::fs;
use std::path::Path;
use std::sync::Arc;

const T0: u64 = 1_796_000_000; // 2026-11-30

fn w(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}
fn r(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}
fn show(who: &str, what: &str, rep: &Report) {
    println!("[{who}] {what}");
    for e in &rep.events {
        println!("    {e}");
    }
}

#[test]
fn two_devices_end_to_end() {
    let data = tempfile::tempdir().unwrap();
    let (tok_a, tok_b) = (
        auth::issue(data.path(), "laptop").unwrap().1,
        auth::issue(data.path(), "ipad").unwrap().1,
    );
    let app = Arc::new(App::open(data.path().to_path_buf()).unwrap());
    let running = serve("127.0.0.1:0", app, 4).unwrap();
    let url = format!("http://{}", running.addr());
    println!("server on {url}");

    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (ta, tb) = (
        HttpTransport::new(&url, &tok_a),
        HttpTransport::new(&url, &tok_b),
    );
    let mut a = Workspace::open(da.path(), Some("laptop")).unwrap();
    let mut b = Workspace::open(db.path(), Some("ipad")).unwrap();

    // Bad token is refused.
    let bad = HttpTransport::new(&url, "avs_wrong");
    assert!(matches!(bad.list(0), Err(SyncError::Unauthorized)));
    assert!(matches!(
        HttpTransport::new(&url, "").list(0),
        Err(SyncError::Unauthorized)
    ));

    // 1. push from the laptop, pull on the iPad.
    w(da.path(), "projects/uav.avides", "mtow_kg = 5.0\n");
    w(da.path(), "presets/loiter.toml", "endurance_h = 2\n");
    w(
        da.path(),
        "settings.json",
        &settings::set_key("", "theme", "dark".into(), 100).unwrap(),
    );
    let rep = a.push(&ta, T0).unwrap();
    show("laptop", "push", &rep);
    assert_eq!(rep.count(Outcome::UploadedNew), 3);
    let rep = b.pull(&tb, T0).unwrap();
    show("ipad", "pull", &rep);
    assert_eq!(r(db.path(), "projects/uav.avides"), "mtow_kg = 5.0\n");
    assert_eq!(r(db.path(), "presets/loiter.toml"), "endurance_h = 2\n");

    // 2. both edit the project; laptop pushes first, the iPad pushes against an old revision.
    w(da.path(), "projects/uav.avides", "mtow_kg = 5.5\n");
    show("laptop", "push", &a.push(&ta, T0 + 60).unwrap());
    w(db.path(), "projects/uav.avides", "mtow_kg = 6.0\n");
    let rep = b.push(&tb, T0 + 120).unwrap();
    show("ipad", "push (stale base revision)", &rep);
    assert_eq!(rep.conflicts(), 1);
    assert_eq!(r(db.path(), "projects/uav.avides"), "mtow_kg = 5.5\n");
    let copy = "projects/uav (conflict from ipad, 2026-11-30).avides";
    assert_eq!(r(db.path(), copy), "mtow_kg = 6.0\n");
    show("laptop", "pull", &a.pull(&ta, T0 + 130).unwrap());
    assert_eq!(r(da.path(), copy), "mtow_kg = 6.0\n");
    println!("[laptop] status after pull:");
    for s in a.status(&ta).unwrap() {
        println!("    {:<60} {}", s.path, s.action);
    }

    // 3. delete the preset on the laptop.
    fs::remove_file(da.path().join("presets/loiter.toml")).unwrap();
    show("laptop", "push (delete)", &a.push(&ta, T0 + 200).unwrap());
    let rep = b.pull(&tb, T0 + 210).unwrap();
    show("ipad", "pull", &rep);
    assert!(!db.path().join("presets/loiter.toml").exists());

    // 4. settings: different keys on each device merge, same key resolved by latest write.
    w(
        da.path(),
        "settings.json",
        &settings::set_key(&r(da.path(), "settings.json"), "theme", "light".into(), 300).unwrap(),
    );
    w(
        db.path(),
        "settings.json",
        &settings::set_key(
            &r(db.path(), "settings.json"),
            "units",
            "imperial".into(),
            250,
        )
        .unwrap(),
    );
    show("laptop", "push", &a.push(&ta, T0 + 300).unwrap());
    let rep = b.push(&tb, T0 + 310).unwrap();
    show("ipad", "push (settings merge)", &rep);
    assert_eq!(rep.conflicts(), 0);
    show("laptop", "pull", &a.pull(&ta, T0 + 320).unwrap());
    let s = settings::parse(&r(da.path(), "settings.json")).unwrap();
    assert_eq!(s["theme"].value, "light");
    assert_eq!(s["units"].value, "imperial");
    assert_eq!(r(da.path(), "settings.json"), r(db.path(), "settings.json"));

    // Both devices settle: nothing left to do.
    for (ws, t) in [(&mut a, &ta), (&mut b, &tb)] {
        ws.pull(t, T0 + 400).unwrap();
        ws.push(t, T0 + 400).unwrap();
        assert!(ws
            .status(t)
            .unwrap()
            .iter()
            .all(|s| s.action == engine::Action::UpToDate));
    }
    assert_eq!(
        fs::read_dir(da.path().join("projects")).unwrap().count(),
        fs::read_dir(db.path().join("projects")).unwrap().count()
    );

    // The store is plain files on disk (inspectable), and a revoked token stops working at once.
    assert!(data.path().join("items").is_dir());
    let id = auth::list(data.path())[0].id.clone();
    assert!(auth::revoke(data.path(), &id).unwrap());
    assert!(matches!(ta.list(0), Err(SyncError::Unauthorized)));
    running.stop();
}

#[test]
fn server_rules() {
    let data = tempfile::tempdir().unwrap();
    let tok = auth::issue(data.path(), "t").unwrap().1;
    let app = Arc::new(App::open(data.path().to_path_buf()).unwrap());
    let running = serve("127.0.0.1:0", app, 2).unwrap();
    let t = HttpTransport::new(&format!("http://{}", running.addr()), &tok);
    let req = |base: Option<u64>, c: &str| PutRequest {
        kind: ItemKind::Project,
        name: "p".into(),
        base_revision: base,
        content: c.into(),
    };
    let m = t.put("abc", &req(None, "one")).unwrap();
    assert_eq!((m.revision, m.hash.len()), (1, 64));
    // Stale base revision and duplicate create are both 409 with the server's meta.
    assert!(
        matches!(t.put("abc", &req(Some(7), "x")), Err(SyncError::Conflict(c)) if c.revision == 1)
    );
    assert!(matches!(
        t.put("abc", &req(None, "x")),
        Err(SyncError::Conflict(_))
    ));
    assert!(matches!(t.get("missing"), Err(SyncError::NotFound)));
    // Path traversal never reaches the store.
    assert!(t.put("../evil", &req(None, "x")).is_err());
    assert!(matches!(t.delete("abc", 9), Err(SyncError::Conflict(_))));
    let d = t.delete("abc", 1).unwrap();
    assert!(d.deleted && d.revision == 2);
    assert!(t.get("abc").unwrap().meta.deleted);
    // Cursor semantics.
    let l = t.list(0).unwrap();
    assert_eq!(l.items.len(), 1);
    assert!(t.list(l.cursor).unwrap().items.is_empty());
    running.stop();
}
