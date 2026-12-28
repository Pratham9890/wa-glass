//! Handing messages on, and who has one of yours.

use crate::model::CHATS;
use super::*;

const OFTEN: u32 = 5;

/// How often this message was handed on before.
fn handed_on(m: &wa::Message) -> u32 {
    use whatsapp_rust::proto_helpers::MessageExt as _;
    m.context_info().and_then(|c| c.forwarding_score).unwrap_or(0)
}

/// The same photo, video or file with other words below it. Nothing for a
/// message that has none of these.
pub fn with_words(raw: &[u8], words: &str) -> Option<wa::Message> {
    use whatsapp_rust::proto_helpers::MessageExt as _;
    let whole = wa::Message::decode_from_slice(raw).ok().filter(|_| !raw.is_empty())?;
    if let Some(m) = whole.media_with_caption(words) {
        return Some(m);
    }
    let mut file = extra::inside(&whole).document_message.as_option()?.clone();
    file.caption = Some(words.into());
    let mut out = wa::Message::default();
    out.document_message = MessageField::some(file);
    Some(out)
}

/// What is sent for a message that is handed on, or why it can't be.
fn copy_of(old: &Message) -> Result<(wa::Message, u32), &'static str> {
    if matches!(old.kind, Kind::Once | Kind::Deleted | Kind::Note) {
        return Err("That kind of message can't be forwarded");
    }
    match wa::Message::decode_from_slice(&old.raw).ok().filter(|_| !old.raw.is_empty()) {
        Some(raw) => Ok((raw.get_base_message().prepare_for_forward(), handed_on(&raw))),
        // Only its words are here, never without the file they belong to.
        None if old.media.is_none() && old.kind == Kind::Text && !old.text.is_empty() => Ok((wa::Message::text(old.text.clone()), 0)),
        None => Err("Wait until that message is sent, then forward it"),
    }
}

impl Inner {
    /// Copies of these messages go to these chats, in their order.
    pub(super) async fn pass_on(&self, client: &Client, from: PersonId, ids: Vec<String>, to: Vec<PersonId>) {
        let mut wrong = None;
        let mut copies = Vec::new();
        for id in ids {
            match self.store.message(&from, &id).ok().flatten().as_ref().map(|m| (m, copy_of(m))) {
                Some((m, Ok((out, often)))) => copies.push((m.clone(), out, often)),
                Some((_, Err(why))) => wrong = Some(why),
                None => wrong = Some("One of the messages is no longer on this PC"),
            }
        }
        let mut n = 0;
        for (k, to) in to.iter().take(CHATS).enumerate() {
            for (old, out, often) in &copies {
                if *often >= OFTEN && k > 0 {
                    wrong = Some("A message forwarded many times can only go to one chat at a time");
                    continue;
                }
                n += 1;
                let message = Message {
                    id: new_id(),
                    chat: to.clone(),
                    sender: client.pn().map(|p| p.to_non_ad_string()).unwrap_or_default(),
                    own: true,
                    time: now() + n,
                    status: Status::Waiting,
                    forwarded: true,
                    edited: false,
                    quote: None,
                    raw: Vec::new(),
                    expires: 0,
                    pinned: 0,
                    starred: false,
                    due: 0,
                    reactions: Vec::new(),
                    votes: Vec::new(),
                    ..old.clone()
                };
                let _ = self.store.add(vec![message.clone()]);
                self.say(News::Message(message.clone()));
                self.deliver(client, message, out.clone()).await;
            }
        }
        if let Some(why) = wrong {
            self.say(News::Problem(why.into()));
        }
    }

    /// Who has this message, and who has seen it.
    pub(super) fn readers(&self, chat: PersonId, id: String) {
        if let Ok(who) = self.store.readers(&chat, &id) {
            self.say(News::Readers { chat, id, who });
        }
    }

    /// Somebody put an emoji on one of your own messages.
    pub(super) fn reacted(&self, chat: &str, id: &str, who: &str, emoji: &str, time: i64) {
        if emoji.is_empty() || chat == STATUS || is_channel(chat) {
            return;
        }
        let me = self.client().map(|c| self.me(&c)).unwrap_or_default();
        if who == me {
            return;
        }
        if let Ok(Some(m)) = self.store.message(chat, id)
            && m.own
        {
            let to = m.brief();
            self.say(News::Reacted { chat: chat.into(), who: who.into(), emoji: emoji.into(), to, time });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo() -> wa::Message {
        let mut i = wa::message::ImageMessage::default();
        (i.caption, i.media_key) = (Some("Before".into()), Some(vec![7; 32]));
        let mut m = wa::Message::default();
        m.image_message = MessageField::some(i);
        m
    }

    #[test]
    fn a_file_is_never_handed_on_as_only_its_words() {
        let there = Message { kind: Kind::Photo, text: "Before".into(), media: Some(Media::default()), raw: photo().encode_to_vec(), ..Default::default() };
        let (out, often) = copy_of(&there).unwrap();
        let image = out.image_message.as_option().expect("still a photo");
        assert_eq!((image.media_key.as_deref(), often), (Some(&[7u8; 32][..]), 0));
        assert_eq!(image.context_info.as_option().and_then(|c| c.is_forwarded), Some(true));
        // One that never left this PC.
        assert!(copy_of(&Message { raw: Vec::new(), ..there.clone() }).is_err());
        assert!(copy_of(&Message { kind: Kind::Once, ..there }).is_err());
        let words = Message { kind: Kind::Text, text: "Hello".into(), ..Default::default() };
        assert!(copy_of(&words).is_ok());
    }

    #[test]
    fn a_photo_with_other_words_stays_that_photo() {
        let m = with_words(&photo().encode_to_vec(), "After").unwrap();
        let i = m.image_message.as_option().unwrap();
        assert_eq!((i.caption.as_deref(), i.media_key.as_deref()), (Some("After"), Some(&[7u8; 32][..])));
        assert!(with_words(&wa::Message::text("Hi").encode_to_vec(), "x").is_none());
        assert!(with_words(&[], "x").is_none());
    }
}
