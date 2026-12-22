//! Sync settings page (issue 175): opt-in cloud sync of projects, presets and settings with an
//! `acd-sync-server`. Off by default; nothing is uploaded unless the switch is on and Push is pressed.
//!
//! The page is a window like the Accessibility panel (menu Project > Sync settings, the "Sync"
//! button in the header, or the command palette). Network work runs on a worker thread (`plat::spawn`)
//! and reports back over a channel, so the UI never blocks.
//!
//! Settings live in `<config dir>/sync.txt` next to the other local settings (theme, accessibility), never in a
//! project file. That file includes the device token as plain text, so on Unix it is created readable by the
//! owner only; the help text says so.
//!
//! Everything that is not drawing (settings text, status buckets, error wording, conflict names, time
//! formatting) is plain functions with unit tests that need no display or network.

use crate::controls::{self, FieldState, Kind};
use crate::theme;
use acd_sync::http::{pair_claim, HttpTransport, Invite, Paired, DEFAULT_SERVER_URL};
use acd_sync::{Action, StatusEntry, SyncError, Workspace};
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

// ---------------------------------------------------------------------------------------------
// Settings and their text file.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Settings {
    pub enabled: bool,
    pub server: String,
    pub token: String,
    pub device: String,
    pub folder: String,
    /// Encrypt item content on this device before upload. Only this switch is saved; the passphrase never is.
    pub encrypt: bool,
    /// Unix seconds of the last successful pull or push.
    pub last_sync: Option<u64>,
}

impl Settings {
    /// First-run values: off, no server, device named after the machine, folder `~/avides`.
    pub fn first_run() -> Settings {
        let device = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "this-device".into());
        let folder = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|h| PathBuf::from(h).join("avides").display().to_string())
            .unwrap_or_default();
        Settings {
            server: DEFAULT_SERVER_URL.into(),
            device,
            folder,
            ..Settings::default()
        }
    }

    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::first_run();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "enabled" => s.enabled = v == "true",
                "server" => s.server = v.to_string(),
                "token" => s.token = v.to_string(),
                "device" => s.device = v.to_string(),
                "folder" => s.folder = v.to_string(),
                "encrypt" => s.encrypt = v == "true",
                "last_sync" => s.last_sync = v.parse().ok(),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let one = |v: &str| v.replace(['\n', '\r'], " ");
        let mut t = format!(
            "enabled={}\nserver={}\ntoken={}\ndevice={}\nfolder={}\n",
            self.enabled,
            one(&self.server),
            one(&self.token),
            one(&self.device),
            one(&self.folder)
        );
        if self.encrypt {
            t.push_str("encrypt=true\n");
        }
        if let Some(n) = self.last_sync {
            t.push_str(&format!("last_sync={n}\n"));
        }
        t
    }

    /// What is missing before sync can run, in words; `Ok` when all four fields are filled in.
    pub fn check(&self) -> Result<(), String> {
        if self.server.trim().is_empty() {
            return Err("Enter the server address first.".into());
        }
        let s = self.server.trim();
        if !(s.starts_with("http://") || s.starts_with("https://")) {
            return Err("The server address must start with http:// or https://.".into());
        }
        if self.token.trim().is_empty() {
            return Err("Enter the device token first (made with `acd-sync-server token`).".into());
        }
        if self.folder.trim().is_empty() {
            return Err("Choose the folder to sync first.".into());
        }
        Ok(())
    }
}

fn settings_file() -> Option<PathBuf> {
    crate::help::config_dir().map(|d| d.join("sync.txt"))
}

pub fn load_settings() -> Settings {
    settings_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| Settings::parse(&t))
        .unwrap_or_else(Settings::first_run)
}

/// The sync server this device would contact (shown on Settings > Network).
pub fn server_url() -> String {
    let s = load_settings().server.trim().to_string();
    if s.is_empty() {
        DEFAULT_SERVER_URL.into()
    } else {
        s
    }
}

pub fn save_settings(s: &Settings) {
    let Some(f) = settings_file() else { return };
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    write_private(&f, &s.to_text());
}

/// Write a file that holds a token: owner-only permissions on Unix.
fn write_private(path: &Path, text: &str) {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
        {
            use std::os::unix::fs::PermissionsExt;
            // `mode` only applies to a new file; tighten an existing one too.
            let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
            let _ = f.write_all(text.as_bytes());
        }
    }
    #[cfg(not(unix))]
    let _ = std::fs::write(path, text);
}

// ---------------------------------------------------------------------------------------------
// Status buckets, errors, conflicts, time.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    NewOnServer,
    EditedHere,
    Conflict,
    InSync,
}

