//! Who sees you. Distance is privacy: around your own face lie three rings,
//! nobody, your contacts and everybody. What is pulled closer is seen by
//! fewer people, and right at your face it melts into you.

use super::*;
use crate::app::sheets::Page;
use crate::app::you::STAY;

pub const MIDDLE: Vec2 = vec2(356.0, 200.0);
/// Half the size of the rings.
const REACH: Vec2 = vec2(286.0, 126.0);
/// How far out things lie, for nobody, contacts and everybody, and where these
/// rings end.
const AT: [f32; 3] = [0.31, 0.61, 0.93];
const EDGE: [f32; 3] = [0.45, 0.77, 1.09];
const WHO: [&str; 3] = ["Nobody", "Your contacts", "Everyone"];

/// One thing about you: what WhatsApp calls it, its name, what is said about
/// it, where around you it starts, and its color.
struct About {
    key: &'static str,
    name: &'static str,
    says: &'static str,
    turn: f32,
    color: Color,
    /// What it can be: the ring, and what WhatsApp calls that.
    can: &'static [(usize, &'static str)],
}

const PEOPLE: &[(usize, &str)] = &[(0, "none"), (1, "contacts"), (2, "all")];

const THINGS: [About; 8] = [
    About { key: "last", name: "Last seen", says: "your last seen", turn: -164.0, color: LAGOON, can: PEOPLE },
    // It is either for everybody or lies wherever the one above lies.
    About { key: "online", name: "Online", says: "when you are online", turn: -139.0, color: LEAF, can: &[(1, "match_last_seen"), (2, "all")] },
    About { key: "profile", name: "Picture", says: "your picture", turn: -112.0, color: APRICOT, can: PEOPLE },
    About { key: "status", name: "About", says: "your about text", turn: -66.0, color: IRIS, can: PEOPLE },
    About { key: "groupadd", name: "Groups", says: "", turn: -38.0, color: SKY, can: PEOPLE },
    About { key: "calladd", name: "Calls", says: "", turn: -1.0, color: CITRON, can: &[(1, "contacts"), (1, "known"), (2, "all")] },
    About { key: "messages", name: "Messages", says: "", turn: 33.0, color: SHELL, can: &[(1, "contacts"), (2, "all")] },
    // Only the phone knows how to change this one.
    About { key: "", name: "Status", says: "your status", turn: 152.0, color: ROSE, can: &[] },
];

pub struct See {
    beads: [Bead; 8],
    /// Where around you each one lies, in degrees.
    turn: [f32; 8],
    ring: [Glide; 3],
}

impl Default for See {
    fn default() -> Self {
        let mut bead = Bead::new(MIDDLE, 0.4, 0.7);
        bead.r = Glide::new(0.0, 0.4, 0.62);
        Self { beads: [bead; 8], turn: std::array::from_fn(|n| THINGS[n].turn), ring: [Glide::new(0.0, 0.2, 1.0); 3] }
    }
}

impl See {
    /// They set out from your face.
    pub fn come(&mut self) {
        for b in &mut self.beads {
            b.put(MIDDLE);
            b.r.set(0.0);
        }
    }
}

fn place(turn: f32, ring: usize) -> Vec2 {
    let (sin, cos) = turn.to_radians().sin_cos();
    MIDDLE + vec2(cos * REACH.x, sin * REACH.y) * AT[ring]
}

/// 0 in the middle, 1 at the end of the rings.
fn far(p: Vec2) -> f32 {
    let d = p - MIDDLE;
    vec2(d.x / REACH.x, d.y / REACH.y).length()
}

fn ring_at(p: Vec2) -> usize {
    match far(p) {
        f if f < EDGE[0] => 0,
        f if f < EDGE[1] => 1,
        _ => 2,
    }
}

/// Where everything lies: around you as it was put, but with room for its name.
/// Low in the middle are the names of the rings.
fn spread(ring: &[Option<usize>; 8], turn: &[f32; 8]) -> [Vec2; 8] {
    // Over the top, from the lower right to the lower left.
    let mut t = turn.map(|t| if t > 90.0 { t - 360.0 } else { t });
    let at = |t: &[f32; 8], n: usize| ring[n].map(|r| place(t[n], r));
    for _ in 0..90 {
        let mut calm = true;
        for a in 0..8 {
            for b in a + 1..8 {
                let (Some(p), Some(q)) = (at(&t, a), at(&t, b)) else { continue };
                let near = vec2((p.x - q.x) / 66.0, (p.y - q.y) / 47.0).length();
                if near < 1.0 {
                    let by = 3.0 * (1.0 - near) + 0.2;
                    let (a, b) = if t[a] <= t[b] { (a, b) } else { (b, a) };
                    (t[a], t[b]) = (t[a] - by, t[b] + by);
                    calm = false;
                }
            }
        }
        for v in &mut t {
            *v = v.clamp(-222.0, 42.0);
        }
        if calm {
            break;
        }
    }
    std::array::from_fn(|n| place(t[n], ring[n].unwrap_or(1)))
}

