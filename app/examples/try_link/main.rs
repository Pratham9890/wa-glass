//! Only for checking `src/link.rs` by itself: `cargo test --release --example try_link`
#![allow(dead_code)]
#[path = "../../src/link.rs"]
mod link;
#[path = "../../src/model.rs"]
mod model;
#[path = "../../src/store.rs"]
mod store;

/// `try_link live 40` connects the first account of this PC for 40 seconds and
/// prints what happens, only as counts: no names, numbers or messages. With
/// `self` behind it, it also writes one message to its own chat.
fn main() {
    use model::{Ask, Message, News, Status};
    use std::sync::{Arc, Mutex, mpsc::channel};
    use std::time::{Duration, Instant};
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("live") {
        return;
    }
    let long = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(40);
    let all = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("WA Glass").join("accounts");
    let folder = std::fs::read_dir(all).unwrap().flatten().find(|e| e.path().join("session.db").exists()).expect("an account").path();
    let store = store::Store::open(&folder).expect("a database");
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let start = Instant::now();
    let link = link::Link::start(&folder, store.clone(), Arc::new(move |n| tx.lock().unwrap().send(n).is_ok()));
    let (mut counts, mut me, mut sent, mut mine) = (std::collections::BTreeMap::<&str, u32>::new(), String::new(), false, String::new());
    while start.elapsed() < Duration::from_secs(long) {
        let Ok(news) = rx.recv_timeout(Duration::from_millis(500)) else { continue };
        let at = start.elapsed().as_secs_f32();
        let name = match &news {
            News::Login(l) => {
                let word = format!("{l:?}");
                println!("{at:5.1} s login {}", word.split('(').next().unwrap_or(""));
                if let model::Login::Failed(why) = l {
                    println!("        {why}");
                }
                if *l == model::Login::Online && !sent && args.iter().any(|a| a == "self") && !me.is_empty() {
                    sent = true;
                    mine = link::new_id();
                    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
                    let message = Message { id: mine.clone(), chat: me.clone(), sender: me.clone(), own: true, time, text: "Test from *WA Glass*".into(), ..Default::default() };
                    link.ask(Ask::Send { message, answers: None });
                    println!("{at:5.1} s a message to the own chat");
                }
                "login"
            }
            News::Me { id, .. } => {
                me = id.clone();
                "me"
            }
            News::Everything => "everything",
            News::Message(_) => "message",
            News::Status { ids, status, .. } => {
                if ids.contains(&mine) {
                    println!("{at:5.1} s it is {status:?}");
                }
                "status"
            }
            News::Typing { .. } => "typing",
            News::Here { .. } => "here",
            News::Read { .. } => "read",
            News::Older { .. } => "older",
            News::Person(_) => "person",
            News::Chat(_) => "chat",
            News::Lookup { .. } => "lookup",
            News::Reactions { .. } => "reactions",
            News::Part { .. } => "part",
            News::File { file, .. } => {
                if let Err(why) = file {
                    println!("{at:5.1} s a file failed: {why}");
                }
                "file"
            }
            News::Gone { .. } => "gone",
            News::Ringing { on, .. } => {
                if !on {
                    println!("{at:5.1} s a call was not taken");
                }
                "ringing"
            }
            News::Blocked { .. } => "blocked",
            News::Problem(why) => {
                println!("{at:5.1} s problem: {why}");
                "problem"
            }
            // Counted by name only, what is in it is nobody's business here.
            _ => "something else",
        };
        *counts.entry(name).or_default() += 1;
    }
    println!("news: {counts:?}");
    let chats = store.chats().unwrap();
    println!("chats {}, with messages {}, groups {}, archived {}", chats.len(), chats.iter().filter(|c| c.last > 0).count(), chats.iter().filter(|c| c.group).count(), chats.iter().filter(|c| c.archived).count());
    let people = store.people().unwrap();
    println!("people {}, with a name {}, with a picture {}", people.len(), people.iter().filter(|p| !p.name.is_empty() || !p.push.is_empty()).count(), people.iter().filter(|p| p.face.is_some()).count());
    let count: usize = chats.iter().map(|c| store.messages(&c.id, None, 100_000).map_or(0, |m| m.len())).sum();
    println!("messages {count}, own ones waiting {}", store.waiting().unwrap().len());
    let _ = Status::Read;
    link.ask(Ask::Stop);
    std::thread::sleep(Duration::from_secs(2));
}
