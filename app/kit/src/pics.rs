//! Pictures on the graphics card: small ones for cards and full ones for a
//! viewer. Reading, decoding and shrinking happens on other threads, and only
//! a little is handed to the graphics card in one frame, so nothing stutters.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use image::RgbaImage;
use rust_glass::{Context, ImageId, Waker};

use crate::scan;

/// Small pictures kept on the graphics card.
const KEEP: usize = 700;
/// Bytes of a full picture handed over in one frame.
const STEP: usize = 3 << 20;
/// The shorter side of a small picture, in pixels.
const SMALL: u32 = 256;
/// The most a graphics card takes.
const LARGEST: u32 = 8192;

/// A picture to draw with `painter.image(rect, corner, pic.image,
/// cover(pic.aspect, rect), Color::WHITE)`.
#[derive(Clone, Copy, Debug)]
pub struct Pic {
    pub image: ImageId,
    /// Width divided by height.
    pub aspect: f32,
    /// When it arrived, to fade it in.
    pub since: f64,
}

impl Pic {
    /// How clearly to draw it, from 0 to 1 in the first moments. Ask for the
    /// next frame while it is below 1.
    pub fn clear(&self, now: f64) -> f32 {
        ((now - self.since) / 0.18).clamp(0.0, 1.0) as f32
    }
}

/// Reads a picture the right way up: cameras write how they were held beside
/// it. Also returns whether it had to be turned.
pub fn upright(data: &[u8]) -> Option<(image::DynamicImage, bool)> {
    use image::ImageDecoder;
    let mut d = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?.into_decoder().ok()?;
    let how = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut p = image::DynamicImage::from_decoder(d).ok()?;
    let turned = how != image::metadata::Orientation::NoTransforms;
    if turned {
        p.apply_orientation(how);
    }
    Some((p, turned))
}

/// Which files the pictures come from. Clones share the same list.
#[derive(Clone, Default)]
pub struct Files(Arc<Mutex<HashMap<u64, PathBuf>>>);

impl Files {
    /// Adds a file and returns the number its picture is asked for with. The
    /// same path always gets the same number.
    pub fn add(&self, path: &Path) -> u64 {
        let mut h = DefaultHasher::new();
        path.hash(&mut h);
        let key = h.finish();
        self.0.lock().unwrap().insert(key, path.into());
        key
    }
    pub fn path(&self, key: u64) -> Option<PathBuf> {
        self.0.lock().unwrap().get(&key).cloned()
    }
}

struct Small {
    pic: Pic,
    used: u64,
}

struct Big {
    pic: Pic,
    /// Parts still to be handed over: level, first row, width, height, pixels.
    parts: VecDeque<(u32, u32, u32, u32, Vec<u8>)>,
}

type Levels = Vec<(u32, u32, Vec<u8>)>;

#[derive(Default)]
struct Wanted {
    small: VecDeque<u64>,
    /// The full pictures wanted now, the most important first.
    big: Vec<u64>,
    /// Those that were loaded, or could not be read.
    done: HashSet<u64>,
    stop: bool,
}

type Shared = Arc<(Mutex<Wanted>, Condvar)>;
type SmallOut = (u64, Option<RgbaImage>);
/// Makes the picture with this number. `true` asks for the full one.
type Load = Arc<dyn Fn(u64, bool) -> Option<RgbaImage> + Send + Sync>;

#[derive(Default)]
struct Asked {
    used: Vec<u64>,
    missing: Vec<u64>,
    big: Vec<u64>,
}

pub struct Pics {
    small: HashMap<u64, Small>,
    big: HashMap<u64, Big>,
    asked: RefCell<Asked>,
    waiting: HashSet<u64>,
    shared: Shared,
    small_rx: Receiver<SmallOut>,
    big_rx: Receiver<(u64, Levels)>,
}

impl Pics {
    /// Pictures from files. Small ones are saved in the folder `cache`, so
    /// they are there at once the next time. The files are only ever read.
    pub fn of_files(ctx: &Context, files: Files, cache: Option<PathBuf>) -> Self {
        if let Some(c) = &cache {
            let _ = std::fs::create_dir_all(c);
        }
        Self::new(ctx, move |key, full| {
            let path = files.path(key)?;
            if full { read(&path) } else { read_small(&path, cache.as_deref()) }
        })
    }

