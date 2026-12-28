//! What is in a message besides words: a voice message, a poll, somebody's
//! number, a place, an event, a page of the internet.

use glass_kit::image;
use glass_kit::prelude::*;

use super::people::INK;
use super::{Pools, talk};
use crate::model::{Card, Kind, Message, More};

/// What was clicked in a message.
pub enum Does {
    Link(String),
    Play,
    /// To this part of it, from 0 to 1.
    Seek(f32),
    Speed,
    Vote(Vec<usize>),
    Votes,
    /// Write to this number.
    Talk(Card, String),
    Map(f64, f64),
    /// Keep these stickers.
    Pack,
}

/// How wide they get at most.
const WIDE: f32 = 340.0;
const TITLE: TextStyle = TextStyle { size: 14.0, weight: Weight::Semibold, mono: false, wrap: None, align: TextAlign::Left };
const SMALL: TextStyle = TextStyle { size: 12.0, weight: Weight::Regular, mono: false, wrap: None, align: TextAlign::Left };
/// One option of a poll, one person.
const OPTION: f32 = 42.0;
const PERSON: f32 = 46.0;
const CARDS: usize = 4;
const VOICE: f32 = 40.0;
const PICTURE: f32 = 128.0;
/// Bars in a voice message are so far apart.
const BAR: f32 = 4.6;
/// So many small pictures of places and pages are kept.
const SMALL_ONES: usize = 160;

/// "Tomorrow, 18:30", or both ends of it.
fn when(start: i64, end: i64) -> String {
    if start <= 0 {
        return "No time yet".into();
    }
    let (a, b) = (talk::moment(start * 1000), talk::moment(end * 1000));
    let (day, clock) = (Day::of_time(a).words(), talk::clock(a));
    match end {
        0 => format!("{day}, {clock}"),
        _ if Day::of_time(b) == Day::of_time(a) => format!("{day}, {clock} to {}", talk::clock(b)),
        _ => format!("{day}, {clock} to {}, {}", Day::of_time(b).words().to_lowercase(), talk::clock(b)),
    }
}

/// The site an address belongs to.
fn site(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or(rest).trim_start_matches("www.")
}

/// These bars, as many as there is room for.
pub fn bars(wave: &[u8], count: usize) -> Vec<f32> {
    if wave.is_empty() {
        return vec![0.12; count];
    }
    (0..count)
        .map(|n| {
            let (a, b) = (n * wave.len() / count, ((n + 1) * wave.len()).div_ceil(count).min(wave.len()));
            wave[a..b.max(a + 1)].iter().copied().max().unwrap_or(0) as f32 / 100.0
        })
        .collect()
}

impl Pools {
    /// How large it is, or nothing for a message without one of these.
    pub(super) fn piece_size(&self, ui: &mut Ui, m: &Message, most: f32) -> Option<Vec2> {
        let w = most.min(WIDE);
        let mut tall = |text: &str, style: &TextStyle, w: f32, lines: f32| if text.is_empty() { 0.0 } else { ui.layout_text(text, &style.wrap(w)).size.y.min(style.size * 1.45 * lines) };
        Some(match &m.more {
            More::Voice { .. } => vec2(w.min(320.0), VOICE),
            More::Poll { options, .. } => vec2(w, tall(&m.detail, &TITLE, w, 6.0) + 22.0 + OPTION * options.len() as f32 + 24.0),
            More::Cards(all) => vec2(w.min(300.0), PERSON * all.len().min(CARDS) as f32 + if all.len() > CARDS { 20.0 } else { 0.0 }),
            More::Place { name, address, picture, .. } => {
                let text = tall(if name.is_empty() { "Location" } else { name }, &TITLE, w - 38.0, 2.0).max(18.0) + tall(address, &SMALL, w - 38.0, 2.0);
                vec2(w.min(320.0), text.max(36.0) + 4.0 + if picture.is_empty() { 0.0 } else { PICTURE + 8.0 })
            }
            More::Event { start, end, about, place, link, .. } => {
                let w2 = w - 38.0;
                let link = if link.is_empty() { 0.0 } else { 24.0 };
                vec2(w, tall(&m.detail, &TITLE, w2, 3.0) + tall(&when(*start, *end), &SMALL, w2, 2.0) + tall(place, &SMALL, w2, 2.0) + if about.is_empty() { 0.0 } else { 6.0 + tall(about, &SMALL, w2, 6.0) } + link + 4.0)
            }
            More::Pack { .. } => vec2(w.min(280.0), 44.0),
            More::Link { title, about, picture, .. } => {
                let w2 = w - 20.0 - if picture.is_empty() { 0.0 } else { 76.0 };
                vec2(w, (tall(title, &TITLE, w2, 2.0) + tall(about, &SMALL, w2, 2.0) + 17.0 + 16.0).max(if picture.is_empty() { 0.0 } else { 80.0 }))
            }
            _ => return None,
        })
    }

