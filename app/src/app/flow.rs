//! Where every drop and every open chat goes, and how it gets there. Nothing
//! here draws: it turns "these chats are open" into places, and moves
//! everything to them on springs.

use glass_kit::prelude::*;

/// Size of a drop once its chat is open.
const HEAD: f32 = 88.0;
/// A drop sits this far above the edge of its chat.
pub const RISE: f32 = 44.0;
/// Its middle, from the left edge of its chat: as far as it is large, so the
/// edge of the glass follows it all around at the same distance.
pub const INSET: f32 = HEAD * 0.5;
/// The others start one after the other, like a ring in water: this many
/// seconds later for every point of the design away from what was clicked.
const LAG: f32 = 0.00016;
/// Nobody waits longer than this.
const LATEST: f32 = 0.15;
/// What closes goes first, everything else follows after this.
const FIRST: f32 = 0.05;
/// The size of the design. Places are scaled from it to the real window.
const DESIGN: Vec2 = vec2(1200.0, 752.0);

/// Middle and size of every drop while nothing is open.
const HOME: [[f32; 3]; 13] = [
    [300.0, 270.0, 190.0],
    [600.0, 214.0, 164.0],
    [860.0, 262.0, 140.0],
    [1056.0, 214.0, 112.0],
    [470.0, 480.0, 104.0],
    [690.0, 470.0, 120.0],
    [138.0, 480.0, 96.0],
    [910.0, 510.0, 100.0],
    [1084.0, 440.0, 84.0],
    [300.0, 520.0, 76.0],
    [1096.0, 612.0, 62.0],
    [206.0, 608.0, 58.0],
    [800.0, 632.0, 56.0],
];
/// The same beside one open chat.
const BESIDE: [[f32; 3]; 13] = [
    [1008.0, 600.0, 56.0],
    [1000.0, 300.0, 88.0],
    [1090.0, 170.0, 112.0],
    [96.0, 170.0, 104.0],
    [196.0, 320.0, 84.0],
    [1112.0, 372.0, 84.0],
    [84.0, 424.0, 78.0],
    [1010.0, 474.0, 68.0],
    [190.0, 520.0, 62.0],
    [1106.0, 560.0, 58.0],
    [96.0, 588.0, 50.0],
    [196.0, 610.0, 42.0],
    [1110.0, 634.0, 34.0],
];

/// The same beside the calls.
const CALLS: [[f32; 3]; 7] = [
    [190.0, 262.0, 186.0],
    [420.0, 196.0, 138.0],
    [408.0, 404.0, 118.0],
    [250.0, 462.0, 102.0],
    [106.0, 486.0, 84.0],
    [484.0, 552.0, 80.0],
    [346.0, 590.0, 64.0],
];

/// Who goes to which place beside an open chat: `out[slot]` is the place.
/// Everybody stays on their side and goes as short a way as possible, so
/// nobody crosses the chat, and who was large at home is rather large there.
/// Depends on nothing but who is open, so places never change by chance.
fn beside(open: usize) -> [usize; 13] {
    let mut out: [usize; 13] = std::array::from_fn(|n| n);
    let cost = |slot: usize, place: usize| {
        if slot == open {
            return 0.0;
        }
        let ([x, y, s], [bx, by, bs]) = (HOME[slot], BESIDE[place]);
        let across = if (x < 600.0) == (bx < 600.0) { 0.0 } else { 700.0 * 700.0 };
        (x - bx).powi(2) + (y - by).powi(2) + (6.0 * (s * 0.6 - bs)).powi(2) + across
    };
    // Two change places as long as that makes the ways shorter.
    loop {
        let mut better = false;
        for a in 0..13 {
            for b in a + 1..13 {
                if cost(a, out[b]) + cost(b, out[a]) + 1.0 < cost(a, out[a]) + cost(b, out[b]) {
                    out.swap(a, b);
                    better = true;
                }
            }
        }
        if !better {
            return out;
        }
    }
}

/// One number on a spring, which may start a little later.
#[derive(Clone, Copy, Default)]
pub struct Value {
    spring: Spring,
    pub goal: f32,
    /// Where it was going before. It goes on there while it waits.
    old: f32,
    wait: f32,
    /// It has a place. A new one is put where it belongs.
    there: bool,
}

impl Value {
    pub fn now(&self) -> f32 {
        self.spring.value
    }
    pub(super) fn to(&mut self, goal: f32, wait: f32) {
        if self.goal != goal {
            if self.wait <= 0.0 {
                self.old = self.goal;
            }
            (self.goal, self.wait) = (goal, wait);
        }
    }
    /// Jumps there.
    pub fn set(&mut self, v: f32) {
        (self.goal, self.old, self.wait, self.there) = (v, v, 0.0, true);
        self.spring.set(v);
    }
    pub fn speed(&self) -> f32 {
        self.spring.velocity
    }
    pub(super) fn step(&mut self, tuning: Tuning, dt: f32) -> bool {
        self.wait -= dt;
        if self.wait > 0.0 {
            if self.there {
                self.spring.step_within(self.old, tuning, dt, 0.01);
            }
            return true;
        }
        self.there = true;
        self.spring.step_within(self.goal, tuning, dt, 0.01)
    }
}