impl Bucket {
    pub fn label(self) -> &'static str {
        match self {
            Bucket::NewOnServer => "New on server",
            Bucket::EditedHere => "Edited here",
            Bucket::Conflict => "Conflict",
            Bucket::InSync => "In sync",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Bucket::NewOnServer => "New or changed on the server: Pull brings it here.",
            Bucket::EditedHere => "New, changed or deleted here: Push sends it to the server.",
            Bucket::Conflict => "Changed on both sides: both versions are kept, nothing is lost.",
            Bucket::InSync => "Same on this device and on the server.",
        }
    }
}

pub fn bucket(a: &Action) -> Bucket {
    match a {
        Action::UpToDate => Bucket::InSync,
        Action::Upload | Action::UploadNew | Action::DeleteRemote => Bucket::EditedHere,
        Action::Download | Action::DownloadNew | Action::DeleteLocal => Bucket::NewOnServer,
        Action::Conflict(_) => Bucket::Conflict,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: String,
    pub bucket: Bucket,
}

pub fn rows(st: &[StatusEntry]) -> Vec<Row> {
    st.iter()
        .map(|s| Row {
            path: s.path.clone(),
            bucket: bucket(&s.action),
        })
        .collect()
}

pub fn count(rows: &[Row], b: Bucket) -> usize {
    rows.iter().filter(|r| r.bucket == b).count()
}

/// A failure in words a person can act on.
pub fn explain(e: &SyncError, server: &str) -> String {
    match e {
        SyncError::Unauthorized => "The server did not accept this token (wrong or revoked token). \
            Check that you pasted the whole token, or ask for a new one with `acd-sync-server token`."
            .into(),
        SyncError::Transport(d) => {
            let l = d.to_lowercase();
            if l.starts_with("http ") {
                format!("The server answered with an error: {d}")
            } else if l.contains("bad response") || l.contains("bad 409") {
                format!(
                    "{server} answered, but not like an AVIDES sync server. Check the address."
                )
            } else {
                format!(
                    "The server is unreachable at {server}. Check the address, that the server is running and your network. ({d})"
                )
            }
        }
        SyncError::NotFound => "The server does not have that item any more.".into(),
        SyncError::Invalid(d) => format!("The server refused the request: {d}"),
        SyncError::Io(d) => format!("Could not use the sync folder: {d}"),
        SyncError::Conflict(_) => {
            "The server changed while syncing. Pull first, then push again.".into()
        }
        SyncError::WrongPassphrase => "Could not decrypt: the passphrase is wrong, or an item on \
            the server was changed or damaged. Nothing was changed on this computer or on the \
            server. Check the passphrase and try again."
            .into(),
        SyncError::PassphraseRequired => "This folder syncs encrypted content, so the passphrase \
            is needed. Turn on \"Encrypt project content\" and type it in. Nothing was changed."
            .into(),
        SyncError::Crypto(d) => format!("Encryption problem: {d}"),
    }
}

const CONFLICT_MARK: &str = " (conflict from ";

/// Names (without extension) of conflict copies in `projects/` and `presets/` of the synced folder.
pub fn conflict_copies(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for sub in ["projects", "presets"] {
        if let Ok(rd) = std::fs::read_dir(dir.join(sub)) {
            for e in rd.flatten() {
                let p = e.path();
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if stem.contains(CONFLICT_MARK) {
                        out.push(stem.to_string());
                    }
                }
            }
        }
    }
    out.sort();
    out
}

/// "2026-12-15 14:03 UTC" from Unix seconds (proleptic Gregorian, days-from-civil inverse).
pub fn format_time(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60
    )
}

/// "just now", "5 minutes ago" ...
pub fn ago(now: u64, then: u64) -> String {
    let d = now.saturating_sub(then);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86_399 => format!("{} h ago", d / 3600),
        _ => format!("{} days ago", d / 86_400),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// Worker job.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Status,
    Pull,
    Push,
}

#[derive(Debug)]
struct JobOut {
    job: Job,
    rows: Vec<Row>,
    events: Vec<String>,
    conflicts: Vec<String>,
    at: Option<u64>,
}

