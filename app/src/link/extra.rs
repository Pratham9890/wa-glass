//! Polls, contacts, places, voice messages, addresses, and messages that go
//! out later.

use super::*;
use crate::model::{Card, More, Vote};
use whatsapp_rust::media::{AudioOptions, VideoOptions};
use whatsapp_rust::wacore::poll::{PollVoteCiphertext, compute_option_hash};
use whatsapp_rust::wacore::scheduled::{ScheduledMessage, ScheduledRevealKey};

/// A page is not read further than this to find out what it says it is.
const PAGE: u64 = 600_000;
const PICTURE: u64 = 6_000_000;

/// The part of a message that says something, without what is around it.
pub fn inside(whole: &wa::Message) -> &wa::Message {
    let base = whole.get_base_message();
    base.lottie_sticker_message.as_option().and_then(|l| l.message.as_option()).unwrap_or(base)
}

/// Seconds in "1:23".
pub fn seconds(text: &str) -> u32 {
    text.split(':').fold(0, |all, p| all * 60 + p.trim().parse::<u32>().unwrap_or(0))
}

fn secret_of(raw: &wa::Message) -> Option<Vec<u8>> {
    let c = raw.message_context_info.as_option().or(raw.get_base_message().message_context_info.as_option())?;
    c.message_secret.clone()
}

/// What a message of yours that has no file looks like for WhatsApp.
pub fn build(m: &Message, context: Option<wa::ContextInfo>) -> Option<wa::Message> {
    let context = context.map(MessageField::some).unwrap_or_default();
    let mut out = wa::Message::default();
    match &m.more {
        More::Poll { options, most, right, .. } => {
            let mut p = wa::message::PollCreationMessage::default();
            p.name = Some(m.detail.clone());
            let option = |name: &String| {
                let mut o = wa::message::poll_creation_message::Option::default();
                o.option_name = Some(name.clone());
                o
            };
            p.options = options.iter().map(option).collect();
            p.selectable_options_count = Some(*most);
            p.context_info = context;
            if let Some(r) = right.and_then(|r| options.get(r)) {
                p.poll_type = Some(wa::message::PollType::QUIZ);
                p.correct_answer = MessageField::some(option(r));
            }
            // As WhatsApp Web does it: one that takes one answer has another
            // place than one that takes several.
            if right.is_some() {
                out.poll_creation_message_v5 = MessageField::some(p);
            } else if *most == 1 {
                out.poll_creation_message_v3 = MessageField::some(p);
            } else {
                out.poll_creation_message = MessageField::some(p);
            }
            let mut c = wa::MessageContextInfo::default();
            c.message_secret = Some(whatsapp_rust::wacore::reporting_token::generate_message_secret().to_vec());
            out.message_context_info = MessageField::some(c);
        }
        More::Cards(all) => {
            let one = |c: &Card| {
                let mut p = wa::message::ContactMessage::default();
                (p.display_name, p.vcard) = (Some(c.name.clone()), Some(read::vcard(c)));
                p
            };
            if let [c] = all.as_slice() {
                let mut p = one(c);
                p.context_info = context;
                out.contact_message = MessageField::some(p);
            } else {
                let mut p = wa::message::ContactsArrayMessage::default();
                (p.display_name, p.contacts, p.context_info) = (Some(format!("{} contacts", all.len())), all.iter().map(one).collect(), context);
                out.contacts_array_message = MessageField::some(p);
            }
        }
        More::Place { lat, long, name, address, .. } => {
            let mut p = wa::message::LocationMessage::default();
            (p.degrees_latitude, p.degrees_longitude) = (Some(*lat), Some(*long));
            p.name = Some(name.clone()).filter(|n| !n.is_empty());
            p.address = Some(address.clone()).filter(|n| !n.is_empty());
            p.context_info = context;
            out.location_message = MessageField::some(p);
        }
        _ => return None,
    }
    Some(out)
}

/// Text with what is behind the address in it.
pub fn with_link(out: &mut wa::Message, more: &More) {
    let More::Link { url, title, about, picture } = more else { return };
    if let Some(t) = out.conversation.take() {
        let mut e = wa::message::ExtendedTextMessage::default();
        e.text = Some(t);
        out.extended_text_message = MessageField::some(e);
    }
    let Some(e) = out.extended_text_message.as_option_mut() else { return };
    e.matched_text = Some(url.clone());
    e.title = Some(title.clone());
    e.description = Some(about.clone());
    e.jpeg_thumbnail = Some(picture.clone()).filter(|p| !p.is_empty());
}

