//! Calls: ringing, dialing, answering, and everything that is said about a
//! call while it is on. The sound and the pictures only pass through.

use super::*;
use crate::model::{CallDo, CallNews, Call, Dial, Ended, How, Sight, Wires};
use tokio::select;
use whatsapp_rust::voip::{CallEvent, CallHandle, CallLinkMedia, KeyframeUrgency, TimedVideoFrame, VideoFrame, VideoSource, VideoState};
use whatsapp_rust::wacore::types::call::{CallAction, IncomingCall};

/// So long it rings at the others.
const RINGS: Duration = Duration::from_secs(60);
/// Pictures have a clock that runs this fast.
const CLOCK: f64 = 90_000.0;

#[derive(Default)]
pub(super) struct Lines {
    /// Calls that ring here.
    offers: HashMap<String, IncomingCall>,
    /// The call that is on, and who hears what to do in it.
    now: Option<(u32, UnboundedSender<CallDo>)>,
    /// Why calls of yours were not taken.
    no: HashMap<String, How>,
}

impl Lines {
    /// A new call. The one before it hears that nobody listens any more.
    pub fn start(&mut self, turn: u32) -> UnboundedReceiver<CallDo> {
        let (tell, todo) = unbounded_channel();
        self.now = Some((turn, tell));
        todo
    }
    /// Ends the call that is on. Returns whether there was one.
    pub fn stop(&mut self) -> bool {
        self.now.take().is_some_and(|n| !n.1.is_closed())
    }
    pub fn tell(&self, turn: u32, what: CallDo) {
        if let Some((n, tell)) = &self.now
            && *n == turn
        {
            let _ = tell.send(what);
        }
    }
}

/// Your camera as the library wants it.
struct Lens {
    timed: async_channel::Receiver<TimedVideoFrame>,
    /// Never used, but it has to be there and stay open.
    plain: (async_channel::Sender<Vec<u8>>, async_channel::Receiver<Vec<u8>>),
}

impl VideoSource for Lens {
    fn frames(&self) -> async_channel::Receiver<Vec<u8>> {
        self.plain.1.clone()
    }
    fn timed_frames(&self) -> Option<async_channel::Receiver<TimedVideoFrame>> {
        Some(self.timed.clone())
    }
}

/// One call while it is on.
struct On {
    turn: u32,
    wires: Wires,
    /// Carries your pictures over, one at a time.
    lens: Option<tokio::task::JoinHandle<()>>,
    eyes: async_channel::Sender<VideoFrame>,
    people: Vec<(PersonId, bool)>,
    /// Your camera should be on.
    camera: bool,
    broken: Option<String>,
}

impl Drop for On {
    fn drop(&mut self) {
        if let Some(l) = self.lens.take() {
            l.abort();
        }
    }
}

impl On {
    fn lens(&mut self) -> Lens {
        if let Some(l) = self.lens.take() {
            l.abort();
        }
        let (out, timed) = async_channel::bounded(4);
        let from = self.wires.camera.clone();
        // What waited there is old by now.
        while from.try_recv().is_ok() {}
        self.wires.whole.store(true, SeqCst);
        self.lens = Some(threads().spawn(async move {
            while let Ok((data, at)) = from.recv().await {
                let f = TimedVideoFrame::builder().data(data).timestamp((at * CLOCK) as u64 as u32).build();
                if out.send(f).await.is_err() {
                    return;
                }
            }
        }));
        Lens { timed, plain: async_channel::bounded(1) }
    }
}

/// What went wrong, in words for the window.
fn why(e: &whatsapp_rust::CallError) -> How {
    use whatsapp_rust::CallError as E;
    How::Failed(match e {
        E::CallEndedDuringSetup => return How::Nobody,
        E::Send(_) => "There is no connection to WhatsApp".into(),
        E::Connect(_) => "Couldn't connect the call. A firewall may be blocking it.".into(),
        E::Decrypt(_) | E::SignalProtocol(_) => "Couldn't secure the call. Try again.".into(),
        E::Setup(_) => "WhatsApp couldn't start this call".into(),
        _ => "The call failed".into(),
    })
}