    /// Pictures from anywhere: a database, the internet, or drawn by code.
    /// `load` runs on other threads and gets the number of the picture, and
    /// whether the full one is wanted.
    pub fn new(ctx: &Context, load: impl Fn(u64, bool) -> Option<RgbaImage> + Send + Sync + 'static) -> Self {
        let load: Load = Arc::new(load);
        let shared: Shared = Default::default();
        let (small_tx, small_rx) = channel();
        let (big_tx, big_rx) = channel();
        let threads = std::thread::available_parallelism().map_or(3, |n| n.get() / 4).clamp(2, 6);
        for _ in 0..threads {
            let (s, tx, l, w) = (shared.clone(), small_tx.clone(), load.clone(), ctx.waker());
            let _ = std::thread::Builder::new().name("pictures".into()).spawn(move || small(&s, &tx, &l, w));
        }
        let (s, w) = (shared.clone(), ctx.waker());
        let _ = std::thread::Builder::new().name("full pictures".into()).spawn(move || full(&s, &big_tx, &load, w));
        Self {
            small: HashMap::new(),
            big: HashMap::new(),
            asked: Default::default(),
            waiting: HashSet::new(),
            shared,
            small_rx,
            big_rx,
        }
    }

    /// The small picture, or `None` until it is loaded. Ask in every frame it
    /// is on screen: that keeps it, and starts loading it.
    pub fn small(&self, key: u64) -> Option<Pic> {
        let mut a = self.asked.borrow_mut();
        match self.small.get(&key) {
            Some(s) => {
                a.used.push(key);
                Some(s.pic)
            }
            None => {
                a.missing.push(key);
                None
            }
        }
    }

    /// The full picture, once all of it is on the graphics card. Asking for it
    /// in every frame keeps it. Those asked for first are loaded first.
    pub fn full(&self, key: u64) -> Option<Pic> {
        self.asked.borrow_mut().big.push(key);
        self.big.get(&key).filter(|b| b.parts.is_empty()).map(|b| b.pic)
    }

    /// Takes what was loaded and asks for what was missing. Call it once at
    /// the end of every frame.
    pub fn update(&mut self, ctx: &mut Context) {
        for _ in 0..12 {
            let Ok((key, pic)) = self.small_rx.try_recv() else { break };
            self.waiting.remove(&key);
            // One that can't be read is not asked for again.
            let Some(p) = pic else {
                self.waiting.insert(key);
                continue;
            };
            let (w, h) = p.dimensions();
            let image = ctx.add_image(w, h, p.into_raw());
            let pic = Pic { image, aspect: w as f32 / h as f32, since: ctx.time };
            if let Some(old) = self.small.insert(key, Small { pic, used: ctx.frame }) {
                ctx.remove_image(old.pic.image);
            }
            ctx.request_repaint();
        }
        while let Ok((key, levels)) = self.big_rx.try_recv() {
            let Some(&(w, h, _)) = levels.first() else { continue };
            let image = ctx.add_empty_image(w, h);
            let mut parts = VecDeque::new();
            // Small sizes first, then the full one in strips.
            for (n, (w, h, rgba)) in levels.into_iter().enumerate().rev() {
                let row = w as usize * 4;
                let rows = (STEP / row).max(1);
                for (i, part) in rgba.chunks(rows * row).enumerate() {
                    let height = (part.len() / row) as u32;
                    parts.push_back((n as u32, (i * rows) as u32, w, height.min(h), part.to_vec()));
                }
            }
            let pic = Pic { image, aspect: w as f32 / h as f32, since: ctx.time };
            if let Some(old) = self.big.insert(key, Big { pic, parts }) {
                ctx.remove_image(old.pic.image);
            }
        }
        if let Some(b) = self.big.values_mut().find(|b| !b.parts.is_empty()) {
            let mut sent = 0;
            while sent < STEP
                && let Some((level, y, w, h, rgba)) = b.parts.pop_front()
            {
                sent += rgba.len();
                ctx.update_image_level(b.pic.image, level, y, w, h, rgba);
            }
            b.pic.since = ctx.time;
            ctx.request_repaint();
        }

        let mut asked = std::mem::take(&mut *self.asked.borrow_mut());
        for key in asked.used {
            if let Some(s) = self.small.get_mut(&key) {
                s.used = ctx.frame;
            }
        }
        let mut seen = HashSet::new();
        asked.big.retain(|k| seen.insert(*k));
        self.want(ctx, asked.big);
        let new: Vec<u64> = asked.missing.into_iter().filter(|i| self.waiting.insert(*i)).collect();
        if !new.is_empty() {
            let mut w = self.shared.0.lock().unwrap();
            // The newest are on screen now. Old ones that scrolled away can go.
            for key in new {
                w.small.push_front(key);
            }
            while w.small.len() > 300 {
                if let Some(key) = w.small.pop_back() {
                    self.waiting.remove(&key);
                }
            }
            self.shared.1.notify_all();
        }
        if self.small.len() > KEEP {
            let mut old: Vec<(u64, u64)> = self.small.iter().map(|(i, s)| (s.used, *i)).collect();
            old.sort_unstable();
            for (used, key) in old.into_iter().take(self.small.len() - KEEP) {
                if used + 2 < ctx.frame
                    && let Some(s) = self.small.remove(&key)
                {
                    ctx.remove_image(s.pic.image);
                }
            }
        }
    }

