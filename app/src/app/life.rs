//! What happens in chats by itself: somebody types, a message arrives, a drop
//! swells and comes forward. And the made-up people who do that in this test.

use std::time::Duration;

use glass_kit::prelude::*;

use super::{Pools, Quote, people};
use crate::model::{Message, Status};

/// A message on its way from where it was written to its place.
pub struct Fresh {
    pub who: usize,
    pub i: usize,
    /// From 0 to 1.
    pub way: Spring,
    /// It grows out of the three dots. Otherwise out of the writing field if
    /// it is your own, or it comes from below.
    pub dots: bool,
}

/// What a made-up person does next, and when.
pub struct Plan {
    at: f64,
    who: usize,
    does: Does,
}

#[derive(Clone, Copy)]
enum Does {
    /// Your message reaches them.
    Gets,
    /// They read it and start typing.
    Types,
    Says(&'static str),
}

const ANSWERS: [&str; 6] = [
    "Sounds good",
    "Ha, I was about to write the same",
    "Give me ten minutes",
    "Yes! See you there",
    "Can you send me the address again?",
    "Perfect, thank you",
];
const NEWS: [(usize, &str); 8] = [
    (4, "The doors open at six"),
    (8, "Found your scarf in the hall"),
    (11, "Are you home tonight?"),
    (2, "Landed, all good"),
    (9, "Studio is free tomorrow"),
    (1, "Who has the long rope?"),
    (5, "New shoes. They hurt."),
    (12, "Coffee this week?"),
];
/// How a new message comes. The others make room in the same way, so the
/// space between them never changes.
pub const NEW: Tuning = Tuning::new(0.44, 0.84);
/// Seconds somebody types.
const TYPES: f64 = 2.2;
/// Between two people who write by themselves.
const PAUSE: f64 = 9.0;

impl Pools {
    /// A made-up person wrote something.
    pub fn receive(&mut self, ctx: &mut Context, k: usize, text: &str) {
        let from = if !self.group[k] { self.chats[k].row.id.clone() } else if k == 1 { "Ines".into() } else { "June".into() };
        self.count_new += 1;
        let m = people::message(&self.chats[k], &from, text, self.count_new);
        self.came(ctx, m);
    }

    /// A made-up person sent photos.
    pub fn album(&mut self, ctx: &mut Context, k: usize, from: &str, count: usize) {
        for n in 0..count {
            self.count_new += 1;
            let id = format!("new {}", self.count_new);
            self.pictures.insert(id.clone(), self.scenes[n % self.scenes.len()]);
            let m = people::message(&self.chats[k], from, "", self.count_new);
            self.came(ctx, Message { id, kind: crate::model::Kind::Photo, ..m });
        }
    }

    /// There is a new message, your own or of somebody else, or one that was
    /// there has changed.
    pub fn came(&mut self, ctx: &mut Context, m: Message) {
        self.wiped_wakes(&m.chat);
        let k = self.chat_or_new(&m.chat);
        let (own, open) = (m.own, self.flow.wide[k] > 0.0);
        let late = m.time < self.chats[k].row.last - 120_000;
        let deleted = m.kind == crate::model::Kind::Deleted;
        self.types(ctx, k, &m.sender.clone(), false);
        // Changes of old messages that are not in the window are on the disk.
        if self.chats[k].have == super::talk::Have::Nothing && (deleted || late) {
            return;
        }
        let before = self.last_status(k);
        let text = self.chats[k].find(&m.id).map(|i| (self.chats[k].messages[i].text.clone(), self.chats[k].messages[i].kind));
        let (i, new) = self.chats[k].put(m);
        if new {
            self.lifted_by(k, i, 1);
        }
        ctx.request_repaint();
        if !new {
            let m = &self.chats[k].messages[i];
            if text.is_some_and(|t| t != (m.text.clone(), m.kind)) {
                self.changed[k] = Some(i);
            }
            return;
        }
        if own {
            self.word[k] = (before.unwrap_or(Status::Read), Spring::new(1.0));
        }
        let last = i + 1 == self.chats[k].messages.len();
        for f in self.fresh.iter_mut().filter(|f| f.who == k && f.i >= i) {
            f.i += 1;
        }
        if self.group[k] && !own {
            self.refresh(k);
        }
        if open {
            if last && !ctx.theme.reduce_motion {
                self.fresh.push(Fresh { who: k, i, way: Spring::new(0.0), dots: !own && self.dots[k].value > 0.5 });
            }
        } else if !own && !self.flow.hidden[k] {
            // It swells once, and once more if it still does.
            self.bump[k].velocity += 2.7;
        }
        if !own {
            self.chats[k].row.unread += 1;
            if open {
                self.seen(k);
            }
        }
        // Who was archived stays there.
        if self.chats[k].row.archived && !own && !self.keep_archived {
            self.chats[k].row.archived = false;
            self.hide_some();
        }
        if !self.flow.hidden[k] {
            self.forward.push((k, ctx.time));
        }
    }

    fn last_status(&self, k: usize) -> Option<Status> {
        self.chats[k].messages.iter().rfind(|m| m.own).map(|m| m.status)
    }

    /// Your messages have come further.
    pub fn set_status(&mut self, k: usize, ids: &[String], status: Status) {
        let before = self.last_status(k);
        for id in ids {
            if let Some(i) = self.chats[k].find(id) {
                let m = &mut self.chats[k].messages[i].m;
                // One that failed can still get anywhere.
                if status > m.status || (status == Status::Failed && m.status == Status::Waiting) {
                    m.status = status;
                }
            }
        }
        self.chats[k].version = self.chats[k].version.wrapping_add(1);
        let after = self.last_status(k);
        if let Some(b) = before.filter(|_| before != after) {
            self.word[k] = (b, Spring::new(0.0));
        }
    }