/// The message for a file that is up there, if it is none of the two kinds
/// the rest of this file makes.
pub fn sound_or_film(m: &Message, mime: String, caption: String, context: Option<Box<wa::ContextInfo>>, up: whatsapp_rust::upload::UploadResponse) -> wa::Message {
    let media = m.media.clone().unwrap_or_default();
    let long = seconds(&m.detail);
    match &m.more {
        More::Voice { wave, song } => {
            let mut o = AudioOptions::default().with_duration_seconds(long).with_ptt(!song);
            o = if *song { o.with_mimetype(mime) } else { o.with_mimetype("audio/ogg; codecs=opus") };
            if !wave.is_empty() {
                o = o.with_waveform(wave.clone());
            }
            if let Some(c) = context {
                o = o.with_context_info(c);
            }
            whatsapp_rust::media::audio_message(up, o)
        }
        More::Sticker { moves, .. } => {
            let mut s = wa::message::StickerMessage::default();
            s.url = Some(up.url);
            s.direct_path = Some(up.direct_path);
            s.media_key = Some(up.media_key.to_vec());
            s.file_sha256 = Some(up.file_sha256.to_vec());
            s.file_enc_sha256 = Some(up.file_enc_sha256.to_vec());
            s.file_length = Some(up.file_length);
            s.media_key_timestamp = Some(up.media_key_timestamp);
            s.mimetype = Some("image/webp".into());
            (s.width, s.height) = (Some(media.width), Some(media.height));
            s.is_animated = Some(*moves);
            s.context_info = context.map(|c| MessageField::some(*c)).unwrap_or_default();
            let mut out = wa::Message::default();
            out.sticker_message = MessageField::some(s);
            out
        }
        _ => {
            let (round, gif) = if let More::Video { round, gif } = m.more { (round, gif) } else { (false, false) };
            let mut o = VideoOptions::default().with_mimetype("video/mp4").with_duration_seconds(long).with_gif_playback(gif);
            if !caption.is_empty() {
                o = o.with_caption(caption);
            }
            if !media.preview.is_empty() {
                o = o.with_jpeg_thumbnail(media.preview);
            }
            if let Some(c) = context {
                o = o.with_context_info(c);
            }
            let mut out = whatsapp_rust::media::video_message(up, o);
            if let Some(v) = out.video_message.as_option_mut() {
                (v.width, v.height) = (Some(media.width), Some(media.height));
            }
            if round {
                out.ptv_message = std::mem::take(&mut out.video_message);
            }
            out
        }
    }
}

/// So that it can be opened once only.
pub fn once(out: wa::Message) -> wa::Message {
    let mut out = out;
    if let Some(i) = out.image_message.as_option_mut() {
        i.view_once = Some(true);
    } else if let Some(v) = out.video_message.as_option_mut() {
        v.view_once = Some(true);
    } else if let Some(a) = out.audio_message.as_option_mut() {
        a.view_once = Some(true);
    } else {
        return out;
    }
    let mut inner = wa::message::FutureProofMessage::default();
    inner.message = MessageField::some(out);
    let mut whole = wa::Message::default();
    whole.view_once_message_v2 = MessageField::some(inner);
    whole
}

impl Inner {
    /// Somebody chose something in a poll. Returns whether it was that.
    pub(super) async fn vote_came(&self, client: &Client, message: &Message, raw: &wa::Message, news: bool) -> bool {
        let Some(u) = raw.get_base_message().poll_update_message.as_option() else { return false };
        let done = async {
            let id = u.poll_creation_message_key.as_option()?.id.clone()?;
            let vote = u.vote.as_option()?;
            let poll = self.store.message(&message.chat, &id).ok().flatten()?;
            let whole = wa::Message::decode_from_slice(&poll.raw).ok()?;
            let secret = secret_of(&whole)?;
            let (creator, voter) = (Jid::from_str(&poll.sender).ok()?, Jid::from_str(&message.sender).ok()?);
            let sealed = PollVoteCiphertext { enc_payload: vote.enc_payload.as_deref()?, enc_iv: vote.enc_iv.as_deref()? };
            let hashes = client.polls().decrypt_vote_raw(sealed, &secret, &id, &creator, &voter).await.ok()?;
            self.vote_is(&poll, &message.sender, &hashes, u.sender_timestamp_ms.unwrap_or(message.time), news);
            Some(())
        };
        done.await;
        true
    }

