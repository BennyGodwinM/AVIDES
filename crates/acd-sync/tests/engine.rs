use acd_sync::engine::Action;
use acd_sync::*;
use std::fs;
use std::path::Path;

const T0: u64 = 1_796_000_000; // 2026-11-30

fn w(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}
fn r(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}
fn dev(dir: &Path, name: &str) -> Workspace {
    Workspace::open(dir, Some(name)).unwrap()
}

#[test]
fn push_pull_roundtrip_and_status() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", "mtow = 5\n");
    let mut wa = dev(a.path(), "laptop");
    assert_eq!(wa.status(&srv).unwrap()[0].action, Action::UploadNew);
    let rep = wa.push(&srv, T0).unwrap();
    assert_eq!(rep.count(Outcome::UploadedNew), 1);
    assert!(wa
        .status(&srv)
        .unwrap()
        .iter()
        .all(|s| s.action == Action::UpToDate));

    let mut wb = dev(b.path(), "ipad");
    assert_eq!(wb.status(&srv).unwrap()[0].action, Action::DownloadNew);
    wb.pull(&srv, T0).unwrap();
    assert_eq!(r(b.path(), "projects/uav.avides"), "mtow = 5\n");
    assert!(wb.push(&srv, T0).unwrap().events.is_empty());
    assert!(wb.pull(&srv, T0).unwrap().events.is_empty());
}

#[test]
fn both_edit_keeps_both_with_named_copy() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", "v1\n");
    let mut wa = dev(a.path(), "laptop");
    wa.push(&srv, T0).unwrap();
    let mut wb = dev(b.path(), "ipad");
    wb.pull(&srv, T0).unwrap();

    w(a.path(), "projects/uav.avides", "from laptop\n");
    wa.push(&srv, T0).unwrap();
    w(b.path(), "projects/uav.avides", "from ipad\n");
    let rep = wb.push(&srv, T0 + 5).unwrap();
    assert_eq!(rep.conflicts(), 1, "{:?}", rep.events);
    assert_eq!(r(b.path(), "projects/uav.avides"), "from laptop\n");
    let copy = "projects/uav (conflict from ipad, 2026-11-30).avides";
    assert_eq!(r(b.path(), copy), "from ipad\n");
    wa.pull(&srv, T0 + 6).unwrap();
    assert_eq!(r(a.path(), copy), "from ipad\n");
    assert_eq!(r(a.path(), "projects/uav.avides"), "from laptop\n");
}

#[test]
fn pull_with_local_edit_also_makes_copy() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "presets/p.toml", "x = 1\n");
    let mut wa = dev(a.path(), "laptop");
    wa.push(&srv, T0).unwrap();
    let mut wb = dev(b.path(), "ipad");
    wb.pull(&srv, T0).unwrap();
    w(a.path(), "presets/p.toml", "x = 2\n");
    wa.push(&srv, T0).unwrap();
    w(b.path(), "presets/p.toml", "x = 3\n");
    let rep = wb.pull(&srv, T0).unwrap();
    assert_eq!(rep.conflicts(), 1);
    assert_eq!(r(b.path(), "presets/p.toml"), "x = 2\n");
    assert_eq!(
        r(b.path(), "presets/p (conflict from ipad, 2026-11-30).toml"),
        "x = 3\n"
    );
}