/// Run one job against `t`. Pull and push finish with a status check, so the table shows the new state.
fn run_job(
    job: Job,
    t: &dyn acd_sync::Transport,
    cfg: &Settings,
    passphrase: &str,
) -> Result<JobOut, SyncError> {
    let dir = PathBuf::from(cfg.folder.trim());
    let device = (!cfg.device.trim().is_empty()).then(|| cfg.device.trim());
    let mut ws = Workspace::open(&dir, device)?;
    // A folder that has encryption on keeps needing the passphrase, even if the switch was turned off.
    if cfg.encrypt || ws.is_encrypted() {
        if passphrase.is_empty() {
            return Err(SyncError::PassphraseRequired);
        }
        ws.enable_encryption(passphrase, None)?;
    }
    let mut events = Vec::new();
    let mut at = None;
    match job {
        Job::Status => {}
        Job::Pull | Job::Push => {
            let now = now_secs();
            let rep = if job == Job::Pull {
                ws.pull(t, now)?
            } else {
                ws.push(t, now)?
            };
            events = rep.events.iter().map(|e| e.to_string()).collect();
            at = Some(now);
        }
    }
    let st = ws.status(t)?;
    Ok(JobOut {
        job,
        rows: rows(&st),
        events,
        conflicts: conflict_copies(&dir),
        at,
    })
}

// ---------------------------------------------------------------------------------------------
// Page state and drawing.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Ok(String),
    Error(String),
}

/// A finished pairing request, sent from the worker thread (error text is already in plain words).
pub enum PairMsg {
    Paired(Result<Paired, String>),
    Invite(Result<Invite, String>),
}

pub struct State {
    pub open: bool,
    pub cfg: Settings,
    show_token: bool,
    /// The passphrase, typed this session. Kept in memory only: never saved, never in `Settings`.
    passphrase: String,
    show_pass: bool,
    rows: Option<Vec<Row>>,
    events: Vec<String>,
    conflicts: Vec<String>,
    note: Option<Note>,
    running: Option<(Job, Receiver<Result<JobOut, String>>)>,
    auto_checked: bool,
    /// Pairing: the code typed on a new device, the invite shown on a paired one, and the running request.
    pair_code: String,
    invite: Option<(String, std::time::Instant, u64)>,
    pairing: Option<Receiver<PairMsg>>,
    /// Frames drawn since the page opened; the first few repaint so the window settles to its content.
    frames: u32,
    content_h: f32,
}

impl Default for State {
    fn default() -> Self {
        State {
            open: false,
            cfg: load_settings(),
            show_token: false,
            passphrase: String::new(),
            show_pass: false,
            rows: None,
            events: Vec::new(),
            conflicts: Vec::new(),
            note: None,
            running: None,
            auto_checked: false,
            pair_code: String::new(),
            invite: None,
            pairing: None,
            frames: 0,
            content_h: 400.0,
        }
    }
}

