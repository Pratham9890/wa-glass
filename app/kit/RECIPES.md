# Recipes

Complete pieces to copy. Every block marked `rust` is compiled by `cargo test -p glass-kit --doc`, so
the names and arguments here are right. If something you wrote does not compile, compare it with the
block here.

- [The smallest app](#the-smallest-app)
- [A page with settings that scrolls](#a-page-with-settings-that-scrolls)
- [Cards from a list, with a button on every card](#cards-from-a-list-with-a-button-on-every-card)
- [Sections, and dragging between them](#sections-and-dragging-between-them)
- [Columns side by side (kanban)](#columns-side-by-side-kanban)
- [Days: a week in every row, and a month](#days-a-week-in-every-row-and-a-month)
- [A button that opens a menu](#a-button-that-opens-a-menu)
- [A panel that grows out of a card](#a-panel-that-grows-out-of-a-card)
- [Ask before something that has no undo](#ask-before-something-that-has-no-undo)
- [Work in the background, with progress](#work-in-the-background-with-progress)
- [A clock or a timer](#a-clock-or-a-timer)
- [Your own button, with hover and press](#your-own-button-with-hover-and-press)
- [A chart that moves](#a-chart-that-moves)
- [Something that slides or fades in](#something-that-slides-or-fades-in)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Pictures](#pictures)
- [Save data](#save-data)
- [A database](#a-database)
- [The internet](#the-internet)
- [Keep a password or key](#keep-a-password-or-key)
- [Go on without a window, and tell the user](#go-on-without-a-window-and-tell-the-user)

## The smallest app

A whole `src/app.rs`. `src/main.rs` names the type (`app::Counter`), and `src/shots.rs` needs it too.

```rust
use glass_kit::prelude::*;

pub struct Counter {
    count: i32,
}

impl GlassApp for Counter {
    // Shown in the taskbar, and the folder with its data in %LOCALAPPDATA%.
    const NAME: &'static str = "Counter";
    const SIZE: (f32, f32) = (760.0, 520.0);
    const LEAST: (f32, f32) = (560.0, 420.0);

    fn new(_ctx: &mut Context, shell: &mut Shell) -> Self {
        Self { count: shell.settings.read("count").unwrap_or(0) }
    }

    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // Content lies directly on the sheet of glass.
        region(ctx, "page", shell.inside(), |ui| {
            ui.heading("Counter");
            ui.label(&format!("You clicked {} times", self.count));
        });
        // Controls float above it in bars.
        shell.bar(ctx, "actions", Place::BottomRight, true, |ui| {
            if small_button(ui, Id::new("add"), "Add one", true).clicked {
                self.count += 1;
            }
        });
        // Writes the file only when the value is another one.
        shell.settings.set("count", self.count);
    }
}
```

## A page with settings that scrolls

`shell.page()` is the whole sheet. `TOP` and `BOTTOM` keep the first and the last line clear of the bars
while the rest scrolls below them.

```rust
use glass_kit::prelude::*;

#[derive(Default)]
struct Choices {
    sound: bool,
    volume: f32,
    quality: usize,
    name: String,
}

fn page(ctx: &mut Context, shell: &Shell, o: &mut Choices) {
    region(ctx, "options", shell.page(), |ui| {
        ScrollArea::new().id("options").content_width(620.0).insets(TOP, BOTTOM).fade(26.0, 26.0).show(ui, |ui| {
            ui.heading("Options");
            section(ui, "Sound", |ui| {
                SettingsRow::new("Play sounds").icon(Icon::Volume, Color::BLUE).show(ui, |ui| {
                    ui.add(Toggle::new(&mut o.sound));
                });
                SettingsRow::new("Volume").show(ui, |ui| {
                    ui.add(Slider::new(&mut o.volume, 0.0..=1.0).width(200.0));
                });
            });
            section(ui, "Pictures", |ui| {
                SettingsRow::new("Quality").show(ui, |ui| {
                    ComboBox::new(&mut o.quality, &["Low", "Medium", "High"]).width(150.0).show(ui);
                });
                SettingsRow::new("Name").show(ui, |ui| {
                    ui.add(TextEdit::new(&mut o.name).hint("Name").width(200.0));
                });
            });
        });
    });
}
```

## Cards from a list, with a button on every card

`Cards` animates by itself when the list, the filter, the order or the window changes. Three rules:
the key belongs to the item and never changes, what a click does is noted inside the closure and done
after it, and nothing is drawn outside of `at`.

```rust
use glass_kit::prelude::*;

#[derive(Clone)]
struct Song {
    id: u64,
    title: String,
    artist: String,
    loved: bool,
}

impl Item for Song {
    fn key(&self) -> u64 {
        self.id
    }
    fn name(&self) -> String {
        self.title.clone()
    }
}

// `cards` lives in the app: `cards: Cards::new("songs")` in `new`.
fn songs(ctx: &mut Context, shell: &mut Shell, cards: &mut Cards<Song>, songs: &mut [Song], find: &str) {
    let find = find.to_lowercase();
    let shown = songs.iter().filter(|s| s.title.to_lowercase().contains(&find));
    let style = CardStyle::tiles(220.0, 90.0);
    let mut love = None;
    let events = cards.show(ctx, shell.page(), &style, &[Section::new(shown)], |ui, song, at, state| {
        state.plate(ui, at);
        let (text, dim) = (ui.surface.text_color(), ui.surface.secondary_color());
        let r = at.shrink(14.0);
        let bold = TextStyle::new(14.5).weight(Weight::Semibold);
        text_line(ui, r.min, &song.title, &bold, text, r.width() - 34.0);
        text_line(ui, r.min + vec2(0.0, 24.0), &song.artist, &TextStyle::new(12.5), dim, r.width() - 34.0);
        // Ids of things on a card are made from the id of the card.
        let id = state.id.with("love");
        let heart = Rect::from_center_size(vec2(r.max.x - 10.0, r.min.y + 10.0), Vec2::splat(28.0));
        let click = quiet(ui, id, heart, Icon::Heart, "Love");
        let on = ui.ctx.animate_bool(id.with("on"), song.loved, Tuning::new(0.34, 0.55));
        ui.painter().icon(heart.center(), 17.0 * on, Icon::Heart, Color::PINK);
        if click.clicked {
            love = Some(song.id);
        }
    });
    if let Some(s) = songs.iter_mut().find(|s| Some(s.id) == love) {
        s.loved = !s.loved;
    }
    if let Some(id) = events.opened {
        shell.say(format!("Clicked song {id}"));
    }
}
```

## Sections, and dragging between them

One `Cards` can show several lists with titles. A dragged card makes room in any of them, and `apply`
moves it. The lists go in the same order as the sections.

```rust
use glass_kit::prelude::*;

#[derive(Clone)]
struct Task {
    id: u64,
    text: String,
}
impl Item for Task {
    fn key(&self) -> u64 {
        self.id
    }
}

fn days(ctx: &mut Context, shell: &Shell, cards: &mut Cards<Task>, today: &mut Vec<Task>, later: &mut Vec<Task>) {
    let sections = [
        Section::titled("Today", format!("{} left", today.len()), today.iter()),
        Section::titled("Later", "", later.iter()),
    ];
    let style = CardStyle::list(48.0).reorder();
    let events = cards.show(ctx, shell.page(), &style, &sections, |ui, task, at, state| {
        state.plate(ui, at);
        let text = ui.surface.text_color();
        text_line(ui, at.min + vec2(18.0, 15.0), &task.text, &TextStyle::new(14.0), text, at.width() - 36.0);
    });
    if let Some(m) = events.moved {
        m.apply(&mut [today, later]);
    }
    if events.dropped {
        // Save here.
    }
}
```

## Columns side by side (kanban)

Every column is a `Cards` of its own. `Drag::Carry` lets a card be dropped anywhere: ask
`ctx.take_drop::<Carry>(rect)` where it may go.

```rust
use glass_kit::prelude::*;

#[derive(Clone)]
struct Job {
    id: u64,
    text: String,
    column: usize,
}
impl Item for Job {
    fn key(&self) -> u64 {
        self.id
    }
    fn name(&self) -> String {
        self.text.clone()
    }
}

const NAMES: [&str; 3] = ["To do", "Doing", "Done"];

// In `new`: `columns: [Cards::new("todo"), Cards::new("doing"), Cards::new("done")]`.
fn board(ctx: &mut Context, shell: &Shell, columns: &mut [Cards<Job>; 3], jobs: &mut [Job]) {
    let page = shell.page().shrink2(vec2(22.0, 0.0));
    let wide = page.width() / 3.0;
    let mut dropped = None;
    for (n, cards) in columns.iter_mut().enumerate() {
        let x = page.min.x + wide * n as f32;
        let area = Rect { min: vec2(x, page.min.y), max: vec2(x + wide, page.max.y) }.shrink2(vec2(6.0, 0.0));
        // The column lights up while a card is over it.
        let over = ctx.drag_over::<Carry>(area);
        let light = ctx.animate_bool(Id::new(("column", n)), over, Tuning::SNAP);
        region(ctx, ("under", n), area, |ui| {
            let plate = Rect { min: vec2(area.min.x, area.min.y + TOP - 12.0), max: area.max - vec2(0.0, 24.0) };
            let fill = ui.surface.fill_color();
            ui.painter().fill(plate, 20.0, fill.fade(0.4 + 0.8 * light));
        });
        if let Some(carry) = ctx.take_drop::<Carry>(area) {
            dropped = Some((carry.keys, n));
        }
        let mine: Vec<&Job> = jobs.iter().filter(|j| j.column == n).collect();
        let title = Section::titled(NAMES[n], mine.len().to_string(), mine);
        let style = CardStyle { side: 12.0, ..CardStyle::list(64.0).drag(Drag::Carry) };
        cards.show(ctx, area, &style, &[title], |ui, job, at, state| {
            state.plate(ui, at);
            let text = ui.surface.text_color();
            text_block(ui, at.shrink(12.0), &job.text, &TextStyle::new(13.5), text);
        });
    }
    if let Some((keys, n)) = dropped {
        for j in jobs.iter_mut().filter(|j| keys.contains(&j.id)) {
            j.column = n;
        }
    }
}
```

## Days: a week in every row, and a month

`Day` is a day in the local time of the user: `Day::today()`, `day + 1`, `a - b`, `day.words()` ("Today",
"Tuesday", "3 March"). Save it as it is. Never make "today" from `SystemTime` by yourself, that is UTC and
changes at the wrong hour.

This is also the pattern for **several small controls in one row**. The row and the controls don't get in
each other's way: a click on a control is not a click on the row, so `events.opened` stays empty.

```rust
use glass_kit::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize)]
struct Habit {
    id: u64,
    name: String,
    days: BTreeSet<Day>,
}

impl Item for Habit {
    fn key(&self) -> u64 {
        self.id
    }
    fn name(&self) -> String {
        self.name.clone()
    }
}

/// A day as a circle that fills when it is done. `true` if it was clicked.
fn day_circle(ui: &mut Ui, id: Id, at: Rect, day: Day, on: bool, name: &str) -> bool {
    let r = ui.interact(id, at, Sense::Click);
    // The name makes it possible to test it: `s.click_on("Reading Yesterday")`.
    if let Some(n) = ui.access(id, Role::CheckBox, at) {
        n.label(format!("{name} {}", day.words())).toggled(on);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let hover = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
    let full = ui.ctx.animate_bool(id.with("on"), on, Tuning::new(0.34, 0.55));
    let number = ui.layout_text(&day.date().2.to_string(), &TextStyle::new(12.5).weight(Weight::Semibold));
    let (text, fill, accent) = (ui.surface.text_color(), ui.surface.fill_color(), ui.ctx.theme.accent);
    let circle = Rect::from_center_size(at.center(), Vec2::splat(at.height() - 6.0));
    let mut p = ui.painter();
    p.fill(circle, Corner::Capsule, fill.fade(0.6 + 0.4 * hover));
    p.fill(circle.scale_from_center(full, full), Corner::Capsule, accent);
    if day == Day::today() {
        p.stroke(circle.expand(2.0), Corner::Capsule, 1.5, text.fade(0.7));
    }
    p.text_centered(circle, &number, text.lerp(Color::WHITE, full.clamp(0.0, 1.0)), 1.0);
    r.clicked
}

fn toggle(days: &mut BTreeSet<Day>, day: Day) {
    if !days.remove(&day) {
        days.insert(day);
    }
}

fn week(ctx: &mut Context, shell: &mut Shell, cards: &mut Cards<Habit>, habits: &mut [Habit]) {
    // An app at rest draws nothing, so it has to wake up when the day changes.
    ctx.request_repaint_after(until_tomorrow());
    let today = Day::today();
    let sections = [Section::titled("The last seven days", "", habits.iter())];
    let mut clicked = None;
    let events = cards.show(ctx, shell.page(), &CardStyle::list(60.0), &sections, |ui, habit, at, state| {
        state.plate(ui, at);
        let text = ui.surface.text_color();
        let left = at.max.x - 14.0 - 7.0 * 40.0;
        let bold = TextStyle::new(14.5).weight(Weight::Semibold);
        text_line(ui, vec2(at.min.x + 20.0, at.center().y - 10.0), &habit.name, &bold, text, left - at.min.x - 36.0);
        for n in 0..7 {
            let day = today - 6 + n;
            let cell = Rect::from_min_size(vec2(left + 40.0 * n as f32, at.center().y - 20.0), Vec2::splat(40.0));
            // The id has the day in it, not `n`: tomorrow the same day stands elsewhere.
            if day_circle(ui, state.id.with(day), cell, day, habit.days.contains(&day), &habit.name) {
                clicked = Some((habit.id, day));
            }
        }
    });
    if let Some((key, day)) = clicked
        && let Some(h) = habits.iter_mut().find(|h| h.id == key)
    {
        toggle(&mut h.days, day);
    }
    if let Some(key) = events.opened {
        shell.say(format!("Clicked habit {key}"));
    }
}

// `shown` lives in the app: `month: Day::today()` in `new`.
fn month(ctx: &mut Context, shell: &mut Shell, shown: &mut Day, habit: &mut Habit) {
    region(ctx, "month", shell.inside(), |ui| {
        let all = ui.max_rect;
        let side = ((all.width() - 40.0) / 7.0).min((all.height() - 90.0) / 6.0).min(64.0);
        let left = all.center().x - side * 3.5;
        let at = |column: usize, row: usize| {
            Rect::from_min_size(vec2(left + side * column as f32, all.min.y + 80.0 + side * row as f32), Vec2::splat(side))
        };
        let (text, dim) = (ui.surface.text_color(), ui.surface.secondary_color());
        let title = TextStyle::new(22.0).weight(Weight::Semibold);
        text_line(ui, vec2(left + 12.0, all.min.y + 6.0), &shown.month_words(), &title, text, side * 5.0);
        let end = left + side * 7.0;
        for (n, icon, name) in [(-1, Icon::ChevronLeft, "Month before"), (1, Icon::ChevronRight, "Next month")] {
            let button = Rect::from_center_size(vec2(end - 44.0 + 17.0 * n as f32, all.min.y + 20.0), Vec2::splat(30.0));
            if quiet(ui, Id::new(name), button, icon, name).clicked {
                *shown = shown.month_later(n);
            }
        }
        for (column, name) in WEEKDAYS.iter().enumerate() {
            let short = ui.layout_text(&name[..3], &TextStyle::new(12.0));
            let head = Rect::from_min_size(at(column, 0).min - vec2(0.0, 24.0), vec2(side, 20.0));
            ui.painter().text_centered(head, &short, dim, 1.0);
        }
        // Six weeks from Monday. `month_grid(6)` begins with Sunday.
        for (n, day) in shown.month_grid(0).into_iter().enumerate() {
            let old = ui.opacity;
            if day.date().1 != shown.date().1 {
                ui.opacity *= 0.35;
            }
            let on = habit.days.contains(&day);
            if day_circle(ui, Id::new(("month", day)), at(n % 7, n / 7), day, on, &habit.name) {
                toggle(&mut habit.days, day);
            }
            ui.opacity = old;
        }
    });
}
```

## A button that opens a menu

A popup is called in every frame, open or not. It knows by itself. Items do not close it: call
`ctx.set_popup(id, false)` for those that should.

```rust
use glass_kit::prelude::*;

fn filters(ctx: &mut Context, shell: &mut Shell, sort: &mut usize, hide_done: &mut bool) {
    let id = Id::new("filters");
    let mut anchor = None;
    shell.bar(ctx, "filter", Place::LeftBelow, true, |ui| {
        let b = small_button(ui, id.with("button"), "Filters", false);
        if b.clicked {
            ui.ctx.toggle_popup(id);
        }
        anchor = Some(b.rect);
    });
    let Some(anchor) = anchor else { return };
    popup(ctx, id, anchor, 260.0, |ui| {
        ui.strong("Sort by");
        ui.radio(sort, 0, "Newest first");
        ui.radio(sort, 1, "Name");
        ui.separator();
        ui.toggle(hide_done, "Hide what is done");
    });
}
```

`Place::LeftBelow` is a second row of bars, so the page needs `TOP_TWO` instead of `TOP`:
`CardStyle::tiles(240.0, 150.0).insets(TOP_TWO, BOTTOM)`.

## A panel that grows out of a card

For details, an editor or a large form. `home` is where the card is, so it flows back there. See also
`show_editor` in `src/app/editor.rs` of the starter.

```rust
use glass_kit::prelude::*;

// In the app: `open: Option<(u64, Unfold)>`. To open: `Some((id, Unfold::new(cards.place(id).unwrap_or_default())))`.
fn details(ctx: &mut Context, shell: &Shell, open: &mut Option<(u64, Unfold)>, home: Option<Rect>, text: &str) {
    let Some((_, panel)) = open else { return };
    let large = Rect::from_center_size(shell.body.center(), vec2(520.0, 320.0));
    let mut close = false;
    let there = panel.show(ctx, shell.body, Id::new("details"), large, home, |ui, _| {
        ui.subheading("Details");
        ui.label(text);
        ui.horizontal_right(|ui| close = small_button(ui, Id::new("close details"), "Close", true).clicked);
    });
    if close {
        panel.close();
    }
    if !there {
        *open = None;
    }
}
```

## Ask before something that has no undo

Usually `shell.say_undo("Deleted")` is better: do it at once, keep the old data, and bring it back when
`shell.undone()` returns `true`. Ask only for what really can't be taken back.

```rust
use glass_kit::prelude::*;

// `asking` lives in the app. Set it to `true` to ask.
fn ask(ctx: &mut Context, asking: &mut bool) -> bool {
    alert(
        ctx,
        Id::new("send all"),
        asking,
        "Send 12 letters?",
        "They can't be taken back.",
        &["Cancel", "Send"],
    ) == Some(1)
}
```

## Work in the background, with progress

Nothing slow in `frame`: no file, no internet, no loop over thousands of things that takes more than a
millisecond.

```rust
use glass_kit::prelude::*;
use glass_kit::win;

enum News {
    Step(usize, usize),
    Done(String),
}

struct Work {
    jobs: Jobs<News>,
    part: Option<f32>,
}

impl Work {
    fn new(ctx: &Context) -> Self {
        Self { jobs: Jobs::new(ctx), part: None }
    }

    fn start(&mut self) {
        self.part = Some(0.0);
        self.jobs.run_with(|tell| {
            for n in 0..200 {
                std::thread::sleep(std::time::Duration::from_millis(20));
                tell.send(News::Step(n + 1, 200));
            }
            tell.send(News::Done("All 200 are done".into()));
        });
    }

    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for news in self.jobs.done() {
            match news {
                News::Step(n, all) => {
                    self.part = Some(n as f32 / all as f32);
                    win::taskbar(shell.window, win::Bar::Runs((n * 1000 / all) as u32));
                }
                News::Done(text) => {
                    self.part = None;
                    win::taskbar(shell.window, win::Bar::Off);
                    shell.say(text);
                }
            }
        }
        // The bar comes when there is work and goes when it is done.
        let part = self.part.unwrap_or(1.0);
        shell.bar(ctx, "progress", Place::BottomLeft, self.part.is_some(), |ui| {
            ui.strong(&format!("{:.0} %", part * 100.0));
            ui.vertical(140.0, |ui| ui.add(ProgressBar::new(part).height(5.0)));
        });
    }
}
```

## A clock or a timer

The app draws nothing while nothing moves, so say when the next change is due. Never call
`request_repaint()` in every frame for something that changes once a second.

```rust
use glass_kit::prelude::*;
use std::time::{Duration, Instant};

struct Timer {
    end: Option<Instant>,
}

impl Timer {
    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let left = self.end.map_or(Duration::ZERO, |e| e.saturating_duration_since(Instant::now()));
        if self.end.is_some() && left.is_zero() {
            self.end = None;
            glass_kit::win::call(shell.window);
            shell.say("Time is up");
        }
        if self.end.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let seconds = left.as_secs_f32().ceil() as u32;
        let text = format!("{:02}:{:02}", seconds / 60, seconds % 60);
        // The ring goes to the next second on a spring and then rests. With
        // parts of a second as its goal it would never rest.
        let part = ctx.animate(Id::new("ring"), seconds as f32 / 60.0, Tuning::SMOOTH);
        region(ctx, "clock", shell.inside(), |ui| {
            let r = Rect::from_center_size(ui.max_rect.center(), Vec2::splat(240.0));
            let (accent, track) = (ui.ctx.theme.accent, ui.surface.fill_color());
            let l = ui.layout_text(&text, &TextStyle::new(54.0).weight(Weight::Semibold).mono());
            let color = ui.surface.text_color();
            let turn = std::f32::consts::TAU;
            let mut p = ui.painter();
            // Center, radius, width of the line, start, how far, two colors.
            p.arc(r.center(), 112.0, 10.0, 0.0, turn, track, track);
            p.arc(r.center(), 112.0, 10.0, -turn / 4.0, turn * part.clamp(0.0, 1.0), accent, accent);
            p.text_centered(r, &l, color, 1.0);
        });
        shell.bar(ctx, "timer", Place::BottomCenter, true, |ui| {
            if small_button(ui, Id::new("start"), "One minute", true).clicked {
                self.end = Some(Instant::now() + Duration::from_secs(60));
            }
        });
    }
}
```

## Your own button, with hover and press

The pattern of every control: place, `interact`, name it, animate, draw.

```rust
use glass_kit::prelude::*;

fn star(ui: &mut Ui, id: Id, on: &mut bool) {
    let at = ui.allocate(vec2(40.0, 40.0));
    let r = ui.interact(id, at, Sense::Click);
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    if r.clicked {
        *on = !*on;
    }
    // The name is for screen readers and for the test pictures.
    if let Some(a) = ui.access(id, Role::Button, at) {
        a.label("Star").toggled(*on);
    }
    let hover = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
    let press = ui.ctx.animate_bool(id.with("press"), r.held, Tuning::PRESS);
    let lit = ui.ctx.animate_bool(id.with("lit"), *on, Tuning::BOUNCY);
    let (fill, text) = (ui.surface.fill_color(), ui.surface.text_color());
    let size = 1.0 - 0.08 * press + 0.12 * lit;
    let mut p = ui.painter();
    p.fill(at.scale_from_center(size, size), Corner::Capsule, fill.fade(hover));
    p.icon(at.center(), 20.0 * size, Icon::Star, text.lerp(Color::YELLOW, lit.clamp(0.0, 1.0)));
}
```

## A chart that moves

```rust
use glass_kit::prelude::*;

fn chart(ui: &mut Ui, name: &str, values: &[f32], names: &[&str]) {
    let area = ui.allocate(vec2(ui.available_width(), 200.0));
    let most = values.iter().copied().fold(0.001, f32::max);
    let step = area.width() / values.len().max(1) as f32;
    for (n, value) in values.iter().enumerate() {
        let id = Id::new((name, n));
        let column = Rect {
            min: vec2(area.min.x + step * n as f32 + 6.0, area.min.y),
            max: vec2(area.min.x + step * (n + 1) as f32 - 6.0, area.max.y - 22.0),
        };
        let r = ui.interact(id, column, Sense::Hover);
        let hover = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
        // Heights are springs, so new numbers grow and shrink into place.
        let part = ui.ctx.animate(id.with("part"), value / most, Tuning::SMOOTH);
        let bar = Rect { min: vec2(column.min.x, column.max.y - column.height() * part.max(0.01)), max: column.max };
        let (accent, text, dim) = (ui.ctx.theme.accent, ui.surface.text_color(), ui.surface.secondary_color());
        ui.painter().fill(bar, 7.0, accent.fade(0.75 + 0.25 * hover));
        text_line(ui, vec2(column.min.x, area.max.y - 17.0), names.get(n).unwrap_or(&""), &TextStyle::new(11.5), dim, column.width());
        if hover > 0.01 {
            let l = ui.layout_text(&format!("{value:.1}"), &TextStyle::new(12.5).weight(Weight::Semibold));
            let at = vec2(bar.center().x - l.size.x * 0.5, bar.min.y - 20.0);
            ui.painter().text(at, &l, text.fade(hover));
        }
    }
}
```

## Something that slides or fades in

`animate_bool` gives a number from 0 to 1 that follows a switch with a spring. Use it for the place,
the size and `opacity`. Leave out what is not there at all.

```rust
use glass_kit::prelude::*;

fn hint(ctx: &mut Context, shell: &Shell, on: bool) {
    let t = ctx.animate_bool(Id::new("hint"), on, if on { Tuning::new(0.3, 1.0) } else { Tuning::new(0.2, 1.0) });
    if t < 0.01 {
        return;
    }
    let at = Rect::from_center_size(shell.body.center() + vec2(0.0, 24.0 * (1.0 - t)), vec2(300.0, 40.0));
    region(ctx, "hint", at, |ui| {
        ui.opacity = t.clamp(0.0, 1.0);
        ui.horizontal_centered(|ui| ui.label("Nothing here yet"));
    });
}
```

## Keyboard shortcuts

`shell.key` and `shell.ctrl` stay quiet while the user types in a text field.

```rust
use glass_kit::prelude::*;

fn keys(ctx: &mut Context, shell: &mut Shell, page: &mut usize) {
    if shell.ctrl(ctx, 'n') {
        shell.say("New");
    }
    if shell.key(ctx, Key::Right) {
        *page += 1;
    }
    if shell.key(ctx, Key::Char('g')) {
        shell.settings_open = true;
    }
}
```

The keys are `Enter`, `Escape`, `Tab`, `Backspace`, `Delete`, `Left`, `Right`, `Up`, `Down`, `Home`,
`End`, `Space`, `PageUp`, `PageDown` and `Char(lower case letter)`.

## Pictures

From files: `Files` gives every path a number, `Pics` loads it on other threads. Ask for it in every
frame in which it is on screen, and call `update` once at the end of `frame`.

```rust
use glass_kit::prelude::*;

struct Photos {
    files: Files,
    pics: Pics,
}

impl Photos {
    fn new(ctx: &Context, shell: &Shell) -> Self {
        let files = Files::default();
        Self { pics: Pics::of_files(ctx, files.clone(), Some(shell.folder.join("small"))), files }
    }

    fn add(&self, path: &std::path::Path) -> u64 {
        self.files.add(path)
    }

    fn draw(&self, ui: &mut Ui, key: u64, at: Rect) {
        let now = ui.ctx.time;
        match self.pics.small(key) {
            Some(p) => {
                let clear = p.clear(now);
                ui.painter().image(at, 12.0, p.image, cover(p.aspect, at), Color::WHITE.fade(clear));
                if clear < 1.0 {
                    ui.ctx.request_repaint();
                }
            }
            None => {
                let fill = ui.surface.fill_color();
                ui.painter().fill(at, 12.0, fill);
            }
        }
    }

    // The last line of `frame`: `self.photos.pics.update(ctx);`
}
```

`examples/gallery` is a whole app with a grid, a viewer and a comparison.

## Save data

```rust
use glass_kit::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    text: String,
    // For fields that are added later, so older files still open.
    #[serde(default)]
    stars: u8,
}

fn open(shell: &Shell) -> Vec<Entry> {
    load(&shell.folder.join("entries.json")).unwrap_or_default()
}

fn keep(shell: &Shell, all: &[Entry]) {
    save(&shell.folder.join("entries.json"), all);
}

fn small_things(shell: &mut Shell) {
    shell.settings.set("last page", 3);
    let page: usize = shell.settings.read("last page").unwrap_or(0);
    let _ = page;
}
```

Save when something has changed, not in every frame.

## A database

For more than about 10,000 entries. In `Cargo.toml`:
`glass-kit = { path = "kit", features = ["sqlite"] }`.

```rust,ignore
use glass_kit::db::{Db, rusqlite::params};

const SCHEMA: &str = "CREATE TABLE notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)";

// In `new`:
let db = Db::open(&shell.folder.join("notes.db"), 1, SCHEMA, &[]).expect("the database opens");

// Changes from the window do not wait:
db.later(|c| c.execute("INSERT INTO notes (text) VALUES (?)", params!["Hello"]).map(drop));

// Reading waits for the answer, so do it in a job. `Db` can be cloned.
let d = db.clone();
jobs.run(move || {
    let all = d.ask(|c| {
        let mut s = c.prepare("SELECT id, text FROM notes ORDER BY id DESC")?;
        let rows = s.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<Result<Vec<_>, _>>()
    });
    News::Notes(all)
});
```

## The internet

In `Cargo.toml`: `glass-kit = { path = "kit", features = ["web"] }`, or `["sqlite", "web"]` for both.

```rust,ignore
use glass_kit::web;

jobs.run(|| match web::text("https://example.com/") {
    Ok(text) => News::Page(text),
    Err(why) => News::Failed(why), // A sentence for the user: `shell.say(why)`
});

// JSON into your own type with `#[derive(Deserialize)]`:
jobs.run(|| match web::json::<Weather>("https://example.com/weather.json") {
    Ok(w) => News::Weather(w),
    Err(why) => News::Failed(why),
});

// A large file, with progress:
jobs.run_with(move |tell| {
    let done = web::download(&url, &file, |now, all| {
        tell.send(News::Loaded(now as f32 / all.unwrap_or(now).max(1) as f32))
    });
    tell.send(match done {
        Ok(()) => News::Ready,
        Err(why) => News::Failed(why),
    });
});
```

`web::agent()` is a complete `ureq` agent for everything else: headers, `post`, `send_json`.

## Keep a password or key

Encrypted by Windows for this user. Never put it in the settings file or in a log.

```rust
use glass_kit::prelude::*;
use glass_kit::secret;

fn key_field(ui: &mut Ui, shell: &mut Shell, typed: &mut String) {
    let file = shell.folder.join("key.bin");
    ui.add(TextEdit::new(typed).hint("Key").password().width(260.0));
    if small_button(ui, Id::new("save key"), "Save", true).clicked && !typed.is_empty() {
        match secret::save(&file, typed) {
            Ok(()) => shell.say("Saved"),
            Err(e) => shell.say(e),
        }
        typed.clear();
    }
}

fn key(shell: &Shell) -> Option<String> {
    secret::load(&shell.folder.join("key.bin"))
}
```

## Go on without a window, and tell the user

```rust
use glass_kit::prelude::*;
use glass_kit::{tray, win};

// `may_close` of the app: hide instead of closing while there is work.
fn may_close(working: bool, shell: &Shell) -> bool {
    if !working {
        return true;
    }
    let window = shell.window;
    win::hide(window);
    tray::show("My app is still working", move || {
        win::show(window);
        tray::hide();
    });
    false
}

// `woken` of the app runs also while there is no window. Messages take a
// moment, so they are sent from another thread.
// `png` is `include_bytes!("../art/icon.png")`. Windows wants it as a file.
fn tell(name: &'static str, png: &[u8], shell: &Shell, text: &str) {
    let (icon, window) = (shell.folder.join("icon.png"), shell.window);
    let _ = std::fs::write(&icon, png);
    let message = tray::Message { title: "Done".into(), text: text.into(), ..Default::default() };
    std::thread::spawn(move || {
        let _ = tray::announce(name, &icon, &message, move || win::show(window));
    });
}
```