// Heavy things swing slower than light ones, so a chat follows its drop.
// The larger something is, the less it swings: what looks lively on a drop
// makes the edges of a chat tremble. Up and down is a little slower than
// sideways, so ways are bent and not straight.
const DROP: Tuning = Tuning::new(0.42, 0.78);
const DROP_Y: Tuning = Tuning::new(0.47, 0.80);
const SIZE: Tuning = Tuning::new(0.38, 0.72);
const WIDE: Tuning = Tuning::new(0.46, 0.83);
const TALL: Tuning = Tuning::new(0.50, 0.84);
const ROUND: Tuning = Tuning::new(0.42, 1.0);
const OPEN: Tuning = Tuning::new(0.46, 1.0);
const NAME: Tuning = Tuning::new(0.30, 1.0);
// In your hand: right behind the mouse.
const HELD: Tuning = Tuning::new(0.11, 0.9);
const CARRY: Tuning = Tuning::new(0.17, 0.86);
// A photo keeps its shape on the way, so all four sides move alike.
const LIFT: Tuning = Tuning::new(0.46, 0.86);
// A chat that closes is drawn into its drop before the drop is far away.
const GATHER: Tuning = Tuning::new(0.23, 1.0);
const HOMEWARD: Tuning = Tuning::new(0.44, 0.80);
// A photo that goes back does not hang around either.
const BACK: Tuning = Tuning::new(0.30, 0.95);
// Coming forward after a message: slow, nobody asked for it.
const DRIFT: Tuning = Tuning::new(1.25, 1.0);
const DRIFT_Y: Tuning = Tuning::new(0.95, 1.0);

/// A drop and the glass that grows out of it.
#[derive(Clone, Copy, Default)]
pub struct Blob {
    pub hx: Value,
    pub hy: Value,
    /// Size of the drop.
    pub hs: Value,
    pub cx: Value,
    pub cy: Value,
    pub w: Value,
    pub h: Value,
    /// How round the corners of the chat are.
    pub r: Value,
    /// 0 for a drop, 1 for an open chat.
    pub open: Value,
    /// Whether the name below it shows.
    pub name: Value,
    /// The chat is closing.
    pub gather: bool,
    /// Where its glass is around the drop, as a share of its size. It keeps
    /// that while it gets smaller, so it shrinks towards the drop.
    lean: Vec2,
    /// A photo, and one on its way back.
    sheet: bool,
    back: bool,
    /// It follows the mouse.
    held: bool,
    /// Moves slowly to a place it was not sent to by a click.
    pub drift: bool,
}

impl Blob {
    /// Moves on by `dt` seconds. Returns whether it still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.gather {
            return self.step_closing(dt);
        }
        if self.sheet {
            let go = if self.back { BACK } else { LIFT };
            return self.cx.step(go, dt)
                | self.cy.step(go, dt)
                | self.w.step(go, dt)
                | self.h.step(go, dt)
                | self.r.step(go, dt)
                | self.open.step(if self.back { BACK } else { ROUND }, dt);
        }
        let (go, down, grow) = match (self.held, self.drift) {
            (true, _) => (HELD, HELD, SIZE),
            (_, true) => (DRIFT, DRIFT_Y, DRIFT),
            _ => (DROP, DROP_Y, SIZE),
        };
        // The glass of a chat in your hand comes right after its drop.
        let (wide, tall) = if self.held { (CARRY, CARRY) } else { (WIDE, TALL) };
        self.hx.step(go, dt)
            | self.hy.step(down, dt)
            | self.hs.step(grow, dt)
            | self.cx.step(wide, dt)
            | self.w.step(WIDE, dt)
            | self.cy.step(tall, dt)
            | self.h.step(TALL, dt)
            | self.r.step(ROUND, dt)
            | self.open.step(OPEN, dt)
            | self.name.step(NAME, dt)
    }
    fn step_closing(&mut self, dt: f32) -> bool {
        let moving = self.hx.step(HOMEWARD, dt)
            | self.hy.step(HOMEWARD, dt)
            | self.hs.step(SIZE, dt)
            | self.w.step(GATHER, dt)
            | self.h.step(GATHER, dt)
            | self.r.step(GATHER, dt)
            | self.open.step(GATHER, dt)
            | self.name.step(NAME, dt);
        let left = vec2(self.w.now() - self.w.goal, self.h.now() - self.h.goal);
        self.cx.spring.set(self.hx.now() + self.lean.x * left.x);
        self.cy.spring.set(self.hy.now() + self.lean.y * left.y);
        moving
    }
    fn all(&mut self) -> [&mut Value; 10] {
        let b = self;
        [
            &mut b.hx,
            &mut b.hy,
            &mut b.hs,
            &mut b.cx,
            &mut b.cy,
            &mut b.w,
            &mut b.h,
            &mut b.r,
            &mut b.open,
            &mut b.name,
        ]
    }
    pub fn shift(&mut self, by: Vec2) {
        for (v, d) in [(&mut self.hx, by.x), (&mut self.hy, by.y), (&mut self.cx, by.x), (&mut self.cy, by.y)] {
            (v.goal, v.old) = (v.goal + d, v.old + d);
            v.spring.value += d;
        }
    }
    pub fn snap(&mut self) {
        self.all().into_iter().for_each(|v| v.set(v.goal));
    }
    /// A drop of this size is there now, whatever it was before.
    pub fn start_at(&mut self, at: Vec2, size: f32) {
        self.drop_to(at, size, false, 0.0);
        self.snap();
        self.gather = false;
    }
    pub fn hide_at(&mut self, at: Vec2) {
        self.start_at(at, 0.0);
    }
    /// The middle of the drop.
    pub fn head(&self) -> Vec2 {
        vec2(self.hx.now(), self.hy.now())
    }
    pub fn size(&self) -> f32 {
        self.hs.now().max(0.0)
    }
    /// How far the glass of an opening chat still is from its place.
    pub fn away(&self) -> f32 {
        vec2(self.cx.now() - self.cx.goal, self.cy.now() - self.cy.goal).length()
    }
    /// How fast the drop goes, in points per second.
    pub fn speed(&self) -> Vec2 {
        vec2(self.hx.speed(), self.hy.speed())
    }
    pub fn opened(&self) -> f32 {
        self.open.now().clamp(0.0, 1.0)
    }
    /// The glass of the chat, or the photo.
    pub fn card(&self) -> Rect {
        let size = vec2(self.w.now(), self.h.now()).max(Vec2::ZERO);
        Rect::from_center_size(vec2(self.cx.now(), self.cy.now()), size)
    }

    fn drop_to(&mut self, at: Vec2, size: f32, name: bool, wait: f32) {
        let half = size * 0.5;
        self.held = false;
        // A new one grows where it belongs.
        if !self.hs.there {
            for (v, start) in self.all().into_iter().zip([at.x, at.y, 0.0, at.x, at.y, 0.0, 0.0, 0.0, 0.0, 0.0]) {
                v.set(start);
            }
        }
        self.gather = self.open.now() > 0.02;
        if self.gather {
            let share = |off: f32, left: f32| if left > 12.0 { (off / left).clamp(-1.0, 1.0) } else { 0.0 };
            self.lean = vec2(share(self.cx.now() - self.hx.now(), self.w.now() - half), share(self.cy.now() - self.hy.now(), self.h.now() - half));
        }
        // It answers the click at once, whatever its place in the line.
        let wait = if self.gather { 0.0 } else { wait };
        for (v, goal) in self.all().into_iter().zip([at.x, at.y, size, at.x, at.y, half, half, half * 0.5, 0.0, name as u8 as f32]) {
            v.to(goal, wait);
        }
    }
    /// `r` includes the part of the drop that stands out at the top.
    fn chat_to(&mut self, r: Rect, wait: f32) {
        self.gather = false;
        self.held = false;
        let card = Rect { min: r.min + vec2(0.0, RISE), max: r.max };
        let (c, s) = (card.center(), card.size());
        let head = r.min + vec2(INSET, RISE);
        for (v, goal) in self.all().into_iter().zip([head.x, head.y, HEAD, c.x, c.y, s.x, s.y, 32.0, 1.0, 0.0]) {
            v.to(goal, wait);
        }
    }
    /// A plain sheet without a drop, such as a photo.
    pub fn sheet_to(&mut self, r: Rect, corner: f32, on: bool) {
        (self.sheet, self.back) = (true, !on);
        let (c, s) = (r.center(), r.size());
        for (v, goal) in [
            (&mut self.cx, c.x),
            (&mut self.cy, c.y),
            (&mut self.w, s.x),
            (&mut self.h, s.y),
            (&mut self.r, corner),
            (&mut self.open, on as u8 as f32),
        ] {
            v.to(goal, 0.0);
        }
    }
}

