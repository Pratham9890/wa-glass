//! What is inside an open chat: the name, the messages and the field to write
//! in. Text lies flat on the dark glass, your own messages on light plates.

use std::rc::Rc;

use glass_kit::prelude::*;
use glass_kit::rust_glass::paint::Feather;

use super::people::{INK, MILK};
use super::talk::{self, Chat, Line, Older};
use super::piece::Does;
use super::{Gap, Pools, clips, tap};
use crate::model::{Ask, Kind, Message, Status, is_channel};

/// From the top of the glass to the messages, and from them to its end.
const HEADER: f32 = 64.0;
const FOOTER: f32 = 72.0;
/// The message that is answered, above the text in the field.
const QUOTE: f32 = 38.0;
/// What the dots of somebody typing need.
const DOTS: f32 = 40.0;
/// What the beads take up while somebody writes.
const DROPS: Vec2 = vec2(54.0, 30.0);
/// Light on the rim of a clear body.
const RIM: f32 = 0.42;
const SOFT: Color = Color::white(0.74);
/// Lines get too long to read beyond this.
const COLUMN: f32 = 820.0;

/// One message, measured.
struct Row {
    /// From the top of the first message.
    y: f32,
    size: Vec2,
    /// The width its text is broken at.
    wrap: f32,
    own: bool,
    /// The name above it, in a group.
    named: bool,
    /// The day above it: it is the first one of that day.
    day: bool,
    /// The time below it: the next one is much later or of somebody else.
    foot: bool,
    /// How high its photo is, 0 without one.
    photo: f32,
    /// How far it is from its edge, for photos side by side.
    off: f32,
    /// It has a body of liquid. Emoji alone and bare photos have none.
    plate: bool,
    /// How wide that is. A name above it can be wider.
    wide: f32,
    /// How wide its glass is. Steps too small to be seen as steps are filled up.
    glass: f32,
    /// How high the name above it is.
    head: f32,
}

impl Row {
    /// The message without the name above it.
    fn body(&self, r: Rect) -> Rect {
        Rect::from_min_size(r.min + vec2(0.0, self.head), vec2(self.wide, r.height() - self.head))
    }

    /// How far the words are from its edges.
    fn pad(&self) -> Vec2 {
        if self.plate || self.own { PAD } else { vec2(4.0, 0.0) }
    }

    fn at(&self, list: Rect, y: f32) -> Vec2 {
        vec2(if self.own { list.max.x - 16.0 - self.size.x - self.off } else { list.min.x + 16.0 + self.off }, y)
    }
}

/// All messages of a chat, measured. Kept until something changes.
#[derive(Default)]
pub struct Measured {
    key: (u32, u32, u32, usize),
    rows: Rc<Vec<Row>>,
    photos: Rc<Vec<usize>>,
    tallest: f32,
    last_own: Option<usize>,
    total: f32,
}

/// The menu of a right click on a message.
#[derive(Clone)]
pub struct Menu {
    k: usize,
    m: Message,
    /// Where its words are.
    from: Vec2,
    on: Response,
}

/// How round a photo is, the same as the plate it may lie on.
pub const PHOTO: f32 = 16.0;
/// Room for the day above a message, and for the time below.
const DAY: f32 = 34.0;
const FOOT: f32 = 18.0;
const PAD: Vec2 = vec2(13.0, 9.0);
/// Messages closer than this run together.
const MELT: f32 = 16.0;
const BODY: f32 = 18.0;
/// The smallest step in the edge of a pour.
const STEP: f32 = 26.0;
/// Messages of one person within this many milliseconds share one time.
const RUN: i64 = 10 * 60_000;
/// Photos within this many milliseconds are an album.
const TOGETHER: i64 = 60_000;
/// The writing field gets no higher than this.
const LINES: f32 = 6.0;

impl Pools {
    pub(super) fn chat(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize, k: usize) {
        let b = self.flow.blobs[k];
        let on = self.flow.wide[k] > 0.0;
        // Floating chats follow the pointer with a spring. Distance to the
        // target is not a measure of visibility while they move or settle.
        let seen = if on {
            let opening = (b.opened() - 0.45) / 0.5;
            if shell.side() { opening } else { opening.min(1.25 - b.away() / 90.0) }
        } else {
            (b.opened() - 0.78) / 0.2
        }.clamp(0.0, 1.0);
        if seen <= 0.0 {
            return;
        }
        let card = b.card();
        let wide = self.kept[k];
        let focus = self.shown.focus == Some(k);
        let full = self.shown.full == Some(k);
        let old = ctx.ghost;
        // What closes does not react any more.
        ctx.ghost |= !on;

        let id = Id::new(("chat", k));
        // Everywhere on the glass: it is the one being used now.
        let r = ctx.interact(id, card, Rect::EVERYTHING, layer, Sense::Click);
        if r.clicked && !focus {
            self.open(ctx, shell, k);
        }

        let mut ui = Ui::new(ctx, layer, id, card);
        ui.surface = Surface::Glass { dark: 1.0 };
        ui.opacity = seen;
        ui.clip = card.shrink(1.0);

        // The picture of this chat, dark enough to read on it.
        if let Some((image, shape)) = self.walls.of(self.wall_of(k)) {
            let come = ui.ctx.animate_bool(id.with("wall"), true, Tuning::SMOOTH);
            let all = card.shrink(1.0);
            let mut p = ui.painter();
            p.image(all, (b.r.now() - 1.0).max(0.0), image, cover(shape, all), Color::white(come));
            p.fill(all, (b.r.now() - 1.0).max(0.0), Color::black(0.56 * come));
        }

        // Header. The drop itself is drawn above it later.
        // The name stays beside the drop, which may arrive later.
        let x = b.hx.now() - super::flow::INSET;
        let mid = card.min.y + 36.0;
        let (clear, white) = (Color::TRANSPARENT, Color::WHITE);
        // It stays at the edge of the glass while that moves.
        let mut right = card.max.x - 28.0;
        let name = self.chats[k].name.clone();
        if tap(&mut ui, id.with("close"), vec2(right, mid), 36.0, Icon::Close, &format!("Close {name}"), clear, white) {
            self.close(k);
        }
        let (side, step) = (shell.side(), if shell.side() { 0.0 } else { 36.0 });
        right -= step;
        let (icon, what) = if full { (Icon::Shrink, "Exit full screen") } else { (Icon::Grow, "Full screen") };
        if !side && tap(&mut ui, id.with("full"), vec2(right, mid), 36.0, icon, &format!("{what}: {name}"), clear, white) {
            self.full(ui.ctx, shell, k);
        }
        let calls = [(Icon::Video, "Video call", if side { 370.0 } else { 420.0 }), (Icon::Phone, "Call", if side { 330.0 } else { 380.0 })];
        // The sign for muted stands right behind the name.
        let muted = self.chats[k].row.muted > talk::now();
        let count = calls.iter().filter(|c| wide > c.2).count() as f32;
        let room = wide - 28.0 - 36.0 * (1.0 + count) - 22.0 - 100.0;
        let title = fit(&mut ui, &name, &TextStyle::new(16.0).weight(Weight::Semibold), room - if muted { 21.0 } else { 0.0 });
        let callable = !is_channel(&self.chats[k].row.id);
        for (icon, what, least) in calls {
            if wide > least && callable {
                right -= 36.0;
                // While the glass is still too narrow, the name goes first.
                ui.opacity = seen * ((right - 18.0 - x - 100.0 - title.size.x) / 14.0).clamp(0.0, 1.0);
                if tap(&mut ui, id.with(what), vec2(right, mid), 36.0, icon, &format!("{what} {name}"), clear, white) {
                    let who = self.chats[k].row.id.clone();
                    self.call_out(ui.ctx, shell, &who, icon == Icon::Video);
                }
            }
        }
        ui.opacity = seen;
        let about = self.chats[k].about(&self.people);
        let up = if about.is_empty() { 10.0 } else { 20.0 };
        let clock = if self.chats[k].row.timer > 0 { 16.0 } else { 0.0 };
        let about = fit(&mut ui, &about, &TextStyle::new(12.0), room - clock);
        let mut p = ui.painter();
        p.text(vec2(x + 100.0, mid - up), &title, white);
        let bell = vec2(x + 114.0 + title.size.x, mid - up + title.size.y * 0.5);
        if muted {
            p.icon(bell, 15.0, Icon::BellOff, white);
        }
        p.text(vec2(x + 100.0 + clock, mid + 3.0), &about, SOFT);
        if clock > 0.0 {
            // New messages disappear here.
            p.icon(vec2(x + 106.0, mid + if about.size.x > 0.0 { 11.0 } else { 18.0 }), 12.0, Icon::Clock, SOFT);
        }
        if muted && let Some(n) = ui.access(id.with("muted"), Role::Label, Rect::from_center_size(bell, Vec2::splat(14.0))) {
            n.label(format!("Muted {}", talk::muted_word(self.chats[k].row.muted)));
        }
        let grip = Rect { min: vec2(x + 96.0, card.min.y + 6.0), max: vec2(right - 20.0, card.min.y + 62.0) };
        let r = ui.interact(id.with("grip"), grip, Sense::Drag);
        if r.secondary_clicked {
            self.options_open(k, &r);
        }
        self.handle(ui.ctx, shell, r, k);

        // The column of messages and the field below it. They come up a
        // little as the chat opens.
        let card = if on { card.translate(vec2(0.0, 14.0 * (1.0 - smoothstep(0.0, 1.0, seen)))) } else { card };
        let more = self.tall[k].value.max(0.0) * self.line();
        let col = card.width().min(COLUMN);
        let left = card.center().x - col * 0.5;
        let top = Rect { min: vec2(left + 14.0, card.min.y + HEADER - 2.0), max: vec2(left + col - 14.0, card.max.y) };
        let pins = self.pin_bar(&mut ui, shell, top, k);
        let list = Rect { min: vec2(left, card.min.y + HEADER + pins), max: vec2(left + col, card.max.y - FOOTER - more - QUOTE * self.quotes[k].open.value.max(0.0) - self.peek_room(k)) };
        if list.height() > 20.0 {
            ui.opacity = seen * self.turn[k].value.clamp(0.0, 1.0);
            self.messages(&mut ui, shell, list, k, wide.min(COLUMN) - 32.0);
            ui.opacity = seen;
        }
        let field = Rect { min: vec2(left + 14.0, card.max.y - 60.0 - more), max: vec2(left + col - 14.0, card.max.y - 14.0) };
        self.field(&mut ui, shell, field, k, focus);
        ctx.ghost = old;
    }

