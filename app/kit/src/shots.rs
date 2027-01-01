//! Uses the app without a window: clicks, types and drags by script, and
//! saves pictures. Beside every picture is a text with everything on the
//! screen and a list of likely mistakes, for those who can't look at pictures.
//!
//! ```text
//! cargo run --release -- --shots pictures
//! ```

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::time::Duration;

use image::{RgbaImage, imageops};
use rust_glass::accessibility::Role;
use rust_glass::headless::Headless;
use rust_glass::input::{Event, Key, Modifiers};
use rust_glass::prelude::*;

use crate::shell::{GlassApp, Host, Shell};

/// Pixels per point of the pictures, as on a screen set to 150 percent.
const PPP: f32 = 1.5;
const FRAME: f64 = 1.0 / 60.0;

type Done = Result<(), String>;

/// ```no_run
/// # use glass_kit::prelude::*;
/// # fn f<A: GlassApp>(s: &mut Shots<A>) -> Result<(), String> {
/// s.save("start")?;
/// s.click_on("Add")?;          // anything with this text on it
/// s.text("Buy milk");          // types into the field that has the keyboard
/// s.key(Key::Enter);
/// s.save("added")?;
/// s.press_on("Settings")?;     // like click_on, but does not wait
/// s.film("settings open")?;    // several moments in one picture
/// s.click(300.0, 200.0);       // or by place, in points
/// s.drag(vec2(200.0, 200.0), vec2(500.0, 300.0));
/// # Ok(()) }
/// ```
pub struct Shots<A> {
    host: Headless,
    app: Host<A>,
    dir: PathBuf,
    n: usize,
    problems: Vec<String>,
    size: (u32, u32),
    reel: Option<crate::reel::Reel>,
    /// Where the mouse is, and whether it is pressed.
    pub mouse: (Vec2, bool),
    /// The mouse carries a file from another app.
    pub carry: bool,
    /// How fast time goes, 1 as usual.
    pub speed: f64,
}

/// A PDF with one page and a red square on it, for tests.
pub const A_PDF: &[u8] = include_bytes!("../art/page.pdf");

impl<A: GlassApp> Shots<A> {
    /// The app itself, to look into it or change it.
    pub fn app(&mut self) -> &mut A {
        self.app.app.as_mut().expect("the app has started")
    }
    /// Calls something in the app that needs more than itself:
    /// `s.with(|app, ctx, shell| app.open(ctx, shell, folder))`.
    pub fn with<R>(&mut self, f: impl FnOnce(&mut A, &mut Context, &mut Shell) -> R) -> R {
        let app = self.app.app.as_mut().expect("the app has started");
        f(app, &mut self.host.ctx, &mut self.app.shell)
    }
    pub fn shell(&mut self) -> &mut Shell {
        &mut self.app.shell
    }
    pub fn ctx(&mut self) -> &mut Context {
        &mut self.host.ctx
    }

    /// One frame of 1/60 second with these events.
    pub fn step(&mut self, events: &[Event]) {
        for e in events {
            match e {
                Event::PointerMoved(p) => self.mouse.0 = *p,
                Event::PointerDown => self.mouse.1 = true,
                Event::PointerUp => self.mouse.1 = false,
                _ => {}
            }
        }
        if self.carry {
            self.host.ctx.files_over = Some(self.mouse.0);
        }
        self.host.step(&mut self.app, FRAME * self.speed, events);
        if let Err(e) = self.record() {
            panic!("{e}");
        }
    }