/// What is open. This is all that decides where things go.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Shown {
    /// From left to right, three at most.
    pub open: Vec<usize>,
    pub focus: Option<usize>,
    /// The chat that fills the window.
    pub full: Option<usize>,
}

impl Shown {
    /// Opens a chat. No more than `most` are open then.
    pub fn open(&mut self, k: usize, most: usize) {
        if !self.open.contains(&k) {
            // The oldest one that is not being used makes room.
            self.trim(most - 1);
            self.open.push(k);
        }
        self.focus = Some(k);
        if self.full.is_some() {
            self.full = Some(k);
        }
    }
    pub fn trim(&mut self, most: usize) {
        while self.open.len() > most {
            let i = self.open.iter().position(|q| Some(*q) != self.focus && Some(*q) != self.full).unwrap_or(0);
            let k = self.open[i];
            self.close(k);
        }
    }
    pub fn close(&mut self, k: usize) {
        self.open.retain(|q| *q != k);
        if self.full == Some(k) {
            self.full = None;
        }
        if self.focus == Some(k) {
            self.focus = self.open.first().copied();
        }
    }
    pub fn toggle_full(&mut self, k: usize) {
        self.full = if self.full == Some(k) { None } else { Some(k) };
        self.focus = Some(k);
    }
}

#[derive(Default)]
pub struct Flow {
    pub blobs: Vec<Blob>,
    /// How wide each chat is meant to be, 0 while it is a drop. Its text is
    /// set for this width at once and does not change while the glass moves.
    pub wide: Vec<f32>,
    /// Which place everybody has. The first ones are large and in front.
    pub slot: Vec<usize>,
    /// While something is searched: who fits.
    pub found: Option<Vec<bool>>,
    /// Archived, or gone. Only seen when searched for.
    pub hidden: Vec<bool>,
    /// The search field is open and needs room.
    pub finding: bool,
    /// Something was searched the last time.
    sought: bool,
    /// Everybody goes in here: the account is being changed.
    pub drain: Option<Vec2>,
    /// This much at the right belongs to a panel.
    pub aside: f32,
    /// The same at the left.
    pub left: f32,
    /// What was opened or closed last: the others start from there outwards.
    origin: usize,
    /// The calls are at the right, in the room that `aside` leaves for them.
    pub calls: bool,
    /// The settings are open: everybody drifted off to the edges.
    pub apart: bool,
    /// The window is at the side of the screen.
    pub side: Option<Side>,
}

/// Places in side mode.
pub struct Side {
    pub chats: Vec<(usize, Rect)>,
    // A translation can change max.x - min.x by a fraction of a pixel.
    // Keep the layout width independent of those rounding errors.
    pub width: f32,
    pub tucked: Vec<(usize, Vec2)>,
    /// For everybody else, as far as there are some.
    pub cells: Vec<Vec2>,
    pub face: f32,
    pub tucked_size: f32,
    /// Who has no place is in here.
    pub drop: Vec2,
    /// This chat is in your hand.
    pub held: Option<usize>,
}

