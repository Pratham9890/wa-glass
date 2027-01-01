//! Newer versions of the app: found, fetched, checked and put in place. What
//! the window shows of it is in `src/app/renew.rs`, and how a release is made
//! in `docs/updates.md`.
//!
//! An update never costs a message. A copy of the app as it was, the helper,
//! waits until the app has ended. It copies the databases, puts the new app in
//! place, and lets that one bring the data to what it needs (`--bring-data`).
//! Then it starts it (`--updated`) and waits for a sign of life. Only after
//! that the new app connects. If anything goes wrong before, the helper puts
//! back the old app and the old data.
//!
//! The helper is always of the OLD version and talks to a NEW one. So the two
//! arguments above, and the files `brought` and `started`, are a promise: every
//! later version has to keep it.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use glass_kit::{place, web, win};
use ring::{digest, signature};
use serde::{Deserialize, Serialize};

/// Where the releases are. Another place, with another key, can only be built
/// in, to try updates on a test machine.
const SITE: &str = match option_env!("WA_GLASS_UPDATE_SITE") {
    Some(s) => s,
    None => "https://github.com/Pratham9890/wa-glass/releases",
};
const KEY: &str = match option_env!("WA_GLASS_UPDATE_KEY") {
    Some(k) => k,
    None => include_str!("../art/update-key.txt"),
};
/// Built to try updates: it looks at once, also with made-up people.
pub const TRYING: bool = option_env!("WA_GLASS_UPDATE_SITE").is_some();

const MINE: &str = env!("CARGO_PKG_VERSION");
const FORMAT: u32 = 1;
/// More than this is no app.
const MOST: u64 = 500 << 20;

const NOTE: &str = "update.txt";
const NEW: &str = "new.exe";
const HELPER: &str = "helper.exe";

// ----- what is there -----

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn read(t: &str) -> Option<Self> {
        let mut parts = t.split('.').map(|p| p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
        let v = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(v))
    }
    fn mine() -> Self {
        Self::read(MINE).expect("the version in Cargo.toml")
    }
}

/// What a release says about itself.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Note {
    format: u32,
    version: String,
    exe: Item,
    setup: Item,
    /// How it keeps messages and logins, for going back to it.
    data: i64,
    login: u32,
    /// Its list of what is new, for reading before it is here.
    #[serde(default)]
    log: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Item {
    name: String,
    size: u64,
    sha256: String,
}

fn bytes(hex: &str) -> Option<Vec<u8>> {
    let hex = hex.trim();
    (hex.len() % 2 == 0 && hex.is_ascii()).then(|| (0..hex.len() / 2).map(|n| u8::from_str_radix(&hex[2 * n..2 * n + 2], 16).ok()).collect())?
}

/// The first line is the signature of everything after it.
fn open_note(text: &str, key: &str) -> Result<Note, String> {
    const FALSE: &str = "The update isn't signed by the makers of WA Glass, so it was left alone";
    let (sign, rest) = text.split_once('\n').ok_or(FALSE)?;
    let (sign, key) = (bytes(sign).ok_or(FALSE)?, bytes(key).ok_or("This copy of WA Glass can't check updates")?);
    signature::UnparsedPublicKey::new(&signature::ED25519, key).verify(rest.as_bytes(), &sign).map_err(|_| FALSE)?;
    // Another format may look different in everything else.
    #[derive(Deserialize)]
    struct Head {
        format: u32,
    }
    let head: Head = serde_json::from_str(rest).map_err(|_| FALSE)?;
    if head.format != FORMAT {
        return Err("This update has to be installed by hand. Get it from the page with the releases.".into());
    }
    let note: Note = serde_json::from_str(rest).map_err(|_| FALSE)?;
    let fine = |i: &Item| i.size <= MOST && !i.name.contains("..") && i.name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if Version::read(&note.version).is_none() || !fine(&note.exe) || !fine(&note.setup) {
        return Err(FALSE.into());
    }
    Ok(note)
}

