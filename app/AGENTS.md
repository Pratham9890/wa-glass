# WA Glass

A native Windows app with a liquid glass window: one sheet of glass over the live desktop. Rust, drawn with
rust-glass, no web page. Notes for whoever works on it next, human or AI.

## Where things are

- `src/app.rs`: the app. Everything is drawn in `frame`, anew in every frame, from the data in the struct.
- `src/app/`: one file for every page, panel and menu. They see all of `src/app.rs` with `use super::*;`.
  - `world.rs` accounts, news from the connection, loading from the disk. `talk.rs` chats and messages as drawn.
  - `flow.rs` where every drop and chat goes. `water.rs` the glass and faces. `chat.rs` an open chat.
  - `life.rs` new messages, typing, coming forward. `people.rs` made-up people for tests.
  - `panel.rs` a sheet of its own, used by `login.rs`, `accounts.rs`, `pick.rs`, `emoji.rs`, `list.rs`, `parcel.rs`.
  - `side.rs` side mode: the notch at the edge (a drop only in your hand), the strip, floating chats, and `put_down`: minimized during a call only that
    is left (`Side::up`), without one only the notch (`Side::down`), nothing else is drawn and nothing counts as read. Side mode is not in the taskbar or
    Alt+Tab, only in the tray (`reachable` in `tell.rs`). `react.rs` reactions. `photo.rs` a lifted photo, and from one to the next.
  - `hand.rs` a file that is let go at the edge: the people around it, and the pool with preview, caption and Send. It uses
    the files of `parcel.rs`. Letting go never sends, only Send does.
  - `trade.rs` things that take the place of others: `trade` for another page, `row` for lists that sort themselves anew,
    `said` for words that come and go, `count` for numbers. Use these instead of letting anything jump.
  - `media.rs` pictures in chats. `parcel.rs` what is about to be sent. `change.rs` edit, delete, star.
  - `list.rs` found and starred messages, and the search inside one chat with its files, links and stars. `options.rs` the menu of a chat. `find.rs` the search field.
  - `mention.rs` naming somebody. `pins.rs` pinned messages. `piece.rs` what is in a message besides words. `voice.rs`
    voice messages. `clips.rs` videos and stickers. `make.rs` polls, contacts, places, later messages.
  - `sheets.rs` pages on two sheets of glass, `form.rs` what stands on them. `about.rs` a person or a group. `you.rs`
    how long messages stay. `lock.rs` the password. `updates.rs` posts and channels, `board.rs` the page with the status (drops, pools, the row), `viewer.rs` what plays, and the panel for it in side mode.
  - `pond.rs` the settings as water: your own drop, four large ones around it that show how they are set, five small ones
    below. Each opens into a pool, drawn on a `Board` in the measures of the design (712x440) by a file in `pond/`:
    `see.rs` who sees you, `tell.rs` what reaches you, `look.rs` how chats look, `keep.rs` files on this PC, `small.rs`
    the five small ones. The approved design is `concepts/settings.html`: stay with it. While a pool is drawn `self.pond`
    is empty: use the `pond` that is handed in. Files are deleted, and the account is logged out, only by a button that
    is held until it is full (`Board::held`), never by a pull or a click.
  - `paint.rs` changing a photo. `round.rs` round videos. `theme.rs` colors and pictures of chats.
  - `calls.rs` calls that were: the pool at the right and the two buttons at a drop (`beads`); in side mode a sheet. `ring.rs` somebody calls. `call.rs` the call that is on; small it hides as a notch in the upper edge (`notch_out`). `gear.rs` its microphone,
    speaker, camera and pictures, on threads of its own.
  - `chosen.rs` ticking several messages and what is done with them, handing them on, who has seen a message.
  - `tell.rs` tray, notifications, the number in the taskbar.
- `src/link.rs` and `src/link/`: the connection, the only files that know whatsapp-rust. `read.rs` messages that come in,
  `extra.rs` polls, places and so on, `manage.rs` groups, posts, channels, privacy, `theme.rs`, `talk.rs` calls, `pass.rs`
  copies for other chats and who has a message, `packs.rs` sticker packs,
  `files.rs` files up and down, piece by piece with progress. Never read a whole file or video into memory.
- `src/store.rs`: the database.
  `src/model.rs`: what they and the window say to each other (`News`, `Ask`).
- `kit/src/place.rs`: where the data is. With `portable.marker` beside the exe everything is in `Data` beside it, temporary
  files too, and it does not start if it can't write there. The folder may move: paths in the database are set right by
  `Store::settle`, so every new column with a path has to go in there. `portable.ps1` makes the ZIP and
  `portable-check.ps1` tries it, both used by `.github/workflows/portable.yml`.
