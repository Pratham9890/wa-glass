//! The glass: drops, open chats and bars in one piece, so they merge where
//! they come close. And the faces, names and numbers on the drops.

use glass_kit::prelude::*;

use super::people::{INK, MILK};
use super::talk::Face;
use super::sheets::Page;
use super::{Pools, flow, tap};
use crate::model::{Login, is_chat};

pub const DARK: Color = Color::rgb(0.05, 0.085, 0.10);

/// The three people of a group drop: the middle of each in sizes of the drop.
const THREE: [Vec2; 3] = [vec2(-0.27, -0.23), vec2(0.25, -0.19), vec2(-0.05, 0.25)];
const THIRD: f32 = 0.26;

/// One of the small drops a group is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Photo,
    Person(usize),
    /// How many more are in it.
    More,
}

/// The drops of a group that is `s` large: what each one shows, the middle of
/// it seen from the middle of all, how large its glass is from the middle,
/// and how wide what lies in it. `one` is how far they have become one drop,
/// as they do in an open chat.
///
/// A picture has the last three people and the number of the others along its
/// lower edge. Where they would be too small to know anybody, only the number
/// is left, and then only the picture.
fn cluster(photo: bool, (people, more): (usize, usize), s: f32, one: f32) -> Vec<(What, Vec2, f32, f32)> {
    let mut out = Vec::with_capacity(5);
    let count = if more > 0 { smoothstep(60.0, 70.0, s) * (1.0 - one) } else { 0.0 };
    if !photo {
        // In the one drop of an open chat they stay clear of its edge.
        let inner = s * lerp(1.0, 0.79, one);
        out.extend(THREE.iter().enumerate().map(|(n, o)| (What::Person(n), *o * inner, lerp(THIRD, 0.5, one) * s, inner * 0.43)));
        out.push((What::More, vec2(0.33, 0.28) * s, 0.145 * s * count, 0.25 * s * count));
    } else {
        let wide = if people > 0 { smoothstep(84.0, 96.0, s) * (1.0 - one) } else { 0.0 };
        // Without the people the number counts them too, so it is there even if
        // nobody else is in the group.
        let count = if more > 0 { count } else if people > 0 { smoothstep(60.0, 70.0, s) * (1.0 - one) * (1.0 - wide) } else { 0.0 };
        let blend = |alone: f32, number: f32, all: f32| lerp(lerp(alone, number, count), all, wide) * s;
        let mid = vec2(blend(0.0, -0.05, 0.0), blend(0.0, -0.05, -0.127));
        out.push((What::Photo, mid, blend(0.5, 0.43, 0.373), blend(0.906, 0.78, 0.667)));
        let n = people + (more > 0) as usize;
        let place = |k: usize| {
            let a = (90.0 + 38.0 * ((n as f32 - 1.0) * 0.5 - k as f32)).to_radians();
            vec2(0.0, -0.127 * s) + vec2(a.cos(), a.sin()) * (0.467 * s)
        };
        // They come out from behind the picture.
        out.extend((0..people).map(|k| (What::Person(k), mid + (place(k) - mid) * wide, 0.16 * s * wide, 0.25 * s * wide)));
        let beside = vec2(0.33, 0.32) * s;
        out.push((What::More, beside + (place(people) - beside) * wide, 0.16 * s * count, 0.25 * s * count));
    }
    out.retain(|d| d.2 > 1.0);
    out
}

fn circle(at: Vec2, r: f32) -> GlassShape {
    GlassShape::new(Rect::from_center_size(at, Vec2::splat(r * 2.0)), Corner::Circular(r))
}

impl Pools {
    /// How large a drop is drawn: more under the mouse, and when it swells.
    fn size(&self, k: usize) -> f32 {
        let b = &self.flow.blobs[k];
        b.size() * (1.0 + 0.05 * self.near[k]) * lerp(self.swell[k], 1.0, b.opened())
    }

