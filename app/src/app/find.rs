//! The search button and the field it stretches into. A sheet of glass of its
//! own: it never runs together with the drops.

use glass_kit::prelude::*;
use glass_kit::rust_glass::accessibility::Role;

use super::people::INK;
use super::{Pools, flow, tap};

#[derive(Default)]
pub struct Find {
    pub on: bool,
    pub text: String,
    /// 0 for the button, 1 for the field.
    pub wide: Spring,
    /// Gets the keyboard next.
    pub focus: bool,
    /// Only these chats.
    pub(super) filter: Option<Filter>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Filter {
    Unread,
    Favorites,
    Groups,
    Archived,
}

const FILTERS: [(Filter, &str); 4] = [(Filter::Unread, "Unread"), (Filter::Favorites, "Favorites"), (Filter::Groups, "Groups"), (Filter::Archived, "Archived")];

/// Small letters without accents, so "tomas" finds Tomás.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

impl Pools {
    pub fn find_open(&mut self) {
        self.board_close();
        self.find.on = true;
        self.find.focus = true;
        self.dirty = true;
    }
    pub fn find_close(&mut self) {
        self.list.close();
        if self.find.on {
            self.find.on = false;
            self.find.text.clear();
            self.find.filter = None;
            self.dirty = true;
        }
    }

    /// Who the text in the field fits, or nothing while it is empty.
    pub(crate) fn found(&self) -> Option<Vec<bool>> {
        let text = plain(self.find.text.trim());
        if !self.find.on || (text.is_empty() && self.find.filter.is_none()) {
            return None;
        }
        let kind = |k: usize| {
            let r = &self.chats[k].row;
            match self.find.filter {
                None => true,
                Some(Filter::Unread) => r.unread > 0 || r.marked,
                Some(Filter::Favorites) => r.favorite,
                Some(Filter::Groups) => r.group,
                Some(Filter::Archived) => r.archived,
            }
        };
        // Three digits at least, fewer are in nearly every number.
        let number = super::pick::part_of_number(&text).filter(|d| d.len() >= 3);
        let numbered = |k: usize| number.as_ref().is_some_and(|d| self.number_of(k).contains(d));
        let named = |k: usize| plain(&self.chats[k].name).contains(&text) || numbered(k);
        let says = |k: usize| self.list.has(self.chats[k].id());
        // Who has that name or number, then who said it.
        let mut who: Vec<usize> = (0..self.chats.len()).filter(|k| !self.chats[*k].gone && self.chats[*k].row.id != crate::model::STATUS && !self.chats[*k].row.locked && kind(*k) && (named(*k) || says(*k))).collect();
        who.sort_by_key(|k| (!named(*k), self.flow.slot[*k]));
        let mut out = vec![false; self.chats.len()];
        who.iter().take(flow::MOST_FOUND).for_each(|k| out[*k] = true);
        Some(out)
    }

    /// The digits of the number of whom a chat is with, empty for a group.
    fn number_of(&self, k: usize) -> &str {
        let id = self.chats[k].id();
        match self.people.get(id) {
            Some(p) if !p.phone.is_empty() => &p.phone,
            _ => id.strip_suffix("@s.whatsapp.net").unwrap_or(""),
        }
    }

