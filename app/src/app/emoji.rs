//! The emoji beside the writing field, and the stickers that were used here.

use glass_kit::prelude::*;

use super::Pools;
use super::panel::Panel;
use crate::model::{Ask, Kind, Message, Pack};

const ACROSS: usize = 8;
const CELL: f32 = 38.0;
const ALL: [&str; 64] = [
    "😀", "😂", "🤣", "😊", "😍", "🥰", "😘", "😉", "😎", "🤔", "🙄", "😅", "😭", "😢", "😡", "😱", "🥺", "😴", "🤗", "🤯", "🥳", "😇", "🙈", "🤷", "👍", "👎", "👏", "🙏", "💪", "👌",
    "✌️", "🤝", "👋", "🫶", "❤️", "🧡", "💛", "💚", "💙", "💜", "💔", "✨", "🔥", "🎉", "🎂", "🎁", "⭐", "☀️", "🌙", "🌧️", "🌈", "🌸", "🍕", "☕", "🍺", "🍷", "⚽", "🎧", "🚗", "✈️", "🏠", "⏰", "✅", "❌",
];

/// Not for a chat, but for the answer to a status.
pub const STATUS: usize = usize::MAX - 1;

#[derive(Default)]
pub struct Emoji {
    pub(super) panel: Panel,
    who: usize,
    /// The button it came out of, and where the writing field starts.
    home: Rect,
    top: f32,
    stickers: bool,
    /// The ones in your chats, the newest first.
    pub all: Vec<Message>,
    /// The packs that are kept here.
    pub packs: Vec<Pack>,
    /// Which of them is shown, by its id. Nothing: the ones from your chats.
    pack: Option<String>,
    /// An address is typed for another one.
    adds: bool,
    /// One that was just taken out, until that can't be undone any more.
    pub dropped: Option<(usize, Pack)>,
    text: String,
    focus: bool,
}

/// What was clicked above the stickers.
enum Row {
    Shows(Option<String>),
    Adds,
    /// The address that was typed.
    Address,
    Drops(String),
}

/// Stickers side by side.
const BIG: f32 = CELL * ACROSS as f32 / 4.0;

impl Emoji {
    pub fn open(&mut self, who: usize, home: Rect, top: f32) {
        (self.who, self.home, self.top) = (who, home, top);
        self.panel.open(home);
        (self.stickers, self.adds) = (false, false);
    }
}

