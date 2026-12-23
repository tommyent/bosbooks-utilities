//! The app's own updates on Windows, doing what Sparkle does on the Mac (sparkle.rs). The feed is a JSON file:
//! `signed`, a text that names a version, its Setup file, that file's size, notes and signature; and `signature` over
//! that exact text. Nothing in it is believed before the signature holds, and nothing runs before the file's own
//! signature does. scripts/update-feed.py writes the feed.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::os::{CURL, data_dir, detached};
use crate::{App, UpdateStage, UpdateWindow};
use ed25519_compact::{PublicKey, Signature};
use serde_json::{Value, json};
use slint::{CloseRequestResponse, ComponentHandle, Weak};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const FEED: &str = "https://tommyent.github.io/bosbooks-utilities/windows-update.json";
/// The only place a Setup file may come from.
const FILES: &str = "https://github.com/tommyent/bosbooks-utilities/releases/download/";
/// The same key as SUPublicEDKey in scripts/Info.plist. The private half is in the Keychain of the Mac that makes the
/// releases. This, and not a Windows code signature, is what says an update is the app's own.
const KEY: [u8; 32] = [
    0x98, 0x13, 0xdd, 0xbb, 0xa4, 0x40, 0x98, 0x13, 0xcf, 0x44, 0xcd, 0x3e, 0x15, 0x56, 0x4e, 0x93, 0x4d, 0x45, 0x58,
    0x27, 0x8f, 0x48, 0x89, 0xd8, 0xd9, 0xf4, 0x2c, 0xb0, 0xd8, 0xf1, 0x97, 0xff,
];
const MAX_FEED: u64 = 256 << 10;
const MAX_SETUP: u64 = 300 << 20;

fn verify(key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    PublicKey::new(*key).verify(message, &Signature::new(*signature)).is_ok()
}

/// "0.10.0" as three numbers, so it is newer than 0.9.0. Anything else is no version.
fn version(text: &str) -> Option<[u32; 3]> {
    let part = |p: &str| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok())?;
    text.split('.').map(part).collect::<Option<Vec<u32>>>()?.try_into().ok()
}

fn signature(hex: &str) -> Option<[u8; 64]> {
    if hex.len() != 128 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 64];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// A newer version, from a feed whose signature held.
#[derive(Clone, Debug, PartialEq)]
struct Update {
    version: String,
    notes: String,
    url: String,
    size: u64,
    signature: [u8; 64],
}

/// `None` when the feed's version is the running one or older.
fn read_feed(body: &[u8], key: &[u8; 32], running: &str) -> Result<Option<Update>, String> {
    let outer: Value = serde_json::from_slice(body).map_err(|_| "the list of versions can't be read")?;
    let (Some(signed), Some(sig)) = (outer["signed"].as_str(), outer["signature"].as_str()) else {
        return Err("the list of versions can't be read".into());
    };
    if !signature(sig).is_some_and(|sig| verify(key, signed.as_bytes(), &sig)) {
        return Err("the list of versions isn't signed by this app's makers".into());
    }
    let incomplete = || "the list of versions is incomplete".to_string();
    let json: Value = serde_json::from_str(signed).map_err(|_| incomplete())?;
    let text = |name: &str| json[name].as_str().map(str::to_owned).ok_or_else(incomplete);
    let update = Update {
        version: text("version")?,
        notes: text("notes")?,
        url: text("url")?,
        size: json["size"].as_u64().filter(|size| *size > 0).ok_or_else(incomplete)?,
        signature: signature(&text("signature")?).ok_or_else(incomplete)?,
    };
    let offered = version(&update.version).ok_or_else(incomplete)?;
    if version(running).is_none_or(|running| offered <= running) {
        return Ok(None);
    }
    if !update.url.starts_with(FILES) || update.size > MAX_SETUP {
        return Err("the new version isn't where this app downloads from".into());
    }
    Ok(Some(update))
}