impl Pools {
    pub fn privacy_is(&self, what: &str) -> &str {
        self.sheets.privacy.iter().find(|p| p.0 == what).map_or("", |p| &p.1)
    }

    fn privacy_set(&mut self, what: &str, value: &str) {
        self.sheets.privacy.retain(|p| p.0 != what);
        self.sheets.privacy.push((what.into(), value.into()));
        self.ask(Ask::SetPrivacy { what: what.into(), value: value.into() });
    }

    /// In which ring something lies. Not everybody has all of them.
    fn ring_of(&self, n: usize) -> Option<usize> {
        if self.sheets.privacy.is_empty() {
            return None;
        }
        match (THINGS[n].key, self.privacy_is(THINGS[n].key)) {
            ("", _) => Some(1),
            (_, "") => None,
            (_, "all") => Some(2),
            (_, "none") => Some(0),
            (_, "match_last_seen") => Some(self.ring_of(0).unwrap_or(1)),
            _ => Some(1),
        }
    }

    /// How something is set, in plain words.
    fn see_says(&self, n: usize) -> String {
        let (t, is) = (&THINGS[n], self.privacy_is(THINGS[n].key));
        let ring = self.ring_of(n).unwrap_or(1);
        match t.key {
            "groupadd" => format!("{} can add you to groups", WHO[ring]),
            "calladd" => match is {
                "all" => "Everyone can call you".into(),
                "known" => "People you know can call you".into(),
                _ => "Only your contacts can call you".into(),
            },
            "messages" => format!("{} can write to you", if ring == 2 { "Everyone" } else { "Only your contacts" }),
            "online" if is == "match_last_seen" => "Who sees your last seen also sees when you are online".into(),
            _ => {
                let who = ["Nobody sees", "Your contacts see", "Everyone sees"][ring];
                format!("{who} {}{}", t.says, if is == "contact_blacklist" { ", except some" } else { "" })
            }
        }
    }

    /// It was let go in `ring`, or clicked without one.
    fn see_put(&mut self, n: usize, ring: Option<usize>) -> String {
        let t = &THINGS[n];
        if t.can.is_empty() {
            return "You can change this on your phone".into();
        }
        let is = self.privacy_is(t.key).to_string();
        let to = match ring {
            // A click goes on to the next thing it can be.
            None => {
                let now = t.can.iter().position(|c| c.1 == is).unwrap_or(0);
                Some(t.can[(now + 1) % t.can.len()].1)
            }
            Some(r) if self.ring_of(n) == Some(r) => return self.see_says(n),
            // Closer than everybody it goes along with the last time.
            Some(0 | 1) if t.key == "online" => Some("match_last_seen"),
            Some(r) => t.can.iter().find(|c| c.0 == r).map(|c| c.1),
        };
        match to {
            Some(v) => {
                if v != is {
                    self.privacy_set(t.key, v);
                }
                self.see_says(n)
            }
            None if t.key == "calladd" => "WhatsApp has no Nobody setting for calls".into(),
            None => "WhatsApp has no Nobody setting for messages".into(),
        }
    }

