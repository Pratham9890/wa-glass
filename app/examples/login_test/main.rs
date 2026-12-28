//! Links one account by QR code, waits for a message with a one-time code, answers it once, and stops.
//! The QR code is shown on a local page. Nothing about people or other messages is printed.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use whatsapp_rust::prelude::*;

const REPLY: &str = "Test from WA Glass";
const LIMIT: Duration = Duration::from_secs(20 * 60);

struct State {
    page: PathBuf,
    code: String,
    connected: AtomicBool,
    answered: AtomicBool,
    chats: AtomicUsize,
    messages: AtomicUsize,
    sent_id: Mutex<Option<String>>,
    done: tokio::sync::Notify,
}

/// Long numbers could be phone numbers, so they never reach the output.
fn hide_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for c in text.chars().chain(std::iter::once('\0')) {
        if c.is_ascii_digit() {
            run.push(c);
            continue;
        }
        out.push_str(if run.len() > 5 { "[number]" } else { &run });
        run.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

fn show(page: &Path, title: &str, text: &str, svg: Option<&str>) {
    let mut html = String::from("<!doctype html><meta charset=utf-8><title>WA Glass login test</title>");
    // Still pages stop refreshing by themselves once the program has ended.
    let _ = write!(
        html,
        "<meta http-equiv=refresh content=2><style>body{{font:18px 'Segoe UI',sans-serif;background:#101418;color:#fff;\
         display:grid;place-items:center;min-height:100vh;margin:0;text-align:center}}.q{{background:#fff;padding:24px;\
         border-radius:20px;display:inline-block}}.q svg{{width:min(62vh,82vw);height:auto;display:block}}p{{color:#c4ccd4}}</style>\
         <main><h1>{title}</h1><p>{text}</p>{}</main>",
        svg.map(|s| format!("<div class=q>{s}</div>")).unwrap_or_default()
    );
    let part = page.with_extension("part");
    if std::fs::write(&part, html).is_ok() {
        let _ = std::fs::rename(&part, page);
    }
}

fn show_waiting(s: &State) {
    let text = format!("From your main phone, send this to the spare number: <b style='color:#fff;font-size:34px'>glass {}</b>", s.code);
    show(&s.page, "Linked. One more step", &text, None);
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::var("LOCALAPPDATA")?).join("WA Glass").join("accounts").join("spare");
    std::fs::create_dir_all(&folder)?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.subsec_nanos();
    let state = Arc::new(State {
        page: folder.join("login.html"),
        code: format!("{:04}", (nanos / 100) % 10_000),
        connected: AtomicBool::new(false),
        answered: AtomicBool::new(false),
        chats: AtomicUsize::new(0),
        messages: AtomicUsize::new(0),
        sent_id: Mutex::new(None),
        done: tokio::sync::Notify::new(),
    });
    show(&state.page, "Connecting to WhatsApp", "The QR code appears here in a moment.", None);

    let (qr, on, off, msg, ev) = (state.clone(), state.clone(), state.clone(), state.clone(), state.clone());
    let store = SqliteStore::open(folder.join("session.db").to_str().ok_or("path")?).await?;
    let bot = Bot::builder()
        .with_backend(store)
        .on_qr_code(move |code, valid| {
            let s = qr.clone();
            async move {
                println!("qr code shown, valid {} s", valid.as_secs());
                match qrcode::QrCode::new(code.as_bytes()) {
                    Ok(q) => {
                        let svg = q.render::<qrcode::render::svg::Color>().quiet_zone(true).build();
                        let svg = svg.find("<svg").map_or(svg.as_str(), |n| &svg[n..]);
                        show(&s.page, "Scan with the spare phone", "WhatsApp, Linked devices, Link a device", Some(svg));
                    }
                    Err(e) => println!("qr drawing failed: {e}"),
                }
            }
        })
        .on_connected(move |_| {
            let s = on.clone();
            async move {
                println!("connected. message to wait for: glass {}", s.code);
                s.connected.store(true, SeqCst);
                if !s.answered.load(SeqCst) {
                    show_waiting(&s);
                }
            }
        })
        .on_logged_out(move |info| {
            let s = off.clone();
            async move {
                println!("logged out: {:?}", info.reason);
                show(&s.page, "Logged out", "WhatsApp ended this session.", None);
                s.done.notify_one();
            }
        })
        .on_message(move |ctx| {
            let s = msg.clone();
            async move {
                let from = &ctx.info.source;
                let chat = from.chat.to_string();
                let direct = chat.ends_with("@s.whatsapp.net") || chat.ends_with("@lid");
                let wanted = format!("glass {}", s.code);
                let fits = ctx.message.text_content().is_some_and(|t| t.trim().eq_ignore_ascii_case(&wanted));
                if from.is_from_me || !direct || !fits || s.answered.swap(true, SeqCst) {
                    return;
                }
                println!("test message received and decrypted");
                match ctx.reply(REPLY).await {
                    Ok(sent) => {
                        println!("reply sent");
                        *s.sent_id.lock().unwrap() = Some(sent.message_id.to_string());
                        show(&s.page, "It works", "Received your message and sent the reply. You can close this page.", None);
                    }
                    Err(e) => {
                        println!("reply failed: {}", hide_numbers(&e.to_string()));
                        show(&s.page, "The reply failed", "Receiving works, sending does not yet.", None);
                        s.done.notify_one();
                    }
                }
            }
        })
        .on_event(move |event, _| {
            let s = ev.clone();
            async move {
                match &*event {
                    Event::HistorySync(h) => {
                        if let Some(data) = h.get() {
                            let chats = s.chats.fetch_add(data.conversations.len(), SeqCst) + data.conversations.len();
                            let more: usize = data.conversations.iter().map(|c| c.messages.len()).sum();
                            let messages = s.messages.fetch_add(more, SeqCst) + more;
                            println!("history: type {}, {chats} chats, {messages} messages so far", h.sync_type());
                        }
                    }
                    Event::PairSuccess(_) => println!("phone accepted the link"),
                    Event::PairError(e) => println!("pairing failed: {}", hide_numbers(&e.error)),
                    Event::PairingQrCodesExhausted(_) => {
                        println!("qr codes ran out, nobody scanned");
                        show(&s.page, "The code ran out", "Ask for a new one in the chat.", None);
                        s.done.notify_one();
                    }
                    Event::TemporaryBan(b) => println!("TEMPORARY BAN: {:?} for {:?}", b.code, b.expire),
                    Event::ConnectFailure(f) => println!("connect failure: {:?}", f.reason),
                    Event::ClientOutdated(_) => println!("whatsapp says this client is too old"),
                    Event::UndecryptableMessage(_) => println!("a message could not be decrypted"),
                    Event::Disconnected(_) => println!("disconnected"),
                    Event::Receipt(r) => {
                        let ours = s.sent_id.lock().unwrap().clone();
                        if ours.is_some_and(|id| r.message_ids.iter().any(|m| m.to_string() == id)) {
                            println!("reply receipt: {:?}", r.r#type);
                            s.done.notify_one();
                        }
                    }
                    _ => {}
                }
            }
        })
        .build()
        .await?;

    let handle = bot.spawn();
    if tokio::time::timeout(LIMIT, state.done.notified()).await.is_err() {
        println!("time is up. connected: {}, answered: {}", state.connected.load(SeqCst), state.answered.load(SeqCst));
        show(&state.page, "Time is up", "The test stopped after 20 minutes.", None);
    }
    // A moment for late history and receipts, then a clean goodbye that keeps the login.
    tokio::time::sleep(Duration::from_secs(8)).await;
    handle.shutdown().await;
    println!("stopped. history total: {} chats, {} messages", state.chats.load(SeqCst), state.messages.load(SeqCst));
    Ok(())
}