    /// How high a line of a message is.
    fn line(&self) -> f32 {
        (self.size * 1.28).ceil()
    }

    pub(super) fn name_of(&self, id: &str) -> String {
        if id == self.me() { "You".into() } else { talk::name_of(id, &self.people) }
    }

    fn measured(&mut self, ui: &mut Ui, k: usize, inner: f32) -> (Rc<Vec<Row>>, f32) {
        let key = (self.chats[k].version, inner.to_bits(), self.size.to_bits(), self.chats[k].messages.len());
        if self.rows[k].key != key {
            let (rows, total) = self.measure(ui, &self.chats[k], inner);
            let photos = rows.iter().enumerate().filter_map(|(i, r)| (r.photo > 0.0).then_some(i)).collect();
            let tallest = rows.iter().map(|r| r.size.y).fold(0.0, f32::max);
            let last_own = rows.iter().rposition(|r| r.own);
            self.rows[k] = Measured { key, rows: Rc::new(rows), photos: Rc::new(photos), tallest, last_own, total };
        }
        (self.rows[k].rows.clone(), self.rows[k].total)
    }

    fn messages(&mut self, ui: &mut Ui, shell: &mut Shell, list: Rect, k: usize, inner: f32) {
        let was = self.rows[k].rows.clone();
        let (rows, total) = self.measured(ui, k, inner);

        // Something was added since the last frame: everything else starts
        // where it was and makes room.
        let count = rows.len();
        let mut dots = DOTS * self.dots[k].value.max(0.0);
        if self.counted[k].0 < count {
            let mut more = total - self.counted[k].1;
            if self.fresh.iter().any(|f| f.who == k && f.i + 1 == count && f.dots) {
                more -= dots;
                dots = 0.0;
                self.dots[k].set(0.0);
            }
            let s = &mut self.scroll[k];
            // Who reads further up is not disturbed.
            if s.0 > 4.0 {
                s.0 += more;
                s.1.value += more;
            } else {
                self.rise[k].value += more;
            }
        }
        // One of them got higher or lower: the ones above it follow.
        if let Some(upto) = self.changed[k].take()
            && self.counted[k].0 == count
            && !ui.ctx.theme.reduce_motion
        {
            // Its own body gets to its new size with them, and its new words
            // come into it.
            // Below one that came back others stand at their old numbers.
            let same = was.len() == rows.len() || was.len() == rows.len() + 1;
            let more = match (was.get(upto).filter(|_| same), rows.get(upto)) {
                (Some(a), Some(b)) if a.plate && b.plate => vec2(b.wide - a.wide, (b.size.y - b.head) - (a.size.y - a.head)),
                _ => Vec2::ZERO,
            };
            let way = Spring::new(if more == Vec2::ZERO { 1.0 } else { 0.0 });
            self.gaps.push(Gap { who: k, upto, by: Spring::new(total - self.counted[k].1), more, way });
        }
        self.counted[k] = (count, total);
        let total = total + dots;

        let most = (total + 26.0 - list.height()).max(0.0);
        // A message that was looked for comes to the middle.
        if let Some(i) = self.goal_in(k) {
            let to = (total - rows[i].y - rows[i].size.y * 0.5 - list.height() * 0.5).clamp(0.0, most);
            let s = &mut self.scroll[k];
            s.0 = to;
            // Far away ones are not scrolled past, only the last bit of it.
            s.1.value = s.1.value.clamp(to - 420.0, to + 420.0);
            ui.ctx.request_repaint();
        }
        let wheel = ui.ctx.scroll_area_axes(Id::new(("scroll", k)), list, ui.layer, false, true).y;
        let s = &mut self.scroll[k];
        s.0 = (s.0 + wheel).clamp(0.0, most);
        let shift = s.1.value + self.rise[k].value;
        // The last message is at the bottom.
        let top = list.max.y - 8.0 - total + shift;
        // The start is near: older ones are fetched before it is reached.
        if top > list.min.y - 500.0 && self.flow.wide[k] > 0.0 {
            self.want_older(k, ui.ctx.time);
        }

        let clip = ui.clip;
        ui.clip = clip.intersect(list);
        let feather = Feather { top: 20.0, bottom: 6.0, ..Default::default() };
        let mask = ui.painter().add_mask(list, 0.0, false, feather);
        let before = std::mem::replace(&mut ui.mask, mask);
        self.older_words(ui, list, k, top);
        let last = self.rows[k].last_own;
        let mut seen: Vec<(usize, Rect)> = Vec::new();
        let (mut looked, mut file) = (Vec::new(), None);
        let (mut lift, mut answer, mut menu, mut does, mut again, mut front) = (None, None, None, None, None, false);
        let live = self.shown.focus == Some(k);
        // Some are being ticked: then a click does nothing else.
        let (choosing, mut tick) = (self.choice.is_in(&self.chats[k].row.id), None);
        // Preserve offscreen return targets for the photo viewer.
        for &i in self.rows[k].photos.iter() {
            let r = self.rest(k, i, &rows[i], list, top);
            self.thumbs.insert((k, i), thumb(r, &rows[i]));
        }
        // Row starts are ordered, including side-by-side album tiles. Allow
        // for the tallest row crossing the top, and fall back during reflow.
        let (start, end) = if self.gaps.is_empty() && !self.react.rows_moving() {
            let tallest = self.rows[k].tallest;
            (rows.partition_point(|r| top + r.y + tallest + FOOT <= list.min.y),
             rows.partition_point(|r| top + r.y - DAY < list.max.y))
        } else {
            (0, count)
        };
        for (i, row) in rows.iter().enumerate().take(end).skip(start) {
            let r = self.rest(k, i, row, list, top);
            let (b, y) = (row.body(r), r.min.y);
            let near = r.max.y + FOOT > list.min.y && r.min.y - DAY < list.max.y;
            if !near {
                continue;
            }
            let m = &self.chats[k].messages[i];
            if row.day {
                let l = ui.layout_text(&Day::of_time(talk::moment(m.time)).words(), &TextStyle::new(12.0).weight(Weight::Medium));
                ui.painter().text(vec2(list.center().x - l.size.x * 0.5, y - DAY + 12.0), &l, SOFT);
            }
            let hit = r.intersect(ui.clip);
            let fresh = self.fresh.iter().find(|f| f.who == k && f.i == i);
            if fresh.is_some_and(|f| f.dots || row.own) {
                continue;
            }
            if !m.reactions.is_empty() {
                self.react.know(&m.id, &m.reactions);
            }
            let found = self.list.glow(&m.id);
            let mut lit = self.react.dip(&m.id).1.max(found);
            if found > 0.01 && row.own {
                ui.painter().stroke(b.expand(3.0), BODY + 3.0, 2.0, Color::white(0.8 * found));
            }
            seen.push((i, b));
            // A click on a message answers it.
            let id = Id::new(("message", k, &m.id));
            let quiet = m.kind == Kind::Deleted;
            if hit.is_positive() {
                let p = ui.interact(id, hit, Sense::Click);
                if live && !quiet {
                    ui.ctx.focusable(id);
                    if p.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                    }
                    let over = ui.ctx.animate_bool(id.with("over"), p.hovered, Tuning::SNAP);
                    lit += 0.6 * over;
                    if over > 0.01 && !row.plate {
                        ui.painter().fill(b.expand2(vec2(4.0, 3.0)), 14.0, Color::white(0.07 * over));
                    }
                    if ui.ctx.shows_focus(id) {
                        ui.painter().stroke(b.expand(3.0), BODY + 3.0, 2.0, Color::WHITE);
                    }
                    if p.clicked && ui.ctx.input.modifiers.command && super::chosen::can_choose(m) {
                        tick = Some(m.id.clone());
                    } else if p.clicked {
                        answer = Some((m.m.clone(), self.words(row, r)));
                    }
                }
                front |= p.clicked && !live;
                // Also on its photo, its file or a button in it, which lie above it.
                if ui.ctx.secondary_in(hit, ui.layer) {
                    front |= !live;
                    let on = Response { id: Id::new("message menu"), secondary_clicked: true, ..p };
                    menu = Some(Menu { k, m: m.m.clone(), from: self.words(row, r), on });
                }
            }
            if row.photo > 0.0 {
                let picture = self.image_of(m);
                let t = thumb(r, row);
                looked.push((m.m.clone(), ui.ctx.input.pointer.is_some_and(|p| t.contains(p))));
                let id = Id::new(("photo", k, i));
                let p = ui.interact(id, t, Sense::Click);
                ui.ctx.focusable(id);
                if let Some(n) = ui.access(id, Role::Button, t) {
                    n.label(if m.text.is_empty() { m.kind_word().to_string() } else { format!("{}: {}", m.kind_word(), m.text) });
                }
                if p.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                if p.clicked && live {
                    let here = m.kind != Kind::Video || m.media.as_ref().is_none_or(|p| p.file.is_some());
                    match picture {
                        _ if m.kind == Kind::Sticker => answer = Some((m.m.clone(), self.words(row, r))),
                        Some(_) if here => lift = Some((k, i)),
                        _ => file = Some(m.m.clone()),
                    }
                }
                front |= p.clicked && !live;
            }
            if let Some(n) = ui.access(id, if live { Role::Button } else { Role::Label }, r) {
                n.label(if m.text.is_empty() { m.brief() } else { m.text.clone() });
            }
            // One that comes from below gets clear on the way.
            let whole = ui.opacity;
            ui.opacity *= fresh.map_or(1.0, |f| smoothstep(0.1, 0.8, f.way.value));
            self.plate(ui, k, i, &rows, list, top, last, lit, 1.0);
            // A file opens, everything around it answers.
            if live && m.media.is_some() && row.photo == 0.0 && self.thing(m).is_some() {
                let t = self.thing_at(m, row, r);
                let id = Id::new(("file", &m.id));
                let p = ui.interact(id, t.intersect(ui.clip), Sense::Click);
                ui.ctx.focusable(id);
                if let Some(n) = ui.access(id, Role::Button, t) {
                    n.label(format!("Open {}{}", if m.detail.is_empty() { m.brief() } else { m.detail.clone() }, self.way_words(m)));
                }
                let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
                if p.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                if p.clicked {
                    file = Some(m.m.clone());
                }
                if over > 0.01 && !row.own {
                    ui.painter().fill(t.expand2(vec2(5.0, 4.0)), 12.0, Color::white(0.10 * over));
                }
            }
            let new = self.gaps.iter().filter(|g| g.who == k && g.upto == i).map(|g| g.way.value).fold(1.0, f32::min);
            let all = ui.opacity;
            ui.opacity *= smoothstep(0.15, 0.9, new);
            if let Some(d) = self.draw(ui, m, row, r, 1.0, live) {
                does = Some((i, d));
            }
            ui.opacity = all;
            if matches!(m.kind, Kind::Place) || matches!(m.more, crate::model::More::Link { .. }) {
                looked.push((m.m.clone(), false));
            }
            // Above the plate of your own ones.
            if row.photo > 0.0 && self.away != Some((k, i)) {
                let t = thumb(r, row);
                self.picture(ui, m, t, self.image_of(m));
                if ui.ctx.shows_focus(Id::new(("photo", k, i))) {
                    ui.painter().stroke(t, PHOTO, 2.5, Color::WHITE);
                }
            }
            if row.foot && self.under(ui, k, m, if row.own { r } else { r.translate(vec2(-row.off, 0.0)) }, last == Some(i), 1.0, live) {
                again = Some(i);
            }
            if choosing && super::chosen::can_choose(m) && self.tick(ui, m, r, list) {
                tick = Some(m.id.clone());
                front |= !live;
            }
            ui.opacity = whole;
        }
        // What people put on them, and the smile to do that.
        let mut react = None;
        for (i, r) in seen {
            let m = self.chats[k].messages[i].m.clone();
            if m.kind == Kind::Deleted || m.kind == Kind::Note {
                continue;
            }
            if choosing {
                self.marks(ui, &m, r, rows[i].plate, false);
                continue;
            }
            // Beside the bead.
            let bead = self.bead(k, i, last, r).map_or(r.min.x, |b| b.min.x.min(r.min.x));
            let smile = self.smile(ui, &m, Rect { min: vec2(bead, r.min.y), max: r.max }, list, live);
            let marks = self.marks(ui, &m, r, rows[i].plate, live).then(|| super::react::corner(r, m.own));
            if let Some(at) = smile.or(marks) {
                react = Some((m, at));
            }
        }
        let d = self.dots[k].value.clamp(0.0, 1.0);
        if d > 0.01 {
            // Three beads that part and run together again.
            let r = Rect::from_min_size(vec2(list.min.x + 16.0, list.max.y - 8.0 - 32.0 + shift + 18.0 * (1.0 - d)), DROPS);
            let now = if ui.ctx.theme.reduce_motion { 0.0 } else { (ui.ctx.time * 5.2 % std::f64::consts::TAU) as f32 };
            let beads = [-1.0f32, 0.0, 1.0].map(|n| {
                let apart = 17.5 + 3.5 * (now - 0.5).sin();
                let at = r.center() + vec2(n * apart * d, -3.0 * (now - n * 0.9).sin());
                Rect::from_center_size(at, Vec2::splat((12.5 + 1.5 * (now - n * 0.9).sin()) * (0.4 + 0.6 * d)))
            });
            let look = Liquid { rim: RIM, ..Liquid::new(BODY, 10.0, Color::white(0.34 * d)) };
            ui.painter().liquid(&beads, &look);
        }
        (ui.mask, ui.clip) = (before, clip);
        // On their way they are not held back by the edge of the list.
        for f in self.fresh.iter().filter(|f| f.who == k && f.i < rows.len()) {
            let (m, row, way) = (&self.chats[k].messages[f.i], &rows[f.i], f.way.value);
            if !row.own && !f.dots {
                continue;
            }
            let r = self.flight(f, row, list, top).0;
            let on = (way * 1.6).clamp(0.0, 1.0);
            if f.dots {
                // The beads become its body, then the words are there.
                self.plate(ui, k, f.i, &rows, list, top, last, 1.8 * (1.0 - on), 1.0);
                let whole = ui.opacity;
                ui.opacity *= smoothstep(0.35, 1.0, on);
                self.draw(ui, m, row, r, 1.0, false);
                ui.opacity = whole;
            } else {
                self.plate(ui, k, f.i, &rows, list, top, last, 0.0, on);
                self.draw(ui, m, row, r, on, false);
                if row.photo > 0.0 {
                    let whole = ui.opacity;
                    ui.opacity *= on;
                    self.picture(ui, m, thumb(r, row), self.image_of(m));
                    ui.opacity = whole;
                }
            }
            if row.foot {
                self.under(ui, k, m, r, last == Some(f.i), ((way - 0.6) * 2.5).clamp(0.0, 1.0), false);
            }
        }
        if let Some(id) = tick {
            self.choose(shell, k, &id);
            ui.ctx.request_repaint();
        } else if let Some((m, at)) = react {
            let own = m.own;
            self.react_open(m, at, own, shell.room(ui.ctx));
            ui.ctx.request_repaint();
        } else if let Some((i, d)) = does {
            self.does(ui.ctx, shell, k, i, d);
        } else if let Some(i) = again {
            self.again(shell, k, i);
        } else if let Some((m, from)) = answer.filter(|_| self.may_write(k)) {
            self.reply(k, m, from);
            ui.ctx.request_repaint();
        }
        if front {
            self.open(ui.ctx, shell, k);
        }
        if let Some(m) = file {
            self.open_file(shell, &m);
            ui.ctx.request_repaint();
        }
        for (m, over) in looked {
            self.look_at(&m, false, ui.ctx.time);
            self.clip_look(ui.ctx, &m, over);
            self.look_small(ui.ctx, &m);
        }
        if let Some(m) = menu {
            self.menu = Some(m);
            ui.ctx.request_repaint();
        }
        if let Some(p) = lift {
            self.lift(ui.ctx, shell, p);
        }
    }

    /// Where a message is that does not fly.
    fn rest(&self, k: usize, i: usize, row: &Row, list: Rect, top: f32) -> Rect {
        let dip = self.react.dip(&self.chats[k].messages[i].id).0;
        let y = top + row.y + dip + self.gaps.iter().filter(|g| g.who == k && i <= g.upto).map(|g| g.by.value).sum::<f32>();
        Rect::from_min_size(row.at(list, y), row.size)
    }

    /// Where one is that flies in from the field or grows out of the beads,
    /// and its body.
    fn flight(&self, f: &super::life::Fresh, row: &Row, list: Rect, top: f32) -> (Rect, Rect) {
        let way = f.way.value;
        // Its place once everything rests.
        let to = row.at(list, top + row.y - self.rise[f.who].value);
        let from = if f.dots { vec2(to.x, list.max.y - 8.0 - 32.0 - row.head) } else { self.field_at[f.who] - vec2(13.0, row.size.y - 19.0) };
        // It may swing up and down, but at its side it stays: there it joins the others.
        let at = vec2(from.x + (to.x - from.x) * way.min(1.0), from.y + (to.y - from.y) * way);
        let r = Rect::from_min_size(at, row.size);
        let mut b = row.body(r);
        if f.dots {
            let on = (way * 1.6).clamp(0.0, 1.0);
            b = Rect::from_min_size(b.min, DROPS + (b.size() - DROPS) * on);
        }
        (r, b)
    }

    /// The body of a message, wherever it is now.
    fn body_now(&self, k: usize, i: usize, row: &Row, list: Rect, top: f32) -> Rect {
        match self.fresh.iter().find(|f| f.who == k && f.i == i && (f.dots || row.own)) {
            Some(f) => self.flight(f, row, list, top).1,
            None => {
                let b = row.body(self.rest(k, i, row, list, top));
                let lacks = self.gaps.iter().filter(|g| g.who == k && g.upto == i).fold(Vec2::ZERO, |a, g| a + g.lacks());
                let size = vec2((b.width() - lacks.x).max(2.0 * BODY), (b.height() - lacks.y).max(2.0 * BODY.min(b.height() * 0.5)));
                let x = if row.own { b.max.x - size.x } else { b.min.x };
                Rect::from_min_size(vec2(x, b.min.y), size)
            }
        }
    }

    /// The liquid a message is made of. What one person writes in a row is one
    /// pour of glass with a stepped edge. It runs into its reactions, and into
    /// the bead that says how far it has come.
    #[allow(clippy::too_many_arguments)]
    fn plate(&self, ui: &mut Ui, k: usize, i: usize, rows: &[Row], list: Rect, top: f32, last: Option<usize>, lit: f32, seen: f32) {
        let (row, m) = (&rows[i], &self.chats[k].messages[i]);
        if !row.plate {
            return;
        }
        // How far one that comes has settled in.
        let way = |j: usize| self.fresh.iter().find(|f| f.who == k && f.i == j).map_or(1.0, |f| smoothstep(0.55, 1.0, f.way.value));
        let b = self.body_now(k, i, row, list, top);
        let more = |ui: &mut Ui, j: usize| {
            let r: &Row = &rows[j];
            ui.ctx.animate(Id::new(("glass", &self.chats[k].messages[j].id)), r.glass - r.wide, Tuning::SMOOTH).max(0.0) * way(j)
        };
        let joint = |ui: &mut Ui, j: usize| {
            let n = self.chats[k].messages.get(j)?;
            if !rows[j].plate || n.own != m.own || n.sender != m.sender {
                return None;
            }
            let o = self.body_now(k, j, &rows[j], list, top);
            let (up, low) = if j < i { (o.max.y, b.min.y) } else { (b.max.y, o.min.y) };
            // Farther from each other they let go.
            // Beside each other they are two still: a step is clean only where both stand at the same side.
            let off = if m.own { o.max.x - b.max.x } else { o.min.x - b.min.x }.abs();
            let joined = way(j).min(way(i)) * (1.0 - smoothstep(8.0, MELT, low - up)) * (1.0 - smoothstep(0.4, 4.0, off));
            (joined > 0.0).then(|| glass_kit::rust_glass::Joint { at: (up + low) * 0.5, width: o.width() + more(ui, j), joined })
        };
        let above = i.checked_sub(1).and_then(|j| joint(ui, j));
        let below = joint(ui, i + 1);
        let w = more(ui, i);
        let mut glass = b;
        if m.own { glass.min.x -= w } else { glass.max.x += w }
        let drops: Vec<Rect> = self.react.bud(&m.id, b, m.own).into_iter().chain(self.bead(k, i, last, glass)).collect();
        let look = if m.own { own_glass(self.paint_of(k), lit, seen) } else { clear(lit, seen) };
        ui.painter().pour(glass, m.own, above, below, &drops, &look);
    }

    /// How far your last message has come: a bead that leaves it when it is
    /// sent, touches it when it has arrived, and is back in it once it is read.
    fn bead(&self, k: usize, i: usize, last: Option<usize>, b: Rect) -> Option<Rect> {
        const IN: f32 = 10.0;
        let m = &self.chats[k].messages[i];
        if !m.own || m.due > 0 {
            return None;
        }
        let at = |s: Status| match s {
            Status::Waiting => -19.0,
            Status::Sent => -17.0,
            Status::Delivered => -8.0,
            Status::Read | Status::Failed => IN,
        };
        let fresh = last.and_then(|l| self.fresh.iter().find(|f| f.who == k && f.i == l)).map(|f| f.way.value);
        let x = if last == Some(i) {
            let (old, way) = &self.word[k];
            let x = lerp(at(*old), at(m.status), way.value);
            lerp(IN, x, fresh.map_or(1.0, |w| ((w - 0.55) * 2.4).clamp(0.0, 1.0)))
        } else {
            // The next one is on its way: it goes back in.
            let before = self.chats[k].messages[..last?].iter().rposition(|m| m.own);
            lerp(at(m.status), IN, (fresh.filter(|_| before == Some(i))? * 1.5).clamp(0.0, 1.0))
        };
        let up = if m.reactions.is_empty() { 18.5 } else { 25.0 };
        let y = (b.max.y - up).max(b.min.y + 11.0);
        (x < IN - 0.5).then(|| Rect::from_center_size(vec2(b.min.x + x, y), Vec2::splat(11.0)))
    }

    /// What is above the first message.
    fn older_words(&self, ui: &mut Ui, list: Rect, k: usize, top: f32) {
        let text = match self.chats[k].older {
            Older::Asked => "Loading older messages from your phone…",
            Older::Silent(_) => "Couldn't load older messages. Is your phone online?",
            _ => return,
        };
        if top > list.min.y - 30.0 {
            let l = fit(ui, text, &TextStyle::new(12.0), list.width() - 32.0);
            ui.painter().text(vec2(list.center().x - l.size.x * 0.5, top - 16.0), &l, SOFT);
        }
    }

    /// Does what was chosen in the menu of a message.
    pub(super) fn message_menu(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let Some(menu) = self.menu.clone() else { return };
        let mut items = vec![(Icon::Smile, "React"), (Icon::Answer, "Reply")];
        if is_channel(&menu.m.chat) {
            // Everybody reads, nobody answers.
            items = vec![(Icon::Smile, "React"), (Icon::Pass, "Forward"), (Icon::Check, "Select messages")];
            if !menu.m.text.is_empty() {
                items.push((Icon::Copy, "Copy"));
            }
            if menu.m.media.is_some() {
                items.push((Icon::Download, "Save"));
            }
            return self.message_menu_of(ctx, shell, menu, items);
        }
        if menu.m.kind == Kind::Deleted {
            return self.message_menu_of(ctx, shell, menu, vec![(Icon::Trash, "Delete for me")]);
        }
        if menu.m.due > 0 {
            items.clear();
            items.push((Icon::Clock, "Cancel message"));
            if !menu.m.text.is_empty() {
                items.push((Icon::Copy, "Copy"));
            }
            return self.message_menu_of(ctx, shell, menu, items);
        }
        if self.group.get(menu.k) == Some(&true) && !menu.m.own {
            items.push((Icon::User, "Reply privately"));
        }
        if super::chosen::can_pass(&menu.m) {
            items.push((Icon::Pass, "Forward"));
        }
        items.push((Icon::Check, "Select messages"));
        if self.has_readers(&menu.m) {
            items.push((Icon::Eye, "Message info"));
        }
        if self.can_edit(&menu.m) {
            items.push((Icon::Pencil, "Edit"));
        }
        if !menu.m.text.is_empty() {
            items.push((Icon::Copy, "Copy"));
        }
        if menu.m.own && menu.m.status == Status::Failed {
            items.push((Icon::Refresh, "Send again"));
        }
        items.push((Icon::Star, if menu.m.starred { "Unstar" } else { "Star" }));
        let now = talk::now();
        if menu.m.status != Status::Failed && menu.m.status != Status::Waiting || !menu.m.own {
            items.push((Icon::Pin, if menu.m.pinned > now { "Unpin" } else { "Pin for 7 days" }));
        }
        if menu.m.expires != 0 {
            items.push((Icon::Lock, if menu.m.expires < 0 { "Stop keeping" } else { "Keep in chat" }));
        }
        if menu.m.media.is_some() {
            items.push((Icon::Download, "Save"));
        }
        items.push((Icon::Trash, "Delete for me"));
        if self.can_delete(&menu.m) {
            items.push((Icon::Trash, "Delete for everyone"));
        }
        self.message_menu_of(ctx, shell, menu, items);
    }

    fn message_menu_of(&mut self, ctx: &mut Context, shell: &mut Shell, menu: Menu, items: Vec<(Icon, &'static str)>) {
        let mut act = "";
        context_menu(ctx, &menu.on, 210.0, |ui| {
            for (icon, name) in items {
                if ui.add(MenuItem::new(name).icon(icon)).clicked {
                    act = name;
                }
            }
        });
        if let Some(m) = &mut self.menu {
            m.on.secondary_clicked = false;
        }
        if act.is_empty() {
            return;
        }
        ctx.set_popup(menu.on.id.with("ctx"), false);
        match act {
            "React" => {
                let own = menu.m.own;
                self.react_open(menu.m, menu.from, own, shell.room(ctx));
            }
            "Reply" => self.reply(menu.k, menu.m, menu.from),
            "Reply privately" => {
                let k = self.chat_or_new(&menu.m.sender);
                self.open(ctx, shell, k);
                self.reply(k, menu.m, menu.from);
            }
            "Forward" => self.pick_open(Rect::from_center_size(menu.from, Vec2::splat(40.0)), vec![menu.m]),
            "Select messages" => self.choose(shell, menu.k, &menu.m.id),
            "Message info" => self.readers_open(&menu.m, menu.from),
            "Copy" => {
                ctx.copy_text(menu.m.text);
                shell.say("Copied");
            }
            "Edit" => self.edit_start(menu.k, menu.m, menu.from),
            "Cancel message" => self.not_later(menu.k, &menu.m),
            "Star" | "Unstar" => self.star(menu.k, &menu.m),
            "Pin for 7 days" | "Unpin" => self.pin_message(menu.k, &menu.m),
            "Keep in chat" | "Stop keeping" => {
                let on = menu.m.expires > 0;
                if let Some(i) = self.chats[menu.k].find(&menu.m.id) {
                    self.chats[menu.k].messages[i].m.expires = -menu.m.expires;
                }
                self.ask(Ask::Keep { chat: menu.m.chat, id: menu.m.id, on });
                shell.say(if on { "Kept for everyone in this chat" } else { "It will disappear with the other messages" });
            }
            "Save" => self.save_file(shell, &menu.m),
            "Delete for me" => self.delete(ctx, shell, menu.k, &menu.m.id, false),
            "Delete for everyone" => self.delete(ctx, shell, menu.k, &menu.m.id, true),
            _ => {
                if let Some(i) = self.chats[menu.k].find(&menu.m.id) {
                    self.again(shell, menu.k, i);
                }
            }
        }
        ctx.request_repaint();
    }

    /// The message that is answered: its copy slides here and stays.
    fn quote(&mut self, ui: &mut Ui, whole: Rect, k: usize, focus: bool) {
        let q = &self.quotes[k];
        let open = q.open.value;
        if open < 0.01 {
            return;
        }
        let m = &q.m;
        let (way, on) = (q.way.value, q.on);
        let seen = if on { (way * 8.0).clamp(0.0, 1.0) } else { ((open - 0.6) * 2.5).clamp(0.0, 1.0) };
        let place = Rect::from_min_size(whole.min + vec2(8.0, 8.0), vec2(whole.width() - 16.0, 30.0));
        let start = Rect::from_min_size(q.from - vec2(14.0, 6.0), vec2((place.width() * 0.6).min(200.0), 30.0));
        let r = Rect { min: start.min + (place.min - start.min) * way, max: start.max + (place.max - start.max) * way };
        let says = if q.edit { format!("Editing: {}", m.brief()) } else { m.brief() };
        let stop = if q.edit { "Cancel edit" } else { "Cancel reply" };
        let l = fit(ui, &says, &TextStyle::new(13.0), place.width() - 56.0);
        let color = if m.own { MILK } else { self.color(&m.sender) };
        let mut p = ui.painter();
        // It lies above the messages it passes.
        p.fill(r, 14.0, super::water::DARK.alpha(0.94 * seen * ((1.0 - way) * 4.0).clamp(0.0, 1.0)));
        p.fill(r, 14.0, Color::white(0.13 * seen));
        p.fill(Rect::from_min_size(r.min + vec2(9.0, 7.0), vec2(3.0, 16.0)), 1.5, color.fade(seen));
        p.text(vec2(r.min.x + 20.0, r.center().y - l.size.y * 0.5), &l, Color::white(0.95 * seen));
        if focus && on && way > 0.7 {
            let at = vec2(place.max.x - 16.0, place.center().y);
            if tap(ui, Id::new(("no reply", k)), at, 26.0, Icon::Close, stop, Color::TRANSPARENT, Color::WHITE) {
                self.quote_off(k);
                self.write = Some(k);
                ui.ctx.request_repaint();
            }
        }
    }

    /// Whether you can say something here.
    fn may_write(&self, k: usize) -> bool {
        let id = &self.chats[k].row.id;
        let me = self.me();
        !is_channel(id) && self.sheets.groups.get(id).is_none_or(|g| !g.quiet || g.members.iter().any(|m| m.who == me && m.admin))
    }

    /// Where the field would be in a channel, or where only admins write.
    fn no_field(&mut self, ui: &mut Ui, shell: &mut Shell, r: Rect, k: usize, come: f32) {
        ui.painter().fill(r, 23.0, Color::white(0.08));
        ui.opacity *= come;
        let channel = is_channel(&self.chats[k].row.id);
        let l = fit(ui, if channel { "You follow this channel" } else { "Only admins can write here" }, &TextStyle::new(13.5), r.width() - 130.0);
        ui.painter().text(vec2(r.min.x + 18.0, r.center().y - l.size.y * 0.5), &l, SOFT);
        if let Some(n) = ui.access(Id::new(("no field", k)), Role::Label, r) {
            n.label(if channel { "You follow this channel" } else { "Only admins can write here" });
        }
        if !channel {
            return;
        }
        let id = self.chats[k].row.id.clone();
        let quiet = self.chats[k].row.muted > talk::now();
        let (icon, what) = if quiet { (Icon::BellOff, "Unmute channel") } else { (Icon::Bell, "Mute channel") };
        if tap(ui, Id::new(("channel bell", k)), vec2(r.max.x - 23.0, r.center().y), 36.0, icon, what, Color::TRANSPARENT, Color::WHITE) {
            self.chats[k].row.muted = if quiet { 0 } else { i64::MAX };
            self.ask(Ask::HushChannel { chat: id.clone(), on: !quiet });
            shell.say(if quiet { "Channel unmuted" } else { "Channel muted" });
        }
        if tap(ui, Id::new(("channel leave", k)), vec2(r.max.x - 61.0, r.center().y), 36.0, Icon::Leave, "Unfollow channel", Color::TRANSPARENT, Color::WHITE) {
            let says = format!("Unfollowed {}", self.chats[k].name);
            self.close(k);
            self.hold(ui.ctx, shell, Ask::Follow { chat: id.clone(), on: false }, None, Some(id.clone()), says);
            self.chats[k].gone = true;
            self.hide_some();
        }
    }

    fn field(&mut self, ui: &mut Ui, shell: &mut Shell, r: Rect, k: usize, focus: bool) {
        // To write, to speak, to do something with several messages, or only to
        // read: the plate stays, what is on it changes.
        let mode = match () {
            _ if self.choice.is_in(&self.chats[k].row.id) => 1,
            _ if !self.may_write(k) => 2,
            _ if self.voice.records(k) => 3,
            _ => 0,
        };
        let t = super::trade::turned(ui.ctx, Id::new(("field mode", k)), mode);
        let all = ui.opacity;
        self.field_as(ui, shell, r, k, focus, mode, t);
        ui.opacity = all;
    }

    #[allow(clippy::too_many_arguments)]
    fn field_as(&mut self, ui: &mut Ui, shell: &mut Shell, r: Rect, k: usize, focus: bool, mode: u8, t: f32) {
        let id = Id::new(("field", k));
        let come = smoothstep(0.0, 0.8, t);
        if mode == 1 {
            return self.choice_bar(ui, shell, r, k, t);
        }
        if mode == 2 {
            return self.no_field(ui, shell, r, k, come);
        }
        let open = self.quotes[k].open.value.max(0.0);
        let whole = Rect { min: r.min - vec2(0.0, QUOTE * open + self.peek_room(k)), max: r.max };
        ui.painter().fill(whole, 23.0, Color::white(if focus { 0.17 } else { 0.10 }));
        self.quote(ui, whole, k, focus);
        self.peek_bar(ui, Rect { min: vec2(r.min.x, r.min.y - self.peek_room(k)), max: vec2(r.max.x, r.min.y) }, k);
        let who = if self.group[k] { "everyone".to_string() } else { self.chats[k].name.clone() };
        if self.recorder(ui, shell, r, k, t) {
            return;
        }
        ui.opacity *= come;
        // The buttons stay at the bottom when the field gets higher.
        let y = r.max.y - 23.0;
        if !focus {
            // Nobody writes in it, so it is one line high.
            let tuning = ui.ctx.tuning(Tuning::new(0.24, 1.0));
            if self.tall[k].step(0.0, tuning, ui.ctx.dt) {
                ui.ctx.request_repaint();
            }
            let p = ui.interact(id.with("reply"), r, Sense::Click);
            if p.hovered {
                ui.ctx.cursor = Cursor::Text;
            }
            let text = format!("Reply to {who}");
            if let Some(n) = ui.access(id.with("reply"), Role::Button, r) {
                n.label(&text);
            }
            if p.clicked {
                self.write = Some(k);
                self.open(ui.ctx, shell, k);
            }
            let l = fit(ui, &text, &TextStyle::new(14.0), r.width() - 36.0);
            ui.painter().text(vec2(r.min.x + 17.0, y - l.size.y * 0.5), &l, SOFT);
            return;
        }
        let (clear, white) = (Color::TRANSPARENT, Color::WHITE);
        if tap(ui, id.with("add"), vec2(r.min.x + 23.0, y), 36.0, Icon::Plus, "Attach", clear, white) {
            let at = Rect::from_center_size(vec2(r.min.x + 23.0, y), Vec2::splat(36.0));
            let on = ui.interact(id.with("attach"), at, Sense::Hover);
            self.attach_open(k, on);
        }
        let send_at = vec2(r.max.x - 23.0, y);
        let send = tap(ui, id.with("send"), send_at, 36.0, Icon::Send, "Send", self.paint_of(k), INK);
        // A right click on it: not now.
        let on = ui.interact(id.with("send"), Rect::from_center_size(send_at, Vec2::splat(36.0)), Sense::Click);
        if on.secondary_clicked && !self.chats[k].row.draft.trim().is_empty() {
            self.later_open(k, on.rect);
        }
        let mut right = r.max.x - 44.0;
        for (icon, what) in [(Icon::Mic, "Record"), (Icon::Smile, "Emoji")] {
            right -= 19.0;
            let at = vec2(right, y);
            if tap(ui, id.with(what), at, 36.0, icon, what, clear, white) {
                if icon == Icon::Smile {
                    self.emoji.open(k, Rect::from_center_size(at, Vec2::splat(36.0)), whole.min.y);
                    ui.ctx.request_repaint();
                } else {
                    self.record(ui.ctx, k);
                }
            }
            right -= 19.0;
        }
        let left = r.min.x + 46.0;
        let (line, width) = (self.line(), (right - left - 4.0).max(20.0));
        // As many lines as the text needs.
        let mut lines = ui.layout_text(&self.chats[k].row.draft, &TextStyle::new(self.size).wrap(width)).size.y / line;
        if self.chats[k].row.draft.is_empty() {
            lines = 1.0;
        }
        let lines = lines.round().clamp(1.0, LINES);
        let tuning = ui.ctx.tuning(Tuning::new(0.24, 1.0));
        if self.tall[k].step(lines - 1.0, tuning, ui.ctx.dt) {
            ui.ctx.request_repaint();
        }
        self.field_at[k] = vec2(left + 1.0, y);
        // The list of names is in front, so Escape closes that first.
        self.mention_keys(ui.ctx, k, vec2(whole.min.x, whole.min.y));
        if self.typing == Some(k) && self.quotes[k].on && ui.ctx.input.take_key(Key::Escape) {
            self.quote_off(k);
            ui.ctx.request_repaint();
        }
        // Up in an empty field changes what you wrote last.
        if self.typing == Some(k) && self.chats[k].row.draft.is_empty() && !self.quotes[k].on && ui.ctx.input.key(Key::Up) {
            let last = self.chats[k].messages.iter().rev().take(30).find(|m| self.can_edit(m)).map(|m| m.m.clone());
            if let Some(m) = last {
                ui.ctx.input.take_key(Key::Up);
                let from = self.field_at[k] - vec2(0.0, 70.0);
                self.edit_start(k, m, from);
                ui.ctx.request_repaint();
            }
        }
        let hint = format!("Message {who}");
        // Enter sends, with Shift it starts a new line, or the other way.
        let sends = self.enter_sends;
        let input = &mut ui.ctx.input;
        let enter = self.typing == Some(k) && input.preedit.is_none() && input.keys.iter().any(|(key, m)| *key == Key::Enter && (m.shift != sends || m.command));
        if enter {
            input.take_key(Key::Enter);
        }
        // The field always takes several lines. What is not needed of it is
        // cut off at the bottom.
        let first = r.min.y + (46.0 - line) * 0.5;
        let place = Rect { min: vec2(left, first - 11.0), max: vec2(right, first + LINES * line + 11.0) };
        let mut text = Ui::new(ui.ctx, ui.layer, id, place);
        (text.surface, text.opacity) = (ui.surface, ui.opacity);
        text.clip = ui.clip.intersect(Rect { min: vec2(left - 2.0, r.min.y + 3.0), max: vec2(right, r.max.y - 3.0) });
        // The hint of the field is too dim on this glass.
        let empty = self.chats[k].row.draft.is_empty();
        let old = std::mem::replace(&mut text.ctx.theme.body_size, self.size);
        let e = text.add(TextEdit::new(&mut self.chats[k].row.draft).bare().rows((lines as usize).max(2)).width(width));
        text.ctx.theme.body_size = old;
        if let Some(n) = text.access(id.with("label"), Role::Label, r) {
            n.label(&hint);
        }
        if e.changed {
            let on = !self.chats[k].row.draft.is_empty();
            self.wrote(k, on, ui.ctx.time);
        }
        if empty {
            let l = fit(ui, &hint, &TextStyle::new(self.size), right - left - 8.0);
            // Not before the text that was here has left.
            let way = self.fresh.iter().filter(|f| f.who == k && !f.dots).map(|f| f.way.value).fold(1.0, f32::min);
            ui.painter().text(vec2(left + 1.0, first), &l, SOFT.fade(((way - 0.35) * 2.5).clamp(0.0, 1.0)));
        }
        if e.focused {
            self.typing = Some(k);
        } else if self.typing == Some(k) {
            self.typing = None;
        }
        if enter || send {
            self.send(ui.ctx, k);
        }
        if self.write == Some(k) {
            self.write = None;
            ui.ctx.set_focus(Some(e.id));
            ui.ctx.request_repaint();
        }
    }
}