    /// The full pictures to have. All others are let go.
    fn want(&mut self, ctx: &mut Context, list: Vec<u64>) {
        let gone: Vec<u64> = self.big.keys().copied().filter(|i| !list.contains(i)).collect();
        for i in gone {
            if let Some(b) = self.big.remove(&i) {
                ctx.remove_image(b.pic.image);
            }
        }
        let list: Vec<_> = list.into_iter().filter(|l| !self.big.contains_key(l)).collect();
        let mut w = self.shared.0.lock().unwrap();
        if w.big != list {
            w.done.retain(|d| list.contains(d));
            w.big = list;
            self.shared.1.notify_all();
        }
    }

    /// Loads pictures again whose content has changed.
    pub fn forget(&mut self, ctx: &mut Context, keys: &[u64]) {
        for i in keys {
            self.waiting.remove(i);
            if let Some(s) = self.small.remove(i) {
                ctx.remove_image(s.pic.image);
            }
            if let Some(b) = self.big.remove(i) {
                ctx.remove_image(b.pic.image);
            }
            self.shared.0.lock().unwrap().done.remove(i);
        }
        ctx.request_repaint();
    }
}

impl Drop for Pics {
    fn drop(&mut self) {
        self.shared.0.lock().unwrap().stop = true;
        self.shared.1.notify_all();
    }
}

fn small(shared: &Shared, tx: &Sender<SmallOut>, load: &Load, waker: Option<Waker>) {
    scan::calm();
    loop {
        let key = {
            let mut w = shared.0.lock().unwrap();
            loop {
                if w.stop {
                    return;
                }
                if let Some(key) = w.small.pop_front() {
                    break key;
                }
                w = shared.1.wait(w).unwrap();
            }
        };
        let pic = load(key, false).filter(|p| p.width() > 0 && p.height() > 0);
        if tx.send((key, pic)).is_err() {
            return;
        }
        if let Some(w) = &waker {
            w.wake();
        }
    }
}

fn full(shared: &Shared, tx: &Sender<(u64, Levels)>, load: &Load, waker: Option<Waker>) {
    loop {
        let key = {
            let mut w = shared.0.lock().unwrap();
            loop {
                if w.stop {
                    return;
                }
                if let Some(next) = w.big.iter().find(|b| !w.done.contains(b)).copied() {
                    w.done.insert(next);
                    break next;
                }
                w = shared.1.wait(w).unwrap();
            }
        };
        let Some(p) = load(key, true).filter(|p| p.width() > 0 && p.height() > 0) else { continue };
        if tx.send((key, levels(p))).is_err() {
            return;
        }
        if let Some(w) = &waker {
            w.wake();
        }
    }
}

