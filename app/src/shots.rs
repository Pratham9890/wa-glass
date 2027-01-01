//! Uses the app without a window and saves pictures: `--shots pictures`.
//! Change it together with the app, so every screen is looked at.

use glass_kit::prelude::*;

use crate::app::{Pools, people};
use crate::model::{Kind, Login, Message, Reaction, Status};

/// Where the sample pictures are. On another PC than the one it was built on,
/// SHOTS_ROOT says it.
fn sources() -> std::path::PathBuf {
    std::env::var_os("SHOTS_ROOT").map_or_else(|| env!("CARGO_MANIFEST_DIR").into(), Into::into)
}

fn expect(ok: bool, what: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what.into()) }
}

/// Answers the question before something serious by holding its button.
fn sure(s: &mut Shots<Pools>, button: &str) -> Result<(), String> {
    s.rest();
    let at = s.find(button).ok_or(format!("no {button}"))?.center();
    s.hold(at, at);
    s.wait(0.8);
    s.let_go();
    Ok(())
}

/// Changing, deleting, sending files, searching messages, and whole chats.
fn second(s: &mut Shots<Pools>) -> Result<(), String> {
    s.click_on("Chats")?;
    s.click_on("Maya")?;
    s.click_on("Message Maya")?;
    s.text("The keys are under the blue pot");
    s.press_on("Send")?;
    s.rest();
    // Changing what was sent.
    s.right_click_on("The keys are under the blue pot")?;
    s.save("menu of your own message")?;
    s.press_on("Edit")?;
    s.film_with("a message is changed", 12, 2)?;
    s.text(". The big one beside the door, not the small one");
    s.save("changing it")?;
    s.press_on("Send")?;
    s.film_with("the change is there", 12, 2)?;
    s.save("changed")?;
    let last = s.app().chats[0].messages.last().map(|m| (m.text.clone(), m.edited));
    expect(last.is_some_and(|m| m.0.ends_with("not the small one") && m.1), "the text is another one")?;
    expect(s.app().chats[0].row.draft.is_empty(), "the field is empty again")?;
    // Up changes the last one, Escape leaves it as it was.
    s.text("half a thought");
    s.right_click_on("The keys are under")?;
    s.click_on("Edit")?;
    s.key(Key::Escape);
    expect(s.app().chats[0].row.draft == "half a thought", "what was being written is back")?;
    s.with(|a, _, _| a.chats[0].row.draft.clear());

    // Deleting, and bringing it back.
    let count = s.app().chats[0].messages.len();
    s.right_click_on("The keys are under")?;
    s.press_on("Delete for me")?;
    s.film_with("a message goes", 12, 2)?;
    expect(s.app().chats[0].messages.len() == count - 1, "it is gone")?;
    s.save("deleted")?;
    s.press_on("Undo")?;
    s.film_with("it comes back", 8, 2)?;
    expect(s.app().chats[0].messages.len() == count, "it is back")?;
    s.right_click_on("The keys are under")?;
    s.press_on("Star")?;
    s.rest();
    s.save("starred")?;
    s.right_click_on("The keys are under")?;
    s.press_on("Delete for everyone")?;
    s.rest();
    s.save("deleted for everyone")?;
    s.click_on("Undo")?;
    expect(s.app().chats[0].messages.last().is_some_and(|m| m.starred), "it is back with its star")?;

    // Photos and files on their way out.
    let there = |name: &str| sources().join(name);
    let photo = there("art/demo/scene2.png");
    s.with(|a, ctx, shell| a.pack(ctx, shell, &photo));
    s.film_with("a photo to send", 12, 2)?;
    s.wait(0.4);
    s.text("From the ridge");
    s.save("a photo to send")?;
    let file = there("AGENTS.md");
    s.with(|a, ctx, shell| a.pack(ctx, shell, &file));
    s.wait(0.2);
    s.save("a photo and a file")?;
    s.press_on("Send 2")?;
    s.film_with("they are sent", 12, 2)?;
    s.save("photo and file sent")?;
    // The menu comes on every kind of message, wherever it is clicked.
    for what in ["Photo: From the ridge", "Open AGENTS.md"] {
        s.right_click_on(what)?;
        expect(s.find("Delete for me").is_some() && s.find("Delete for everyone").is_some(), "a photo and a file can be deleted")?;
        if what.starts_with("Photo") {
            s.save("menu of a photo")?;
        }
        s.key(Key::Escape);
        s.rest();
    }
    expect(s.app().chats[0].messages.iter().rev().take(2).map(|m| m.kind).eq([Kind::File, Kind::Photo]), "both are there")?;

    // Words in messages.
    s.click_on("Chats")?;
    s.click_on("Search")?;
    s.text("th");
    s.film_with("messages are found", 12, 2)?;
    s.text("e ");
    s.save("messages found")?;
    s.text("whole");
    s.save("fewer messages found")?;
    s.press_on("Maya: Fog over")?;
    s.film_with("going to a message", 16, 3)?;
    s.save("the message that was found")?;
    expect(s.app().shown.open == [0], "its chat is open")?;
    s.click_on("Search")?;
    s.press_on("Starred messages")?;
    s.rest();
    s.save("starred messages")?;
    s.click_on("Close search")?;
    s.click_on("Chats")?;

    // Whole chats.
    s.right_click_on("Noor")?;
    s.save("menu of a chat")?;
    s.click_on("Archive")?;
    s.save("archived")?;
    expect(s.app().chats[3].row.archived && s.find("Mirela").is_some(), "someone else is in place of Noor")?;
    s.click_on("Search")?;
    s.text("noo");
    s.rest();
    s.right_click_on("Noor")?;
    s.click_on("Unarchive")?;
    s.click_on("Close search")?;
    s.right_click_on("Ben")?;
    s.press_on("Mark as unread")?;
    s.rest();
    s.save("marked as unread")?;
    s.right_click_on("Maya")?;
    s.press_on("Search in this chat")?;
    s.film_with("the files of a chat", 8, 2)?;
    s.save("files of a chat")?;
    s.key(Key::Escape);

    // Muted chats have a bell with a line through it, and keys do the usual things.
    s.right_click_on("Sofia")?;
    s.click_on("Mute notifications")?;
    s.save("how long to mute")?;
    s.click_on("Always")?;
    let k = s.app().chats.iter().position(|c| c.row.id == "Sofia").unwrap_or(0);
    expect(s.app().chats[k].row.muted == i64::MAX, "muted always")?;
    s.save("a muted chat")?;
    s.right_click_on("Sofia")?;
    s.save("the menu of a muted chat")?;
    expect(s.find("Mute notifications").is_none() && s.find("Unmute").is_some(), "it can only be unmuted")?;
    s.key(Key::Escape);
    s.click_on("Maya")?;
    let k = s.app().shown.open[0];
    s.app().chats[k].row.muted = i64::MAX;
    s.point(400.0, 300.0);
    s.save("an open chat that is muted")?;
    expect(s.find("Muted always").is_some(), "its head says so")?;
    s.app().chats[k].row.muted = 0;
    s.click_on("Dad")?;
    s.with(|a, _, shell| a.paste(shell, (2, 1), vec![200, 90, 40, 255, 20, 90, 200, 255]));
    s.wait(0.6);
    s.rest();
    s.save("a pasted picture")?;
    s.key(Key::Escape);
    expect(s.app().shown.focus == Some(2), "Dad is being used")?;
    s.ctrl('w');
    expect(!s.app().shown.open.contains(&2), "Ctrl+W closes it")?;
    s.ctrl('n');
    expect(s.app().pick.panel.on, "Ctrl+N asks for someone")?;
    s.key(Key::Escape);
    s.click_on("Chats")?;

    // Somebody calls.
    s.with(|a, ctx, shell| {
        a.rings(shell, 0, "Dad".into(), "Dad".into(), "call".into(), false, true);
        ctx.request_repaint();
    });
    s.film_with("someone calls", 12, 2)?;
    s.save("a call")?;
    s.press_on("Decline the call")?;
    s.film_with("the call is declined", 8, 2)?;
    s.click_on("Chats")?;
    Ok(())
}

/// Names in groups, pinned messages, albums, whole chats, filters.
fn third(s: &mut Shots<Pools>) -> Result<(), String> {
    s.click_on("Chats")?;
    s.click_on("Sunday climbers")?;
    s.click_on("Message everyone")?;
    s.text("Thank you @i");
    s.film_with("naming someone", 8, 2)?;
    s.save("naming someone")?;
    s.key(Key::Enter);
    s.text("and @");
    s.rest();
    s.save("everyone in the group")?;
    s.key(Key::Down);
    s.key(Key::Down);
    s.key(Key::Enter);
    s.key(Key::Backspace);
    s.press_on("Send")?;
    s.rest();
    let m = s.app().chats[1].messages.last().map(|m| m.m.clone()).ok_or("no message")?;
    expect(m.mentions.len() == 2, "two are named")?;
    let at = s.find("Message everyone").ok_or("no field")?.center();
    s.scroll(at.x, at.y - 160.0, -20000.0);
    s.right_click_on("Hall is booked")?;
    s.press_on("Pin for 7 days")?;
    s.film_with("a message is pinned", 8, 2)?;
    s.rest();
    s.point(40.0, 300.0);
    s.rest();
    s.right_click_on("First time on lead")?;
    s.click_on("Pin for 7 days")?;
    s.save("pinned messages")?;
    s.scroll(at.x, at.y - 160.0, 20000.0);
    s.press_on("Pinned: First time")?;
    s.rest();
    s.press_on("Pinned: Hall is")?;
    s.film_with("going to a pinned message", 8, 2)?;
    s.save("went to a pinned message")?;
    s.right_click_on("Hall is booked")?;
    s.click_on("Unpin")?;

    // Messages that disappear.
    s.right_click_on("Sunday climbers")?;
    s.save("menu of a group")?;
    s.press_on("Disappearing messages")?;
    s.rest();
    s.save("how long messages stay")?;
    s.click_on("7 days")?;
    s.click_on("Message everyone")?;
    s.text("Gone in a week");
    s.press_on("Send")?;
    s.rest();
    s.right_click_on("Gone in a week")?;
    s.save("a message that disappears")?;
    s.click_on("Keep in chat")?;
    expect(s.app().chats[1].messages.last().is_some_and(|m| m.expires < 0), "it is kept")?;

    // Several photos are one album.
    let there = |name: &str| sources().join(name);
    for name in ["art/demo/scene1.png", "art/demo/scene2.png", "art/demo/scene3.png"] {
        let photo = there(name);
        s.with(|a, ctx, shell| a.pack(ctx, shell, &photo));
    }
    s.wait(0.5);
    s.rest();
    s.press_on("Send 3")?;
    s.film_with("an album is sent", 12, 2)?;
    s.save("an album")?;
    s.with(|a, ctx, _| {
        a.album(ctx, 1, "Ines", 4);
    });
    s.rest();
    s.save("an album of someone else")?;
    s.press_on("Photo")?;
    s.rest();
    s.save("a photo out of an album")?;
    let first = s.app().photo;
    s.press_on("Previous photo")?;
    s.film_with("another photo comes", 12, 2)?;
    expect(s.app().photo.is_some() && s.app().photo != first, "another photo")?;
    s.key(Key::Right);
    s.rest();
    expect(s.app().photo == first, "the first photo again")?;
    s.click_on("Close photo")?;
    s.click_on("Chats")?;

    // Whole chats.
    s.right_click_on("Dad")?;
    s.press_on("Delete chat")?;
    s.rest();
    s.save("before a chat is deleted")?;
    s.press_on("Hold to delete")?;
    s.wait(1.0);
    expect(!s.app().chats[2].gone, "a click deletes no chat")?;
    sure(s, "Hold to delete")?;
    s.film_with("a chat is deleted", 12, 2)?;
    s.save("a chat is deleted")?;
    expect(s.app().chats[2].gone, "Dad is gone")?;
    s.press_on("Undo")?;
    s.film_with("the chat is back", 12, 2)?;
    expect(s.find("Dad").is_some() && s.app().chats[2].messages.len() > 2, "Dad is back")?;
    s.click_on("Sofia")?;
    s.right_click_on("Sofia")?;
    s.click_on("Clear chat")?;
    sure(s, "Hold to clear")?;
    s.save("an empty chat")?;
    s.wait(7.0);
    s.click_on("Chats")?;

    // Only some of the chats.
    s.click_on("Search")?;
    s.film_with("the filters come", 8, 2)?;
    s.save("filters")?;
    s.press_on("Only Groups")?;
    s.film_with("only groups", 12, 2)?;
    s.save("only groups")?;
    s.click_on("Only Unread")?;
    s.save("only unread")?;
    s.click_on("Only Favorites")?;
    s.save("no favorites")?;
    s.click_on("Close search")?;
    s.click_on("New chat")?;
    s.text("@yuki.k 1234");
    s.save("a username")?;
    s.press_on("Message @yuki.k")?;
    s.rest();
    s.save("nobody has that username")?;
    s.key(Key::Escape);
    s.rest();
    Ok(())
}

/// The window at the side of the screen. What is not covered is grey.
/// Lets a film or a sticker run until its first picture is there.
fn until(s: &mut Shots<Pools>, what: &str, there: impl Fn(&Pools) -> bool) -> Result<(), String> {
    for _ in 0..200 {
        if there(s.app()) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        s.step(&[]);
    }
    Err(format!("{what} did not come"))
}