/// So many people have a place of their own. The others are found by search.
pub const PLACES: usize = HOME.len();

/// So many are shown when more are found.
pub const MOST_FOUND: usize = 15;

/// How many places are in front.
const FRONT: usize = 4;

/// The search button, or the field it stretches into.
pub fn search_field(body: Rect, t: f32) -> Rect {
    let r = bars(body)[2];
    Rect { min: vec2(r.max.x - lerp(48.0, field_width(body), t), r.min.y), max: r.max }
}
fn field_width(body: Rect) -> f32 {
    (body.width() * 0.3).clamp(230.0, 320.0)
}

/// How the bars at the bottom share the window with the row of drops.
pub fn bars(body: Rect) -> [Rect; 3] {
    let y = body.max.y - 76.0;
    [(body.min.x + 18.0, 196.0), (body.max.x - 134.0, 48.0), (body.max.x - 68.0, 48.0)]
        .map(|(x, w)| Rect::from_min_size(vec2(x, y), vec2(w, 48.0)))
}

/// Place and size of the `n`th of `count` people that were found.
fn middle(body: Rect, n: usize, count: usize) -> (Vec2, f32) {
    let across = if count <= 4 { count } else { count.div_ceil(count.div_ceil(5)) };
    let rows = count.div_ceil(across);
    let cell = vec2((body.width() * 0.88 / across as f32).min(210.0), ((body.height() - 190.0) / rows as f32).min(200.0));
    let size = (cell.x * 0.72).min(cell.y - 40.0).min(136.0);
    let (x, y) = (n % across, n / across);
    let here = if y + 1 == rows { count - y * across } else { across };
    let mid = body.center() - vec2(0.0, 40.0);
    (mid + vec2((x as f32 - (here as f32 - 1.0) * 0.5) * cell.x, (y as f32 - (rows as f32 - 1.0) * 0.5) * cell.y), size)
}

impl Flow {
    pub fn new(count: usize) -> Self {
        Self { blobs: vec![Blob::default(); count], wide: vec![0.0; count], slot: (0..count).collect(), found: None, hidden: vec![false; count], finding: false, sought: false, drain: None, aside: 0.0, left: 0.0, origin: 0, calls: false, apart: false, side: None }
    }

    /// Makes room for more chats. New ones come last.
    pub fn grow(&mut self, count: usize) {
        for n in self.blobs.len()..count {
            self.blobs.push(Blob::default());
            self.wide.push(0.0);
            self.hidden.push(false);
            self.slot.push(n);
        }
    }

    /// Who has no place of their own gets the last one, so it can be seen
    /// where they go when their chat closes. `busy` keep theirs.
    pub fn make_visible(&mut self, k: usize, busy: &[usize]) {
        if self.slot[k] < PLACES {
            return;
        }
        for place in (0..PLACES.min(self.slot.len())).rev() {
            if let Some(o) = self.slot.iter().position(|s| *s == place)
                && !busy.contains(&o)
            {
                self.slot.swap(k, o);
                return;
            }
        }
    }

    /// Gives `k` the last place, everybody behind it moves up.
    pub fn to_the_end(&mut self, k: usize) {
        let old = self.slot[k];
        self.slot.iter_mut().filter(|s| **s > old).for_each(|s| *s -= 1);
        self.slot[k] = self.slot.len() - 1;
    }

    /// Gives `k` the first place. Who had it stays in front, and who was
    /// silent longest in front goes where `k` was, so only three move. If `k`
    /// could not be seen, the last one who could makes room.
    pub fn bring_forward(&mut self, k: usize, said: &[usize]) -> bool {
        if self.slot[k] == 0 {
            return false;
        }
        self.make_visible(k, &[]);
        let old = self.slot[k];
        if old == 0 {
            return true;
        }
        let at = |slot: &[usize], n: usize| slot.iter().position(|s| *s == n).expect("every place has someone");
        let first = at(&self.slot, 0);
        if old >= FRONT
            && let Some(silent) = (1..FRONT.min(self.slot.len())).map(|n| at(&self.slot, n)).min_by_key(|o| (said[*o], self.slot[*o]))
        {
            self.slot[first] = self.slot[silent];
            self.slot[silent] = old;
        } else {
            self.slot[first] = old;
        }
        self.slot[k] = 0;
        true
    }

