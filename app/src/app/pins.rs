//! Pinned messages: a line below the name of the chat that goes to them.

use glass_kit::prelude::*;

use super::Pools;
use crate::model::{Ask, Message};

/// How high the line is when it is there.
pub const BAR: f32 = 38.0;
const WEEK: i64 = 7 * 86_400_000;

impl Pools {
    pub(super) fn pin_message(&mut self, k: usize, m: &Message) {
        let now = super::talk::now();
        let on = m.pinned <= now;
        let until = if on { now + WEEK } else { 0 };
        let mut m = m.clone();
        m.pinned = until;
        let c = &mut self.chats[k];
        if let Some(i) = c.find(&m.id) {
            c.messages[i].m.pinned = until;
        }
        c.pins.retain(|p| p.id != m.id);
        if on {
            c.pins.insert(0, m.clone());
        }
        c.pin_at = 0;
        self.ask(Ask::PinMessage { chat: m.chat, id: m.id, on });
    }

    pub(super) fn pins_came(&mut self, k: usize, list: Vec<Message>) {
        let c = &mut self.chats[k];
        for m in &mut c.messages {
            m.m.pinned = list.iter().find(|p| p.id == m.id).map_or(0, |p| p.pinned);
        }
        (c.pins, c.pin_at) = (list, 0);
    }

    /// Returns how much room it takes.
    pub(super) fn pin_bar(&mut self, ui: &mut Ui, shell: &mut Shell, area: Rect, k: usize) -> f32 {
        let now = super::talk::now();
        let c = &self.chats[k];
        let on = c.pins.iter().any(|p| p.pinned > now);
        let t = ui.ctx.animate_bool(Id::new(("pins", &c.row.id)), on, Tuning::new(0.32, 1.0)).clamp(0.0, 1.0);
        if t < 0.01 || !on {
            return BAR * t;
        }
        let pins: Vec<&Message> = c.pins.iter().filter(|p| p.pinned > now).collect();
        let at = c.pin_at % pins.len();
        let m = pins[at].clone();
        let r = Rect::from_min_size(area.min, vec2(area.width(), 32.0));
        let id = Id::new(("pinned", k));
        let press = ui.interact(id, r, Sense::Click);
        ui.ctx.focusable(id);
        let says = m.brief();
        if let Some(n) = ui.access(id, Role::Button, r) {
            n.label(format!("Pinned: {says}"));
        }
        if press.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let over = ui.ctx.animate_bool(id.with("over"), press.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
        let whole = ui.opacity;
        ui.opacity *= smoothstep(0.4, 1.0, t);
        let count = if pins.len() > 1 { format!("{} of {}", at + 1, pins.len()) } else { String::new() };
        let c = ui.layout_text(&count, &TextStyle::new(12.0));
        let l = fit(ui, &crate::format::Rich::new(&says).text, &TextStyle::new(13.0), r.width() - 52.0 - c.size.x);
        let mut p = ui.painter();
        p.fill(r, 16.0, Color::white(0.10 + 0.07 * over));
        p.icon(vec2(r.min.x + 18.0, r.center().y), 14.0, Icon::Pin, Color::white(0.85));
        p.text(vec2(r.min.x + 34.0, r.center().y - l.size.y * 0.5), &l, Color::white(0.92));
        p.text(vec2(r.max.x - 14.0 - c.size.x, r.center().y - c.size.y * 0.5), &c, Color::white(0.7));
        ui.opacity = whole;
        if press.clicked {
            self.chats[k].pin_at = at + 1;
            self.go_to(ui.ctx, shell, &m.chat, &m.id);
        }
        BAR * t
    }
}