impl State {
    /// Start a job on a worker thread; the UI keeps drawing and polls `poll`.
    pub fn start(&mut self, ctx: &egui::Context, job: Job) {
        if self.running.is_some() {
            return;
        }
        if let Err(msg) = self.cfg.check() {
            self.note = Some(Note::Error(msg));
            return;
        }
        if self.cfg.encrypt && self.passphrase.is_empty() {
            self.note = Some(Note::Error(
                "Type the encryption passphrase first (it is not saved, so it is asked for again each time the app starts)."
                    .into(),
            ));
            return;
        }
        let cfg = self.cfg.clone();
        let pass = self.passphrase.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        crate::plat::spawn("sync-worker", move || {
            let t = HttpTransport::new(cfg.server.trim(), cfg.token.trim());
            let r = run_job(job, &t, &cfg, &pass).map_err(|e| explain(&e, cfg.server.trim()));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.note = None;
        self.running = Some((job, rx));
    }

    /// Trade the typed pairing code for this device's own token and fill in the address.
    fn start_pair(&mut self, ctx: &egui::Context) {
        if self.pairing.is_some() {
            return;
        }
        let code = self.pair_code.trim().to_string();
        if code.is_empty() {
            self.note = Some(Note::Error("Type the pairing code first.".into()));
            return;
        }
        let server = if self.cfg.server.trim().is_empty() {
            DEFAULT_SERVER_URL.to_string()
        } else {
            self.cfg.server.trim().to_string()
        };
        let device = self.cfg.device.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        crate::plat::spawn("sync-pair", move || {
            let r = pair_claim(&server, &code, &device).map_err(|e| explain(&e, &server));
            let _ = tx.send(PairMsg::Paired(r));
            ctx.request_repaint();
        });
        self.note = None;
        self.pairing = Some(rx);
    }

    /// Ask the server for a one-time code that adds another device.
    fn start_invite(&mut self, ctx: &egui::Context) {
        if self.pairing.is_some() {
            return;
        }
        if let Err(msg) = self.cfg.check() {
            self.note = Some(Note::Error(msg));
            return;
        }
        let (server, token) = (
            self.cfg.server.trim().to_string(),
            self.cfg.token.trim().to_string(),
        );
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        crate::plat::spawn("sync-invite", move || {
            let r = HttpTransport::new(&server, &token)
                .pair_start()
                .map_err(|e| explain(&e, &server));
            let _ = tx.send(PairMsg::Invite(r));
            ctx.request_repaint();
        });
        self.note = None;
        self.pairing = Some(rx);
    }

    fn poll_pairing(&mut self) {
        let Some(rx) = &self.pairing else { return };
        let Ok(msg) = rx.try_recv() else { return };
        self.pairing = None;
        match msg {
            PairMsg::Paired(Ok(p)) => {
                self.cfg.token = p.token;
                if self.cfg.server.trim().is_empty() {
                    self.cfg.server = DEFAULT_SERVER_URL.into();
                }
                self.cfg.enabled = true;
                self.pair_code.clear();
                self.auto_checked = false;
                self.note = Some(Note::Ok(
                    "Paired. This device now has its own token. Press Pull to bring your projects here."
                        .into(),
                ));
            }
            PairMsg::Invite(Ok(i)) => {
                self.invite = Some((i.code, std::time::Instant::now(), i.expires_in_secs));
            }
            PairMsg::Paired(Err(m)) | PairMsg::Invite(Err(m)) => self.note = Some(Note::Error(m)),
        }
    }

    fn poll(&mut self) {
        self.poll_pairing();
        let Some((_, rx)) = &self.running else { return };
        let Ok(r) = rx.try_recv() else { return };
        self.running = None;
        match r {
            Ok(o) => {
                self.note = Some(Note::Ok(match o.job {
                    Job::Status => "Checked the server. Nothing was changed.".into(),
                    Job::Pull if o.events.is_empty() => "Pull finished: already up to date.".into(),
                    Job::Push if o.events.is_empty() => "Push finished: already up to date.".into(),
                    Job::Pull => format!("Pull finished: {} change(s) here.", o.events.len()),
                    Job::Push => format!("Push finished: {} change(s) sent.", o.events.len()),
                }));
                if let Some(t) = o.at {
                    self.cfg.last_sync = Some(t);
                    save_settings(&self.cfg);
                }
                if o.job != Job::Status {
                    self.events = o.events;
                }
                self.rows = Some(o.rows);
                self.conflicts = o.conflicts;
            }
            Err(msg) => self.note = Some(Note::Error(msg)),
        }
    }

    /// Screenshot and test aid: run `status`, `pull` or `push` as soon as the page opens.
    pub fn auto_run(&mut self, ctx: &egui::Context, what: &str) {
        self.open = true;
        self.auto_checked = true;
        match what {
            "pull" => self.start(ctx, Job::Pull),
            "push" => self.start(ctx, Job::Push),
            _ => self.start(ctx, Job::Status),
        }
    }
}

pub fn show(ctx: &egui::Context, st: &mut State) {
    if !st.open {
        st.frames = 0;
        return;
    }
    if st.frames < 4 {
        st.frames += 1;
        ctx.request_repaint();
    }
    st.poll();
    if st.running.is_some() || st.pairing.is_some() || st.invite.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    // First time the page opens with sync on: look at the server once (read-only).
    if st.cfg.enabled
        && !st.auto_checked
        && st.cfg.check().is_ok()
        && !(st.cfg.encrypt && st.passphrase.is_empty())
    {
        st.auto_checked = true;
        st.start(ctx, Job::Status);
    }
    let p = theme::pal(ctx);
    let before = st.cfg.clone();
    let mut open = true;
    let max_w = (ctx.content_rect().width() - 24.0).clamp(280.0, 460.0);
    egui::Window::new("Sync")
        .open(&mut open)
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 56.0])
        .collapsible(false)
        .resizable(false)
        .default_width(max_w)
        .max_width(max_w)
        .show(ctx, |ui| {
            // Fit the window to its content up to the screen height, then scroll. The content height
            // from the last frame sets the scroll area's height (so it never lags behind more than a frame).
            let avail = (ctx.content_rect().height() - 170.0).max(200.0);
            let h = st.content_h.clamp(120.0, avail);
            let out = egui::ScrollArea::vertical()
                .max_height(h)
                .min_scrolled_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| page(ctx, ui, st, p));
            let want = out.content_size.y + 6.0;
            if (want - st.content_h).abs() > 1.0 {
                st.content_h = want;
                ctx.request_repaint();
            }
        });
    if !open {
        st.open = false;
    }
    if st.cfg != before {
        save_settings(&st.cfg);
    }
}

