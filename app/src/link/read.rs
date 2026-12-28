//! Turns a message as WhatsApp sends it into one of ours.

use whatsapp_rust::prelude::*;

use crate::model::{Card, Kind, Media, More, Quoted};

/// What a message says, without who and when.
#[derive(Default, Debug, PartialEq)]
pub struct Said {
    pub kind: Kind,
    pub text: String,
    pub detail: String,
    /// The sender is still as WhatsApp names them.
    pub quote: Option<Quoted>,
    pub forwarded: bool,
    /// Its words were changed after it was sent.
    pub edited: bool,
    /// The file that came with it, without a place on this PC yet.
    pub media: Option<Media>,
    /// Who is named in the text, as WhatsApp names them.
    pub named: Vec<String>,
    /// Everybody in the group is named.
    pub all: bool,
    /// It disappears after so many seconds, 0: never.
    pub timer: u32,
    pub more: More,
}

/// What came in.
#[derive(Debug, PartialEq)]
pub enum Came {
    Said(Said),
    /// Another message was changed: its id and what it says now.
    Changed(String, Said),
    /// Another message was deleted: its id.
    Deleted(String),
    /// An emoji somebody put on another message, or took back when it is
    /// empty: the id of that message.
    Reacted { id: String, emoji: String },
    /// Another message was pinned for so many seconds, or not any more.
    Pinned { id: String, seconds: u32, on: bool },
    /// Another message does not disappear, or does after all.
    Kept { id: String, on: bool },
    /// New messages of this chat disappear after so many seconds, 0: never.
    Timer(u32),
    /// Nothing to show: keys, settings, reactions (stage 2).
    Nothing,
}

/// How long a message stays pinned if nothing else is said, in seconds.
pub const WEEK: u32 = 604_800;

/// "0:23"
pub fn length(seconds: u32) -> String {
    if seconds < 3600 { format!("{}:{:02}", seconds / 60, seconds % 60) } else { format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) }
}

fn context(c: Option<&wa::ContextInfo>, said: &mut Said) {
    let Some(c) = c else { return };
    said.forwarded = c.is_forwarded.unwrap_or(false);
    said.named = c.mentioned_jid.clone();
    said.all = c.non_jid_mentions.unwrap_or(0) > 0;
    said.timer = c.expiration.unwrap_or(0);
    if let Some(id) = &c.stanza_id
        && let Some(m) = c.quoted_message.as_option()
    {
        let text = match read(m) {
            Came::Said(s) => crate::model::Message { kind: s.kind, text: s.text, detail: s.detail, ..Default::default() }.brief(),
            _ => "Message".into(),
        };
        said.quote = Some(Quoted { id: id.clone(), sender: c.participant.clone().unwrap_or_default(), text });
    }
}

/// The names and numbers in a card.
pub fn card(name: &str, vcard: &str) -> Card {
    let mut c = Card { name: name.into(), phones: Vec::new() };
    for line in vcard.replace("\r\n ", "").replace("\n ", "").lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let kind = key.rsplit('.').next().unwrap_or(key);
        let kind = kind.split(';').next().unwrap_or("").to_uppercase();
        if kind == "FN" && c.name.is_empty() {
            c.name = value.trim().into();
        } else if kind == "TEL" {
            // The number as WhatsApp knows it, if it is there.
            let known = key.split(';').find_map(|p| p.strip_prefix("waid=")).unwrap_or(value);
            let phone: String = known.chars().filter(char::is_ascii_digit).collect();
            if !phone.is_empty() && !c.phones.contains(&phone) {
                c.phones.push(phone);
            }
        }
    }
    c
}

/// The other way around.
pub fn vcard(c: &Card) -> String {
    let name = c.name.replace(['\r', '\n'], " ").replace(';', "\\;");
    let mut out = format!("BEGIN:VCARD\nVERSION:3.0\nN:;{name};;;\nFN:{name}\n");
    for p in &c.phones {
        out += &format!("TEL;type=CELL;type=VOICE;waid={p}:+{p}\n");
    }
    out + "END:VCARD"
}

fn place(l: &wa::message::LocationMessage) -> More {
    More::Place {
        lat: l.degrees_latitude.unwrap_or(0.0),
        long: l.degrees_longitude.unwrap_or(0.0),
        name: l.name.clone().unwrap_or_default(),
        address: l.address.clone().unwrap_or_default(),
        live: l.is_live.unwrap_or(false),
        picture: l.jpeg_thumbnail.clone().unwrap_or_default(),
    }
}