/// curl for a file of at most `limit` bytes, over HTTPS also when GitHub sends it on to another address.
fn curl(url: &str, limit: u64) -> Command {
    let mut command = detached(CURL[0]);
    command.args(&CURL[1..]).args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-redirs", "4"]);
    // Gives up on a connection that stalls, however long the whole download takes.
    command.args(["--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "60"]);
    command.args(["--max-filesize", &limit.to_string(), url]);
    command
}

fn run(mut command: Command, cancel: Receiver<()>) -> Result<Vec<u8>, String> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("the download couldn't start: {e}"))?;
    // Drain both pipes while waiting so a full pipe can't stall curl.
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let (mut body, mut error) = (Vec::new(), Vec::new());
    let status = thread::scope(|scope| {
        let output = scope.spawn(|| stdout.read_to_end(&mut body));
        let errors = scope.spawn(|| stderr.read_to_end(&mut error));
        while child.try_wait()?.is_none() {
            if cancel.recv_timeout(Duration::from_millis(100)) != Err(RecvTimeoutError::Timeout) {
                let _ = child.kill();
                break;
            }
        }
        let status = child.wait()?;
        output.join().unwrap()?;
        errors.join().unwrap()?;
        Ok::<_, std::io::Error>(status)
    })
    .map_err(|e| format!("the download failed: {e}"))?;
    if status.success() {
        return Ok(body);
    }
    Err(format!("the download failed. Check your internet connection. ({})", String::from_utf8_lossy(&error).trim()))
}

fn check(cancel: Receiver<()>) -> Result<Option<Update>, String> {
    read_feed(&run(curl(FEED, MAX_FEED), cancel)?, &KEY, VERSION)
}

/// Where Setup files are downloaded: under %LOCALAPPDATA%, which only this person and an administrator can write.
fn folder() -> PathBuf {
    data_dir().join("Updates")
}

/// A Setup file whose signature held, kept open so that nothing can change or replace it before it has started.
#[derive(Debug)]
struct Setup {
    path: PathBuf,
    _held: File,
}

/// Checks the file through the handle that then guards it, so the file checked is the file that runs.
fn hold(path: PathBuf, update: &Update, key: &[u8; 32]) -> Result<Setup, String> {
    let unread = |e: std::io::Error| format!("the download can't be read: {e}");
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1); // others may read it, not write or delete it
    let mut held = options.open(&path).map_err(unread)?;
    let mut bytes = Vec::new();
    held.by_ref().take(update.size + 1).read_to_end(&mut bytes).map_err(unread)?;
    if bytes.len() as u64 != update.size || !verify(key, &bytes, &update.signature) {
        drop(held);
        let _ = fs::remove_file(&path);
        return Err("the download isn't signed by this app's makers".into());
    }
    Ok(Setup { path, _held: held })
}

fn download(update: &Update, cancel: Receiver<()>) -> Result<Setup, String> {
    fs::create_dir_all(folder()).map_err(|e| format!("the download can't be saved: {e}"))?;
    // A name of its own: a download that was cancelled may still be writing to the last one.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let path = folder().join(format!("Setup-{}-{now}.exe", update.version));
    let mut command = curl(&update.url, update.size);
    command.arg("-o").arg(&path);
    run(command, cancel)?;
    hold(path, update, &KEY)
}

impl Setup {
    /// Setup shows its progress, asks nothing, and opens the app again whether or not it succeeded (windows/setup.iss).
    fn start(&self) -> std::io::Result<()> {
        Command::new(&self.path).args(["/SILENT", "/NORESTART", "/RELAUNCH=1"]).spawn().map(drop)
    }
}

/// What the app remembers about updates.
#[derive(Clone, Debug, Default, PartialEq)]
struct Prefs {
    /// `None` until the person has answered.
    automatic: Option<bool>,
    launched_before: bool,
    skipped: Option<String>,
}

impl Prefs {
    fn read(path: &Path) -> Prefs {
        let json: Value = fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Prefs {
            automatic: json["automatic"].as_bool(),
            launched_before: json["launchedBefore"] == true,
            skipped: json["skipped"].as_str().map(str::to_owned),
        }
    }

    fn save(&self, path: &Path) {
        let json =
            json!({"automatic": self.automatic, "launchedBefore": self.launched_before, "skipped": self.skipped});
        // Losing it only means that the app asks again.
        let _ = path.parent().map(fs::create_dir_all);
        let _ = fs::write(path, json.to_string());
    }
}

enum News {
    Checked { asked: bool, result: Result<Option<Update>, String> },
    Downloaded(Result<Setup, String>),
}

pub struct Updater(Rc<State>);

struct Request {
    news: Receiver<News>,
    // Dropping this on Cancel or a new request wakes the worker to stop curl.
    _cancel: Sender<()>,
}