impl Pools {
    pub(super) fn emoji(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // For a reaction there is no chat to write in.
        let status = self.emoji.who == STATUS;
        let react = self.emoji.who == usize::MAX || status;
        if !self.emoji.panel.there() || (!react && self.emoji.who >= self.chats.len()) {
            return;
        }
        let tabs = if react { 0.0 } else { 42.0 };
        let size = vec2(CELL * ACROSS as f32, CELL * ALL.len().div_ceil(ACROSS) as f32 + tabs) + Vec2::splat(44.0);
        let (home, body) = (self.emoji.home, shell.room(ctx));
        let x = (home.max.x - size.x).min(body.max.x - size.x - 12.0).max(body.min.x + 12.0);
        let target = Rect::from_min_size(vec2(x, (self.emoji.top - 10.0 - size.y).max(body.min.y + 12.0)), size);
        let mut picked = None;
        let mut sticker = None;
        let mut panel = std::mem::take(&mut self.emoji.panel);
        let on = self.emoji.stickers && !react;
        let mut turn = None;
        let mut does = None;
        panel.show(ctx, shell, "emoji", target, false, |ui, _| {
            if !react {
                turn = super::form::choose(ui, "emoji or stickers", &["Emoji", "Stickers"], on as usize);
            }
            // The grid and the stickers take each other's place; the pills stay.
            super::trade::trade(ui, Id::new("emoji panel"), on, vec2(if on { 26.0 } else { -26.0 }, 0.0));
            let start = ui.max_rect.min + vec2(0.0, tabs);
            if on {
                let below = self.pack_row(ui, Rect { min: start, max: ui.max_rect.max }, &mut does);
                if !self.emoji.adds {
                    sticker = self.stickers(ui, below);
                }
                return;
            }
            for (n, e) in ALL.iter().enumerate() {
                let r = Rect::from_min_size(start + vec2((n % ACROSS) as f32, (n / ACROSS) as f32) * CELL, Vec2::splat(CELL));
                let id = Id::new(("emoji", *e));
                let p = ui.interact(id, r, Sense::Click);
                ui.ctx.focusable(id);
                if let Some(n) = ui.access(id, Role::Button, r) {
                    n.label(*e);
                }
                if p.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
                let l = ui.layout_text(e, &TextStyle::new(22.0));
                let mut p2 = ui.painter();
                p2.fill(r.shrink(1.0), 11.0, Color::white(0.16 * over));
                p2.text_centered(r, &l, Color::WHITE, 1.0 + 0.1 * over);
                if p.clicked {
                    picked = Some(*e);
                }
            }
        });
        self.emoji.panel = panel;
        let does_any = does.is_some();
        match does {
            Some(Row::Shows(p)) => (self.emoji.pack, self.emoji.adds) = (p, false),
            Some(Row::Adds) => (self.emoji.adds, self.emoji.focus) = (true, true),
            Some(Row::Address) => match crate::link::packs::pack_in(&self.emoji.text) {
                Some(id) => {
                    self.emoji.text.clear();
                    self.emoji.adds = false;
                    self.pack_fetch(shell, Ask::PackAt(id));
                }
                None => shell.say("That isn't a sticker pack link"),
            },
            Some(Row::Drops(id)) => {
                if let Some(n) = self.emoji.packs.iter().position(|p| p.id == id) {
                    let p = self.emoji.packs.remove(n);
                    self.emoji.pack = None;
                    self.hold(ctx, shell, Ask::DropPack(id), None, None, format!("{} removed", p.name));
                    self.emoji.dropped = Some((n, p));
                }
            }
            None => {}
        }
        if does_any {
            ctx.request_repaint();
        }
        if let Some(n) = turn {
            self.emoji.stickers = n == 1;
            if n == 1 {
                self.stickers_read();
            }
            ctx.request_repaint();
        }
        if let Some(m) = sticker {
            self.emoji.panel.close();
            self.send_sticker(ctx, m);
            ctx.request_repaint();
        }
        if let Some(e) = picked.filter(|_| status) {
            self.look.text.push_str(e);
            self.look.focus = true;
            ctx.request_repaint();
        } else if let Some(e) = picked.filter(|_| react) {
            self.emoji.panel.close();
            if let Some(m) = self.react.panel_for.take() {
                self.react_with(&m, e);
            }
            ctx.request_repaint();
        } else if let Some(e) = picked {
            let k = self.emoji.who;
            self.chats[k].row.draft.push_str(e);
            self.wrote(k, true, ctx.time);
            self.write = Some(k);
            ctx.request_repaint();
        }
    }