    /// The kinds of chats, on a sheet of glass beside the field.
    fn filters(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize, field: Rect, t: f32) {
        let on = self.find.on && !self.calls_on() && (self.find.text.is_empty() || self.find.filter.is_some());
        let come = ctx.animate_bool(Id::new("filters"), on, if on { Tuning::new(0.40, 0.86) } else { Tuning::new(0.22, 1.0) });
        if come < 0.02 || t < 0.5 {
            return;
        }
        let style = TextStyle::new(13.5).weight(Weight::Medium);
        let words: Vec<_> = FILTERS.iter().map(|f| ctx.text.layout(f.1, &style)).collect();
        let width = words.iter().map(|w| w.size.x + 26.0).sum::<f32>() + 12.0;
        // It comes out from behind the field.
        let end = field.min.x - 10.0;
        let r = Rect { min: vec2(end - width * come.max(0.2), field.min.y), max: vec2(end, field.max.y) };
        let mut m = shell.tune.control();
        m.blur += 2.2;
        let mut g = Glass::new(r, Corner::Capsule, m).presence(smoothstep(0.0, 0.5, come));
        g.shapes[0].tint = Some(super::water::DARK.alpha(0.6));
        ctx.prepare_glass(Id::new("filter glass"), &mut g, false);
        let area = shell.area(ctx);
        ctx.painter(layer, area).glass(&g);
        let mut ui = Ui::new(ctx, layer, Id::new("filter words"), r);
        ui.surface = Surface::Glass { dark: 1.0 };
        ui.opacity = ((come - 0.5) * 2.0).clamp(0.0, 1.0);
        (ui.enabled, ui.clip) = (on, r);
        let mut x = r.max.x - width + 6.0;
        for ((filter, name), word) in FILTERS.iter().zip(&words) {
            let c = Rect::from_min_size(vec2(x, r.min.y + 6.0), vec2(word.size.x + 26.0, r.height() - 12.0));
            x = c.max.x;
            let id = Id::new(("filter", *name));
            let press = ui.interact(id, c, Sense::Click);
            ui.ctx.focusable(id);
            if let Some(n) = ui.access(id, Role::Button, c) {
                n.label(format!("Only {name}"));
            }
            if press.hovered {
                ui.ctx.cursor = Cursor::Pointer;
            }
            let picked = self.find.filter == Some(*filter);
            let over = ui.ctx.animate_bool(id.with("over"), press.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
            let lit = ui.ctx.animate_bool(id.with("lit"), picked, Tuning::SNAP).clamp(0.0, 1.0);
            let mut p = ui.painter();
            p.fill(c, Corner::Capsule, Color::white(0.12 * over * (1.0 - lit)));
            p.fill(c, Corner::Capsule, super::people::MILK.alpha(lit));
            p.text_centered(c, word, Color::WHITE.lerp(INK, lit), 1.0);
            if press.clicked {
                self.find.filter = (!picked).then_some(*filter);
                self.find.focus = true;
                self.dirty = true;
                ui.ctx.request_repaint();
            }
        }
    }

    /// `t` is how much the bars are there at all.
    pub(super) fn find_bar(&mut self, ctx: &mut Context, shell: &mut Shell, layer: usize, r: Rect, t: f32) {
        let w = self.find.wide.value.max(0.0);
        let side = shell.side();
        if !side {
            self.filters(ctx, shell, layer, r, t);
        }
        let r = r.scale_from_center(t, t);
        let mut m = shell.tune.control();
        m.blur += 2.2;
        let mut g = Glass::new(r, Corner::Capsule, m);
        // In the strip the button is like the ones beside it, only the field is glass.
        if side {
            g.presence = smoothstep(0.0, 0.35, w);
        }
        g.shapes[0].tint = Some(super::water::DARK.alpha(0.3 + 0.3 * w.min(1.0)));
        ctx.prepare_glass(Id::new("find glass"), &mut g, false);
        let area = shell.area(ctx);
        ctx.painter(layer, area).glass(&g);

        let id = Id::new("find");
        let live = self.shown.full.is_none();
        let mut ui = Ui::new(ctx, layer, id, r);
        ui.surface = Surface::Glass { dark: 1.0 };
        ui.opacity = ((t - 0.5) * 2.0).clamp(0.0, 1.0);
        ui.enabled = live;
        ui.clip = r;
        let (clear, y) = (Color::TRANSPARENT, r.center().y);
        let glass = vec2(r.min.x + (r.width() * 0.5).min(24.0), y);
        if !self.find.on {
            if tap(&mut ui, id, glass, 44.0, Icon::Search, "Search", clear, Color::WHITE) && live {
                self.find_open();
                ui.ctx.request_repaint();
            }
            return;
        }
        ui.painter().icon(glass, 20.0, Icon::Search, Color::WHITE);
        let seen = ((w - 0.5) * 2.0).clamp(0.0, 1.0);
        ui.opacity *= seen;
        // Enter in the field of a chat sends, and opens nobody. The field here
        // lets go of the keyboard at Enter, so look before it does.
        let (held, enter) = (ui.ctx.focused(), ui.ctx.input.key(Key::Enter));
        let escape = ui.ctx.input.key(Key::Escape);
        let tall = ui.ctx.theme.control_height;
        // The star is there until something is typed, and nothing lies below it.
        let star = self.find.text.is_empty() && !self.calls_on();
        let (left, right) = (r.min.x + 44.0, r.max.x - if star { 84.0 } else { 44.0 });
        let mut text = Ui::new(ui.ctx, layer, id.with("in"), Rect { min: vec2(left, y - tall * 0.5), max: vec2(right.max(left + 8.0), y + tall * 0.5) });
        (text.surface, text.opacity, text.clip) = (ui.surface, ui.opacity, r);
        let before = self.find.text.clone();
        let e = text.add(TextEdit::new(&mut self.find.text).bare().width((right - left - 4.0).max(8.0)));
        let enter = enter && (held.is_none() || held == Some(e.id));
        if let Some(n) = text.access(id.with("label"), Role::Label, e.rect) {
            n.label("Find a chat or a message");
        }
        if self.find.text.is_empty() {
            let style = TextStyle::new(ui.ctx.theme.body_size);
            let mut l = ui.layout_text(if self.calls_on() { "Find someone to call" } else { "Find chats and messages" }, &style);
            // By how wide it will be, so the words do not change on the way.
            let whole = if side { r.width() } else { super::flow::search_field(shell.sheet_at, 1.0).width() };
            if l.size.x > whole - 44.0 - (r.max.x - right) {
                l = ui.layout_text("Search", &style);
            }
            ui.painter().text(vec2(left + 1.0, y - l.size.y * 0.5), &l, Color::white(0.74));
        }
        if self.find.text != before {
            self.dirty = true;
            let text = self.find.text.trim().to_string();
            if text.chars().count() > 1 && !self.calls_on() {
                self.list_open(super::list::What::Text(text), r);
            } else {
                self.list.close();
            }
            ui.ctx.request_repaint();
        }
        if std::mem::take(&mut self.find.focus) {
            ui.ctx.set_focus(Some(e.id));
            ui.ctx.request_repaint();
        }
        if star && self.find.text.is_empty() && tap(&mut ui, id.with("starred"), vec2(r.max.x - 62.0, y), 38.0, Icon::Star, "Starred messages", clear, Color::WHITE) {
            self.list_open(super::list::What::Starred, r);
            ui.ctx.request_repaint();
        }
        let close = tap(&mut ui, id.with("close"), vec2(r.max.x - 24.0, y), 38.0, Icon::Close, "Close search", clear, Color::WHITE);
        let found = self.found();
        let nobody = found.as_ref().is_some_and(|f| !f.contains(&true)) && !self.list.on();
        let says = nobody.then(|| {
            match self.find.filter {
                Some(Filter::Unread) if self.find.text.is_empty() => "No unread chats",
                Some(Filter::Favorites) if self.find.text.is_empty() => "No favorites yet. Add them on your phone.",
                Some(Filter::Groups) if self.find.text.is_empty() => "No groups yet",
                Some(Filter::Archived) if self.find.text.is_empty() => "No archived chats",
                _ => "No results",
            }
            .to_string()
        });
        if let Some((says, t)) = super::trade::said(ctx, Id::new("nobody"), says) {
            let seen = seen * t;
            let l = ctx.text.layout(&says, &TextStyle::new(15.0).weight(Weight::Semibold));
            let c = if shell.side() { shell.sheet_at.center() } else { shell.body.center() };
            let at = Rect::from_center_size(c + vec2(0.0, 8.0 * (1.0 - t)), l.size);
            let mut p = ctx.painter(layer, Rect::EVERYTHING);
            p.shadow(at.expand(4.0), Corner::Capsule, 10.0, INK.alpha(0.5 * seen));
            p.text(at.min, &l, Color::white(seen));
        }
        if close || (escape && live) {
            self.find_close();
            ctx.set_focus(None);
            ctx.request_repaint();
        } else if enter && let Some(k) = found.and_then(|f| (0..f.len()).filter(|k| f[*k]).min_by_key(|k| self.flow.slot[*k])) {
            ctx.set_focus(None);
            self.open(ctx, shell, k);
            ctx.request_repaint();
        }
    }
}