/// Every kind of message: what is in them, and sending them.
fn fourth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::people::{film_file, sticker_file};
    use crate::model::{Card, Media, More, Vote};
    s.click_on("Chats")?;
    let folder = std::env::temp_dir().join(format!("wa-glass-shots-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let (film, round, still, moves) = (folder.join("film.mp4"), folder.join("round.mp4"), folder.join("still.webp"), folder.join("moves.webp"));
    film_file(&film, 640, 360)?;
    film_file(&round, 240, 240)?;
    std::fs::write(&still, sticker_file(1)).map_err(|e| e.to_string())?;
    std::fs::write(&moves, sticker_file(8)).map_err(|e| e.to_string())?;
    let file = |f: &std::path::Path, w: u32, h: u32| Some(Media { size: 1_840_000, width: w, height: h, file: Some(f.into()), ..Default::default() });
    let far = |w: u32, h: u32| Some(Media { size: 18_400_000, width: w, height: h, ..Default::default() });
    let wave: Vec<u8> = (0..64).map(|n| (20.0 + 75.0 * ((n as f32 * 0.7).sin() * (n as f32 * 0.21).cos()).abs()) as u8).collect();
    let voice = || More::Voice { wave: wave.clone(), song: false };
    let vote = |who: &str, picks: &[usize]| Vote { who: who.into(), picks: picks.to_vec(), time: crate::app::talk::now() };
    let poll = |right| More::Poll { options: vec!["Friday evening".into(), "Saturday morning, if the weather holds".into(), "Sunday".into()], most: if right { 1 } else { 0 }, right: right.then_some(1), by: String::new() };
    let start = crate::app::talk::now() / 1000 + 86_400;
    let kinds: Vec<Message> = vec![
        Message { kind: Kind::Voice, detail: "0:04".into(), more: voice(), ..Default::default() },
        Message { kind: Kind::Voice, detail: "0:03".into(), more: voice(), ..Default::default() },
        Message { kind: Kind::Voice, own: true, detail: "1:12".into(), more: voice(), ..Default::default() },
        Message { kind: Kind::Poll, detail: "When do we go to the north wall?".into(), more: poll(false), votes: vec![vote("Ines", &[0, 1]), vote("Tomás", &[1])], ..Default::default() },
        Message { kind: Kind::Poll, own: true, detail: "Which one is higher?".into(), more: poll(true), votes: vec![vote("Ines", &[0])], ..Default::default() },
        Message { kind: Kind::Contact, detail: "Yuki".into(), more: More::Cards(vec![Card { name: "Yuki".into(), phones: vec!["491510000016".into()] }, Card { name: "Mountain rescue".into(), phones: vec!["4915199990000".into()] }]), ..Default::default() },
        Message { kind: Kind::Place, more: More::Place { lat: 47.42, long: 9.37, name: "The old pier".into(), address: "Lake road 4".into(), live: false, picture: Vec::new() }, ..Default::default() },
        Message { kind: Kind::Place, own: true, more: More::Place { lat: 47.42, long: 9.37, name: String::new(), address: String::new(), live: false, picture: Vec::new() }, ..Default::default() },
        Message { kind: Kind::Event, detail: "First climb of the year".into(), more: More::Event { start, end: start + 7200, about: "Bring your own shoes. We share the ropes.".into(), place: "Hall 2".into(), link: "https://example.com/call".into(), off: false }, ..Default::default() },
        Message { text: "Look at https://example.com/wall before we go".into(), more: More::Link { url: "https://example.com/wall".into(), title: "The north wall".into(), about: "Fourteen routes, sun until four in the afternoon, and a hut with soup".into(), picture: Vec::new() }, ..Default::default() },
        Message { kind: Kind::Video, detail: "0:02".into(), text: "The light this morning".into(), media: file(&film, 640, 360), more: More::Video { round: false, gif: false }, ..Default::default() },
        Message { kind: Kind::Video, detail: "2:14".into(), media: far(1280, 720), more: More::Video { round: false, gif: false }, ..Default::default() },
        Message { kind: Kind::Video, own: true, detail: "0:02".into(), media: file(&film, 640, 360), more: More::Video { round: false, gif: true }, ..Default::default() },
        Message { kind: Kind::Video, detail: "0:02".into(), media: file(&round, 240, 240), more: More::Video { round: true, gif: false }, ..Default::default() },
        Message { kind: Kind::Sticker, media: file(&moves, 160, 160), more: More::Sticker { moves: true, lottie: false }, ..Default::default() },
        Message { kind: Kind::Sticker, own: true, media: file(&still, 160, 160), more: More::Sticker { moves: false, lottie: false }, ..Default::default() },
    ];
    s.with(|a, ctx, _| {
        for (n, m) in kinds.into_iter().enumerate() {
            let from = if m.own { people::ME } else { ["Ines", "Arjun", "Tomás"][n / 5 % 3] };
            let m = Message { id: format!("kind {n}"), chat: "Sunday climbers".into(), sender: from.into(), time: crate::app::talk::now() + n as i64 - 60_000, status: Status::Read, ..m };
            a.came(ctx, m);
        }
    });
    let voice_id = "kind 0";
    s.click_on("Sunday climbers")?;
    until(s, "The sticker", |a| a.moves("kind 14"))?;
    s.save("films and stickers")?;
    let at = s.find("Message everyone").ok_or("no field")?.center();
    let up = |s: &mut Shots<Pools>, by: f32| s.scroll(at.x, at.y - 200.0, by);
    let (mut last, mut n) = (String::new(), 0);
    let mut asked = std::collections::BTreeSet::new();
    let k = s.app().chat_of("Sunday climbers").ok_or("no group")?;
    let all = s.app().chats[k].messages.iter().filter(|m| m.id.starts_with("kind "));
    let names: Vec<(String, String)> = all.map(|m| (m.id.clone(), if m.text.is_empty() { m.brief() } else { m.text.clone() })).collect();
    while n < 9 {
        up(s, -430.0);
        s.point(40.0, 300.0);
        s.save(&format!("kinds {n}"))?;
        // Each has a menu, also on a picture, a film or a button in it.
        for (id, what) in &names {
            let list = Rect { min: vec2(at.x - 400.0, 150.0), max: vec2(at.x + 400.0, at.y - 60.0) };
            let nodes = s.ctx().access_nodes().into_iter().filter(|n| &n.label == what && list.contains(n.rect.center()));
            let places: Vec<Vec2> = nodes.map(|n| n.rect.center()).collect();
            for p in places {
                s.right_click(p.x, p.y);
                let menu = s.find("Delete for me").is_some();
                s.key(Key::Escape);
                s.rest();
                expect(menu, &format!("{what} has a menu"))?;
                asked.insert(id.clone());
            }
        }
        let here = s.find("When do we go").map_or(String::new(), |r| format!("{r:?}"));
        if !here.is_empty() && here == last {
            break;
        }
        (last, n) = (here, n + 1);
    }
    expect(asked.len() * 2 > names.len(), &format!("most were asked: {} of {}", asked.len(), names.len()))?;

    s.with(|a, ctx, shell| a.go_to(ctx, shell, "Sunday climbers", "kind 13"));
    until(s, "The round film", |a| a.moves("kind 13"))?;
    s.save("a round film")?;

    // Voice messages, one after the other.
    s.with(|a, ctx, shell| a.go_to(ctx, shell, "Sunday climbers", "kind 1"));
    s.rest();
    let nodes = s.ctx().access_nodes().into_iter().filter(|n| n.label == "Play the voice message");
    let play = nodes.map(|n| n.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).ok_or("no voice message")?;
    s.press(play.x, play.y);
    for _ in 0..90 {
        s.step(&[]);
    }
    s.save("a voice message plays")?;
    expect(s.app().voice.now(voice_id).is_some_and(|n| n.on && n.at > 0.5), "it runs")?;
    s.press_on("Speed")?;
    for _ in 0..200 {
        s.step(&[]);
    }
    expect(s.app().voice.now("kind 1").is_some(), "the next one follows by itself")?;
    s.press_on("Pause")?;
    s.step(&[]);
    s.save("a voice message rests")?;
    for _ in 0..30 {
        s.step(&[]);
    }
    expect(s.app().voice.now("kind 1").is_some_and(|n| !n.on), "it rests")?;

    // A poll.
    s.with(|a, ctx, shell| a.go_to(ctx, shell, "Sunday climbers", "kind 3"));
    s.rest();
    s.press_on("Sunday, 0 votes")?;
    s.film_with("a vote", 8, 2)?;
    s.rest();
    s.save("voted")?;
    s.click_on("View votes")?;
    s.save("who voted")?;
    s.key(Key::Escape);

    // A film, lifted.
    s.with(|a, ctx, shell| a.go_to(ctx, shell, "Sunday climbers", "kind 10"));
    s.rest();
    s.press_on("Video: The light")?;
    s.film_with("a film lifts", 12, 2)?;
    until(s, "The film", |a| a.film_there())?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    s.key(Key::Space);
    s.save("a film")?;
    s.press_on("Close photo")?;
    s.rest();

    // Speaking.
    s.press_on("Record")?;
    for _ in 0..150 {
        s.step(&[]);
    }
    s.save("speaking")?;
    s.press_on("Pause")?;
    s.save("a pause")?;
    s.press_on("Discard")?;
    s.rest();
    s.save("thrown away")?;
    s.press_on("Undo")?;
    s.rest();
    expect(s.app().voice.rec.is_some(), "it is back")?;
    s.press_on("Send")?;
    s.rest();
    s.save("spoken")?;
    let last_is = |s: &mut Shots<Pools>, kind: Kind| s.app().chats[1].messages.last().is_some_and(|m| m.own && m.kind == kind);
    expect(last_is(s, Kind::Voice), "it was sent")?;

    // What the button beside the field offers.
    s.click_on("Attach")?;
    s.save("attach")?;
    s.press_on("Poll")?;
    s.film_with("the poll page comes", 8, 2)?;
    s.rest();
    s.text("Soup or salad?");
    s.click_on("First answer")?;
    s.text("Soup");
    s.click_on("Second answer")?;
    s.text("Salad");
    s.press_on("Quiz")?;
    s.rest();
    s.save("a new poll")?;
    s.press_on("Send the poll")?;
    s.rest();
    s.save("a poll was sent")?;
    expect(last_is(s, Kind::Poll), "the poll is there")?;
    s.click_on("Attach")?;
    s.click_on("Location")?;
    s.click_on("Your location")?;
    s.save("a location")?;
    s.click_on("Send the location")?;
    expect(last_is(s, Kind::Place), "the location is there")?;
    s.click_on("Attach")?;
    s.click_on("Contact")?;
    s.text("yuk");
    s.save("a contact")?;
    s.press_on("Yuki")?;
    s.rest();
    expect(last_is(s, Kind::Contact), "the contact is there")?;
    s.save("sent several things")?;

    // An address, looked at before it goes.
    s.click_on("Message everyone")?;
    s.text("This one: https://example.com/wall");
    for _ in 0..60 {
        s.step(&[]);
    }
    s.save("behind the address")?;
    s.press_on("Send")?;
    s.rest();
    s.save("sent with what is behind it")?;
    expect(s.app().chats[1].messages.last().is_some_and(|m| matches!(m.more, More::Link { .. })), "it went along")?;

    // Later.
    s.text("Good morning everyone");
    s.click_on("Attach")?;
    s.click_on("Send this later")?;
    s.save("send later")?;
    s.press_on("Tomorrow, 8:00")?;
    s.rest();
    s.save("goes out later")?;
    expect(s.app().chats[1].messages.last().is_some_and(|m| m.due > 0), "it waits")?;
    s.right_click_on("Good morning everyone")?;
    s.save("menu of one that waits")?;
    s.click_on("Cancel message")?;
    expect(s.app().chats[1].row.draft == "Good morning everyone", "the words are back")?;
    s.with(|a, _, _| a.chats[1].row.draft.clear());

    // Stickers beside the emoji.
    s.click_on("Emoji")?;
    s.click_on("Stickers")?;
    s.wait(0.4);
    s.save("stickers")?;
    s.press_on("Send sticker 1")?;
    s.rest();
    expect(last_is(s, Kind::Sticker), "the sticker was sent")?;

    // A film and a photo to send.
    s.with(|a, ctx, shell| a.pack(ctx, shell, &film));
    s.wait(1.5);
    s.rest();
    s.save("sending a film")?;
    s.press_on("View once")?;
    s.rest();
    s.save("to be opened once")?;
    s.press_on("Send it")?;
    s.rest();
    expect(last_is(s, Kind::Once), "it can be opened once")?;
    s.save("sent to be opened once")?;

    // Names.
    s.click_on("Chats")?;
    s.right_click_on("Ben")?;
    s.click_on("Edit contact name")?;
    s.save("the name of a contact")?;
    s.key(Key::Escape);
    s.click_on("Chats")?;
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

/// Goes to a page that is reached in many ways.
fn open(s: &mut Shots<Pools>, page: crate::app::sheets::Page) {
    s.with(|a, ctx, _| {
        a.page_open(page, Rect::from_center_size(vec2(300.0, 300.0), Vec2::splat(40.0)));
        ctx.request_repaint();
    });
    s.rest();
}

/// Updates, channels and calls.
fn fifth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::model::{Kind, STATUS};
    // What people posted.
    s.press_on("Updates")?;
    s.film_with("the status comes", 14, 2)?;
    s.rest();
    s.save("status")?;
    let small = s.shell().body.width() < 980.0;
    s.press_on("Maya")?;
    s.film_with("a status opens", 14, 2)?;
    s.save("a status")?;
    s.app().board.still = true;
    expect(s.app().board.open == ["Maya"], "a pool is open")?;
    s.key(Key::Right);
    s.step(&[]);
    s.step(&[]);
    s.press_on("Reply to Maya")?;
    s.save("words in a status")?;
    s.text("At last!");
    s.save("answering a status")?;
    s.key(Key::Enter);
    expect(s.app().chats[0].messages.last().is_some_and(|m| m.own && m.quote.is_some() && m.text == "At last!"), "the answer is in the chat")?;
    // More of them side by side, as many as fit.
    s.rest();
    s.press_on("Tomás")?;
    s.film_with("a second one", 14, 2)?;
    s.press_on("Sofia")?;
    s.film_with("a third one", 14, 2)?;
    s.save("status side by side")?;
    expect(s.app().board.open.len() == if small { 2 } else { 3 }, "as many as fit")?;
    // They are played one after the other, and all of them stay.
    s.app().board.still = false;
    for _ in 0..5 {
        s.rest();
    }
    s.save("all were played")?;
    expect(s.app().board.open.len() == if small { 2 } else { 3 }, "they stay")?;
    s.app().board.still = true;
    s.press_on("Close Tomás")?;
    expect(!s.app().board.open.iter().any(|w| w == "Tomás"), "one is closed")?;
    for _ in 0..3 {
        s.key(Key::Escape);
        s.rest();
    }
    if s.app().board.on {
        s.key(Key::Escape);
        s.rest();
    }
    expect(!s.app().board.on, "Escape closes the pools, then the page")?;
    s.press_on("Updates")?;
    s.rest();
    s.save("some were seen")?;
    // Your own.
    s.press_on("You")?;
    s.rest();
    s.save("your status")?;
    s.press_on("Delete this post")?;
    s.rest();
    s.press_on("Undo")?;
    s.rest();
    let there = |s: &mut Shots<Pools>| s.app().chats.iter().find(|c| c.row.id == STATUS).is_some_and(|c| c.messages.iter().any(|m| m.own && m.kind == Kind::Photo));
    expect(there(s), "your post is back")?;
    s.press_on("Your status")?;
    s.rest();
    s.text("Ferry at nine, who comes along?");
    s.press_on("Color 5")?;
    s.rest();
    s.save("a new post")?;
    s.press_on("Post")?;
    s.rest();
    s.save("posted")?;
    // A lot of them: the page scrolls, and the row does.
    s.with(|a, _, _| {
        let k = a.chats.iter().position(|c| c.row.id == STATUS).unwrap();
        let (now, pictures) = (crate::app::talk::now(), a.pictures.values().copied().collect::<Vec<_>>());
        let who: Vec<String> = a.people.keys().filter(|p| !p.contains('@')).cloned().collect();
        for (n, who) in who.into_iter().enumerate().chain((0..14).map(|n| (n + 40, format!("Somebody {n}")))) {
            let id = format!("one of many {n}");
            a.pictures.insert(id.clone(), pictures[n % pictures.len()]);
            a.chats[k].put(Message { id, chat: STATUS.into(), sender: who, kind: Kind::Photo, time: now - 60_000 * (n as i64 * 17 + 3), heard: n % 3 == 0, ..Default::default() });
        }
        a.chats[k].messages.sort_by_key(|m| m.time);
    });
    while !s.app().board.open.is_empty() {
        s.key(Key::Escape);
        s.rest();
    }
    s.rest();
    s.save("a lot of status")?;
    let c = s.shell().body.center();
    s.point(c.x, c.y);
    s.step(&[Event::Scroll(vec2(0.0, -420.0))]);
    s.rest();
    s.save("scrolled down")?;
    s.step(&[Event::Scroll(vec2(0.0, 4_000.0))]);
    s.rest();
    s.press_on("Noor")?;
    s.rest();
    s.save("one of a lot")?;
    let at = s.shell().body;
    s.point(at.min.x + at.width() * 0.62, at.max.y - 52.0);
    s.step(&[Event::Scroll(vec2(0.0, -300.0))]);
    s.rest();
    s.save("the row is scrolled")?;
    s.key(Key::Escape);
    s.rest();
    s.press_on("Channels")?;
    s.rest();
    s.save("channels")?;
    // A channel.
    s.click_on("Lake and weather")?;
    s.save("a channel")?;
    expect(s.find("You follow this channel").is_some(), "nobody writes there")?;
    s.press_on("Unfollow channel")?;
    s.rest();
    s.press_on("Undo")?;
    s.rest();
    s.click_on("Updates")?;
    s.press_on("Channels")?;
    s.rest();
    s.click_on("Follow a channel")?;
    s.save("follow a channel")?;
    s.press_on("Back")?;
    s.rest();
    s.click_on("Calls")?;
    s.save("calls")?;
    s.press_on("Calls")?;
    s.rest();
    Ok(())
}

/// Groups and people.
fn sixth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::sheets::Page;
    s.right_click_on("Sunday climbers")?;
    s.save("menu of a group")?;
    s.press_on("Group info")?;
    s.film_with("the page of a group comes", 8, 3)?;
    s.rest();
    s.save("a group")?;
    for (row, name) in [("1 person wants to join", "someone asks"), ("Name and description", "the name of a group"), ("Group permissions", "rules"), ("Add people", "adding people"), ("Your role in this group", "you in a group")] {
        s.click_on(row)?;
        s.save(name)?;
        s.press_on("Back")?;
        s.rest();
    }
    let page = s.find("Group info").ok_or("no page")?.center();
    s.scroll(page.x, page.y + 150.0, 900.0);
    s.save("people of a group")?;
    s.with(|a, ctx, _| {
        a.sheets.go = Some(crate::app::sheets::Go::To(Page::Member("Sunday climbers".into(), "Ines".into())));
        ctx.request_repaint();
    });
    s.rest();
    s.save("someone in a group")?;
    s.click_on("Remove Ines from the group")?;
    s.save("before someone is out")?;
    sure(s, "Hold to remove")?;
    s.rest();
    s.save("someone is out")?;
    expect(s.app().sheets.groups["Sunday climbers"].members.len() == 4, "one less")?;
    s.press_on("Undo")?;
    s.rest();
    expect(s.app().sheets.groups["Sunday climbers"].members.len() == 5, "everyone is back")?;
    // Leaving only asks, and Cancel leads back.
    let page = s.find("Group info").ok_or("no page")?.center();
    s.scroll(page.x, page.y + 150.0, 2_000.0);
    s.rest();
    s.save("the end of a group")?;
    s.click_on("Leave group")?;
    s.rest();
    s.save("before you leave")?;
    s.press_on("Hold to leave")?;
    s.wait(1.0);
    expect(s.find("Hold to leave").is_some(), "a click leaves no group")?;
    s.press_on("Cancel")?;
    s.rest();
    expect(s.find("Group info").is_some() && s.find("Sunday climbers").is_some(), "back in the group")?;
    s.key(Key::Escape);
    open(s, Page::Person("Maya".into()));
    s.save("a person")?;
    s.click_on("Security code")?;
    s.save("security code")?;
    s.key(Key::Escape);
    s.key(Key::Escape);
    s.click_on("New chat")?;
    s.save("new chat with groups")?;
    s.click_on("New group")?;
    s.text("Moss and stone");
    s.click_on("Maya")?;
    s.click_on("Noor")?;
    s.save("a new group")?;
    s.click_on("Create group with 2 people")?;
    s.save("the group is there")?;
    s.click_on("Close Moss and stone")?;
    // Without Undo, holding the button is enough.
    s.app().undoes = false;
    s.key(Key::Escape);
    s.rest();
    s.right_click_on("Flat 4B")?;
    s.press_on("Leave group")?;
    sure(s, "Hold to leave")?;
    s.wait(0.6);
    s.save("left without undo")?;
    expect(s.find("Undo").is_none() && s.find("You left Flat 4B").is_some(), "left at once")?;
    s.app().undoes = true;
    Ok(())
}

