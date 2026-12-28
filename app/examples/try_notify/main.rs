//! Runs the tests of `src/notify.rs`, and with `look` shows one made-up message
//! of Windows and says whether it worked.
//!
//!     cargo test --release --example try_notify
//!     cargo run --release --example try_notify -- look
#![allow(dead_code)]
#[path = "../../src/notify.rs"]
mod notify;

use std::time::Duration;

use glass_kit::tray;

fn main() {
    if std::env::args().nth(1).as_deref() != Some("look") {
        return;
    }
    let face = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("art/icon.png");
    // A name of its own, so the real app is not told apart from this trial.
    if let Err(why) = tray::register("WA Glass trial", Some(&face)) {
        println!("no name for Windows: {why}");
        return;
    }
    let note = tray::Note {
        title: "Ann (made up)".into(),
        text: "See you at six, by the glass door".into(),
        group: "made-up-chat-1".into(),
        image: Some(face),
        reply: Some("Write back".into()),
        silent: false,
    };
    match tray::notify(&note, |heard| println!("heard: {heard:?}")) {
        Ok(()) => println!("the message was shown"),
        Err(why) => println!("the message was not shown: {why}"),
    }
    // A second message of the same chat takes the place of the first one.
    let again = tray::Note { text: "And bring the keys".into(), silent: true, ..note.clone() };
    match tray::notify(&again, |heard| println!("heard: {heard:?}")) {
        Ok(()) => println!("the second message was shown"),
        Err(why) => println!("the second message was not shown: {why}"),
    }
    std::thread::sleep(Duration::from_secs(3));
    tray::withdraw("made-up-chat-1");
    println!("the messages were taken back");
}