    /// Writes down what somebody chose, given as WhatsApp names the options.
    pub(super) fn vote_is(&self, poll: &Message, who: &str, hashes: &[Vec<u8>], time: i64, news: bool) {
        let More::Poll { options, .. } = &poll.more else { return };
        let picks = options.iter().enumerate().filter(|(_, o)| hashes.iter().any(|h| h.as_slice() == compute_option_hash(o))).map(|(n, _)| n).collect();
        self.voted(&poll.chat, &poll.id, Vote { who: who.into(), picks, time }, news);
    }

    fn voted(&self, chat: &str, id: &str, vote: Vote, news: bool) {
        if let Ok(votes) = self.store.vote(chat, id, vote)
            && news
        {
            self.say(News::Votes { chat: chat.into(), id: id.into(), votes });
        }
    }

    /// Your own choice.
    pub(super) async fn vote(&self, client: &Client, chat: PersonId, id: String, picks: Vec<usize>) {
        let me = self.me(client);
        let Some(poll) = self.store.message(&chat, &id).ok().flatten() else { return };
        let before = poll.votes.iter().find(|v| v.who == me).cloned().unwrap_or(Vote { who: me.clone(), ..Default::default() });
        self.voted(&chat, &id, Vote { who: me.clone(), picks: picks.clone(), time: now() }, true);
        let sent = async {
            let More::Poll { options, by, .. } = &poll.more else { return None };
            let whole = wa::Message::decode_from_slice(&poll.raw).ok()?;
            let secret = secret_of(&whole)?;
            let names: Vec<String> = picks.iter().filter_map(|p| options.get(*p).cloned()).collect();
            let creator = if by.is_empty() { Jid::from_str(&poll.sender).ok()? } else { Jid::from_str(by).ok()? };
            client.polls().vote_raw(Jid::from_str(&chat).ok()?, &id, &creator, &secret, &names).await.ok()
        };
        if sent.await.is_none() {
            self.voted(&chat, &id, Vote { time: now(), ..before }, true);
            self.say(News::Problem("WhatsApp didn't accept your vote".into()));
        }
    }

    /// You listened to a voice message, and its sender may know.
    pub(super) async fn heard(&self, client: &Client, chat: PersonId, id: String) {
        let _ = self.store.hear(&chat, vec![id.clone()]);
        let Some(m) = self.store.message(&chat, &id).ok().flatten().filter(|m| !m.own) else { return };
        let Ok(to) = Jid::from_str(&chat) else { return };
        let who = Jid::from_str(&m.sender).ok().filter(|_| to.is_group());
        let _ = client.mark_as_played(&to, who.as_ref(), &[&id]).await;
    }

    /// Gives WhatsApp a message that goes out later.
    pub(super) async fn later(&self, client: &Client, mut message: Message, out: wa::Message) {
        use whatsapp_rust::{ScheduledAcknowledgement, ScheduledError};
        let Ok(to) = Jid::from_str(&message.chat) else { return };
        let (old, chat) = (message.id.clone(), message.chat.clone());
        let failed = |why: &str| {
            let file = self.store.message(&chat, &old).ok().flatten().and_then(|m| m.media).and_then(|m| m.file);
            let _ = self.store.remove(&chat, &old);
            // Its copy goes with it, unless another message shows it.
            if let Some(file) = file {
                self.drop_files(vec![file]);
            }
            self.say(News::Gone { chat: chat.clone(), id: old.clone() });
            // What was written comes back into the field.
            self.say(News::NotLater { chat: chat.clone(), text: message.text.clone(), why: why.into() });
        };
        let mut plan = match client.scheduled().prepare(to, out.clone(), (message.due / 1000) as u64) {
            Ok(p) => p,
            Err(_) => return failed("Only text, photos and videos can be scheduled."),
        };
        let done = plan.publish().await;
        let id = match &done {
            Ok(d) if !matches!(d.acknowledgement, ScheduledAcknowledgement::Rejected { .. }) => d.send.message_id.to_string(),
            Err(ScheduledError::Disabled | ScheduledError::MediaDisabled) => return failed("WhatsApp doesn't allow scheduled messages for this account yet"),
            Err(ScheduledError::OutsideWindow { min, max }) => return failed(&format!("It has to be between {} minutes and {} days from now", min.div_ceil(60), max / 86_400)),
            _ => return failed("WhatsApp didn't accept that. Try again in a moment."),
        };
        // It has the id WhatsApp gave it from now on.
        let _ = self.store.remove(&chat, &old);
        self.say(News::Gone { chat: chat.clone(), id: old.clone() });
        message.id = id;
        message.status = Status::Waiting;
        message.raw = out.encode_to_vec();
        let _ = self.store.add(vec![message.clone()]);
        let _ = self.store.due(&chat, &message.id, message.due, plan.reveal_key_id());
        self.message_row(&chat, &message.id);
    }

