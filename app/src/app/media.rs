//! Photos and files in messages: fetched when they come into view, read
//! beside the window, opened and saved.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use glass_kit::prelude::*;
use glass_kit::{image, win};

use super::Pools;
use crate::model::{Ask, Kind, Message, Status};

/// Photos in a chat are read at this size, and at the other one once they are
/// lifted, which is enough for the whole window.
const SMALL: u32 = 900;
const LARGEST: u32 = 2200;
/// So many photos stay in memory.
const KEPT: usize = 60;
/// And no more than this, in bytes: large ones are as much as ten others.
const ROOM: usize = 320 << 20;
/// A frame takes in no more new pixels than this, so that it is not late.
const AT_ONCE: u32 = 3_000_000;
/// Files that a program of Windows only shows. Anything else is not opened,
/// because it could do something, but shown in its folder.
const SHOWS: [&str; 25] = [
    "pdf", "txt", "csv", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "mp4", "mp3", "m4a", "ogg", "wav",
];

/// A picture that was read, or a file that was saved.
pub enum Got {
    /// `small` are its smaller versions.
    Picture { id: String, size: (u32, u32), rgba: Vec<u8>, small: Vec<Vec<u8>>, level: u8 },
    NoPicture(String),
    Saved(Result<PathBuf, String>),
}

pub struct Media {
    pub jobs: Jobs<Got>,
    /// Read, and waits for its frame.
    came: VecDeque<Got>,
    /// How much memory a picture takes.
    bytes: HashMap<String, usize>,
    /// Width by height of the pictures.
    pub aspect: HashMap<String, f32>,
    /// How good the picture is that was asked for, and the one that is
    /// there: 1 what came with the message, 2 for the chat, 3 for the window.
    asked: HashMap<String, u8>,
    shown: HashMap<String, u8>,
    /// When it was looked at last.
    pub(super) seen: HashMap<String, f64>,
    /// Asked for at the connection, and how much has come.
    pub part: HashMap<String, f32>,
    pub(super) failed: HashSet<String>,
    /// Photos, videos and files are fetched without asking.
    pub auto: [bool; 3],
    /// Opened as soon as it is here.
    open: HashSet<String>,
}

impl Media {
    pub fn new(ctx: &Context, shell: &Shell) -> Self {
        let read = |name: &str, or: bool| shell.settings.read(&format!("fetch {name}")).unwrap_or(or);
        Self {
            jobs: Jobs::new(ctx),
            came: VecDeque::new(),
            bytes: HashMap::new(),
            aspect: HashMap::new(),
            asked: HashMap::new(),
            shown: HashMap::new(),
            seen: HashMap::new(),
            part: HashMap::new(),
            failed: HashSet::new(),
            auto: [read("photos", true), read("videos", false), read("files", false)],
            open: HashSet::new(),
        }
    }
    /// The picture of this message is there already.
    pub fn have(&mut self, id: &str) {
        self.asked.insert(id.into(), 2);
        self.shown.insert(id.into(), 2);
    }
    /// It could not be had.
    pub fn lost(&self, id: &str) -> bool {
        self.failed.contains(id)
    }
    pub fn clear(&mut self) {
        self.bytes.clear();
        self.aspect.clear();
        self.asked.clear();
        self.shown.clear();
        self.seen.clear();
        self.part.clear();
        self.failed.clear();
        self.open.clear();
    }
}

/// "1.2 MB"
pub fn size_word(bytes: u64) -> String {
    match bytes {
        0 => String::new(),
        1..=999_999 => format!("{} KB", bytes.div_ceil(1000)),
        1_000_000..=999_999_999 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

/// A name that Windows takes and that goes nowhere else than into its folder.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = last.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c) && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let clean = clean.trim().trim_matches('.').trim();
    let stem = clean.split('.').next().unwrap_or("").to_uppercase();
    let taken = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    let short: String = clean.chars().rev().take(120).collect::<Vec<_>>().into_iter().rev().collect();
    if short.is_empty() || taken { format!("File {short}").trim().to_string() } else { short }
}

/// Copies a file into a folder under a name that is still free there.
fn copy_to(file: &Path, folder: &Path, name: &str) -> Result<PathBuf, String> {
    let name = safe_name(name);
    let (stem, end) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.clone(), String::new()),
    };
    std::fs::create_dir_all(folder).map_err(|e| format!("Can't make the folder: {e}"))?;
    for n in 1..1000 {
        let to = folder.join(if n == 1 { format!("{stem}{end}") } else { format!("{stem} ({n}){end}") });
        // Never writes over anything that is there.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(mut out) => {
                let done = std::fs::File::open(file).and_then(|mut f| std::io::copy(&mut f, &mut out));
                return done.map(|_| to.clone()).map_err(|e| {
                    let _ = std::fs::remove_file(&to);
                    format!("Can't save it: {e}")
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("Can't save it: {e}")),
        }
    }
    Err("There are too many files with that name".into())
}