/// The poll in a message, in whichever of its places it is.
pub fn poll(m: &wa::Message) -> Option<&wa::message::PollCreationMessage> {
    let inner = [&m.poll_creation_message, &m.poll_creation_message_v2, &m.poll_creation_message_v3, &m.poll_creation_message_v5, &m.poll_creation_message_v6];
    inner.into_iter().find_map(|p| p.as_option()).or_else(|| poll(m.poll_creation_message_v4.as_option()?.message.as_option()?))
}

pub fn read(whole: &wa::Message) -> Came {
    let mut m = whole.get_base_message();
    if let Some(inner) = m.lottie_sticker_message.as_option().and_then(|l| l.message.as_option()) {
        m = inner;
    }
    let mut s = Said::default();
    if let Some(p) = m.protocol_message.as_option() {
        use wa::message::protocol_message::Type;
        let id = p.key.as_option().and_then(|k| k.id.clone()).unwrap_or_default();
        return match p.r#type {
            Some(Type::REVOKE) if !id.is_empty() => Came::Deleted(id),
            Some(Type::MESSAGE_EDIT) if !id.is_empty() => match p.edited_message.as_option().map(read) {
                Some(Came::Said(mut s)) => {
                    s.edited = true;
                    Came::Changed(id, s)
                }
                _ => Came::Nothing,
            },
            Some(Type::EPHEMERAL_SETTING) => Came::Timer(p.ephemeral_expiration.unwrap_or(0)),
            _ => Came::Nothing,
        };
    }
    if let Some(r) = m.reaction_message.as_option() {
        // An empty text is a reaction taken back.
        let id = r.key.as_option().and_then(|k| k.id.clone()).unwrap_or_default();
        if id.is_empty() {
            return Came::Nothing;
        }
        return Came::Reacted { id, emoji: r.text.clone().unwrap_or_default() };
    }
    if let Some(p) = m.pin_in_chat_message.as_option() {
        use wa::message::pin_in_chat_message::Type;
        let id = p.key.as_option().and_then(|k| k.id.clone()).unwrap_or_default();
        let seconds = whole.message_context_info.as_option().or(m.message_context_info.as_option()).and_then(|c| c.message_add_on_duration_in_secs).unwrap_or(WEEK);
        return if id.is_empty() { Came::Nothing } else { Came::Pinned { id, seconds, on: p.r#type == Some(Type::PIN_FOR_ALL) } };
    }
    if let Some(k) = m.keep_in_chat_message.as_option() {
        let id = k.key.as_option().and_then(|k| k.id.clone()).unwrap_or_default();
        return if id.is_empty() { Came::Nothing } else { Came::Kept { id, on: k.keep_type == Some(wa::KeepType::KEEP_FOR_ALL) } };
    }
    if whole.is_view_once() {
        s.kind = Kind::Once;
        return Came::Said(s);
    }
    if let Some(t) = &m.conversation
        && !t.is_empty()
    {
        s.text = t.clone();
    } else if let Some(t) = m.extended_text_message.as_option() {
        s.text = t.text.clone().unwrap_or_default();
        let title = t.title.clone().unwrap_or_default();
        if let Some(url) = t.matched_text.clone().filter(|u| !u.is_empty() && !title.is_empty()) {
            s.more = More::Link { url, title, about: t.description.clone().unwrap_or_default(), picture: t.jpeg_thumbnail.clone().unwrap_or_default() };
        }
        context(t.context_info.as_option(), &mut s);
    } else if let Some(i) = m.image_message.as_option() {
        if i.view_once.unwrap_or(false) {
            s.kind = Kind::Once;
            return Came::Said(s);
        }
        s.kind = Kind::Photo;
        s.text = i.caption.clone().unwrap_or_default();
        s.media = Some(Media {
            mime: i.mimetype.clone().unwrap_or_default(),
            size: i.file_length.unwrap_or(0),
            width: i.width.unwrap_or(0),
            height: i.height.unwrap_or(0),
            preview: i.jpeg_thumbnail.clone().unwrap_or_default(),
            file: None,
        });
        context(i.context_info.as_option(), &mut s);
    } else if let Some(v) = m.video_message.as_option().or(m.ptv_message.as_option()) {
        if v.view_once.unwrap_or(false) {
            s.kind = Kind::Once;
            return Came::Said(s);
        }
        s.kind = Kind::Video;
        s.text = v.caption.clone().unwrap_or_default();
        s.detail = length(v.seconds.unwrap_or(0));
        s.more = More::Video { round: m.ptv_message.is_set(), gif: v.gif_playback.unwrap_or(false) };
        s.media = Some(Media {
            mime: v.mimetype.clone().unwrap_or_default(),
            size: v.file_length.unwrap_or(0),
            width: v.width.unwrap_or(0),
            height: v.height.unwrap_or(0),
            preview: v.jpeg_thumbnail.clone().unwrap_or_default(),
            file: None,
        });
        context(v.context_info.as_option(), &mut s);
    } else if let Some(a) = m.audio_message.as_option() {
        if a.view_once.unwrap_or(false) {
            s.kind = Kind::Once;
            return Came::Said(s);
        }
        s.kind = Kind::Voice;
        s.detail = length(a.seconds.unwrap_or(0));
        s.more = More::Voice { wave: a.waveform.clone().unwrap_or_default(), song: !a.ptt.unwrap_or(false) };
        s.media = Some(Media {
            mime: a.mimetype.clone().unwrap_or_default(),
            size: a.file_length.unwrap_or(0),
            ..Default::default()
        });
        context(a.context_info.as_option(), &mut s);
    } else if let Some(d) = m.document_message.as_option() {
        s.kind = Kind::File;
        s.text = d.caption.clone().unwrap_or_default();
        s.detail = d.file_name.clone().or(d.title.clone()).unwrap_or_default();
        s.media = Some(Media {
            mime: d.mimetype.clone().unwrap_or_default(),
            size: d.file_length.unwrap_or(0),
            preview: d.jpeg_thumbnail.clone().unwrap_or_default(),
            ..Default::default()
        });
        context(d.context_info.as_option(), &mut s);
    } else if let Some(t) = m.sticker_message.as_option() {
        s.kind = Kind::Sticker;
        s.more = More::Sticker { moves: t.is_animated.unwrap_or(false), lottie: t.is_lottie.unwrap_or(false) };
        // A sticker carries a PNG where a photo has a JPEG.
        s.media = Some(Media {
            mime: t.mimetype.clone().unwrap_or_default(),
            size: t.file_length.unwrap_or(0),
            width: t.width.unwrap_or(0),
            height: t.height.unwrap_or(0),
            preview: t.png_thumbnail.clone().unwrap_or_default(),
            file: None,
        });
        context(t.context_info.as_option(), &mut s);
    } else if let Some(c) = m.contact_message.as_option() {
        s.kind = Kind::Contact;
        s.detail = c.display_name.clone().unwrap_or_default();
        s.more = More::Cards(vec![card(&s.detail, c.vcard.as_deref().unwrap_or_default())]);
        context(c.context_info.as_option(), &mut s);
    } else if let Some(all) = m.contacts_array_message.as_option() {
        s.kind = Kind::Contact;
        s.more = More::Cards(all.contacts.iter().map(|c| card(c.display_name.as_deref().unwrap_or_default(), c.vcard.as_deref().unwrap_or_default())).collect());
        s.detail = match all.contacts.as_slice() {
            // One card is called by its name, not by a count.
            [one] => one.display_name.clone().unwrap_or_default(),
            [] => "No contacts".into(),
            many => format!("{} people", many.len()),
        };
        context(all.context_info.as_option(), &mut s);
    } else if let Some(l) = m.location_message.as_option() {
        s.kind = Kind::Place;
        s.text = l.comment.clone().unwrap_or_default();
        s.more = place(l);
        context(l.context_info.as_option(), &mut s);
    } else if let Some(l) = m.live_location_message.as_option() {
        s.kind = Kind::Place;
        s.text = l.caption.clone().unwrap_or_default();
        s.more = More::Place {
            lat: l.degrees_latitude.unwrap_or(0.0),
            long: l.degrees_longitude.unwrap_or(0.0),
            name: String::new(),
            address: String::new(),
            live: true,
            picture: l.jpeg_thumbnail.clone().unwrap_or_default(),
        };
        context(l.context_info.as_option(), &mut s);
    } else if let Some(e) = m.event_message.as_option() {
        s.kind = Kind::Event;
        s.detail = e.name.clone().unwrap_or_default();
        let at = e.location.as_option();
        s.more = More::Event {
            start: e.start_time.unwrap_or(0),
            end: e.end_time.unwrap_or(0),
            about: e.description.clone().unwrap_or_default(),
            place: at.and_then(|l| l.name.clone().filter(|n| !n.is_empty()).or(l.address.clone())).unwrap_or_default(),
            link: e.join_link.clone().unwrap_or_default(),
            off: e.is_canceled.unwrap_or(false),
        };
        context(e.context_info.as_option(), &mut s);
    } else if let Some(p) = poll(m) {
        s.kind = Kind::Poll;
        s.detail = p.name.clone().unwrap_or_default();
        let options: Vec<String> = p.options.iter().map(|o| o.option_name.clone().unwrap_or_default()).collect();
        let right = p.correct_answer.as_option().and_then(|r| r.option_name.as_ref()).and_then(|r| options.iter().position(|o| o == r));
        s.more = More::Poll { options, most: p.selectable_options_count.unwrap_or(0), right, by: String::new() };
        context(p.context_info.as_option(), &mut s);
    } else if let Some(p) = m.sticker_pack_message.as_option() {
        s.kind = Kind::Other;
        s.detail = p.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "Stickers".into());
        s.more = More::Pack { count: p.stickers.len() as u32, by: p.publisher.clone().unwrap_or_default() };
        context(p.context_info.as_option(), &mut s);
    } else if silent(m) {
        return Came::Nothing;
    } else {
        s.kind = Kind::Other;
    }
    if s.kind == Kind::Text && s.text.is_empty() {
        return Came::Nothing;
    }
    Came::Said(s)
}