    /// From now on every frame is part of the film.
    pub fn roll(&mut self) -> Done {
        crate::reel::cues();
        self.reel = Some(crate::reel::Reel::new(&self.dir, self.size)?);
        Ok(())
    }
    /// The film is complete.
    pub fn cut(&mut self) -> Done {
        self.reel.take().map_or(Ok(()), |r| r.end())
    }
    fn record(&mut self) -> Done {
        let Some(reel) = &mut self.reel else { return Ok(()) };
        use crate::reel::quoted;
        let cues: Vec<String> = crate::reel::cues().iter().map(|(n, g)| format!("[{},{g}]", quoted(n))).collect();
        let nodes: Vec<String> = self.host.ctx.access_nodes().iter().filter(|n| !n.label.is_empty())
            .map(|n| format!("[{},{:.2},{:.2},{:.2},{:.2}]", quoted(&n.label), n.rect.min.x, n.rect.min.y, n.rect.max.x, n.rect.max.y)).collect();
        let (at, down) = self.mouse;
        let line = format!("{{\"n\":{},\"x\":{:.3},\"y\":{:.3},\"down\":{down},\"carry\":{},\"cues\":[{}],\"nodes\":[{}]}}", reel.frame, at.x, at.y, self.carry, cues.join(","), nodes.join(","));
        let pixels = self.host.pixels();
        reel.add(&pixels, &line)
    }

    /// Another size of the screen, in points, as when Windows minimizes the
    /// window. Runs one frame in it.
    pub fn resize(&mut self, width: f32, height: f32) {
        self.size = ((width * PPP) as u32, (height * PPP) as u32);
        self.host.resize(self.size.0, self.size.1);
        self.step(&[]);
    }

    /// Goes on until everything stands still and work on other threads had
    /// time to arrive. All functions that click or type do this at the end.
    pub fn rest(&mut self) {
        let mut quiet = 0;
        for n in 0..300 {
            self.step(&[]);
            std::thread::sleep(Duration::from_millis(2));
            quiet = if self.host.ctx.wants_repaint() { 0 } else { quiet + 1 };
            if n > 20 && quiet > 10 {
                return;
            }
        }
        // After 5 seconds.
        let n = self.n;
        self.problem(format!("after picture {n} something never stops moving. Is request_repaint() called in every frame? (Work with a progress bar that still runs is fine.)"));
    }