    /// A message the server kept for you went out, or could not.
    pub(super) fn is_out(&self, key: &str, well: bool) {
        let Some((chat, id)) = self.store.due_of(key).ok().flatten() else { return };
        let _ = self.store.is_out(&chat, &id, now());
        let _ = self.store.set_status(&chat, vec![id.clone()], if well { Status::Sent } else { Status::Failed });
        self.message_row(&chat, &id);
    }

    /// Takes a message back before it goes out.
    pub(super) async fn not_later(&self, client: &Client, chat: PersonId, id: String) {
        let key = self.store.due_key(&chat, &id).unwrap_or_default();
        let done = async {
            let to = Jid::from_str(&chat).ok()?;
            let target = MessageRef::new(&to, MessageId::new(id.as_str()).ok()?, None, true).ok()?;
            client.scheduled().unschedule(&target, &key).await.ok()
        };
        if done.await.is_none() {
            return self.say(News::Problem("WhatsApp didn't accept that. The message will still be sent.".into()));
        }
        let file = self.store.message(&chat, &id).ok().flatten().and_then(|m| m.media).and_then(|m| m.file);
        if self.store.remove(&chat, &id).is_ok() {
            // Its copy goes with it, unless another message shows it.
            if let Some(file) = file {
                self.drop_files(vec![file]);
            }
            self.say(News::Gone { chat, id });
        }
    }

    /// A message of somebody that opens later: it waits until its key comes.
    pub(super) fn sealed(&self, message: &Message, raw: &wa::Message) -> bool {
        let Some(s) = ScheduledMessage::from_message(raw) else { return false };
        let kept = Message { raw: raw.encode_to_vec(), ..message.clone() };
        let _ = self.store.seal(s.reveal_key_id(), kept);
        true
    }

    pub(super) async fn unsealed(&self, client: &Client, id: &str, key: &ScheduledRevealKey) {
        let Some(mut m) = self.store.unseal(id).ok().flatten() else { return };
        let Ok(raw) = wa::Message::decode_from_slice(&m.raw) else { return };
        let Some(open) = ScheduledMessage::from_message(&raw).and_then(|s| s.open(key).ok()) else { return };
        m.raw.clear();
        m.time = now();
        let _ = self.keep(client, m, &open, true).await;
    }

    /// Changes how somebody is called, for all your devices. Nothing: they
    /// are no contact any more.
    pub(super) async fn contact(&self, client: &Client, who: PersonId, name: Option<String>) {
        let Ok(jid) = Jid::from_str(&who) else { return };
        let done = match &name {
            Some(n) => client.chat_actions().save_contact(&jid, Some(n.clone()), n.split_whitespace().next().map(str::to_string), true).await,
            None => client.chat_actions().remove_contact(&jid).await,
        };
        if done.is_err() {
            return self.say(News::Problem("WhatsApp didn't accept that. Contacts need a phone number.".into()));
        }
        self.person(PersonChange { phone: digits(&who), id: who, name: Some(name.unwrap_or_default()), ..Default::default() });
    }

    /// Messages from before this app knew what else they say.
    pub(super) fn look_again(&self) {
        let mut any = false;
        while let Ok(all) = self.store.without_more(400)
            && !all.is_empty()
        {
            let known = all
                .into_iter()
                .map(|mut m| {
                    if let Ok(raw) = wa::Message::decode_from_slice(&m.raw)
                        && !m.raw.is_empty()
                        && let Came::Said(s) = read::read(&raw)
                        && m.kind != Kind::Deleted
                    {
                        any |= s.more != More::None;
                        (m.kind, m.more) = (s.kind, s.more);
                        m.detail = if s.detail.is_empty() { m.detail } else { s.detail };
                    }
                    m
                })
                .collect();
            if self.store.set_more(known).is_err() {
                return;
            }
        }
        if any {
            self.say(News::Everything);
        }
    }
}