fn same(file: &Path, item: &Item) -> bool {
    let sum = || -> std::io::Result<(u64, String)> {
        let (mut f, mut piece, mut all) = (File::open(file)?, vec![0; 1 << 18], 0);
        let mut sum = digest::Context::new(&digest::SHA256);
        loop {
            let n = f.read(&mut piece)?;
            if n == 0 {
                break;
            }
            sum.update(&piece[..n]);
            all += n as u64;
        }
        Ok((all, sum.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect()))
    };
    sum().is_ok_and(|(size, hex)| size == item.size && hex.eq_ignore_ascii_case(&item.sha256))
}

// ----- what is new -----

/// The first version that can put itself in place, so the oldest one to go
/// back to.
const FIRST: Version = Version([1, 1, 0]);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub news: Vec<String>,
    /// The one that runs, and whether it is possible to go back to it.
    pub now: bool,
    pub older: bool,
}

/// Every version with what it brought, the newest first. Also the one that
/// waits to be installed.
pub fn log(folder: &Path) -> Vec<Release> {
    let waits = std::fs::read_to_string(updates(folder).join(NOTE)).ok().and_then(|t| open_note(&t, KEY).ok());
    let newer = waits.filter(|n| Version::read(&n.version) > Some(Version::mine())).map(|n| read_log(&n.log));
    newer.filter(|l| !l.is_empty()).unwrap_or_else(|| read_log(include_str!("../CHANGELOG.md")))
}

fn read_log(text: &str) -> Vec<Release> {
    let mut all: Vec<Release> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let (version, date) = head.split_once(' ').unwrap_or((head, ""));
            let Some(v) = Version::read(version) else { continue };
            all.push(Release { version: version.into(), date: date.trim_matches(['(', ')']).into(), news: Vec::new(), now: v == Version::mine(), older: v >= FIRST && v < Version::mine() });
        } else if let (Some(r), Some(t)) = (all.last_mut(), line.strip_prefix("- ")) {
            r.news.push(t.trim().into());
        }
    }
    all
}

// ----- where things are -----

fn updates(folder: &Path) -> PathBuf {
    folder.join("updates")
}

/// The app was put here by the installer, which has to do the update too:
/// Windows lists the version.
fn installed(exe: &Path) -> bool {
    !place::portable() && exe.with_file_name("unins000.exe").exists()
}

fn read(file: PathBuf) -> Option<String> {
    std::fs::read_to_string(file).ok().map(|t| t.trim().to_string())
}

/// The arguments the app was started with, without those of an update.
fn args() -> Vec<String> {
    std::env::args().skip(1).filter(|a| a != "--updated" && a != "--update-failed").collect()
}

/// The app was started to show made-up people.
pub fn made_up() -> bool {
    asked(&["--made-up", "--play", "--long", "--aside"])
}

fn asked(flags: &[&str]) -> bool {
    std::env::args().skip(1).any(|a| flags.contains(&a.as_str()))
}

/// Updates are for people, not for tests and measuring.
pub fn on() -> bool {
    TRYING || !(made_up() || asked(&["--check", "--shots"]))
}

/// The choice in the settings.
pub fn wanted(settings: &glass_kit::store::Settings) -> bool {
    settings.read("auto update").unwrap_or(true)
}

/// An update that was fetched, checked again. Or the older version that
/// somebody asked for.
fn waiting(folder: &Path, older: bool) -> Option<Note> {
    let u = updates(folder);
    let note = open_note(&std::fs::read_to_string(u.join(NOTE)).ok()?, KEY).ok()?;
    let item = if installed(&std::env::current_exe().ok()?) { &note.setup } else { &note.exe };
    let v = Version::read(&note.version)?;
    ((if older { v < Version::mine() } else { v > Version::mine() }) && same(&u.join(NEW), item)).then_some(note)
}

/// A newer version that is here, and is not the one that did not work.
fn ready(folder: &Path) -> Option<Note> {
    waiting(folder, false).filter(|n| Some(&n.version) != read(updates(folder).join("failed")).as_ref())
}