    pub(super) fn glass(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize) {
        let mut shapes: Vec<GlassShape> = Vec::with_capacity(48);
        for (k, b) in self.flow.blobs.iter().enumerate() {
            let chat = &self.chats[k];
            let u = b.opened();
            let s = self.size(k);
            if s < 1.0 && u < 0.01 {
                continue;
            }
            let lit = ctx.animate_bool(Id::new(("lit", k)), chat.row.unread > 0 || chat.row.marked, Tuning::new(0.5, 1.0)).clamp(0.0, 1.0);
            self.lit[k] = lit;
            // A drop has the color of its person, brighter with something new,
            // and gets dark as it opens so its text can be read.
            let own = if chat.group() { 0.0 } else { lerp(0.2, 0.8, lit) * (1.0 - u) };
            let tint = chat.color().lerp(DARK, u).alpha(1.0 - (1.0 - own) * (1.0 - 0.68 * u));
            let tint = (tint.a > 0.004).then_some(tint);
            let mut family = 0;
            let mut add = |shape: GlassShape, join: f32| {
                shapes.push(shape.tint(tint).join(if family == 0 { 0.0 } else { join.max(0.01) }));
                family += 1;
            };
            if s > 2.0 {
                let one = smoothstep(0.1, 0.6, u);
                if chat.group() && one < 1.0 {
                    // Three small drops become one as the chat opens.
                    for (what, o, r, _) in cluster(chat.photo.is_some(), chat.crowd(), s, one) {
                        // Those with a letter lie apart in it, their glass does not.
                        let o = if what == What::Photo { o } else { o * (1.0 - one) };
                        add(circle(b.head() + o, r), if chat.photo.is_some() { 0.06 * s } else { 0.16 * s });
                    }
                } else {
                    add(circle(b.head(), s * 0.5), 0.0);
                    if self.side.tucked.contains_key(&k) && u < 0.01 {
                        add(glass_kit::shell::rim(ctx.screen, b.head(), s), glass_kit::shell::RIM);
                    }
                    // What goes fast draws a little water after it.
                    let speed = b.speed();
                    let fast = speed.length();
                    let long = smoothstep(260.0, 1500.0, fast) * (1.0 - u);
                    if long > 0.02 && s > 24.0 {
                        let back = speed * (1.0 / fast) * (s * 0.42 * long);
                        add(circle(b.head() - back, s * lerp(0.48, 0.34, long)), 0.22 * s);
                    }
                }
            }
            // Call and video call grow out of whom the mouse is at.
            let bead = self.calls_at.get(&k).map_or(0.0, |b| b.0.value);
            if bead > 0.01 && u < 0.01 {
                let (at, size) = self.beads(k);
                for c in at {
                    add(circle(c, size * 0.5 * bead.min(1.1)), 0.66 * size);
                }
            }
            let card = b.card();
            let least = card.width().min(card.height());
            if u > 0.01 && least > 4.0 {
                let corner = lerp(least * 0.5, b.r.now().clamp(2.0, least * 0.5), smoothstep(0.05, 0.5, u));
                let far = (b.head() - card.min - vec2(flow::INSET, 0.0)).length();
                let seat = (1.0 - smoothstep(3.0, 46.0, far)) * smoothstep(0.5, 0.95, u);
                for (shape, melt) in super::panel::seated(b.head(), s.max(4.0), card, corner, 4.0 + 42.0 * u, seat) {
                    add(shape, melt);
                }
            }
        }
        // Share the very same glass as the cards. Use the spring positions,
        // not the pointer, so the neck stays attached while they catch up.
        if shell.side() {
            for &(a, b) in &self.side.joined {
                let (mut left, mut right) = (self.flow.blobs[a].card(), self.flow.blobs[b].card());
                if left.min.x > right.min.x { std::mem::swap(&mut left, &mut right); }
                let gap = right.min.x - left.max.x;
                let offset = (left.center().y - right.center().y).abs();
                if gap <= 0.0 || gap >= 96.0 || offset >= 80.0 { continue; }
                let pull = smoothstep(12.0, 96.0, gap.max(offset));
                let y = (left.center().y + right.center().y) * 0.5;
                let tint = Some(DARK.alpha(0.68));
                let half = lerp(39.0, 2.0, pull);
                let neck = rect(left.max.x - 12.0, y - half, gap + 24.0, 2.0 * half);
                shapes.push(GlassShape::new(neck, Corner::Capsule).tint(tint));
                for x in [left.max.x - 8.0, right.min.x + 8.0] {
                    shapes.push(circle(vec2(x, y), half * 0.65 + 12.0).tint(tint));
                }
            }
        }
        // The bars go away while one chat fills the window.
        let t = self.bars.value;
        if t > 0.05 {
            let [tabs, plus, _] = flow::bars(shell.sheet_at);
            // The plus makes room for the search field.
            let free = (1.0 - 2.0 * self.find.wide.value).clamp(0.0, 1.0) * (1.0 - self.board.t.value).clamp(0.0, 1.0);
            for (r, tint, t) in [(tabs, DARK.alpha(0.3), t), (plus, MILK.alpha(0.88), t * free)] {
                if t < 0.05 {
                    continue;
                }
                let r = r.scale_from_center(t, t);
                shapes.push(GlassShape::new(r, Corner::Capsule).tint(Some(tint)));
            }
        }
        let mut m = shell.tune.control();
        m.blur += 2.2;
        let mut g = Glass::group(shapes, m).fuse(17.0);
        g.each = true;
        ctx.prepare_glass(Id::new("water glass"), &mut g, false);
        let area = shell.area(ctx);
        ctx.painter(layer, area).glass(&g);
    }