    /// Sends everything to its place. `group` tells who needs more room.
    /// With `snap` it is there at once.
    pub fn arrange(&mut self, shown: &Shown, body: Rect, group: &[bool], snap: bool) {
        if let Some(p) = self.drain {
            self.wide.fill(0.0);
            for (n, b) in self.blobs.iter_mut().enumerate() {
                b.drop_to(p, 0.0, false, (self.slot[n].min(PLACES) as f32) * 0.012);
            }
            return;
        }
        if self.apart && self.side.is_none() {
            return self.arrange_apart(body, snap);
        }
        if self.side.is_some() {
            return self.arrange_side(shown, group, snap);
        }
        // A panel beside the people only pushes them together.
        let whole = body;
        let body = if shown.open.is_empty() && shown.full.is_none() { Rect { min: body.min + vec2(self.left, 0.0), max: body.max - vec2(self.aside, 0.0) } } else { body };
        let scale = vec2(body.width() / DESIGN.x, body.height() / DESIGN.y);
        let q = scale.x.min(scale.y).clamp(if self.aside + self.left > 0.0 { 0.45 } else { 0.6 }, 1.35);
        // The calls have places of their own, meant for the whole window.
        let calls = self.calls && shown.open.is_empty();
        let small = body;
        let (body, scale, q) = if calls {
            let scale = vec2(whole.width() / DESIGN.x, whole.height() / DESIGN.y);
            (whole, scale, scale.x.min(scale.y).clamp(0.6, 1.35))
        } else {
            (body, scale, q)
        };
        let at = |x: f32, y: f32| body.min + vec2(x * scale.x, y * scale.y);
        self.wide.fill(0.0);
        // Does one close now? Then the others wait a moment for it.
        let closing = (0..self.blobs.len()).any(|k| self.blobs[k].open.goal == 1.0 && !shown.open.contains(&k));
        let first = if closing { FIRST } else { 0.0 };
        // Searching is quick work, there nobody waits for the others.
        let searched = std::mem::replace(&mut self.sought, self.found.is_some()) || self.found.is_some();
        let each = if searched { LAG * 0.3 } else { LAG };
        let turned = |k: &usize| (self.blobs[*k].open.goal == 1.0) != (shown.full == Some(*k) || shown.full.is_none() && shown.open.contains(k));
        // A chat that opens counts more than one that makes room for it.
        self.origin = (0..self.blobs.len()).filter(turned).max_by_key(|k| shown.focus == Some(*k)).unwrap_or(self.origin).min(self.blobs.len().saturating_sub(1));
        let from = self.blobs.get(self.origin).map_or(body.center(), Blob::head);
        let near: Vec<f32> = self.blobs.iter().map(|b| first + ((b.head() - from).length() / q * each).min(LATEST)).collect();
        let mut lag = |k: usize| near[k];

        let slot = self.slot.clone();
        let found = self.found.clone();
        let hidden = self.hidden.clone();
        let fits = |k: usize| found.as_ref().map_or(!hidden[k], |f| f[k]);
        // Who is not searched for sinks away.
        let near_chat = shown.open.first().filter(|_| shown.open.len() == 1).map(|k| beside(slot[*k]));
        let places = |k: usize, all: &[[f32; 3]]| {
            let place = near_chat.as_ref().and_then(|p| p.get(slot[k]).copied()).unwrap_or(slot[k]);
            let Some([x, y, s]) = all.get(place).copied() else {
                return (at(if calls { 300.0 } else { 600.0 }, 640.0), 0.0, false);
            };
            if !fits(k) {
                return (at(x, y + 70.0), 0.0, false);
            }
            // The name stays above the bars. In a small window the last ones
            // beside a chat have no room any more.
            let p = at(x, y);
            let low = p.y + s * q * 0.5 + 24.0 - (body.max.y - 80.0);
            if low > 16.0 && !shown.open.is_empty() {
                return (p, 0.0, false);
            }
            (p - vec2(0.0, low.max(0.0)), s * q, true)
        };
        let row = |y: f32| Rect { min: vec2(body.min.x, y), max: vec2(body.max.x, y) };
        if let Some(k) = shown.full {
            let r = Rect { min: body.min + vec2(14.0, 32.0), max: body.max - vec2(14.0, 14.0) };
            self.blobs[k].chat_to(r, first);
            self.wide[k] = r.width();
            let mut line = row(body.min.y + 40.0);
            (line.min.x, line.max.x) = (body.min.x + 290.0, body.max.x - 312.0);
            self.row(shown, &[k], group, line, (42.0, 36.0), &mut lag);
        } else if shown.open.is_empty() {
            let mut hits: Vec<usize> = (0..self.blobs.len()).filter(|k| found.is_some() && fits(*k)).collect();
            hits.sort_by_key(|k| slot[*k]);
            for k in 0..self.blobs.len() {
                let (mut p, mut s, mut name) = places(k, if calls { &CALLS } else { &HOME });
                // Who was found stands in the middle, side by side.
                if let Some(n) = hits.iter().position(|h| *h == k) {
                    (p, s) = middle(small, n, hits.len());
                    name = true;
                }
                let wait = if s > 0.0 { lag(k) } else { 0.0 };
                self.blobs[k].drop_to(p, s, name, wait);
            }
        } else {
            let (top, bottom) = (body.min.y + 30.0, body.max.y - 118.0);
            let mut chat = |x: f32, w: f32, k: usize| {
                self.blobs[k].chat_to(Rect { min: vec2(x, top), max: vec2(x + w, bottom) }, first);
                self.wide[k] = w;
            };
            if let [k] = shown.open[..] {
                let w = (body.width() * 0.5).clamp(420.0, 860.0);
                chat(body.center().x - w * 0.5, w, k);
                for o in (0..self.blobs.len()).filter(|o| *o != k) {
                    let (p, s, name) = places(o, &BESIDE);
                    let wait = if s > 0.0 { lag(o) } else { first };
                    self.blobs[o].drop_to(p, s, name, wait);
                }
            } else {
                // The one being used is wider.
                let shares: &[f32] = if shown.open.len() == 2 { &[0.5605, 0.4395] } else { &[0.3972, 0.3067, 0.2961] };
                let room = body.width() - 44.0 - 14.0 * (shown.open.len() - 1) as f32;
                let (mut x, mut next) = (body.min.x + 22.0, 1);
                for &k in &shown.open {
                    let share = if Some(k) == shown.focus {
                        shares[0]
                    } else {
                        next = (next + 1).min(shares.len());
                        shares[next - 1]
                    };
                    let w = (room * share).round();
                    chat(x, w, k);
                    x += w + 14.0;
                }
                let mut line = row(body.max.y - 54.0);
                (line.min.x, line.max.x) = (body.min.x + 252.0, body.max.x - if self.finding { field_width(body) + 38.0 } else { 152.0 });
                self.row(shown, &shown.open, group, line, (74.0, 40.0), &mut lag);
            }
        }
        if snap {
            self.blobs.iter_mut().for_each(Blob::snap);
        }
    }