fn sound_settings(s: &mut Shots<Pools>) -> Result<(), String> {
    let middle = |s: &mut Shots<Pools>, name: &str| s.find(name).map(|r| r.center()).ok_or(format!("no {name}"));
    s.press_on("App sounds")?;
    s.rest();
    let volume = middle(s, "Snap volume")?;
    s.hold(volume + vec2(50.0, 0.0), volume);
    s.let_go();
    s.rest();
    expect(s.shell().settings.read::<u8>("volume Snap") == Some(50), "snap volume is saved")?;
    s.press_on("Unsnap")?;
    s.rest();
    expect(s.shell().settings.read::<bool>("effect Unsnap") == Some(false), "unsnap is off")?;
    s.save("app sounds")?;
    s.press_on("Next")?;
    s.rest();
    s.press_on("Preview Tap")?;
    s.press_on("Tap")?;
    s.rest();
    expect(s.shell().settings.read::<bool>("effect Tap") == Some(false), "toggle a polished cue")?;
    s.press_on("Tap")?;
    s.press_on("Previous")?;
    s.rest();
    s.press_on("Previous")?;
    s.rest();
    s.press_on("Preview Connection lost")?;
    s.press_on("Next")?;
    s.rest();
    s.press_on("Auto")?;
    s.rest();
    expect(s.shell().settings.read::<bool>("auto gaming") == Some(false), "auto mode disabled independently")?;
    s.press_on("Auto")?;
    s.press_on("Gaming mode")?;
    s.press_on("Sound")?;
    s.rest();
    expect(!s.app().teller.rules.sound && s.app().teller.sounds.gaming(), "muted in gaming mode")?;
    s.press_on("Preview Snap")?;
    s.press_on("Sound")?;
    s.press_on("Gaming mode")?;
    s.press_on("Done")?;
    s.rest();
    Ok(())
}

/// The settings: every pool, and what is moved in it.
fn thirteenth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::pond::Place;
    s.press_on("Settings")?;
    s.film_with("the settings come", 16, 2)?;
    s.rest();
    s.save("settings")?;
    let middle = |s: &mut Shots<Pools>, name: &str| s.find(name).map(|r| r.center()).ok_or(format!("no {name}"));

    // Who sees you: closer is fewer.
    s.press_on("Who sees you")?;
    s.film_with("a pool opens", 16, 2)?;
    s.rest();
    s.save("who sees you")?;
    let me = s.shell().body.center();
    // The pool is smaller in a small window.
    let k = s.shell().body.height() / 440.0;
    let from = middle(s, "Picture")?;
    s.hold(from, me - vec2(18.0, 34.0) * k);
    s.save("your picture in your hand")?;
    s.let_go();
    s.rest();
    expect(s.app().privacy_is("profile") == "none", "nobody sees your picture")?;
    s.save("nobody sees your picture")?;
    // Calls can't be closed to everybody: it goes back.
    let from = middle(s, "Calls")?;
    s.hold(from, me + vec2(36.0, -18.0) * k);
    s.let_go();
    s.rest();
    expect(s.app().privacy_is("calladd") == "known", "calls stay as they were")?;
    s.press_on("Last seen")?;
    s.rest();
    expect(s.app().privacy_is("last") == "all", "a click goes one further")?;
    s.press_on("Read receipts")?;
    expect(s.app().privacy_is("readreceipts") == "none", "no receipts")?;
    s.save("after some changes")?;

    // What reaches you.
    s.press_on("What reaches you")?;
    s.film_with("everything falls into the water", 16, 2)?;
    s.rest();
    s.save("what reaches you")?;
    sound_settings(s)?;
    let from = middle(s, "Reactions")?;
    s.hold(from, from + vec2(0.0, 90.0) * k);
    s.let_go();
    s.rest();
    expect(!s.app().teller.rules.reactions, "reactions are quiet")?;
    s.press_on("Messages")?;
    s.film_with("a splash", 12, 3)?;
    s.rest();
    expect(!s.app().teller.rules.messages, "messages are quiet")?;
    s.save("messages and groups sank")?;
    s.press_on("Groups")?;
    s.rest();
    s.save("groups need messages")?;
    s.press_on("Messages")?;
    s.rest();

    // How chats look.
    s.press_on("How chats look")?;
    s.rest();
    s.save("how chats look")?;
    let from = middle(s, "Text size")?;
    s.hold(from, from + vec2(-60.0, 60.0));
    s.let_go();
    s.rest();
    expect(s.app().size > 15.0, "larger words")?;
    let (from, to) = (middle(s, "Mint")?, me + vec2(120.0, -10.0));
    s.hold(from, to);
    s.let_go();
    s.film_with("a color spreads", 12, 2)?;
    s.rest();
    expect(s.app().usual.0 == 6, "mint")?;
    let wall = std::env::temp_dir().join(format!("wa-glass-behind-{}.png", std::process::id()));
    std::fs::write(&wall, include_bytes!("../art/demo/scene2.png")).map_err(|e| e.to_string())?;
    s.with(|a, _, sh| a.wall_chosen(sh, "", wall.clone()));
    s.wait(0.6);
    expect(s.with(|a, _, _| a.walls.of(&a.usual.1).is_some()), "the picture is behind")?;
    s.rest();
    s.save("larger, mint, and a picture")?;
    s.press_on("Remove wallpaper")?;
    expect(!wall.exists(), "the copy is gone")?;

    // What this PC keeps: nothing goes by a pull, a click, or a short press.
    s.press_on("What this PC keeps")?;
    s.film_with("what is kept comes", 14, 2)?;
    s.rest();
    s.save("what this PC keeps")?;
    let kept = |s: &mut Shots<Pools>| s.app().sheets.rooms.as_ref().map_or(0, |r| r.iter().map(|r| r.bytes).sum::<u64>());
    let before = kept(s);
    let from = middle(s, "Maya")?;
    s.hold(from, vec2(from.x, 10.0));
    s.save("pulling only stretches it")?;
    s.let_go();
    s.rest();
    expect(kept(s) == before && !s.app().pond.keep.inside(), "a pull takes nothing")?;
    s.press_on("Maya")?;
    s.film_with("the files of a chat come", 16, 2)?;
    s.rest();
    s.save("the files of a chat")?;
    expect(s.find("Hold to delete").is_none(), "nothing is chosen yet")?;
    let first = crate::app::people::files("Maya", 96_500_000, 41);
    let word = |n: usize| format!(", {}", crate::app::media::size_word(first[n].media.as_ref().unwrap().size));
    for n in [0, 2] {
        s.press_on(&word(n))?;
    }
    s.rest();
    s.save("two files are chosen")?;
    s.press_on("Hold to delete 2 files")?;
    s.wait(2.0);
    expect(kept(s) == before && s.app().sheets.taken.len() == 2, "a click deletes nothing")?;
    let at = middle(s, "Hold to delete 2 files")?;
    s.hold(at, at);
    s.save("half full")?;
    s.let_go();
    s.wait(1.0);
    expect(s.app().sheets.taken.len() == 2, "let go too early")?;
    s.hold(at, at);
    s.wait(1.9);
    s.let_go();
    s.wait(0.6);
    s.save("two files are deleted")?;
    expect(s.app().sheets.taken.is_empty() && kept(s) == before, "it can still be undone")?;
    s.press_on("Undo")?;
    s.rest();
    expect(s.find(&word(0)).is_some(), "they are back")?;
    s.press_on("All 41 files")?;
    s.rest();
    s.save("all are chosen")?;
    let at = middle(s, "Hold to delete 41 files")?;
    s.hold(at, at);
    s.wait(1.9);
    s.let_go();
    s.wait(8.0);
    s.rest();
    expect(kept(s) == before - 96_500_000, "now they are gone")?;
    s.save("a chat less")?;

    // The small ones.
    s.key(Key::Escape);
    s.film_with("a pool closes", 12, 2)?;
    s.rest();
    expect(s.app().pond.on && s.app().pond.page.is_none(), "one step back")?;
    s.press_on("Your profile")?;
    expect(s.find("Starred messages").is_none(), "stars are in the search, not in the profile")?;
    s.rest();
    s.save("your profile")?;
    s.press_on("Hold to log out of this PC")?;
    s.wait(1.0);
    expect(s.app().pond.page == Some(Place::You), "a click does not log out")?;
    s.press_on("Back to the settings")?;
    s.rest();
    // Microphone and camera go off with the page.
    s.press_on("Audio devices and camera")?;
    s.rest();
    s.save("devices")?;
    // Both are off until somebody wants them, and stay chosen.
    let row = ["When I click it", "HD video", "Video details"].map(|n| s.find(n));
    let [Some(notch), Some(hd), Some(details)] = row else { return Err("missing video choices".into()) };
    expect(notch.max.x + 7.0 <= hd.min.x && hd.max.x + 7.0 <= details.min.x, "the choices stand side by side")?;
    expect(!s.app().line.hd && !s.app().line.details, "off at first")?;
    s.press_on("HD video")?;
    s.press_on("Video details")?;
    expect(s.app().line.hd && s.app().line.details, "both are on")?;
    expect(s.shell().settings.read::<bool>("call hd") == Some(true) && s.shell().settings.read::<bool>("call details") == Some(true), "both are kept")?;
    s.save("devices with HD video")?;
    s.press_on("HD video")?;
    s.press_on("Video details")?;
    let mic = s.find("Desk microphone").ok_or("missing mic")?;
    let headset = s.find("Headset").ok_or("missing headset")?;
    expect(headset.min.y - mic.max.y >= 4.0, "device hit areas do not overlap")?;
    s.press(mic.min.x + 6.0, mic.max.y - 1.0);
    expect(s.app().voice.mic == "Desk microphone", "lower edge picks the right mic")?;
    s.press_on("Headset")?;
    expect(s.app().voice.mic == "Headset", "another microphone")?;
    let speakers = middle(s, "Speakers")?;
    if let Some(devices) = &mut s.app().voice.devices {
        for i in 3..=8 {
            let name = format!("Output {i}");
            devices[1].push(glass_kit::sound::Device { id: name.clone(), name });
        }
    }
    s.rest();
    s.scroll(speakers.x, speakers.y, 1000.0);
    s.press_on("Output 8")?;
    expect(s.app().voice.speaker == "Output 8", "last speaker can be selected")?;
    s.press_on("Test the microphone")?;
    s.press_on("Test the camera")?;
    s.wait(0.6);
    s.save("microphone and camera are tried")?;
    s.press_on("Close this")?;
    s.rest();
    expect(!s.app().voice.tries(), "both are off")?;
    s.press_on("Password")?;
    s.rest();
    s.save("no password yet")?;
    s.press_on("Close this")?;
    s.rest();
    s.press_on("The glass")?;
    s.rest();
    s.save("the glass")?;
    let at = middle(s, "Dimming")?;
    s.hold(at, at - vec2(0.0, 30.0));
    s.let_go();
    s.rest();
    expect(s.shell().tune.dim > 0.6, "darker")?;
    s.save("more dimming")?;
    s.press_on("Reset")?;
    s.press_on("Close this")?;
    s.rest();
    s.press_on("Keys and updates")?;
    s.rest();
    s.save("keys")?;
    // Updates: what is there, and what is new.
    use crate::app::renew::Stage;
    s.with(|a, _, _| a.renew.stage = Stage::Ready("1.2.0".into()));
    s.press_on("Update automatically")?;
    s.rest();
    expect(!s.app().renew.auto() && s.shell().settings.get("auto update") == Some("false"), "updates wait for the button")?;
    expect(s.find("Restart to update").is_some(), "the button to update")?;
    s.save("an update waits for the button")?;
    s.press_on("Update automatically")?;
    s.press_on("What's new")?;
    s.rest();
    s.save("what is new")?;
    expect(s.find("The first version for Windows.").is_none(), "one version at a time")?;
    s.press_on("Version 1.0.0")?;
    s.rest();
    expect(s.find("The first version for Windows.").is_some(), "the first version")?;
    expect(s.find("Hold to go back").is_none(), "nobody can go back to the first one")?;
    s.with(|a, _, _| a.pond_news_sample());
    s.rest();
    s.save("an older version")?;
    s.press_on("Hold to go back to version 1.1.0")?;
    expect(s.app().renew.auto(), "a click does not go back")?;
    s.key(Key::Escape);
    s.rest();
    expect(s.app().pond.page.is_some(), "one step back")?;
    // The button at the top, with and without open chats.
    s.key(Key::Escape);
    s.key(Key::Escape);
    s.rest();
    s.save("an update is ready")?;
    expect(s.find("Update ready").is_some(), "the button at the top")?;
    s.with(|a, ctx, sh| a.open(ctx, sh, 0));
    s.rest();
    expect(s.find("Restart to update").is_some(), "small beside open chats")?;
    s.save("an update is ready beside a chat")?;
    s.with(|a, _, _| {
        a.renew.stage = Stage::Idle;
        a.close(0);
        a.pond_open(Some(Place::Keys));
    });
    s.rest();
    s.press_on("Ctrl + Alt + W")?;
    s.key(Key::Char('j'));
    s.rest();
    expect(s.app().side.shortcut == Some('J'), "shortcut changed")?;
    s.press_on("Off")?;
    s.rest();
    expect(s.app().side.shortcut.is_none(), "shortcut disabled")?;
    // The button leads back to the people, with the chats that were open.
    s.press_on("Settings")?;
    s.film_with("the people come back", 14, 2)?;
    s.rest();
    expect(!s.app().pond.there(), "all of it is gone")?;
    s.save("settings closed")?;
    s.press_on("Maya")?;
    s.rest();
    s.press_on("Settings")?;
    s.rest();
    s.save("settings over a chat")?;
    s.press_on("Back to your people")?;
    s.rest();
    expect(s.app().shown.open == [0], "Maya is open again")?;
    s.save("the chat is back")?;
    Ok(())
}