fn media(video: bool) -> CallLinkMedia {
    if video { CallLinkMedia::Video } else { CallLinkMedia::Audio }
}

impl Inner {
    // ----- somebody calls -----

    pub(super) async fn rings(&self, client: &Client, c: &IncomingCall) {
        let id = c.action.call_id().to_string();
        match &c.action {
            CallAction::Offer { is_video, group_jid, .. } => {
                if c.is_stale_offer() {
                    return;
                }
                let by = self.name(client, &c.from).await;
                let who = match group_jid {
                    Some(g) => g.to_non_ad_string(),
                    None => by.clone(),
                };
                let group = group_jid.is_some() || c.group.is_some();
                self.lines.lock().unwrap().offers.insert(id.clone(), c.clone());
                // Until something else is heard, nobody took it.
                self.call(Call { id: id.clone(), who: who.clone(), video: *is_video, group, time: now(), ended: Ended::Missed, ..Default::default() }, true);
                self.say(News::Ringing { who, by, id, video: *is_video, on: true });
            }
            CallAction::Reject { reason, .. } => {
                // One device that is busy says nothing about the others.
                let how = if reason.is_some() { How::Busy } else { How::Refused };
                let mut lines = self.lines.lock().unwrap();
                if !lines.offers.contains_key(&id) {
                    lines.no.insert(id, how);
                }
            }
            CallAction::Terminate { .. } => self.rings_no_more(&id),
            _ => {}
        }
    }

    pub(super) fn rings_no_more(&self, id: &str) {
        self.lines.lock().unwrap().offers.remove(id);
        self.say(News::Ringing { who: String::new(), by: String::new(), id: id.into(), video: false, on: false });
    }

    pub(super) async fn refuse(&self, client: &Client, who: &str, id: &str) {
        let offer = self.lines.lock().unwrap().offers.get(id).cloned();
        self.rings_no_more(id);
        match offer {
            Some(c) => {
                let _ = client.voip().reject(&c).await;
            }
            None => {
                if let Ok(jid) = Jid::from_str(who) {
                    let _ = client.voip().reject_call(id, &jid, &jid).await;
                }
            }
        }
    }

    // ----- a call -----