    /// Whoever is in the way of these round things steps aside, but not beyond
    /// `room`. `who` stays.
    pub fn give_way(&mut self, who: usize, to: &[Vec2], size: f32, room: Rect) {
        for _ in 0..4 {
            for (_, b) in self.blobs.iter_mut().enumerate().filter(|(k, b)| *k != who && b.hs.goal > 1.0) {
                for c in to {
                    let (from, half) = (vec2(b.hx.goal, b.hy.goal) - *c, b.hs.goal * 0.5);
                    // The name below it needs room, too.
                    let need = half + size * 0.5 + if from.y < 0.0 { 30.0 } else { 10.0 };
                    let far = from.length().max(0.1);
                    if far < need {
                        let p = *c + from * (need / far);
                        let p = vec2(p.x.clamp(room.min.x + half, (room.max.x - half).max(room.min.x + half)), super::side::within(p.y, room.min.y + half, room.max.y - half));
                        for (v, goal) in [(&mut b.hx, p.x), (&mut b.hy, p.y), (&mut b.cx, p.x), (&mut b.cy, p.y)] {
                            v.to(goal, 0.0);
                        }
                    }
                }
            }
        }
    }
    /// Where a drop is going, and how large it will be.
    pub fn goal(&self, k: usize) -> (Vec2, f32) {
        let b = &self.blobs[k];
        (vec2(b.hx.goal, b.hy.goal), b.hs.goal)
    }

    /// Everybody goes to the edge that is nearest from their place, and is
    /// gone there.
    fn arrange_apart(&mut self, body: Rect, snap: bool) {
        self.wide.fill(0.0);
        let mid = body.center();
        for (n, b) in self.blobs.iter_mut().enumerate() {
            let from = HOME.get(self.slot[n]).map_or(b.head(), |[x, y, _]| body.min + vec2(x * body.width() / DESIGN.x, y * body.height() / DESIGN.y));
            let d = from - mid;
            // As far as the edge is in this direction.
            let far = (body.width() * 0.5 / d.x.abs().max(1.0)).min(body.height() * 0.5 / d.y.abs().max(1.0));
            b.drop_to(mid + d * far, 0.0, false, (self.slot[n].min(PLACES) as f32) * 0.008);
            if snap {
                b.snap();
            }
        }
    }

    pub(super) fn move_floating(&mut self, chats: Vec<(usize, Rect)>, held: Option<usize>, snap: bool) {
        let Some(side) = &mut self.side else { return };
        side.chats = chats;
        side.held = held;
        for &(k, r) in &side.chats {
            let b = &mut self.blobs[k];
            b.chat_to(r, 0.0);
            b.held = held == Some(k);
            if snap { b.snap(); }
        }
    }

    fn arrange_side(&mut self, shown: &Shown, group: &[bool], snap: bool) {
        let Some(side) = self.side.take() else { return };
        self.wide.fill(0.0);
        let closing = (0..self.blobs.len()).any(|k| self.blobs[k].open.goal == 1.0 && !shown.open.contains(&k));
        let first = if closing { FIRST } else { 0.0 };
        for &(k, r) in &side.chats {
            self.blobs[k].chat_to(r, if side.held == Some(k) { 0.0 } else { first });
            self.blobs[k].held = side.held == Some(k);
            self.wide[k] = side.width;
        }
        for &(k, p) in &side.tucked {
            self.blobs[k].drop_to(p, side.tucked_size, false, 0.0);
        }
        let busy = |k: usize| shown.open.contains(&k) || side.tucked.iter().any(|t| t.0 == k);
        let mut rest: Vec<usize> = (0..self.blobs.len()).filter(|k| !busy(*k)).collect();
        let fits = |k: usize| self.found.as_ref().map_or(!self.hidden[k], |f| f[k]);
        rest.sort_by_key(|k| (!fits(*k), self.slot[*k]));
        for (n, &k) in rest.iter().enumerate() {
            match side.cells.get(n).filter(|_| fits(k)) {
                Some(p) => self.blobs[k].drop_to(*p, side.face * if group[k] { 1.06 } else { 1.0 }, true, first + n as f32 * 0.012),
                None => self.blobs[k].drop_to(side.drop, 0.0, false, 0.0),
            }
        }
        if snap {
            self.blobs.iter_mut().for_each(Blob::snap);
        }
        self.side = Some(side);
    }

    /// Everything is somewhere else on the screen, but nothing moves.
    pub fn shift(&mut self, by: Vec2) {
        self.blobs.iter_mut().for_each(|b| b.shift(by));
        if let Some(p) = &mut self.drain {
            *p += by;
        }
    }