- `src/quality.rs`: how good your picture in a call is: when one is due, bits and size, what was measured. Only arithmetic. `link/talk.rs`
  tells it what the others report, `gear.rs` codes like that. Calls of several people are never adapted.
- `src/update.rs`: newer versions, and older ones: fetched, checked, put in place, undone. `src/app/renew.rs` is what the window shows of it.
  Read `docs/updates.md` before you change how data is kept. `CHANGELOG.md` is what the app shows as "What's new".
- `src/notify.rs`: which messages Windows tells about.
- `src/shots.rs`: uses the app by script and saves pictures. Change it together with the app.
- `kit/`: the window, live desktop, cards, viewer, motion, jobs, saving, and `ogg`, `sound`, `film`, `live` for voice
  messages, speakers and microphones, videos, camera and H.264. `kit/RECIPES.md` has pieces to copy.
- `vendor/rust-glass/`: the library, changed for this kit. Never replace it by the one from crates.io.
- `installer/`: the installer for one user, how it is packed and tested. See `docs/installer.md`.
- `docs/`: `kit.md` (all functions), `library.md` (widgets), `layout.md`, `animation.md`, `glass.md`, `testing.md`,
  `troubleshooting.md`, `setup.md`.

## Commands

If plain `cargo` doesn't work: `& "$env:LOCALAPPDATA\glass-tools\cargo.ps1" build --release`, see `docs/setup.md`.

- `cargo check`: are there mistakes
- `cargo build --release`: the exe in `target\release\`. The first time takes 3 to 10 minutes, don't stop it.
- `cargo run --release -- --shots pictures`: uses the app without a window. Then read `pictures\report.txt` and look at the
  pictures, or read the texts beside them. A second time with `--size 900x600`.
- `cargo test --release`
- `python licenses.py`: after a package was added or updated, writes `art/licenses.txt`, which the settings show.

- `shots.ps1`: all pictures in two sizes, every part at the same time. This is the full run: `--shots` alone takes only
  the first part.
- `SHOTS_ONLY=second` to `fourteenth`, `side`, `notch` or `calls`, with `--shots`: only those scenes. In side mode grey is where the desktop shows.
- `cargo build --profile quick`: builds faster, for looking at pictures. The exe is in `target\quick\`.
- `--check file.txt --aside --stand-in` measures side mode, also while the screen is off.
- `--made-up` starts with made-up people and no connection, with `--call` in a call. `--check file.txt --play --full` measures the speed.
- `cargo run --release --example try_link -- live 40`: connects the first account and prints only counts.
- `cargo run --profile quick --example try_files -- number.txt folder`: really sends the files to that number and fetches
  them again. Only with a number the user gave for it.

## Privacy

Logins and messages are in `%LOCALAPPDATA%\WA Glass\accounts`, and in the portable edition in `Data\accounts` beside the exe. Never copy them into the project, print them, or
take pictures of the real window. `--shots` always uses made-up people.

## Git

Every feature gets a branch of its own and a pull request on GitHub (private repo), with what changed, what was tested and
what was not. `main` is only changed by pull requests. Never put attribution to an AI in commits or pull requests. Old
versions are in git: make no backup folders.

## Rules

- Copy from `src/app.rs`, `src/app/`, `kit/RECIPES.md` and `docs/`. Don't guess names of functions.
- Content lies flat on the sheet. Only bars, menus and panels are glass. Never glass on glass.
- Ids come from the item: `Id::new(("delete", note.id))`, never from the position.
- Nothing slow in `frame`. Files and internet go into `Jobs`.
- `request_repaint` only while something moves.
- In a closure that draws, only note what was clicked. Do it afterwards.
- Undo instead of questions. Errors in plain words.
- Messages are liquid (`plate` in `chat.rs`, drawn by `Painter::pour`): what one person writes in a row is one piece of
  glass with a smooth, stepped edge (the look the user chose, `concepts/messages.html`), yours is brighter and has a tint, reactions grow out of a message, the bead beside your last one tells how far it has come. Every message draws only up
  to the middle of the gap to the next one, so clear bodies never lie on top of each other. `Row::body` is its place
  without the name above it. Emoji alone and photos without words have no body.
- What stands at an edge grows out of it: `shell::rim` and `shell::brim` are water just beyond the edge that a drop or the
  notch runs together with. Never a plain circle at the edge.
- A menu for a message has to come wherever it is clicked, also on a photo or button in it: `Context::secondary_in`.
- After every change: `cargo check`, then `--shots`, then look. Say what was not tested.