/// Messages between the devices that people never see.
fn silent(m: &wa::Message) -> bool {
    let mut left = m.clone();
    left.sender_key_distribution_message = MessageField::none();
    left.fast_ratchet_key_sender_key_distribution_message = MessageField::none();
    left.message_context_info = MessageField::none();
    left.encode_to_vec().is_empty()
        || m.enc_reaction_message.is_set()
        || m.poll_update_message.is_set()
        || m.keep_in_chat_message.is_set()
        || m.pin_in_chat_message.is_set()
        || m.message_history_bundle.is_set()
        || m.message_history_notice.is_set()
        || m.placeholder_message.is_set()
        || m.enc_event_response_message.is_set()
        || m.enc_comment_message.is_set()
        || m.secret_encrypted_message.is_set()
        || m.sticker_sync_rmr_message.is_set()
        || m.group_root_key_share.is_set()
        || m.root_secret_distribute_message.is_set()
        // Its pictures come one by one after it.
        || m.album_message.is_set()
        // Opens later.
        || m.conditional_reveal_message.is_set()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(m: &wa::Message) -> Said {
        match read(m) {
            Came::Said(s) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn text_and_what_it_answers() {
        assert_eq!(said(&wa::Message::text("Hello")).text, "Hello");
        let mut c = wa::ContextInfo::default();
        c.stanza_id = Some("A1".into());
        c.participant = Some("1@s.whatsapp.net".into());
        c.quoted_message = MessageField::some(wa::Message::text("Are you\nthere?"));
        c.is_forwarded = Some(true);
        let s = said(&wa::Message::text_with_context("Yes", c));
        let q = s.quote.unwrap();
        assert_eq!((s.text.as_str(), q.id.as_str(), q.text.as_str(), s.forwarded), ("Yes", "A1", "Are you there?", true));
        assert!(!s.edited);
        assert!(s.media.is_none());
    }

    #[test]
    fn photos_and_files_say_what_they_are() {
        let mut m = wa::Message::default();
        let mut i = wa::message::ImageMessage::default();
        i.caption = Some("Fog".into());
        m.image_message = MessageField::some(i);
        let s = said(&m);
        assert_eq!((s.kind, s.text.as_str()), (Kind::Photo, "Fog"));
        let mut m = wa::Message::default();
        let mut a = wa::message::AudioMessage::default();
        a.seconds = Some(83);
        m.audio_message = MessageField::some(a);
        assert_eq!(said(&m).detail, "1:23");
    }

    #[test]
    fn a_photo_brings_its_file() {
        let mut m = wa::Message::default();
        let mut i = wa::message::ImageMessage::default();
        i.mimetype = Some("image/jpeg".into());
        i.file_length = Some(48_000);
        i.width = Some(800);
        i.height = Some(600);
        i.jpeg_thumbnail = Some(vec![0xff, 0xd8, 0xff]);
        i.caption = Some("Fog".into());
        m.image_message = MessageField::some(i);
        let media = said(&m).media.unwrap();
        assert_eq!((media.mime.as_str(), media.size, media.width, media.height), ("image/jpeg", 48_000, 800, 600));
        assert_eq!(media.preview, vec![0xff, 0xd8, 0xff]);
        assert!(media.file.is_none());

        // A video, a voice message, a document and a sticker carry theirs too.
        let mut m = wa::Message::default();
        let mut v = wa::message::VideoMessage::default();
        v.mimetype = Some("video/mp4".into());
        v.file_length = Some(9);
        v.width = Some(320);
        v.height = Some(240);
        v.seconds = Some(70);
        m.video_message = MessageField::some(v);
        let s = said(&m);
        let media = s.media.unwrap();
        assert_eq!((s.kind, s.detail.as_str()), (Kind::Video, "1:10"));
        assert_eq!((media.mime.as_str(), media.size, media.width, media.height), ("video/mp4", 9, 320, 240));

        let mut m = wa::Message::default();
        let mut a = wa::message::AudioMessage::default();
        a.mimetype = Some("audio/ogg".into());
        a.file_length = Some(7);
        a.ptt = Some(true);
        m.audio_message = MessageField::some(a);
        let media = said(&m).media.unwrap();
        assert_eq!((media.mime.as_str(), media.size, media.preview.len()), ("audio/ogg", 7, 0));

        let mut m = wa::Message::default();
        let mut d = wa::message::DocumentMessage::default();
        d.mimetype = Some("application/pdf".into());
        d.file_length = Some(11);
        d.file_name = Some("one.pdf".into());
        d.jpeg_thumbnail = Some(vec![1]);
        m.document_message = MessageField::some(d);
        let s = said(&m);
        let media = s.media.unwrap();
        assert_eq!((s.detail.as_str(), media.mime.as_str(), media.size), ("one.pdf", "application/pdf", 11));
        assert_eq!(media.preview, vec![1]);

        let mut m = wa::Message::default();
        let mut t = wa::message::StickerMessage::default();
        t.mimetype = Some("image/webp".into());
        t.file_length = Some(5);
        t.width = Some(64);
        t.height = Some(64);
        t.png_thumbnail = Some(vec![2]);
        m.sticker_message = MessageField::some(t);
        let media = said(&m).media.unwrap();
        assert_eq!((media.mime.as_str(), media.width, media.preview), ("image/webp", 64, vec![2]));
    }

    #[test]
    fn a_photo_for_one_look_has_no_file() {
        // The wrapper form.
        let mut inner = wa::Message::default();
        let mut i = wa::message::ImageMessage::default();
        i.mimetype = Some("image/jpeg".into());
        i.file_length = Some(9);
        inner.image_message = MessageField::some(i);
        let mut wrapper = wa::Message::default();
        let mut once = wa::message::FutureProofMessage::default();
        once.message = MessageField::some(inner.clone());
        wrapper.view_once_message = MessageField::some(once);
        let s = said(&wrapper);
        assert_eq!(s.kind, Kind::Once);
        assert!(s.media.is_none());

        // The flag on the photo itself.
        let mut m = wa::Message::default();
        let mut i = wa::message::ImageMessage::default();
        i.mimetype = Some("image/jpeg".into());
        i.file_length = Some(9);
        i.view_once = Some(true);
        m.image_message = MessageField::some(i);
        let s = said(&m);
        assert_eq!(s.kind, Kind::Once);
        assert!(s.media.is_none());
    }

    #[test]
    fn edits_and_deletions_name_the_other_message() {
        let protocol = |kind| {
            let mut m = wa::Message::default();
            let mut p = wa::message::ProtocolMessage::default();
            let mut key = wa::MessageKey::default();
            key.id = Some("A1".into());
            p.key = MessageField::some(key);
            p.r#type = Some(kind);
            p.edited_message = MessageField::some(wa::Message::text("New"));
            m.protocol_message = MessageField::some(p);
            m
        };
        use wa::message::protocol_message::Type;
        assert_eq!(read(&protocol(Type::REVOKE)), Came::Deleted("A1".into()));
        assert!(matches!(read(&protocol(Type::MESSAGE_EDIT)), Came::Changed(id, s) if id == "A1" && s.text == "New" && s.edited));
    }

    #[test]
    fn a_reaction_names_the_message_it_is_for() {
        let reaction = |id: Option<&str>, text: &str| {
            let mut m = wa::Message::default();
            let mut r = wa::message::ReactionMessage::default();
            let mut key = wa::MessageKey::default();
            key.id = id.map(Into::into);
            r.key = MessageField::some(key);
            r.text = Some(text.into());
            r.sender_timestamp_ms = Some(1_700_000_000_000);
            m.reaction_message = MessageField::some(r);
            m
        };
        let came = read(&reaction(Some("A1"), "❤"));
        assert_eq!(came, Came::Reacted { id: "A1".into(), emoji: "❤".into() });
        // Taken back.
        assert_eq!(read(&reaction(Some("A1"), "")), Came::Reacted { id: "A1".into(), emoji: String::new() });
        // Without a message it is for, there is nothing to do.
        assert_eq!(read(&reaction(None, "❤")), Came::Nothing);
        assert_eq!(read(&reaction(Some(""), "❤")), Came::Nothing);
    }

    #[test]
    fn names_pins_and_timers() {
        let mut c = wa::ContextInfo::default();
        c.mentioned_jid = vec!["77@lid".into()];
        c.expiration = Some(86_400);
        let s = said(&wa::Message::text_with_context("Hi @77", c));
        assert_eq!((s.named, s.all, s.timer), (vec!["77@lid".to_string()], false, 86_400));

        let mut key = wa::MessageKey::default();
        key.id = Some("A1".into());
        let mut m = wa::Message::default();
        let mut p = wa::message::PinInChatMessage::default();
        p.key = MessageField::some(key.clone());
        p.r#type = Some(wa::message::pin_in_chat_message::Type::PIN_FOR_ALL);
        m.pin_in_chat_message = MessageField::some(p);
        assert_eq!(read(&m), Came::Pinned { id: "A1".into(), seconds: WEEK, on: true });

        let mut m = wa::Message::default();
        let mut k = wa::message::KeepInChatMessage::default();
        k.key = MessageField::some(key);
        k.keep_type = Some(wa::KeepType::UNDO_KEEP_FOR_ALL);
        m.keep_in_chat_message = MessageField::some(k);
        assert_eq!(read(&m), Came::Kept { id: "A1".into(), on: false });

        let mut m = wa::Message::default();
        let mut p = wa::message::ProtocolMessage::default();
        p.r#type = Some(wa::message::protocol_message::Type::EPHEMERAL_SETTING);
        p.ephemeral_expiration = Some(604_800);
        m.protocol_message = MessageField::some(p);
        assert_eq!(read(&m), Came::Timer(604_800));
    }

    #[test]
    fn unknown_is_shown_and_keys_are_not() {
        assert_eq!(read(&wa::Message::default()), Came::Nothing);
        let mut m = wa::Message::default();
        m.request_payment_message = MessageField::some(Default::default());
        assert_eq!(said(&m).kind, Kind::Other);
        let mut m = wa::Message::default();
        m.secret_encrypted_message = MessageField::some(Default::default());
        assert_eq!(read(&m), Came::Nothing);
    }

    #[test]
    fn a_list_of_contacts_is_named_or_counted() {
        let one = |name: &str| {
            let mut c = wa::message::ContactMessage::default();
            (c.display_name, c.vcard) = (Some(name.into()), Some("BEGIN:VCARD\nEND:VCARD".into()));
            c
        };
        let array = |names: &[&str]| {
            let mut m = wa::Message::default();
            let mut all = wa::message::ContactsArrayMessage::default();
            (all.display_name, all.contacts) = (Some("Shared".into()), names.iter().map(|n| one(n)).collect());
            m.contacts_array_message = MessageField::some(all);
            m
        };
        // One is called by its name, more by how many they are.
        assert_eq!(said(&array(&["Maya"])).detail, "Maya");
        assert_eq!(said(&array(&["Maya", "Ali", "Ruth"])).detail, "3 people");
    }

    #[test]
    fn lengths() {
        assert_eq!((length(5), length(3661)), ("0:05".into(), "1:01:01".into()));
    }
}