    /// The other drops in one line, smaller from left to right. When there is
    /// no room for all of them they get smaller, and the last ones go.
    fn row(&mut self, shown: &Shown, without: &[usize], group: &[bool], line: Rect, sizes: (f32, f32), lag: &mut dyn FnMut(usize) -> f32) {
        let mut who: Vec<usize> = (0..self.blobs.len()).filter(|k| !without.contains(k)).collect();
        let slot = &self.slot;
        let fits = |k: usize| match &self.found {
            Some(f) => f[k],
            None => (slot[k] < PLACES && !self.hidden[k]) || shown.open.contains(&k),
        };
        who.sort_by_key(|k| (!fits(*k), !shown.open.contains(k), self.slot[*k]));
        let most = who.iter().filter(|k| fits(**k)).count();
        let of = |n: usize, k: usize| ((sizes.0 - n as f32 * 4.5).max(sizes.1), if group[k] { 20.0 } else { 14.0 });
        let need = |count: usize| who[..count].iter().enumerate().map(|(n, k)| of(n, *k).0 + of(n, *k).1).sum::<f32>();
        let mut count = most;
        while count > 1 && need(count) * 0.72 > line.width() {
            count -= 1;
        }
        let f = (line.width() / need(count).max(1.0)).min(1.0);
        let mut x = line.min.x;
        for (n, &k) in who.iter().enumerate() {
            if n >= count {
                self.blobs[k].drop_to(vec2(line.max.x, line.min.y), 0.0, false, 0.0);
                continue;
            }
            let (s, gap) = of(n, k);
            let big = if group[k] { 1.08 } else { 1.0 };
            self.blobs[k].drop_to(vec2(x + s * f * 0.5, line.min.y), s * f * big, false, lag(k));
            x += (s + gap) * f;
        }
    }

