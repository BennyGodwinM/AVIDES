//! Client-side encryption through the engine, against the in-memory server (same rules as the real one).
use acd_sync::crypto;
use acd_sync::engine::Action;
use acd_sync::*;
use std::fs;
use std::path::Path;

const T0: u64 = 1_796_000_000; // 2026-11-30
const WEAK: Option<KdfParams> = Some(KdfParams::TEST_ONLY_WEAK);

fn w(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}
fn r(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}
fn enc(dir: &Path, name: &str, pass: &str) -> Workspace {
    let mut ws = Workspace::open(dir, Some(name)).unwrap();
    ws.enable_encryption(pass, WEAK).unwrap();
    ws
}
fn plain(dir: &Path, name: &str) -> Workspace {
    Workspace::open(dir, Some(name)).unwrap()
}
fn stored(srv: &MemoryServer) -> Vec<ItemBody> {
    srv.list(0)
        .unwrap()
        .items
        .iter()
        .map(|m| srv.get(&m.id).unwrap())
        .collect()
}

const SECRET: &str = "mtow_kg = 5.0\nsecret_customer = \"ACME-9000\"\n";

#[test]
fn round_trip_two_devices_server_holds_only_ciphertext() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", SECRET);
    let mut wa = enc(a.path(), "laptop", "correct horse");
    assert_eq!(wa.push(&srv, T0).unwrap().count(Outcome::UploadedNew), 1);

    for item in stored(&srv) {
        assert!(crypto::is_encrypted(&item.content));
        assert!(!item.content.contains("ACME"));
        assert!(!item.content.contains("mtow"));
        // Name and kind stay visible; the server's hash is of the ciphertext, not of the plaintext.
        assert_eq!(item.meta.name, "uav");
        assert_eq!(item.meta.kind, ItemKind::Project);
        assert_eq!(item.meta.hash, model::hash_text(&item.content));
        assert_ne!(item.meta.hash, model::hash_text(SECRET));
    }
    // Nothing to do after a push, even though the server's hash never equals the local one.
    assert!(wa
        .status(&srv)
        .unwrap()
        .iter()
        .all(|s| s.action == Action::UpToDate));
    assert!(wa.push(&srv, T0).unwrap().events.is_empty());

    let mut wb = enc(b.path(), "ipad", "correct horse");
    wb.pull(&srv, T0).unwrap();
    assert_eq!(r(b.path(), "projects/uav.avides"), SECRET);
    assert!(wb.push(&srv, T0).unwrap().events.is_empty());

    // An edit on B reaches A as a new revision with fresh random bytes.
    let before = stored(&srv)[0].content.clone();
    w(b.path(), "projects/uav.avides", "mtow_kg = 6.0\n");
    wb.push(&srv, T0 + 1).unwrap();
    assert_ne!(stored(&srv)[0].content, before);
    wa.pull(&srv, T0 + 2).unwrap();
    assert_eq!(r(a.path(), "projects/uav.avides"), "mtow_kg = 6.0\n");
}

#[test]
fn local_files_stay_plaintext_and_manifest_has_no_passphrase() {
    let srv = MemoryServer::new();
    let a = tempfile::tempdir().unwrap();
    w(a.path(), "projects/uav.avides", SECRET);
    let mut wa = enc(a.path(), "laptop", "very-unique-passphrase-123");
    wa.push(&srv, T0).unwrap();
    assert_eq!(r(a.path(), "projects/uav.avides"), SECRET);
    let m = r(a.path(), ".avides-sync/manifest.json");
    assert!(m.contains("\"encrypted\": true"));
    assert!(!m.contains("very-unique-passphrase-123"));
    // Only hashes of the plaintext are in the manifest, never the text.
    assert!(!m.contains("ACME"));
}

#[test]
fn wrong_passphrase_on_pull_changes_nothing_locally() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", SECRET);
    enc(a.path(), "laptop", "right").push(&srv, T0).unwrap();

    w(b.path(), "projects/mine.avides", "local only\n");
    let mut wb = enc(b.path(), "ipad", "wrong");
    let e = wb.pull(&srv, T0).unwrap_err();
    assert!(matches!(e, SyncError::WrongPassphrase), "{e:?}");
    assert!(!b.path().join("projects/uav.avides").exists());
    assert_eq!(r(b.path(), "projects/mine.avides"), "local only\n");
    // The server copy is untouched, and the right passphrase still works afterwards.
    let mut wb2 = enc(b.path(), "ipad", "right");
    wb2.pull(&srv, T0).unwrap();
    assert_eq!(r(b.path(), "projects/uav.avides"), SECRET);
}