// ----- what is behind an address -----

/// The first address in a text.
pub fn address(text: &str) -> Option<&str> {
    let at = text.find("https://").or_else(|| text.find("http://"))?;
    let url = text[at..].split(|c: char| c.is_whitespace() || "<>\"".contains(c)).next()?;
    let url = url.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '\'']);
    (url.len() > 10 && url.contains('.')).then_some(url)
}

/// Whether this address may be asked: only pages of the internet, never
/// something at home or in this PC.
fn outside(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default().split(':').next().unwrap_or_default().to_lowercase();
    let numbers = host.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    host.contains('.') && !numbers && !host.starts_with('[') && !host.ends_with(".local") && !host.ends_with(".lan") && !host.ends_with(".internal") && !host.ends_with(".home.arpa")
}

fn load(url: &str, most: u64) -> Option<(String, Vec<u8>)> {
    if !outside(url) {
        return None;
    }
    let r = glass_kit::web::agent().get(url).header("User-Agent", "Mozilla/5.0 (compatible; LinkPreview)").header("Accept-Language", "en").call().ok()?;
    let kind = r.headers().get("content-type").and_then(|t| t.to_str().ok()).unwrap_or_default().to_lowercase();
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(r.into_body().into_reader(), most), &mut out).ok()?;
    Some((kind, out))
}

/// Asks a page what it is. Waits for the internet.
pub fn peek(url: &str) -> Option<More> {
    let (kind, page) = load(url, PAGE)?;
    if !kind.contains("html") {
        return None;
    }
    let page = String::from_utf8_lossy(&page);
    let (title, about, picture) = said_by(&page);
    if title.is_empty() {
        return None;
    }
    let picture = picture.map(|p| whole_address(url, &p)).and_then(|p| load(&p, PICTURE)).and_then(|(_, data)| {
        let p = glass_kit::image::load_from_memory(&data).ok()?;
        let mut jpeg = Vec::new();
        let small = glass_kit::image::DynamicImage::ImageRgb8(p.thumbnail(320, 320).to_rgb8());
        glass_kit::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut std::io::Cursor::new(&mut jpeg), 72).encode_image(&small).ok()?;
        Some(jpeg)
    });
    let short = |t: String, n: usize| t.chars().take(n).collect::<String>();
    Some(More::Link { url: url.into(), title: short(title, 160), about: short(about, 240), picture: picture.unwrap_or_default() })
}

/// The address of something on a page.
fn whole_address(page: &str, there: &str) -> String {
    if there.starts_with("http") {
        return there.into();
    }
    if let Some(rest) = there.strip_prefix("//") {
        return format!("https://{rest}");
    }
    let start = page.find("://").map_or(0, |i| i + 3);
    let host = page[start..].find('/').map_or(page.len(), |i| i + start);
    if there.starts_with('/') { format!("{}{there}", &page[..host]) } else { format!("{}/{there}", &page[..host]) }
}

/// Title, description and picture of a page.
fn said_by(page: &str) -> (String, String, Option<String>) {
    let lower = page.to_ascii_lowercase();
    let mut found: HashMap<String, String> = HashMap::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<meta") {
        let start = at + i;
        let Some(len) = lower[start..].find('>') else { break };
        let tag = &page[start..start + len];
        at = start + len;
        let name = part(tag, "property").or_else(|| part(tag, "name")).unwrap_or_default().to_lowercase();
        if let Some(c) = part(tag, "content").filter(|c| !c.trim().is_empty()) {
            found.entry(name).or_insert(c);
        }
    }
    let title = lower.find("<title").and_then(|i| {
        let from = i + lower[i..].find('>')? + 1;
        Some(plain(&page[from..from + lower[from..].find("</title")?]))
    });
    let mut get = |names: &[&str]| names.iter().find_map(|n| found.remove(*n));
    let t = get(&["og:title", "twitter:title"]).or(title).unwrap_or_default();
    let d = get(&["og:description", "description", "twitter:description"]).unwrap_or_default();
    (t.trim().into(), d.trim().into(), get(&["og:image:secure_url", "og:image", "twitter:image", "og:image:url"]))
}