    /// Moves everything on by `dt` seconds. Returns whether it still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        let mut moving = false;
        for b in &mut self.blobs {
            moving |= b.step(dt);
            // A closed chat is inside its drop and goes where that goes.
            if b.open.goal == 0.0 && !b.gather {
                let f = ((1.0 - b.opened()).powi(6) * dt * 60.0).min(1.0);
                b.cx.spring.value += (b.hx.now() - b.cx.now()) * f;
                b.cy.spring.value += (b.hy.now() - b.cy.now()) * f;
            }
        }
        moving
    }

    /// While a drop is dragged it follows the mouse.
    pub fn drag(&mut self, k: usize, to: Vec2) {
        let b = &mut self.blobs[k];
        b.held = true;
        b.hx.to(to.x, 0.0);
        b.hy.to(to.y, 0.0);
        if b.open.goal == 0.0 {
            b.cx.to(to.x, 0.0);
            b.cy.to(to.y, 0.0);
            b.name.to(0.0, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group() -> Vec<bool> {
        (0..13).map(|k| k == 1 || k == 7).collect()
    }
    fn body(w: f32, h: f32) -> Rect {
        rect(22.0, 22.0, w - 44.0, h - 44.0)
    }
    const WINDOWS: [(f32, f32); 4] = [(900.0, 600.0), (1240.0, 820.0), (1920.0, 1040.0), (2560.0, 1400.0)];

    /// Everything that shows stays on the sheet, and drops do not lie on each
    /// other or on a chat, in every window and with every number of chats.
    #[test]
    fn everything_has_its_own_place() {
        let shown = |open: &[usize], full| Shown { open: open.to_vec(), focus: open.first().copied(), full };
        for (w, h) in WINDOWS {
            let b = body(w, h);
            for s in [shown(&[], None), shown(&[0], None), shown(&[5], None), shown(&[0, 1], None), shown(&[0, 1, 2], None), shown(&[0, 1, 2], Some(1))] {
                let mut f = Flow::new(13);
                f.arrange(&s, b, &group(), true);
                let drops: Vec<(usize, Vec2, f32)> =
                    (0..13).filter(|k| f.wide[*k] == 0.0 && f.blobs[*k].size() > 1.0).map(|k| (k, f.blobs[k].head(), f.blobs[k].size() * 0.5)).collect();
                for &(k, p, r) in &drops {
                    assert!(b.expand(1.0).contains(p - Vec2::splat(r)) && b.expand(1.0).contains(p + Vec2::splat(r)), "{k} leaves {w}x{h} in {s:?}");
                    for &(o, q, t) in &drops {
                        assert!(k == o || (p - q).length() > (r + t) * 0.96, "{k} and {o} touch at {w}x{h} in {s:?}");
                    }
                    for c in (0..13).filter(|c| f.wide[*c] > 0.0) {
                        let card = f.blobs[c].card();
                        let near = vec2(p.x.clamp(card.min.x, card.max.x), p.y.clamp(card.min.y, card.max.y));
                        assert!((near - p).length() > r - 1.0, "{k} lies on chat {c} at {w}x{h} in {s:?}");
                    }
                }
                for c in (0..13).filter(|c| f.wide[*c] > 0.0) {
                    let card = f.blobs[c].card();
                    assert!(b.contains(card.min) && b.contains(card.max));
                }
            }
        }
    }

    #[test]
    fn at_most_three_are_open() {
        let mut s = Shown::default();
        for k in 0..4 {
            s.open(k, 3);
        }
        // 2 was being used when 3 came, so the oldest one went.
        assert_eq!((s.open.clone(), s.focus), (vec![1, 2, 3], Some(3)));
        s.toggle_full(2);
        s.close(2);
        assert_eq!((s.open.clone(), s.focus, s.full), (vec![1, 3], Some(1), None));
    }

    /// The glass of a closing chat starts in the first frame, whatever its
    /// place in the line, before any other drop, and shrinks towards its drop.
    #[test]
    fn closing_answers_at_once() {
        let b = body(1240.0, 820.0);
        for k in 0..13 {
            let mut f = Flow::new(13);
            let mut s = Shown::default();
            s.open(k, 3);
            f.arrange(&s, b, &group(), true);
            let (wide, others) = (f.blobs[k].w.now(), f.blobs.clone());
            s.close(k);
            f.arrange(&s, b, &group(), false);
            f.step(1.0 / 60.0);
            assert!(f.blobs[k].w.now() < wide - 5.0, "{k} waits");
            assert!((0..13).all(|o| o == k || f.blobs[o].head() == others[o].head()), "another one is before {k}");
            for _ in 0..11 {
                f.step(1.0 / 60.0);
            }
            // After a fifth of a second it is nearly in its drop.
            assert!(f.blobs[k].w.now() < wide * 0.2, "{k}: {} of {wide}", f.blobs[k].w.now());
            let mut frames = 0;
            while f.step(1.0 / 60.0) {
                frames += 1;
                assert!(frames < 150);
            }
            assert!((f.blobs[k].card().center() - f.blobs[k].head()).length() < 0.5);
        }
    }

    /// However many are found, they stand on the sheet next to each other.
    #[test]
    fn found_people_have_room() {
        for (w, h) in WINDOWS {
            let b = body(w, h);
            for count in 1..=MOST_FOUND {
                let all: Vec<_> = (0..count).map(|n| middle(b, n, count)).collect();
                for (n, (p, s)) in all.iter().enumerate() {
                    assert!(*s > 50.0, "{s} for {count} at {w}x{h}");
                    assert!(b.contains(*p - Vec2::splat(s * 0.5)) && p.y + s * 0.5 + 24.0 < b.max.y - 76.0, "{n} of {count} at {w}x{h}");
                    assert!(all.iter().skip(n + 1).all(|(o, t)| (*p - *o).length() > (s + t) * 0.5 + 8.0));
                }
            }
        }
    }

    /// Who writes gets the first place, only three move, nobody is lost.
    #[test]
    fn coming_forward_moves_three() {
        let mut f = Flow::new(13);
        let mut said = vec![0; 13];
        for (n, k) in [9, 9, 2, 12, 0, 7, 1].into_iter().enumerate() {
            let before = f.slot.clone();
            said[k] = n + 1;
            f.bring_forward(k, &said);
            assert_eq!(f.slot[k], 0);
            assert!(f.slot.iter().zip(&before).filter(|(a, b)| a != b).count() <= 3);
            let mut all = f.slot.clone();
            all.sort();
            assert_eq!(all, (0..13).collect::<Vec<_>>());
        }
    }

    /// With hundreds of chats only some have places, nobody shares one, and
    /// who writes or is opened gets one.
    #[test]
    fn hundreds_of_chats() {
        let b = body(1240.0, 820.0);
        let mut f = Flow::new(3);
        f.grow(300);
        let group = vec![false; 300];
        let seen = |f: &Flow| (0..300).filter(|k| f.blobs[*k].size() > 1.0).count();
        f.arrange(&Shown::default(), b, &group, true);
        assert_eq!(seen(&f), PLACES);
        let said = vec![0; 300];
        assert!(f.bring_forward(250, &said));
        assert_eq!(f.slot[250], 0);
        f.make_visible(299, &[]);
        assert_eq!(f.slot[299], PLACES - 1);
        f.arrange(&Shown::default(), b, &group, true);
        assert_eq!(seen(&f), PLACES);
        let mut all = f.slot.clone();
        all.sort();
        assert_eq!(all, (0..300).collect::<Vec<_>>());
        let mut s = Shown::default();
        s.open(299, 3);
        s.open(1, 3);
        f.arrange(&s, b, &group, true);
        assert!(seen(&f) <= PLACES + 2);
        f.drain = Some(vec2(900.0, 40.0));
        f.arrange(&s, b, &group, false);
        for _ in 0..90 {
            f.step(1.0 / 60.0);
        }
        assert_eq!(seen(&f), 0);
    }

    /// Beside a chat everybody has a place, and hardly anybody has to go
    /// from one side to the other.
    #[test]
    fn nobody_crosses_the_chat() {
        for open in 0..13 {
            let p = beside(open);
            let mut all = p.to_vec();
            all.sort();
            assert_eq!(all, (0..13).collect::<Vec<_>>());
            let across = (0..13).filter(|s| *s != open && (HOME[*s][0] < 600.0) != (BESIDE[p[*s]][0] < 600.0)).count();
            assert!(across <= 1, "{across} cross for {open}");
        }
    }

    /// Sent somewhere else in the middle of its way, nothing stands still for
    /// a moment, whatever its place in the line.
    #[test]
    fn nothing_stops_when_it_is_sent_elsewhere() {
        let b = body(1240.0, 820.0);
        let mut f = Flow::new(13);
        let mut s = Shown::default();
        f.arrange(&s, b, &group(), true);
        s.open(0, 3);
        f.arrange(&s, b, &group(), false);
        (0..14).for_each(|_| _ = f.step(1.0 / 60.0));
        let fast: Vec<usize> = (0..13).filter(|k| f.blobs[*k].speed().length() > 300.0).collect();
        assert!(fast.len() > 3);
        s.open(5, 3);
        f.arrange(&s, b, &group(), false);
        let before = f.blobs.clone();
        f.step(1.0 / 60.0);
        assert!(fast.iter().all(|k| (f.blobs[*k].head() - before[*k].head()).length() > 1.0));
    }

    /// The bounce that was chosen: it passes its place by a little, and
    /// everything rests after about a second.
    #[test]
    fn opening_settles() {
        let b = body(1240.0, 820.0);
        let mut f = Flow::new(13);
        let mut s = Shown::default();
        f.arrange(&s, b, &group(), true);
        s.open(0, 3);
        f.arrange(&s, b, &group(), false);
        let (mut frames, mut widest) = (0, 0.0f32);
        while f.step(1.0 / 60.0) {
            frames += 1;
            widest = widest.max(f.blobs[0].w.now());
            assert!(frames < 150);
        }
        let goal = f.blobs[0].w.goal;
        assert!(widest > goal * 1.005 && widest < goal * 1.08, "{widest} of {goal}");
        assert!(frames > 30);
    }
}
