# The kit: every ready function

`use glass_kit::prelude::*;` brings in everything on this page, except where a module is named
(`glass_kit::win`, `web`, `db`, `secret`, `scan`, `tray`, `dates`). If a name is not here, in `library.md` or in
`kit/RECIPES.md`, it does not exist. Search for it with `grep -rn "pub fn name" kit/src vendor/rust-glass/src`.

- [The app](#the-app)
- [Shell: the window, bars and messages](#shell-the-window-bars-and-messages)
- [Cards: grids, lists and dragging](#cards-grids-lists-and-dragging)
- [Small pieces: text, buttons, chips](#small-pieces-text-buttons-chips)
- [Motion](#motion)
- [Pictures, viewer, comparison](#pictures-viewer-comparison)
- [Work on other threads](#work-on-other-threads)
- [Days and the clock](#days-and-the-clock)
- [Saving, passwords, database, internet, files](#saving-passwords-database-internet-files)
- [Windows: dialogs, taskbar, tray, messages](#windows-dialogs-taskbar-tray-messages)
- [Icons](#icons)
- [Patterns that keep the compiler happy](#patterns-that-keep-the-compiler-happy)

## The app

```rust,ignore
impl GlassApp for Notes {
    const NAME: &'static str = "My Notes";          // taskbar, and %LOCALAPPDATA%\My Notes
    const SIZE: (f32, f32) = (1240.0, 820.0);       // optional: first start
    const LEAST: (f32, f32) = (900.0, 600.0);       // optional: smallest window

    fn new(ctx: &mut Context, shell: &mut Shell) -> Self;               // once
    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell);          // draws everything
    fn settings(&mut self, ui: &mut Ui, shell: &mut Shell) {}           // optional: first page of the settings
    fn may_close(&mut self, ctx: &mut Context, shell: &mut Shell) -> bool { true }   // optional
    fn dropped(&mut self, ctx: &mut Context, shell: &mut Shell, path: &Path) {}      // optional: a file was dropped
    fn woken(&mut self, shell: &mut Shell) {}       // optional: runs also while minimized
}
```

`src/main.rs` starts it: `start::<app::Notes>(include_bytes!("../art/icon.png"), shots::script);`

The kit already gives the app: the window, dragging it by empty spots, resizing at the edges, filling the
screen, remembering its place, the settings window with a page for the glass, messages
with Undo, `--shots` and `--check`.

## Shell: the window, bars and messages

Fields of `shell`:

| Field | Meaning |
|---|---|
| `body: Rect` | The sheet of glass, in points |
| `settings: Settings` | Small saved values, see below |
| `folder: PathBuf` | The folder for the data of the app |
| `settings_open: bool` | Set it to `true` to open the settings |
| `typing: bool` | A text field has the keyboard |
| `testing: bool` | Runs by script, without a window |
| `window: isize` | For the functions in `win`. 0 in tests, and they do nothing then |
| `tune: Tune` | The look, changed by the user in the settings. There is no light look: `dark` is always true |
| `info: FrameInfo` | How fast the last frames were |

Functions:

```rust,ignore
shell.page() -> Rect            // The whole sheet, for content that scrolls. Use insets TOP and BOTTOM
shell.inside() -> Rect          // The part no bar covers, for content that does not scroll
shell.say("Saved")              // A short message above the tabs
shell.say_undo("Deleted")       // The same with an Undo button
shell.undone() -> bool          // true once, after Undo was clicked
shell.key(ctx, Key::Delete) -> bool     // A key, unless the user types in a field
shell.ctrl(ctx, 'n') -> bool            // Ctrl and a letter

// Bars. `on` says whether the bar is there now. It comes and goes by itself, so call it in every frame.
shell.tabs(ctx, &mut self.tab, &[(Icon::Grid, "Board"), (Icon::List, "List")]) -> bool     // changed
shell.views(ctx, "sort", on, &mut self.view, &["All", "Open"]) -> bool                     // top left
shell.search(ctx, "find", Place::TopRight, on, 180.0, "Search", &mut self.search) -> bool  // Ctrl+F too
shell.bar(ctx, "actions", Place::BottomRight, on, |ui| { ... })                            // your own
```

`Place`: `TopLeft`, `TopRight`, `LeftBelow`, `RightBelow` (second row, content then needs `TOP_TWO`),
`BottomLeft`, `BottomRight`, `BottomCenter` (above the tabs). One bar for each place at a time. `views` is at
`TopLeft`, a page without `views` can have a `shell.bar` there. The gear and the window buttons are at the top right by themselves, `TopRight` is beside them.

Constants in points: `MARGIN` 22, `RADIUS` 34, `EDGE` 18, `TOP` 78, `TOP_TWO` 124, `BOTTOM` 112.

## Cards: grids, lists and dragging

One `Cards<T>` for each grid or list, kept in the app. It lays out, scrolls, draws only what is visible
(20,000 cards are fine), animates every change, and handles clicks, selection and dragging.

```rust
use glass_kit::prelude::*;

#[derive(Clone)]
struct Book {
    id: u64,
    title: String,
}
impl Item for Book {
    fn key(&self) -> u64 {
        self.id // Belongs to the item for ever. Never its position.
    }
    fn name(&self) -> String {
        self.title.clone() // For screen readers and tests: `s.click_on("The title")`
    }
}

struct App {
    books: Vec<Book>,
    grid: Cards<Book>, // `Cards::new("books")` in `new`, with a name no other Cards has
}

impl App {
    fn show(&mut self, ctx: &mut Context, area: Rect) {
        let style = CardStyle::tiles(220.0, 120.0).reorder();
        let events = self.grid.show(ctx, area, &style, &[Section::new(&self.books)], |ui, book, at, state| {
            state.plate(ui, at);
            let text = ui.surface.text_color();
            text_line(ui, at.min + vec2(16.0, 14.0), &book.title, &TextStyle::new(14.5), text, at.width() - 32.0);
        });
        if let Some(m) = events.moved {
            m.apply(&mut [&mut self.books]);
        }
    }
}
```

**Style**: start with one of these and add to it.

| Call | Result |
|---|---|
| `CardStyle::tiles(width, height)` | Cards with text. The width is about right, the height is exact |
| `CardStyle::list(height)` | One card in each row |
| `CardStyle::pictures(width, aspect)` | Pictures. `aspect` is height divided by width, 1.44 is a portrait |
| `.reorder()` | Dragging changes the order, the other cards make room |
| `.drag(Drag::Carry)` | Cards can be dropped anywhere: `ctx.take_drop::<Carry>(rect)` |
| `.select(true)` | A click selects, a double click opens. Ctrl, Shift, Ctrl+A and sweeping work |
| `.insets(top, bottom)` | Space for the bars. `TOP` and `BOTTOM` are the defaults |
| Fields | `width height shape gap corner drag select zoom top bottom side`, for example `CardStyle { side: 12.0, ..CardStyle::list(64.0) }` |

**Sections**: `Section::new(items)` or `Section::titled("Today", "3 left", items)`. `items` is anything that
gives references: `&self.books`, `list.iter()`, or a `Vec<&Book>` after filtering.

**In the closure**: `at` is where to draw now (it moves), `state` has `id`, `hover` (0 to 1), `selected`, `lifted`,
`corner`. Draw nothing outside of `at`. A card has no background of its own: begin with `state.plate(ui, at)`,
or its text floats on the desktop and can hardly be read. Only pictures need none.

**Buttons and checks on a card**: `quiet` or `ui.interact` inside the closure, with an id from `state.id.with("name")`.
A click on them is not a click on the card, `opened` stays empty. Nothing has to be done for that.

**Events**: `opened: Option<u64>`, `menu: Option<(u64, Rect)>` (a right click), `moved: Option<Move>` (apply it at once,
comes while dragging), `dropped: bool` (now save), `zoomed: bool`.

**Fields and functions**: `selected: HashSet<u64>`, `hidden: Option<u64>` (this card is out in a viewer),
`zoom: i32`, `picked() -> Vec<u64>` (selected, in order), `place(key) -> Option<Rect>` (where it is now),
`order() -> &[u64]`, `reveal(key)` (scroll there and light up), `select_all()`.

## Small pieces: text, buttons, chips

```rust,ignore
text_line(ui, at: Vec2, "text", &TextStyle::new(14.0), color, width) -> Rect   // one line, cut with dots
text_block(ui, at: Rect, "long text", &TextStyle::new(13.0), color)            // several lines in a rectangle
fit(ui, "text", &style, width) -> Rc<TextLayout>                               // one line as a layout, `.size`

small_button(ui, Id::new("save"), "Save", true) -> Response    // flat button for bars and panels. true: the main one
quiet(ui, id, rect, Icon::Trash, "Delete") -> Response         // flat icon button at a rectangle
cell(ui, 30.0) -> Rect                                         // takes a square in a row, for `quiet`. On a line of its own:
                                                               // `let at = cell(ui, 30.0); quiet(ui, id, at, icon, "Delete")`
empty(ui, "No notes yet", "Make one with New note")             // in the middle of an empty page
value_row(ui, "Volume", &mut value, 0.0..=1.0)                 // name, slider and number on one line

Chip::new("tag").on(true).mark(Icon::Close).tint(Color::GREEN).show(ui, id, at) -> Response
Flow::new(ui, 6.0)      // places things of different widths in lines: flow.place(size) -> Rect, then flow.end(ui)

cover(aspect, rect) -> Rect      // `uv` for a picture that fills `rect` without stretching. aspect = width / height
contain(aspect, area) -> Rect    // the largest rectangle of this shape in `area`
glass_kit::look::WARN            // red that white text can be read on
glass_kit::look::PINK            // for hearts
```

Tags with a cross, which wrap to the next line:

```rust
use glass_kit::prelude::*;

fn tags(ui: &mut Ui, tags: &mut Vec<String>) {
    let mut flow = Flow::new(ui, 6.0);
    let mut gone = None;
    for (n, tag) in tags.iter().enumerate() {
        let chip = Chip::new(tag).mark(Icon::Close);
        let at = flow.place(chip.size(ui));
        if chip.show(ui, Id::new(("tag", tag)), at).clicked {
            gone = Some(n);
        }
    }
    flow.end(ui);
    if let Some(n) = gone {
        tags.remove(n);
    }
}
```

## Motion

```rust,ignore
ctx.animate(id, goal, Tuning::SMOOTH) -> f32        // follows `goal` on a spring
ctx.animate_bool(id, on, Tuning::SNAP) -> f32       // 0 to 1
glide(ctx, id, rect, origin) -> Rect                // follows a rectangle. origin: ui.max_rect.min
pop(ctx, id, on, known, Tuning::new(0.34, 0.55)) -> f32     // bounces on, but not when it scrolls into view
ease(t) -> f32                                      // fast first, slow at the end

Pages::default()    // pages.show(ctx, tab, area, |ctx, page, area| match page { ... })  slides sideways
Unfold::new(from)   // a panel that grows out of a card: unfold.show(ctx, shell.body, id, large, home, |ui, t| ...) -> bool
Roll::default()     // scrolls by itself: roll.start(from, to, near), then roll.step(ctx) -> Option<f32>
```

`Tuning::new(response, damping)`: seconds until it is about there, and 1.0 for no bounce, less for more.
Ready ones: `Tuning::SNAP`, `SMOOTH`, `PRESS`, `BOUNCY`, and in `glass_kit::motion`: `GLIDE`, `POP`, `COME`, `GO`,
`OPEN`, `CLOSE`. All of it is explained in `animation.md`.

## Pictures, viewer, comparison

```rust,ignore
let files = Files::default();                       // gives every path a number
let key: u64 = files.add(&path);                    // the same path has always the same number
let pics = Pics::of_files(ctx, files.clone(), Some(shell.folder.join("small")));   // loads on other threads
let pics = Pics::new(ctx, |key, full| -> Option<image::RgbaImage> { ... });        // or from anywhere

pics.small(key) -> Option<Pic>      // for cards. Ask in every frame it is on screen
pics.full(key) -> Option<Pic>       // full size
pics.update(ctx)                    // once, at the end of `frame`
pics.forget(ctx, &keys)             // the file has changed, load it again
Pic { image, aspect, since }        // pic.clear(ctx.time) -> 0 to 1, to fade it in

// A viewer that grows out of the card, with zoom, next and previous, a strip and a panel at the side.
let viewer = Viewer::new(cards.order(), key, cards.place(key), shell);
let there = viewer.show(ctx, shell, &pics, cards.place(viewer.key()), 356.0, |ui, key| { /* the panel */ });
cards.hidden = there.then(|| viewer.key());

// Two pictures side by side, or on top of each other with a line to drag.
let compare = Compare::new([a, b], [cards.place(a), cards.place(b)], shell);
let there = compare.show(ctx, shell, &pics, [cards.place(a), cards.place(b)]);
```

`examples/gallery/app.rs` uses all of it in 290 lines.

## Work on other threads

```rust,ignore
jobs: Jobs<News>                    // `Jobs::new(ctx)` in `new`. News is your own enum
self.jobs.run(|| News::Done(work()))                    // returns at once, one result
self.jobs.run_with(|tell| { tell.send(News::Step(1)); ... })     // several results, for progress
for news in self.jobs.done() { match news { ... } }     // first thing in `frame`
self.jobs.tell() -> Tell<News>                          // for a thread of your own
```

A job owns what it uses: clone paths and texts before, and write `move ||`. If a job panics, its result
never comes, so give back errors instead of `unwrap()`.

## Sound, videos, camera

These run on threads of their own until they are dropped. Errors come back as words that can be shown.

```rust,ignore
use glass_kit::{film, live, ogg, page, sound};

sound::speakers();  sound::mics();                       // Vec<Device>: id and name, "" is the one Windows uses
let s = sound::Speaker::start("", false, 48000, 1, |out: &mut [i16]| { /* fill it */ true }, |why| {});
let m = sound::Mic::start("", false, 48000, |samples: &[i16]| {}, |why| {});   // true instead of false: for a call
let sound = Arc::new(sound::Sound::read(&file)?);        // mp3, m4a, wav, ogg: everything in memory
let mut player = sound::Player::new(sound, "", 0.0, 1.0, false);   // pause, go_on, seek, speed, at, long, over

let mut w = ogg::Writer::new()?;  w.add(&samples)?;  let file = w.end()?;      // a voice message
ogg::read_file(&file)?;  ogg::wave(&samples, 64);        // its samples, and heights for drawing it

let page = page::first(&file, 360);                      // the first page of a PDF, `None` if there is none
let shot = film::still(&file, 1280)?;                    // the first picture of a video
let mut f = film::Film::open(&file, 1280, "", true, false);        // plays: picture() in every frame, seek, over
let mut w = film::Writer::new(&file, 640, 640, 2_000_000, Some(48000))?;  // picture, sound, end: writes an mp4
film::convert(&from, &to, 1280, |part| true)?;           // into an mp4 others can play, false stops it

let c = live::Camera::start("", 1280, |picture| {}, |why| {});     // live::cameras() lists them
let mut coder = live::Coder::new(640, 480, 30, 900_000)?;          // H.264 for a call: code, whole, bits (says if it can't)
let mut seer = live::Seer::new()?;                       // and back into pictures: see
live::fill(&p, 480, 480, true);  live::fit(&p, 1280, 720, false);  live::turned(p, 1);
```

A working call with all of it is in `src/app/gear.rs`.

## Days and the clock

`std::time` has no days, and what people calculate from it is UTC, where "today" changes at the wrong hour. These use
the time zone of the user:

```rust,ignore
Day::today() -> Day                 // fast, ask in every frame
Day::new(2026, 3, 1), day.date() -> (year, month 1..=12, day 1..=31)
day + 1, day - 7, a - b -> i32      // days are numbers. They compare, sort, and save as a plain number
day.weekday() -> usize              // 0 is Monday. WEEKDAYS[day.weekday()], MONTHS[month - 1]
day.words() -> String               // "Today", "Yesterday", "Tuesday", "3 March", "3 March 2024"
day.month_words() -> String         // "March 2026"
day.month_start(), day.month_later(1), day.month_later(-1), day.days_in_month()
day.month_grid(0) -> [Day; 42]      // six weeks for a calendar. 0: from Monday, 6: from Sunday
Day::of_time(file.changed)          // from a SystemTime
until_tomorrow() -> Duration        // ctx.request_repaint_after(until_tomorrow()), if "today" is on the screen
glass_kit::dates::clock() -> (hour, minute, second)     // and clock_of(system_time)
```

A week in every row of a list, and a month to click: recipe "Days" in `kit/RECIPES.md`.

## Saving, passwords, database, internet, files

```rust,ignore
shell.settings.set("page", 3)                       // saves at once, only if it changed
shell.settings.read::<usize>("page") -> Option      // numbers, bool, String
shell.settings.get("name") -> Option<&str>
shell.settings.remove("name")

load::<T>(&path) -> Option<T>                       // JSON. T has #[derive(Serialize, Deserialize)]
save(&path, &data) -> bool                          // never half written
glass_kit::store::write(&path, bytes) -> bool       // the same for any file

glass_kit::secret::save(&path, "key") -> Result<(), String>     // encrypted by Windows for this user
glass_kit::secret::load(&path) -> Option<String>

// Feature "sqlite"
Db::open(&path, version, SCHEMA, STEPS) -> Result<Db, String>   // a `Step` up and down for every version after the first
db.later(|c| c.execute(...).map(drop))              // does not wait
db.ask(|c| c.query_row(...)) -> Result<T, String>   // waits, so only in `new` or in a job

// Feature "web". All of them wait, so only in a job
web::text(url) -> Result<String, String>            // the error is a sentence for the user
web::json::<T>(url) -> Result<T, String>
web::download(url, &path, |now, all| true) -> Result<(), String>     // return false to stop
web::agent() -> &'static ureq::Agent                // headers, post, send_json

// Files. In a job too
scan::files(&folder, &scan::is_picture) -> io::Result<Vec<File>>     // File { path, size, changed }
scan::compare(&before, &now) -> (new_or_changed, gone_paths)
scan::in_order(&items, |i| work(i), |n, result| true)                // on several threads, results in order
scan::calm()                                        // lets the window go before this thread
```

`shell.folder.join("notes.json")` is the usual place for data. The features go into `Cargo.toml`:
`glass-kit = { path = "kit", features = ["sqlite", "web"] }`.

## Windows: dialogs, taskbar, tray, messages

```rust,ignore
// Dialogs wait for the user, so run them in a job: let h = shell.window; jobs.run(move || News::Folder(win::choose_folder(h, "Pictures")))
win::choose_folder(h, "Title") -> Option<PathBuf>
win::choose_file(h, "Title", "*.png;*.jpg") -> Option<PathBuf>
win::show_file(&path)               // opens the folder with the file selected
win::only_one("My Notes") -> bool   // false if the app runs already, and shows that window
win::taskbar(h, win::Bar::Runs(500))    // progress of 1000. Also Off, Waits(n), Wrong
win::call(h)                        // the taskbar button lights up until the user looks
win::keep_awake(true)               // the computer does not sleep, on this thread
win::on_taskbar(h, false, ctx.waker())  // out of the taskbar and Alt+Tab, true puts it back
win::hide(h), win::show(h), win::visible(h), win::in_front(h)
tray::show("Text", || clicked()), tray::hide()
tray::announce("My Notes", &icon_png, &tray::Message { title, text, picture: None, page: None }, || clicked()) -> Result
ctx.copy_text("text")               // to the clipboard
ctx.host_commands.push(HostCommand::OpenUrl("https://...".into()))      // also Copy, Close, Minimize, ZoomWindow
```

## Icons

`Icon::` and one of these. There are no others.

`Check` `Close` `Plus` `Minus` `Maximize` `ChevronRight` `ChevronLeft` `ChevronDown` `ChevronUp`
`ChevronsUpDown` `Search` `Home` `Grid` `Play` `Pause` `Forward` `Backward` `Heart` `Star` `Bell` `User`
`Gear` `Ellipsis` `Share` `Copy` `Trash` `Pencil` `Folder` `Camera` `Photo` `Music` `Phone` `Mail` `Sun`
`Moon` `Wifi` `Bluetooth` `Plane` `Volume` `Eye` `Info` `Warning` `Flash` `Download` `Link` `Sliders` `Drop`
`Layers` `Keyboard` `Palette` `Window` `Calendar` `List` `Chart` `Clock` `Tag` `Undo` `Refresh` `Pin` `Lock`
`Globe` `File` `Code`

Need another one? Draw it with `p.line(...)`, use text such as "A", or add a path to
`vendor/rust-glass/src/icon.rs`, where every icon is one or two SVG paths in a 24 x 24 square.

## Patterns that keep the compiler happy

**Note it inside, do it outside.** A closure that draws holds a part of the app. So it only notes what was
clicked:

```rust
use glass_kit::prelude::*;

struct App {
    names: Vec<String>,
}

impl App {
    fn delete(&mut self, n: usize, shell: &mut Shell) {
        self.names.remove(n);
        shell.say("Deleted");
    }

    fn show(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let mut delete = None;
        region(ctx, "names", shell.inside(), |ui| {
            for (n, name) in self.names.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(name);
                    if small_button(ui, Id::new(("delete", name)), "Delete", false).clicked {
                        delete = Some(n);
                    }
                });
            }
        });
        if let Some(n) = delete {
            self.delete(n, shell);
        }
    }
}
```

**Take it out and put it back**, for something that calls functions of the whole app while it is used:

```rust,ignore
let mut pages = std::mem::take(&mut self.pages);
pages.show(ctx, self.tab, shell.page(), |ctx, page, area| match page {
    0 => self.show_board(ctx, shell, area),
    _ => self.show_list(ctx, shell, area),
});
self.pages = pages;
```

For an `Option`: `let Some((id, mut unfold)) = self.open.take() else { return };` and at the end
`if there { self.open = Some((id, unfold)); }`.

**Colors and texts first, painter last.** `ui.painter()` borrows the whole `ui`:

```rust
use glass_kit::prelude::*;

fn price(ui: &mut Ui, at: Rect, text: &str) {
    let color = ui.surface.text_color();
    let layout = ui.layout_text(text, &TextStyle::new(20.0).weight(Weight::Semibold));
    let mut p = ui.painter();
    p.fill(at, 12.0, Color::BLACK.alpha(0.2));
    p.text_centered(at, &layout, color, 1.0);
}
```

**Two fields at once** are fine, a function of `self` and a field are not. Inside `self.cards.show(...)`
you can read `self.pics` and `self.names`, but not call `self.something()`.

**One `ui` at a time.** `quiet(ui, id, cell(ui, 26.0), ..)` uses `ui` twice in one call and does not compile
(`E0499`). Take the inner one out: `let at = cell(ui, 26.0);`, then `quiet(ui, id, at, ..)`.

**Two kinds of id.** An `Id` belongs to something on the screen, the `u64` from `key()` to a thing of the app.
`expected Id, found u64` means that they were mixed up. Call the second one `key` and it doesn't happen.

**Ids** are made from anything that can be hashed: `Id::new("save")`, `Id::new(("song", song.id))`,
`state.id.with("love")`. Two things with the same id share their animation and their clicks.