struct State {
    window: UpdateWindow,
    app: Weak<App>,
    prefs: RefCell<Prefs>,
    update: RefCell<Option<Update>>,
    setup: RefCell<Option<Setup>>,
    request: RefCell<Option<Request>>,
}

fn prefs_file() -> PathBuf {
    data_dir().join("updates.json")
}

impl State {
    fn show(&self, stage: UpdateStage) {
        self.window.set_stage(stage);
        let _ = self.window.show();
    }

    fn close(&self) {
        self.request.take();
        self.window.set_stage(UpdateStage::Closed);
        self.setup.take();
        let _ = self.window.hide();
    }

    fn fail(&self, what: &str, why: &str) {
        self.window.set_problem(format!("BosBooks Utilities couldn't {what}: {why}.").into());
        self.show(UpdateStage::Failed);
    }

    fn remember(&self, change: impl FnOnce(&mut Prefs)) {
        let mut prefs = self.prefs.borrow_mut();
        change(&mut prefs);
        prefs.save(&prefs_file());
    }

    /// A retry can be at the same stage when an older request finishes.
    fn new_request(&self) -> (Sender<News>, Receiver<()>) {
        let (send, receive) = channel();
        let (cancel, cancelled) = channel();
        self.request.replace(Some(Request { news: receive, _cancel: cancel }));
        (send, cancelled)
    }

    /// Runs `work` away from the window, which then hears the news.
    fn later(&self, work: impl FnOnce(Receiver<()>) -> News + Send + 'static) {
        let (news, cancel) = self.new_request();
        let window = self.window.as_weak();
        thread::spawn(move || {
            if news.send(work(cancel)).is_ok() {
                let _ = window.upgrade_in_event_loop(|window| window.invoke_news());
            }
        });
    }

    fn receive(&self) {
        let news = self.request.borrow().as_ref().and_then(|r| r.news.try_recv().ok());
        if let Some(news) = news {
            self.hear(news);
        }
    }

    /// The person asked. With an answer or an update already in the window, that comes to the front instead.
    fn ask(&self) {
        // Showing a window that's open already leaves it behind the others.
        let _ = self.window.hide();
        match self.window.get_stage() {
            UpdateStage::Closed | UpdateStage::Current | UpdateStage::Failed => self.check(true),
            stage => self.show(stage),
        }
    }

    fn check(&self, asked: bool) {
        if asked {
            self.show(UpdateStage::Checking);
        }
        self.later(move |cancel| News::Checked { asked, result: check(cancel) });
    }

    /// An answer counts only while what asked for it is still there: closing the window cancels.
    fn hear(&self, news: News) {
        match (news, self.window.get_stage()) {
            (News::Checked { asked: true, result }, UpdateStage::Checking) => match result {
                Ok(Some(update)) => self.offer(update),
                Ok(None) => self.show(UpdateStage::Current),
                Err(why) => self.fail("check for updates", &why),
            },
            // By itself, the app speaks up only about something new.
            (News::Checked { asked: false, result: Ok(Some(update)) }, UpdateStage::Closed)
                if self.prefs.borrow().skipped.as_ref() != Some(&update.version) =>
            {
                self.offer(update)
            }
            (News::Downloaded(Ok(setup)), UpdateStage::Downloading) => {
                *self.setup.borrow_mut() = Some(setup);
                self.show(UpdateStage::Ready);
            }
            (News::Downloaded(Err(why)), UpdateStage::Downloading) => self.fail("update", &why),
            _ => {}
        }
    }

    fn offer(&self, update: Update) {
        self.window.set_version(update.version.as_str().into());
        self.window.set_notes(update.notes.as_str().into());
        *self.update.borrow_mut() = Some(update);
        self.show(UpdateStage::Offer);
    }

    fn install(&self) {
        // Restarting now would stop a job halfway, or lose the keys the person hasn't saved yet.
        if self.app.upgrade().is_none_or(|app| app.get_busy()) {
            return;
        }
        let Some(started) = self.setup.borrow().as_ref().map(Setup::start) else {
            return;
        };
        match started {
            // Setup replaces the program, so it has to be gone.
            Ok(()) => drop(slint::quit_event_loop()),
            Err(e) => self.fail("update", &format!("Setup didn't start: {e}")),
        }
    }
}

