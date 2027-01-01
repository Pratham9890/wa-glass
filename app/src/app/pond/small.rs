//! The five smaller pools: your profile, sound and camera, the password, the
//! glass, and the keys.

use super::*;
use crate::app::call::Notch;
use crate::app::form;
use crate::app::renew::Stage;
use crate::app::list::What;
use crate::app::lock::{AFTER, How};
use crate::app::sheets::Page;
use crate::app::{media, parcel};
use crate::model::{PersonId, Yourself};

const KEYS: [(&str, &str); 12] = [
    ("Ctrl F", "Search"),
    ("Ctrl N", "New chat"),
    ("Ctrl ,", "Settings"),
    ("Ctrl Tab", "Next open chat"),
    ("Ctrl W", "Close the chat"),
    ("Ctrl D", "Move to the side of the screen"),
    ("Ctrl V", "Paste text, pictures or files"),
    ("Enter", "Send, or a new line"),
    ("Up", "Edit your last message"),
    ("Left, Right", "The next photo"),
    ("Tab", "Next item"),
    ("Esc", "Go back"),
];

impl Pools {
    // ----- your profile -----

    pub(super) fn you_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond) -> bool {
        let me: PersonId = self.me();
        if me.is_empty() {
            let at = b.at(356.0, 190.0);
            b.words("Link this PC to your phone first", at, b.size(14.0), Weight::Regular, Color::WHITE, 0.5);
            return false;
        }
        // What WhatsApp says comes a moment later.
        if self.sheets.more.is_empty()
            && let Some((about, _)) = self.sheets.abouts.get(&me).filter(|a| !a.0.is_empty() && self.sheets.taken.is_empty())
        {
            self.sheets.more = about.clone();
            self.sheets.taken.insert("filled".into());
        }
        let info = self.office.acc().map(|a| a.info.clone()).unwrap_or_default();

        // Your face changes with a click.
        let (at, r) = (b.at(168.0, 166.0), b.px(60.0));
        let q = b.touch(Id::new("your face"), at, r, Role::Button, "Change your picture", "");
        let over = b.ctx.animate_bool(Id::new("your face over"), q.over, Tuning::SNAP).clamp(0.0, 1.0);
        self.own_face(b, at, r + 2.0 * over, true);
        if let Some((_, Some(i))) = &self.sheets.photo {
            b.paint().image(round(at, r + 2.0 * over), Corner::Circular(r + 2.0 * over), *i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        }
        b.dot(at, r + 2.0 * over, Color::black(0.42 * over));
        b.icon(at, 26.0, Icon::Camera, Color::white(over));
        if q.done == Some(true) {
            self.choose_face(shell);
        }
        let mut y = 248.0;
        let user = self.sheets.abouts.get(&me).map(|a| a.1.clone()).unwrap_or_default();
        for text in [(!info.phone.is_empty()).then(|| format!("+{}", info.phone)), (!user.is_empty()).then(|| format!("@{user}"))].into_iter().flatten() {
            let at = b.at(168.0, y);
            b.words(&text, at, b.size(13.0), Weight::Medium, Color::white(0.86), 0.5);
            y += 17.0;
        }
        if self.images.contains_key(&me) && self.sheets.photo.is_none() {
            let at = b.at(168.0, y + 6.0);
            if b.chip_at("Remove picture", at, 0.5, None).0 {
                self.trash.extend(self.images.remove(&me));
                self.ask(Ask::Yourself(Yourself::Photo(None)));
            }
        }

        let area = Rect { min: b.at(300.0, 92.0), max: b.at(640.0, 300.0) };
        let changed = self.sheets.text.trim() != self.your_name() || self.sheets.photo.is_some() || self.sheets.abouts.get(&me).map_or(!self.sheets.more.is_empty(), |a| a.0 != self.sheets.more.trim());
        let save = b.ui("you", area, |ui| {
            form::head(ui, "Name");
            form::line(ui, "your name", &mut self.sheets.text, "Your name", &mut false);
            form::head(ui, "About you");
            form::line(ui, "your about", &mut self.sheets.more, "A few words", &mut false);
            form::main(ui, "Save", changed)
        });
        if save {
            self.save_you(shell, &me);
            pond.say = if self.sheets.wrong.is_empty() { "Saved".into() } else { String::new() };
        }

        let at = b.at(74.0, 331.0);
        if b.chip_at("Starred messages", at, 0.0, None).0 {
            let home = Rect::from_center_size(at, Vec2::splat(40.0));
            self.list_later = Some((What::Starred, home));
        }
        let r = Rect { min: b.at(430.0, 317.0), max: b.at(652.0, 344.0) };
        if b.ctx.input.pointer.is_some_and(|p| r.contains(p)) && b.live {
            pond.say = "Logged out. Messages are deleted from this PC, your phone keeps them.".into();
        }
        if b.held("log out", r, "Hold to log out of this PC") {
            // The pool is being drawn, so it happens after it.
            self.sheets.leave = true;
        }
        false
    }

    fn save_you(&mut self, shell: &mut Shell, me: &PersonId) {
        let (name, about) = (self.sheets.text.trim().to_string(), self.sheets.more.trim().to_string());
        self.sheets.wrong.clear();
        if name.is_empty() {
            self.sheets.wrong = "Your name can't be empty".into();
            return;
        }
        if name != self.your_name() {
            self.ask(Ask::Yourself(Yourself::Name(name.clone())));
            let now = self.office.now;
            if let Some(a) = self.office.all.get_mut(now) {
                a.info.name = name;
            }
        }
        let old = self.sheets.abouts.get(me).cloned().unwrap_or_default();
        if about != old.0 {
            self.ask(Ask::Yourself(Yourself::About(about.clone())));
            self.sheets.abouts.insert(me.clone(), (about, old.1));
        }
        if let Some((path, image)) = self.sheets.photo.take() {
            self.ask(Ask::Yourself(Yourself::Photo(Some(path))));
            if let Some(i) = image {
                self.trash.extend(self.images.insert(me.clone(), i));
            }
        }
        shell.say("Saved");
    }

    // ----- sound and camera -----

    pub(super) fn sound_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond) -> bool {
        self.devices_come();
        let all = self.voice.devices.clone().unwrap_or_default();
        let tried = self.voice_tried(b.ctx);
        let names = ["Microphone", "Speaker", "Camera"];
        let icons = [Icon::Mic, Icon::Volume, Icon::Video];
        for n in 0..3 {
            let x = 150.0 + 206.0 * n as f32;
            let (at, r) = (b.at(x, 146.0), b.px(44.0));
            let id = Id::new(("try", n));
            let does = [if tried.loud.is_some() { "Stop testing" } else { "Test the microphone" }, "Test the speaker", if tried.camera { "Turn camera off" } else { "Test the camera" }][n];
            let q = b.touch(id, at, r, Role::Button, does, "");
            let over = b.ctx.animate_bool(id.with("over"), q.over, Tuning::SNAP).clamp(0.0, 1.0);
            let on = [tried.loud.is_some(), false, tried.camera][n];
            let lit = b.ctx.animate_bool(id.with("on"), on, Tuning::new(0.3, 0.9)).clamp(0.0, 1.0);
            let color = [LAGOON, APRICOT, IRIS][n];
            match n {
                // Your voice pushes the water outwards.
                0 => {
                    let loud = b.ctx.animate(id.with("loud"), tried.loud.unwrap_or(0.0), Tuning::new(0.16, 0.8)).clamp(0.0, 1.2);
                    for (k, a) in [(0.42, 0.10), (0.24, 0.16), (0.1, 0.24)] {
                        b.dot(at, r * (0.8 + k * (loud * 1.4)), color.alpha(a * lit));
                    }
                }
                // The sound runs off as rings.
                1 => {
                    let since = b.ctx.get::<f64>(id.with("rang"));
                    let t = (b.ctx.time - since) as f32;
                    if since > 0.0 && t < 1.4 {
                        for k in 0..3 {
                            let t = t * 1.1 - 0.22 * k as f32;
                            if (0.0..1.0).contains(&t) {
                                b.oval(at, Vec2::splat(r * (0.8 + 0.6 * t)), 2.0, color.alpha(0.8 * (1.0 - t)));
                            }
                        }
                        b.ctx.request_repaint();
                    }
                    if q.done == Some(true) {
                        let now = b.ctx.time;
                        b.ctx.set(id.with("rang"), now);
                    }
                }
                _ => {}
            }
            b.bead(at, r * 0.8, Color::white(0.13 + 0.07 * over).lerp(color, lit * 0.9 + if n == 0 { 0.0 } else { 0.1 * over }), 0.0);
            if let Some((image, shape)) = tried.image.filter(|_| n == 2) {
                let c = round(at, r * 1.05);
                b.paint().image(c, Corner::Circular(r * 1.05), image, cover(shape, c), Color::WHITE);
            } else {
                b.icon(at, r * 0.62, icons[n], Color::WHITE.lerp(INK, lit));
            }
            if q.done == Some(true) {
                match n {
                    0 => self.try_mic(b.ctx),
                    1 => self.try_speaker(shell),
                    _ => self.try_camera(b.ctx),
                }
                pond.say = match n {
                    0 if !on => "Say something. Nothing is recorded.".into(),
                    2 if !on => "Only you see this".into(),
                    1 => "You should hear three drops".into(),
                    _ => String::new(),
                };
            }
            let label = b.at(x, 205.0);
            b.words(names[n], label, b.size(13.5), Weight::Semibold, Color::WHITE, 0.5);

            // Which one: the one of Windows, or a certain one.
            let now = [&self.voice.mic, &self.voice.speaker, &self.voice.camera][n].clone();
            let none = !all[n].iter().any(|d| d.id == now);
            let mut hit = None;
            let area = Rect { min: b.at(x - 95.0, 218.0), max: b.at(x + 95.0, 318.0) };
            let row = b.px(20.5).max(32.0);
            let (map, seen, live, layer) = (b.map, b.seen, b.live, b.layer);
            let sounds = b.sounds.clone();
            b.ui(names[n], area, |ui| {
                ui.spacing = 0.0;
                ui.clip = ui.clip.intersect(area);
                ScrollArea::new().id(names[n]).height(area.height()).show_rows(ui, row, all[n].len() + 1, |ui, range| {
                    for k in range {
                        let r = ui.allocate(vec2(area.width(), row));
                        if !r.intersect(ui.clip).is_positive() { continue; }
                        let (id, name, on) = if k == 0 {
                            ("", "Windows default", none)
                        } else {
                            let d = &all[n][k - 1];
                            (d.id.as_str(), d.name.as_str(), d.id == now)
                        };
                        let at = vec2(r.min.x + 8.0, r.center().y);
                        let mut list = Board { sounds: sounds.clone(), ctx: ui.ctx, layer, map, clip: ui.clip, seen, live, grab: &mut None, key: names[n] };
                        let key = Id::new(("device", names[n], id));
                        if list.chip_id(key, &crate::notify::cut(name, 25), at, 0.0, Some(on)).0 {
                            hit = Some(id.to_string());
                        }
                    }
                });
            });
            if let Some(id) = hit {
                self.device_set(shell, n, id);
            }
        }
        if let Some(e) = tried.problem {
            pond.say = e;
        }
        // The small call at the top.
        let at = b.at(62.0, 335.0);
        let mut x = at.x + b.words("Small call opens", at, b.size(13.5), Weight::Semibold, Color::WHITE, 0.0) + b.px(16.0);
        for (what, name) in [(Notch::Point, "When I point at it"), (Notch::Click, "When I click it")] {
            let (hit, wide) = b.chip_at(name, vec2(x, at.y), 0.0, Some(self.line.notch == what));
            x += wide + b.px(14.0);
            if hit {
                self.line.notch = what;
                shell.settings.set("call notch", if what == Notch::Click { "click" } else { "point" });
            }
        }
        // How good a call with pictures is, from the right.
        let mut x = b.at(652.0, 335.0).x;
        for (n, name) in ["Video details", "HD video"].into_iter().enumerate() {
            let on = if n == 0 { self.line.details } else { self.line.hd };
            let (hit, wide) = b.chip_at(name, vec2(x, at.y), 1.0, Some(on));
            x -= wide + b.px(14.0);
            if hit && n == 0 {
                self.line.details = !on;
                shell.settings.set("call details", !on);
                pond.say = if on { "Hidden".into() } else { "Video calls show size, speed and loss".into() };
            } else if hit {
                self.line.hd = !on;
                shell.settings.set("call hd", !on);
                pond.say = if on { "Usual size, from the next time your camera goes on".into() } else { "Up to 1280 × 720 with one person if the connection allows it, from the next time your camera goes on".into() };
            }
        }
        false
    }

    // ----- the password -----

    pub(super) fn lock_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond) -> bool {
        let set = self.lock.is_set();
        let open = !set || self.lock.how == How::Open;
        // A ring around the lock: the farther round, the longer it waits.
        let (at, r) = (b.at(178.0, 200.0), b.px(74.0));
        let names: Vec<&str> = AFTER.iter().map(|a| a.1).collect();
        let now = AFTER.iter().position(|a| a.0 == self.lock.after).unwrap_or(0);
        // From the lower left over the top.
        let turn = |n: f32| (150.0 + 60.0 * n).to_radians();
        let place = |n: f32| at + vec2(turn(n).cos(), turn(n).sin()) * r;
        let ink = if set && open { 1.0 } else { 0.4 };
        b.paint().arc(at, r, 1.6, turn(0.0), turn(4.0) - turn(0.0), Color::white(0.4 * ink), Color::white(0.4 * ink));
        let t = b.touch(Id::new("lock now"), at, b.px(38.0), Role::Button, "Lock now", "");
        let over = b.ctx.animate_bool(Id::new("lock now over"), t.over && set && open, Tuning::SNAP).clamp(0.0, 1.0);
        b.bead(at, b.px(38.0), Color::white(0.13 + 0.08 * over).lerp(MILK, if set { 0.9 } else { 0.0 }), over);
        b.icon(at, b.px(30.0), Icon::Lock, if set { INK } else { Color::white(0.7) });
        if t.done == Some(true) {
            if set {
                self.lock_later = true;
            } else {
                pond.say = "Set a password first".into();
            }
        }
        if set && open {
            for (n, name) in names.iter().enumerate() {
                let q = b.touch(Id::new(("lock after", n)), place(n as f32), b.px(9.0), Role::RadioButton, name, if n == now { "Chosen" } else { "" });
                b.dot(place(n as f32), b.px(if q.over { 5.0 } else { 3.6 }), Color::white(0.85));
                if q.done == Some(true) {
                    self.lock.after = AFTER[n].0;
                    shell.settings.set("lock after", self.lock.after);
                    pond.say = if n == 0 { "Locks only when the app starts".into() } else { format!("Locks after {name} without activity") };
                }
            }
            let way = b.ctx.animate(Id::new("lock bead"), now as f32, Tuning::new(0.42, 0.74));
            b.bead(place(way), b.px(11.0), LAGOON, 0.0);
            let below = b.at(178.0, 200.0 + 74.0);
            b.words(names[now], below, b.size(13.0), Weight::Semibold, Color::WHITE, 0.5);
            b.words("without activity", below + vec2(0.0, b.size(16.0)), b.size(12.0), Weight::Regular, Color::white(if now == 0 { 0.0 } else { 0.74 }), 0.5);
        }

        let area = Rect { min: b.at(318.0, 90.0), max: b.at(640.0, 312.0) };
        b.ui("lock", area, |ui| self.lock_page(ui, shell));
        if open {
            let at = b.at(74.0, 331.0);
            if b.chip_at("Locked chats", at, 0.0, None).0 {
                self.page_later = Some(Page::Locked);
            }
        }
        false
    }

    // ----- the glass -----

    pub(super) fn glass_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond) -> bool {
        let before = shell.tune.write();
        let t = &mut shell.tune;
        let all: [(&str, &mut f32, f32); 10] = [
            ("Window bends", &mut t.bend, 240.0),
            ("Window edge", &mut t.edge, 120.0),
            ("Window blur", &mut t.blur, 30.0),
            ("Dimming", &mut t.dim, 1.0),
            ("Color split", &mut t.split, 0.8),
            ("Buttons bend", &mut t.control_bend, 80.0),
            ("Button edge", &mut t.control_edge, 40.0),
            ("Button blur", &mut t.control_blur, 14.0),
            ("Bright rim", &mut t.rim, 2.0),
            ("Shadow", &mut t.shadow, 0.8),
        ];
        for (n, (name, value, most)) in all.into_iter().enumerate() {
            let at = b.at(114.0 + 121.0 * (n % 5) as f32, 137.0 + 104.0 * (n / 5) as f32);
            let r = b.px(34.0);
            let id = Id::new(("glass", n));
            let q = b.touch(id, at, r, Role::Slider, name, &format!("{:.0} %", *value / most * 100.0));
            let mut to = *value / most;
            // As high as the finger is.
            let hand = b.ctx.input.pointer.filter(|_| b.grab.is_some_and(|g| g.id == id) || q.done == Some(true));
            if let Some(p) = hand {
                to = 0.5 - (p.y - at.y) / (r * 1.8);
            }
            if b.ctx.shows_focus(id) {
                to += 0.05 * (b.ctx.input.key(Key::Up) as i32 - b.ctx.input.key(Key::Down) as i32) as f32;
            }
            let to = to.clamp(0.0, 1.0);
            if (to - *value / most).abs() > 1e-4 {
                *value = to * most;
                pond.say = format!("{name}: {:.0} %", to * 100.0);
            }
            let over = b.ctx.animate_bool(id.with("over"), q.over, Tuning::SNAP).clamp(0.0, 1.0);
            let full = b.ctx.animate(id.with("full"), to, Tuning::new(0.3, 0.7));
            // It swings after it was moved.
            let speed = b.ctx.animate(id.with("lean"), (to - full) * 26.0, Tuning::new(0.5, 0.3)).clamp(-5.0, 5.0);
            let all = round(at, r);
            b.dot(at, r, Color::white(0.10 + 0.05 * over));
            let mut p = b.paint();
            let mask = p.add_mask(all, Corner::Circular(r), false, Feather::default());
            p.with_mask(mask, |p| {
                let y = lerp(at.y + r * 0.92, at.y - r * 0.92, full);
                let color = if n < 5 { LAGOON } else { SKY };
                water(p, all, y, speed.abs() < 0.05, |x| (x - 0.5) * 2.0 * speed, color.alpha(0.85), color.alpha(0.5));
            });
            p.stroke(all, Corner::Circular(r), 1.2, Color::white(0.4 + 0.4 * over));
            let below = r + b.px(4.0) + b.size(8.0);
            b.name(name, at + vec2(0.0, below), Color::white(0.92), 0.5);
        }
        let at = b.at(74.0, 335.0);
        let (reset, wide) = b.chip_at("Reset", at, 0.0, None);
        if reset {
            shell.tune = Default::default();
            pond.say = "Reset".into();
        }
        let on = b.ctx.get::<bool>(Id::new("glass frozen"));
        let at = at + vec2(wide + b.px(26.0), 0.0);
        if b.chip_at("Freeze for a screenshot", at, 0.0, Some(on)).0 {
            b.ctx.set(Id::new("glass frozen"), !on);
            shell.freeze(!on);
        }
        let rate = if shell.info.interval_ms > 0.0 { 1000.0 / shell.info.interval_ms } else { 0.0 };
        let gpu = shell.info.gpu.gpu_ms.map_or(String::new(), |ms| format!(", graphics card {ms:.1} ms"));
        let at = b.at(652.0, 335.0);
        b.words(&format!("{rate:.0} frames a second{gpu}"), at, b.size(12.0), Weight::Regular, Color::white(0.66), 1.0);
        let now = shell.tune.write();
        if now != before {
            shell.settings.set("glass", now);
        }
        false
    }

    // ----- keys and about -----

    pub(super) fn keys_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond) -> bool {
        // What the search for an update came to is said also on the page with the news.
        let says = self.renew_says();
        if !says.is_empty() {
            pond.say = says;
        }
        if pond.news.is_some() {
            self.news_pool(b, shell, pond);
            return false;
        }
        for (n, (key, what)) in KEYS.into_iter().enumerate() {
            let at = b.at(if n < 6 { 64.0 } else { 356.0 }, 97.0 + 26.5 * (n % 6) as f32);
            let l = b.ctx.text.layout(key, &TextStyle::new(b.size(12.0)).weight(Weight::Semibold));
            let cap = Rect::from_min_size(at - vec2(0.0, b.size(11.0)), vec2(l.size.x + 18.0, b.size(22.0)));
            b.paint().fill(cap, 9.0, Color::white(0.15));
            b.paint().text_centered(cap, &l, Color::WHITE, 1.0);
            let words = vec2(at.x + b.size(88.0), at.y);
            b.words(what, words, b.size(13.0), Weight::Regular, Color::white(0.88), 0.0);
            if let Some(a) = b.ctx.access_node(Id::new(("key", key)), Role::Label, cap, b.layer) {
                a.label(format!("{key}: {what}"));
            }
        }
        let key = self.side.shortcut;
        let button = if self.side.choosing_key { "Press a letter".into() } else {
            key.map_or_else(|| "Set shortcut".into(), |c| format!("Ctrl + Alt + {c}"))
        };
        b.words("Global sidebar", b.at(358.0, 275.0), b.size(13.0), Weight::Medium, Color::WHITE, 0.0);
        if b.chip_at(&button, b.at(470.0, 275.0), 0.0, None).0 {
            self.side.choosing_key = !self.side.choosing_key;
        }
        let off = key.is_some() && b.chip_at("Off", b.at(637.0, 275.0), 1.0, None).0;
        let letter = (b.live && self.side.choosing_key).then(|| b.ctx.input.keys.iter().find_map(|(key, mods)| match key {
            Key::Char(c) if !mods.command && !mods.alt && c.is_ascii_alphabetic() => Some(c.to_ascii_uppercase()),
            _ => None,
        })).flatten();
        if off || letter.is_some() {
            self.side.choosing_key = false;
            if self.bind_sidebar(b.ctx, shell, letter) {
                shell.settings.set("sidebar shortcut", letter.unwrap_or('-'));
            }
        }
        let auto = self.renew.auto();
        if b.chip_at("Update automatically", b.at(358.0, 303.0), 0.0, Some(auto)).0 {
            pond.say = self.renew_choose(shell, !auto);
        }
        let ready = matches!(self.renew.stage, Stage::Ready(_));
        if b.chip_at(if ready { "Restart to update" } else { "Check now" }, b.at(637.0, 303.0), 1.0, None).0 {
            if ready {
                self.renew_now(b.ctx, shell);
            } else {
                self.renew.look();
            }
        }
        let at = b.at(64.0, 268.0);
        b.words(concat!("WA Glass ", env!("CARGO_PKG_VERSION")), at, b.size(13.5), Weight::Semibold, Color::WHITE, 0.0);
        let at = b.at(64.0, 285.0);
        b.words("An unofficial app, not made by WhatsApp or Meta.", at, b.size(12.5), Weight::Regular, Color::white(0.76), 0.0);
        let at = b.at(74.0, 331.0);
        let (hit, wide) = b.chip_at("Open source licenses", at, 0.0, None);
        if hit {
            let file = parcel::outbox("WA Glass licenses.txt");
            match std::fs::write(&file, include_str!("../../../art/licenses.txt")) {
                Ok(()) => media::show(shell, &file),
                Err(_) => shell.say("The list couldn't be opened"),
            }
        }
        let at = at + vec2(wide + b.px(18.0) + 12.0, 0.0);
        let (hit, wide) = b.chip_at("What's new", at, 0.0, None);
        if hit {
            pond.news = Some((self.renew.log(), 0));
            pond.say.clear();
        }
        if !self.made_up {
            return false;
        }
        let mut at = at + vec2(wide + b.px(18.0) + 12.0, 0.0);
        for (n, (name, on)) in [("Slow motion", self.slow), ("People write", self.alive), ("Show everything", self.show.is_some())].into_iter().enumerate() {
            let (hit, wide) = b.chip_at(name, at, 0.0, Some(on));
            at.x += wide + b.px(14.0);
            if !hit {
                continue;
            }
            match n {
                0 => self.slow = !on,
                1 => {
                    self.alive = !on;
                    self.quiet();
                }
                _ => {
                    self.show = (!on).then_some((0.0, 0));
                    self.reset();
                }
            }
        }
        false
    }

    /// Every version at the left, what the chosen one brought at the right.
    fn news_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond) {
        let Some((all, mut at)) = pond.news.take() else { return };
        if b.chip_at("Done", b.at(595.0, 46.0), 1.0, None).0 {
            pond.say.clear();
            return;
        }
        let area = Rect { min: b.at(64.0, 92.0), max: b.at(190.0, 340.0) };
        let row = b.px(26.0).max(34.0);
        let (map, seen, live, layer, sounds) = (b.map, b.seen, b.live, b.layer, b.sounds.clone());
        b.ui("versions", area, |ui| {
            ui.spacing = 0.0;
            ui.clip = ui.clip.intersect(area);
            ScrollArea::new().id("versions").height(area.height()).show_rows(ui, row, all.len(), |ui, range| {
                for n in range {
                    let r = ui.allocate(vec2(area.width(), row));
                    if !r.intersect(ui.clip).is_positive() {
                        continue;
                    }
                    let mut list = Board { sounds: sounds.clone(), ctx: ui.ctx, layer, map, clip: ui.clip, seen, live, grab: &mut None, key: "versions" };
                    if list.chip_at(&format!("Version {}", all[n].version), vec2(r.min.x + 8.0, r.center().y), 0.0, Some(n == at)).0 {
                        at = n;
                    }
                }
            });
        });
        let Some(one) = all.get(at) else { return };
        let side = if one.older { 296.0 } else { 340.0 };
        let area = Rect { min: b.at(212.0, 92.0), max: b.at(648.0, side) };
        let (large, small) = (b.size(13.5), b.size(13.0));
        b.ui("news", area, |ui| {
            ui.clip = ui.clip.intersect(area);
            ScrollArea::new().id("news").height(area.height()).fade(0.0, 12.0).show(ui, |ui| {
                ui.spacing = 7.0;
                let head = if one.now { format!("{}, this version", one.date) } else { one.date.clone() };
                ui.styled_text(&head, TextStyle::new(large).weight(Weight::Semibold), Color::WHITE);
                let wide = ui.available_width() - 30.0;
                for line in &one.news {
                    let style = TextStyle::new(small).wrap(wide);
                    let l = ui.layout_text(line, &style);
                    let r = ui.allocate(vec2(wide + 14.0, l.size.y));
                    let dot = Rect::from_center_size(vec2(r.min.x + 3.0, r.min.y + small * 0.66), Vec2::splat(4.0));
                    ui.painter().fill(dot, Corner::Capsule, Color::white(0.6));
                    ui.painter().text(r.min + vec2(14.0, 0.0), &l, Color::white(0.88));
                    if let Some(n) = ui.access(Id::new(("news", line)), Role::Label, r) {
                        n.label(line);
                    }
                }
            });
        });
        if one.older {
            let r = Rect { min: b.at(212.0, 307.0), max: b.at(460.0, 334.0) };
            if b.ctx.input.pointer.is_some_and(|p| r.contains(p)) && b.live && self.renew_says().is_empty() {
                pond.say = "Your chats come along. Automatic updates are turned off.".into();
            }
            if b.held(&one.version, r, &format!("Hold to go back to version {}", one.version)) {
                self.renew_back(shell, one.version.clone());
            }
        }
        pond.news = Some((all, at));
    }
}