    pub(super) fn see_pool(&mut self, b: &mut Board, shell: &mut Shell, pond: &mut Pond, pool: Rect, dt: f32) -> bool {
        let rings: [Option<usize>; 8] = std::array::from_fn(|n| self.ring_of(n));
        let homes = spread(&rings, &pond.see.turn);
        let mut over = None;
        let middle = b.at(MIDDLE.x, MIDDLE.y);

        // What is in your hand, before it is drawn.
        let mut held = None;
        let mut let_go = Vec::new();
        for (n, t) in THINGS.iter().enumerate() {
            let bead = &mut pond.see.beads[n];
            bead.r.to = if rings[n].is_some() { 17.0 } else { 0.0 };
            bead.to(homes[n]);
            if rings[n].is_none() {
                continue;
            }
            let who = if t.key == "calladd" && self.privacy_is("calladd") == "known" { "People you know" } else { WHO[rings[n].unwrap_or(1)] };
            let q = b.touch(Id::new(("see", n)), b.at(bead.x.now(), bead.y.now()), b.px(17.0), Role::Slider, t.name, who);
            if q.over && pond.see.beads.iter().all(|_| over.is_none()) {
                over = Some(n);
            }
            let bead = &mut pond.see.beads[n];
            if let Some(p) = q.at {
                let mut p = b.back(p);
                let f = far(p);
                if f > 1.02 {
                    p = MIDDLE + (p - MIDDLE) * (1.02 / f);
                }
                bead.put(p);
                held = Some(n);
            }
            if let Some(tap) = q.done {
                let_go.push((n, (!tap).then(|| ring_at(bead.at()))));
            }
        }
        for (n, ring) in let_go {
            if ring.is_some() {
                // It stays on this side of you.
                let d = pond.see.beads[n].at() - MIDDLE;
                pond.see.turn[n] = (d.y / REACH.y).atan2(d.x / REACH.x).to_degrees();
            }
            pond.say = self.see_put(n, ring);
            held = None;
        }
        if let Some(n) = held {
            over = Some(n);
        }
        let lit = over.map(|n| if held.is_some() { ring_at(pond.see.beads[n].at()) } else { rings[n].unwrap_or(1) });
        for (n, r) in pond.see.ring.iter_mut().enumerate() {
            r.to = (lit == Some(n)) as u8 as f32;
        }
        for (n, bead) in pond.see.beads.iter_mut().enumerate() {
            bead.lit.to = (over == Some(n)) as u8 as f32;
        }

        // The rings, from the outside in.
        let mask = {
            let corner = CORNER.min(pool.height() * 0.5);
            b.ctx.painter(b.layer, b.clip).add_mask(pool, corner, false, Feather::default())
        };
        let grown = lerp(0.6, 1.0, b.seen);
        for n in [2, 1, 0] {
            let half = REACH * (EDGE[n] * grown * b.map.s);
            let r = Rect::from_center_size(middle + vec2(0.0, b.px(4.0)), half * 2.0);
            let round = Corner::Stretched { base: Vec2::splat(100.0), power: 2.0 };
            let on = pond.see.ring[n].now();
            b.paint().with_mask(mask, |p| p.fill(r, round, Color::white(0.035 + 0.07 * on)));
            if n < 2 {
                b.oval(r.center(), half, 1.0, Color::white(0.3));
            }
        }
        for (n, y) in [45.0, 84.0, 125.0].into_iter().enumerate() {
            let at = b.at(MIDDLE.x, MIDDLE.y + y);
            b.name(WHO[n], at, Color::white(0.66 + 0.34 * pond.see.ring[n].now()), 0.5);
        }

        // What nobody sees runs together with your face.
        let me = round(middle, b.px(pond.me.r.now()));
        let own = self.own_color();
        for (n, bead) in pond.see.beads.iter().enumerate() {
            if rings[n] == Some(0) && held != Some(n) || held == Some(n) {
                let r = b.px(bead.r.now());
                let at = b.at(bead.x.now(), bead.y.now());
                if (at - middle).length() < me.width() * 0.5 + r + b.px(30.0) {
                    let look = Liquid::new(999.0, b.px(26.0), own);
                    b.paint().liquid(&[me, round(at, r * 0.96)], &look);
                }
            }
        }
        let face = b.px(pond.me.r.now());
        self.own_face(b, middle, face, true);
        for (n, bead) in pond.see.beads.iter().enumerate() {
            let (at, r) = (b.at(bead.x.now(), bead.y.now()), b.px(bead.r.now()));
            b.bead(at, r, THINGS[n].color, bead.lit.now());
            if r < 4.0 {
                continue;
            }
            // Close to you the names stand beside, outside of everything.
            let d = (bead.at() - MIDDLE) * (1.0 / AT[0]);
            let inner = rings[n] == Some(0) && held != Some(n);
            let gap = b.px(24.0);
            let low = r + b.px(4.0) + b.size(7.0);
            let (at, side) = match inner {
                true if d.x / REACH.x < -0.45 => (at - vec2(gap, 0.0), 1.0),
                true if d.x / REACH.x > 0.45 => (at + vec2(gap, 0.0), 0.0),
                true => (at - vec2(0.0, low), 0.5),
                false => (at + vec2(0.0, low), 0.5),
            };
            b.name(THINGS[n].name, at, Color::WHITE, side);
        }

        // Smaller things, in the corners the rings leave free.
        if self.sheets.privacy.is_empty() {
            let at = b.at(356.0, 118.0);
            b.name("Loading your privacy settings", at, Color::white(0.8), 0.5);
        } else {
            let on = self.privacy_is("readreceipts") != "none";
            if b.chip("Read receipts", 60.0, 335.0, 0.0, on) {
                self.privacy_set("readreceipts", if on { "none" } else { "all" });
                pond.say = if on { "Read receipts are off, for you and for others" } else { "Read receipts are on, for you and for others" }.into();
            }
            if !self.privacy_is("defense").is_empty() {
                let on = self.privacy_is("defense") == "on_standard";
                if b.chip("Strict protection", 652.0, 335.0, 1.0, on) {
                    self.privacy_set("defense", if on { "off" } else { "on_standard" });
                    pond.say = if on { "Strict protection is off" } else { "People you don't know can barely reach you" }.into();
                }
            }
        }
        let now = STAY.iter().position(|s| s.0 == self.new_timer).unwrap_or(0);
        let words = if now == 0 { "Disappearing messages: off".to_string() } else { format!("Disappearing messages: {}", STAY[now].1) };
        let at = b.at(610.0, 46.0);
        if b.chip_at(&words, at, 1.0, None).0 {
            let to = STAY[(now + 1) % STAY.len()];
            self.new_timer = to.0;
            shell.settings.set("new timer", to.0);
            self.ask(Ask::NewTimer(to.0));
            pond.say = if to.0 == 0 { "Messages in new chats won't disappear".into() } else { format!("Messages in new chats disappear after {}", to.1) };
        }
        if !self.blocked.is_empty() {
            self.see_blocked(b);
        }
        pond.see.beads.iter_mut().fold(false, |m, d| d.step(b.ctx, dt) | m) | pond.see.ring.iter_mut().fold(false, |m, d| d.step(b.ctx, dt) | m)
    }