/// Your own pages, and the password.
fn seventh(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::sheets::Page;
    s.click_on("Accounts")?;
    s.save("accounts")?;
    s.click_on("Profile and settings")?;
    s.rest();
    expect(s.app().pond.on, "the settings are open")?;
    s.press_on("Password")?;
    s.rest();
    s.save("a password")?;
    s.click_on("New password")?;
    s.text("moss and stone");
    s.click_on("Repeat the password")?;
    s.text("moss and stone");
    s.click_on("Set password")?;
    s.save("the password is set")?;
    // A chat behind it.
    open(s, Page::Person("Dad".into()));
    s.click_on("Lock chat")?;
    s.save("a locked chat is gone")?;
    let dad = s.app().chat_of("Dad").ok_or("no Dad")?;
    expect(s.app().chats[dad].row.locked, "it is locked")?;
    open(s, Page::Locked);
    s.text("wrong");
    s.key(Key::Enter);
    s.save("wrong password")?;
    s.text("moss and stone");
    s.key(Key::Enter);
    s.save("locked chats")?;
    s.press_on("Dad")?;
    s.rest();
    s.save("a locked chat is open")?;
    s.with(|a, _, _| a.pond_open(Some(crate::app::pond::Place::Lock)));
    s.rest();
    s.text("moss and stone");
    s.key(Key::Enter);
    s.rest();
    s.save("the ring of the password")?;
    s.press_on("Lock now")?;
    s.film_with("everything is locked", 10, 3)?;
    s.rest();
    s.save("locked")?;
    expect(s.find("Maya").is_none(), "nobody is seen")?;
    // A call can be answered and ended, but nobody sees who it is.
    s.with(|a, ctx, shell| {
        a.rings(shell, 0, "Sofia".into(), "Sofia".into(), "call".into(), false, true);
        ctx.request_repaint();
    });
    s.rest();
    s.save("a call while it is locked")?;
    expect(s.find("Sofia").is_none(), "no name is shown")?;
    s.press_on("Answer")?;
    s.wait(1.2);
    s.save("in a call while it is locked")?;
    expect(s.find("Sofia").is_none(), "still no name")?;
    s.press_on("Hang up")?;
    s.wait(3.0);
    s.rest();
    expect(s.find("Hang up").is_none(), "the call is over")?;
    s.click_on("Password")?;
    s.text("moss and stone");
    s.key(Key::Enter);
    s.save("unlocked")?;
    expect(s.find("Maya").is_some() && s.find("Dad").is_none(), "all but the locked one are back")?;
    // Forgotten: after five wrong ones it can start anew.
    s.with(|a, _, _| a.pond_open(Some(crate::app::pond::Place::Lock)));
    s.rest();
    s.text("moss and stone");
    s.key(Key::Enter);
    s.rest();
    s.save("the ring of the password")?;
    s.press_on("Lock now")?;
    s.rest();
    for _ in 0..5 {
        s.text("wrong");
        s.key(Key::Enter);
        s.wait(0.2);
    }
    s.save("forgotten")?;
    s.press_on("Reset and link again")?;
    s.wait(0.3);
    s.save("really start anew")?;
    expect(s.app().lock.is_set(), "the first click removes nothing")?;
    s.press_on("Yes, reset")?;
    s.rest();
    expect(!s.app().lock.is_set(), "there is no password any more")?;
    s.save("started anew")?;
    Ok(())
}

/// Changing a photo, and the look of chats.
fn eighth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::model::Kind;
    s.press_on("Maya")?;
    s.rest();
    let photo = sources().join("art/demo/scene2.png");
    s.with(|a, ctx, shell| a.pack(ctx, shell, &photo));
    s.wait(0.6);
    s.rest();
    s.press_on("Edit photo")?;
    s.film_with("the photo is opened to change it", 12, 2)?;
    s.rest();
    let r = s.find("The photo").ok_or("no photo")?;
    let at = |x: f32, y: f32| vec2(r.min.x + r.width() * x, r.min.y + r.height() * y);
    s.hold(at(0.15, 0.3), at(0.45, 0.2));
    s.let_go();
    s.click_on("Yellow")?;
    s.click_on("Large")?;
    s.hold(at(0.6, 0.75), at(0.85, 0.6));
    s.let_go();
    s.save("drawn on a photo")?;
    s.click_on("Add text")?;
    s.press(at(0.5, 0.45).x, at(0.5, 0.45).y);
    s.rest();
    s.text("This one!");
    s.click_on("White")?;
    s.save("written on a photo")?;
    s.click_on("Rotate")?;
    s.save("a turned photo")?;
    s.click_on("Undo")?;
    s.press_on("Crop")?;
    s.film_with("to cut a photo", 8, 2)?;
    s.rest();
    let r = s.find("The photo").ok_or("no photo")?;
    s.hold(r.min, r.min + r.size() * 0.22);
    s.save("cutting a photo")?;
    s.let_go();
    s.click_on("Square")?;
    s.save("a square")?;
    s.press_on("Done")?;
    s.wait(1.5);
    s.rest();
    s.save("a changed photo")?;
    expect(s.app().parcel.editor.is_none(), "the photo was made")?;
    s.text("From the ridge");
    s.press_on("Send it")?;
    s.rest();
    s.save("a changed photo was sent")?;
    // A round video.
    s.click_on("Attach")?;
    s.press_on("Video message")?;
    s.film_with("the camera comes", 10, 2)?;
    s.wait(0.6);
    s.press_on("Record")?;
    s.wait(4.0);
    s.save("recording yourself")?;
    s.press_on("Stop")?;
    s.wait(0.5);
    s.save("a round video to send")?;
    s.press_on("Send it")?;
    s.wait(1.0);
    s.save("a round video was sent")?;
    expect(s.app().chats[0].messages.last().is_some_and(|m| m.kind == Kind::Video), "it is in the chat")?;
    // Its own colors.
    let id = s.app().chats[0].row.id.clone();
    s.with(|a, _, _| a.page_open(crate::app::sheets::Page::Look(id.clone()), rect(900.0, 60.0, 40.0, 40.0)));
    s.film_with("the page for the colors", 10, 2)?;
    s.rest();
    s.press_on("Lilac")?;
    s.rest();
    s.save("lilac words")?;
    let wall = sources().join("art/demo/scene1.png");
    s.with(|a, _, sh| a.wall_chosen(sh, &id, wall.clone()));
    s.wait(1.0);
    s.rest();
    s.save("a picture behind the chat")?;
    s.press_on("Share it with everyone in this chat")?;
    s.save("everyone gets the picture")?;
    s.press_on("Undo")?;
    s.press_on("No wallpaper")?;
    s.rest();
    s.save("without a picture again")?;
    expect(s.app().chats[0].row.wall.is_empty(), "the picture is gone")?;
    Ok(())
}

/// Calls: one person, their picture, a group, small, an address.
fn ninth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::call::Stage;
    use crate::model::CallNews;
    s.press_on("Maya")?;
    s.rest();
    s.press_on("Call Maya")?;
    s.film_with("a call begins", 12, 2)?;
    s.wait(0.6);
    s.save("it rings at Maya")?;
    s.wait(3.2);
    expect(s.app().line.now.as_ref().is_some_and(|c| c.stage == Stage::Talks), "Maya answers")?;
    s.save("talking to Maya")?;
    // Carried by hand, all of it stays under the mouse.
    let was = s.find("Make the call small").ok_or("missing call controls")?.center();
    let from = was + vec2(-137.0, 118.0);
    s.point(from.x, from.y);
    s.step(&[Event::PointerDown]);
    for n in 1..=6 {
        s.step(&[Event::PointerMoved(from + vec2(10.0, 0.0) * n as f32)]);
    }
    s.step(&[]);
    let now = s.find("Make the call small").ok_or("missing call controls")?.center();
    expect((now.x - was.x - 60.0).abs() < 1.5, "the call doesn't trail behind the mouse")?;
    s.save("the call is carried")?;
    s.step(&[Event::PointerUp]);
    s.wait(0.3);
    s.press_on("Mute yourself")?;
    s.wait(0.4);
    s.save("you are muted")?;
    s.press_on("Turn camera on")?;
    s.film_with("your camera goes on", 8, 2)?;
    s.wait(0.6);
    s.save("only you are seen")?;
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Picture(true)));
    s.film_with("Maya shows a picture, too", 8, 2)?;
    s.wait(0.6);
    s.save("both are seen")?;
    // What was measured is only shown to those who want it.
    let flow = |lost| Some(crate::quality::Flow { size: (960, 544), pictures: 20.0, bits: 1.1e6, lost });
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Numbers(crate::quality::Numbers { sending: flow(Some(0.02)), receiving: flow(None) })));
    s.wait(0.3);
    expect(s.find("Sending 960×544").is_none(), "the numbers are hidden")?;
    s.app().line.details = true;
    s.wait(0.3);
    let sent = s.find("Sending 960×544 · 20 fps · 1.1 Mbps · 2% lost").ok_or("what is sent")?;
    let got = s.find("Receiving 960×544 · 20 fps · 1.1 Mbps · loss unknown").ok_or("what comes")?;
    let small = s.find("Make the call small").ok_or("missing call controls")?;
    expect(!sent.intersect(got).is_positive() && !sent.intersect(small).is_positive(), "the numbers have room")?;
    s.save("both are seen with the numbers")?;
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Numbers(Default::default())));
    s.wait(0.3);
    expect(s.find("Sending no video").is_some() && s.find("Receiving no video").is_some(), "without a picture there are no numbers")?;
    s.app().line.details = false;
    s.wait(0.3);
    let settings = s.find("Settings").ok_or("missing window controls")?;
    let shrink = s.find("Make the call small").ok_or("missing call controls")?;
    expect(!settings.intersect(shrink).is_positive(), "video controls clear Settings")?;
    s.press_on("Make the call small")?;
    s.film_with("the call gets small", 12, 2)?;
    s.wait(0.5);
    s.save("a small call above the chats")?;
    s.point(30.0, 300.0);
    s.wait(3.0);
    expect(s.find("Show the call").is_some(), "it hides in the edge")?;
    s.save("a call in the notch")?;
    let at = s.find("Show the call").ok_or("no notch")?.center();
    s.point(at.x, at.y);
    s.film_with("the call comes out of the notch", 12, 2)?;
    s.wait(0.6);
    expect(s.find("Make the call large").is_some(), "the mouse brings it out")?;
    s.point(30.0, 300.0);
    s.film_with("and goes back into it", 16, 3)?;
    s.wait(1.0);
    // Only a click brings it.
    s.app().line.notch = crate::app::call::Notch::Click;
    s.point(at.x, at.y);
    s.wait(1.0);
    expect(s.find("Show the call").is_some(), "the mouse alone does nothing")?;
    s.press(at.x, at.y);
    s.wait(0.8);
    expect(s.find("Make the call large").is_some(), "a click brings it out")?;
    s.app().line.notch = crate::app::call::Notch::Point;
    // Somebody else calls meanwhile.
    s.with(|a, ctx, shell| {
        a.rings(shell, 0, "Sunday climbers".into(), "Ines".into(), "other".into(), true, true);
        ctx.request_repaint();
    });
    s.wait(0.8);
    s.save("a second call")?;
    s.press_on("Answer with video")?;
    s.film_with("the other call is answered", 12, 2)?;
    s.wait(3.6);
    s.save("a call of a group")?;
    s.press_on("Raise hand")?;
    s.press_on("Send an emoji")?;
    s.wait(0.5);
    s.save("emoji for everyone")?;
    s.press_on("Send 🎉")?;
    s.with(|a, ctx, shell| {
        a.call_test(ctx, shell, CallNews::Hand("Ines".into(), true));
        a.call_test(ctx, shell, CallNews::Muted("Arjun".into(), true));
        a.call_test(ctx, shell, CallNews::Cheer("Arjun".into(), "👏".into()));
        a.call_test(ctx, shell, CallNews::Door { who: vec!["Noor".into()], lead: true, shut: true });
    });
    s.wait(0.5);
    s.save("hands, emoji and someone at the door")?;
    s.press_on("Let Noor join")?;
    s.press_on("Fill the window")?;
    s.wait(0.8);
    s.save("a call as large as the window")?;
    s.press_on("Normal size")?;
    s.app().line.details = true;
    s.wait(1.0);
    expect(s.find("Measuring the video").is_some(), "nothing was measured yet")?;
    s.save("a call of a group with the numbers")?;
    s.app().line.details = false;
    s.wait(1.2);
    s.press_on("People in this call")?;
    s.wait(0.8);
    s.save("people in the call")?;
    s.app().sheets.picks = vec!["Dad".into()];
    s.press_on("Ask to join")?;
    s.wait(0.8);
    s.save("Dad was asked to join")?;
    s.press_on("Hang up")?;
    s.film_with("hanging up", 10, 2)?;
    s.rest();
    expect(s.app().line.now.is_none(), "the call is over")?;
    s.save("after the call")?;
    // Maya hangs up while both are seen: that is said in words.
    s.press_on("Video call Maya")?;
    s.wait(4.0);
    s.save("before Maya hangs up")?;
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Over(crate::model::How::Talked)));
    s.film_with("Maya hangs up", 12, 3)?;
    s.save("Maya ended the call")?;
    expect(s.find("Maya ended the call").is_some(), "it says who ended it")?;
    expect(s.find("Hang up").is_none(), "there is nothing left to hang up")?;
    s.wait(3.5);
    s.rest();
    expect(s.app().line.now.is_none(), "the call goes by itself")?;
    // The same while it is small, and with a broken connection.
    s.press_on("Call Maya")?;
    s.wait(4.0);
    s.press_on("Make the call small")?;
    s.wait(1.0);
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Over(crate::model::How::Lost)));
    s.wait(0.8);
    s.save("the connection was lost")?;
    expect(s.find("Connection lost").is_some(), "it says that it broke")?;
    s.wait(3.5);
    s.rest();
    expect(s.app().line.now.is_none(), "the small call goes, too")?;
    // Several people without a group, and an address.
    s.press_on("Calls")?;
    s.press_on("New call")?;
    s.wait(0.6);
    s.save("whom to call")?;
    s.press_on("Dad")?;
    s.press_on("Noor")?;
    s.wait(0.4);
    s.press_on("Call 2 people")?;
    s.wait(4.0);
    s.save("a call with two people")?;
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Over(crate::model::How::Talked)));
    s.wait(0.5);
    s.save("they hung up")?;
    s.wait(3.0);
    expect(s.app().line.now.is_none(), "it goes by itself")?;
    s.press_on("Calls")?;
    s.press_on("New call")?;
    s.press_on("Create a video call link")?;
    s.wait(0.5);
    s.save("an address for a call")?;
    s.press_on("Join this call")?;
    s.wait(0.8);
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Outside));
    s.wait(0.5);
    s.save("waiting to be let in")?;
    s.press_on("Hang up")?;
    s.wait(1.0);
    s.rest();

    // The same beside other apps.
    s.press_on("Move to the side of the screen")?;
    s.rest();
    s.press_on("Open WA Glass")?;
    s.rest();
    s.press_on("Maya")?;
    s.rest();
    s.press_on("Call Maya")?;
    s.wait(4.0);
    s.save("a call in side mode")?;
    s.press_on("Turn camera on")?;
    s.with(|a, ctx, shell| a.call_test(ctx, shell, CallNews::Picture(true)));
    s.wait(1.2);
    s.save("a call with pictures in side mode")?;
    s.press_on("Make the call small")?;
    s.with(|a, ctx, shell| {
        a.rings(shell, 0, "Dad".into(), "Dad".into(), "third".into(), false, true);
        ctx.request_repaint();
    });
    s.wait(1.0);
    s.save("a small call in side mode")?;
    s.press_on("Decline the call")?;
    s.press_on("Collapse")?;
    s.wait(1.0);
    s.save("a call and only the drop")?;
    let mid = s.ctx().screen.center();
    s.point(mid.x, mid.y);
    s.wait(3.2);
    s.save("a notch at the top of the screen")?;
    let at = s.find("Show the call").ok_or("no notch")?.center();
    s.point(at.x, at.y);
    s.wait(0.8);
    s.press_on("Hang up")?;
    s.rest();
    expect(s.app().line.now.is_none(), "it can be ended from there")?;
    Ok(())
}