pub enum Found {
    Nothing,
    /// It is here and can be put in place.
    Ready(String),
}

/// Looks for a newer version and fetches it. `by_hand`: also one that did not
/// work the last time.
pub fn look(folder: &Path, by_hand: bool, fetching: impl FnMut(&str)) -> Result<Found, String> {
    let u = updates(folder);
    let text = match web::agent().get(format!("{SITE}/latest/download/{NOTE}")).call() {
        Ok(mut r) => r.body_mut().read_to_string().map_err(web::why)?,
        // The newest release brings no update.
        Err(web::Error::StatusCode(404)) => return Ok(Found::Nothing),
        Err(e) => return Err(web::why(e)),
    };
    let note = open_note(&text, KEY)?;
    let bad = read(u.join("failed")).is_some_and(|v| v == note.version);
    if Version::read(&note.version) <= Some(Version::mine()) || (bad && !by_hand) {
        return Ok(Found::Nothing);
    }
    if waiting(folder, false).is_some_and(|w| w.version == note.version) {
        return Ok(Found::Ready(note.version));
    }
    fetch(folder, &note, &text, fetching)?;
    Ok(Found::Ready(note.version))
}

/// Fetches an older version that somebody wants back.
pub fn look_back(folder: &Path, version: &str, fetching: impl FnMut(&str)) -> Result<(), String> {
    let none = || format!("Version {version} can't be had any more");
    if Version::read(version).is_none_or(|v| v < FIRST || v >= Version::mine()) {
        return Err(none());
    }
    let text = match web::agent().get(format!("{SITE}/download/v{version}/{NOTE}")).call() {
        Ok(mut r) => r.body_mut().read_to_string().map_err(web::why)?,
        Err(web::Error::StatusCode(404)) => return Err(none()),
        Err(e) => return Err(web::why(e)),
    };
    let note = open_note(&text, KEY)?;
    if note.version != version {
        return Err(none());
    }
    if note.login != crate::link::LOGIN {
        return Err(format!("Version {version} can't read the login of this version, so you can't go back to it"));
    }
    fetch(folder, &note, &text, fetching)
}

fn fetch(folder: &Path, note: &Note, text: &str, mut fetching: impl FnMut(&str)) -> Result<(), String> {
    let u = updates(folder);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let item = if installed(&exe) { &note.setup } else { &note.exe };
    let cant = |e: std::io::Error| format!("The update can't be saved: {e}");
    // Before anything is fetched: can this copy be replaced at all?
    let probe = exe.with_extension("write-test");
    std::fs::write(&probe, "x").and_then(|()| std::fs::remove_file(&probe)).map_err(|_| format!("Version {} is there, but this copy of WA Glass is in a folder that can't be changed. Get it from the page with the releases.", note.version))?;
    fetching(&note.version);
    std::fs::create_dir_all(&u).map_err(cant)?;
    let file = u.join("fetched.exe");
    web::download(&format!("{SITE}/download/v{}/{}", note.version, item.name), &file, |done, _| done <= item.size)?;
    if !same(&file, item) {
        let _ = std::fs::remove_file(&file);
        return Err("The update arrived damaged. It is fetched again later.".into());
    }
    std::fs::rename(&file, u.join(NEW)).map_err(cant)?;
    std::fs::write(u.join(NOTE), text).map_err(cant)
}

// ----- from the app to the helper -----

/// What the helper has to do.
#[derive(Debug, Serialize, Deserialize)]
struct Order {
    /// The app that has to end first.
    pid: u32,
    folder: PathBuf,
    exe: PathBuf,
    setup: bool,
    version: String,
    /// The app is opened again afterwards, with these arguments.
    reopen: bool,
    args: Vec<String>,
    /// Everything is in place, it was only never started.
    only_start: bool,
    /// It is an older version, which keeps the data like this.
    older: Option<i64>,
}

