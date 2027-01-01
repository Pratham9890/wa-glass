//! What reaches you. What floats, you are told about. What was pushed under
//! the surface stays quiet. The water answers when something goes through it.

use glass_kit::tray;

use super::*;
use crate::notify::Rules;

/// Where the surface is.
const LINE: f32 = 214.0;
const FLOATS: f32 = LINE - 13.0;
const SUNK: f32 = LINE + 82.0;
const SIZE: f32 = 21.0;
/// The surface is so many points that swing.
const POINTS: usize = 96;

/// Its name, what is said about it, how it is kept, and its color.
const THINGS: [(&str, &str, &str, Color); 6] = [
    ("Messages", "new messages", "messages", APRICOT),
    ("Groups", "messages in groups", "groups", LAGOON),
    ("Calls", "calls", "calls", ROSE),
    ("Reactions", "reactions", "reactions", CITRON),
    ("Status posts", "status posts", "status", IRIS),
    ("Sound", "", "sound", SKY),
];

fn home(n: usize) -> f32 {
    96.0 + 104.0 * n as f32
}

fn rule(r: &mut Rules, n: usize) -> &mut bool {
    [&mut r.messages, &mut r.groups, &mut r.calls, &mut r.reactions, &mut r.status, &mut r.sound].into_iter().nth(n).expect("there are six")
}

/// Whether it is told in the end: groups only with messages.
fn floats(r: &Rules, n: usize) -> bool {
    let mut r = *r;
    *rule(&mut r, n) && (n != 1 || r.messages)
}

pub struct Tell {
    pub(super) effects: bool,
    effects_page: usize,
    beads: [Bead; 6],
    wave: [f32; POINTS],
    speed: [f32; POINTS],
    /// Seconds until each of them falls into the water.
    falls: [f32; 6],
    /// Whether Windows starts this app, asked once.
    starts: Option<bool>,
}

impl Default for Tell {
    fn default() -> Self {
        let beads = std::array::from_fn(|n| {
            let mut b = Bead::new(vec2(home(n), LINE - 90.0), 0.4, 0.75);
            (b.y, b.r) = (Glide::new(LINE - 90.0, 0.7, 0.62), Glide::new(0.0, 0.4, 0.62));
            b
        });
        Self { effects: false, effects_page: 0, beads, wave: [0.0; POINTS], speed: [0.0; POINTS], falls: [0.0; 6], starts: None }
    }
}

impl Tell {
    /// They fall into the water from above.
    pub fn come(&mut self, rules: &Rules) {
        self.effects = false;
        self.effects_page = 0;
        for (n, b) in self.beads.iter_mut().enumerate() {
            b.put(vec2(home(n), LINE - 90.0));
            b.r.set(0.0);
            self.falls[n] = 0.17 + 0.025 * n as f32 + if floats(rules, n) { 0.0 } else { 0.05 };
        }
        (self.wave, self.speed, self.starts) = ([0.0; POINTS], [0.0; POINTS], None);
    }

    /// Something hits the surface: from above with `force` above 0.
    fn hit(&mut self, x: f32, force: f32) {
        let at = ((x - POOL.min.x) / POOL.width() * (POINTS - 1) as f32).round() as i32;
        for d in -3..=3i32 {
            if let Some(v) = usize::try_from(at + d).ok().and_then(|i| self.speed.get_mut(i)) {
                *v += force * (-(d * d) as f32 / 4.0).exp();
            }
        }
    }

    /// The height of the surface at a share of the width.
    fn high(&self, x: f32) -> f32 {
        let at = x.clamp(0.0, 1.0) * (POINTS - 1) as f32;
        let n = (at as usize).min(POINTS - 2);
        lerp(self.wave[n], self.wave[n + 1], at - n as f32)
    }

    fn still(&self) -> bool {
        self.wave.iter().all(|w| w.abs() < 0.04) && self.speed.iter().all(|v| v.abs() < 0.6)
    }

    /// The surface swings on. Returns whether it still does.
    fn swing(&mut self, dt: f32) -> bool {
        if self.still() {
            (self.wave, self.speed) = ([0.0; POINTS], [0.0; POINTS]);
            return false;
        }
        // In small steps, so a slow frame does not blow it up.
        let steps = (dt / 0.006).ceil().clamp(1.0, 12.0);
        let h = dt.min(0.07) / steps;
        let (w, v) = (&mut self.wave, &mut self.speed);
        for _ in 0..steps as usize {
            for n in 1..POINTS - 1 {
                v[n] += ((w[n - 1] + w[n + 1] - 2.0 * w[n]) * 900.0 - w[n] * 26.0 - v[n] * 2.6) * h;
            }
            for n in 1..POINTS - 1 {
                w[n] = (w[n] + v[n] * h).clamp(-26.0, 26.0);
            }
            (w[0], w[POINTS - 1]) = (w[1], w[POINTS - 2]);
        }
        true
    }
}