#[test]
fn delete_propagates_and_edit_beats_delete() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/x.avides", "1\n");
    w(a.path(), "projects/y.avides", "1\n");
    let mut wa = dev(a.path(), "laptop");
    wa.push(&srv, T0).unwrap();
    let mut wb = dev(b.path(), "ipad");
    wb.pull(&srv, T0).unwrap();

    fs::remove_file(a.path().join("projects/x.avides")).unwrap();
    assert_eq!(wa.push(&srv, T0).unwrap().count(Outcome::DeletedRemote), 1);
    assert_eq!(wb.pull(&srv, T0).unwrap().count(Outcome::DeletedLocal), 1);
    assert!(!b.path().join("projects/x.avides").exists());

    // Laptop deletes y while the ipad edits it: the edit survives.
    fs::remove_file(a.path().join("projects/y.avides")).unwrap();
    w(b.path(), "projects/y.avides", "edited\n");
    wb.push(&srv, T0).unwrap();
    let rep = wa.push(&srv, T0).unwrap();
    assert_eq!(rep.count(Outcome::Restored), 1, "{:?}", rep.events);
    assert_eq!(r(a.path(), "projects/y.avides"), "edited\n");

    // Server deleted, local edited: kept and re-uploaded as a new item.
    fs::remove_file(b.path().join("projects/y.avides")).unwrap();
    wb.push(&srv, T0).unwrap();
    w(a.path(), "projects/y.avides", "edited again\n");
    let rep = wa.pull(&srv, T0).unwrap();
    assert_eq!(rep.count(Outcome::KeptLocal), 1);
    assert_eq!(wa.push(&srv, T0).unwrap().count(Outcome::UploadedNew), 1);
    wb.pull(&srv, T0).unwrap();
    assert_eq!(r(b.path(), "projects/y.avides"), "edited again\n");
}

#[test]
fn settings_merge_per_key() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let set = |d: &Path, k: &str, v: serde_json::Value, t: u64| {
        let old = fs::read_to_string(d.join("settings.json")).unwrap_or_default();
        w(
            d,
            "settings.json",
            &settings::set_key(&old, k, v, t).unwrap(),
        );
    };
    set(a.path(), "theme", "dark".into(), 100);
    let mut wa = dev(a.path(), "laptop");
    wa.push(&srv, T0).unwrap();
    let mut wb = dev(b.path(), "ipad");
    wb.pull(&srv, T0).unwrap();

    set(a.path(), "theme", "light".into(), 200);
    set(b.path(), "units", "imperial".into(), 150);
    wa.push(&srv, T0).unwrap();
    let rep = wb.push(&srv, T0).unwrap();
    assert_eq!(rep.conflicts(), 0);
    assert_eq!(rep.count(Outcome::Merged), 1, "{:?}", rep.events);
    wa.pull(&srv, T0).unwrap();
    let (sa, sb) = (r(a.path(), "settings.json"), r(b.path(), "settings.json"));
    assert_eq!(sa, sb);
    let m = settings::parse(&sa).unwrap();
    assert_eq!(m["theme"].value, "light");
    assert_eq!(m["units"].value, "imperial");
}

#[test]
fn two_new_settings_files_merge_and_same_name_projects_do_not_clobber() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(
        a.path(),
        "settings.json",
        &settings::set_key("", "theme", "dark".into(), 1).unwrap(),
    );
    w(
        b.path(),
        "settings.json",
        &settings::set_key("", "units", "si".into(), 2).unwrap(),
    );
    w(a.path(), "projects/p.avides", "A\n");
    w(b.path(), "projects/p.avides", "B\n");
    let (mut wa, mut wb) = (dev(a.path(), "laptop"), dev(b.path(), "ipad"));
    wa.push(&srv, T0).unwrap();
    wb.push(&srv, T0).unwrap();
    wb.pull(&srv, T0).unwrap();
    wa.pull(&srv, T0).unwrap();
    wb.push(&srv, T0).unwrap();
    wa.pull(&srv, T0).unwrap();
    assert_eq!(
        settings::parse(&r(a.path(), "settings.json"))
            .unwrap()
            .len(),
        2
    );
    assert_eq!(r(a.path(), "settings.json"), r(b.path(), "settings.json"));
    // Neither device lost its project text.
    let all: Vec<String> = ["projects/p.avides", "projects/p 2.avides"]
        .iter()
        .filter_map(|p| fs::read_to_string(a.path().join(p)).ok())
        .collect();
    assert!(
        all.contains(&"A\n".to_string()) && all.contains(&"B\n".to_string()),
        "{all:?}"
    );
}