/// A text field in the chosen input style with a grey hint while empty.
fn hinted(
    ui: &mut egui::Ui,
    text: &mut String,
    w: f32,
    hint: &str,
    password: bool,
) -> egui::Response {
    controls::field(ui, FieldState::Normal, |ui| {
        ui.add(
            egui::TextEdit::singleline(text)
                .hint_text(hint)
                .password(password)
                .frame(false)
                .desired_width(w),
        )
    })
}

fn page(ctx: &egui::Context, ui: &mut egui::Ui, st: &mut State, p: theme::Pal) {
    ui.set_max_width(ui.available_width());
    ui.horizontal(|ui| {
        controls::switch(ui, &mut st.cfg.enabled);
        ui.label(RichText::new("Sync with a server").strong());
        crate::help::tip(ui, "sync.settings");
    });
    ui.label(RichText::new("Nothing is uploaded unless you turn this on").color(p.dim));
    if !st.cfg.enabled {
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Sync is off. The fields below are kept but unused. Turning it on only enables the \
                 buttons: nothing is sent until you press Push.",
            )
            .small()
            .color(p.dim),
        );
    }
    ui.separator();

    let on = st.cfg.enabled;
    let busy = st.running.is_some();
    let w = (ui.available_width() - 120.0).max(120.0);

    // Pairing: the easy way in. No tokens to copy by hand.
    if st.cfg.token.trim().is_empty() {
        ui.label(RichText::new("Add this device").strong());
        ui.label(
            RichText::new(
                "On a device that already syncs, press \"Add another device\" and type the code it shows here.",
            )
            .small()
            .color(p.dim),
        );
        ui.horizontal(|ui| {
            hinted(ui, &mut st.pair_code, 150.0, "ABCD-2345", false);
            ui.add_enabled_ui(st.pairing.is_none(), |ui| {
                if controls::button(ui, "Pair this device", Kind::Primary).clicked() {
                    st.start_pair(ctx);
                }
            });
            if st.pairing.is_some() {
                ui.spinner();
            }
        });
        ui.separator();
    } else {
        ui.horizontal(|ui| {
            ui.add_enabled_ui(on && st.pairing.is_none() && !busy, |ui| {
                if controls::button(ui, "Add another device", Kind::Secondary)
                    .on_hover_text("Shows a one-time code that is typed on the new device")
                    .clicked()
                {
                    st.start_invite(ctx);
                }
            });
            if st.pairing.is_some() {
                ui.spinner();
            }
            if let Some((code, at, secs)) = st.invite.clone() {
                let left = secs.saturating_sub(at.elapsed().as_secs());
                if left == 0 {
                    st.invite = None;
                } else {
                    ui.label(RichText::new(&code).strong().monospace().size(18.0));
                    ui.label(
                        RichText::new(format!("{} min {:02} s left", left / 60, left % 60))
                            .color(p.dim),
                    );
                }
            }
        });
        ui.separator();
    }
    ui.add_enabled_ui(on && !busy, |ui| {
        egui::Grid::new("sync-fields")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label("Server URL");
                hinted(ui, &mut st.cfg.server, w, "http://127.0.0.1:8787", false)
                    .on_hover_text("For example http://127.0.0.1:8787 or https://sync.example.org");
                ui.end_row();
                ui.label("Token");
                ui.horizontal(|ui| {
                    hinted(
                        ui,
                        &mut st.cfg.token,
                        (w - 54.0).max(80.0),
                        "avs_...",
                        !st.show_token,
                    );
                    if controls::button(
                        ui,
                        if st.show_token { "Hide" } else { "Show" },
                        Kind::Ghost,
                    )
                    .clicked()
                    {
                        st.show_token = !st.show_token;
                    }
                });
                ui.end_row();
                ui.label("Device name");
                controls::text_field(ui, &mut st.cfg.device, w, FieldState::Normal)
                    .on_hover_text("Names this device in conflict copies");
                ui.end_row();
                ui.label("Folder");
                controls::text_field(ui, &mut st.cfg.folder, w, FieldState::Normal)
                    .on_hover_text("Holds projects/*.avides, presets/*.toml and settings.json");
                ui.end_row();
                ui.label("Encryption");
                ui.horizontal(|ui| {
                    controls::switch(ui, &mut st.cfg.encrypt);
                    ui.label("Encrypt project content")
                        .on_hover_text("The server then stores only ciphertext. Names, kinds, sizes and timing stay visible to it.");
                });
                ui.end_row();
                if st.cfg.encrypt {
                    ui.label("Passphrase");
                    ui.horizontal(|ui| {
                        hinted(
                            ui,
                            &mut st.passphrase,
                            (w - 54.0).max(80.0),
                            "kept in memory only",
                            !st.show_pass,
                        );
                        if controls::button(
                            ui,
                            if st.show_pass { "Hide" } else { "Show" },
                            Kind::Ghost,
                        )
                        .clicked()
                        {
                            st.show_pass = !st.show_pass;
                        }
                    });
                    ui.end_row();
                }
            });
    });
    ui.label(
        RichText::new(
            "The token is saved in this computer's local settings file, never inside a project \
             file. It is stored as plain text readable only by you, so use a token you can revoke.",
        )
        .small()
        .color(p.dim),
    );
    if st.cfg.encrypt {
        ui.label(
            RichText::new(
                "Encrypted on this device before upload (Argon2id + XChaCha20-Poly1305). The passphrase \
                 is NOT saved on disk: it stays in memory until you close the app, then you type it \
                 again. If you lose it, the synced data cannot be recovered. File names, item kinds, \
                 sizes and timing stay visible to the server.",
            )
            .small()
            .color(p.dim),
        );
    }
    ui.separator();

    // Buttons: they run on a worker thread, so the page stays responsive.
    ui.horizontal(|ui| {
        ui.add_enabled_ui(on && !busy, |ui| {
            if controls::button(ui, "Pull", Kind::Secondary)
                .on_hover_text("Bring new and changed items from the server to this folder")
                .clicked()
            {
                st.start(ctx, Job::Pull);
            }
            if controls::button(ui, "Push", Kind::Primary)
                .on_hover_text("Send this folder's new and changed items to the server")
                .clicked()
            {
                st.start(ctx, Job::Push);
            }
            if controls::button(ui, "Check status", Kind::Ghost)
                .on_hover_text("Look at the server without changing anything")
                .clicked()
            {
                st.start(ctx, Job::Status);
            }
        });
        if let Some((job, _)) = &st.running {
            ui.spinner();
            ui.label(match job {
                Job::Status => "Checking…",
                Job::Pull => "Pulling…",
                Job::Push => "Pushing…",
            });
        }
    });
    match &st.note {
        Some(Note::Error(m)) => {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                controls::badge(ui, "Problem", p.bad);
                ui.label(RichText::new(m).color(p.bad));
            });
        }
        Some(Note::Ok(m)) => {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                controls::badge(ui, "Done", p.good);
                ui.label(m);
            });
        }
        None => {}
    }
    ui.add_space(2.0);
    match st.cfg.last_sync {
        Some(t) => ui.label(format!(
            "Last sync: {} ({})",
            format_time(t),
            ago(now_secs(), t)
        )),
        None => ui.label(RichText::new("Last sync: never").color(p.dim)),
    };
    ui.separator();

    ui.label(RichText::new("Status").strong());
    let mut pending: Vec<Row> = Vec::new();
    match &st.rows {
        None => {
            ui.label(
                RichText::new(if on {
                    "Press Check status to compare this folder with the server."
                } else {
                    "Turn sync on to compare this folder with the server."
                })
                .color(p.dim),
            );
        }
        Some(rows) => {
            egui::Grid::new("sync-status")
                .num_columns(2)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for b in [
                        Bucket::NewOnServer,
                        Bucket::EditedHere,
                        Bucket::Conflict,
                        Bucket::InSync,
                    ] {
                        let n = count(rows, b);
                        let color = match b {
                            Bucket::Conflict if n > 0 => p.bad,
                            Bucket::NewOnServer | Bucket::EditedHere if n > 0 => p.warn,
                            Bucket::InSync => p.good,
                            _ => p.dim,
                        };
                        ui.label(b.label()).on_hover_text(b.hint());
                        controls::badge(ui, &n.to_string(), color);
                        ui.end_row();
                    }
                });
            if rows.is_empty() {
                ui.label(
                    RichText::new("The folder and the server are both empty.")
                        .small()
                        .color(p.dim),
                );
            }
            pending = rows
                .iter()
                .filter(|r| r.bucket != Bucket::InSync)
                .cloned()
                .collect();
        }
    }
    ui.separator();

    ui.label(RichText::new("Conflicts").strong());
    if st.conflicts.is_empty() {
        ui.label(RichText::new("No conflicts.").color(p.dim));
    } else {
        ui.label(
            RichText::new(
                "Both versions were kept. Open both, keep the one you want and delete the other. \
                 The copies below are the versions saved from this device:",
            )
            .small()
            .color(p.dim),
        );
        for c in &st.conflicts {
            ui.horizontal_wrapped(|ui| {
                controls::badge(ui, "Conflict copy", p.bad);
                ui.label(c);
            });
        }
    }
    if !pending.is_empty() {
        egui::CollapsingHeader::new(format!("Items to sync ({})", pending.len()))
            .default_open(false)
            .show(ui, |ui| {
                for r in &pending {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(r.bucket.label()).small().color(p.dim));
                        ui.label(&r.path);
                    });
                }
            });
    }
    if !st.events.is_empty() {
        egui::CollapsingHeader::new(format!("Last run ({} change(s))", st.events.len()))
            .default_open(false)
            .show(ui, |ui| {
                for e in &st.events {
                    ui.label(RichText::new(e).small());
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acd_sync::{ItemKind, MemoryServer};

    fn entry(action: Action, path: &str) -> StatusEntry {
        StatusEntry {
            kind: ItemKind::Project,
            name: path.into(),
            path: path.into(),
            action,
        }
    }

    #[test]
    fn off_by_default() {
        assert!(!Settings::first_run().enabled);
        assert!(!Settings::parse("").enabled);
        assert!(!Settings::default().enabled);
    }

    #[test]
    fn settings_round_trip_and_one_line_values() {
        let s = Settings {
            enabled: true,
            server: "http://127.0.0.1:8787".into(),
            token: "avs_abc".into(),
            device: "laptop".into(),
            folder: "/tmp/a b".into(),
            encrypt: true,
            last_sync: Some(1_800_000_000),
        };
        assert_eq!(Settings::parse(&s.to_text()), s);
        let mut t = s.clone();
        t.device = "a\nenabled=false".into();
        let back = Settings::parse(&t.to_text());
        assert!(back.enabled, "a newline in a value must not inject a key");
        assert_eq!(back.device, "a enabled=false");
    }

    #[test]
    fn check_names_what_is_missing() {
        let mut s = Settings::first_run();
        assert_eq!(
            s.server, DEFAULT_SERVER_URL,
            "the hosted server is pre-filled"
        );
        s.server = String::new();
        assert!(s.check().unwrap_err().contains("server address"));
        s.server = "example.org".into();
        assert!(s.check().unwrap_err().contains("http://"));
        s.server = "http://x:1".into();
        assert!(s.check().unwrap_err().contains("token"));
        s.token = "t".into();
        s.folder = String::new();
        assert!(s.check().unwrap_err().contains("folder"));
        s.folder = "/tmp/x".into();
        assert!(s.check().is_ok());
    }

    #[test]
    fn buckets_and_counts() {
        let st = vec![
            entry(Action::UpToDate, "projects/a.avides"),
            entry(Action::UpToDate, "projects/b.avides"),
            entry(Action::DownloadNew, "projects/c.avides"),
            entry(Action::Download, "presets/d.toml"),
            entry(Action::Upload, "projects/e.avides"),
            entry(Action::UploadNew, "projects/f.avides"),
            entry(Action::Conflict("both changed"), "projects/g.avides"),
        ];
        let r = rows(&st);
        assert_eq!(count(&r, Bucket::InSync), 2);
        assert_eq!(count(&r, Bucket::NewOnServer), 2);
        assert_eq!(count(&r, Bucket::EditedHere), 2);
        assert_eq!(count(&r, Bucket::Conflict), 1);
    }

    #[test]
    fn errors_are_in_words() {
        let u = explain(&SyncError::Unauthorized, "http://x");
        assert!(u.contains("wrong or revoked token"), "{u}");
        let c = explain(
            &SyncError::Transport("Connection Failed: Connection refused".into()),
            "http://127.0.0.1:9",
        );
        assert!(
            c.contains("unreachable") && c.contains("http://127.0.0.1:9"),
            "{c}"
        );
        let h = explain(&SyncError::Transport("HTTP 500: boom".into()), "http://x");
        assert!(h.contains("answered with an error"), "{h}");
        let b = explain(
            &SyncError::Transport("bad response: eof".into()),
            "http://x",
        );
        assert!(b.contains("not like an AVIDES sync server"), "{b}");
    }

    #[test]
    fn time_formatting() {
        assert_eq!(format_time(0), "1970-01-01 00:00 UTC");
        assert_eq!(format_time(1_800_000_000), "2027-01-15 08:00 UTC");
        assert_eq!(
            format_time(951_782_400 + 3_600 * 5 + 60 * 7),
            "2000-02-29 05:07 UTC"
        );
        assert_eq!(ago(100, 90), "just now");
        assert_eq!(ago(1000, 700), "5 min ago");
        assert_eq!(ago(10_000, 0), "2 h ago");
        assert_eq!(ago(200_000, 0), "2 days ago");
    }

    #[test]
    fn conflict_copies_are_found_by_name() {
        let d = tempfile_dir("conf");
        std::fs::create_dir_all(d.join("projects")).unwrap();
        std::fs::write(d.join("projects/wing.avides"), "x").unwrap();
        std::fs::write(
            d.join("projects/wing (conflict from ipad, 2026-12-15).avides"),
            "y",
        )
        .unwrap();
        assert_eq!(
            conflict_copies(&d),
            vec!["wing (conflict from ipad, 2026-12-15)".to_string()]
        );
        assert!(conflict_copies(&d.join("nope")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tempfile_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("acd-sync-ui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The same job code the worker thread runs, against the in-memory server: push, conflict, pull.
    #[test]
    fn job_flow_with_conflict_against_memory_server() {
        let server = MemoryServer::new();
        let a = tempfile_dir("a");
        let b = tempfile_dir("b");
        std::fs::create_dir_all(a.join("projects")).unwrap();
        std::fs::write(a.join("projects/wing.avides"), "name = \"v1\"\n").unwrap();
        let cfg = |dir: &Path, dev: &str| Settings {
            enabled: true,
            server: "http://x".into(),
            token: "t".into(),
            device: dev.into(),
            folder: dir.display().to_string(),
            encrypt: false,
            last_sync: None,
        };
        let o = run_job(Job::Status, &server, &cfg(&a, "laptop"), "").unwrap();
        assert_eq!(count(&o.rows, Bucket::EditedHere), 1);
        assert!(o.at.is_none());
        let o = run_job(Job::Push, &server, &cfg(&a, "laptop"), "").unwrap();
        assert!(o.at.is_some());
        assert_eq!(count(&o.rows, Bucket::InSync), 1);
        let o = run_job(Job::Pull, &server, &cfg(&b, "ipad"), "").unwrap();
        assert_eq!(count(&o.rows, Bucket::InSync), 1);
        // Both devices edit the same project.
        std::fs::write(a.join("projects/wing.avides"), "name = \"laptop\"\n").unwrap();
        std::fs::write(b.join("projects/wing.avides"), "name = \"ipad\"\n").unwrap();
        run_job(Job::Push, &server, &cfg(&a, "laptop"), "").unwrap();
        let o = run_job(Job::Status, &server, &cfg(&b, "ipad"), "").unwrap();
        assert_eq!(count(&o.rows, Bucket::Conflict), 1);
        let o = run_job(Job::Pull, &server, &cfg(&b, "ipad"), "").unwrap();
        assert_eq!(o.conflicts.len(), 1, "{:?}", o.conflicts);
        assert!(o.conflicts[0].starts_with("wing (conflict from ipad"));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn encrypted_job_flow_needs_the_passphrase_and_never_saves_it() {
        let server = MemoryServer::new();
        let a = tempfile_dir("enc-a");
        std::fs::create_dir_all(a.join("projects")).unwrap();
        std::fs::write(a.join("projects/wing.avides"), "secret = 1\n").unwrap();
        let cfg = Settings {
            enabled: true,
            server: "http://x".into(),
            token: "t".into(),
            device: "laptop".into(),
            folder: a.display().to_string(),
            encrypt: true,
            last_sync: None,
        };
        let e = run_job(Job::Push, &server, &cfg, "").unwrap_err();
        assert!(matches!(e, SyncError::PassphraseRequired));
        assert!(explain(&e, "http://x").contains("passphrase"));
        run_job(Job::Push, &server, &cfg, "pw-for-test").unwrap();
        let stored = acd_sync::Transport::list(&server, 0).unwrap();
        let body = acd_sync::Transport::get(&server, &stored.items[0].id).unwrap();
        assert!(!body.content.contains("secret"));
        // Turning the switch off does not allow an accidental plaintext upload.
        let off = Settings {
            encrypt: false,
            ..cfg.clone()
        };
        assert!(matches!(
            run_job(Job::Push, &server, &off, "").unwrap_err(),
            SyncError::PassphraseRequired
        ));
        let e = run_job(Job::Push, &server, &cfg, "wrong").unwrap_err();
        assert!(explain(&e, "x").contains("passphrase is wrong"));
        // The settings text carries the switch, not a passphrase.
        let text = cfg.to_text();
        assert!(text.contains("encrypt=true"));
        assert!(!text.contains("pw-for-test"));
        let _ = std::fs::remove_dir_all(&a);
    }
}