fn call_helper(o: &Order) -> Result<(), String> {
    let text = serde_json::to_string(o).map_err(|e| e.to_string())?;
    Command::new(updates(&o.folder).join(HELPER)).args(["--finish-update", &text]).current_dir(&o.folder).spawn().map(drop).map_err(|e| format!("The update can't start: {e}"))
}

/// Puts the update that waits in place as soon as this app has ended. Then the
/// app opens again, if it is to `reopen`. `older`: what waits is the older
/// version from [`look_back`].
pub fn install(folder: &Path, reopen: bool, older: bool) -> Result<(), String> {
    hand_over(folder, waiting(folder, older).ok_or("The update isn't complete. It is fetched again later.")?, reopen, older)
}

/// The app ends: puts in place what is here. `found`: a search of this run
/// found it, so it may be one that did not work before.
pub fn quits(folder: &Path, found: bool) {
    if let Some(note) = if found { waiting(folder, false) } else { ready(folder) } {
        let _ = hand_over(folder, note, false, false);
    }
}

/// [`install`] with an update that was checked already.
fn hand_over(folder: &Path, note: Note, reopen: bool, older: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::copy(&exe, updates(folder).join(HELPER)).map_err(|e| format!("The update can't start: {e}"))?;
    let setup = installed(&exe);
    let args = args().into_iter().filter(|a| !a.starts_with("--update-")).collect();
    call_helper(&Order { pid: std::process::id(), folder: folder.into(), exe, setup, version: note.version, reopen, args, only_start: false, older: older.then_some(note.data) })
}

/// Before the window opens. `false`: the helper goes on from here.
pub fn opening(folder: &Path) -> bool {
    if !on() {
        return true;
    }
    let u = updates(folder);
    if std::env::args().any(|a| a == "--updated") {
        place::set_trial(true);
        return true;
    }
    if !u.is_dir() {
        return true;
    }
    // The helper is at work. It opens the app when it is done.
    if hold(&u).is_none() {
        return std::fs::write(u.join("reopen"), "").is_err();
    }
    if read(u.join("trial")).is_some_and(|v| v == MINE) && u.join(HELPER).exists() {
        let Ok(exe) = std::env::current_exe() else { return true };
        let o = Order { pid: std::process::id(), folder: folder.into(), exe, setup: false, version: MINE.into(), reopen: true, args: args(), only_start: true, older: None };
        return call_helper(&o).is_err();
    }
    // The PC was shut down before it could be put in place.
    let auto = wanted(&glass_kit::store::Settings::open(folder));
    if auto && let Some(note) = ready(folder) && hand_over(folder, note, true, false).is_ok() {
        return false;
    }
    for old in [HELPER, "trial", "reopen", "started", "brought", "fetched.part"] {
        let _ = std::fs::remove_file(u.join(old));
    }
    let _ = std::fs::remove_dir_all(u.join("backup"));
    true
}

/// The new version drew its window: it works, and may connect.
pub fn works(folder: &Path) {
    let _ = std::fs::write(updates(folder).join("started"), MINE);
    place::set_trial(false);
}

// ----- the helper -----

/// What this exe does instead of being the app, if it was started for that.
pub fn helper() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    match (args.next().as_deref(), args.next()) {
        (Some("--finish-update"), Some(text)) => Some(serde_json::from_str(&text).map_or(2, |o| finish(&o))),
        (Some("--bring-data"), Some(folder)) => {
            let folder = PathBuf::from(folder);
            let said = bring(&folder).map(|()| MINE.to_string());
            let fine = said.is_ok();
            let _ = std::fs::write(updates(&folder).join("brought"), said.unwrap_or_else(|e| e));
            Some(!fine as i32)
        }
        _ => None,
    }
}

/// Brings all data to what this version needs. Everything that changes how
/// data is kept has to happen here too, where it can still be taken back.
fn bring(folder: &Path) -> Result<(), String> {
    for dir in accounts(folder) {
        if dir.join("messages.db").exists() {
            crate::store::Store::open(&dir)?;
        }
        crate::link::bring(&dir)?;
    }
    Ok(())
}