impl Pools {
    /// Where the words of a message start.
    fn words(&self, row: &Row, r: Rect) -> Vec2 {
        let mut at = row.body(r).min + row.pad();
        if row.photo > 0.0 {
            at.y += row.photo + 2.0;
        }
        at
    }

    /// Where the file of a message is, below what it says before it.
    fn thing_at(&self, m: &Message, row: &Row, r: Rect) -> Rect {
        let mut at = self.words(row, r);
        at.y += if m.forwarded { 18.0 } else { 0.0 } + if m.quote.is_some() { 36.0 } else { 0.0 };
        Rect { min: at, max: vec2(row.body(r).max.x - if row.plate { PAD.x } else { 0.0 }, at.y + 38.0) }
    }

    /// What is to be seen of a photo, video or sticker.
    pub(super) fn image_of(&self, m: &Message) -> Option<ImageId> {
        self.clips.image(&m.id).or_else(|| self.pictures.get(&m.id).copied())
    }

    /// Something in a message was clicked.
    fn does(&mut self, ctx: &mut Context, shell: &mut Shell, k: usize, i: usize, what: Does) {
        let m = self.chats[k].messages[i].m.clone();
        match what {
            Does::Link(url) if super::call::call_in(&url).is_some() => {
                self.page_open(super::sheets::Page::Dial, super::accounts::button(shell.sheet_at));
                self.sheets.text = url;
            }
            Does::Link(url) if url.contains("//chat.whatsapp.com/") => {
                self.page_open(super::sheets::Page::Join, super::accounts::button(shell.sheet_at));
                self.sheets.text = url;
            }
            Does::Link(url) if crate::link::packs::pack_in(&url).is_some() => self.pack_fetch(shell, Ask::PackAt(crate::link::packs::pack_in(&url).unwrap_or_default())),
            Does::Pack => self.pack_fetch(shell, Ask::PackFrom { chat: m.chat, id: m.id }),
            Does::Link(url) => ctx.host_commands.push(HostCommand::OpenUrl(url)),
            Does::Map(lat, long) => ctx.host_commands.push(HostCommand::OpenUrl(super::piece::map(lat, long))),
            Does::Play => self.voice_play(ctx, shell, k, &m),
            Does::Seek(to) => self.voice_seek(to),
            Does::Speed => self.voice_speed(shell),
            Does::Vote(picks) => self.vote(k, i, picks),
            Does::Votes => self.votes_open(ctx, k, m),
            Does::Talk(card, phone) => self.card_talk(ctx, shell, card, phone),
        }
        ctx.request_repaint();
    }