    /// The faces on a drop, its name and the number of new messages.
    pub(super) fn face(&mut self, ctx: &mut Context, layer: usize, k: usize) {
        if self.chats[k].row.unread > 0 {
            self.count[k] = self.chats[k].row.unread;
        } else if self.chats[k].row.marked {
            self.count[k] = 0;
        }
        let (b, chat, seen) = (&self.flow.blobs[k], &self.chats[k], self.veil[k].clamp(0.0, 1.0));
        let s = self.size(k);
        let at = b.head();
        // In the row of a full chat, the others that are open have a ring.
        let held = self.shown.open.contains(&k) && self.flow.wide[k] == 0.0 && !self.calls_on();
        let ring = ctx.animate_bool(Id::new(("ring", k)), held, Tuning::SMOOTH);
        let one = |ctx: &mut Context, f: &Face, at: Vec2, size: f32| {
            let r = Rect::from_center_size(at, Vec2::splat(size));
            if let Some(i) = f.image {
                ctx.painter(layer, Rect::EVERYTHING).image(r, Corner::Circular(size * 0.5), i, rect(0.0, 0.0, 1.0, 1.0), Color::white(seen));
            } else {
                // The letter is laid out at one size and scaled, so growing
                // drops do not lay out text in every frame.
                let l = ctx.text.layout(&f.letter, &TextStyle::new(40.0).weight(Weight::Semibold));
                let mut p = ctx.painter(layer, Rect::EVERYTHING);
                p.opacity = seen;
                if chat.group() {
                    p.fill(r, Corner::Circular(size * 0.5), f.color);
                }
                let lit = if chat.group() { 1.0 } else { self.lit[k] * (1.0 - 2.0 * b.opened()).max(0.0) };
                let ink = Color::WHITE.lerp(INK, lit);
                p.text_centered(r, &l, ink, size * 0.42 / 40.0);
            }
        };
        if chat.group() {
            let crowd = chat.crowd();
            let drops = cluster(chat.photo.is_some(), crowd, s, smoothstep(0.1, 0.6, b.opened()));
            // Everybody who is not seen on it.
            let faces = drops.iter().any(|d| matches!(d.0, What::Person(_)));
            let rest = crowd.1 + if faces { 0 } else { crowd.0 };
            for (what, o, _, size) in drops.into_iter().rev() {
                match what {
                    What::Photo => one(ctx, &Face { letter: String::new(), color: DARK, image: chat.photo }, at + o, size),
                    What::Person(n) => {
                        if let Some(f) = chat.faces.get(n) {
                            one(ctx, f, at + o, size);
                        }
                    }
                    What::More => {
                        let says = format!("+{rest}");
                        let l = ctx.text.layout(&says, &TextStyle::new(40.0).weight(Weight::Semibold));
                        let r = Rect::from_center_size(at + o, Vec2::splat(size));
                        let mut p = ctx.painter(layer, Rect::EVERYTHING);
                        p.opacity = seen;
                        p.fill(r, Corner::Capsule, DARK.alpha(0.45));
                        p.text_centered(r, &l, Color::WHITE, (size * 0.84 / l.size.x.max(1.0)).min(size * 0.52 / 40.0));
                    }
                }
            }
        } else {
            if let Some(f) = chat.faces.first() {
                one(ctx, f, at, s * 0.906);
            }
        }
        let mut p = ctx.painter(layer, Rect::EVERYTHING);
        p.opacity = seen;
        if ring > 0.01 {
            p.stroke(Rect::from_center_size(at, Vec2::splat(s + 1.0)), Corner::Circular(s * 0.5), 2.5, MILK.alpha(ring));
        }
        // While somebody hurries past others, names would only be in the way.
        let name = b.name.now().clamp(0.0, 1.0) * seen * (1.0 - smoothstep(130.0, 520.0, b.speed().length()));
        if name > 0.01 {
            let l = ctx.text.layout(&chat.short, &TextStyle::new(13.5).weight(Weight::Semibold));
            let y = at.y + b.size() * 0.5 + if chat.group() { 0.0 } else { 6.0 };
            let r = Rect::from_min_size(vec2(at.x - l.size.x * 0.5, y), l.size);
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            // Whatever is behind the window, the name can be read.
            p.shadow(r.expand2(vec2(3.0, -2.0)), Corner::Capsule, 7.0, Color::black(0.42 * name));
            p.text(r.min, &l, Color::white(name));
        }
        // On the page with the calls: what the last one with them was.
        let bead = self.calls_at.get(&k).map_or(0.0, |b| b.0.value.clamp(0.0, 1.0));
        if bead > 0.02 && let Some((says, missed)) = self.last_call(k) {
            let l = ctx.text.layout(&says, &TextStyle::new(12.5));
            let y = at.y + b.size() * 0.5 + if chat.group() { 19.0 } else { 25.0 };
            let r = Rect::from_min_size(vec2(at.x - l.size.x * 0.5, y), l.size);
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            p.shadow(r.expand2(vec2(3.0, -2.0)), Corner::Capsule, 7.0, Color::black(0.5 * bead * name));
            p.text(r.min, &l, if missed { super::calls::RED } else { Color::white(0.86) }.fade(bead * name));
        }
        // It is muted: a crossed out bell at its edge.
        let quiet = ctx.animate_bool(Id::new(("quiet", k)), chat.row.muted > super::talk::now() && b.size() > 34.0, Tuning::SMOOTH) * (1.0 - b.opened());
        if quiet > 0.02 {
            // In a group the number of people is there.
            let c = at + if chat.group() { vec2(-0.29, -0.37) } else { vec2(0.33, 0.33) } * s;
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            p.opacity = seen * quiet;
            p.fill(Rect::from_center_size(c, Vec2::splat(24.0 * quiet)), Corner::Capsule, MILK);
            p.icon(c, 15.0 * quiet, Icon::BellOff, INK);
        }
        let pop = ctx.animate_bool(Id::new(("new", k)), (chat.row.unread > 0 || chat.row.marked) && b.size() > 30.0, Tuning::PRESS).max(0.0);
        if pop > 0.02 {
            let (id, style) = (Id::new(("new", k)), TextStyle::new(12.0).weight(Weight::Semibold));
            let says = if self.count[k] == 0 { "•".to_string() } else { self.count[k].to_string() };
            // It gets wider for a longer number, and gives a little hop.
            let want = (ctx.text.layout(&says, &style).size.x + 12.0).max(20.0);
            let wide = ctx.animate(id.with("wide"), want, Tuning::PRESS).max(20.0);
            let hop = 1.0 + 0.16 * (std::f32::consts::PI * super::trade::turned(ctx, id.with("hop"), &says)).sin();
            // In the right edge of the screen only its left half is seen.
            let side = if at.x + s * 0.5 > ctx.screen.max.x { -1.0 } else { 1.0 };
            let c = at + vec2((s * 0.24 + 10.0) * side, 10.0 - s * 0.5);
            let r = Rect::from_center_size(c, vec2(wide, 20.0) * pop * hop);
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            p.opacity = seen;
            p.fill(r, Corner::Capsule, MILK);
            super::trade::count(ctx, layer, id, r, &says, &style, INK.fade(seen), pop);
        }
    }