    /// One call from the first ring to its end.
    pub(super) async fn talk(self: Arc<Self>, turn: u32, to: Dial, video: bool, wires: Wires, mut todo: UnboundedReceiver<CallDo>) {
        let over = |how: How| self.say(News::OnCall { turn, what: CallNews::Over(how) });
        let Some(client) = self.client() else { return over(How::Failed("There is no connection to WhatsApp".into())) };
        if client.wait_for_session_ready(Duration::from_secs(15)).await.is_err() {
            return over(How::Failed("There is no connection to WhatsApp".into()));
        }
        // Their pictures, with a name instead of an address.
        let (eyes, seen) = async_channel::bounded::<VideoFrame>(32);
        let (me, c, out) = (self.clone(), client.clone(), wires.eyes.clone());
        threads().spawn(async move {
            while let Ok(f) = seen.recv().await {
                let who = match &f.sender {
                    Some(j) => me.name(&c, j).await,
                    None => String::new(),
                };
                // If the window is too slow, a whole picture comes later.
                if out.try_send(Sight { who, code: f.data, turn: f.orientation, at: f.timestamp as f64 / CLOCK }).is_err_and(|e| e.is_closed()) {
                    return;
                }
            }
        });
        let mut on = On { turn, wires, lens: None, eyes, people: Vec::new(), camera: video, broken: None };
        let answer = matches!(to, Dial::Answer(_));
        let offer = if let Dial::Answer(id) = &to { self.lines.lock().unwrap().offers.remove(id) } else { None };
        if let Dial::Answer(id) = &to {
            self.say(News::Ringing { who: String::new(), by: String::new(), id: id.clone(), video: false, on: false });
        }
        let (mut who, mut group) = (String::new(), false);
        let mut later = Vec::new();
        let begin = {
            let go = self.dial(&client, &to, video, offer.as_ref(), &mut on, &mut who, &mut group);
            tokio::pin!(go);
            // Only an address with somebody at its door takes longer than that.
            let outside = tokio::time::sleep(Duration::from_secs(5));
            tokio::pin!(outside);
            let mut waits = matches!(to, Dial::Address(_));
            loop {
                select! {
                    _ = &mut outside, if waits => {
                        waits = false;
                        self.say(News::OnCall { turn, what: CallNews::Outside });
                    }
                    r = &mut go => break r,
                    // Dropping it tells the others that it is over.
                    d = todo.recv() => match d {
                        None | Some(CallDo::End) => return over(How::You),
                        Some(d) => later.push(d),
                    },
                }
            }
        };
        let handle = match begin {
            Ok(h) => h,
            Err(e) => return over(why(&e)),
        };
        let id = handle.call_id().to_string();
        let since = now();
        let note = |long: u32, ended: Ended| self.call(Call { id: id.clone(), who: who.clone(), own: !answer, video, group, time: since, long, ended }, true);
        note(0, if answer { Ended::Talked } else { Ended::Refused });

        for d in later {
            self.in_call(&client, &handle, &mut on, d).await;
        }
        // An answer without your camera, but with their picture.
        if answer && !video && offer.is_some_and(|o| matches!(o.action, CallAction::Offer { is_video: true, .. })) {
            let _ = handle.stop_video().await;
        }
        self.say(News::OnCall { turn, what: CallNews::Rings });
        let mut events = handle.take_events();
        let mut tick = tokio::time::interval(Duration::from_millis(400));
        let started = tokio::time::Instant::now();
        let mut talked: Option<tokio::time::Instant> = None;
        let mut how = None;
        loop {
            select! {
                _ = handle.wait_ended() => break,
                e = async { events.as_mut().unwrap().recv().await }, if events.is_some() => match e {
                    Ok(e) => self.call_event(&client, &handle, &mut on, e).await,
                    Err(_) => events = None,
                },
                d = todo.recv() => match d {
                    None | Some(CallDo::End) => {
                        how = Some(How::You);
                        let _ = tokio::time::timeout(Duration::from_secs(8), handle.terminate()).await;
                        break;
                    }
                    Some(d) => self.in_call(&client, &handle, &mut on, d).await,
                },
                _ = tick.tick() => {
                    if handle.group_state().is_some() {
                        self.who_is_there(&client, &handle, &mut on).await;
                    }
                    if on.wires.lost.swap(false, SeqCst) {
                        handle.request_peer_keyframe(KeyframeUrgency::Immediate);
                    }
                    let there = handle.media_connected() || on.people.iter().any(|p| p.1);
                    if there && talked.is_none() {
                        talked = Some(tokio::time::Instant::now());
                        self.say(News::OnCall { turn, what: CallNews::Talks });
                    }
                    // An address stays open for whoever comes.
                    if talked.is_none() && !answer && !matches!(to, Dial::Address(_)) && started.elapsed() > RINGS {
                        how = Some(How::Nobody);
                        let _ = tokio::time::timeout(Duration::from_secs(8), handle.terminate()).await;
                        break;
                    }
                }
            }
        }
        let long = talked.map_or(0, |t| t.elapsed().as_secs() as u32);
        if talked.is_some() {
            note(long, Ended::Talked);
            return over(How::Talked);
        }
        // The word why may come right behind the end.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let no = self.lines.lock().unwrap().no.remove(&id);
        let how = how.or(on.broken.take().map(How::Failed)).or(no).unwrap_or(How::Nobody);
        if let How::Failed(_) = how {
            note(0, Ended::Failed);
        }
        over(how);
    }