impl Updater {
    /// Only for the copy that Setup installed, which leaves its uninstaller beside it: Setup replaces no other one.
    pub fn start(app: &App) -> Option<Updater> {
        let exe = std::env::current_exe().ok()?;
        if !cfg!(windows) || !exe.with_file_name("unins000.exe").exists() {
            return None;
        }
        // Earlier downloads. A Setup that is still finishing keeps its file until next time.
        let _ = fs::remove_dir_all(folder());
        let window = UpdateWindow::new().ok()?;
        window.set_running(VERSION.into());
        let state = Rc::new(State {
            window,
            app: app.as_weak(),
            prefs: RefCell::new(Prefs::read(&prefs_file())),
            update: RefCell::new(None),
            setup: RefCell::new(None),
            request: RefCell::default(),
        });
        let on = |act: fn(&State)| {
            let state = Rc::downgrade(&state);
            move || {
                if let Some(state) = state.upgrade() {
                    act(&state);
                }
            }
        };
        let window = &state.window;
        window.on_news(on(State::receive));
        window.on_dismiss(on(State::close));
        window.on_automatic(on(|state| {
            state.remember(|prefs| prefs.automatic = Some(true));
            state.close();
            state.check(false);
        }));
        window.on_manual(on(|state| {
            state.remember(|prefs| prefs.automatic = Some(false));
            state.close();
        }));
        window.on_skip(on(|state| {
            let version = state.update.borrow().as_ref().map(|update| update.version.clone());
            state.remember(|prefs| prefs.skipped = version);
            state.close();
        }));
        window.on_download(on(|state| {
            let Some(update) = state.update.borrow().clone() else {
                return;
            };
            state.show(UpdateStage::Downloading);
            state.later(move |cancel| News::Downloaded(download(&update, cancel)));
        }));
        window.on_install(on(State::install));
        let close = on(State::close);
        window.window().on_close_requested(move || {
            close();
            CloseRequestResponse::HideWindow
        });

        let prefs = state.prefs.borrow().clone();
        match prefs.automatic {
            Some(true) => state.check(false),
            Some(false) => {}
            // The question waits for the second launch.
            None if prefs.launched_before => state.show(UpdateStage::Question),
            None => state.remember(|prefs| prefs.launched_before = true),
        }
        app.set_updatable(true);
        app.on_check_for_updates(on(State::ask));
        Some(Updater(state))
    }