/// With its smaller versions, which would cost a frame time.
fn picture(id: String, size: (u32, u32), rgba: Vec<u8>, level: u8) -> Got {
    let small = glass_kit::rust_glass::halves(size.0, size.1, &rgba);
    Got::Picture { id, size, rgba, small, level }
}

fn read_picture(data: &[u8], most: u32) -> Option<((u32, u32), Vec<u8>)> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(600 * 1024 * 1024);
    r.limits(limits);
    let p = r.decode().ok()?;
    let p = if p.width().max(p.height()) > most { p.resize(most, most, image::imageops::FilterType::Triangle) } else { p };
    let p = p.into_rgba8();
    Some((p.dimensions(), p.into_raw()))
}

impl Pools {
    /// Whether a message has a picture that is shown in it.
    pub(super) fn pic(&self, m: &Message) -> bool {
        self.pictures.contains_key(&m.id) || (matches!(m.kind, Kind::Photo | Kind::Video | Kind::Sticker) && m.media.is_some())
    }

    pub(super) fn aspect(&self, m: &Message) -> f32 {
        let said = m.media.as_ref().filter(|p| p.width > 0 && p.height > 0).map(|p| p.width as f32 / p.height as f32);
        self.media.aspect.get(&m.id).copied().or(said).unwrap_or(if self.made_up { 1.9 } else { 1.0 }).clamp(0.2, 5.0)
    }

    /// The shape of the picture itself. The made-up ones are square.
    pub(super) fn shape(&self, m: &Message) -> f32 {
        if self.made_up && !self.media.aspect.contains_key(&m.id) { 1.0 } else { self.aspect(m) }
    }

    /// This message is in view: gets its picture ready.
    pub(super) fn look_at(&mut self, m: &Message, large: bool, now: f64) {
        let Some(p) = m.media.as_ref() else { return };
        if self.made_up && p.file.is_none() {
            return;
        }
        let wanted = p.file.is_none() && super::clips::at_once(m, self.media.auto);
        if !self.pic(m) {
            if wanted {
                self.fetch(m);
            }
            return;
        }
        let id = m.id.clone();
        self.media.seen.insert(id.clone(), now);
        let asked = self.media.asked.get(&id).copied().unwrap_or(0);
        if let Some(file) = p.file.clone() {
            let (level, size) = if large { (3, LARGEST) } else { (2, SMALL) };
            if asked >= level {
                return;
            }
            self.media.asked.insert(id.clone(), level);
            let film = m.kind == Kind::Video;
            if film && level == 3 {
                return;
            }
            self.media.jobs.run_in_line(move || {
                if film {
                    let got = glass_kit::film::still(&file, size);
                    return got.map_or(Got::NoPicture(id.clone()), |s| picture(id, (s.picture.width, s.picture.height), s.picture.rgba, level));
                }
                let got = std::fs::read(&file).ok().and_then(|d| read_picture(&d, size));
                got.map_or(Got::NoPicture(id.clone()), |(size, rgba)| picture(id, size, rgba, level))
            });
            return;
        }
        if !p.preview.is_empty() && asked == 0 {
            self.media.asked.insert(id.clone(), 1);
            let data = p.preview.clone();
            self.media.jobs.run_in_line(move || {
                let got = read_picture(&data, 400);
                got.map_or(Got::NoPicture(id.clone()), |(size, rgba)| picture(id, size, rgba, 1))
            });
        }
        if wanted {
            self.fetch(m);
        }
    }

    pub(super) fn fetch(&mut self, m: &Message) {
        if !self.made_up && !self.media.part.contains_key(&m.id) && !self.media.failed.contains(&m.id) {
            self.media.part.insert(m.id.clone(), 0.0);
            self.ask(Ask::Fetch { chat: m.chat.clone(), id: m.id.clone() });
        }
    }