/// Several messages at once, who has seen one, HD photos and sticker packs.
fn tenth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::people::sticker_file;
    use crate::model::{Media, More, Pack};
    let last = |s: &mut Shots<Pools>, k: usize| s.app().chats[k].messages.last().map(|m| m.m.clone()).unwrap_or_default();
    s.press_on("Maya")?;
    s.rest();
    for words in ["The hut is booked", "Two rooms, six beds", "Bring slippers"] {
        s.click_on("Message Maya")?;
        s.text(words);
        s.press_on("Send")?;
        s.rest();
    }
    // Ticking.
    s.right_click_on("The hut is booked")?;
    s.save("menu of your message")?;
    s.press_on("Select messages")?;
    s.film_with("the field turns into a bar", 10, 2)?;
    s.press_on("Choose Two rooms, six beds")?;
    s.press_on("Choose Bring slippers")?;
    s.rest();
    s.save("three are chosen")?;
    s.press_on("Choose Bring slippers")?;
    expect(s.app().choice.ids.len() == 2, "one tick is off again")?;
    s.press_on("Star selected")?;
    s.rest();
    s.save("two have a star")?;
    expect(!s.app().choice.on(), "nothing is ticked after that")?;
    expect(s.app().chats[0].messages.iter().rev().take(3).filter(|m| m.starred).count() == 2, "two stars")?;

    // Deleting several, and all of them come back.
    let choose = |s: &mut Shots<Pools>| -> Result<(), String> {
        s.right_click_on("The hut is booked")?;
        s.press_on("Select messages")?;
        s.press_on("Choose Two rooms, six beds")?;
        s.press_on("Choose Bring slippers")
    };
    choose(s)?;
    let count = s.app().chats[0].messages.len();
    s.press_on("Delete selected")?;
    s.rest();
    s.save("for whom to delete")?;
    s.press_on("Delete for me")?;
    s.film_with("three go", 10, 2)?;
    s.save("three are deleted")?;
    expect(s.app().chats[0].messages.len() == count - 3, "three are gone")?;
    s.press_on("Undo")?;
    s.rest();
    let there: Vec<String> = s.app().chats[0].messages.iter().rev().take(3).map(|m| m.text.clone()).collect();
    expect(there == ["Bring slippers", "Two rooms, six beds", "The hut is booked"], "they are back in their order")?;
    choose(s)?;
    s.press_on("Delete selected")?;
    s.press_on("Delete for everyone")?;
    s.rest();
    s.save("three are deleted for everyone")?;
    s.press_on("Undo")?;
    s.rest();
    expect(last(s, 0).text == "Bring slippers", "the words are back")?;

    // To several chats.
    choose(s)?;
    s.key(Key::Escape);
    expect(!s.app().choice.on(), "Escape takes the ticks off")?;
    choose(s)?;
    s.press_on("Forward selected")?;
    s.rest();
    s.text("dad");
    s.key(Key::Enter);
    s.text("noo");
    s.key(Key::Enter);
    s.rest();
    s.save("two chats are ticked")?;
    s.press_on("Forward to 2 chats")?;
    s.film_with("they are forwarded", 8, 2)?;
    s.save("forwarded to two chats")?;
    for k in [2, 3] {
        let got: Vec<String> = s.app().chats[k].messages.iter().rev().take(3).filter(|m| m.forwarded).map(|m| m.text.clone()).collect();
        expect(got == ["Bring slippers", "Two rooms, six beds", "The hut is booked"], "both have all three in order")?;
    }

    // Who has it.
    s.right_click_on("Bring slippers")?;
    s.press_on("Message info")?;
    s.film_with("a page about a message", 8, 2)?;
    s.save("whether Maya has seen it")?;
    s.key(Key::Escape);
    s.rest();
    s.press_on("Sunday climbers")?;
    s.rest();
    s.click_on("Message everyone")?;
    s.text("Who brings the long rope?");
    s.press_on("Send")?;
    s.rest();
    s.right_click_on("Who brings the long rope?")?;
    s.press_on("Message info")?;
    s.rest();
    s.save("who has seen it in a group")?;
    s.key(Key::Escape);
    s.rest();

    // A photo in HD, and back.
    let photo = sources().join("art/demo/scene2.png");
    s.with(|a, ctx, shell| a.pack(ctx, shell, &photo));
    s.wait(1.0);
    s.save("a photo in the usual size")?;
    s.press_on("Send in HD")?;
    s.wait(1.5);
    s.rest();
    s.save("a photo in HD")?;
    s.press_on("Send in standard quality")?;
    s.wait(1.0);
    s.key(Key::Escape);
    s.rest();

    // Files on their way: the bar glides, fills up and goes.
    s.with(|a, ctx, _| {
        let time = crate::app::talk::now();
        let one = |id: &str, own: bool, kind: Kind, detail: &str| Message { id: id.into(), chat: "Sunday climbers".into(), sender: if own { people::ME.into() } else { "Ines".into() }, own, kind, detail: detail.into(), media: Some(Media { size: 25_000_000, width: 640, height: 400, ..Default::default() }), time, ..Default::default() };
        let photo = sources().join("art/demo/scene1.png");
        for mut m in [one("way 1", false, Kind::File, "Hut and routes.pdf"), one("way 2", true, Kind::File, "Rope list.zip"), one("way 3", true, Kind::Photo, "")] {
            if let Some(f) = m.media.as_mut().filter(|_| m.kind == Kind::Photo) {
                f.file = Some(photo.clone());
            }
            a.came(ctx, m);
        }
    });
    s.wait(1.0);
    let far = |s: &mut Shots<Pools>, part: f32| {
        s.with(|a, ctx, _| {
            for (n, id) in ["way 1", "way 2", "way 3"].into_iter().enumerate() {
                a.media.part.insert(id.into(), (part - 0.15 * n as f32).max(0.0));
            }
            ctx.request_repaint();
        })
    };
    far(s, 0.0);
    s.wait(0.6);
    s.save("files begin")?;
    far(s, 0.7);
    s.film_with("the bars glide", 8, 4)?;
    s.wait(0.8);
    s.save("files on their way")?;
    s.with(|a, ctx, _| {
        a.media.part.clear();
        ctx.request_repaint();
    });
    s.film_with("the bars fill up and go", 10, 5)?;
    s.rest();
    s.save("files are there")?;

    // Sticker packs: one in a chat, one in the panel.
    let folder = std::env::temp_dir().join(format!("wa-glass-packs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let stickers: Vec<Message> = (0..7)
        .map(|n| {
            let file = folder.join(format!("{n}.webp"));
            let _ = std::fs::write(&file, sticker_file(1));
            Message { id: format!("made {n}"), kind: Kind::Sticker, media: Some(Media { width: 160, height: 160, file: Some(file), ..Default::default() }), more: More::Sticker { moves: false, lottie: false }, ..Default::default() }
        })
        .collect();
    s.with(|a, ctx, _| {
        let time = crate::app::talk::now();
        a.came(ctx, Message { id: "a pack".into(), chat: "Sunday climbers".into(), sender: "Ines".into(), kind: Kind::Other, detail: "By the lake".into(), more: More::Pack { count: 12, by: "Maya".into() }, time, ..Default::default() });
        a.emoji.packs = vec![Pack { id: "moons".into(), name: "Small moons".into(), by: "Ines".into(), stickers }];
    });
    s.wait(0.5);
    s.save("a sticker pack in a chat")?;
    s.press_on("By the lake")?;
    s.wait(0.5);
    expect(s.app().emoji.packs.len() == 2, "the pack is kept")?;
    s.click_on("Emoji")?;
    s.click_on("Stickers")?;
    s.wait(0.4);
    s.press_on("Small moons")?;
    s.wait(0.6);
    s.save("the stickers of a pack")?;
    let remove = s.find("Remove this pack").ok_or("missing pack action")?;
    let fourth = s.find("Send sticker 4").ok_or("missing fourth sticker")?;
    expect(remove.max.y < fourth.min.y, "pack action clears the sticker grid")?;
    s.press(remove.center().x, remove.max.y - 1.0);
    expect(s.app().emoji.packs.len() == 1, "bottom of remove button removes only the pack")?;
    s.rest();
    s.save("a pack is not kept any more")?;
    s.press_on("Undo")?;
    s.rest();
    expect(s.app().emoji.packs.len() == 2, "it is back")?;
    if s.find("Add a sticker pack").is_none() {
        s.click_on("Emoji")?;
        s.click_on("Stickers")?;
    }
    s.press_on("Add a sticker pack")?;
    s.wait(0.4);
    s.text("nonsense");
    s.rest();
    s.save("adding a pack")?;
    s.press_on("Add these stickers")?;
    s.rest();
    expect(s.app().emoji.packs.len() == 2, "nonsense adds nothing")?;
    s.press_on("Small moons")?;
    s.press_on("Send sticker 1")?;
    s.rest();
    expect(last(s, 1).kind == Kind::Sticker, "a sticker of the pack was sent")?;
    s.save("a sticker of the pack was sent")?;

    // The settings that came with this.
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

/// How things take the place of others, and that one key does one thing.
fn eleventh(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::model::More;
    s.click_on("Chats")?;
    s.click_on("Maya")?;
    // Speaking grows out of its button, and the field comes back.
    s.click_on("Message Maya")?;
    s.press_on("Record")?;
    s.film_with("speaking begins", 12, 2)?;
    s.press_on("Discard")?;
    s.film_with("the field is back", 8, 2)?;
    s.rest();
    s.text("The boat leaves at nine");
    s.press_on("Send")?;
    s.rest();
    s.right_click_on("The boat leaves at nine")?;
    s.press_on("Star")?;
    s.film_with("a star is given", 12, 2)?;
    s.rest();
    s.with(|a, ctx, _| {
        let m = Message {
            id: "spoken".into(),
            chat: a.chats[0].row.id.clone(),
            sender: a.chats[0].row.id.clone(),
            time: crate::app::talk::now(),
            kind: Kind::Voice,
            detail: "0:14".into(),
            more: More::Voice { wave: (0..64).map(|n| (30.0 + 60.0 * (n as f32 * 0.45).sin().abs()) as u8).collect(), song: false },
            ..Default::default()
        };
        a.came(ctx, m);
    });
    s.rest();
    s.press_on("Play the voice message")?;
    s.film_with("it is played", 12, 2)?;
    s.press_on("Speed")?;
    s.film_with("it is played faster", 8, 2)?;
    // Emptying a chat with ticks in it brings the field back.
    s.right_click_on("The boat leaves at nine")?;
    s.press_on("Select messages")?;
    s.rest();
    expect(s.app().choice.on(), "one is ticked")?;
    s.right_click_on("Maya")?;
    s.press_on("Clear chat")?;
    sure(s, "Hold to clear")?;
    s.rest();
    expect(!s.app().choice.on() && s.find("Message Maya").is_some(), "the field is there again")?;
    s.press_on("Undo")?;
    s.rest();
    // One Escape closes one thing.
    s.press_on("Full screen")?;
    s.rest();
    let who = s.app().chats[0].row.id.clone();
    open(s, crate::app::sheets::Page::Look(who));
    let full = |s: &mut Shots<Pools>| s.app().shown.full.is_some();
    expect(full(s) && s.app().sheets.right.on(), "a page over a full chat")?;
    s.key(Key::Escape);
    s.rest();
    expect(full(s) && !s.app().sheets.right.on(), "only the page is closed")?;
    s.key(Key::Escape);
    s.rest();
    expect(!full(s), "then the chat gets small again")?;
    // The same words in the search field sort the list anew.
    s.click_on("Chats")?;
    s.ctrl('f');
    s.rest();
    s.text("t");
    s.rest();
    s.type_on("h");
    s.film_with("the list is sorted anew", 12, 2)?;
    s.type_on(" zzz");
    s.film_with("nobody is found", 8, 2)?;
    s.key(Key::Escape);
    s.rest();
    // A second message in a chat that has a number already.
    for n in 0..2 {
        s.with(|a, ctx, _| {
            let who = a.chats[2].row.id.clone();
            a.came(ctx, Message { id: format!("counted {n}"), chat: who.clone(), sender: who, text: "One more".into(), time: crate::app::talk::now(), ..Default::default() });
        });
        s.film_with(if n == 0 { "a number comes" } else { "the number counts on" }, 12, 2)?;
        s.rest();
    }
    // From page to page.
    open(s, crate::app::sheets::Page::Calls);
    s.press_on("New call")?;
    s.film_with("one page further", 16, 1)?;
    s.press_on("Back")?;
    s.film_with("one page back", 16, 1)?;
    s.rest();
    Ok(())
}

/// Searching in one chat, and the small things on the pages.
fn twelfth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::sheets::Page;
    s.with(|a, ctx, _| {
        let (chat, now) = (a.chats[0].row.id.clone(), crate::app::talk::now());
        a.came(ctx, Message { id: "a link".into(), chat: chat.clone(), sender: chat, text: "The hut: https://example.com/hut".into(), time: now, ..Default::default() });
    });
    s.rest();
    s.right_click_on("Maya")?;
    s.press_on("Search in this chat")?;
    s.film_with("in this chat", 12, 2)?;
    s.save("photos and files of a chat")?;
    s.press_on("Links")?;
    s.film_with("links take their place", 8, 2)?;
    expect(s.find("The hut").is_some(), "the link is there")?;
    s.save("links of a chat")?;
    s.press_on("Starred")?;
    s.rest();
    s.save("starred in a chat")?;
    s.click_on("Search in this chat")?;
    s.text("lake");
    s.save("searched in a chat")?;
    s.text(" zzz");
    s.save("not in this chat")?;
    expect(s.app().list.on(), "it stays open with nothing in it")?;
    s.press_on("Close the list")?;
    s.rest();
    expect(!s.app().list.on(), "the panel is closed")?;

    open(s, Page::Person("Maya".into()));
    s.save("mute and time on the page")?;
    s.press_on("Mute notifications")?;
    s.press_on("7 days")?;
    s.rest();
    expect(s.app().chats[0].row.muted > 0 && s.app().chats[0].row.timer == 604_800, "muted, and gone after a week")?;
    open(s, Page::Group("Sunday climbers".into()));
    s.save("the same in a group")?;
    s.with(|a, _, _| {
        for k in [0, 1, 4] {
            a.chats[k].row.favorite = true;
        }
    });
    open(s, Page::Calls);
    s.save("favorites to call")?;
    // The history below Favorites can contain the same names.
    let nodes = s.ctx().access_nodes();
    let first = |label: &str| nodes.iter().find(|node| node.label == label).map(|node| node.rect);
    let voice = first("Call Maya").ok_or("missing favorite voice call")?;
    let video = first("Video call Maya").ok_or("missing favorite video call")?;
    expect(voice.center().x < video.center().x, "voice before video in favorites")?;
    open(s, Page::Updates);
    s.press_on("Channels")?;
    s.save("channels")?;
    s.press_on("About Lake and weather")?;
    s.rest();
    s.save("about a channel")?;
    s.press_on("Mute notifications")?;
    s.press_on("Unfollow")?;
    s.rest();
    let k = |s: &mut Shots<Pools>| s.app().chats.iter().position(|c| c.row.id == "lake@newsletter").unwrap();
    let lake = k(s);
    expect(s.app().chats[lake].gone, "not followed any more")?;
    s.save("a channel less")?;
    s.press_on("Undo")?;
    s.rest();
    expect(!s.app().chats[lake].gone, "followed again")?;

    s.press_on("Chats")?;
    s.rest();
    s.press_on("New chat")?;
    s.rest();
    s.save("new chat with yourself")?;
    s.press_on("Message yourself")?;
    s.film_with("a chat with yourself opens", 12, 2)?;
    s.save("a chat with yourself")?;
    let own = s.app().chats.last().unwrap().name.clone();
    expect(own == "You", "it has your name")?;
    Ok(())
}

/// Side mode.
fn side(s: &mut Shots<Pools>) -> Result<(), String> {
    let screen = s.ctx().screen;
    let small = screen.width() < 1000.0;
    s.save("a window")?;
    s.press_on("Move to the side of the screen")?;
    s.film_with("the window drains", 16, 3)?;
    s.save("only the drop")?;
    s.rest();
    let notch = s.shell().sheet_at;
    let at = notch.intersect(screen).center();
    s.point(at.x, at.y);
    s.rest();
    expect(s.shell().sheet_at == notch, "hovering reveals the count without moving the notch")?;
    s.save("unread count on hover")?;
    s.point(screen.center().x, screen.center().y);
    s.rest();
    s.save("quiet unread dot")?;
    s.with(|a, ctx, shell| a.sidebar_shortcut(ctx, shell, false));
    s.rest();
    expect(s.app().side.open, "shortcut opens strip")?;
    s.with(|a, ctx, shell| a.sidebar_shortcut(ctx, shell, true));
    s.rest();
    expect(s.app().side.open, "restoring keeps the strip open")?;
    s.with(|a, ctx, shell| a.sidebar_shortcut(ctx, shell, false));
    s.rest();
    expect(!s.app().side.open, "shortcut closes strip")?;
    s.press_on("Open WA Glass")?;
    s.film_with("the strip comes out", 12, 3)?;
    s.save("the strip")?;
    s.press_on("Maya")?;
    s.film_with("a chat floats", 12, 3)?;
    s.save("a floating chat")?;
    s.press_on("Dad")?;
    s.rest();
    s.save("two floating chats")?;
    let floating = s.app().shown.open.clone();
    for _ in 0..2 {
        s.with(|a, ctx, shell| a.sidebar_shortcut(ctx, shell, false));
        s.rest();
        expect(s.app().shown.open == floating, "shortcut preserves floating chats")?;
    }
    // What people posted, and the calls, are sheets here.
    open(s, crate::app::sheets::Page::Updates);
    s.save("status in the strip")?;
    expect(!s.app().board.on, "there is no room for the large page")?;
    s.press_on("Tomás")?;
    s.film_with("a post beside the strip", 12, 2)?;
    s.save("a post beside the strip")?;
    expect(s.app().look.panel.on, "a post is shown")?;
    s.key(Key::Escape);
    s.rest();
    open(s, crate::app::sheets::Page::Calls);
    s.save("calls in the strip")?;
    s.key(Key::Escape);
    s.rest();
    expect(s.find("Video call Dad").is_some(), "a video call can start here")?;
    let most = if small { 1 } else { 2 };
    expect(s.app().shown.open.len() == most, "as many as fit float")?;
    s.click_on("Message Dad")?;
    s.text("On my way");
    s.press_on("Send")?;
    s.rest();
    // One is dragged onto the other, which makes room.
    if !small {
        let from = s.find("Dad").ok_or("no Dad")?.center();
        let other = s.find("Maya").ok_or("no Maya")?.center();
        let away = vec2((from.x - other.x).signum(), 0.0);
        s.hold(from, from + away * 20.0);
        expect(s.app().side.joined.is_empty(), "pulling a chat away does not join it")?;
        s.let_go();
        s.rest();
        let from = s.find("Dad").ok_or("no Dad")?.center();
        s.hold(from, from - away * 24.0);
        s.let_go();
        s.rest();
        expect(!s.app().side.joined.is_empty(), "nearby chats snap together")?;
        s.save("joined chats")?;
        let from = s.find("Dad").ok_or("no Dad")?.center();
        s.hold(from, from - vec2(60.0, 0.0));
        expect(!s.app().side.joined.is_empty(), "the glass stretches")?;
        s.save("stretched glass")?;
        s.let_go();
        s.rest();
        let back = s.find("Dad").ok_or("no Dad")?.center();
        expect((back - from).length() < 2.0, "stretched glass pulls the chat back")?;
        s.hold(from, from - vec2(60.0, 0.0));
        s.step(&[Event::PointerMoved(from - vec2(112.0, 0.0))]);
        s.let_go();
        s.rest();
        expect(s.app().side.joined.is_empty(), "pulling further separates the chats")?;
        let from = s.find("Dad").ok_or("no Dad")?.center();
        s.hold(from, vec2(screen.max.x - 660.0, from.y + 40.0));
        s.save("a chat in the hand")?;
        s.let_go();
        s.rest();
        s.save("they make room")?;
    }
    // To the edge: half a drop.
    let from = s.find("Dad").ok_or("no Dad")?.center();
    // Move faster than the spring can follow. The contents must stay visible
    // both while crossing the screen and when reversing direction.
    s.point(from.x, from.y);
    s.step(&[Event::PointerDown]);
    let width = s.app().flow.wide[2];
    for x in [screen.center().x - 280.25, screen.center().x + 64.75, from.x] {
        s.step(&[Event::PointerMoved(vec2(x, from.y))]);
        for _ in 0..4 {
            s.step(&[]);
            expect(s.find("Message Dad").is_some(), "chat contents stay visible during a fast drag")?;
            expect(s.app().flow.wide[2] == width, "dragging keeps the text layout width")?;
        }
    }
    s.let_go();
    s.rest();
    let from = s.find("Dad").ok_or("no Dad after the drag")?.center();
    s.hold(from, vec2(10.0, screen.center().y - 90.0));
    s.let_go();
    s.film_with("a chat is tucked in", 12, 3)?;
    s.save("tucked in")?;
    expect(s.app().side.tucked.len() == 1, "Dad is in the edge")?;
    s.with(|a, ctx, _| a.receive(ctx, 2, "Already here"));
    s.rest();
    s.save("a new message in the edge")?;
    s.click_on("Dad")?;
    expect(s.app().side.tucked.is_empty() && s.app().shown.open.contains(&2), "a click opens it")?;
    s.save("out again")?;

    // A photo beside its chat.
    if s.find("Message Maya").is_none() && s.find("Reply to Maya").is_none() {
        s.click_on("Maya")?;
    }
    if !small {
        s.click_on("Close Dad")?;
    }
    let at = s.find("Message Maya").or(s.find("Reply to Maya")).ok_or("no field")?.center();
    s.scroll(at.x, at.y - 160.0, -20000.0);
    s.press_on("Photo: Fog")?;
    s.film_with("a photo beside its chat", 12, 3)?;
    s.save("photo beside its chat")?;
    s.click_on("Close photo")?;

    // Search, a menu, and a new chat.
    s.press_on("Search")?;
    s.film_with("search in the strip", 8, 2)?;
    s.rest();
    s.text("no");
    s.save("found in the strip")?;
    s.click_on("Close search")?;
    s.right_click_on("Sunday climbers")?;
    s.save("menu in the strip")?;
    s.key(Key::Escape);
    s.rest();
    s.click_on("New chat")?;
    s.save("new chat beside the strip")?;
    s.key(Key::Escape);
    s.rest();
    s.press_on("Collapse")?;
    s.film_with("the strip goes in", 12, 3)?;
    s.save("a chat and the drop")?;

    // The drop at the other edge.
    let from = s.find("Open WA Glass").ok_or("no drop")?.center();
    s.hold(from, vec2(screen.center().x + 60.0, 60.0));
    s.save("the drop in the hand")?;
    s.let_go();
    s.film_with("the drop at the other edge", 12, 2)?;
    let from = s.find("Open WA Glass").ok_or("no drop")?.center();
    s.hold(from, vec2(40.0, 200.0));
    s.let_go();
    s.rest();
    expect(!s.app().side.right, "it is on the left")?;
    s.click_on("Open WA Glass")?;
    s.save("the strip on the left")?;
    s.press_on("Back to the window")?;
    s.film_with("back to the window", 16, 3)?;
    s.save("a window again")?;
    expect(!s.shell().side_there(), "it is a window")?;
    // The same keys go there and back.
    s.ctrl('d');
    expect(s.shell().side(), "Ctrl D leaves the window")?;
    s.press_on("Open WA Glass")?;
    s.rest();
    // The star of the search is beside the words, not on them.
    s.press_on("Search")?;
    s.rest();
    s.save("the search in the strip")?;
    let (field, star) = (s.find("Find a chat or a message").ok_or("no field")?, s.find("Starred messages").ok_or("no star")?);
    expect(field.max.x <= star.min.x + 1.0, "the star lies on the words of the search")?;
    s.key(Key::Escape);
    s.press_on("Back to the window")?;
    let mut early = false;
    for _ in 0..240 {
        s.step(&[]);
        early |= s.shell().side_there() && s.app().bars.value > 0.9;
    }
    expect(early, "the buttons are there before the window is still")?;
    s.ctrl('d');
    s.ctrl('d');
    expect(!s.shell().side_there(), "Ctrl D brings the window back")?;
    s.click_on("Chats")?;
    Ok(())
}

/// Real time, and as many frames as that has: with many scenes at once they
/// are slow.
fn later(s: &mut Shots<Pools>, seconds: f32) {
    s.wait(seconds);
    for _ in 0..(seconds * 60.0) as usize {
        s.step(&[]);
    }
}

/// Side mode while it is minimized: only the notch is left, and everything
/// comes back as it was. Short, so it also runs without a graphics card.
fn notch(s: &mut Shots<Pools>) -> Result<(), String> {
    use glass_kit::prelude::HostCommand;
    let minimized = |s: &mut Shots<Pools>| s.ctx().host_commands.iter().any(|c| matches!(c, HostCommand::Minimize));
    let screen = s.ctx().screen;
    s.ctx().theme.reduce_motion = true;
    s.press_on("Move to the side of the screen")?;
    s.rest();
    s.press_on("Open WA Glass")?;
    s.rest();
    expect(s.app().teller.off_taskbar && s.app().teller.tray, "side mode is beside the clock, not in the taskbar")?;
    for name in ["Maya", "Dad"] {
        s.press_on(name)?;
        s.rest();
    }
    // Not where it would go by itself.
    let from = s.find("Dad").ok_or("no Dad")?.center();
    s.hold(from, from + vec2(-9.0, 7.0));
    s.let_go();
    s.rest();
    let floating = s.app().shown.open.clone();
    let joined = s.app().side.joined.clone();
    let places = |s: &mut Shots<Pools>| -> Vec<Rect> { floating.iter().map(|k| s.app().flow.blobs[*k].card()).collect() };
    let same = |a: Vec<Rect>, b: &[Rect]| a.iter().zip(b).all(|(a, b)| (a.min - b.min).length() < 1.0 && (a.max - b.max).length() < 1.0);
    let before = places(s);
    s.save("before it is minimized")?;
    s.ctx().put_down = true;
    s.rest();
    expect(s.app().side.down && !s.app().side.open, "minimized it is only the notch")?;
    expect(s.find("Open WA Glass").is_some() && s.find("Message Dad").is_none() && s.find("Collapse").is_none(), "nothing else is there")?;
    expect(!minimized(s), "the real window stays")?;
    s.save("minimized into the notch")?;
    // What comes meanwhile was not read.
    s.with(|a, ctx, _| a.receive(ctx, 2, "Are you there?"));
    s.rest();
    expect(s.app().chats[2].row.unread == 1, "nobody read it behind the notch")?;
    // As small as Windows makes a minimized window, which ended the app once.
    for size in [vec2(160.0, 26.0), vec2(1.0, 1.0)] {
        s.resize(size.x, size.y);
        // Has everything laid out anew.
        s.app().close(3);
        s.rest();
    }
    s.resize(screen.width(), screen.height());
    s.rest();
    s.press_on("Open WA Glass")?;
    s.rest();
    expect(!s.app().side.down && s.app().side.open && s.app().shown.open == floating, "the chats are back")?;
    expect(same(places(s), &before) && s.app().side.joined == joined, "they are where they were")?;
    expect(s.app().chats[2].row.unread == 0, "it is read once it is seen")?;
    s.save("out of the notch again")?;
    // The same without minimizing first, and out of it with the shortcut.
    s.resize(160.0, 26.0);
    s.app().close(3);
    s.rest();
    s.resize(screen.width(), screen.height());
    s.rest();
    expect(s.app().shown.open == floating && same(places(s), &before), "a tiny screen moves nothing")?;
    s.ctx().put_down = true;
    s.rest();
    s.with(|a, ctx, shell| a.sidebar_shortcut(ctx, shell, false));
    s.rest();
    expect(!s.app().side.down && s.app().side.open && s.app().shown.open == floating, "the shortcut brings it back")?;
    s.press_on("Back to the window")?;
    s.rest();
    expect(!s.shell().side_there() && !s.app().teller.off_taskbar && !s.app().teller.tray, "a window is in the taskbar")?;

    // A call: from a window it keeps the button in the taskbar.
    s.press_on("Call Dad")?;
    later(s, 4.0);
    s.ctx().put_down = true;
    later(s, 0.5);
    expect(s.app().side.up == Some(false) && !s.app().teller.off_taskbar, "a window keeps its button during a call")?;
    s.ctx().put_down = true;
    later(s, 1.0);
    expect(s.app().side.up.is_none() && !s.shell().side_there(), "its button brings it back")?;
    // In side mode it ends in the notch at the edge.
    s.press_on("Move to the side of the screen")?;
    later(s, 0.5);
    s.ctx().put_down = true;
    later(s, 0.5);
    expect(s.app().side.up == Some(true) && s.app().teller.off_taskbar, "only the call is left in side mode")?;
    s.save("only the call")?;
    let turn = s.app().line.now.is_some();
    expect(turn, "the call is still on")?;
    s.app().line.now = None;
    later(s, 1.5);
    expect(!minimized(s) && s.shell().side() && s.app().side.up.is_none() && s.app().side.down, "without a call the notch at the edge is left")?;
    s.press_on("Open WA Glass")?;
    s.rest();
    expect(s.app().shown.open == floating && s.find("Message Dad").or(s.find("Reply to Dad")).is_some(), "the chats are back after the call")?;
    Ok(())
}

/// A call that stays when the window is minimized, and files that are handed
/// over at the edge of the screen.
fn fourteenth(s: &mut Shots<Pools>) -> Result<(), String> {
    use crate::app::hand::Step;
    use glass_kit::prelude::HostCommand;
    let minimized = |s: &mut Shots<Pools>| s.ctx().host_commands.iter().any(|c| matches!(c, HostCommand::Minimize));
    // ----- the call -----
    s.press_on("Maya")?;
    s.rest();
    s.press_on("Call Maya")?;
    later(s, 4.0);
    s.press_on("Minimize")?;
    s.film_with("the window pours up into the call", 16, 2)?;
    s.point(40.0, 500.0);
    later(s, 3.4);
    expect(!minimized(s) && s.app().side.up == Some(false), "only the call is left")?;
    expect(s.find("Show the call").is_some() && s.find("Message Maya").is_none(), "nothing else is there")?;
    s.save("only the notch at the top of the screen")?;
    let at = s.find("Show the call").ok_or("no notch")?.center();
    s.point(at.x, at.y);
    later(s, 0.8);
    s.save("the call comes out of it")?;
    s.press_on("Make the call large")?;
    s.film_with("the window comes back", 16, 2)?;
    later(s, 1.0);
    expect(!s.shell().side_there() && s.app().shown.open == [0], "the chat is still open")?;
    s.save("the window is back")?;
    s.press_on("Minimize")?;
    later(s, 1.5);
    // Its button in the taskbar.
    s.ctx().put_down = true;
    later(s, 1.5);
    expect(!s.shell().side_there(), "the taskbar brings it back")?;
    s.press_on("Minimize")?;
    later(s, 1.0);
    s.point(at.x, at.y);
    later(s, 0.8);
    s.press_on("Hang up")?;
    later(s, 4.0);
    expect(minimized(s) && !s.shell().side_there(), "without a call it is minimized")?;
    s.ctx().host_commands.clear();
    later(s, 1.0);
    s.save("no call any more")?;
    s.press_on("Minimize")?;
    expect(minimized(s), "without a call it goes at once")?;
    s.ctx().host_commands.clear();

    // ----- files -----
    let dir = std::env::temp_dir().join(format!("wa-glass hand {}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (pdf, photo) = (dir.join("Route map.pdf"), dir.join("Summit.png"));
    std::fs::write(&pdf, glass_kit::shots::A_PDF).map_err(|e| e.to_string())?;
    let mut p = glass_kit::image::RgbImage::new(400, 300);
    p.enumerate_pixels_mut().for_each(|(x, y, c)| c.0 = [(90 + x / 4) as u8, (120 + y / 3) as u8, 190]);
    p.save(&photo).map_err(|e| e.to_string())?;
    let sent = |s: &mut Shots<Pools>, k: usize| s.app().chats[k].messages.len();
    let drop = |s: &mut Shots<Pools>, at: Vec2, file: &std::path::Path| {
        s.with(|a, ctx, shell| {
            ctx.files_over = Some(at);
            glass_kit::shell::GlassApp::dropped(a, ctx, shell, file);
            ctx.files_over = None;
            ctx.request_repaint();
        });
    };
    s.press_on("Move to the side of the screen")?;
    later(s, 1.2);
    s.app().close(0);
    later(s, 0.8);
    let edge = s.find("Open WA Glass").ok_or("no drop")?.center();
    s.ctx().files_over = Some(edge);
    s.film_with("a file over the drop", 16, 3)?;
    later(s, 0.6);
    expect(s.app().hand.step == Step::Choose, "the people come out")?;
    s.save("who to send to")?;
    // It leaves again without being let go.
    s.ctx().files_over = None;
    later(s, 1.8);
    expect(!s.app().hand.on(), "they go in again")?;
    // Let go on somebody: that only chooses them.
    let before = sent(s, 0);
    s.ctx().files_over = Some(edge);
    later(s, 1.2);
    let maya = s.find("Send to Maya").ok_or("no Maya")?.center();
    s.ctx().files_over = Some(maya);
    later(s, 0.4);
    s.save("the file over Maya")?;
    drop(s, maya, &pdf);
    s.film_with("the pool grows out of the edge", 16, 2)?;
    later(s, 1.4);
    expect(s.app().hand.step == Step::Pool && sent(s, 0) == before, "nothing is sent before Send is clicked")?;
    expect(s.app().parcel.items[0].page.is_some(), "the first page is shown")?;
    s.save("the pool with a file")?;
    // Somebody else, or several.
    s.press_on("Change who to send to: Maya")?;
    later(s, 1.0);
    expect(s.app().pick.ticked.len() == 1, "Maya is ticked")?;
    s.save("changing who to send to")?;
    s.press_on("Noor")?;
    later(s, 0.6);
    s.save("two are ticked")?;
    s.press_on("Done")?;
    later(s, 1.2);
    s.text("For Saturday");
    drop(s, edge, &photo);
    later(s, 1.4);
    expect(s.app().parcel.items.len() == 2 && s.app().hand.to.len() == 2, "two files for two people")?;
    s.save("two files for two people")?;
    // The one it was meant for at first can go, too.
    s.press_on("Change who to send to: Maya")?;
    later(s, 1.0);
    s.press_on("Maya")?;
    later(s, 0.5);
    s.press_on("Close")?;
    later(s, 1.2);
    let noor = s.app().chats.iter().position(|c| c.name == "Noor").ok_or("no Noor")?;
    expect(s.app().hand.to == [noor] && s.app().hand.step == Step::Pool, "only Noor is left")?;
    s.press_on("Change who to send to: Noor")?;
    later(s, 1.0);
    s.press_on("Noor")?;
    later(s, 0.5);
    s.press_on("Close")?;
    later(s, 1.2);
    expect(s.app().hand.step == Step::Choose && s.app().parcel.items.len() == 2, "without anybody it asks again")?;
    s.save("asked again")?;
    s.press_on("Search all chats")?;
    later(s, 1.0);
    s.save("the list of everybody")?;
    s.press_on("Maya")?;
    later(s, 0.3);
    s.press_on("Noor")?;
    later(s, 0.5);
    s.press_on("Done")?;
    later(s, 1.0);
    let before = (sent(s, 0), sent(s, noor));
    s.press_on("Send to 2 chats")?;
    s.film_with("it goes", 12, 2)?;
    later(s, 0.5);
    expect((sent(s, 0), sent(s, noor)) == (before.0 + 2, before.1 + 2), "both got both")?;
    expect(s.app().chats[noor].messages.iter().any(|m| m.m.text == "For Saturday"), "with the words")?;
    s.save("it is being sent")?;
    later(s, 3.0);
    s.save("the drop is back")?;
    // Taken back.
    drop(s, edge, &pdf);
    later(s, 1.0);
    s.press_on("Send to Maya")?;
    later(s, 1.0);
    let before = sent(s, 0);
    s.press_on("Cancel")?;
    later(s, 1.5);
    expect(sent(s, 0) == before && !s.app().hand.on(), "Cancel sends nothing")?;
    // At the left edge everything is the other way around.
    s.app().side.right = false;
    s.app().close(0);
    later(s, 1.2);
    let edge = s.find("Open WA Glass").ok_or("no drop")?.center();
    drop(s, edge, &photo);
    later(s, 1.2);
    s.save("who to send to at the left")?;
    s.press_on("Send to Maya")?;
    later(s, 1.4);
    s.save("the pool at the left")?;
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

/// The mouse goes onto this and stays there.
fn point_on(s: &mut Shots<Pools>, name: &str) -> Result<Vec2, String> {
    let c = s.find(name).ok_or(format!("no {name}"))?.center();
    s.point(c.x, c.y);
    Ok(c)
}

/// The page with the calls: a pool at the right, everybody at the left.
fn calls(s: &mut Shots<Pools>) -> Result<(), String> {
    s.press_on("Maya")?;
    s.rest();
    s.press_on("Calls")?;
    s.film_with("the calls come", 14, 2)?;
    s.rest();
    s.save("the calls")?;
    expect(s.app().flow.wide.iter().all(|w| *w == 0.0), "everybody is a drop")?;
    let at = s.app().flow.blobs[0].head();
    s.point(at.x, at.y);
    s.film_with("two buttons grow out of a drop", 14, 1)?;
    s.rest();
    s.save("whom to call")?;
    // On the way to a button they stay.
    let to = point_on(s, "Call Maya")?;
    s.rest();
    s.save("on the way to a button")?;
    expect(s.find("Video call Maya").is_some(), "they are still there")?;
    let at = s.app().flow.blobs[2].head();
    s.point(at.x, at.y);
    s.rest();
    s.save("somebody you missed")?;
    let top = s.shell().body.min.y + 4.0;
    s.point(to.x, top);
    s.rest();
    expect(s.app().calls_out() == 0, "they are gone again")?;
    // Somebody who is searched for can be called the same way.
    s.ctrl('f');
    s.rest();
    s.text("no");
    s.rest();
    let k = s.app().chats.iter().position(|c| c.row.id == "Noor").ok_or("no Noor")?;
    let at = s.app().flow.blobs[k].head();
    s.point(at.x, at.y);
    s.rest();
    s.save("searched to call")?;
    expect(s.find("Call Noor").is_some() && !s.app().list.on(), "found, without a list of messages")?;
    s.key(Key::Escape);
    s.rest();
    expect(s.app().calls_on(), "only the search is closed")?;
    s.press_on("New call")?;
    s.rest();
    s.save("a new call")?;
    s.press_on("Back")?;
    s.rest();
    s.press_on("Create a call link")?;
    s.rest();
    s.save("a call link")?;
    // Then the chat that was open is back.
    s.key(Key::Escape);
    s.film_with("the calls go", 12, 2)?;
    s.rest();
    expect(!s.app().calls_on() && s.app().flow.wide[0] > 0.0, "the chat is back")?;
    s.press_on("Calls")?;
    s.rest();
    let at = s.app().flow.blobs[2].head();
    s.point(at.x, at.y);
    s.rest();
    s.press_on("Call Dad")?;
    s.rest();
    s.save("a call from a drop")?;
    expect(s.app().line.on(), "it rings")?;
    Ok(())
}

pub fn script(s: &mut Shots<Pools>) -> Result<(), String> {
    // Every part starts fresh, `shots.ps1` runs them all at the same time.
    match std::env::var("SHOTS_ONLY").as_deref() {
        Ok("second") => return second(s),
        Ok("side") => return side(s),
        Ok("notch") => return notch(s),
        Ok("third") => return third(s),
        Ok("fourth") => return fourth(s),
        Ok("fifth") => return fifth(s),
        Ok("sixth") => return sixth(s),
        Ok("seventh") => return seventh(s),
        Ok("eighth") => return eighth(s),
        Ok("ninth") => return ninth(s),
        Ok("tenth") => return tenth(s),
        Ok("eleventh") => return eleventh(s),
        Ok("twelfth") => return twelfth(s),
        Ok("sounds") => {
            s.with(|a, _, _| a.pond_open(Some(crate::app::pond::Place::Tell)));
            s.rest();
            return sound_settings(s);
        }
        Ok("thirteenth") => return thirteenth(s),
        Ok("fourteenth") => return fourteenth(s),
        Ok("calls") => return calls(s),
        _ => {}
    }
    // In a small window two chats fit, not three.
    let small = s.shell().body.width() < 980.0;
    s.save("drops")?;

    s.press_on("Maya")?;
    s.film("a drop opens")?;
    s.save("one chat")?;
    expect(s.app().shown.open == [0], "Maya is open")?;
    if std::env::var("SHOTS_ONLY").as_deref() == Ok("smoke") {
        return Ok(());
    }

    s.press_on("Sunday climbers")?;
    s.film("a second one")?;
    s.save("two chats")?;
    s.press_on("Dad")?;
    s.film("a third one")?;
    s.save("three chats")?;
    expect(s.app().shown.open == if small { vec![1, 2] } else { vec![0, 1, 2] }, "as many as fit are open")?;
    if small {
        s.click_on("Maya")?;
        s.click_on("Reply to Dad")?;
    }

    // Writing in the one that is being used, and in another one.
    s.click_on("Reply to Maya")?;
    s.text("On my way");
    s.press_on("Send")?;
    s.film_with("a message is sent", 12, 2)?;
    s.rest();
    s.save("sent")?;
    expect(s.app().chats[0].messages.last().is_some_and(|m| m.text == "On my way"), "the message is there")?;
    expect(s.app().chats[0].row.draft.is_empty(), "the field is empty")?;

    // How far it has come: the word below it changes.
    let ids: Vec<String> = s.app().chats[0].messages.last().map(|m| m.id.clone()).into_iter().collect();
    s.with(|a, _, _| a.set_status(0, &ids, Status::Delivered));
    s.film_with("sent becomes delivered", 8, 2)?;
    s.with(|a, _, _| a.set_status(0, &ids, Status::Read));
    s.film_with("delivered becomes read", 8, 2)?;
    s.rest();

    // Somebody types, and the dots become the message.
    s.app().starts_typing(0);
    for _ in 0..40 {
        s.step(&[]);
    }
    s.save("someone types")?;
    s.film_with("the beads part and join", 12, 12)?;
    s.with(|a, ctx, _| a.receive(ctx, 0, "Perfect, thank you"));
    s.film_with("the dots become a message", 12, 2)?;
    s.rest();
    s.with(|a, ctx, _| a.receive(ctx, 0, "And bring the big thermos"));
    s.film_with("a message without dots", 8, 2)?;
    s.rest();

    // Answering one of them.
    s.press_on("Perfect, thank you")?;
    s.film_with("answering", 12, 2)?;
    s.rest();
    s.text("Always");
    s.save("answer written")?;
    s.press_on("Send")?;
    s.film_with("the answer is sent", 12, 2)?;
    s.rest();
    s.save("answer sent")?;
    expect(s.app().chats[0].messages.last().is_some_and(|m| m.quote.as_ref().is_some_and(|q| q.text == "Perfect, thank you")), "it says what it answers")?;
    s.click_on("And bring the big thermos")?;
    s.click_on("Cancel reply")?;
    s.key(Key::Escape);

    // Several lines, and an emoji.
    s.click_on("Message Maya")?;
    s.text("The boat, the ropes, two blankets, the lamp and the good knife are in the car already.");
    s.save("a long text")?;
    s.click_on("Emoji")?;
    s.save("emoji")?;
    s.click_on("🎉")?;
    s.key(Key::Escape);
    expect(s.app().chats[0].row.draft.ends_with("🎉"), "the emoji is in the text")?;
    s.press_on("Send")?;
    s.film_with("a long text is sent", 12, 2)?;
    s.rest();
    // Reactions: a new one, another one, two of somebody else, and none.
    let m = s.app().chats[0].messages.last().map(|m| m.m.clone()).ok_or("no message")?;
    let at = s.find("And bring the big thermos").ok_or("no thermos")?.center();
    s.point(at.x, at.y);
    s.rest();
    s.save("the smile beside a message")?;
    s.press_on("React to And bring")?;
    s.film_with("the strip opens", 12, 2)?;
    let at = s.find("React ❤️").ok_or("no heart")?.center();
    s.point(at.x, at.y);
    s.rest();
    s.save("the strip")?;
    s.press_on("React ❤️")?;
    s.film_with("a reaction lands", 16, 2)?;
    s.save("reacted")?;
    let count = |s: &mut Shots<Pools>| s.app().chats[0].messages.iter().find(|m| m.text.contains("thermos")).map_or(0, |m| m.reactions.len());
    expect(count(s) == 1, "there is one reaction")?;
    s.press_on("Reactions ❤️")?;
    s.rest();
    s.press_on("React 😂")?;
    s.film_with("another reaction", 12, 2)?;
    s.click_on("Reactions 😂")?;
    s.press_on("React 😂")?;
    s.film_with("the reaction is taken back", 12, 2)?;
    expect(count(s) == 0, "it is gone")?;
    let some = |who: &[(&str, &str)]| -> Vec<Reaction> { who.iter().enumerate().map(|(n, (w, e))| Reaction { who: (*w).into(), emoji: (*e).into(), time: n as i64, count: 0 }).collect() };
    s.with(|a, ctx, _| {
        a.set_reactions(&m.chat, &m.id, some(&[("Maya", "😂")]), true);
        ctx.request_repaint();
    });
    s.film_with("someone reacts", 8, 2)?;
    s.with(|a, ctx, _| {
        a.set_reactions(&m.chat, &m.id, some(&[("Maya", "😂"), ("Dad", "👍"), ("June", "👍")]), true);
        ctx.request_repaint();
    });
    s.rest();
    s.save("several reactions")?;
    // The menu of a message.
    s.right_click_on("And bring the big thermos")?;
    s.save("menu of a message")?;
    s.press_on("Forward")?;
    s.film_with("forward", 12, 2)?;
    s.save("forward to")?;
    s.text("noo");
    s.rest();
    s.key(Key::Enter);
    s.rest();
    s.save("Noor is ticked")?;
    s.press_on("Forward to one chat")?;
    s.rest();
    s.save("forwarded")?;
    expect(s.app().chats[3].messages.last().is_some_and(|m| m.forwarded && m.own), "Noor has it")?;
    s.press_on("Close Noor")?;
    if s.find("Message Maya").is_none() {
        let there = s.find("Reply to Maya").is_some();
        s.click_on(if there { "Reply to Maya" } else { "Maya" })?;
    }

    // The photo comes out of the chat and goes back.
    let maya = s.find("Message Maya").ok_or("no field")?.center();
    s.scroll(maya.x, maya.y - 160.0, -20000.0);
    s.save("scrolled up")?;
    s.press_on("Photo: Fog")?;
    s.film("photo lifts")?;
    s.save("photo")?;
    s.press_on("Full screen")?;
    s.film("photo gets big")?;
    s.save("photo full screen")?;
    s.key(Key::Escape);
    expect(!s.app().big && s.app().photo.is_some(), "Escape makes it small first")?;
    s.press_on("Close photo")?;
    s.film("photo goes back")?;
    expect(s.app().photo.is_none(), "the photo is closed")?;

    // Opened again while it is still on its way back: it stays in front.
    s.press_on("Photo: Fog")?;
    s.rest();
    s.press_on("Close photo")?;
    for _ in 0..12 {
        s.step(&[]);
    }
    s.press_on("Photo: Fog")?;
    s.film("photo opened again quickly")?;
    s.save("photo in front")?;
    expect(s.app().photo.is_some(), "the photo is open again")?;
    s.click_on("Close photo")?;

    s.press_on("Full screen: Maya")?;
    s.film("full screen")?;
    s.save("full screen")?;
    s.click_on("Dad")?;
    expect(s.app().shown.full == Some(2), "another one takes the whole window")?;
    s.press_on("Exit full screen")?;
    s.film("back from full screen")?;
    expect(s.app().shown.full.is_none() && [0, 2].iter().all(|k| s.app().shown.open.contains(k)), "the others are back")?;

    s.press_on("Close Dad")?;
    s.film_with("a chat closes", 12, 2)?;
    s.save("after closing")?;

    // A drop dragged into the middle opens, a head dragged down closes.
    let to = s.shell().body.center();
    s.drag_on("Noor", to)?;
    expect(s.app().shown.open.contains(&3), "a dragged drop opens")?;
    let head = s.find("Noor").ok_or("no Noor")?.center();
    let low = vec2(head.x, s.shell().body.max.y - 40.0);
    s.hold(head, low);
    s.save("dragging a head down")?;
    s.let_go();
    s.rest();
    expect(!s.app().shown.open.contains(&3), "a head dragged down closes")?;

    s.click_on("Chats")?;
    s.save("drops again")?;

    // Something new in a closed chat: it swells, lights up and comes forward.
    s.point(40.0, 300.0);
    s.app().starts_typing(4);
    for _ in 0..25 {
        s.step(&[]);
    }
    s.save("a drop breathes")?;
    s.with(|a, ctx, _| a.receive(ctx, 4, "The doors open at six"));
    s.film_with("a drop swells and comes forward", 16, 6)?;
    s.rest();
    s.save("in front")?;
    // It waits while the mouse is near a drop.
    let at = s.find("Dad").ok_or("no Dad")?.center();
    s.point(at.x, at.y);
    s.with(|a, ctx, _| a.receive(ctx, 8, "Found your scarf in the hall"));
    s.wait(1.0);
    s.rest();
    expect(s.find("Dad").is_some_and(|r| (r.center() - at).length() < 1.0), "nothing moves below the mouse")?;
    s.point(40.0, 300.0);
    s.rest();
    s.save("two came forward")?;

    s.press_on("Search")?;
    s.film_with("the search field opens", 8, 2)?;
    s.rest();
    s.text("m");
    s.save("found some")?;
    s.text("a");
    s.film("found less")?;
    s.save("found")?;
    s.text("xx");
    s.save("found nobody")?;
    s.press_on("Close search")?;
    s.film_with("the search closes", 12, 2)?;
    s.rest();
    s.click_on("Search")?;
    s.text("0151 0000-001");
    s.rest();
    let dad: Vec<bool> = s.app().chats.iter().map(|c| c.name == "Dad").collect();
    expect(s.app().found() == Some(dad), "a number finds whom it belongs to")?;
    s.save("found by number")?;
    s.press_on("Close search")?;
    s.rest();
    s.click_on("Search")?;
    s.text("tomas");
    s.key(Key::Enter);
    expect(s.app().shown.open == [5] && !s.app().find.on, "Enter opens who was found")?;
    s.click_on("Search")?;
    s.text("l");
    s.save("searching beside a chat")?;
    s.click_on("Close search")?;
    s.click_on("Chats")?;

    // Closing: the glass goes into its drop at once, the others follow.
    s.click_on("Oskar")?;
    s.press_on("Close Oskar")?;
    s.film_with("the only chat closes", 12, 2)?;
    s.rest();
    s.click_on("Leila")?;
    s.press_on("Full screen: Leila")?;
    s.rest();
    s.press_on("Close Leila")?;
    s.film_with("a full chat closes", 12, 2)?;
    s.rest();
    // Opened again before it is closed.
    s.click_on("Maya")?;
    s.press_on("Close Maya")?;
    for _ in 0..5 {
        s.step(&[]);
    }
    s.with(|a, ctx, shell| a.open(ctx, shell, 0));
    s.film_with("opened again while it closes", 12, 2)?;
    s.click_on("Chats")?;
    // The made-up people answer, and write by themselves.
    s.app().alive = true;
    s.click_on("Oskar")?;
    let before = s.app().chats.iter().map(|c| c.messages.len()).sum::<usize>();
    s.click_on("Message Oskar")?;
    s.text("Are you there?");
    s.press_on("Send")?;
    for _ in 0..60 * 14 {
        s.step(&[]);
    }
    let chats = &s.app().chats;
    let (after, last) = (chats.iter().map(|c| c.messages.len()).sum::<usize>(), chats[12].messages.last().map(|m| m.sender.clone()));
    expect(last.as_deref() == Some("Oskar"), "Oskar answered")?;
    expect(after >= before + 3, "someone else wrote too")?;
    s.save("people wrote by themselves")?;
    s.app().alive = false;
    for _ in 0..60 * 3 {
        s.step(&[]);
    }
    s.key(Key::Escape);
    s.click_on("Chats")?;

    // Replying privately to somebody in a group.
    s.click_on("Sunday climbers")?;
    s.right_click_on("First time on lead")?;
    s.save("menu in a group")?;
    s.click_on("Reply privately")?;
    s.text("You will be great");
    s.save("replying privately")?;
    s.press_on("Send")?;
    s.rest();
    expect(s.app().chats[8].messages.last().is_some_and(|m| m.quote.is_some()), "Ines has the answer")?;
    s.click_on("Chats")?;

    // Somebody without a place of their own.
    s.press_on("New chat")?;
    s.film_with("the new chat panel", 12, 2)?;
    s.save("new chat")?;
    s.text("mir");
    s.save("new chat, found")?;
    s.press_on("Mirela")?;
    s.film_with("out of the panel", 12, 2)?;
    s.save("a hidden chat opened")?;
    expect(s.app().shown.open == [13], "Mirela is open")?;
    s.press_on("Close Mirela")?;
    s.save("and has a place")?;
    // Somebody you never wrote to.
    s.click_on("New chat")?;
    s.text("yuki");
    s.click_on("Yuki")?;
    s.text("Hello");
    s.press_on("Send")?;
    s.save("a new chat")?;
    s.click_on("Chats")?;

    // All kinds of messages.
    s.with(|a, ctx, _| {
        let k = a.chat_or_new("Dad");
        for (n, (kind, detail)) in [
            (Kind::Photo, ""), (Kind::Voice, ""), (Kind::File, "Tickets for the ferry and the train.pdf"), (Kind::Sticker, ""), (Kind::Place, ""),
            (Kind::Once, ""), (Kind::Deleted, ""), (Kind::Other, ""),
        ].into_iter().enumerate() {
            let text = if n == 0 { "The roof again" } else { "" };
            let m = Message { kind, detail: detail.into(), ..people::message(&a.chats[k], "Dad", text, 900 + n) };
            a.came(ctx, m);
        }
        let failed = Message { own: true, sender: people::ME.into(), status: Status::Failed, ..people::message(&a.chats[k], "Dad", "*Look* at `this`: example.com", 950) };
        a.came(ctx, failed);
    });
    s.click_on("Dad")?;
    s.save("all kinds of messages")?;
    s.click_on("Chats")?;

    // The other account.
    s.click_on("Accounts")?;
    s.save("accounts")?;
    s.press_on("Workshop, Connected")?;
    s.film_with("the account changes", 24, 3)?;
    s.save("the other account")?;
    expect(s.app().chats[0].name == "Rosa", "other people are here")?;
    s.click_on("Accounts")?;
    s.click_on("Alex Winter, Connected")?;
    for _ in 0..90 {
        s.step(&[]);
    }
    s.rest();
    expect(s.app().chats[0].name == "Maya", "the first ones are back")?;

    // Linking, as it looks inside the window.
    s.with(|a, ctx, shell| {
        a.office.all[0].info.login = Login::Qr("2@made-up,made-up,made-up,made-up".repeat(4));
        a.login.panel.open(Rect::from_center_size(shell.body.center(), Vec2::splat(44.0)));
        ctx.request_repaint();
    });
    s.rest();
    s.save("linking")?;
    // With only one account Escape does not close it, being linked does.
    let other = s.app().office.all.pop();
    s.key(Key::Escape);
    s.rest();
    expect(s.app().login.panel.on, "there is nothing to go back to")?;
    s.with(|a, ctx, _| {
        a.office.all[0].info.login = Login::Online;
        a.login.panel.close();
        ctx.request_repaint();
    });
    s.rest();
    expect(!s.app().login.panel.there(), "the page is gone once it is linked")?;
    s.app().office.all.extend(other);
    s.with(|a, _, _| a.office.all[0].info.login = Login::Offline);
    s.rest();
    s.save("no connection")?;
    s.with(|a, _, _| a.office.all[0].info.login = Login::Online);

    s.click_on("Settings")?;
    s.save("settings")?;
    s.click_on("What this PC keeps")?;
    s.press_on("Videos")?;
    s.film_with("a switch is turned on", 12, 2)?;
    s.rest();
    s.press_on("Videos")?;
    s.film_with("a switch is turned off", 12, 2)?;
    s.rest();
    s.click_on("Settings")?;

    // A chat with hundreds of messages scrolled far up.
    s.with(|a, _, _| people::fill(&mut a.chats[0], 600));
    s.click_on("Maya")?;
    s.save("long chat")?;
    s.click_on("Dad")?;
    s.save("two chats again")?;
    s.click_on("Reply to Maya")?;
    let at = s.find("Message Maya").ok_or("no field")?.center();
    s.scroll(at.x, at.y - 120.0, -6000.0);
    s.save("long chat scrolled up")?;
    s.scroll(at.x, at.y - 120.0, -90000.0);
    s.save("long chat at its start")?;
    Ok(())
}