    pub(super) fn answer_later(&mut self, ctx: &Context, k: usize) {
        if self.alive {
            self.plans.retain(|p| p.who != k);
            for (after, does) in [(0.7, Does::Gets), (1.8, Does::Types), (1.8 + TYPES, Does::Says(ANSWERS[self.said_count % ANSWERS.len()]))] {
                self.plans.push(Plan { at: ctx.time + after, who: k, does });
            }
        }
    }

    /// A made-up person starts typing.
    pub fn starts_typing(&mut self, k: usize) {
        self.chats[k].typing = vec![if self.group[k] { "June".into() } else { self.chats[k].row.id.clone() }];
    }

    fn all_own(&mut self, k: usize, status: Status) {
        let ids: Vec<String> = self.chats[k].messages.iter().rev().take(8).filter(|m| m.own).map(|m| m.id.clone()).collect();
        self.set_status(k, &ids, status);
    }

    /// The made-up people do what they planned.
    pub(super) fn people_act(&mut self, ctx: &mut Context) {
        if self.alive && self.show.is_none() && ctx.time > self.next_news {
            // Not the one you are talking to, and nobody writes endlessly.
            let there = self.chats.len();
            let free = (0..NEWS.len()).map(|n| NEWS[(self.news + n) % NEWS.len()]).find(|(k, _)| {
                *k < there && self.chats[*k].row.unread < 3 && self.chats[*k].typing.is_empty() && self.shown.focus != Some(*k)
            });
            if let Some((who, says)) = free.filter(|_| self.next_news > 0.0) {
                self.news += 1;
                self.plans.push(Plan { at: ctx.time, who, does: Does::Types });
                self.plans.push(Plan { at: ctx.time + TYPES, who, does: Does::Says(says) });
            }
            self.next_news = ctx.time + PAUSE;
        }
        while let Some(n) = self.plans.iter().position(|p| p.at <= ctx.time) {
            let p = self.plans.remove(n);
            match p.does {
                Does::Gets => self.all_own(p.who, Status::Delivered),
                Does::Types => {
                    self.all_own(p.who, Status::Read);
                    self.starts_typing(p.who);
                }
                Does::Says(text) => {
                    self.chats[p.who].typing.clear();
                    self.receive(ctx, p.who, text);
                }
            }
        }
        let next = self.plans.iter().map(|p| p.at).chain(self.alive.then_some(self.next_news)).reduce(f64::min);
        if let Some(at) = next {
            ctx.request_repaint_after(Duration::from_secs_f64((at - ctx.time).clamp(0.001, 60.0)));
        }
    }

    pub(super) fn quiet(&mut self) {
        self.plans.clear();
        self.chats.iter_mut().for_each(|c| c.typing.clear());
    }

    /// Moves everything in this file on. Returns whether it still moves.
    pub(super) fn live(&mut self, ctx: &Context, dt: f32) -> bool {
        let calm = ctx.theme.reduce_motion;
        let mut moving = false;
        for k in 0..self.chats.len() {
            let typing = !self.chats[k].typing.is_empty();
            moving |= self.dots[k].step(typing as u8 as f32, ctx.tuning(Tuning::new(0.4, 0.8)), dt) || typing;
            // Swells once when something new comes, breathes while typing.
            self.swell[k] = 1.0;
            if calm {
                continue;
            }
            self.swell[k] += 0.05 * self.dots[k].value * (ctx.time * 4.1).sin() as f32;
            moving |= self.bump[k].step(0.0, Tuning::new(0.62, 0.46), dt);
            self.swell[k] += self.bump[k].value;
            let q = &mut self.quotes[k];
            let speed = if q.on { Tuning::new(0.40, 0.84) } else { Tuning::new(0.24, 1.0) };
            moving |= q.open.step(q.on as u8 as f32, speed, dt);
            moving |= q.way.step(1.0, Tuning::new(0.42, 0.86), dt);
        }
        if calm {
            for q in &mut self.quotes {
                q.open.set(q.on as u8 as f32);
                q.way.set(1.0);
            }
            self.fresh.clear();
        }
        self.fresh.retain_mut(|f| f.way.step(1.0, NEW, dt));
        moving | !self.fresh.is_empty()
    }

    /// Who wrote last comes forward, but never while the mouse is near a
    /// drop, so you do not click the wrong one. Returns whether places changed.
    pub(super) fn come_forward(&mut self, ctx: &mut Context) -> bool {
        let Some(&(k, since)) = self.forward.first() else { return false };
        // First it swells, then it goes.
        let left = since + 0.6 - ctx.time;
        if left > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
            return false;
        }
        let near = |p: Vec2| {
            self.flow.blobs.iter().any(|b| b.opened() < 0.5 && b.size() > 8.0 && (b.head() - p).length() < b.size() * 0.5 + 34.0)
        };
        if self.drag.is_some() || ctx.input.pointer.is_some_and(near) {
            return false;
        }
        self.forward.remove(0);
        self.said_count += 1;
        self.said[k] = self.said_count;
        self.flow.bring_forward(k, &self.said)
    }

    /// Answers this message in the chat `k`. A copy of it goes to the
    /// writing field from where its words are.
    pub fn reply(&mut self, k: usize, m: Message, from: Vec2) {
        self.quote_off(k);
        let open = self.quotes[k].open;
        self.quotes[k] = Quote { m, on: true, edit: false, before: String::new(), open, way: Spring::new(0.0), from };
        self.write = Some(k);
    }
}