    pub fn busy(&self, busy: bool) {
        self.0.window.set_busy(busy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_compact::{KeyPair, Seed};

    const SETUP: &[u8] = b"made-up setup";

    #[test]
    fn curl_returns_output_or_reports_the_error() {
        let execute = |option: &str| {
            let (_keep, cancel) = channel();
            let mut command = detached(CURL[0]);
            command.args(&CURL[1..]).arg(option);
            run(command, cancel)
        };
        assert!(execute("--version").unwrap().starts_with(b"curl "));
        assert!(execute("--unknown-option").unwrap_err().contains("--unknown-option"));
    }

    #[test]
    fn retry_ignores_a_cancelled_download() {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        use slint::platform::{Platform, PlatformError, WindowAdapter};
        struct Headless;
        impl Platform for Headless {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
                Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
            }
        }
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        let app = App::new().unwrap();
        let state = State {
            window: UpdateWindow::new().unwrap(),
            app: app.as_weak(),
            prefs: RefCell::default(),
            update: RefCell::default(),
            setup: RefCell::default(),
            request: RefCell::default(),
        };
        state.show(UpdateStage::Downloading);
        let (old, _) = state.new_request();
        state.close();
        state.show(UpdateStage::Downloading);
        let (retry, _) = state.new_request();
        let _ = old.send(News::Downloaded(Err("first download timed out".into())));
        state.receive();
        assert_eq!(state.window.get_stage(), UpdateStage::Downloading);
        retry.send(News::Downloaded(Err("retry timed out".into()))).unwrap();
        state.receive();
        assert_eq!(state.window.get_stage(), UpdateStage::Failed);

        #[cfg(target_os = "macos")]
        {
            let (tx, rx) = channel();
            state.show(UpdateStage::Downloading);
            state.later(move |cancel| {
                let mut command = detached("/bin/sleep");
                command.arg("1");
                tx.send(run(command, cancel)).unwrap();
                News::Downloaded(Err("finished".into()))
            });
            state.close();
            assert!(rx.recv().unwrap().is_err(), "Cancel let the transfer run to completion");
        }
    }

    /// A key for these tests only: anyone can make it from this seed.
    fn pair() -> KeyPair {
        KeyPair::from_seed(Seed::new([7; 32]))
    }

    fn sign(message: &[u8]) -> String {
        pair().sk.sign(message, None).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn entry(version: &str) -> Value {
        json!({"version": version, "url": format!("{FILES}windows-v{version}/Setup.exe"), "size": SETUP.len(),
            "notes": "Better buttons", "signature": sign(SETUP)})
    }

    fn feed(entry: &Value) -> String {
        let signed = entry.to_string();
        json!({"signed": signed, "signature": sign(signed.as_bytes())}).to_string()
    }

    fn read(feed: &str) -> Result<Option<Update>, String> {
        read_feed(feed.as_bytes(), &pair().pk, "0.3.0")
    }

    #[test]
    fn the_key_here_is_the_one_that_signs_releases() {
        // Made by the private half with Sparkle's sign_update.
        let sample = signature(
            "e3af441f1cb571423079c988b83ab52462daacfb6babf85a5eb56b8941baa140\
             5c879243f5254432d323ccbccf96ec7a9b91155ea675cbc1662057b57dd00501",
        );
        assert!(verify(&KEY, b"Freshbos Utilities", &sample.unwrap()));
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        let offered = |version: &str| read(&feed(&entry(version))).map(|update| update.map(|u| u.version));
        assert_eq!(offered("0.3.1"), Ok(Some("0.3.1".into())));
        assert_eq!(offered("0.10.0"), Ok(Some("0.10.0".into())), "numbers, not letters");
        for old in ["0.3.0", "0.2.9"] {
            assert_eq!(offered(old), Ok(None), "{old}");
        }
        for odd in ["0.4", "0.4.0-beta", "+1.0.0", "1..0", "", "99999999999.0.0"] {
            assert!(offered(odd).is_err(), "{odd}");
        }
    }

    #[test]
    fn a_feed_that_isnt_signed_whole_is_refused() {
        let good = feed(&entry("0.3.1"));
        assert!(read(&good).unwrap().is_some());
        for bad in [good.replace("0.3.1", "0.4.0"), json!({"signed": "{}", "signature": "ab"}).to_string()] {
            assert_eq!(read(&bad), Err("the list of versions isn't signed by this app's makers".into()));
        }
        assert!(read_feed(good.as_bytes(), &KEY, "0.3.0").is_err(), "another key");
        assert!(read("<html>").is_err() && read("{}").is_err());
    }

    #[test]
    fn a_signed_feed_must_still_make_sense() {
        let changed = |name: &str, value: Value| {
            let mut entry = entry("0.3.1");
            entry[name] = value;
            read(&feed(&entry))
        };
        for url in
            ["https://evil.test/Setup.exe", "http://github.com/tommyent/bosbooks-utilities/releases/download/S.exe"]
        {
            assert!(changed("url", url.into()).is_err(), "{url}");
        }
        for size in [json!(0), json!(-1), json!(1.5), json!(MAX_SETUP + 1), Value::Null] {
            assert!(changed("size", size.clone()).is_err(), "{size}");
        }
        assert!(changed("signature", Value::Null).is_err() && changed("notes", Value::Null).is_err());
    }

    #[test]
    fn only_the_signed_setup_file_is_kept() {
        let update = read(&feed(&entry("0.3.1"))).unwrap().unwrap();
        let path = std::env::temp_dir().join(format!("fbu-setup-{}.exe", std::process::id()));
        for wrong in [&b"made-up setuq"[..], b"made-up", b"made-up setup and more", b""] {
            fs::write(&path, wrong).unwrap();
            assert!(hold(path.clone(), &update, &pair().pk).is_err());
            assert!(!path.exists(), "a refused file is removed");
        }
        fs::write(&path, SETUP).unwrap();
        let setup = hold(path.clone(), &update, &pair().pk).unwrap();
        #[cfg(windows)]
        assert!(fs::write(&path, "changed").is_err() && fs::remove_file(&path).is_err(), "held");
        assert_eq!(fs::read(&setup.path).unwrap(), SETUP);
        drop(setup);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn remembers_the_answers() {
        let path = std::env::temp_dir().join(format!("fbu-updates-{}.json", std::process::id()));
        assert_eq!(Prefs::read(&path), Prefs::default());
        let prefs = Prefs { automatic: Some(false), launched_before: true, skipped: Some("0.3.1".into()) };
        prefs.save(&path);
        assert_eq!(Prefs::read(&path), prefs);
        fs::remove_file(&path).unwrap();
    }
}
