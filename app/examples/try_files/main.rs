//! Sends files with the first account of this PC and fetches them again:
//! `try_files <file with the number, only digits> <folder with files>`.
//! Prints only what happened, never a number, a name or a message.
#![allow(dead_code)]
#[path = "../../src/link.rs"]
mod link;
#[path = "../../src/model.rs"]
mod model;
#[path = "../../src/store.rs"]
mod store;

use model::{Ask, Kind, Login, Lookup, Message, More, News, Status};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc::channel};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, number, files] = &args[..] else { return };
    let number: String = std::fs::read_to_string(number).unwrap().trim().into();
    film(&std::path::Path::new(files).join("3 test video.mp4")).expect("a film");
    let mut files: Vec<_> = std::fs::read_dir(files).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    let all = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("WA Glass").join("accounts");
    let folder = std::fs::read_dir(all).unwrap().flatten().find(|e| e.path().join("session.db").exists()).expect("an account").path();
    let store = store::Store::open(&folder).expect("a database");
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let link = link::Link::start(&folder, store.clone(), Arc::new(move |n| tx.lock().unwrap().send(n).is_ok()));
    let start = Instant::now();
    let (mut me, mut asked, mut to) = (String::new(), false, String::new());
    // What each message is, how far it got, how often its progress was told.
    let mut sent: HashMap<String, (String, std::path::PathBuf, Status, u32, Vec<f32>)> = HashMap::new();
    let (mut fetched, mut done) = (false, 0);
    while start.elapsed() < Duration::from_secs(100) {
        let news = rx.recv_timeout(Duration::from_millis(300));
        let at = start.elapsed().as_secs_f32();
        match news {
            Ok(News::Login(l)) => {
                let word = format!("{l:?}");
                println!("{at:5.1} s login {}", word.split('(').next().unwrap_or(""));
                if matches!(l, Login::Online) && !asked {
                    asked = true;
                    link.ask(Ask::Lookup(number.clone()));
                }
            }
            Ok(News::Me { id, .. }) => me = id,
            Ok(News::Problem(why)) => println!("{at:5.1} s problem: {why}"),
            Ok(News::Lookup { found, .. }) => match found {
                Lookup::Found(id) if to.is_empty() => {
                    println!("{at:5.1} s the number has an account");
                    to = id;
                    let mut n = 0;
                    let mut message = |text: &str, kind: Kind, more: More| {
                        n += 1;
                        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 + n;
                        Message { id: link::new_id(), chat: to.clone(), sender: me.clone(), own: true, time, text: text.into(), kind, more, ..Default::default() }
                    };
                    let m = message("Test from WA Glass: a text, then some files", Kind::Text, More::None);
                    sent.insert(m.id.clone(), ("text".into(), Default::default(), Status::Waiting, 0, Vec::new()));
                    link.ask(Ask::Send { message: m, answers: None });
                    for f in &files {
                        let end = f.extension().unwrap_or_default().to_string_lossy().to_string();
                        let (kind, more) = match end.as_str() {
                            "png" | "jpg" => (Kind::Photo, More::None),
                            "mp4" => (Kind::Video, More::Video { round: false, gif: false }),
                            _ => (Kind::File, More::None),
                        };
                        let mut m = message("", kind, more);
                        if kind == Kind::Video {
                            m.detail = "0:02".into();
                            m.media = Some(model::Media { width: 640, height: 360, ..Default::default() });
                        }
                        let name = f.file_name().unwrap().to_string_lossy().to_string();
                        sent.insert(m.id.clone(), (name, f.clone(), Status::Waiting, 0, Vec::new()));
                        link.ask(Ask::SendFile { message: m, path: f.clone(), answers: None, album: None, once: false });
                    }
                }
                Lookup::Found(_) => {}
                other => {
                    println!("{at:5.1} s lookup: {other:?}");
                    break;
                }
            },
            Ok(News::Part { id, part, .. }) => {
                if let Some(s) = sent.get_mut(&id) {
                    s.3 += 1;
                    s.4.push(part);
                }
            }
            Ok(News::Status { ids, status, .. }) => {
                for id in ids {
                    if let Some(s) = sent.get_mut(&id) {
                        s.2 = status;
                        println!("{at:5.1} s {} is {status:?}, progress told {} times", s.0, s.3);
                    }
                }
            }
            Ok(News::File { id, file, .. }) => {
                if let Some(s) = sent.get_mut(&id) {
                    done += 1;
                    match file {
                        Ok(f) => println!("{at:5.1} s {} came back, {}, progress {:?}", s.0, if std::fs::read(f).ok() == std::fs::read(&s.1).ok() { "the same byte for byte" } else { "BUT DIFFERENT" }, s.4.iter().map(|p| (p * 100.0) as u32).collect::<Vec<_>>()),
                        Err(why) => println!("{at:5.1} s {} did not come back: {why}", s.0),
                    }
                }
            }
            _ => {}
        }
        // Once everything is up there, the copies made here go away and are
        // fetched from WhatsApp.
        if !fetched && !sent.is_empty() && sent.values().all(|s| s.2 != Status::Waiting) {
            fetched = true;
            for (id, s) in &mut sent {
                if s.0 == "text" || s.2 == Status::Failed {
                    continue;
                }
                s.4.clear();
                if let Some(f) = store.message(&to, id).ok().flatten().and_then(|m| m.media).and_then(|m| m.file) {
                    std::fs::remove_file(f).expect("the copy of this test");
                }
                link.ask(Ask::Fetch { chat: to.clone(), id: id.clone() });
            }
        }
        if fetched && done == sent.values().filter(|s| s.0 != "text" && s.2 != Status::Failed).count() {
            // A moment for "delivered".
            std::thread::sleep(Duration::from_secs(3));
            done = usize::MAX;
        } else if done == usize::MAX && news_is_quiet(at, &sent) {
            break;
        }
    }
    println!("at the end: {:?}", sent.values().map(|s| (&s.0, s.2)).collect::<Vec<_>>());
    link.ask(Ask::Stop);
    std::thread::sleep(Duration::from_secs(2));
}

fn news_is_quiet(at: f32, sent: &HashMap<String, (String, std::path::PathBuf, Status, u32, Vec<f32>)>) -> bool {
    at > 60.0 || sent.values().all(|s| matches!(s.2, Status::Delivered | Status::Read))
}

/// Two seconds of a light that moves.
fn film(file: &std::path::Path) -> Result<(), String> {
    let (w, h) = (640u32, 360u32);
    let mut out = glass_kit::film::Writer::new(file, w, h, 1_500_000, Some(48_000))?;
    let mut p = vec![255u8; (w * h * 4) as usize];
    for n in 0..60u32 {
        for (i, c) in p.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as f32 % w as f32, (i as u32 / w) as f32);
            let d = ((x - 80.0 - n as f32 * 8.0).powi(2) + (y - 160.0).powi(2)).sqrt();
            let light = (1.0 - d / 140.0).max(0.0);
            c[..3].copy_from_slice(&[(40.0 + 200.0 * light) as u8, (70.0 + 130.0 * light) as u8, 110]);
        }
        out.picture(&p, n as f64 / 30.0, 1.0 / 30.0)?;
        out.sound(&(0..1600).map(|i| (((n * 1600 + i) as f32 * 0.03).sin() * 3000.0) as i16).collect::<Vec<_>>())?;
    }
    out.end()
}
