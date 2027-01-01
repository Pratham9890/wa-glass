//! Groups, status posts, channels, calls that were, and who may see what.

use super::*;
use crate::model::{Call, Channel, Ended, GroupChange, GroupInfo, Member, STATUS, Vote, Yourself};
use whatsapp_rust::wacore::iq::privacy::{PrivacyCategory, PrivacyValue};
use whatsapp_rust::wacore::poll::compute_option_hash;
use whatsapp_rust::{GroupCreateOptions, GroupDescription, GroupParticipantOptions, GroupSubject, IqError, MemberAddMode, MembershipApprovalMode};

/// A status post is gone after this many milliseconds.
pub const DAY: i64 = 24 * 3_600_000;
/// So many posts of a channel are read at once.
const POSTS: u32 = 30;
/// A profile picture has this many pixels on every side.
const FACE: u32 = 640;

fn no(what: &str) -> News {
    News::Problem(format!("WhatsApp didn't accept that{what}"))
}
/// Why WhatsApp did not change something, without anything private.
fn why_not(e: &IqError) -> String {
    match e {
        IqError::ServerError { code: 429, .. } => "Too many changes at once. Try again in a few minutes".into(),
        IqError::ServerError { code, .. } => format!("WhatsApp didn't accept that (error {code})"),
        IqError::Timeout => "WhatsApp didn't answer. Try again in a moment".into(),
        IqError::NotConnected | IqError::Socket(_) | IqError::Disconnected(_) => "The connection was lost. Try again in a moment".into(),
        _ => "That couldn't be changed. Try again in a moment".into(),
    }
}
const ADMINS: &str = ". Only admins can do that in this group.";

/// A square JPEG out of the middle of a picture.
pub fn square(bytes: &[u8]) -> Option<Vec<u8>> {
    let p = glass_kit::pics::upright(bytes)?.0;
    let side = p.width().min(p.height());
    let p = p.crop_imm((p.width() - side) / 2, (p.height() - side) / 2, side, side);
    let p = p.resize_exact(FACE.min(side.max(192)), FACE.min(side.max(192)), glass_kit::image::imageops::FilterType::Triangle).to_rgb8();
    let mut out = Vec::new();
    glass_kit::image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::Cursor::new(&mut out), 86).encode_image(&p).ok()?;
    Some(out)
}

async fn face_of(path: PathBuf) -> Option<Vec<u8>> {
    tokio::task::spawn_blocking(move || square(&std::fs::read(path).ok()?)).await.ok()?
}

/// How a call ended, from what the phone wrote down.
fn ended(r: Option<wa::call_log_record::CallResult>, own: bool) -> Ended {
    use wa::call_log_record::CallResult as R;
    match r {
        Some(R::CONNECTED | R::ONGOING) => Ended::Talked,
        Some(R::ACCEPTEDELSEWHERE) => Ended::Elsewhere,
        Some(R::REJECTED) => Ended::Refused,
        Some(R::CANCELLED | R::ABANDONED) if own => Ended::Refused,
        Some(R::FAILED | R::INVALID | R::UNAVAILABLE) => Ended::Failed,
        _ if own => Ended::Refused,
        _ => Ended::Missed,
    }
}

fn channel_of(m: &whatsapp_rust::NewsletterMetadata) -> Channel {
    use whatsapp_rust::{NewsletterRole as R, NewsletterVerification as V};
    Channel {
        id: m.jid.to_non_ad_string(),
        name: m.name.clone(),
        about: m.description.clone().unwrap_or_default(),
        followers: m.subscriber_count,
        muted: m.muted.unwrap_or(false),
        follows: matches!(m.role, Some(R::Owner | R::Admin | R::Subscriber)),
        verified: matches!(m.verification, V::Verified),
    }
}