    /// Lets real time pass, for work that takes longer.
    pub fn wait(&mut self, seconds: f32) {
        let end = std::time::Instant::now() + Duration::from_secs_f32(seconds);
        while std::time::Instant::now() < end {
            self.step(&[]);
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    pub fn point(&mut self, x: f32, y: f32) {
        self.step(&[Event::PointerMoved(vec2(x, y))]);
        self.step(&[]);
    }
    /// Presses and lets go, without waiting for what it does.
    pub fn press(&mut self, x: f32, y: f32) {
        self.point(x, y);
        self.step(&[Event::PointerDown]);
        self.step(&[Event::PointerUp]);
    }
    pub fn click(&mut self, x: f32, y: f32) {
        self.press(x, y);
        self.rest();
    }
    pub fn double_click(&mut self, x: f32, y: f32) {
        self.press(x, y);
        self.press(x, y);
    }
    pub fn right_click(&mut self, x: f32, y: f32) {
        self.point(x, y);
        self.step(&[Event::SecondaryDown]);
        self.rest();
    }
    /// The wheel, with positive numbers for down.
    pub fn scroll(&mut self, x: f32, y: f32, by: f32) {
        self.point(x, y);
        self.step(&[Event::Scroll(vec2(0.0, -by))]);
        self.rest();
    }

    /// Drags from one place to another and lets go.
    pub fn drag(&mut self, from: Vec2, to: Vec2) {
        self.hold(from, to);
        self.let_go();
        self.rest();
    }
    /// Drags without letting go, to see how that looks.
    pub fn hold(&mut self, from: Vec2, to: Vec2) {
        self.point(from.x, from.y);
        self.step(&[Event::PointerDown]);
        for n in 1..=24 {
            self.step(&[Event::PointerMoved(from.lerp(to, n as f32 / 24.0))]);
        }
        for _ in 0..30 {
            self.step(&[]);
        }
    }
    pub fn let_go(&mut self) {
        self.step(&[Event::PointerUp]);
    }

    /// Types into the field that has the keyboard.
    pub fn text(&mut self, text: &str) {
        self.step(&[Event::Text(text.into())]);
        self.rest();
    }
    /// Without waiting, to film what the text does.
    pub fn type_on(&mut self, text: &str) {
        self.step(&[Event::Text(text.into())]);
    }
    pub fn key(&mut self, key: Key) {
        self.step(&[Event::Key(key)]);
        self.rest();
    }
    /// A key together with Ctrl.
    pub fn ctrl(&mut self, key: char) {
        self.step(&[Event::Modifiers(Modifiers { command: true, ..Default::default() })]);
        self.step(&[Event::Key(Key::Char(key))]);
        self.step(&[Event::Modifiers(Modifiers::default())]);
        self.rest();
    }

    /// Where something with this text is, if it is on the screen. Buttons
    /// come before plain text.
    pub fn find(&mut self, text: &str) -> Option<Rect> {
        self.find_node(text).map(|n| n.1)
    }
    fn find_node(&self, text: &str) -> Option<(Id, Rect)> {
        let low = text.to_lowercase();
        let nodes = self.host.ctx.access_nodes();
        let is = |n: &&rust_glass::accessibility::Node, how: u8| {
            let l = n.label.to_lowercase();
            let v = n.value.as_deref().unwrap_or_default().to_lowercase();
            match how {
                0 => l == low || v == low,
                1 => l.starts_with(&low),
                _ => l.contains(&low) || v.contains(&low),
            }
        };
        let pick = |how: u8, button: bool| {
            let fits = |n: &&rust_glass::accessibility::Node| is(n, how) && (!button || n.role != Role::Label) && !n.disabled;
            nodes.iter().rev().find(fits).map(|n| (n.id, n.rect))
        };
        pick(0, true).or(pick(0, false)).or(pick(1, true)).or(pick(2, true)).or(pick(2, false))
    }

    /// Scrolls down until it is there and no bar covers it.
    fn must_find(&mut self, text: &str) -> Result<Vec2, String> {
        let body = self.app.shell.body;
        let low = body.max.y - crate::shell::BOTTOM + 24.0;
        let mut found = None;
        for _ in 0..60 {
            found = self.find_node(text);
            if let Some((id, r)) = found {
                let hits = self.host.ctx.hit_areas();
                let content = hits.iter().any(|h| h.0 == id && h.2 <= Order::Content);
                if !content || r.center().y < low {
                    break;
                }
            }
            let before = self.rects();
            self.scroll(body.center().x, body.center().y, 200.0);
            if self.rects().iter().all(|(id, r)| before.get(id).is_some_and(|b| b.1.min == r.1.min)) {
                break;
            }
        }
        // On a panel that scrolls it can be cut off at an edge.
        for n in 0..30 {
            let Some((id, r)) = found.filter(|f| self.rects().contains_key(&f.0)) else { break };
            let c = r.center();
            let seen = self.host.ctx.hit_areas().iter().any(|h| h.0 == id && h.1.contains(c));
            if seen || !(body.min.x..body.max.x).contains(&c.x) {
                break;
            }
            // Or it is still on its way out of a button.
            if n == 0 {
                self.rest();
                found = self.find_node(text);
                continue;
            }
            self.scroll(c.x, body.center().y, if c.y > body.center().y { 90.0 } else { -90.0 });
            match self.find_node(text) {
                Some(f) if f.1.min != r.min => found = Some(f),
                _ => break,
            }
        }
        found.map(|f| f.1.center()).ok_or_else(|| {
            let mut all: Vec<String> = self.host.ctx.access_nodes().iter().map(|n| n.label.clone()).collect();
            all.sort();
            all.dedup();
            all.retain(|l| !l.is_empty() && l.len() < 40);
            all.truncate(50);
            format!("There is nothing with \"{text}\" on the screen, also not further down. There is: {}", all.join(" | "))
        })
    }
    pub fn click_on(&mut self, text: &str) -> Done {
        self.press_on(text)?;
        self.rest();
        Ok(())
    }
    /// Without waiting, to [`film`](Self::film) what it does.
    pub fn press_on(&mut self, text: &str) -> Done {
        let p = self.must_find(text)?;
        self.press(p.x, p.y);
        Ok(())
    }
    pub fn double_click_on(&mut self, text: &str) -> Done {
        let p = self.must_find(text)?;
        self.double_click(p.x, p.y);
        Ok(())
    }
    pub fn right_click_on(&mut self, text: &str) -> Done {
        let p = self.must_find(text)?;
        self.right_click(p.x, p.y);
        Ok(())
    }
    pub fn drag_on(&mut self, text: &str, to: Vec2) -> Done {
        let p = self.must_find(text)?;
        self.drag(p, to);
        Ok(())
    }

    fn picture(&self) -> RgbaImage {
        let mut pixels = self.host.pixels();
        let side = self.host.ctx.window_side;
        for p in pixels.chunks_exact_mut(4) {
            // In side mode the desktop is left out, to see what is cut out.
            if side {
                let rest = 255 - p[3] as u32;
                for (c, back) in p.iter_mut().zip([96u32, 104, 112]) {
                    *c = (*c as u32 + rest * back / 255).min(255) as u8;
                }
            }
            p[3] = 255;
        }
        RgbaImage::from_raw(self.size.0, self.size.1, pixels).expect("as large as the window")
    }

    fn file(&mut self, name: &str, end: &str) -> PathBuf {
        self.dir.join(format!("{:02}-{}.{end}", self.n, name.replace(' ', "-")))
    }

    fn write(&mut self, name: &str, p: RgbaImage, text: String) -> Done {
        let p = image::DynamicImage::ImageRgba8(p).to_rgb8();
        p.save(self.file(name, "png")).map_err(|e| e.to_string())?;
        std::fs::write(self.file(name, "txt"), text).map_err(|e| e.to_string())
    }

    /// Saves a picture, and a text with everything that is on it.
    pub fn save(&mut self, name: &str) -> Done {
        self.n += 1;
        let text = self.describe(name);
        self.write(name, self.picture(), text)
    }

    /// Saves eight moments of a movement in one picture, 50 milliseconds
    /// apart, from left to right and top to bottom. Call it right after
    /// something that does not wait, such as [`press_on`](Self::press_on).
    pub fn film(&mut self, name: &str) -> Done {
        self.film_with(name, 8, 3)
    }

    /// `count` moments, `gap` frames of 1/60 second apart.
    pub fn film_with(&mut self, name: &str, count: usize, gap: usize) -> Done {
        self.n += 1;
        let across = 4.min(count) as u32;
        let (w, h) = (self.size.0 / 3, self.size.1 / 3);
        let rows = (count as u32).div_ceil(across);
        let mut sheet = RgbaImage::new(across * (w + 6) - 6, rows * (h + 6) - 6);
        let mut text = String::from("Moments, and what is somewhere else than in the moment before:\n");
        let mut last = self.rects();
        let mut worst = (0.0, String::new());
        for n in 0..count {
            let before = self.rects();
            for _ in 0..gap {
                let was = self.rects();
                self.step(&[]);
                for (id, (l, r)) in self.rects() {
                    let far = was.get(&id).map_or(0.0, |o| (o.1.center() - r.center()).length());
                    if far > worst.0 {
                        worst = (far, l);
                    }
                }
            }
            let small = imageops::resize(&self.picture(), w, h, imageops::FilterType::Triangle);
            let n32 = n as u32;
            imageops::replace(&mut sheet, &small, ((n32 % across) * (w + 6)) as i64, ((n32 / across) * (h + 6)) as i64);
            let now = self.rects();
            text += &format!("\n{} ms\n", (n + 1) * gap * 1000 / 60);
            let mut lines: Vec<String> = Vec::new();
            for (id, (l, r)) in &now {
                match before.get(id) {
                    Some((_, o)) if (o.min - r.min).length() + (o.max - r.max).length() > 0.5 => {
                        lines.push(format!("  {l}: {} -> {}", at(*o), at(*r)));
                    }
                    None if last.len() > 1 => lines.push(format!("  {l}: new at {}", at(*r))),
                    _ => {}
                }
            }
            lines.sort();
            lines.truncate(16);
            text += &lines.join("\n");
            last = now;
        }
        if worst.0 > 220.0 {
            self.problem(format!("{name}: \"{}\" jumps {:.0} points from one frame to the next", worst.1, worst.0));
        }
        self.write(name, sheet, text)?;
        self.rest();
        Ok(())
    }

    /// Everything with a text, and where it is.
    fn rects(&self) -> HashMap<Id, (String, Rect)> {
        self.host.ctx.access_nodes().iter().filter(|n| n.role != Role::Label).map(|n| (n.id, (n.label.clone(), n.rect))).collect()
    }

    fn problem(&mut self, text: String) {
        if !self.problems.contains(&text) {
            self.problems.push(text);
        }
    }

    fn describe(&mut self, name: &str) -> String {
        let (sheet, body, info) = (self.app.shell.sheet_at, self.app.shell.room(&self.host.ctx), self.host.info);
        let mut out = format!(
            "The sheet of glass is at {}. Places are x,y width x height in points.\n\
             This frame took {:.1} ms on the processor.\n\n",
            at(sheet),
            info.ui_ms + info.encode_ms
        );
        let nodes = self.host.ctx.access_nodes().to_vec();
        let mut found: Vec<String> = Vec::new();
        for n in &nodes {
            let mut line = format!("{:<12} {:<22} \"{}\"", format!("{:?}", n.role), at(n.rect), n.label.replace('\n', " / "));
            if let Some(v) = &n.value {
                line += &format!(" value \"{v}\"");
            }
            if let Some(v) = &n.numeric {
                line += &format!(" value {} of {} to {}", v.value, v.min, v.max);
            }
            for (on, word) in [(n.toggled, "on"), (n.selected, "selected"), (n.expanded, "open")] {
                if on == Some(true) {
                    line += &format!(" ({word})");
                }
            }
            if n.disabled {
                line += " (disabled)";
            }
            out += &line;
            out.push('\n');
            if n.role.clickable() && !n.disabled {
                let size = n.rect.size();
                if size.x.min(size.y) < 16.0 {
                    found.push(format!("\"{}\" is only {} large, hard to hit", n.label, at(n.rect)));
                }
                if n.label.is_empty() {
                    found.push(format!("a {:?} at {} has no name", n.role, at(n.rect)));
                }
            }
        }
        let label = |id: Id| nodes.iter().find(|n| n.id == id).map(|n| n.label.clone()).filter(|l| !l.is_empty());
        let hits = self.host.ctx.hit_areas();
        let mut ids: HashMap<Id, Rect> = HashMap::new();
        for (id, r, order, sense) in &hits {
            if let Some(o) = ids.insert(*id, *r)
                && (o.min - r.min).length() > 1.0
            {
                let what = label(*id).unwrap_or("something".into());
                found.push(format!("{what} uses the same id at {} and {}, so both react together", at(o), at(*r)));
            }
            let out = r.intersect(body.expand(10.0)).size() != r.size();
            // The dark cover behind a dialog is as large as the window.
            let cover = r.width() >= body.width();
            if out && !cover && *order >= Order::Bar && *sense != Sense::Hover && *order < Order::Tooltip {
                found.push(format!("{} at {} is partly outside of the sheet", label(*id).unwrap_or("something".into()), at(*r)));
            }
        }
        // Buttons that lie on top of each other, on the same layer.
        let named: Vec<_> = hits.iter().filter(|h| h.3 != Sense::Hover).filter_map(|h| Some((label(h.0)?, h.1, h.2))).collect();
        for (n, a) in named.iter().enumerate() {
            for b in &named[n + 1..] {
                let i = a.1.intersect(b.1);
                let area = |r: Rect| r.width() * r.height();
                // A button inside of a card is meant to be there.
                let inside = i.is_positive() && area(i) > 0.7 * area(a.1).min(area(b.1));
                if a.2 == b.2 && i.is_positive() && i.width() > 3.0 && i.height() > 3.0 && !inside && a.0 != b.0 {
                    found.push(format!("\"{}\" and \"{}\" lie on top of each other", a.0, b.0));
                }
            }
        }
        found.sort();
        found.dedup();
        if !found.is_empty() {
            out += "\nLikely mistakes:\n";
            for f in found {
                out += &format!("- {f}\n");
                self.problem(format!("{name}: {f}"));
            }
        }
        out
    }
}

fn at(r: Rect) -> String {
    format!("{:.0},{:.0} {:.0} x {:.0}", r.min.x, r.min.y, r.width(), r.height())
}

/// Runs `script` and returns the exit code.
pub(crate) fn run<A: GlassApp>(dir: &str, size: (f32, f32), script: fn(&mut Shots<A>) -> Done) -> i32 {
    let dir = PathBuf::from(dir);
    crate::win::test();
    let film = std::env::var_os("FILM_PLAN").is_some();
    if film {
        crate::reel::begin();
    }
    let ppp = crate::reel::scale().filter(|_| film).unwrap_or(PPP);
    let mut problems = Vec::new();
    let mut made = 0;
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| -> Done {
        std::fs::create_dir_all(&dir).map_err(|e| format!("Can't make the folder {}: {e}", dir.display()))?;
        // The app starts with nothing saved, and never touches the real data.
        let data = dir.join("glass-kit-test-data");
        let _ = std::fs::remove_dir_all(&data);
        let pixels = ((size.0 * ppp) as u32, (size.1 * ppp) as u32);
        let mut host = Headless::new(pixels.0, pixels.1, ppp)?;
        host.ctx.set_accessibility(true);
        let wall = image::load_from_memory(include_bytes!("../art/wall.jpg")).map_err(|e| e.to_string())?;
        let wall = match std::env::var_os("FILM_WALL").filter(|_| film) {
            // Exactly as large as the screen.
            Some(file) => image::open(file).map_err(|e| e.to_string())?.resize_to_fill(pixels.0, pixels.1, imageops::FilterType::Lanczos3).to_rgba8(),
            None => wall.resize_exact(3360, 2100, imageops::FilterType::Triangle).to_rgba8(),
        };
        let app = Host::<A>::new(data.clone(), Some(wall), None);
        let mut s = Shots { host, app, dir: dir.clone(), n: 0, problems: Vec::new(), size: pixels, reel: None, mouse: (Vec2::ZERO, false), carry: false, speed: 1.0 };
        s.app.setup(&mut s.host.ctx);
        s.rest();
        let done = script(&mut s);
        if done.is_err() {
            // How it looked when it went wrong.
            let _ = s.save("failed");
        }
        (made, problems) = (s.n, std::mem::take(&mut s.problems));
        // The app lets go of its files first.
        drop(s);
        let _ = std::fs::remove_dir_all(&data);
        done
    }));
    let error = match result {
        Ok(Ok(())) => None,
        Ok(Err(e)) => Some(e),
        Err(p) => {
            let text = p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|s| s.to_string()));
            Some(format!("The app crashed: {}", text.unwrap_or_default()))
        }
    };
    let mut report = format!("{made} pictures are in {}\n", dir.display());
    if let Some(e) = &error {
        report += &format!("STOPPED: {e}\n");
    }
    if !problems.is_empty() {
        report += "Likely mistakes:\n";
        for p in &problems {
            report += &format!("- {p}\n");
        }
    } else if error.is_none() {
        report += "No mistakes found.\n";
    }
    let _ = std::fs::write(dir.join("report.txt"), &report);
    println!("{report}");
    error.is_some() as i32
}