    /// How far a file is, gliding between what is known, and how much of the
    /// bar can be seen: it fills up before it goes.
    pub(super) fn way(&self, ui: &mut Ui, m: &Message) -> (f32, f32) {
        let part = self.media.part.get(&m.id);
        let (id, seen) = (Id::new(("way", &m.id)), Id::new(("way seen", &m.id)));
        let (at, was) = (ui.ctx.get::<Spring>(id).value, ui.ctx.get::<Spring>(seen).value);
        let lost = m.status == Status::Failed || self.media.lost(&m.id);
        if part.is_none() && was < 0.01 {
            if at != 0.0 {
                ui.ctx.set(id, Spring::default());
            }
            return (0.0, 0.0);
        }
        // A little is there from the start, so it is seen to have begun.
        let to = part.map_or(if lost { at } else { 1.0 }, |p| 0.05 + 0.95 * p);
        let at = ui.ctx.animate(id, to, Tuning::new(0.6, 1.0)).clamp(0.0, 1.0);
        let stays = part.is_some() || (!lost && at < 0.985 && was > 0.3);
        (at, ui.ctx.animate_bool(seen, stays, Tuning::new(0.3, 1.0)).clamp(0.0, 1.0))
    }

    /// The bar for that.
    pub(super) fn way_bar(p: &mut Painter, r: Rect, (at, seen): (f32, f32), ink: Color) {
        p.fill(r, Corner::Capsule, ink.alpha(0.2 * seen));
        let w = (r.width() * at).max(r.height());
        p.fill(Rect::from_min_size(r.min, vec2(w, r.height())), Corner::Capsule, ink.alpha(0.95 * seen));
    }

    /// The same in words, for who can't see it.
    pub(super) fn way_words(&self, m: &Message) -> String {
        self.media.part.get(&m.id).map_or(String::new(), |p| format!(", {} {:.0} %", if m.own { "sending" } else { "getting it" }, p * 100.0))
    }

    /// What is under the name of a file.
    pub(super) fn file_word(&self, m: &Message) -> String {
        let Some(p) = &m.media else { return "Open it on your phone".into() };
        let size = size_word(p.size);
        match (p.file.is_some(), size.is_empty()) {
            (_, true) => "Open".into(),
            (true, _) => format!("Open, {size}"),
            (false, _) => format!("Download and open, {size}"),
        }
    }

    /// A file in a message was clicked.
    pub(super) fn open_file(&mut self, shell: &mut Shell, m: &Message) {
        let Some(p) = &m.media else { return };
        if let Some(file) = &p.file {
            show(shell, file);
        } else {
            self.media.failed.remove(&m.id);
            self.media.open.insert(m.id.clone());
            self.fetch(m);
        }
    }

    /// Puts a copy into the Downloads folder.
    pub(super) fn save_file(&mut self, shell: &mut Shell, m: &Message) {
        let Some(file) = m.media.as_ref().and_then(|p| p.file.clone()) else {
            shell.say(if self.made_up { "This picture is made up, there is nothing to save" } else { "Not downloaded yet" });
            return;
        };
        let end = file.extension().and_then(|e| e.to_str()).unwrap_or("bin");
        // Of a film and a voice message only the length is known.
        let song = matches!(m.more, crate::model::More::Voice { song: true, .. }) && m.detail.contains('.');
        let name = if m.detail.is_empty() || (matches!(m.kind, Kind::Video | Kind::Voice | Kind::Sticker) && !song) {
            let t = Day::of_time(super::talk::moment(m.time)).words();
            let what = match m.kind {
                Kind::Video => "Video",
                Kind::Voice if matches!(m.more, crate::model::More::Voice { song: true, .. }) => "Audio",
                Kind::Voice => "Voice message",
                Kind::Sticker => "Sticker",
                _ => "Photo",
            };
            format!("{what} {t}.{end}")
        } else {
            m.detail.clone()
        };
        let folder = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Downloads");
        self.media.jobs.run(move || Got::Saved(copy_to(&file, &folder, &name)));
    }

    /// The connection has the file of a message, or not.
    pub(super) fn file_came(&mut self, ctx: &mut Context, shell: &mut Shell, chat: &str, id: &str, file: Result<PathBuf, String>) {
        self.media.part.remove(id);
        let open = self.media.open.remove(id);
        let Some(k) = self.chat_of(chat) else { return };
        let Some(i) = self.chats[k].find(id) else { return };
        match file {
            Ok(f) => {
                let m = &mut self.chats[k].messages[i].m;
                if let Some(p) = &mut m.media {
                    p.file = Some(f.clone());
                }
                // The picture is made again, from the film itself.
                self.media.asked.remove(id);
                match m.kind {
                    _ if !open => {}
                    Kind::Video => self.clips.next = Some((k, id.into())),
                    Kind::Voice => {
                        let m = m.clone();
                        self.voice_play(ctx, shell, k, &m);
                    }
                    _ => show(shell, &f),
                }
            }
            Err(why) => {
                self.media.failed.insert(id.into());
                if open {
                    shell.say(why);
                }
            }
        }
    }