#[test]
fn wrong_passphrase_on_push_uploads_nothing() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", SECRET);
    enc(a.path(), "laptop", "right").push(&srv, T0).unwrap();
    let n = srv.list(0).unwrap().items.len();

    w(b.path(), "projects/other.avides", "other\n");
    let mut wb = enc(b.path(), "ipad", "typo");
    assert!(matches!(
        wb.push(&srv, T0).unwrap_err(),
        SyncError::WrongPassphrase
    ));
    assert_eq!(srv.list(0).unwrap().items.len(), n, "nothing was uploaded");
    assert_eq!(r(b.path(), "projects/other.avides"), "other\n");
}

#[test]
fn encrypted_items_without_a_passphrase_are_refused_clearly() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", SECRET);
    enc(a.path(), "laptop", "pw").push(&srv, T0).unwrap();
    let mut wb = plain(b.path(), "ipad");
    let e = wb.pull(&srv, T0).unwrap_err();
    assert!(matches!(e, SyncError::PassphraseRequired), "{e:?}");
    assert!(e.to_string().contains("passphrase"));
    assert!(!b.path().join("projects/uav.avides").exists());

    // A folder that has turned encryption on never syncs without the passphrase again, so a forgotten
    // environment variable cannot upload plaintext.
    let mut wa = plain(a.path(), "laptop");
    assert!(wa.is_encrypted());
    w(a.path(), "projects/uav.avides", "edited\n");
    assert!(matches!(
        wa.push(&srv, T0).unwrap_err(),
        SyncError::PassphraseRequired
    ));
    assert!(matches!(
        wa.status(&srv).unwrap_err(),
        SyncError::PassphraseRequired
    ));
    for item in stored(&srv) {
        assert!(crypto::is_encrypted(&item.content));
    }
}

#[test]
fn tampered_item_on_the_server_is_detected_and_not_applied() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", SECRET);
    enc(a.path(), "laptop", "pw").push(&srv, T0).unwrap();
    let item = stored(&srv).remove(0);
    // The server operator flips one character in the middle of the ciphertext.
    let mut bytes = item.content.clone().into_bytes();
    let i = bytes.len() - 10;
    bytes[i] = if bytes[i] == b'A' { b'B' } else { b'A' };
    let tampered = String::from_utf8(bytes).unwrap();
    srv.put(
        &item.meta.id,
        &PutRequest {
            kind: item.meta.kind,
            name: item.meta.name.clone(),
            base_revision: Some(item.meta.revision),
            content: tampered,
        },
    )
    .unwrap();
    let mut wb = enc(b.path(), "ipad", "pw");
    let e = wb.pull(&srv, T0).unwrap_err();
    assert!(matches!(e, SyncError::WrongPassphrase), "{e:?}");
    assert!(!b.path().join("projects/uav.avides").exists());
}

#[test]
fn conflict_copy_is_kept_and_both_versions_are_encrypted_on_the_server() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", "v1\n");
    let mut wa = enc(a.path(), "laptop", "pw");
    wa.push(&srv, T0).unwrap();
    let mut wb = enc(b.path(), "ipad", "pw");
    wb.pull(&srv, T0).unwrap();

    w(a.path(), "projects/uav.avides", "from laptop, hush\n");
    wa.push(&srv, T0).unwrap();
    w(b.path(), "projects/uav.avides", "from ipad, hush\n");
    let rep = wb.push(&srv, T0 + 5).unwrap();
    assert_eq!(rep.conflicts(), 1, "{:?}", rep.events);
    assert_eq!(r(b.path(), "projects/uav.avides"), "from laptop, hush\n");
    let copy = "projects/uav (conflict from ipad, 2026-11-30).avides";
    assert_eq!(r(b.path(), copy), "from ipad, hush\n");

    let items = stored(&srv);
    assert_eq!(items.len(), 2, "the copy uploaded as a new item");
    for it in &items {
        assert!(crypto::is_encrypted(&it.content));
        assert!(!it.content.contains("hush"));
    }
    wa.pull(&srv, T0 + 6).unwrap();
    assert_eq!(r(a.path(), copy), "from ipad, hush\n");
}

#[test]
fn the_same_edit_on_both_sides_is_not_a_conflict_when_encrypted() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", "v1\n");
    let mut wa = enc(a.path(), "laptop", "pw");
    wa.push(&srv, T0).unwrap();
    let mut wb = enc(b.path(), "ipad", "pw");
    wb.pull(&srv, T0).unwrap();
    w(a.path(), "projects/uav.avides", "same\n");
    w(b.path(), "projects/uav.avides", "same\n");
    wa.push(&srv, T0).unwrap();
    let rep = wb.push(&srv, T0).unwrap();
    assert_eq!(rep.conflicts(), 0, "{:?}", rep.events);
    assert_eq!(stored(&srv).len(), 1);
    assert!(wb.push(&srv, T0).unwrap().events.is_empty());
}