/// Whether what came back for a picture really is one: a JPEG, a PNG or a WebP.
fn picture(b: &[u8]) -> bool {
    b.starts_with(&[0xff, 0xd8, 0xff])
        || b.starts_with(&[0x89, 0x50, 0x4e, 0x47])
        || (b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP"))
}

impl Inner {
    /// The id of somebody as this group knows them.
    async fn as_in(&self, client: &Client, chat: &str, who: &str) -> Option<Jid> {
        let jid = Jid::from_str(who).ok()?;
        if jid.is_pn()
            && self.by_lid.lock().unwrap().contains(chat)
            && let Ok(Some(e)) = client.get_lid_pn_entry(&jid).await
        {
            return Some(Jid::lid(e.lid.as_ref()));
        }
        Some(jid)
    }

    // ----- groups -----

    pub(super) async fn group_info(&self, client: &Client, chat: PersonId) {
        let Ok(jid) = Jid::from_str(&chat) else { return };
        let Ok(g) = client.groups().fetch_metadata(&jid).await else {
            return self.say(News::Problem("Couldn't load this group".into()));
        };
        let me = self.me(client);
        let mut members = Vec::with_capacity(g.participants.len());
        for p in &g.participants {
            members.push(Member {
                who: self.name(client, &p.jid).await,
                admin: p.is_admin(),
                owner: p.is_super_admin(),
                label: p.details.as_ref().and_then(|d| d.participant_label.as_ref()).map(|l| l.to_string()).unwrap_or_default(),
            });
        }
        let admin = members.iter().any(|m| m.who == me && m.admin);
        let link = if admin { client.groups().get_invite_link(&jid, false).await.unwrap_or_default() } else { String::new() };
        let mut asking = Vec::new();
        if admin && g.membership_approval {
            for r in client.groups().get_membership_requests(&jid).await.unwrap_or_default() {
                asking.push(self.name(client, &r.jid).await);
            }
        }
        self.say(News::Group(GroupInfo {
            chat,
            name: g.subject.clone().unwrap_or_default(),
            about: g.description.clone().unwrap_or_default(),
            made: g.creation_time.unwrap_or(0) as i64 * 1000,
            members,
            locked: g.is_locked,
            quiet: g.is_announcement,
            adds: matches!(g.member_add_mode, Some(MemberAddMode::AllMemberAdd)),
            approval: g.membership_approval,
            shares: g.has_group_history,
            link,
            asking,
        }));
    }

    pub(super) async fn group_change(&self, client: &Client, chat: PersonId, what: GroupChange) {
        let Ok(jid) = Jid::from_str(&chat) else { return };
        let g = client.groups();
        let done = match what {
            GroupChange::Name(n) => match GroupSubject::new(n) {
                Ok(s) => g.set_subject(&jid, s).await.is_ok(),
                Err(_) => return self.say(News::Problem("That name is too long".into())),
            },
            GroupChange::About(t) => {
                let new = if t.trim().is_empty() { Ok(None) } else { GroupDescription::new(t).map(Some) };
                match new {
                    Ok(d) => g.set_description(&jid, d, Default::default()).await.is_ok(),
                    Err(_) => return self.say(News::Problem("That text is too long".into())),
                }
            }
            GroupChange::Photo(None) => g.remove_profile_picture(&jid).await.is_ok(),
            GroupChange::Photo(Some(path)) => match face_of(path).await {
                Some(p) => {
                    let done = g.set_profile_picture(&jid, p).await.is_ok();
                    if done {
                        self.faces.lock().unwrap().remove(&chat);
                        self.face(client, &chat, true).await;
                    }
                    done
                }
                None => return self.say(News::Problem("This picture can't be opened".into())),
            },
            GroupChange::Locked(on) => g.set_locked(&jid, on).await.is_ok(),
            GroupChange::Quiet(on) => g.set_announce(&jid, on).await.is_ok(),
            GroupChange::Adds(on) => g.set_member_add_mode(&jid, if on { MemberAddMode::AllMemberAdd } else { MemberAddMode::AdminAdd }).await.is_ok(),
            GroupChange::Approval(on) => g.set_membership_approval(&jid, if on { MembershipApprovalMode::On } else { MembershipApprovalMode::Off }).await.is_ok(),
            GroupChange::Shares(on) => g.set_group_history(&jid, on).await.is_ok(),
            GroupChange::NewLink => g.get_invite_link(&jid, true).await.is_ok(),
            GroupChange::Label(l) => g.update_member_label(&jid, l).await.is_ok(),
            GroupChange::Add(who) => {
                let mut all = Vec::new();
                for w in who {
                    all.extend(self.as_in(client, &chat, &w).await);
                }
                match g.add_participants(&jid, &all).await {
                    Ok(answers) => {
                        for a in answers.iter().filter(|a| !a.is_ok()) {
                            let who = self.name(client, &a.jid).await;
                            let name = self.store.person(&who).ok().flatten().unwrap_or_else(|| person_of(&who)).title();
                            self.say(News::Problem(format!("{name} can't be added directly. Send them the invite link instead.")));
                        }
                        true
                    }
                    Err(_) => false,
                }
            }
            GroupChange::Remove(who) | GroupChange::Admin(who, _) | GroupChange::Answer(who, _) if who.is_empty() => return,
            GroupChange::Remove(who) => match self.as_in(client, &chat, &who).await {
                Some(j) => g.remove_participants(&jid, &[j]).await.is_ok_and(|a| a.iter().all(|a| a.is_ok())),
                None => false,
            },
            GroupChange::Admin(who, on) => match self.as_in(client, &chat, &who).await {
                Some(j) if on => g.promote_participants(&jid, &[j]).await.is_ok(),
                Some(j) => g.demote_participants(&jid, &[j]).await.is_ok(),
                None => false,
            },
            GroupChange::Answer(who, yes) => match self.as_in(client, &chat, &who).await {
                Some(j) if yes => g.approve_membership_requests(&jid, &[j]).await.is_ok(),
                Some(j) => g.reject_membership_requests(&jid, &[j]).await.is_ok(),
                None => false,
            },
            GroupChange::Leave => {
                if g.leave(&jid).await.is_err() {
                    self.say(no(""));
                }
                return;
            }
        };
        if !done {
            self.say(no(ADMINS));
        }
        // As it is now, also when it did not work.
        self.group(client, &jid).await;
        self.group_info(client, chat).await;
    }

    pub(super) async fn new_group(&self, client: &Client, name: String, who: Vec<PersonId>, photo: Option<PathBuf>) {
        let mut options = GroupCreateOptions::new(name);
        for w in &who {
            if let Ok(j) = Jid::from_str(w) {
                options = options.with_participant(GroupParticipantOptions::new(j));
            }
        }
        let Ok(made) = client.groups().create_group(options).await else {
            return self.say(News::Problem("WhatsApp couldn't create the group".into()));
        };
        let jid = made.metadata.id.clone();
        let chat = jid.to_non_ad_string();
        let change = ChatChange { name: made.metadata.subject.clone(), last: Some(now()), members: Some(made.metadata.participants.len() as u32), ..Default::default() };
        self.chat_row(&chat, true, change);
        if let Some(p) = photo
            && let Some(p) = face_of(p).await
            && client.groups().set_profile_picture(&jid, p).await.is_ok()
        {
            self.face(client, &chat, true).await;
        }
        self.group(client, &jid).await;
        self.say(News::Made(chat));
    }

    pub(super) async fn join(&self, client: &Client, code: String) {
        use whatsapp_rust::JoinGroupResult as J;
        match client.groups().join_with_invite_code(&code).await {
            Ok(J::Joined(jid)) => {
                self.chat_row(&jid.to_non_ad_string(), true, ChatChange { last: Some(now()), ..Default::default() });
                self.group(client, &jid).await;
                self.say(News::Made(jid.to_non_ad_string()));
            }
            Ok(_) => self.say(News::Problem("Request sent. An admin has to approve it.".into())),
            Err(_) => self.say(News::Problem("This invite link no longer works".into())),
        }
    }

    // ----- people -----

    pub(super) async fn about(&self, client: &Client, who: PersonId) {
        let Ok(jid) = Jid::from_str(&who) else { return };
        let Ok(all) = client.contacts().get_user_info(std::slice::from_ref(&jid)).await else { return };
        if let Some(i) = all.into_values().next() {
            let user = i.username.map(|u| u.to_string()).unwrap_or_default();
            self.say(News::About { who, about: i.status.unwrap_or_default(), user });
        }
    }

    pub(super) async fn code(&self, client: &Client, who: PersonId) {
        use whatsapp_rust::SecurityCodeVersion as V;
        let code = match Jid::from_str(&who) {
            Ok(j) => client.signal().security_code(&j, V::V3).await.map_err(|_| "There is no security code yet. Send them a message first, then check again.".to_string()),
            Err(_) => Err("There is no security code for this contact".into()),
        };
        self.say(News::Code { who, code });
    }

    pub(super) async fn yourself(&self, client: &Client, what: Yourself) {
        let p = client.profile();
        let me = self.me(client);
        let done = match what {
            Yourself::Name(n) => {
                let done = p.set_push_name(&n).await.is_ok();
                if done {
                    self.say(News::Me { phone: digits(&me).unwrap_or_default(), id: me.clone(), name: n });
                }
                done
            }
            Yourself::About(t) => p.set_status_text(&t).await.is_ok(),
            Yourself::Photo(None) => p.remove_profile_picture().await.is_ok(),
            Yourself::Photo(Some(path)) => match face_of(path).await {
                Some(j) => {
                    let done = p.set_profile_picture(j).await.is_ok();
                    if done {
                        self.faces.lock().unwrap().remove(&me);
                        self.face(client, &me, true).await;
                    }
                    done
                }
                None => return self.say(News::Problem("This picture can't be opened".into())),
            },
        };
        if !done {
            self.say(no(""));
        }
    }

    // ----- privacy -----

    pub(super) async fn privacy(&self, client: &Client) {
        match client.fetch_privacy_settings().await {
            Ok(all) => self.say(News::Privacy(all.settings.iter().map(|s| (s.category.as_str().to_string(), s.value.as_str().to_string())).collect())),
            Err(_) => self.say(News::Problem("Couldn't load your privacy settings".into())),
        }
    }

    pub(super) async fn set_privacy(&self, client: &Client, what: String, value: String) {
        let (what, value) = (PrivacyCategory::from(what.as_str()), PrivacyValue::from(value.as_str()));
        if !what.is_valid_value(&value) {
            self.say(no(""));
        } else if let Err(e) = client.set_privacy_setting(what, value).await {
            self.say(News::Problem(why_not(&e)));
        }
        self.privacy(client).await;
    }

    // ----- status -----

    /// Who gets a status post: your contacts, less or only the ones that were
    /// chosen on the phone.
    fn audience(&self, client: &Client) -> (Vec<Jid>, whatsapp_rust::StatusPrivacySetting) {
        use whatsapp_rust::waproto::protobuf::EnumValue;
        use wa::sync_action_value::status_privacy_action::StatusDistributionMode as M;
        use whatsapp_rust::StatusPrivacySetting as S;
        let said = client.status().audience();
        let named: HashSet<String> = said.iter().flat_map(|s| s.user_jid.iter()).map(|j| self.alias.lock().unwrap().get(j).cloned().unwrap_or(j.clone())).collect();
        let how = match said.as_ref().and_then(|s| s.mode) {
            Some(EnumValue::Known(M::ALLOW_LIST)) => S::AllowList,
            Some(EnumValue::Known(M::DENY_LIST)) => S::DenyList,
            Some(EnumValue::Known(M::CONTACTS)) | None => S::Contacts,
            // Lists of friends this app does not know: better nobody new.
            Some(_) => S::AllowList,
        };
        let people = self.store.people().unwrap_or_default();
        let who = people.iter().filter(|p| !p.name.is_empty() && p.id.ends_with("@s.whatsapp.net") && p.id != self.me(client));
        let who = who.filter(|p| match how {
            S::AllowList => named.contains(&p.id),
            S::DenyList => !named.contains(&p.id),
            _ => true,
        });
        (who.filter_map(|p| Jid::from_str(&p.id).ok()).collect(), how)
    }

    pub(super) async fn post(self: &Arc<Self>, client: &Client, mut message: Message, path: Option<PathBuf>) {
        let fail = |why: &str| {
            let _ = self.store.set_status(STATUS, vec![message.id.clone()], Status::Failed);
            self.say(News::Status { chat: STATUS.into(), ids: vec![message.id.clone()], status: Status::Failed });
            self.say(News::Problem(why.into()));
        };
        message.expires = message.time + DAY;
        let _ = self.store.add(vec![message.clone()]);
        // You may delete it while it is still on its way: then it must not go out.
        let gone = || matches!(self.store.message(STATUS, &message.id), Ok(None));
        let (who, how) = self.audience(client);
        if who.is_empty() {
            return fail("Nobody would see this. Either your contacts aren't on this PC yet, or your phone is set to show your status to nobody.");
        }
        let Ok(id) = MessageId::new(message.id.as_str()) else { return };
        let options = whatsapp_rust::StatusSendOptions::default().with_privacy(how).with_message_id(id);
        let Some(path) = path else {
            let color = if let More::Paint { color } = message.more { color } else { crate::model::PAINTS[0] };
            let font = wa::message::extended_text_message::FontType::SYSTEM;
            if client.status().send_text(&message.text, color, font, &who, options).await.is_err() {
                return fail("WhatsApp didn't accept the status");
            }
            return self.posted(client, message).await;
        };
        let Ok(size) = std::fs::File::open(&path).and_then(|f| f.metadata()).map(|m| m.len()) else { return fail("That file can't be read") };
        let film = message.kind == Kind::Video;
        let known = message.media.clone().unwrap_or_default();
        let (small, width, height) = if film { (known.preview, known.width, known.height) } else { std::fs::read(&path).ok().and_then(|b| preview(&b)).unwrap_or_default() };
        let mime = if film { "video/mp4" } else { mime_of(&path.to_string_lossy()) };
        let folder = media_folder(&self.folder);
        let file = folder.join(media_name(&message.id, mime));
        if std::fs::create_dir_all(&folder).is_err() || (path != file && !files::copy(&path, &file).await) {
            return fail("The file can't be put in its place");
        }
        if gone() {
            self.drop_files(vec![file]);
            return;
        }
        message.media = Some(Media { mime: mime.into(), size, width, height, preview: small.clone(), file: Some(file.clone()) });
        let _ = self.store.add(vec![message.clone()]);
        self.say(News::Message(message.clone()));
        let kind = if film { MediaType::Video } else { MediaType::Image };
        let up = self.send_up(&client, &message.chat, &message.id, &file, kind).await;
        if matches!(self.store.message(STATUS, &message.id), Ok(None)) {
            return;
        }
        let Some(up) = up else { return fail("WhatsApp didn't accept the file") };
        let words = Some(message.text.as_str()).filter(|t| !t.is_empty());
        let sent = if film {
            client.status().send_video(up, small, extra::seconds(&message.detail), words, &who, options).await
        } else {
            client.status().send_image(up, small, words, &who, options).await
        };
        if sent.is_err() {
            return fail("WhatsApp didn't accept the status");
        }
        self.posted(client, message).await;
    }

    async fn posted(&self, client: &Client, message: Message) {
        // Deleted in the very moment it went out: it is taken back.
        if matches!(self.store.message(STATUS, &message.id), Ok(None)) {
            let (who, how) = self.audience(client);
            if let Ok(id) = MessageId::new(message.id.as_str()) {
                let done = client.status().revoke(id, &who, whatsapp_rust::StatusSendOptions::default().with_privacy(how)).await;
                if done.is_err() {
                    self.say(News::Problem("The status was already sent before you deleted it. Delete it on your phone.".into()));
                }
            }
            return;
        }
        let _ = self.store.set_status(STATUS, vec![message.id.clone()], Status::Sent);
        self.message_row(STATUS, &message.id);
    }

    /// Takes a post of yours back.
    pub(super) async fn unpost(&self, client: &Client, id: String) {
        let (who, how) = self.audience(client);
        let Ok(target) = MessageId::new(id.as_str()) else { return };
        // One that never went out is only here.
        let out = self.store.message(STATUS, &id).ok().flatten().is_some_and(|m| m.status >= Status::Sent);
        if out && client.status().revoke(target, &who, whatsapp_rust::StatusSendOptions::default().with_privacy(how)).await.is_err() {
            return self.say(no(""));
        }
        if let Ok(files) = self.store.take(STATUS, vec![id.clone()]) {
            self.drop_files(files);
        }
        self.say(News::Gone { chat: STATUS.into(), id });
    }

    /// Posts the phone kept, of the last day.
    pub(super) async fn old_posts(&self, client: &Client, all: &[wa::WebMessageInfo], mine: &str) {
        for w in all {
            let time = w.message_timestamp.unwrap_or(0) as i64 * 1000;
            let (Some(key), Some(raw)) = (w.key.as_option(), w.message.as_option()) else { continue };
            let Some(id) = key.id.clone().filter(|_| time + DAY > now()) else { continue };
            let own = key.from_me.unwrap_or(false);
            let sender = match w.participant.as_ref().or(key.participant.as_ref()) {
                _ if own => mine.to_string(),
                Some(p) => self.name_of(client, p).await,
                None => continue,
            };
            let m = Message { id, chat: STATUS.into(), sender, own, time, expires: time + DAY, status: Status::Sent, ..Default::default() };
            let _ = self.keep(client, m, raw, false).await;
        }
    }

    pub(super) async fn looked(&self, client: &Client, id: String) {
        let Some(m) = self.store.message(STATUS, &id).ok().flatten().filter(|m| !m.own && !m.heard) else { return };
        let _ = self.store.hear(STATUS, vec![id.clone()]);
        if let Ok(who) = Jid::from_str(&m.sender) {
            let _ = client.mark_as_read(&Jid::status_broadcast(), Some(&who), &[id.as_str()]).await;
        }
    }

    pub(super) fn viewers(&self, id: String) {
        if let Ok(who) = self.store.receipts(STATUS, &id, Status::Read) {
            self.say(News::Viewers { id, who });
        }
    }

    pub(super) fn hushed(&self) {
        if let Ok(all) = self.store.marks("hush") {
            self.say(News::Hushed(all));
        }
    }

    // ----- channels -----

    /// A channel is a chat and a person at once, so its name, its picture and
    /// its posts are kept like all others.
    async fn know(&self, client: &Client, m: &whatsapp_rust::NewsletterMetadata) -> Channel {
        let c = channel_of(m);
        let file = self.folder.join("faces").join(format!("{}.jpg", c.id.replace(|c: char| !c.is_ascii_alphanumeric(), "_")));
        let mut face = file.exists().then(|| file.clone());
        let part = file.with_extension("part");
        if face.is_none()
            && let Some(url) = m.preview_url.clone().or(m.picture_url.clone()).filter(|u| u.starts_with("https://"))
            && let Ok(r) = client.http_client().execute(whatsapp_rust::http::HttpRequest::get(url)).await
            && r.status_code == 200
            // A "200" is not yet a picture: a page or an error came back too.
            && picture(&r.body)
            && std::fs::create_dir_all(self.folder.join("faces")).is_ok()
            // Written aside first, so a file that was cut off is never shown.
            && std::fs::write(&part, &r.body).is_ok()
            && std::fs::rename(&part, &file).is_ok()
        {
            face = Some(file);
        }
        self.person(PersonChange { id: c.id.clone(), push: Some(c.name.clone()), face, ..Default::default() });
        c
    }

    pub(super) async fn channels(&self, client: &Client) {
        let Ok(all) = client.newsletter().list_subscribed().await else {
            return self.say(News::Problem("Couldn't load your channels".into()));
        };
        let mut out = Vec::new();
        for m in &all {
            let c = self.know(client, m).await;
            self.chat_row(&c.id, false, ChatChange { muted: Some(if c.muted { i64::MAX } else { 0 }), ..Default::default() });
            out.push(c);
        }
        self.say(News::Channels(out));
        // The last post of each, for the line below its name.
        for m in &all {
            let id = m.jid.to_non_ad_string();
            if self.store.newest_of_others(&id, 1).is_ok_and(|l| l.is_empty()) {
                self.posts(client, &id, None, 3).await;
            }
        }
    }

    pub(super) async fn find_channel(&self, client: &Client, code: String) {
        let found = match client.newsletter().get_metadata_by_invite(&code).await {
            Ok(m) => Ok(self.know(client, &m).await),
            Err(_) => Err("No channel found for this link".to_string()),
        };
        self.say(News::Channel(found));
    }

    pub(super) async fn follow(&self, client: &Client, chat: PersonId, on: bool) {
        let Ok(jid) = Jid::from_str(&chat) else { return };
        let n = client.newsletter();
        let done = if on { n.join(&jid).await.is_ok() } else { n.leave(&jid).await.is_ok() };
        if !done {
            return self.say(no(""));
        }
        if !on && let Ok(files) = self.store.clear(&chat, i64::MAX, true, true) {
            self.drop_files(files);
        }
        self.channels(client).await;
    }

    pub(super) async fn hush_channel(&self, client: &Client, chat: PersonId, on: bool) {
        let Ok(jid) = Jid::from_str(&chat) else { return };
        if client.newsletter().set_admin_mute(&jid, on).await.is_err() {
            return self.say(no(""));
        }
        self.chat_row(&chat, false, ChatChange { muted: Some(if on { i64::MAX } else { 0 }), ..Default::default() });
    }

    /// Reads posts of a channel into the database. Returns how many were new.
    pub(super) async fn posts(&self, client: &Client, chat: &str, before: Option<u64>, count: u32) -> Option<usize> {
        let jid = Jid::from_str(chat).ok()?;
        let all = client.newsletter().get_messages(&jid, count, before).await.ok()?;
        let mut out = Vec::new();
        let mut tallies = Vec::new();
        for p in &all {
            let id = p.server_id.to_string();
            let Some(raw) = &p.message else {
                // It was taken back.
                if self.store.message(chat, &id).is_ok_and(|m| m.is_some()) {
                    let files = self.file_of(chat, &id);
                    let _ = self.store.forget(chat, &id);
                    self.drop_files(files);
                }
                continue;
            };
            let Came::Said(said) = read::read(raw) else { continue };
            let time = p.original_timestamp.unwrap_or(p.timestamp) as i64 * 1000;
            let mut m = Message { id: id.clone(), chat: chat.into(), sender: chat.into(), time, status: Status::Sent, raw: raw.encode_to_vec(), edited: p.last_edit_timestamp_ms.is_some(), ..Default::default() };
            self.fill(client, &mut m, said).await;
            let counts: Vec<(String, u32)> = p.reactions.iter().map(|r| (r.code.clone(), r.count.min(u32::MAX as u64) as u32)).collect();
            tallies.push((id, counts, self.tally(&m, p.votes.iter().map(|v| (v.option_hash.to_vec(), v.count)).collect())));
            out.push(m);
        }
        let new = self.store.add(out).ok()?;
        for (id, reactions, votes) in tallies {
            let _ = self.store.count(chat, &id, reactions, votes);
        }
        Some(new)
    }

    /// Which option each count is for.
    fn tally(&self, m: &Message, votes: Vec<(Vec<u8>, u64)>) -> Vec<(usize, u32)> {
        let More::Poll { options, .. } = &m.more else { return Vec::new() };
        let hashes: Vec<Vec<u8>> = options.iter().map(|o| compute_option_hash(o).to_vec()).collect();
        votes.into_iter().filter_map(|(h, n)| Some((hashes.iter().position(|o| *o == h)?, n.min(u32::MAX as u64) as u32))).collect()
    }

    /// A channel was opened: its newest posts, and what changes from now on.
    pub(super) async fn watch_channel(&self, client: &Client, chat: PersonId) {
        if self.posts(client, &chat, None, POSTS).await.is_some_and(|n| n > 0) {
            self.say(News::Cleared { chat: chat.clone(), upto: 0, starred: false, whole: false });
        }
        if let Ok(j) = Jid::from_str(&chat) {
            let n = client.newsletter();
            // A channel that could not subscribe would stay quiet for good, so
            // it is tried once more, and then it says so.
            if n.subscribe_live_updates(j.clone()).await.is_err() {
                tokio::time::sleep(Duration::from_secs(3)).await;
                if n.subscribe_live_updates(j).await.is_err() {
                    self.say(News::Problem("New posts aren't loading right now. Open the channel again later.".into()));
                }
            }
        }
    }

    pub(super) async fn older_posts(&self, client: &Client, chat: PersonId) {
        let before = self.store.oldest(&chat).ok().flatten().and_then(|m| m.id.parse().ok());
        let new = self.posts(client, &chat, before, POSTS).await;
        self.say(News::Older { chat, end: new == Some(0) });
    }

    pub(super) fn counted(&self, chat: &str, id: &str, reactions: Vec<(String, u32)>, votes: Vec<(Vec<u8>, u64)>) {
        let Some(m) = self.store.message(chat, id).ok().flatten() else { return };
        let votes = self.tally(&m, votes);
        if self.store.count(chat, id, reactions, votes).is_ok()
            && let Ok(Some(m)) = self.store.message(chat, id)
        {
            self.say(News::Reactions { chat: chat.into(), id: id.into(), reactions: m.reactions });
            if m.kind == Kind::Poll {
                self.say(News::Votes { chat: chat.into(), id: id.into(), votes: m.votes });
            }
        }
    }

    /// Your emoji or your choice in a channel. Returns whether it is one.
    pub(super) async fn in_channel(&self, client: &Client, chat: &str, id: &str, emoji: &str) -> bool {
        let (Ok(jid), Ok(n)) = (Jid::from_str(chat), id.parse::<u64>()) else { return false };
        client.newsletter().send_reaction_raw(&jid, n, emoji).await.is_ok()
    }

    pub(super) async fn vote_in_channel(&self, client: &Client, chat: PersonId, id: String, picks: Vec<usize>) {
        let Some(m) = self.store.message(&chat, &id).ok().flatten() else { return };
        let (More::Poll { options, .. }, Ok(jid), Ok(n)) = (&m.more, Jid::from_str(&chat), id.parse::<u64>()) else { return };
        let hashes: Vec<[u8; 32]> = picks.iter().filter_map(|p| options.get(*p)).map(|o| compute_option_hash(o)).collect();
        if client.newsletter().send_poll_vote_raw(&jid, n, &hashes).await.is_err() {
            self.say(no(""));
            return self.say(News::Votes { chat, id, votes: m.votes });
        }
        if let Ok(votes) = self.store.vote(&chat, &id, Vote { who: self.me(client), picks, time: now() }) {
            self.say(News::Votes { chat, id, votes });
        }
    }

    // ----- calls -----

    pub(super) async fn call_was(&self, client: &Client, id: Option<String>, from_me: bool, creator: Option<&Jid>, r: &wa::CallLogRecord, news: bool) {
        let Some(id) = id.or(r.call_id.clone()) else { return };
        let me = self.me(client);
        let mut who = r.group_jid.clone().unwrap_or_default();
        let group = !who.is_empty();
        if !group && !from_me && let Some(c) = creator {
            who = self.name(client, c).await;
        }
        if who.is_empty() {
            for p in r.participants.iter().filter_map(|p| p.user_jid.as_ref()) {
                let p = self.name_of(client, p).await;
                if p != me {
                    who = p;
                    break;
                }
            }
        }
        if who.is_empty() || who == me {
            return;
        }
        let call = Call {
            id,
            who,
            own: from_me,
            video: r.is_video.unwrap_or(false),
            group,
            time: r.start_time.map_or(0, |t| if t < 100_000_000_000 { t * 1000 } else { t }),
            long: r.duration.unwrap_or(0).max(0) as u32,
            ended: ended(r.call_result, from_me),
        };
        self.call(call, news);
    }

    pub(super) fn call(&self, call: Call, news: bool) {
        if call.time > 0 && self.store.call(call.clone()).is_ok() && news {
            self.say(News::Call(call));
        }
    }

    // ----- files -----

    pub(super) fn free(&self, chat: PersonId, ids: Option<Vec<String>>) {
        match self.store.free(&chat, ids) {
            Ok(files) => {
                self.drop_files(files);
                self.say(News::Cleared { chat, upto: 0, starred: false, whole: false });
            }
            Err(e) => self.say(News::Problem(e)),
        }
    }
}


pub fn status_color(raw: &wa::Message) -> Option<u32> {
    raw.get_base_message().extended_text_message.as_option().and_then(|t| t.background_argb).map(|c| c | 0xff00_0000)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_is_square() {
        let p = glass_kit::image::RgbImage::from_pixel(900, 300, glass_kit::image::Rgb([9, 90, 200]));
        let mut png = Vec::new();
        glass_kit::image::DynamicImage::ImageRgb8(p).write_to(&mut std::io::Cursor::new(&mut png), glass_kit::image::ImageFormat::Png).unwrap();
        let out = glass_kit::image::load_from_memory(&square(&png).unwrap()).unwrap();
        assert_eq!((out.width(), out.height()), (300, 300));
        assert!(square(b"no picture").is_none());
    }

    #[test]
    fn calls_end_in_words() {
        use wa::call_log_record::CallResult as R;
        assert_eq!(ended(Some(R::CONNECTED), true), Ended::Talked);
        assert_eq!(ended(Some(R::MISSED), false), Ended::Missed);
        // Your own call nobody took is not one you missed.
        assert_eq!(ended(Some(R::MISSED), true), Ended::Refused);
        assert_eq!(ended(Some(R::CANCELLED), false), Ended::Missed);
        assert_eq!(ended(Some(R::ACCEPTEDELSEWHERE), false), Ended::Elsewhere);
        assert_eq!(ended(None, false), Ended::Missed);
    }
}