    /// Draws it with its corner at `at`, as wide as `w`.
    pub(super) fn piece(&self, ui: &mut Ui, m: &Message, at: Vec2, size: Vec2, ink: Color, live: bool) -> Option<Does> {
        let r = Rect::from_min_size(at, size);
        match &m.more {
            More::Voice { wave, song } => self.voice_piece(ui, m, r, wave, *song, ink, live),
            More::Poll { options, most, right, .. } => self.poll_piece(ui, m, r, options, *most, *right, ink, live),
            More::Cards(all) => cards(ui, m, r, all, ink, live),
            More::Place { lat, long, name, address, live: moving, picture } => {
                let mut y = r.min.y;
                let id = Id::new(("place", &m.id));
                let over = press(ui, id, r, "Open the map", live);
                if !picture.is_empty() {
                    let p = Rect::from_min_size(r.min, vec2(r.width(), PICTURE));
                    if let Some((i, shape)) = self.small.get(&m.id) {
                        ui.painter().image(p, 12.0, *i, cover(*shape, p), Color::WHITE);
                    } else {
                        ui.painter().fill(p, 12.0, ink.alpha(0.1));
                    }
                    ui.painter().stroke(p, 12.0, 1.5, Color::white(0.5 * over.0));
                    y += PICTURE + 8.0;
                }
                let title = if *moving { "Live location" } else if name.is_empty() { "Location" } else { name };
                let about = if *moving { "View it on your phone" } else if address.is_empty() { "Open the map" } else { address };
                ui.painter().icon(vec2(r.min.x + 13.0, y + 18.0), 24.0, Icon::Pin, ink);
                let y = para(ui, vec2(r.min.x + 38.0, y), title, &TITLE, r.width() - 38.0, 2.0, ink);
                para(ui, vec2(r.min.x + 38.0, y + 1.0), about, &SMALL, r.width() - 38.0, 2.0, ink.alpha(0.7));
                over.1.then_some(Does::Map(*lat, *long))
            }
            More::Event { start, end, about, place, link, off } => {
                let (x, w) = (r.min.x + 38.0, r.width() - 38.0);
                ui.painter().icon(vec2(r.min.x + 13.0, r.min.y + 18.0), 24.0, Icon::Calendar, ink);
                let y = para(ui, vec2(x, r.min.y), &m.detail, &TITLE, w, 3.0, ink);
                let time = if *off { "Cancelled".into() } else { when(*start, *end) };
                let y = para(ui, vec2(x, y), &time, &SMALL, w, 2.0, ink.alpha(0.8));
                let mut y = para(ui, vec2(x, y), place, &SMALL, w, 2.0, ink.alpha(0.8));
                if !about.is_empty() {
                    y = para(ui, vec2(x, y + 6.0), about, &SMALL, w, 6.0, ink.alpha(0.7));
                }
                if link.is_empty() {
                    return None;
                }
                let l = ui.layout_text("Open the link", &TITLE);
                let b = Rect::from_min_size(vec2(x, y + 4.0), l.size);
                let over = press(ui, Id::new(("event", &m.id)), b.expand(4.0), "Open the link", live);
                ui.painter().text(b.min, &l, ink);
                ui.painter().fill(Rect::from_min_size(vec2(b.min.x, b.max.y), vec2(b.width(), 1.0)), 0.0, ink.alpha(0.5 + 0.5 * over.0));
                over.1.then(|| Does::Link(link.clone()))
            }
            More::Pack { count, by } => {
                let over = press(ui, Id::new(("pack", &m.id)), r, &format!("Add the stickers {}", m.detail), live);
                ui.painter().fill(r, 12.0, ink.alpha(0.08 + 0.06 * over.0));
                ui.painter().icon(vec2(r.min.x + 22.0, r.center().y), 24.0, Icon::Smile, ink);
                let about = if by.is_empty() { format!("{count} stickers, click to keep them") } else { format!("{count} stickers by {by}. Click to add them.") };
                let y = para(ui, vec2(r.min.x + 44.0, r.min.y + 4.0), &m.detail, &TITLE, r.width() - 54.0, 1.0, ink);
                let l = fit(ui, &about, &SMALL, r.width() - 54.0);
                ui.painter().text(vec2(r.min.x + 44.0, y), &l, ink.alpha(0.7));
                over.1.then_some(Does::Pack)
            }
            More::Link { url, title, about, picture } => {
                let id = Id::new(("page", &m.id));
                let over = press(ui, id, r, &format!("Open {}", site(url)), live);
                ui.painter().fill(r, 12.0, ink.alpha(0.08 + 0.06 * over.0));
                let mut x = r.min.x + 10.0;
                if !picture.is_empty() {
                    let p = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(64.0, r.height() - 16.0));
                    match self.small.get(&m.id) {
                        Some((i, shape)) => ui.painter().image(p, 9.0, *i, cover(*shape, p), Color::WHITE),
                        None => ui.painter().fill(p, 9.0, ink.alpha(0.1)),
                    }
                    x += 74.0;
                }
                let w = r.max.x - 10.0 - x;
                let y = para(ui, vec2(x, r.min.y + 8.0), title, &TITLE, w, 2.0, ink);
                let y = para(ui, vec2(x, y), about, &SMALL, w, 2.0, ink.alpha(0.75));
                para(ui, vec2(x, y + 1.0), site(url), &SMALL, w, 1.0, ink.alpha(0.6));
                over.1.then(|| Does::Link(url.clone()))
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn voice_piece(&self, ui: &mut Ui, m: &Message, r: Rect, wave: &[u8], song: bool, ink: Color, live: bool) -> Option<Does> {
        let mut does = None;
        let y = r.center().y;
        let now = self.voice.now(&m.id);
        let on = now.is_some_and(|n| n.on);
        let id = Id::new(("voice", &m.id));
        let c = Rect::from_center_size(vec2(r.min.x + 18.0, y), Vec2::splat(36.0));
        let way = self.way(ui, m);
        let name = if on { "Pause" } else if song { "Play" } else { "Play the voice message" };
        let over = press(ui, id, c, name, live);
        // One nobody has listened to yet is lit.
        let new = !m.own && !m.heard && !song;
        let t = ui.ctx.animate_bool(id.with("on"), on, Tuning::SNAP).clamp(0.0, 1.0);
        let mut p = ui.painter();
        let plate = if ink == INK { INK.alpha(0.1 + 0.08 * over.0) } else { Color::white(if new { 0.92 } else { 0.18 + 0.1 * over.0 }) };
        p.fill(c, Corner::Capsule, plate);
        let on_plate = if new && ink != INK { INK } else { ink };
        if t < 1.0 {
            p.icon(c.center() + vec2(1.0, 0.0), 16.0, Icon::Play, on_plate.fade(1.0 - t));
        }
        if t > 0.0 {
            p.icon(c.center(), 16.0, Icon::Pause, on_plate.fade(t));
        }
        if way.1 > 0.0 {
            let ink = ink.alpha(way.1);
            p.arc(c.center(), 19.5, 2.0, -std::f32::consts::FRAC_PI_2, way.0.max(0.04) * std::f32::consts::TAU, ink, ink);
        }
        if over.1 {
            does = Some(Does::Play);
        }
        // The time that is left while it plays, and the whole of it before.
        let clock = match now {
            Some(n) if n.at > 0.05 => crate::link::length((n.long - n.at).max(0.0).round() as u32),
            _ => m.detail.clone(),
        };
        let l = ui.layout_text(&clock, &SMALL);
        let end = r.max.x - l.size.x;
        ui.painter().text(vec2(end, y - l.size.y * 0.5), &l, ink.alpha(0.74));
        // While it plays, how fast grows out of the end of the bars, and they
        // make room for it.
        let play = ui.ctx.animate_bool(id.with("speed there"), now.is_some(), if now.is_some() { Tuning::SMOOTH } else { Tuning::new(0.24, 1.0) }).max(0.0);
        if play > 0.02 {
            let speed = now.map_or_else(|| ui.ctx.get::<f32>(id.with("was")), |n| n.speed);
            ui.ctx.set(id.with("was"), speed);
            let b = Rect::from_center_size(vec2(end - 26.0, y), vec2(36.0, 24.0));
            let over = if now.is_some() { press(ui, id.with("speed"), b, "Speed", live) } else { (0.0, false) };
            let (seen, layer) = (play.min(1.0), ui.layer);
            let small = b.scale_from_center(lerp(0.4, 1.0, play), lerp(0.4, 1.0, play));
            ui.painter().fill(small, Corner::Capsule, ink.alpha((0.14 + 0.1 * over.0) * seen));
            let color = ink.fade(seen * ui.opacity);
            if small.is_positive() && b.intersect(ui.clip).is_positive() {
                super::trade::count(ui.ctx, layer, id.with("how fast"), small.intersect(ui.clip), &format!("{speed}×"), &TextStyle::new(12.0).weight(Weight::Semibold), color, play);
            }
            if over.1 {
                does = Some(Does::Speed);
            }
        }
        let line = Rect { min: vec2(r.min.x + 48.0, r.min.y), max: vec2(end - 10.0, r.max.y) };
        // The bars there are without it, and with it.
        let (many, few) = ((line.width() / BAR).max(1.0) as usize, ((line.width() - 34.0) / BAR).max(1.0) as usize);
        let count = lerp(many as f32, few as f32, play.min(1.0));
        let made;
        let wave = if wave.is_empty() {
            made = self.voice.wave_of(&m.id);
            made.as_slice()
        } else {
            wave
        };
        let way = now.map_or(0.0, |n| if n.long > 0.0 { n.at / n.long } else { 0.0 });
        let far = way * count;
        let short = bars(wave, few);
        for (n, v) in bars(wave, many).into_iter().enumerate() {
            // None of them moves sideways, they only get higher or lower.
            let v = lerp(v, short.get(n).copied().unwrap_or(0.0), play.clamp(0.0, 1.0));
            let there = (count - n as f32).clamp(0.0, 1.0);
            if there <= 0.0 {
                break;
            }
            let c = vec2(line.min.x + (n as f32 + 0.5) * BAR, y);
            // The bar that is being played fills from left to right.
            let lit = (far - n as f32).clamp(0.0, 1.0);
            let quiet = lerp(0.62, 0.38, play.clamp(0.0, 1.0));
            ui.painter().fill(Rect::from_center_size(c, vec2(2.8, 3.0 + 23.0 * v) * there), 1.4, ink.alpha(lerp(quiet, 1.0, lit)));
        }
        if now.is_some() && live {
            let line = Rect { max: vec2(line.min.x + few as f32 * BAR, line.max.y), ..line };
            let p = ui.interact(id.with("line"), line.intersect(ui.clip), Sense::Drag);
            if p.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            if let Some(at) = p.pointer.filter(|_| p.held || p.clicked) {
                does = Some(Does::Seek(((at.x - line.min.x) / line.width()).clamp(0.0, 1.0)));
            }
        }
        does
    }

    #[allow(clippy::too_many_arguments)]
    fn poll_piece(&self, ui: &mut Ui, m: &Message, r: Rect, options: &[String], most: u32, right: Option<usize>, ink: Color, live: bool) -> Option<Does> {
        let me = self.me();
        let mine: &[usize] = m.votes.iter().find(|v| v.who == me).map_or(&[], |v| &v.picks);
        let voted = !mine.is_empty();
        let mut does = None;
        let mut y = para(ui, r.min, &m.detail, &TITLE, r.width(), 6.0, ink);
        let how = if right.is_some() { "Quiz" } else if most == 1 { "Choose one" } else { "Choose one or more" };
        y = para(ui, vec2(r.min.x, y + 1.0), how, &SMALL, r.width(), 1.0, ink.alpha(0.7)) + 4.0;
        let people = m.voters().max(1) as f32;
        for (n, o) in options.iter().enumerate() {
            let row = Rect::from_min_size(vec2(r.min.x, y), vec2(r.width(), OPTION - 4.0));
            y += OPTION;
            let on = mine.contains(&n);
            let count = m.chose(n);
            let id = Id::new(("vote", &m.id, n));
            let over = press(ui, id, row, &format!("{o}, {count} votes"), live);
            let part = ui.ctx.animate(id.with("part"), count as f32 / people, Tuning::new(0.42, 1.0)).clamp(0.0, 1.0);
            let t = ui.ctx.animate_bool(id.with("mine"), on, Tuning::new(0.26, 0.8));
            let mut p = ui.painter();
            p.fill(row, 11.0, ink.alpha(0.07 + 0.05 * over.0));
            if part > 0.001 {
                // In a quiz the right one shows once you have chosen.
                let fits = right.is_none() || !voted || right == Some(n);
                let fill = Rect::from_min_size(row.min, vec2((row.width() * part).max(22.0), row.height()));
                p.fill(fill, 11.0, ink.alpha(if fits { 0.17 } else { 0.09 }));
            }
            let c = vec2(row.min.x + 19.0, row.center().y);
            let dot = Rect::from_center_size(c, Vec2::splat(18.0));
            p.stroke(dot, if most == 1 { 9.0 } else { 5.0 }, 1.5, ink.alpha(0.55));
            if t > 0.01 {
                p.fill(dot.scale_from_center(t, t), if most == 1 { 9.0 } else { 5.0 }, ink);
                p.icon(c, 13.0 * t.clamp(0.0, 1.0), Icon::Check, if ink == INK { Color::WHITE } else { INK });
            }
            let number = ui.layout_text(&crate::model::many(count as u64), &TITLE);
            let mark = right.filter(|_| voted).map(|x| if x == n { Some(Icon::Check) } else if on { Some(Icon::Close) } else { None }).unwrap_or(None);
            let l = fit(ui, o, &TextStyle::new(14.0), row.width() - 58.0 - number.size.x - if mark.is_some() { 20.0 } else { 0.0 });
            let mut p = ui.painter();
            p.text(vec2(row.min.x + 38.0, c.y - l.size.y * 0.5), &l, ink);
            p.text(vec2(row.max.x - 12.0 - number.size.x, c.y - number.size.y * 0.5), &number, ink.alpha(if count > 0 { 0.85 } else { 0.4 }));
            if let Some(mark) = mark {
                p.icon(vec2(row.max.x - 26.0 - number.size.x, c.y), 14.0, mark, ink.alpha(0.85));
            }
            // A quiz takes one answer and keeps it.
            if over.1 && !(right.is_some() && voted) {
                let mut picks: Vec<usize> = if most == 1 { Vec::new() } else { mine.to_vec() };
                if on {
                    picks.retain(|p| *p != n);
                } else if most > 1 && picks.len() >= most as usize {
                    continue;
                } else {
                    picks.push(n);
                }
                does = Some(Does::Vote(picks));
            }
        }
        let says = match m.voters() {
            0 => "No votes yet".into(),
            1 => "1 person voted".into(),
            n => format!("{} people voted", crate::model::many(n as u64)),
        };
        let l = ui.layout_text(&says, &SMALL);
        let b = Rect::from_min_size(vec2(r.min.x + 2.0, y + 3.0), l.size);
        let over = if m.votes.is_empty() || m.votes.iter().any(|v| v.who.is_empty()) { (0.0, false) } else { press(ui, Id::new(("votes", &m.id)), b.expand(4.0), "View votes", live) };
        ui.painter().text(b.min, &l, ink.alpha(0.7 + 0.3 * over.0));
        if over.1 { Some(Does::Votes) } else { does }
    }

    /// The small pictures of places and pages are read when they come into
    /// view.
    pub(super) fn look_small(&mut self, ctx: &mut Context, m: &Message) {
        let (More::Place { picture, .. } | More::Link { picture, .. }) = &m.more else { return };
        self.media.seen.insert(m.id.clone(), ctx.time);
        if picture.is_empty() || self.small.contains_key(&m.id) || self.media.failed.contains(&m.id) {
            return;
        }
        // The one nobody looked at for longest makes room.
        if self.small.len() >= SMALL_ONES {
            let old = self.small.keys().min_by(|a, b| self.media.seen.get(*a).unwrap_or(&0.0).total_cmp(self.media.seen.get(*b).unwrap_or(&0.0))).cloned();
            self.trash.extend(old.and_then(|id| self.small.remove(&id)).map(|s| s.0));
        }
        // They are tiny, this takes less than a millisecond.
        let Some(p) = image::load_from_memory(picture).ok().map(|p| if p.width() > 700 { p.thumbnail(700, 700) } else { p }.to_rgba8()) else {
            self.media.failed.insert(m.id.clone());
            return;
        };
        let shape = p.width() as f32 / p.height().max(1) as f32;
        let i = ctx.add_image(p.width(), p.height(), p.into_raw());
        self.small.insert(m.id.clone(), (i, shape));
    }
}

fn cards(ui: &mut Ui, m: &Message, r: Rect, all: &[Card], ink: Color, live: bool) -> Option<Does> {
    let mut does = None;
    for (n, c) in all.iter().take(CARDS).enumerate() {
        let row = Rect::from_min_size(r.min + vec2(0.0, PERSON * n as f32), vec2(r.width(), PERSON - 6.0));
        let phone = c.phones.first().cloned().unwrap_or_default();
        let color = talk::color_of(&phone);
        let face = Rect::from_center_size(vec2(row.min.x + 18.0, row.center().y), Vec2::splat(36.0));
        let letter = ui.layout_text(&c.name.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default(), &TextStyle::new(16.0).weight(Weight::Semibold));
        let mut p = ui.painter();
        p.fill(face, Corner::Capsule, color);
        p.text(face.center() - letter.size * 0.5, &letter, INK);
        let mut end = row.max.x;
        if !phone.is_empty() {
            let b = Rect::from_center_size(vec2(end - 17.0, row.center().y), Vec2::splat(34.0));
            let over = press(ui, Id::new(("card", &m.id, n)), b, &format!("Message {}", c.name), live);
            let mut p = ui.painter();
            p.fill(b, Corner::Capsule, ink.alpha(0.1 + 0.1 * over.0));
            p.icon(b.center(), 17.0, Icon::Chat, ink);
            if over.1 {
                does = Some(Does::Talk(c.clone(), phone.clone()));
            }
            end -= 42.0;
        }
        let x = row.min.x + 46.0;
        let a = fit(ui, if c.name.is_empty() { "Contact" } else { &c.name }, &TITLE, end - x);
        let b = fit(ui, &if phone.is_empty() { "No number".to_string() } else { format!("+{phone}") }, &SMALL, end - x);
        let mut p = ui.painter();
        p.text(vec2(x, row.min.y + 1.0), &a, ink);
        p.text(vec2(x, row.min.y + 21.0), &b, ink.alpha(0.7));
    }
    if all.len() > CARDS {
        let l = ui.layout_text(&format!("and {} more", all.len() - CARDS), &SMALL);
        ui.painter().text(vec2(r.min.x, r.min.y + PERSON * CARDS as f32), &l, ink.alpha(0.7));
    }
    does
}

/// Something in a message that can be clicked: how far the mouse is over it,
/// and whether it was clicked.
fn press(ui: &mut Ui, id: Id, r: Rect, name: &str, live: bool) -> (f32, bool) {
    let hit = r.intersect(ui.clip);
    if !live || !hit.is_positive() {
        return (0.0, false);
    }
    let p = ui.interact(id, hit, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, r) {
        n.label(name);
    }
    if p.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let focus = ui.ctx.shows_focus(id);
    if focus {
        ui.painter().stroke(r.expand(2.0), 12.0, 2.0, Color::WHITE);
    }
    (ui.ctx.animate_bool(id.with("over"), p.hovered || focus, Tuning::SNAP), p.clicked)
}

/// Text in several lines, no more than `lines`. Returns where it ends.
fn para(ui: &mut Ui, at: Vec2, text: &str, style: &TextStyle, w: f32, lines: f32, color: Color) -> f32 {
    if text.is_empty() {
        return at.y;
    }
    let most = style.size * 1.45 * lines;
    let mut l = ui.layout_text(text, &style.wrap(w));
    if l.size.y > most {
        // As many words as fit, found in a few steps.
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut most_of = |count: usize, part: &dyn Fn(usize) -> String| {
            let (mut a, mut b) = (0, count);
            while a + 1 < b {
                let mid = (a + b) / 2;
                if ui.layout_text(&part(mid), &style.wrap(w)).size.y <= most { a = mid } else { b = mid }
            }
            (a, ui.layout_text(&part(a), &style.wrap(w)))
        };
        let (n, cut) = most_of(words.len(), &|n| words[..n].join(" ") + "…");
        l = if n > 0 {
            cut
        } else {
            // One long word, such as an address: as many letters as fit.
            most_of(text.chars().count(), &|n| text.chars().take(n).collect::<String>() + "…").1
        };
    }
    ui.painter().text(at, &l, color);
    at.y + l.size.y
}

/// The map in the browser, at this place.
pub fn map(lat: f64, long: f64) -> String {
    format!("https://www.openstreetmap.org/?mlat={lat:.6}&mlon={long:.6}#map=16/{lat:.6}/{long:.6}")
}

/// Whether this app draws these itself, so they need no other words.
pub fn draws(m: &Message) -> bool {
    m.kind != Kind::Deleted && matches!(m.more, More::Voice { .. } | More::Poll { .. } | More::Cards(_) | More::Place { .. } | More::Event { .. } | More::Link { .. } | More::Pack { .. })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_fit_the_room() {
        assert_eq!(bars(&[0, 100, 50, 0], 2), [1.0, 0.5]);
        assert_eq!(bars(&[100, 0], 4), [1.0, 1.0, 0.0, 0.0]);
        assert_eq!(bars(&[], 3).len(), 3);
        assert_eq!(bars(&[10; 64], 200).len(), 200);
    }

    #[test]
    fn sites_and_maps() {
        assert_eq!(site("https://www.a.example/b?c"), "a.example");
        assert_eq!(map(52.5, -1.25), "https://www.openstreetmap.org/?mlat=52.500000&mlon=-1.250000#map=16/52.500000/-1.250000");
    }
}