#[test]
fn delete_and_settings_merge_work_encrypted() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/uav.avides", "x\n");
    w(
        a.path(),
        "settings.json",
        &settings::set_key("", "theme", "dark".into(), 10).unwrap(),
    );
    let mut wa = enc(a.path(), "laptop", "pw");
    wa.push(&srv, T0).unwrap();
    let mut wb = enc(b.path(), "ipad", "pw");
    wb.pull(&srv, T0).unwrap();
    // Both change settings (different keys).
    w(
        a.path(),
        "settings.json",
        &settings::set_key(&r(a.path(), "settings.json"), "units", "si".into(), 20).unwrap(),
    );
    w(
        b.path(),
        "settings.json",
        &settings::set_key(&r(b.path(), "settings.json"), "font", "big".into(), 30).unwrap(),
    );
    wa.push(&srv, T0).unwrap();
    wb.push(&srv, T0).unwrap();
    wb.push(&srv, T0).unwrap();
    wa.pull(&srv, T0).unwrap();
    let sa = settings::parse(&r(a.path(), "settings.json")).unwrap();
    assert_eq!(sa.len(), 3, "{sa:?}");
    for it in stored(&srv) {
        assert!(crypto::is_encrypted(&it.content));
    }
    // Delete propagates.
    fs::remove_file(a.path().join("projects/uav.avides")).unwrap();
    wa.push(&srv, T0).unwrap();
    wb.pull(&srv, T0).unwrap();
    assert!(!b.path().join("projects/uav.avides").exists());
}

#[test]
fn enabling_encryption_on_a_synced_folder_re_uploads_items_encrypted() {
    let srv = MemoryServer::new();
    let a = tempfile::tempdir().unwrap();
    w(a.path(), "projects/uav.avides", SECRET);
    plain(a.path(), "laptop").push(&srv, T0).unwrap();
    assert!(
        stored(&srv)[0].content.contains("ACME"),
        "starts as plaintext"
    );

    let mut wa = enc(a.path(), "laptop", "pw");
    let st = wa.status(&srv).unwrap();
    assert_eq!(st[0].action, Action::Upload, "flagged for re-upload");
    let rep = wa.push(&srv, T0 + 1).unwrap();
    assert_eq!(rep.count(Outcome::Uploaded), 1);
    let items = stored(&srv);
    assert!(crypto::is_encrypted(&items[0].content));
    assert_eq!(items[0].meta.revision, 2);
    assert!(wa.push(&srv, T0 + 2).unwrap().events.is_empty());
}

#[test]
fn plaintext_item_from_the_server_is_refused_unless_allowed() {
    let srv = MemoryServer::new();
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    w(a.path(), "projects/old.avides", "legacy\n");
    plain(a.path(), "laptop").push(&srv, T0).unwrap();

    let mut wb = enc(b.path(), "ipad", "pw");
    let e = wb.pull(&srv, T0).unwrap_err();
    assert!(matches!(e, SyncError::Crypto(_)), "{e:?}");
    assert!(e.to_string().contains("without encryption"), "{e}");
    assert!(!b.path().join("projects/old.avides").exists());

    wb.allow_unencrypted_from_server(true);
    wb.pull(&srv, T0).unwrap();
    assert_eq!(r(b.path(), "projects/old.avides"), "legacy\n");
    // The next push upgrades it to ciphertext on the server.
    wb.push(&srv, T0 + 1).unwrap();
    assert!(crypto::is_encrypted(&stored(&srv)[0].content));
}

#[test]
fn mixed_server_encrypted_and_plaintext_items_side_by_side() {
    // The server can hold both. An encrypted device may add an encrypted item next to a plaintext one
    // (nothing is rewritten without being asked); a device without a passphrase stops with a clear error
    // rather than writing ciphertext into a project file, and changes nothing.
    let srv = MemoryServer::new();
    let (a, b, c) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    w(a.path(), "projects/open.avides", "open\n");
    plain(a.path(), "laptop").push(&srv, T0).unwrap();
    w(b.path(), "projects/closed.avides", "closed\n");
    let mut wb = enc(b.path(), "ipad", "pw");
    wb.push(&srv, T0).unwrap();
    let items = stored(&srv);
    assert_eq!(items.len(), 2);
    assert_eq!(
        items
            .iter()
            .filter(|i| crypto::is_encrypted(&i.content))
            .count(),
        1
    );

    let mut wc = plain(c.path(), "phone");
    assert!(matches!(
        wc.pull(&srv, T0).unwrap_err(),
        SyncError::PassphraseRequired
    ));
    assert!(!c.path().join("projects/closed.avides").exists());
    // The encrypted device, with unencrypted items allowed, gets both.
    wb.allow_unencrypted_from_server(true);
    wb.pull(&srv, T0).unwrap();
    assert_eq!(r(b.path(), "projects/open.avides"), "open\n");
}