    /// Who is blocked lies outside of all rings, at the lower right.
    fn see_blocked(&mut self, b: &mut Board) {
        let mut all: Vec<String> = self.blocked.iter().cloned().collect();
        all.sort_by_key(|p| self.title_of(p).to_lowercase());
        let y = 306.0;
        let edge = b.at(652.0, y);
        let words = b.size(12.0);
        b.words("Blocked", edge, words, Weight::Semibold, Color::white(0.7), 1.0);
        for (n, who) in all.iter().take(4).enumerate() {
            let at = b.at(588.0 - 22.0 * n as f32, y);
            let (color, letter, image) = self.look_of(who);
            let r = b.px(9.0);
            let name = format!("{}, blocked", self.title_of(who));
            let t = b.touch(Id::new(("see blocked", who)), at, r, Role::Button, &name, "");
            b.bead(at, r, color, t.over as u8 as f32);
            match image {
                Some(i) => b.paint().image(round(at, r), Corner::Circular(r), i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
                None => _ = b.words(&letter, at, r, Weight::Semibold, INK, 0.5),
            }
            if t.done == Some(true) {
                self.page_later = Some(Page::Person(who.clone()));
            }
        }
    }

    pub(super) fn see_mini(&self, b: &mut Board, at: Vec2, r: f32) {
        for e in [0.86, 0.58] {
            b.oval(at, vec2(r * e, r * e * 0.8), 1.2, Color::white(0.34));
        }
        b.dot(at, r / 7.0, self.own_color());
        for (n, t) in THINGS.iter().enumerate() {
            if let Some(ring) = self.ring_of(n) {
                let d = place(t.turn, ring) - MIDDLE;
                b.dot(at + vec2(d.x / REACH.x * 0.8, d.y / REACH.y * 0.68) * r, r * 0.082, t.color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// However the rings are filled, nothing lies on something else.
    #[test]
    fn everything_around_you_has_room() {
        let mut all = vec![[Some(0); 8], [Some(1); 8], [Some(2); 8]];
        all.extend((0..60).map(|seed: usize| std::array::from_fn(|n| Some((seed * 7 + n * (seed % 5 + 1) + seed / 3) % 3))));
        for ring in all {
            let at = spread(&ring, &std::array::from_fn(|n| THINGS[n].turn));
            for a in 0..8 {
                // Everybody is not everybody's: five can lie with you at most.
                assert_eq!(ring_at(at[a]), ring[a].unwrap());
                for b in a + 1..8 {
                    let nobody = ring.iter().filter(|r| **r == Some(0)).count();
                    if nobody <= 4 {
                        assert!((at[a] - at[b]).length() > 33.0, "{} and {} in {ring:?}", THINGS[a].name, THINGS[b].name);
                    }
                }
            }
        }
    }
}