    /// A photo in its message, or its place while it is on its way.
    fn picture(&self, ui: &mut Ui, m: &Message, t: Rect, picture: Option<ImageId>) {
        let come = ui.ctx.animate_bool(Id::new(("picture", &m.id)), picture.is_some(), Tuning::new(0.3, 1.0)).clamp(0.0, 1.0);
        let come = if self.made_up { 1.0 } else { come };
        let way = self.way(ui, m);
        let word = if picture.is_none() && !self.media.part.contains_key(&m.id) && self.media.lost(&m.id) { "Click to try again" } else { "" };
        let film = m.kind == Kind::Video;
        // One that does not run by itself has a button.
        let button = film && self.clips.image(&m.id).is_none();
        // A photo has the same ring in the middle, only while it is on its way.
        let disc = if button { 1.0 } else if m.kind == Kind::Sticker { 0.0 } else { way.1 };
        let corner = if clips::round(m) { t.height() * 0.5 } else { PHOTO };
        let mut p = ui.painter();
        if m.kind == Kind::Sticker {
            // It has its own shape and needs no plate.
            match picture {
                Some(i) => p.image(t, 0.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::white(come)),
                None => p.icon(t.center(), 40.0, Icon::Smile, Color::white(0.4)),
            }
        } else {
            if come < 1.0 {
                p.fill(t, corner, Color::white(0.10));
                p.icon(t.center(), 28.0, if film { Icon::Video } else { Icon::Photo }, Color::white(if film { 0.0 } else { 0.5 }));
            }
            if let Some(i) = picture {
                p.image(t, corner, i, cover(self.shape(m), t), Color::white(come));
            }
        }
        if disc > 0.0 {
            let dark = Color::rgb(0.05, 0.085, 0.10).alpha(0.62 * disc);
            let c = Rect::from_center_size(t.center(), Vec2::splat(46.0f32.min(t.height() * 0.5)));
            p.fill(c, Corner::Capsule, dark);
            if button && way.1 < 1.0 {
                p.icon(c.center() + vec2(1.5, 0.0), c.width() * 0.44, Icon::Play, Color::white(1.0 - way.1));
            }
            if way.1 > 0.0 {
                let (r, white) = (c.width() * 0.5 - 5.0, Color::white(way.1));
                p.arc(c.center(), r, 3.0, 0.0, std::f32::consts::TAU, white.alpha(0.2 * way.1), white.alpha(0.2 * way.1));
                p.arc(c.center(), r, 3.0, -std::f32::consts::FRAC_PI_2, way.0.max(0.03) * std::f32::consts::TAU, white, white);
            }
        }
        if button {
            let here = m.media.as_ref().is_none_or(|p| p.file.is_some());
            let size = m.media.as_ref().map_or(String::new(), |p| super::media::size_word(p.size));
            let says = if here || size.is_empty() { m.detail.clone() } else { [m.detail.as_str(), size.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(", ") };
            if !says.is_empty() && word.is_empty() && !clips::round(m) {
                let l = ui.layout_text(&says, &TextStyle::new(12.0).weight(Weight::Medium));
                let c = Rect::from_min_size(vec2(t.min.x + 10.0, t.max.y - 34.0), l.size + vec2(18.0, 8.0));
                let mut p = ui.painter();
                p.fill(c, Corner::Capsule, Color::rgb(0.05, 0.085, 0.10).alpha(0.8));
                p.text(c.min + vec2(9.0, 4.0), &l, Color::WHITE);
            }
        }
        if !word.is_empty() {
            let l = ui.layout_text(word, &TextStyle::new(12.0).weight(Weight::Medium));
            let c = Rect::from_min_size(vec2(t.min.x + 10.0, t.max.y - 34.0), l.size + vec2(18.0, 8.0));
            let mut p = ui.painter();
            p.fill(c, Corner::Capsule, Color::rgb(0.05, 0.085, 0.10).alpha(0.8));
            p.text(c.min + vec2(9.0, 4.0), &l, Color::WHITE);
        }
    }

    /// The time below a message, and how far your last one has come. Returns
    /// whether one that failed was clicked.
    #[allow(clippy::too_many_arguments)]
    fn under(&self, ui: &mut Ui, k: usize, m: &Line, r: Rect, last: bool, seen: f32, live: bool) -> bool {
        let style = TextStyle::new(12.0);
        let time = talk::clock(talk::moment(m.time));
        let time = if m.edited { format!("Edited {time}") } else { time };
        let star = |ui: &mut Ui, x: f32| {
            if m.starred {
                // One that was just given pops up, brighter than it stays.
                let t = if self.starred.0 == m.id {
                    let id = Id::new(("star", self.starred.1));
                    // Only right after the click, not when it is seen again later.
                    if ui.ctx.try_get::<Spring>(id).is_none() {
                        let new = self.starred.2 + 2 >= ui.ctx.frame;
                        ui.ctx.set(id, Spring::new(if new { 0.0 } else { 1.0 }));
                    }
                    ui.ctx.animate(id, 1.0, Tuning::new(0.42, 0.5))
                } else {
                    1.0
                };
                let turn = (1.0 - t).abs().min(1.0);
                ui.painter().icon(vec2(x, r.max.y + 10.5), 11.0 * t.max(0.0), Icon::Star, SOFT.lerp(Color::WHITE, turn).fade(seen * t.clamp(0.0, 1.0)));
            }
        };
        let y = r.max.y + 3.0;
        if m.due > 0 {
            let l = ui.layout_text(&super::make::due_word(m.due), &style);
            let x = r.max.x - 4.0 - l.size.x;
            let mut p = ui.painter();
            p.text(vec2(x, y), &l, SOFT.fade(seen));
            p.icon(vec2(x - 9.0, y + l.size.y * 0.5), 12.0, Icon::Clock, SOFT.fade(seen));
            return false;
        }
        if !m.own {
            let l = ui.layout_text(&time, &style);
            ui.painter().text(vec2(r.min.x + 4.0, y), &l, SOFT.fade(seen));
            star(ui, r.min.x + 4.0 + l.size.x + 10.0);
            return false;
        }
        let word = |s: Status| match s {
            Status::Failed => "Not sent. Click to try again",
            Status::Waiting => "Sending",
            Status::Sent => "Sent",
            Status::Delivered => "Delivered",
            Status::Read => "Read",
        };
        // Older ones only say it while something is missing.
        let says = last || m.status < Status::Delivered;
        let l = ui.layout_text(if says { word(m.status) } else { &time }, &style);
        let x = r.max.x - 4.0;
        if !says {
            ui.painter().text(vec2(x - l.size.x, y), &l, SOFT.fade(seen));
            star(ui, x - l.size.x - 10.0);
            return false;
        }
        let (old, way) = &self.word[k];
        let way = if last { way.value.clamp(0.0, 1.0) } else { 1.0 };
        let o = ui.layout_text(word(*old), &style);
        let t = ui.layout_text(&time, &style);
        let color = if m.status == Status::Failed { Color::hex(0xffb3a8) } else { SOFT };
        let at = Rect::from_min_size(vec2(x - l.size.x, y), l.size);
        // The new word comes from below as the old one leaves upwards, and
        // the time makes room for it.
        let mut p = ui.painter();
        p.text(at.min + vec2(0.0, 5.0 * (1.0 - way)), &l, color.fade(seen * way));
        if way < 1.0 {
            p.text(vec2(x - o.size.x, y - 5.0 * way), &o, SOFT.fade(seen * (1.0 - way)));
        }
        if m.status == Status::Failed {
            let r = ui.interact(Id::new(("again", k, &m.id)), at.expand(3.0), Sense::Click);
            if r.hovered && live {
                ui.ctx.cursor = Cursor::Pointer;
            }
            return r.clicked;
        }
        let left = x - lerp(o.size.x, l.size.x, way) - 6.0 - t.size.x;
        p.text(vec2(left, y), &t, SOFT.fade(seen));
        star(ui, left - 10.0);
        false
    }

    /// How large every message is, and all of them together.
    fn measure(&self, ui: &mut Ui, chat: &Chat, inner: f32) -> (Vec<Row>, f32) {
        let all = &chat.messages;
        let line = self.line();
        let mut rows = Vec::with_capacity(all.len());
        let mut y = 0.0;
        let last = all.iter().rposition(|m| m.own);
        let mut before = None;
        let run = self.albums(chat);
        // How low the photos of the pair above end.
        let mut pair = (0.0f32, 0.0f32);
        for (i, m) in all.iter().enumerate() {
            let today = Day::of_time(talk::moment(m.time));
            let day = before != Some(today);
            before = Some(today);
            let first = day || all[i - 1].sender != m.sender || all[i - 1].own != m.own;
            y += if day { DAY } else if first { 12.0 } else { 5.0 };
            let named = chat.group() && !m.own && first;
            let pic = self.pic(m).then(|| match m.kind {
                Kind::Sticker => {
                    let a = self.aspect(m);
                    vec2(a.min(1.0), (1.0 / a).min(1.0)) * clips::STICKER
                }
                _ if clips::round(m) => Vec2::splat(clips::ROUND.min(inner)),
                _ => photo_size(inner, self.aspect(m)),
            });
            let tile = run[i].map(|(n, of)| {
                let wide = inner.min(340.0);
                let half = (wide - 4.0) * 0.5;
                // The last one of an odd number is as wide as two.
                if n + 1 == of && n % 2 == 0 { (n, vec2(wide, (wide * 0.52).round()), 0.0) } else { (n, vec2(half, (half * 0.82).round()), if (n % 2 == 0) == m.own { half + 4.0 } else { 0.0 }) }
            });
            let pic = tile.map(|t| t.1).or(pic);
            // The second one of a pair stands beside the first.
            let beside = tile.is_some_and(|t| t.0 % 2 == 1);
            if tile.is_some_and(|t| t.0 > 0) {
                y = if beside { pair.0 } else { pair.1 + 4.0 };
            }
            let most = pic.map_or((inner * 0.88).min(440.0), |p| p.x) - 2.0 * PAD.x;
            let plate = m.kind != Kind::Note && if pic.is_some() { !bare_photo(m) } else { !bare(m) };
            let mut size = if m.rich.text.is_empty() { Vec2::ZERO } else { m.rich.layout(ui, self.size, most).size };
            if let Some((_, name, about)) = self.thing(m) {
                let a = ui.layout_text(&name, &TextStyle::new(14.0).weight(Weight::Semibold)).size;
                // What is said there changes while a file comes.
                let about = if m.media.is_some() { "Download and open, 999 MB" } else { &about };
                let b = ui.layout_text(about, &TextStyle::new(12.0)).size;
                let wide = 38.0 + a.x.max(b.x);
                let gap = if size.y > 0.0 { 6.0 } else { 0.0 };
                size = vec2(size.x.max(wide.min(most)), size.y + gap + 38.0);
            } else if let Some(p) = super::piece::draws(m).then(|| self.piece_size(ui, m, most)).flatten() {
                size = vec2(size.x.max(p.x), size.y + p.y + if size.y > 0.0 { 6.0 } else { 0.0 });
            } else if m.kind == Kind::Deleted {
                size = ui.layout_text(&m.brief(), &TextStyle::new(self.size)).size;
            }
            if let Some(q) = &m.quote {
                let l = ui.layout_text(&self.quote_text(chat, &q.sender, &q.text), &TextStyle::new(13.0));
                size = vec2(size.x.max((l.size.x + 26.0).min(most)), size.y + 36.0);
            }
            if m.forwarded {
                let l = ui.layout_text("Forwarded", &TextStyle::new(12.0));
                size = vec2(size.x.max(l.size.x + 18.0), size.y + 18.0);
            }
            if m.own || plate {
                size += PAD * 2.0;
            }
            if let Some(p) = pic {
                size = if bare_photo(m) { p } else { vec2(p.x, size.y + p.y + 2.0) };
            }
            let (wide, head) = (size.x, if named { line + 3.0 } else { 0.0 });
            if named {
                let l = ui.layout_text(&self.name_of(&m.sender), &TextStyle::new(self.size).weight(Weight::Semibold));
                size = vec2(size.x.max(l.size.x.min(most)), size.y + head);
            }
            let foot = m.edited || m.starred || m.due > 0 || m.own && (last == Some(i) || m.status < Status::Delivered)
                || all.get(i + 1).is_none_or(|n| n.own != m.own || n.sender != m.sender || n.time - m.time > RUN);
            let foot = foot && run[i].is_none_or(|(n, of)| n + 1 == of);
            rows.push(Row { y, size, wrap: most, own: m.own, named, day, foot, photo: pic.map_or(0.0, |p| p.y), off: tile.map_or(0.0, |t| t.2), plate, wide, glass: wide, head });
            // Reactions stand beside the time, or need room of their own.
            let start = y;
            y += size.y + if m.reactions.is_empty() { if foot { FOOT } else { 0.0 } } else { super::react::ROOM.max(FOOT) };
            if beside {
                y = y.max(pair.1);
            }
            pair = (start + head, y);
        }
        even(&mut rows, all);
        (rows, y)
    }

    /// Photos somebody sent together: the number of each, and how many.
    fn albums(&self, chat: &Chat) -> Vec<Option<(usize, usize)>> {
        let all = &chat.messages;
        let fits = |m: &Message| self.pic(m) && (m.kind == Kind::Photo || m.kind == Kind::Video && !clips::runs(m)) && bare_photo(m) && m.status != Status::Failed;
        let mut out = vec![None; all.len()];
        let mut i = 0;
        while i < all.len() {
            let mut n = 1;
            while fits(&all[i]) && i + n < all.len() && fits(&all[i + n]) {
                let (a, b) = (&all[i + n - 1], &all[i + n]);
                let day = |m: &Message| Day::of_time(talk::moment(m.time));
                if a.sender != b.sender || a.own != b.own || b.time - a.time > TOGETHER || day(a) != day(b) {
                    break;
                }
                n += 1;
            }
            if n > 1 {
                (0..n).for_each(|j| out[i + j] = Some((j, n)));
            }
            i += n;
        }
        out
    }

    /// What this message is besides its text: a picture for it, its name, and
    /// what to do with it.
    fn thing(&self, m: &Message) -> Option<(Icon, String, String)> {
        if self.pic(m) || super::piece::draws(m) {
            return None;
        }
        let there = |icon, name: &str, what: &str| {
            let about = if m.media.is_some() { self.file_word(m) } else { format!("{what} on your phone") };
            Some((icon, name.to_string(), about))
        };
        match m.kind {
            Kind::Text | Kind::Deleted | Kind::Note => None,
            Kind::Photo => there(Icon::Photo, "Photo", "View"),
            Kind::Video => there(Icon::Video, "Video", "Watch"),
            Kind::Voice if m.detail.is_empty() => there(Icon::Mic, "Voice message", "Listen"),
            Kind::Voice => there(Icon::Mic, &format!("Voice message, {}", m.detail), "Listen"),
            Kind::File => there(Icon::File, if m.detail.is_empty() { "File" } else { &m.detail }, "Open it"),
            Kind::Sticker => there(Icon::Smile, "Sticker", "View"),
            Kind::Contact => there(Icon::User, if m.detail.is_empty() { "Contact" } else { &m.detail }, "Open it"),
            Kind::Place => there(Icon::Pin, "Location", "Open it"),
            Kind::Poll => there(Icon::Chart, "Poll", "Vote"),
            Kind::Event => there(Icon::Calendar, if m.detail.is_empty() { "Event" } else { &m.detail }, "View"),
            Kind::Once => there(Icon::Eye, "View once", "Open it"),
            Kind::Other => there(Icon::Info, "This app can’t show this yet", "Open it"),
        }
    }

    fn quote_text(&self, chat: &Chat, sender: &str, text: &str) -> String {
        if chat.group() { format!("{}: {text}", self.name_of(sender)) } else { text.to_string() }
    }

    /// `plate` is how much the plate below your own words is there. Returns
    /// what was clicked in it.
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, ui: &mut Ui, m: &Line, row: &Row, r: Rect, plate: f32, live: bool) -> Option<Does> {
        let ink = Color::WHITE;
        let picture = row.photo > 0.0;
        if row.named {
            let l = fit(ui, &self.name_of(&m.sender), &TextStyle::new(self.size).weight(Weight::Semibold), row.wrap);
            ui.painter().text(r.min + vec2(4.0, 0.0), &l, self.color(&m.sender));
        }
        // From here on only its body counts.
        let mut at = self.words(row, r);
        let r = row.body(r);
        let right = r.max.x - if row.plate { PAD.x } else { 0.0 };
        if m.forwarded {
            let l = ui.layout_text("Forwarded", &TextStyle::new(12.0));
            let mut p = ui.painter();
            p.icon(at + vec2(6.0, 7.0), 13.0, Icon::Pass, ink.alpha(0.68));
            p.text(at + vec2(17.0, -1.0), &l, ink.alpha(0.68));
            at.y += 18.0;
        }
        if let Some(q) = &m.quote {
            let w = r.width() - 26.0;
            let chat = self.chat_of(&m.chat).map(|k| &self.chats[k]);
            let text = chat.map_or(q.text.clone(), |c| self.quote_text(c, &q.sender, &q.text));
            let l = fit(ui, &text, &TextStyle::new(13.0), w - 24.0);
            let mut p = ui.painter();
            let b = Rect::from_min_size(at + vec2(-5.0, -2.0), vec2(w + 10.0, 30.0));
            p.fill(b, 11.0, ink.alpha(0.09 * plate));
            p.fill(Rect::from_min_size(b.min + vec2(8.0, 7.0), vec2(3.0, 16.0)), 1.5, ink.alpha(0.5 * plate));
            p.text(vec2(b.min.x + 18.0, b.center().y - l.size.y * 0.5), &l, ink.alpha(0.75 * plate));
            at.y += 36.0;
        }
        if m.kind == Kind::Deleted {
            let l = ui.layout_text(&m.brief(), &TextStyle::new(self.size));
            ui.painter().text(at, &l, ink.alpha(0.6));
        }
        let mut does = None;
        if let Some(p) = (!picture && super::piece::draws(m)).then(|| self.piece_size(ui, m, row.wrap)).flatten() {
            let w = right - at.x;
            does = self.piece(ui, m, at, vec2(p.x.max(w.min(p.x + 20.0)), p.y), ink, live);
            at.y += p.y + 6.0;
        } else if let Some((icon, name, about)) = self.thing(m) {
            let room = right - at.x - 37.0;
            let a = fit(ui, &name, &TextStyle::new(14.0).weight(Weight::Semibold), room.max(40.0));
            let b = fit(ui, &about, &TextStyle::new(12.0), room.max(40.0));
            let way = self.way(ui, m);
            let mut p = ui.painter();
            p.icon(at + vec2(13.0, 19.0), 24.0, icon, ink);
            p.text(at + vec2(38.0, 0.0), &a, ink);
            p.text(at + vec2(38.0, 20.0), &b, ink.alpha(0.68 * (1.0 - way.1)));
            if way.1 > 0.0 {
                Self::way_bar(&mut p, Rect::from_min_size(at + vec2(38.0, 26.0), vec2(room.clamp(40.0, 220.0), 5.0)), way, ink);
            }
            at.y += 44.0;
        }
        if m.rich.text.is_empty() {
            return does;
        }
        let l = m.rich.layout(ui, self.size, row.wrap);
        m.rich.draw(ui, Id::new(("words", &m.id)), at, &l, ink, live).map(Does::Link).or(does)
    }
}