fn accounts(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder.join("accounts")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

/// Only one helper at a time, as long as the file is open.
fn hold(u: &Path) -> Option<File> {
    OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(u.join("busy.lock")).ok()
}

fn finish(o: &Order) -> i32 {
    let u = updates(&o.folder);
    let Some(busy) = hold(&u) else { return 1 };
    if !win::ended(o.pid, Duration::from_secs(60)) {
        return 1;
    }
    let _ = std::fs::remove_file(u.join("reopen"));
    let done = if o.only_start { Ok(()) } else { put(o) };
    let reopen = |o: &Order| o.reopen || u.join("reopen").exists();
    let done = done.and_then(|()| {
        // It counts once the new app has shown itself, now or later.
        std::fs::write(u.join("trial"), &o.version).map_err(|e| e.to_string())?;
        if reopen(o) { try_out(o) } else { Ok(()) }
    });
    let code = match done {
        Ok(()) => 0,
        Err(why) => {
            back(o, &why);
            if reopen(o) {
                let _ = Command::new(&o.exe).args(&o.args).arg("--update-failed").spawn();
            }
            return 1;
        }
    };
    drop(busy);
    // Somebody opened the app in this very moment.
    if u.join("trial").exists() && u.join("reopen").exists() {
        let _ = Command::new(&o.exe).args(&o.args).spawn();
    }
    code
}

/// Copies the data, and puts the new app in place.
fn put(o: &Order) -> Result<(), String> {
    let u = updates(&o.folder);
    backup(&o.folder, &u.join("backup")).map_err(|e| format!("The data can't be copied: {e}"))?;
    if let Some(version) = o.older {
        // The older app can't know what came after it, but this one does.
        for dir in accounts(&o.folder) {
            crate::store::Store::take_back(&dir, version)?;
        }
    }
    if o.setup {
        let log = u.join("setup.log");
        // Under this name Windows shows it, should it ask for anything.
        let setup = u.join(format!("WA-Glass-{}-Setup.exe", o.version));
        std::fs::rename(u.join(NEW), &setup).map_err(|e| e.to_string())?;
        let back = if o.older.is_some() { "/GOBACK=1" } else { "/GOBACK=0" };
        let run = Command::new(&setup).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", back]).raw_arg(format!("/LOG=\"{}\"", log.display())).spawn();
        let code = run.map_err(|e| e.to_string()).and_then(|c| wait(c, Duration::from_secs(600)));
        let _ = std::fs::remove_file(&setup);
        match code? {
            Some(0) => {}
            code => return Err(format!("The installer stopped ({code:?})")),
        }
    } else {
        replace(&u.join(NEW), &o.exe)?;
    }
    let brought = u.join("brought");
    let _ = std::fs::remove_file(&brought);
    let run = Command::new(&o.exe).arg("--bring-data").arg(&o.folder).spawn().map_err(|e| e.to_string())?;
    let code = wait(run, Duration::from_secs(1800))?;
    match read(brought) {
        Some(v) if code == Some(0) && v == o.version => Ok(()),
        said => Err(format!("The new version can't use the data ({code:?}): {}", said.unwrap_or_default())),
    }
}

/// The app may be read by a scanner for a moment after it ended.
fn replace(new: &Path, exe: &Path) -> Result<(), String> {
    // Beside it first: the two may be on different drives, and a rename is
    // never half done.
    let beside = exe.with_extension("new");
    std::fs::copy(new, &beside).map_err(|e| format!("The new version can't be saved: {e}"))?;
    let start = Instant::now();
    loop {
        match std::fs::rename(&beside, exe) {
            Ok(()) => return Ok(()),
            Err(_) if start.elapsed() < Duration::from_secs(15) => std::thread::sleep(Duration::from_millis(300)),
            Err(e) => {
                let _ = std::fs::remove_file(&beside);
                return Err(format!("The app can't be replaced: {e}"));
            }
        }
    }
}