impl Pools {
    /// Turns one of them on or off, and says what that means.
    fn tell_put(&mut self, shell: &mut Shell, n: usize, on: bool) -> String {
        let (name, words, key, _) = THINGS[n];
        let rules = &mut self.teller.rules;
        if name == "Groups" && on && !rules.messages {
            return "Turn on Messages first".into();
        }
        *rule(rules, n) = on;
        if key == "sound" {
            self.teller.sounds.master(shell, on);
        }
        shell.settings.set(&format!("tell {key}"), on);
        match (name, on) {
            ("Sound", true) => "Sound is on".into(),
            ("Sound", false) => "Sound is off".into(),
            ("Messages", false) => "Notifications off for all messages".into(),
            (_, true) => format!("Notifications on for {words}"),
            (_, false) => format!("Notifications off for {words}"),
        }
    }

    pub(super) fn tell_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond, pool: Rect, dt: f32) -> bool {
        if pond.tell.effects {
            self.effects_pool(b, shell, pond);
            return false;
        }
        if b.chip_at("App sounds", b.at(595.0, 46.0), 1.0, None).0 {
            pond.tell.effects = true;
            pond.say.clear();
        }
        let t = &mut pond.tell;
        let mut moving = false;
        for (n, (name, ..)) in THINGS.iter().enumerate() {
            let on = floats(&self.teller.rules, n);
            let q = b.touch(Id::new(("tell", n)), b.at(t.beads[n].x.now(), t.beads[n].y.now()), b.px(SIZE), Role::Switch, name, if on { "On" } else { "Off" });
            t.beads[n].lit.to = q.over as u8 as f32;
            let was = t.beads[n].y.now();
            if let Some(p) = q.at {
                let p = b.back(p);
                let to = vec2(p.x.clamp(POOL.min.x + 30.0, POOL.max.x - 30.0), p.y.clamp(POOL.min.y + 66.0, POOL.max.y - 38.0));
                // Quicker through the surface, a larger splash.
                if (was < LINE) != (to.y < LINE) {
                    let force = (to.y - was).abs().clamp(4.0, 26.0) * 14.0;
                    t.hit(to.x, if was < LINE { force } else { -force });
                }
                t.beads[n].put(to);
            } else {
                t.falls[n] -= dt;
                moving |= t.falls[n] > 0.0;
                t.beads[n].x.to = home(n);
                if t.falls[n] <= 0.0 {
                    t.beads[n].y.to = if on { FLOATS } else { SUNK };
                }
            }
            if let Some(tap) = q.done {
                // Let go a little below the surface it still floats up.
                let to = if tap { !on } else { was < LINE + 12.0 };
                if to != on {
                    pond.say = self.tell_put(shell, n, to);
                }
            }
            let bead = &mut t.beads[n];
            bead.r.to = SIZE;
            moving |= bead.step(b.ctx, dt);
            let (x, now, speed) = (bead.x.now(), bead.y.now(), bead.y.s.velocity);
            if q.at.is_none() && (was < LINE) != (now < LINE) {
                t.hit(x, (speed * 0.75).clamp(-260.0, 260.0));
            }
        }
        moving |= t.swing(dt);

        // What floats is drawn first and stands in the water a little.
        let bob = |t: &Tell, x: f32| t.high((x - POOL.min.x) / POOL.width()) * 0.8;
        for (n, bead) in t.beads.iter().enumerate().filter(|(_, d)| d.y.now() < LINE) {
            let (at, r) = (b.at(bead.x.now(), bead.y.now() + bob(t, bead.x.now())), b.px(bead.r.now()));
            b.bead(at, r, THINGS[n].3, bead.lit.now());
        }
        let line = b.at(0.0, LINE).y;
        let s = b.map.s;
        let still = t.still();
        let corner = CORNER.min(pool.height() * 0.5);
        let mut p = b.paint();
        let mask = p.add_mask(pool, corner, false, Feather::default());
        p.with_mask(mask, |p| {
            let (top, low) = (Color::rgba(0.337, 0.698, 0.745, 0.5), Color::rgba(0.157, 0.33, 0.47, 0.42));
            water(p, pool, line, still, |x| t.high(x) * s, top, low);
            // The surface catches the light.
            let ink = Color::white(0.72);
            if still {
                p.line(vec2(pool.min.x, line), vec2(pool.max.x, line), 1.4, ink);
            } else {
                let at = |n: usize| vec2(lerp(pool.min.x, pool.max.x, n as f32 / 95.0), line + t.wave[n] * s);
                (1..POINTS).for_each(|n| p.line(at(n - 1), at(n), 1.4, ink));
            }
        });
        for (n, bead) in t.beads.iter().enumerate() {
            let under = bead.y.now() >= LINE;
            let r = b.px(bead.r.now());
            if under {
                let at = b.at(bead.x.now(), bead.y.now());
                b.bead(at, r, THINGS[n].3.fade(0.55), bead.lit.now());
            }
            let gap = b.px(5.0) + b.size(8.0);
            let y = if under { r + gap } else { -r - gap };
            let at = b.at(bead.x.now(), bead.y.now() + if under { 0.0 } else { bob(t, bead.x.now()) }) + vec2(0.0, y);
            let size = b.size(12.5);
            b.words(THINGS[n].0, at, size, Weight::Semibold, Color::white(if under { 0.78 } else { 1.0 }), 0.5);
        }

        // Three smaller things, above the water.
        let mut at = b.at(64.0, 101.0);
        let mut chip = |b: &mut Board, name: &str, on: bool| {
            let (hit, wide) = b.chip_at(name, at, 0.0, Some(on));
            at.x += wide + b.px(16.0);
            hit
        };
        let on = self.teller.rules.preview;
        if chip(b, "Message previews", on) {
            self.teller.rules.preview = !on;
            shell.settings.set("tell preview", !on);
            pond.say = if on { "Notifications show only who wrote" } else { "Notifications show the message" }.into();
        }
        let on = self.teller.stay;
        if chip(b, "Stay in tray when closed", on) {
            self.teller.stay = !on;
            shell.settings.set("tell stay", !on);
            pond.say = if on { "Closing the window quits the app" } else { "Closing the window keeps the app running in the tray" }.into();
        }
        let on = *pond.tell.starts.get_or_insert_with(|| !shell.testing && tray::autostart(None));
        if chip(b, "Start with Windows", on) {
            let now = if shell.testing { !on } else { tray::autostart(Some(!on)) && !on };
            pond.tell.starts = Some(now);
            pond.say = if now { "Starts when you turn on this PC" } else { "Starts only when you open it" }.into();
        }
        moving
    }

    fn effects_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond) {
        use super::super::sounds::CUES;
        if b.chip_at("Done", b.at(595.0, 46.0), 1.0, None).0 {
            pond.tell.effects = false;
            pond.tell.effects_page = 0;
            pond.say.clear();
            return;
        }
        let muted = !self.teller.rules.sound;
        if b.chip("Sound", 221.0, 46.0, 0.0, !muted) {
            self.tell_put(shell, 5, muted);
        }
        let sounds = &self.teller.sounds;
        let gaming = sounds.gaming();
        if b.chip("Gaming mode", 306.0, 46.0, 0.0, gaming) {
            sounds.set_gaming(shell, !gaming);
        }
        let auto = shell.settings.read("auto gaming").unwrap_or(true);
        if b.chip("Auto", 462.0, 46.0, 0.0, auto) {
            shell.settings.set("auto gaming", !auto);
            glass_kit::capture::automatic_game_mode(!shell.testing && !auto);
        }
        pond.say = if !self.teller.rules.sound {
            "Alerts and previews are muted."
        } else if sounds.gaming() {
            "Gaming mode keeps notifications audible."
        } else if shell.settings.read("auto gaming").unwrap_or(true) {
            "Auto quiets effects during fullscreen apps."
        } else {
            "Gaming mode quiets interaction sounds."
        }.into();
        // Keep the original seven together. Subsequent pages have six effects each.
        let pages = 1 + (CUES.len() - 7).div_ceil(6);
        let page = &mut pond.tell.effects_page;
        if b.chip_at("Previous", b.at(414.0, 77.0), 0.0, None).0 {
            *page = (*page + pages - 1) % pages;
        }
        if b.chip_at("Next", b.at(636.0, 77.0), 1.0, None).0 {
            *page = (*page + 1) % pages;
        }
        b.words(&format!("{} / {pages}", *page + 1), b.at(514.0, 77.0), b.size(12.5), Weight::Medium, MILK, 0.0);
        let start = if *page == 0 { 0 } else { 7 + (*page - 1) * 6 };
        let count = if *page == 0 { 7 } else { 6 };
        for (i, (cue, name, _)) in CUES.iter().copied().skip(start).take(count).enumerate() {
            let y = 110.0 + i as f32 * 36.0;
            let mut level = sounds.level(cue);
            if b.chip(name, 68.0, y, 0.0, level.on) {
                level.on = !level.on;
                sounds.adjust(shell, cue, level);
            }
            let id = Id::new(("effect volume", name));
            let (a, z) = (b.at(238.0, y), b.at(532.0, y));
            let r = Rect::from_center_size((a + z) * 0.5, vec2(z.x - a.x + 20.0, b.px(30.0)));
            let mut save = false;
            if b.live {
                let q = b.ctx.interact(id, r, Rect::EVERYTHING, b.layer, Sense::Drag);
                b.ctx.focusable(id);
                if q.hovered || q.held { b.ctx.cursor = Cursor::Pointer; }
                if let Some(p) = q.pointer.filter(|_| q.held || q.pressed || q.released) {
                    level.volume = ((p.x - a.x) * 100.0 / (z.x - a.x)).round().clamp(0.0, 100.0) as u8;
                    save = q.released;
                }
                if b.ctx.shows_focus(id) {
                    if b.ctx.input.key(Key::Left) {
                        level.volume = level.volume.saturating_sub(5);
                        save = true;
                    } else if b.ctx.input.key(Key::Right) {
                        level.volume = (level.volume + 5).min(100);
                        save = true;
                    }
                }
                if let Some(node) = b.ctx.access_node(id, Role::Slider, r, b.layer) {
                    node.label(&format!("{name} volume"));
                    node.value(format!("{}%", level.volume));
                }
            }
            if save { sounds.adjust(shell, cue, level); }
            let knob = a + (z - a) * (level.volume as f32 / 100.0);
            let ink = if level.on { MILK } else { Color::white(0.46) };
            for (end, color) in [(z, Color::white(0.15)), (knob, ink)] {
                let track = Rect::from_min_size(a - vec2(0.0, 2.0), vec2(end.x - a.x, 4.0));
                if track.width() > 0.0 { b.paint().fill(track, Corner::Capsule, color); }
            }
            b.bead(knob, b.px(7.0), ink, if b.ctx.shows_focus(id) { 1.0 } else { 0.0 });
            b.words(&format!("{}%", level.volume), b.at(588.0, y), b.size(13.0), Weight::Medium, ink, 1.0);
            let at = b.at(627.0, y);
            let q = b.touch(id.with("play"), at, b.px(12.0), Role::Button, &format!("Preview {name}"), "");
            b.dot(at, b.px(14.0), Color::white(if q.over { 0.26 } else { 0.12 }));
            b.icon(at + vec2(1.0, 0.0), b.px(13.0), Icon::Play, Color::white(if muted { 0.4 } else { 1.0 }));
            if q.done == Some(true) { sounds.preview(cue); }
        }
    }

    pub(super) fn tell_mini(&self, b: &mut Board, at: Vec2, r: f32) {
        let k = r / 56.0;
        let all = round(at, r - 1.0);
        let mut p = b.paint();
        let mask = p.add_mask(all, Corner::Circular(r - 1.0), false, Feather::default());
        p.with_mask(mask, |p| {
            let tint = Color::rgba(0.29, 0.65, 0.706, 0.42);
            water(p, all, at.y + 4.0 * k, false, |x| (x * std::f32::consts::TAU).sin() * -4.0 * k, tint, tint);
        });
        for (n, t) in THINGS.iter().enumerate() {
            let y = if floats(&self.teller.rules, n) { -1.0 } else { 25.0 };
            b.dot(at + vec2((n as f32 - 2.5) * 14.0, y) * k, 5.4 * k, t.3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A splash stays on the sheet and dies down, also when frames are slow.
    #[test]
    fn the_water_comes_to_rest() {
        for dt in [1.0 / 240.0, 1.0 / 60.0, 0.05, 0.3] {
            let mut t = Tell::default();
            t.hit(300.0, 260.0);
            t.hit(100.0, -400.0);
            let mut time = 0.0;
            while t.swing(dt) {
                time += dt;
                assert!(t.wave.iter().all(|w| w.is_finite() && w.abs() <= 26.0));
                assert!(time < 40.0, "it never rests at {dt}");
            }
        }
    }

    #[test]
    fn groups_go_under_with_messages() {
        let all = Rules { messages: true, groups: true, preview: true, sound: true, reactions: true, status: true, calls: true };
        assert!((0..6).all(|n| floats(&all, n)));
        let quiet = Rules { messages: false, ..all };
        assert_eq!((0..6).filter(|n| !floats(&quiet, *n)).collect::<Vec<_>>(), [0, 1]);
    }
}