/// The value of one attribute of a tag.
fn part(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find(name) {
        let start = at + i;
        at = start + name.len();
        let before = lower[..start].chars().next_back().is_some_and(char::is_whitespace);
        let rest = tag[at..].trim_start();
        let Some(rest) = rest.strip_prefix('=').filter(|_| before) else { continue };
        let rest = rest.trim_start();
        let quote = rest.chars().next()?;
        let value = if quote == '"' || quote == '\'' { rest[1..].split(quote).next()? } else { rest.split(char::is_whitespace).next()? };
        return Some(plain(value));
    }
    None
}

/// Without "&amp;" and its friends, on one line.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e < 10);
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => {
                let n = n.strip_prefix('#')?;
                let v = if let Some(h) = n.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok()? } else { n.parse().ok()? };
                char::from_u32(v)
            }
        });
        if let (Some(c), Some(e)) = (c, end) {
            out.push(c);
            rest = &rest[e + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_in_a_text() {
        assert_eq!(address("Look: https://a.example/b?c=1."), Some("https://a.example/b?c=1"));
        assert_eq!(address("nothing here"), None);
        for (url, may) in [("https://a.example/x", true), ("http://192.168.1.1/", false), ("http://localhost/", false), ("https://x@10.0.0.1:80/", false), ("http://nas.local", false), ("file:///c:/a", false), ("http://[::1]/", false)] {
            assert_eq!(outside(url), may, "{url}");
        }
    }

    #[test]
    fn a_page_says_what_it_is() {
        let page = r#"<html><head><TITLE>Old &amp; plain</TITLE><meta name="description" content="About &#39;it&#39;">
            <meta property='og:title' content='The  title'/><meta content="/p.jpg" property="og:image"></head>"#;
        let (t, d, p) = said_by(page);
        assert_eq!((t.as_str(), d.as_str(), p.as_deref()), ("The title", "About 'it'", Some("/p.jpg")));
        assert_eq!(whole_address("https://a.example/x/y", "/p.jpg"), "https://a.example/p.jpg");
        assert_eq!(said_by("<title>Only &lt;this&gt;</title>").0, "Only <this>");
        assert_eq!(said_by("ä<title").0, "");
    }

    #[test]
    fn what_is_made_here_reads_the_same() {
        let read = |m: &Message| match read::read(&build(m, None).unwrap()) {
            Came::Said(s) => (s.kind, s.detail, s.more),
            other => panic!("{other:?}"),
        };
        let poll = |most, right| More::Poll { options: vec!["Red".into(), "Blue".into()], most, right, by: String::new() };
        for more in [poll(0, None), poll(1, None), poll(1, Some(1))] {
            let m = Message { kind: Kind::Poll, detail: "Which?".into(), more: more.clone(), ..Default::default() };
            assert_eq!(read(&m), (Kind::Poll, "Which?".into(), more));
            assert!(secret_of(&build(&m, None).unwrap()).is_some_and(|s| s.len() == 32));
        }
        let more = More::Cards(vec![Card { name: "Maya Lind".into(), phones: vec!["491510000001".into()] }]);
        assert_eq!(read(&Message { more: more.clone(), ..Default::default() }), (Kind::Contact, "Maya Lind".into(), more));
        let more = More::Place { lat: 52.5, long: 13.4, name: "Harbour".into(), address: String::new(), live: false, picture: vec![] };
        assert_eq!(read(&Message { more: more.clone(), ..Default::default() }).2, more);
        assert_eq!((seconds("1:23"), seconds("0:07"), seconds("1:00:01")), (83, 7, 3601));
    }

    #[test]
    fn text_with_an_address_keeps_its_words() {
        let more = More::Link { url: "https://a.example".into(), title: "A".into(), about: "b".into(), picture: vec![1, 2] };
        let mut out = wa::Message::text("See https://a.example");
        with_link(&mut out, &more);
        let Came::Said(s) = read::read(&out) else { panic!() };
        assert_eq!((s.text.as_str(), s.more), ("See https://a.example", more));
    }

    #[test]
    fn seen_once() {
        let mut m = wa::Message::default();
        m.image_message = MessageField::some(wa::message::ImageMessage::default());
        assert!(once(m).is_view_once());
    }
}