    #[allow(clippy::too_many_arguments)]
    async fn dial(&self, client: &Client, to: &Dial, video: bool, offer: Option<&IncomingCall>, on: &mut On, who: &mut PersonId, group: &mut bool) -> Result<CallHandle, whatsapp_rust::CallError> {
        let bad = || whatsapp_rust::CallError::EmptyCallId;
        let (mic, ear, eyes) = (on.wires.mic.clone(), on.wires.ear.clone(), on.eyes.clone());
        let lens = on.lens();
        let voip = client.voip();
        macro_rules! go {
            ($call:expr, $video:expr) => {{
                let call = $call.audio(mic, ear);
                if $video { call.video(lens, eyes).start().await } else { call.start().await }
            }};
        }
        match to {
            Dial::People(all) if all.len() == 1 => {
                *who = all[0].clone();
                let jid = Jid::from_str(&all[0]).map_err(|_| bad())?;
                go!(voip.call(&jid), video)
            }
            Dial::People(all) => {
                // The list of calls has one name for it.
                (*who, *group) = (all.first().cloned().unwrap_or_default(), true);
                let jids: Vec<Jid> = all.iter().filter_map(|w| Jid::from_str(w).ok()).collect();
                go!(voip.group_call(&jids), video)
            }
            Dial::Group(g) => {
                (*who, *group) = (g.clone(), true);
                let jid = Jid::from_str(g).map_err(|_| bad())?;
                go!(voip.group_call_by_id(&jid), video)
            }
            Dial::Answer(_) => {
                let Some(offer) = offer else { return Err(whatsapp_rust::CallError::CallEndedDuringSetup) };
                let CallAction::Offer { is_video, group_jid, .. } = &offer.action else { return Err(bad()) };
                *group = group_jid.is_some() || offer.group.is_some();
                *who = match group_jid {
                    Some(g) => g.to_non_ad_string(),
                    None => self.name(client, &offer.from).await,
                };
                go!(voip.accept(offer), *is_video)
            }
            Dial::Address(url) => {
                (*who, *group) = (String::new(), true);
                go!(voip.call_link(url, media(video)), video)
            }
        }
    }

    /// Says who is in the call, if that changed.
    async fn who_is_there(&self, client: &Client, handle: &CallHandle, on: &mut On) {
        let Some(g) = handle.group_state() else { return };
        let turn = on.turn;
        let me = self.me(client);
        if let Some(s) = g.snapshot() {
            let mut all = Vec::new();
            for p in &s.participants {
                let id = match &p.pn {
                    Some(pn) if pn.is_pn() => pn.to_non_ad_string(),
                    _ => self.name(client, &p.jid).await,
                };
                if id != me {
                    all.push((id, p.is_connected()));
                }
            }
            if all != on.people {
                on.people = all.clone();
                self.say(News::OnCall { turn, what: CallNews::People(all) });
            }
        }
    }

    async fn call_event(&self, client: &Client, handle: &CallHandle, on: &mut On, e: CallEvent) {
        let turn = on.turn;
        let say = |what| self.say(News::OnCall { turn, what });
        match e {
            CallEvent::VideoKeyframeNeeded => on.wires.whole.store(true, SeqCst),
            CallEvent::GroupUpdated(_) => self.who_is_there(client, handle, on).await,
            CallEvent::WaitingRoomUpdated(w) => {
                let mut who = Vec::new();
                for u in &w.users {
                    who.push(self.name(client, u.pn.as_ref().unwrap_or(&u.jid)).await);
                }
                say(CallNews::Door { who, lead: w.is_admin, shut: w.enabled });
            }
            CallEvent::HandRaised { participant, raised } => say(CallNews::Hand(self.name(client, &participant).await, raised)),
            CallEvent::PeerMuteChanged { participant, muted } => say(CallNews::Muted(self.name(client, &participant).await, muted)),
            CallEvent::Reaction { participant, emoji, .. } => say(CallNews::Cheer(self.name(client, &participant).await, emoji.unwrap_or_default())),
            CallEvent::PeerVideoStateChanged { state, upgrade_token, .. } => {
                if state.is_upgrade_request() {
                    // Their picture is taken at once. Your own camera only goes
                    // on if you say so.
                    let mut good = upgrade_token.is_none();
                    if let Some(token) = upgrade_token {
                        let (lens, eyes) = (on.lens(), on.eyes.clone());
                        good = handle.accept_video(token, lens, eyes).await.is_ok();
                        if !on.camera {
                            let _ = handle.stop_video().await;
                        }
                    }
                    if good {
                        say(CallNews::Picture(true));
                    }
                } else if matches!(state, VideoState::Enabled | VideoState::UpgradeAccept) {
                    say(CallNews::Picture(true));
                } else if matches!(state, VideoState::UpgradeReject | VideoState::UpgradeRejectByTimeout) {
                    on.camera = false;
                    say(CallNews::NoCamera);
                } else if state.is_inactive_for_call_mode() {
                    say(CallNews::Picture(false));
                }
            }
            CallEvent::MediaSetupFailed(_) | CallEvent::RelayAllocateFailed(_) | CallEvent::RelayAllocateTimedOut | CallEvent::RelayReconnectTimedOut => {
                on.broken = Some("The call was disconnected".into());
            }
            CallEvent::WaitingRoomHeartbeatFailed => on.broken = Some("Nobody let you join".into()),
            CallEvent::AudioFormatMismatch { .. } => on.broken = Some("Their app uses a sound format this one doesn't support".into()),
            _ => {}
        }
    }