/// Reads a PNG or JPEG file. What is inside decides, not the name.
pub fn read(path: &Path) -> Option<RgbaImage> {
    let data = std::fs::read(path).ok()?;
    let mut r = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    r.no_limits();
    let p = r.decode().ok()?;
    let large = p.width().max(p.height()) > LARGEST;
    let p = if large { p.resize(LARGEST, LARGEST, image::imageops::FilterType::Triangle) } else { p };
    Some(p.into_rgba8())
}

/// Reads a small version, from the cache if it is there.
fn read_small(path: &Path, cache: Option<&Path>) -> Option<RgbaImage> {
    let file = cache.and_then(|c| {
        let m = std::fs::metadata(path).ok()?;
        let mut h = DefaultHasher::new();
        (path, m.len(), m.modified().ok()).hash(&mut h);
        // Named like this the pictures do not show up in the search of Windows.
        Some(c.join(format!("{:016x}.bin", h.finish())))
    });
    if let Some(data) = file.as_ref().and_then(|f| std::fs::read(f).ok())
        && let Ok(p) = image::load_from_memory(&data)
    {
        return Some(p.into_rgba8());
    }
    let p = shrink(&read(path)?);
    if let Some(f) = file {
        let mut jpeg = Vec::new();
        let rgb = image::DynamicImage::ImageRgba8(p.clone()).to_rgb8();
        // JPEG has no transparency, so only pictures without any are kept.
        if p.pixels().all(|p| p[3] == 255)
            && image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 84).encode_image(&rgb).is_ok()
        {
            crate::store::write(&f, &jpeg);
        }
    }
    Some(p)
}

/// A small version, sharp on a card.
pub fn shrink(p: &RgbaImage) -> RgbaImage {
    let (w, h) = p.dimensions();
    let k = SMALL as f32 / w.min(h) as f32;
    if k >= 1.0 {
        return p.clone();
    }
    let size = |v: u32| ((v as f32 * k).round() as u32).clamp(1, SMALL * 4);
    image::imageops::resize(p, size(w), size(h), image::imageops::FilterType::CatmullRom)
}

/// The picture and all its smaller sizes down to one pixel.
fn levels(p: RgbaImage) -> Levels {
    let (mut w, mut h) = p.dimensions();
    let mut levels = vec![(w, h, p.into_raw())];
    while w.max(h) > 1 {
        let next = half(&levels[levels.len() - 1].2, w, h);
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
        levels.push((w, h, next));
    }
    levels
}

/// Every pixel is the average of four.
fn half(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for (y, line) in out.chunks_exact_mut(nw * 4).enumerate() {
        let a = &src[(y * 2).min(h - 1) * w * 4..][..w * 4];
        let b = &src[(y * 2 + 1).min(h - 1) * w * 4..][..w * 4];
        for (x, px) in line.chunks_exact_mut(4).enumerate() {
            let (l, r) = ((x * 2).min(w - 1) * 4, (x * 2 + 1).min(w - 1) * 4);
            for c in 0..4 {
                let sum = a[l + c] as u32 + a[r + c] as u32 + b[l + c] as u32 + b[r + c] as u32;
                px[c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaller_sizes_are_averages() {
        let px = |v: u8| [v, v, v, 255];
        let src: Vec<u8> = [0, 100, 50, 50, 100, 200, 50, 50].into_iter().flat_map(px).collect();
        assert_eq!(half(&src, 4, 2), [px(100), px(50)].concat());
        assert_eq!(half(&px(7), 1, 1), px(7));
        assert_eq!(half(&[px(0), px(10), px(90)].concat(), 3, 1), px(5));
        assert_eq!(levels(RgbaImage::new(5, 3)).len(), 3);
    }

    #[test]
    fn small_pictures_come_from_the_cache() {
        let dir = std::env::temp_dir().join(format!("glass-kit-pics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.png");
        RgbaImage::from_pixel(1000, 500, image::Rgba([200, 10, 10, 255])).save(&f).unwrap();
        for _ in 0..2 {
            let p = read_small(&f, Some(&dir)).unwrap();
            assert_eq!((p.dimensions(), p.get_pixel(9, 9)[0] > 190), ((512, 256), true));
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().path().extension().unwrap() == "bin").count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