    pub(super) fn bars(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize) {
        let on = self.shown.full.is_none();
        let t = self.bars.value;
        if t < 0.3 {
            return;
        }
        let [tabs, plus, _] = flow::bars(shell.sheet_at);
        let field = flow::search_field(shell.sheet_at, self.find.wide.value.max(0.0));
        // The page with the status has other buttons there.
        let free = (1.0 - self.board.t.value).clamp(0.0, 1.0);
        if free > 0.05 {
            self.find_bar(ctx, shell, layer, field, t.min(1.0) * free);
        }
        let mut ui = Ui::new(ctx, layer, Id::new("bar buttons"), shell.sheet_at);
        ui.opacity = ((t - 0.5) * 2.0).clamp(0.0, 1.0);
        ui.enabled = on;
        let clear = Color::TRANSPARENT;
        let y = tabs.center().y;
        let items = [(Icon::Chat, "Chats"), (Icon::Ring, "Updates"), (Icon::Phone, "Calls")];
        let calls = self.calls_on();
        for (n, (icon, name)) in items.into_iter().enumerate() {
            let at = vec2(tabs.min.x + 75.0 + 46.0 * n as f32, y);
            let here = match n {
                1 => self.board.on || self.sheets.left.shows(&Page::Updates),
                2 => self.sheets.left.shows(&Page::Calls),
                _ => !self.board.on && !self.sheets.left.shows(&Page::Updates) && !self.sheets.left.shows(&Page::Calls),
            };
            let plate = Color::white(0.2 * ui.ctx.animate_bool(Id::new(("here", n)), here, Tuning::SNAP));
            if tap(&mut ui, Id::new(name), at, 38.0, icon, name, plate, Color::WHITE) && on {
                match n {
                    0 => {
                        self.sheets.left.close();
                        self.sheets.right.close();
                        if self.board.on {
                            self.board_close();
                        } else {
                            self.reset();
                        }
                    }
                    1 => self.page_toggle(Page::Updates, Rect::from_center_size(at, Vec2::splat(38.0))),
                    _ => self.page_toggle(Page::Calls, Rect::from_center_size(at, Vec2::splat(38.0))),
                }
            }
        }
        // Somebody posted something.
        let new = ui.ctx.animate_bool(Id::new("updates new"), self.updates_new(), Tuning::PRESS).max(0.0);
        if new > 0.02 {
            ui.painter().fill(Rect::from_center_size(vec2(tabs.min.x + 75.0 + 46.0 + 12.0, y - 12.0), Vec2::splat(8.0 * new)), Corner::Capsule, MILK);
        }
        if !self.find.on && !self.board.on && self.find.wide.value < 0.2 && tap(&mut ui, Id::new("new chat"), plus.center(), 44.0, Icon::Plus, if calls { "Call someone" } else { "New chat" }, clear, INK) && on {
            if calls {
                self.sheets.go = Some(super::sheets::Go::To(Page::Dial));
            } else {
                self.pick_open(plus, Vec::new());
            }
            ctx.request_repaint();
        }
    }