    async fn in_call(&self, client: &Client, handle: &CallHandle, on: &mut On, d: CallDo) {
        let turn = on.turn;
        let no = |words: &str| self.say(News::Problem(words.into()));
        match d {
            // The window sends silence already, this only tells the others.
            CallDo::Mute(yes) => {
                let _ = handle.set_muted(yes).await;
            }
            CallDo::Camera(yes) => {
                on.camera = yes;
                if !yes {
                    let _ = handle.stop_video().await;
                    return;
                }
                let theirs = handle.video_states().is_some_and(|(_, t)| !t.is_inactive_for_call_mode());
                let (lens, eyes) = (on.lens(), on.eyes.clone());
                let done = if theirs && handle.group_state().is_none() { handle.resume_video(lens, eyes).await } else { handle.start_video(lens, eyes).await };
                if done.is_err() {
                    on.camera = false;
                    self.say(News::OnCall { turn, what: CallNews::NoCamera });
                }
            }
            CallDo::Hand(up) => {
                if handle.set_hand_raised(up).await.is_err() {
                    no("Couldn't raise your hand");
                }
            }
            CallDo::Cheer(emoji) => {
                let _ = handle.send_reaction(emoji);
            }
            CallDo::Invite(who) => {
                let Ok(jid) = Jid::from_str(&who) else { return };
                // Somebody who is on the list already is only rung again.
                let known = on.people.iter().any(|p| p.0 == who);
                let done = if known { handle.ring_participant(&jid).await } else { handle.invite_participant(&jid).await };
                if done.is_err() {
                    no("They couldn't be invited");
                }
            }
            CallDo::Let(who, yes) => {
                // They are known by the address they wait with.
                let mut jid = None;
                if let Some(room) = handle.group_state().and_then(|g| g.waiting_room().cloned()) {
                    for u in &room.users {
                        if self.name(client, u.pn.as_ref().unwrap_or(&u.jid)).await == who {
                            jid = Some(u.jid.clone());
                            // Only the first with that name, also when two have it.
                            break;
                        }
                    }
                }
                let Some(jid) = jid else { return };
                let done = if yes { handle.admit_waiting_user(&jid).await } else { handle.deny_waiting_user(&jid).await };
                if done.is_err() {
                    no("WhatsApp didn't accept that");
                }
            }
            CallDo::Door(shut) => {
                if handle.set_approval_required(shut).await.is_err() {
                    no("Only the person who created the link can do that");
                }
            }
            CallDo::End => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_call_hears_what_to_do() {
        let mut lines = Lines::default();
        let mut one = lines.start(1);
        lines.tell(1, CallDo::Mute(true));
        let mut two = lines.start(2);
        lines.tell(1, CallDo::End);
        lines.tell(2, CallDo::Hand(true));
        assert_eq!(one.try_recv().ok(), Some(CallDo::Mute(true)));
        assert!(one.try_recv().is_err() && one.is_closed());
        assert_eq!(two.try_recv().ok(), Some(CallDo::Hand(true)));
        assert!(two.try_recv().is_err());
    }
}