fn wait(mut c: Child, most: Duration) -> Result<Option<i32>, String> {
    let start = Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(s)) => return Ok(s.code()),
            Ok(None) if start.elapsed() < most => std::thread::sleep(Duration::from_millis(50)),
            r => {
                let _ = c.kill();
                let _ = c.wait();
                return Err(format!("It did not end: {r:?}"));
            }
        }
    }
}

/// Opens the new app and waits until it has drawn its window.
fn try_out(o: &Order) -> Result<(), String> {
    let u = updates(&o.folder);
    let started = u.join("started");
    let _ = std::fs::remove_file(&started);
    let mut app = Command::new(&o.exe).args(&o.args).arg("--updated").spawn().map_err(|e| e.to_string())?;
    let start = Instant::now();
    while !started.exists() {
        let ended = app.try_wait().map_err(|e| e.to_string())?;
        if ended.is_some() || start.elapsed() > Duration::from_secs(120) {
            let _ = app.kill();
            let _ = app.wait();
            return Err(format!("The new version does not start ({ended:?})"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // From here on the new app uses the data, and there is no way back.
    for old in [NEW, NOTE, "failed", "trial", "why.txt"] {
        let _ = std::fs::remove_file(u.join(old));
    }
    let _ = std::fs::remove_dir_all(u.join("backup"));
    Ok(())
}

/// The old app and the old data.
fn back(o: &Order, why: &str) {
    let u = updates(&o.folder);
    // This very exe is the app as it was.
    if let Ok(me) = std::env::current_exe() {
        let _ = replace(&me, &o.exe);
    }
    let _ = restore(&u.join("backup"), &o.folder);
    for old in [NEW, NOTE, "trial"] {
        let _ = std::fs::remove_file(u.join(old));
    }
    let _ = std::fs::write(u.join("failed"), &o.version);
    let _ = std::fs::write(u.join("why.txt"), why);
}

// ----- the copy of the data -----

const WHOLE: &str = "complete";

/// Databases, logins and settings, but no photos and files: an update does not
/// touch those.
fn kept(folder: &Path) -> Vec<PathBuf> {
    let files = |dir: &Path| -> Vec<PathBuf> { std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect() };
    let end = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let mut all: Vec<PathBuf> = files(folder).into_iter().filter(|p| !["lock", "png"].contains(&end(p).as_str()) && p.file_name().is_some_and(|n| n != "crash.txt")).collect();
    for dir in accounts(folder) {
        all.extend(files(&dir).into_iter().filter(|p| ["db", "db-wal", "db-shm", "txt"].contains(&end(p).as_str())));
    }
    all.iter().filter_map(|p| p.strip_prefix(folder).ok().map(PathBuf::from)).collect()
}

fn backup(folder: &Path, to: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to)?;
    for file in kept(folder) {
        let new = to.join(&file);
        std::fs::create_dir_all(new.parent().unwrap_or(to))?;
        std::fs::copy(folder.join(&file), new)?;
    }
    // Without this it is not used: half of it would be worse than none.
    std::fs::write(to.join(WHOLE), "")
}

fn restore(from: &Path, folder: &Path) -> std::io::Result<()> {
    if !from.join(WHOLE).exists() {
        return Ok(());
    }
    // What a database had not written down yet belongs to the newer one.
    for file in kept(folder).iter().filter(|f| f.extension().is_some_and(|e| e == "db-wal" || e == "db-shm")) {
        std::fs::remove_file(folder.join(file))?;
    }
    for file in kept(from).iter().filter(|f| f.as_os_str() != WHOLE) {
        std::fs::copy(from.join(file), folder.join(file))?;
    }
    std::fs::remove_dir_all(from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn signed(pair: &Ed25519KeyPair, text: &str) -> String {
        format!("{}\n{text}", hex(pair.sign(text.as_bytes()).as_ref()))
    }
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wa-glass update {}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    const SAYS: &str = r#"{"format":1,"version":"1.10.0","exe":{"name":"wa-glass.exe","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"},"setup":{"name":"s.exe","size":1,"sha256":""},"data":1,"login":1}"#;

    #[test]
    fn versions_are_numbers() {
        let v = |t| Version::read(t);
        assert!(v("1.10.0") > v("1.9.3") && v("2.0.0") > v("1.99.99") && v("1.0.0") == v("1.0.0"));
        for bad in ["", "1", "1.0", "1.0.0.0", "v1.0.0", "1.0.0-beta", "1.+1.0", "1. 0.0"] {
            assert_eq!(v(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_what_is_signed_counts() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let other = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        let key = hex(pair.public_key().as_ref());
        assert_eq!(open_note(&signed(&pair, SAYS), &key).unwrap().version, "1.10.0");
        assert!(open_note(&signed(&other, SAYS), &key).is_err());
        assert!(open_note(&signed(&pair, SAYS).replace("1.10.0", "1.11.0"), &key).is_err());
        assert!(open_note(SAYS, &key).is_err());
        assert!(open_note("", &key).is_err());
        // Signed, and still not taken: a way out of the folder, and a later format.
        assert!(open_note(&signed(&pair, &SAYS.replace("s.exe", "../s.exe")), &key).is_err());
        assert!(open_note(&signed(&pair, r#"{"format":2}"#), &key).unwrap_err().contains("by hand"));
    }

    #[test]
    fn the_key_that_is_built_in_is_one() {
        assert_eq!(bytes(KEY).map(|k| k.len()), Some(32));
    }

    #[test]
    fn this_version_stands_first_in_the_list() {
        let all = read_log(include_str!("../CHANGELOG.md"));
        assert_eq!(all[0].version, MINE, "CHANGELOG.md has to begin with the version in Cargo.toml");
        assert!(all[0].now && all.iter().all(|r| !r.news.is_empty() && !r.date.is_empty()));
        assert!(all.windows(2).all(|w| Version::read(&w[0].version) > Version::read(&w[1].version)));
        // The first one has no way to come back from it.
        assert!(!all.last().unwrap().older);
    }

    #[test]
    fn a_damaged_file_is_noticed() {
        let dir = folder("sum");
        let note: Note = serde_json::from_str(SAYS).unwrap();
        for (text, good) in [("abc", true), ("abd", false), ("abcd", false)] {
            std::fs::write(dir.join("f"), text).unwrap();
            assert_eq!(same(&dir.join("f"), &note.exe), good);
        }
        assert!(!same(&dir.join("none"), &note.exe));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_old_data_comes_back() {
        let dir = folder("back");
        let account = dir.join("accounts").join("a");
        std::fs::create_dir_all(account.join("media")).unwrap();
        let put = |p: &Path, t: &str| std::fs::write(p, t).unwrap();
        let (db, wal) = (account.join("messages.db"), account.join("messages.db-wal"));
        put(&db, "old");
        put(&dir.join("settings.txt"), "a=1");
        put(&dir.join("in-use.lock"), "");
        put(&account.join("media").join("photo.jpg"), "photo");
        let copy = dir.join("updates").join("backup");
        backup(&dir, &copy).unwrap();
        assert!(!copy.join("in-use.lock").exists() && !copy.join("accounts/a/media").exists());
        // The new version changes everything, and leaves something unwritten.
        put(&db, "new");
        put(&wal, "new");
        put(&dir.join("settings.txt"), "b=2");
        restore(&copy, &dir).unwrap();
        assert_eq!(std::fs::read_to_string(&db).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(dir.join("settings.txt")).unwrap(), "a=1");
        assert!(!wal.exists() && !copy.exists() && !dir.join(WHOLE).exists());
        // Half a copy is not used.
        std::fs::create_dir_all(copy.join("accounts/a")).unwrap();
        put(&copy.join("accounts/a/messages.db"), "half");
        restore(&copy, &dir).unwrap();
        assert_eq!(std::fs::read_to_string(&db).unwrap(), "old");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