    /// The packs side by side, and what belongs to the one that is shown.
    /// Returns the room below.
    fn pack_row(&mut self, ui: &mut Ui, r: Rect, does: &mut Option<Row>) -> Rect {
        const SIZE: f32 = 38.0;
        let count = self.emoji.packs.len() + 2;
        let step = ((r.width() + 6.0) / count as f32).min(SIZE + 6.0);
        let shown = if self.emoji.adds { None } else { Some(self.emoji.pack.clone()) };
        for n in 0..count {
            let c = Rect::from_min_size(r.min + vec2(step * n as f32, 0.0), vec2((step - 6.0).max(12.0), SIZE));
            let pack = n.checked_sub(1).and_then(|n| self.emoji.packs.get(n)).map(|p| (p.id.clone(), p.name.clone(), p.stickers.first().cloned()));
            let (id, name, on) = match &pack {
                Some(p) => (Id::new(("pack", &p.0)), p.1.clone(), shown == Some(Some(p.0.clone()))),
                None if n == 0 => (Id::new("pack recent"), "From your chats".into(), shown == Some(None)),
                None => (Id::new("pack add"), "Add a sticker pack".into(), self.emoji.adds),
            };
            let p = ui.interact(id, c, Sense::Click);
            ui.ctx.focusable(id);
            if let Some(a) = ui.access(id, Role::Button, c) {
                a.label(&name);
                a.toggled(on);
            }
            if p.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            let lit = ui.ctx.animate_bool(id.with("on"), on, Tuning::SNAP).clamp(0.0, 1.0);
            let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
            ui.painter().fill(c, 12.0, Color::white(0.22 * lit + 0.12 * over));
            let first = pack.as_ref().and_then(|p| p.2.clone());
            match (n, first) {
                (_, Some(m)) => {
                    self.look_at(&m, false, ui.ctx.time);
                    if let Some(i) = self.image_of(&m) {
                        ui.painter().image(contain(self.shape(&m), c.shrink(4.0)), 0.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                    }
                }
                (0, _) => ui.painter().icon(c.center(), 20.0, Icon::Clock, Color::WHITE),
                _ => ui.painter().icon(c.center(), 20.0, if pack.is_some() { Icon::Smile } else { Icon::Plus }, Color::WHITE),
            }
            if p.clicked {
                *does = Some(match pack {
                    Some(p) => Row::Shows(Some(p.0)),
                    None if n == 0 => Row::Shows(None),
                    None => Row::Adds,
                });
            }
        }
        let mut top = r.min.y + SIZE + 8.0;
        ui.space((top - ui.next_pos().y).max(0.0));
        // What is below the row of packs comes with the pack that was chosen.
        let came = super::trade::trade(ui, Id::new("sticker pack"), (&self.emoji.pack, self.emoji.adds), vec2(0.0, 10.0));
        top += 10.0 * (1.0 - came);
        if self.emoji.adds {
            super::form::words(ui, "Paste a sticker pack link. It starts with wa.me/stickerpack. You can also click packs that people send you.");
            let e = super::form::line(ui, "pack address", &mut self.emoji.text, "https://wa.me/stickerpack/…", &mut self.emoji.focus);
            let enter = ui.ctx.input.key(Key::Enter) && ui.ctx.focused() == Some(e.id);
            if super::form::main(ui, "Add these stickers", !self.emoji.text.trim().is_empty()) || enter {
                *does = Some(Row::Address);
            }
        } else if let Some(p) = self.emoji.packs.iter().find(|p| Some(&p.id) == self.emoji.pack.as_ref()) {
            let by = if p.by.is_empty() { p.name.clone() } else { format!("{}, by {}", p.name, p.by) };
            let l = fit(ui, &by, &TextStyle::new(12.5), r.width() - 40.0);
            ui.painter().text(vec2(r.min.x + 4.0, top + 4.0), &l, Color::white(0.74));
            if super::tap(ui, Id::new("pack drop"), vec2(r.max.x - 14.0, top + 11.0), 28.0, Icon::Trash, "Remove this pack", Color::TRANSPARENT, Color::white(0.85)) {
                *does = Some(Row::Drops(p.id.clone()));
            }
            // Leave a gap between the pack action and the first scrollable row.
            top += 38.0;
        }
        Rect { min: vec2(r.min.x, top), max: r.max }
    }

    /// Fetches a pack, which takes a moment.
    pub(super) fn pack_fetch(&mut self, shell: &mut Shell, ask: Ask) {
        if self.made_up {
            let stickers = self.chats.iter().flat_map(|c| c.messages.iter()).filter(|m| m.kind == Kind::Sticker && m.media.is_some()).map(|m| m.m.clone()).collect();
            self.emoji.packs.insert(0, Pack { id: format!("made-up {}", self.emoji.packs.len()), name: "By the lake".into(), by: "Maya".into(), stickers });
            shell.say("By the lake was added to your stickers");
        } else {
            shell.say("Loading the stickers");
            self.ask(ask);
        }
    }

    pub(super) fn packs_came(&mut self, ctx: &mut Context, all: Vec<Pack>) {
        self.emoji.packs = all;
        ctx.request_repaint();
    }

    pub(super) fn pack_came(&mut self, ctx: &mut Context, shell: &mut Shell, done: Result<String, String>) {
        shell.say(done.map_or_else(|why| why, |name| format!("{name} was added to your stickers")));
        ctx.request_repaint();
    }

    fn stickers_read(&mut self) {
        if self.made_up {
            let all = self.chats.iter().flat_map(|c| c.messages.iter()).filter(|m| m.kind == Kind::Sticker && m.media.is_some());
            self.emoji.all = all.map(|m| m.m.clone()).collect();
        } else {
            self.look_up_stickers();
            self.ask(Ask::Packs);
        }
    }

    /// The stickers in `r`. Returns the one that was clicked.
    fn stickers(&mut self, ui: &mut Ui, r: Rect) -> Option<Message> {
        let pack = self.emoji.packs.iter().find(|p| Some(&p.id) == self.emoji.pack.as_ref()).map(|p| p.stickers.clone());
        let own = pack.is_none();
        let all = pack.unwrap_or_else(|| std::mem::take(&mut self.emoji.all));
        if all.is_empty() {
            super::form::words(ui, "No stickers yet. Stickers from your chats show up here.");
        }
        let mut hit = None;
        let rows = all.len().div_ceil(4);
        ui.space((r.min.y - ui.next_pos().y).max(0.0));
        ui.spacing = 0.0;
        ScrollArea::new().id("stickers").height(r.height()).fade(8.0, 8.0).show_rows(ui, BIG, rows, |ui, range| {
            for n in range {
                let line = ui.allocate(vec2(ui.max_rect.width(), BIG));
                for (i, m) in all.iter().enumerate().skip(n * 4).take(4) {
                    let c = Rect::from_min_size(line.min + vec2((i % 4) as f32 * BIG, 0.0), Vec2::splat(BIG)).shrink(3.0);
                    let id = Id::new(("sticker", &m.chat, &m.id));
                    let p = ui.interact(id, c.intersect(ui.clip), Sense::Click);
                    ui.ctx.focusable(id);
                    if let Some(a) = ui.access(id, Role::Button, c) {
                        a.label(format!("Send sticker {}", i + 1));
                    }
                    if p.hovered {
                        ui.ctx.cursor = Cursor::Pointer;
                    }
                    let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
                    self.look_at(m, false, ui.ctx.time);
                    if p.hovered {
                        self.clip_look(ui.ctx, m, true);
                    }
                    let mut q = ui.painter();
                    q.fill(c, 14.0, Color::white(0.14 * over));
                    if let Some(i) = self.image_of(m) {
                        q.image(contain(self.shape(m), c.shrink(5.0)), 0.0, i, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                    }
                    if p.clicked {
                        hit = Some(m.clone());
                    }
                }
            }
        });
        if own {
            self.emoji.all = all;
        }
        hit
    }

    fn send_sticker(&mut self, ctx: &mut Context, s: Message) {
        let k = self.emoji.who;
        let Some(file) = s.media.as_ref().and_then(|m| m.file.clone()) else { return };
        let q = &self.quotes[k];
        let to = (q.on && !q.edit).then(|| q.m.clone());
        if to.is_some() {
            self.quote_off(k);
        }
        let m = Message { kind: Kind::Sticker, more: s.more, media: s.media, quote: to.as_ref().map(super::people::quote), ..self.mine(k) };
        self.ask(Ask::SendFile { message: m.clone(), path: file, album: None, answers: to.map(|t| (t.chat, t.id)), once: false });
        self.came(ctx, m);
        self.scroll[k].0 = 0.0;
        self.write = Some(k);
    }
}