    /// Everything that was read since the last frame.
    pub(super) fn media_came(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let new = self.media.jobs.done();
        self.media.came.extend(new);
        let mut pixels = 0;
        while pixels < AT_ONCE && let Some(got) = self.media.came.pop_front() {
            match got {
                Got::Picture { id, size, rgba, small, level } => {
                    // A small one that comes late does not replace a better one.
                    if self.media.shown.get(&id).is_some_and(|l| *l > level) {
                        continue;
                    }
                    self.media.shown.insert(id.clone(), level);
                    self.shaped(&id, size.0 as f32 / size.1.max(1) as f32);
                    pixels += size.0 * size.1;
                    self.media.bytes.insert(id.clone(), rgba.len() * 4 / 3);
                    let picture = ctx.add_image_with(size.0, size.1, rgba, small);
                    if let Some(old) = self.pictures.insert(id, picture) {
                        ctx.remove_image(old);
                    }
                }
                Got::NoPicture(id) => _ = self.media.failed.insert(id),
                Got::Saved(Ok(_)) => { self.teller.sounds.play(crate::app::sounds::Cue::DownloadComplete); shell.say("Saved in Downloads"); }
                Got::Saved(Err(why)) => { self.teller.sounds.play(crate::app::sounds::Cue::Error); shell.say(why); }
            }
            ctx.request_repaint();
        }
        self.forget_old(ctx);
    }

    /// The shape of a picture is known. If the message did not say it right,
    /// everything is measured again.
    fn shaped(&mut self, id: &str, aspect: f32) {
        for k in self.shown.open.clone() {
            if let Some(i) = self.chats[k].find(id)
                && (self.aspect(&self.chats[k].messages[i]) - aspect).abs() > 0.02
            {
                self.chats[k].version = self.chats[k].version.wrapping_add(1);
                self.changed[k] = Some(i);
            }
        }
        self.media.aspect.insert(id.into(), aspect);
    }

    /// Photos nobody looked at for long go out of the memory. They are read
    /// again when they come into view.
    fn forget_old(&mut self, ctx: &mut Context) {
        while !self.made_up && (self.pictures.len() > KEPT || self.pictures.keys().filter_map(|id| self.media.bytes.get(id)).sum::<usize>() > ROOM) {
            let old = self.pictures.keys().map(|id| (self.media.seen.get(id).copied().unwrap_or(0.0), id)).min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, id)) = old.filter(|o| ctx.time - o.0 > 3.0) else { return };
            let id = id.clone();
            if let Some(i) = self.pictures.remove(&id) {
                ctx.remove_image(i);
            }
            self.media.asked.remove(&id);
            self.media.shown.remove(&id);
            self.media.bytes.remove(&id);
        }
    }
}

pub(super) fn show(shell: &Shell, file: &Path) {
    if shell.testing {
        return;
    }
    let end = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if SHOWS.contains(&end.as_str()) {
        // Explorer opens it with the program the user chose for it.
        let _ = std::process::Command::new("explorer").arg(file).spawn();
    } else {
        win::show_file(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_their_folder() {
        for (bad, good) in [
            ("../../evil.exe", "evil.exe"),
            ("C:\\Windows\\a.txt", "a.txt"),
            ("a<b>:c?.pdf", "abc.pdf"),
            ("..", "File"),
            ("con.txt", "File con.txt"),
            ("invoice\u{202e}fdp.exe", "invoicefdp.exe"),
            ("  Fähre 🚢.pdf ", "Fähre 🚢.pdf"),
        ] {
            assert_eq!(safe_name(bad), good);
        }
    }

    #[test]
    fn sizes() {
        assert_eq!([0, 1, 12_400, 1_230_000, 2_000_000_000].map(size_word), ["", "1 KB", "13 KB", "1.2 MB", "2.0 GB"]);
    }

    #[test]
    fn saving_never_writes_over_a_file() {
        let folder = std::env::temp_dir().join(format!("wa-glass-save-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let from = folder.join("from.bin");
        std::fs::write(&from, "new").unwrap();
        std::fs::write(folder.join("a.pdf"), "old").unwrap();
        assert_eq!(copy_to(&from, &folder, "a.pdf").unwrap(), folder.join("a (2).pdf"));
        assert_eq!(std::fs::read(folder.join("a.pdf")).unwrap(), b"old");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