/// What your messages are made of: brighter glass than those of others, with a
/// tint of the color you chose.
pub(super) fn own_glass(paint: Color, lit: f32, seen: f32) -> Liquid {
    Liquid { rim: 0.62, ..Liquid::new(BODY, MELT, paint.alpha((0.32 + 0.12 * lit) * seen)) }
}

/// Rows of one pour whose widths differ only a bit get the same one: such a
/// step would look like a mistake. A photo keeps its width.
fn even(rows: &mut [Row], all: &[Line]) {
    for _ in 0..2 {
        for i in 1..rows.len() {
            let (a, b) = rows.split_at_mut(i);
            let (a, b) = (&mut a[i - 1], &mut b[0]);
            let one = a.plate && b.plate && all[i - 1].own == all[i].own && all[i - 1].sender == all[i].sender && b.y + b.head - (a.y + a.size.y) < MELT;
            if one && (a.glass - b.glass).abs() < STEP {
                let w = a.glass.max(b.glass);
                for r in [a, b] {
                    if r.photo == 0.0 {
                        r.glass = w;
                    }
                }
            }
        }
    }
}

/// What those of others are made of.
pub(super) fn clear(lit: f32, seen: f32) -> Liquid {
    Liquid { rim: RIM, ..Liquid::new(BODY, MELT, Color::white((0.12 + 0.10 * lit) * seen)) }
}

/// Emoji alone need no body.
fn bare(m: &Line) -> bool {
    m.rich.big && m.quote.is_none() && !m.forwarded
}

/// Only a photo, with nothing above or below it.
fn bare_photo(m: &Message) -> bool {
    m.text.is_empty() && m.quote.is_none() && !m.forwarded
}

/// How large a photo or a video is in a chat. It has its own shape, only of
/// one that is extremely long or high the middle is shown.
fn photo_size(inner: f32, aspect: f32) -> Vec2 {
    let high: f32 = if inner > 700.0 { 320.0 } else { 210.0 };
    // One that was taken upright may be higher, so nothing is cut off it.
    let most = if aspect < 0.8 { high * 1.3 } else { high };
    let h = (inner / aspect.max(0.1)).clamp(64.0, most);
    vec2((h * aspect).clamp(inner.min(96.0), inner).round(), h.round())
}

fn thumb(r: Rect, row: &Row) -> Rect {
    Rect::from_min_size(row.body(r).min, vec2(row.wide, row.photo))
}
