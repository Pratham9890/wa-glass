//! Naming somebody in a group: a list above the field while "@Ma" is typed.

use glass_kit::prelude::*;

use super::panel::Panel;
use super::{Pools, talk};
use crate::model::{ALL, Mention, PersonId};

const LINE: f32 = 42.0;
/// More would hide the messages.
const MOST: usize = 6;

#[derive(Default)]
pub struct Picker {
    panel: Panel,
    who: usize,
    /// Who fits what is typed, and what they are called.
    hits: Vec<(PersonId, String)>,
    at: usize,
    /// Escape was pressed at this text.
    not: Option<String>,
    top: Vec2,
}

impl Picker {
    pub fn close(&mut self) {
        self.panel.close();
    }
}

/// What stands behind the last "@", if that is where somebody is writing.
fn asked(text: &str) -> Option<&str> {
    let at = text.rfind('@')?;
    let word = &text[at + 1..];
    let free = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
    (free && word.chars().count() < 25 && !word.contains('\n') && !word.starts_with(' ')).then_some(word)
}

/// Who is named in this text. `names` are the people of the group.
pub fn named(text: &str, names: &[(PersonId, String)]) -> Vec<Mention> {
    let mut out: Vec<Mention> = Vec::new();
    for (at, _) in text.match_indices('@') {
        if text[..at].chars().next_back().is_some_and(char::is_alphanumeric) {
            continue;
        }
        let rest = &text[at + 1..];
        let fits = |n: &str| !n.is_empty() && rest.starts_with(n) && rest[n.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        // "Ana Maria" before "Ana".
        if let Some((who, name)) = names.iter().filter(|n| fits(&n.1)).max_by_key(|n| n.1.len())
            && !out.iter().any(|m| m.who == *who)
        {
            out.push(Mention { who: who.clone(), name: name.clone() });
        }
    }
    out
}

impl Pools {
    /// Everybody who can be named in this chat.
    fn nameable(&self, k: usize) -> Vec<(PersonId, String)> {
        if !self.group[k] {
            return Vec::new();
        }
        let me = self.me();
        let mut all: Vec<(PersonId, String)> =
            self.chats[k].members.iter().filter(|w| **w != me).map(|w| (w.clone(), talk::name_of(w, &self.people))).collect();
        all.sort_by_key(|a| a.1.to_lowercase());
        all.push((ALL.into(), "all".into()));
        all
    }

    pub(super) fn mentions(&self, k: usize, text: &str) -> Vec<Mention> {
        if text.contains('@') { named(text, &self.nameable(k)) } else { Vec::new() }
    }

    /// Before the field gets its keys: the list may need them.
    pub(super) fn mention_keys(&mut self, ctx: &mut Context, k: usize, top: Vec2) {
        let draft = &self.chats[k].row.draft;
        let typing = self.typing == Some(k) && self.group[k];
        let word = asked(draft).filter(|_| typing && self.mention.not.as_deref() != Some(draft.as_str())).map(str::to_lowercase);
        let hits: Vec<(PersonId, String)> = match &word {
            Some(w) => self.nameable(k).into_iter().filter(|(_, n)| n.to_lowercase().split(' ').any(|p| p.starts_with(w.as_str())) || n.to_lowercase().starts_with(w.as_str())).take(MOST).collect(),
            None => Vec::new(),
        };
        let p = &mut self.mention;
        if hits.is_empty() {
            if p.who == k && p.panel.on {
                p.panel.close();
                ctx.request_repaint();
            }
            return;
        }
        if p.hits != hits {
            p.at = 0;
        }
        (p.hits, p.who, p.top) = (hits, k, top);
        if !p.panel.on {
            p.panel.free = true;
            p.panel.open(Rect::from_min_size(top - vec2(0.0, 30.0), vec2(60.0, 30.0)));
            ctx.request_repaint();
        }
        let n = p.hits.len();
        if ctx.input.take_key(Key::Down) {
            p.at = (p.at + 1) % n;
        } else if ctx.input.take_key(Key::Up) {
            p.at = (p.at + n - 1) % n;
        } else if ctx.input.take_key(Key::Escape) {
            p.not = Some(self.chats[k].row.draft.clone());
            p.panel.close();
        } else if ctx.input.preedit.is_none() && ctx.input.take_key(Key::Enter) {
            self.mention_done(ctx, self.mention.at);
        }
    }

    fn mention_done(&mut self, ctx: &mut Context, n: usize) {
        let k = self.mention.who;
        let Some((_, name)) = self.mention.hits.get(n).cloned() else { return };
        let draft = &mut self.chats[k].row.draft;
        if let Some(at) = draft.rfind('@') {
            draft.truncate(at + 1);
            draft.push_str(&name);
            draft.push(' ');
        }
        self.mention.panel.close();
        self.mention.not = Some(self.chats[k].row.draft.clone());
        self.wrote(k, true, ctx.time);
        self.write = Some(k);
        ctx.request_repaint();
    }

    pub(super) fn mention_list(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if !self.mention.panel.there() {
            return;
        }
        if self.mention.who >= self.chats.len() || self.shown.focus != Some(self.mention.who) {
            self.mention.panel.close();
        }
        let faces: Vec<(String, Color, Option<ImageId>)> = self.mention.hits.iter().map(|(w, n)| (n.clone(), self.color(w), self.images.get(w).copied())).collect();
        let size = vec2(250.0, LINE * faces.len() as f32 + 44.0 - 20.0);
        let target = Rect::from_min_size(self.mention.top - vec2(0.0, size.y + 8.0), size);
        let mut panel = std::mem::take(&mut self.mention.panel);
        let at = self.mention.at;
        let mut picked = None;
        panel.show(ctx, shell, "mention", target, true, |ui, _| {
            // The lines reach nearly to the edge of the sheet.
            let area = target.translate(ui.max_rect.min - target.min - Vec2::splat(22.0)).shrink(12.0);
            for (n, (name, color, image)) in faces.iter().enumerate() {
                let r = Rect::from_min_size(area.min + vec2(0.0, LINE * n as f32), vec2(area.width(), LINE));
                let id = Id::new(("name", name.as_str()));
                let press = ui.interact(id, r, Sense::Click);
                if let Some(a) = ui.access(id, Role::Button, r) {
                    a.label(format!("Name {name}"));
                }
                if press.hovered {
                    ui.ctx.cursor = Cursor::Pointer;
                }
                if press.clicked {
                    picked = Some(n);
                }
                let over = ui.ctx.animate_bool(id.with("over"), press.hovered, Tuning::SNAP);
                let on = ui.ctx.animate_bool(id.with("on"), n == at, Tuning::SNAP);
                let face = Rect::from_center_size(vec2(r.min.x + 22.0, r.center().y), Vec2::splat(28.0));
                let all = name == "all";
                let l = fit(ui, if all { "all, everyone here" } else { name }, &TextStyle::new(14.0).weight(Weight::Medium), r.width() - 56.0);
                let letter = ui.layout_text(&name.chars().next().unwrap_or('?').to_uppercase().to_string(), &TextStyle::new(13.0).weight(Weight::Semibold));
                let mut p = ui.painter();
                p.fill(r.shrink(1.0), 14.0, Color::white(0.14 * on.max(over * 0.7)));
                match image {
                    Some(i) => p.image(face, Corner::Capsule, *i, cover(1.0, face), Color::WHITE),
                    None if all => p.icon(face.center(), 20.0, Icon::User, Color::WHITE),
                    None => {
                        p.fill(face, Corner::Capsule, *color);
                        p.text_centered(face, &letter, super::people::INK, 1.0);
                    }
                }
                p.text(vec2(r.min.x + 46.0, r.center().y - l.size.y * 0.5), &l, Color::WHITE);
            }
        });
        self.mention.panel = panel;
        if let Some(n) = picked {
            self.mention_done(ctx, n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_found_in_a_text() {
        let all: Vec<(PersonId, String)> = [("1", "Ana"), ("2", "Ana Maria"), (ALL, "all")].map(|(a, b)| (a.into(), b.into())).into();
        let who = |t: &str| named(t, &all).into_iter().map(|m| m.who).collect::<Vec<_>>();
        assert_eq!(who("Hi @Ana Maria, ask @Ana"), ["2", "1"]);
        assert_eq!(who("@all: mail me@Ana or @Anastasia"), [ALL]);
        assert_eq!(asked("Hi @An"), Some("An"));
        assert_eq!(asked("me@An"), None);
        assert_eq!(asked("@"), Some(""));
    }
}
