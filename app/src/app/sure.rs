//! The question before something that is hard to bring back: what will happen,
//! and a button that has to be held.

use glass_kit::prelude::*;

use super::change::Wipe;
use super::sheets::Go;
use super::{Pools, form};
use crate::model::{Ask, GroupChange, PersonId};

#[derive(Clone, PartialEq, Debug)]
pub enum Sure {
    Leave(PersonId),
    /// Out of this group goes this person.
    Remove(PersonId, PersonId),
    Block(PersonId),
    Report(PersonId),
    Clear(PersonId),
    Delete(PersonId),
}

impl Sure {
    pub fn title(&self) -> &'static str {
        match self {
            Sure::Leave(_) => "Leave group",
            Sure::Remove(..) => "Remove from group",
            Sure::Block(_) => "Block",
            Sure::Report(_) => "Report",
            Sure::Clear(_) => "Clear chat",
            Sure::Delete(_) => "Delete chat",
        }
    }
}

impl Pools {
    pub(super) fn sure_page(&mut self, ui: &mut Ui, shell: &mut Shell, what: &Sure) {
        let (Sure::Leave(id) | Sure::Remove(_, id) | Sure::Block(id) | Sure::Report(id) | Sure::Clear(id) | Sure::Delete(id)) = what;
        let name = self.title_of(id);
        let (asks, means, button) = match what {
            Sure::Leave(_) => (format!("Leave {name}?"), "To come back, someone in the group has to add you or send you an invite link.", "Hold to leave"),
            Sure::Remove(chat, _) => (format!("Remove {name} from {}?", self.title_of(chat)), "To come back, they have to be added again or use an invite link.", "Hold to remove"),
            Sure::Block(_) => (format!("Block {name}?"), "They can't call you or send you messages. You can unblock them at any time.", "Hold to block"),
            Sure::Report(_) => (format!("Report {name}?"), "WhatsApp gets the last message you received in this chat. The chat stays here.", "Hold to report"),
            Sure::Clear(_) => (format!("Clear the chat with {name}?"), "All its messages are deleted, on your phone too. Starred messages are kept.", "Hold to clear"),
            Sure::Delete(_) => (format!("Delete the chat with {name}?"), "The chat and all its messages are deleted, on your phone too, even the starred ones.", "Hold to delete"),
        };
        ui.space(4.0);
        form::title(ui, &asks);
        form::middle(ui, means);
        if !matches!(what, Sure::Block(_)) {
            form::middle(ui, if self.undoes { "You can undo it for 6 seconds." } else { "This can't be undone." });
        }
        ui.space(10.0);
        let yes = form::held(ui, button);
        if form::other(ui, "Cancel") {
            self.sheets.go = Some(Go::Back);
            return;
        }
        if !yes {
            return;
        }
        // Back to where it was asked, or away if that is gone as well.
        self.sheets.go = Some(match what {
            Sure::Block(_) => Go::Back,
            Sure::Remove(..) => Go::Twice,
            _ => Go::Close,
        });
        let k = self.chat_of(id);
        match (what, k) {
            (Sure::Leave(chat), _) => self.leave_group(ui.ctx, shell, chat),
            (Sure::Remove(chat, who), _) => {
                let old = self.sheets.groups.get(chat).cloned();
                let says = format!("{name} is not in the group any more");
                self.hold(ui.ctx, shell, Ask::GroupChange { chat: chat.clone(), what: GroupChange::Remove(who.clone()) }, old, None, says.clone());
                if let Some(g) = self.sheets.groups.get_mut(chat) {
                    g.members.retain(|m| m.who != *who);
                }
                self.for_good(shell, says);
            }
            (Sure::Block(who), _) => self.block(shell, who, true),
            (Sure::Report(_), Some(k)) => self.wipe(ui.ctx, shell, k, Wipe::Report),
            (Sure::Clear(_), Some(k)) => self.wipe(ui.ctx, shell, k, Wipe::Clear),
            (Sure::Delete(_), Some(k)) => self.wipe(ui.ctx, shell, k, Wipe::Delete),
            (_, None) => {}
        }
    }

    /// Whoever turned Undo off held the button, and that is enough: what was
    /// just put aside happens now.
    pub(super) fn for_good(&mut self, shell: &mut Shell, says: String) {
        if !self.undoes {
            self.delete_now();
            shell.say(says);
        }
    }
}