    /// Said without any glass: there is nobody yet, or chats are on their way.
    pub(super) fn quiet_words(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize) {
        let Some(a) = self.office.acc() else { return };
        let empty = self.chats.iter().all(|c| c.gone || !is_chat(&c.row.id));
        let text = match a.info.login {
            Login::Syncing(0) => Some("Loading your chats from your phone".to_string()),
            Login::Syncing(n) => Some(format!("Loading your chats from your phone, {n} %")),
            Login::Offline => Some("No connection. Trying again…".into()),
            Login::Online if empty && self.office.going.is_none() => Some("No chats yet. Press the plus to start one.".into()),
            _ => None,
        };
        let text = text.filter(|_| !self.login.panel.on && !self.pond.on && !self.board.on && self.shown.full.is_none() && !shell.side_there());
        let Some((text, seen)) = super::trade::said(ctx, Id::new("quiet words"), text) else { return };
        let l = ctx.text.layout(&text, &TextStyle::new(if empty { 15.0 } else { 12.5 }).weight(Weight::Medium));
        let b = shell.body;
        let c = if empty { b.center() } else { vec2(b.center().x, b.min.y + 20.0) };
        // From the middle to the top once the first chats are there.
        let high = ctx.animate(Id::new("quiet words").with("y"), c.y - b.min.y, Tuning::SMOOTH);
        let r = Rect::from_center_size(vec2(c.x, b.min.y + high + 8.0 * (1.0 - seen)), l.size);
        let mut p = ctx.painter(layer, Rect::EVERYTHING);
        p.opacity = seen;
        p.shadow(r.expand(4.0), Corner::Capsule, 10.0, INK.alpha(0.5));
        p.text(r.min, &l, Color::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_shows_what_it_has_room_for() {
        let what = |photo, crowd, s, one| cluster(photo, crowd, s, one).into_iter().map(|d| d.0).collect::<Vec<_>>();
        use What::*;
        assert_eq!(what(true, (3, 10), 120.0, 0.0), [Photo, Person(0), Person(1), Person(2), More]);
        assert_eq!(what(true, (3, 0), 120.0, 0.0), [Photo, Person(0), Person(1), Person(2)]);
        assert_eq!(what(true, (3, 10), 78.0, 0.0), [Photo, More]);
        assert_eq!(what(true, (3, 0), 78.0, 0.0), [Photo, More]);
        assert_eq!(what(true, (0, 0), 78.0, 0.0), [Photo]);
        assert_eq!(what(true, (3, 10), 48.0, 0.0), [Photo]);
        assert_eq!(what(true, (3, 10), 120.0, 1.0), [Photo]);
        assert_eq!(what(false, (3, 10), 120.0, 0.0), [Person(0), Person(1), Person(2), More]);
        assert_eq!(what(false, (3, 10), 48.0, 0.0), [Person(0), Person(1), Person(2)]);
        // Nobody lies on somebody else.
        let all = cluster(true, (3, 10), 120.0, 0.0);
        for (n, a) in all.iter().enumerate() {
            for b in &all[n + 1..] {
                assert!((a.1 - b.1).length() >= (a.3 + b.3) * 0.5, "{a:?} {b:?}");
            }
        }
    }
}
