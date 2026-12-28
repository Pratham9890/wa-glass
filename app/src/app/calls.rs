//! The calls that were.

use glass_kit::prelude::*;

use super::form::{self, End};
use super::{Pools, talk};
use crate::model::*;

/// "Missed", "4 min", with when it was.
fn words(c: &Call) -> String {
    let t = talk::moment(c.time);
    let day = Day::of_time(t);
    let when = if day == Day::today() { talk::clock(t) } else { format!("{}, {}", day.words().to_lowercase(), talk::clock(t)) };
    let what = match c.ended {
        Ended::Missed => "Missed".to_string(),
        Ended::Talked if c.long >= 60 => format!("{}, {} min", if c.own { "Outgoing" } else { "Incoming" }, c.long.div_ceil(60)),
        Ended::Talked => (if c.own { "Outgoing" } else { "Incoming" }).into(),
        Ended::Refused if c.own => "Declined".into(),
        Ended::Refused => "Declined".into(),
        Ended::Elsewhere => "Answered on your phone".into(),
        Ended::Failed => "Failed".into(),
    };
    format!("{what}, {when}")
}

impl Pools {
    pub(super) fn calls_page(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let all: Vec<Call> = self.sheets.calls.iter().filter(|c| self.chat_of(&c.who).is_none_or(|k| !self.secret(k))).cloned().collect();
        if form::row(ui, Id::new("new call"), form::Pic::Icon(Icon::Phone), "New call", "People or a call link", End::Go).clicked {
            self.sheets.go = Some(super::sheets::Go::To(super::sheets::Page::Dial));
        }
        let me = self.me();
        let friends: Vec<PersonId> = self
            .chats
            .iter()
            .filter(|c| c.row.favorite && is_chat(&c.row.id) && !c.gone && !c.row.locked && c.row.id != me)
            .map(|c| c.row.id.clone())
            .take(8)
            .collect();
        if !friends.is_empty() {
            form::head(ui, "Favorites");
            for id in &friends {
                let name = self.title_of(id);
                // Room at the right end for the two buttons.
                let r = self.face_row(ui, Id::new(("friend", id)), id, "", End::Word("                        "));
                if form::beside(ui, Id::new(("call friend", id)), r.rect, 0, Icon::Phone, &format!("Call {name}")) {
                    self.call_out(ui.ctx, shell, id, false);
                } else if form::beside(ui, Id::new(("video friend", id)), r.rect, 1, Icon::Video, &format!("Video call {name}")) {
                    self.call_out(ui.ctx, shell, id, true);
                } else if r.clicked {
                    self.talk_to(ui.ctx, shell, id);
                }
            }
        }
        if !friends.is_empty() && !all.is_empty() {
            form::head(ui, "Recent");
        }
        if all.is_empty() {
            form::words(ui, "No calls yet. Calls from your phone show up here too.");
        }
        for c in all.into_iter().take(80) {
            let r = self.face_row(ui, Id::new(("call", &c.id)), &c.who, &words(&c), End::Word("            "));
            let name = self.title_of(&c.who);
            let (icon, what) = if c.video { (Icon::Video, "Video call") } else { (Icon::Phone, "Call") };
            if form::beside(ui, Id::new(("call again", &c.id)), r.rect, 0, icon, &format!("{what} {name}")) {
                self.call_out(ui.ctx, shell, &c.who, c.video);
            } else if r.clicked {
                self.talk_to(ui.ctx, shell, &c.who);
            }
        }
    }

    pub(super) fn call_came(&mut self, c: Call) {
        self.sheets.calls.retain(|o| o.id != c.id);
        let at = self.sheets.calls.iter().position(|o| o.time < c.time).unwrap_or(self.sheets.calls.len());
        self.sheets.calls.insert(at, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_in_words() {
        let c = Call { time: talk::now() - 60_000, long: 61, ended: Ended::Talked, own: true, ..Default::default() };
        assert!(words(&c).starts_with("Outgoing, 2 min, "));
        assert!(words(&Call { own: false, ended: Ended::Missed, ..c.clone() }).starts_with("Missed, "));
        assert!(words(&Call { ended: Ended::Refused, ..c }).starts_with("Declined"));
    }
}
