# The library: widgets, layout, painting

These parts come from rust-glass itself. For whole screens use the kit first (`kit.md`): `Cards` for lists and
grids, `shell.bar` for bars, `Unfold` for panels. Use this page for what goes into them.

All blocks marked `rust` compile. In your app `use glass_kit::prelude::*;` is the only import they need.

- [The three things you draw with](#the-three-things-you-draw-with)
- [Lookup: Ui, Painter, Rect, Color, text](#lookup-ui-painter-rect-color-text)
- [Layout](#layout)
- [Scrolling and long lists](#scrolling-and-long-lists)
- [Widgets](#widgets)
- [Menus, dialogs and windows](#menus-dialogs-and-windows)
- [Drag and drop](#drag-and-drop)
- [Custom painting and your own widgets](#custom-painting-and-your-own-widgets)
- [Images](#images)
- [Theme](#theme)
- [Keyboard, clipboard and links](#keyboard-clipboard-and-links)
- [Accessibility](#accessibility)
- [Common problems](#common-problems)

## The three things you draw with

- `ctx: &mut Context` is the window: input, theme, animations, popups. It is `ui.ctx` inside of a `ui`.
- `ui: &mut Ui` is a region that puts widgets one below the other, or side by side in `ui.horizontal`. You get
  one from `region(ctx, "name", rect, |ui| ...)`, `shell.bar`, `popup`, `Unfold` and `Cards`.
- `ui.painter()` draws shapes at exact places.

A widget draws itself and returns a `Response`. Fields: `clicked`, `changed`, `hovered`, `held`, `pressed`, `released`,
`double_clicked`, `secondary_clicked` (right click), `focused`, `delta` (how far it was dragged), `pointer`, `rect`, `id`.

What lies above what is decided by the `Order`: `Background`, `Content` (regions), `Bar`, `Window`, `Modal`, `Popup`,
`Toast`, `Tooltip`. Within one of them, what was clicked last is on top.

**Glass or flat?** `ui.button`, `ui.prominent_button`, `ui.icon_button`, `ButtonGroup`, `Panel` and `TextEdit` are glass when they
lie directly on the sheet, which is fine there. In a bar, a popup or a panel use `small_button`, `quiet` and
`MenuItem`, which are flat.

## Lookup: Ui, Painter, Rect, Color, text

```rust,ignore
// Space
ui.available_width() -> f32, ui.available_height() -> f32
ui.max_rect: Rect                   // all the space of this ui
ui.allocate(vec2(w, h)) -> Rect     // takes space for something you draw yourself
ui.space(10.0), ui.spacing = 6.0    // a gap once, or between all widgets from here on
ui.in_rect("id", rect, |ui| ...)    // lays out in a rectangle of your choice
ui.clip: Rect, ui.opacity: f32, ui.enabled: bool    // set the old value back afterwards

// Input
ui.interact(id, rect, Sense::Click) -> Response     // Sense::{Hover, Click, Press, Drag}
ui.allocate_response(vec2(w, h), Sense::Click) -> Response
ui.ctx.cursor = Cursor::Pointer;    // Default Pointer Text Grab ResizeHorizontal ResizeVertical NotAllowed
ctx.input.pointer: Option<Vec2>, .down, .scroll: Vec2, .modifiers.ctrl / .shift / .alt

// Colors that fit what they are drawn on
ui.surface.text_color(), .secondary_color(), .fill_color(), .strong_fill_color(), .separator_color(), .darkness() -> f32
ui.ctx.theme.accent
Color::hex(0xff9500), Color::rgb(1.0, 0.5, 0.0), Color::gray(0.2), Color::white(0.1), Color::black(0.3)     // the last two: alpha
Color::{WHITE BLACK BLUE GREEN RED ORANGE YELLOW PINK PURPLE TEAL INDIGO TRANSPARENT}
color.alpha(0.5)    // this alpha
color.fade(0.5)     // its alpha times this
color.lerp(other, 0.3), Color::from_hsv(0.6, 0.7, 0.9)

// Painter. `corner` is a number, or Corner::Capsule
let mut p = ui.painter();
p.fill(rect, corner, color)
p.gradient(rect, corner, start, end, vec2(0.0, 1.0))        // top to bottom
p.stroke(rect, corner, line_width, color)
p.shadow(rect, corner, softness, color)
p.liquid(&[rect1, rect2], &Liquid::new(radius, melt, color))   // up to four that run together, closer than melt
p.line(from, to, line_width, color)
p.arc(center, radius, line_width, start, how_far, color1, color2)   // radians, clockwise from the right
p.image(rect, corner, image, cover(aspect, rect), Color::WHITE)
p.icon(center, size, Icon::Star, color)
p.text(top_left, &layout, color)
p.text_centered(rect, &layout, color, 1.0)
p.blur(rect, corner, radius)                                // softens what is below

// Text
let layout = ui.layout_text("Hi", &TextStyle::new(14.0).weight(Weight::Semibold));      // layout.size: Vec2
TextStyle::new(13.0).mono().wrap(width).align(TextAlign::Center)    // Weight::{Regular, Medium, Semibold, Bold}

// Places. y grows downwards, all in points
rect(x, y, width, height), vec2(x, y), Vec2::splat(20.0), Vec2::ZERO, Rect::ZERO
Rect { min: vec2(0.0, 0.0), max: vec2(10.0, 10.0) }, Rect::from_min_size(min, size), Rect::from_center_size(center, size)
r.min, r.max, r.width(), r.height(), r.size(), r.center(), r.contains(point)
r.shrink(8.0), r.expand(8.0), r.shrink2(vec2(8.0, 0.0)), r.translate(vec2(0.0, 5.0)), r.scale_from_center(1.1, 1.1)
r.intersect(other), r.intersects(&other), r.union(other), r.clamp_inside(outer), r.lerp(&other, t)
```

## Layout

A `Ui` places widgets from top to bottom. These change that:

```rust
use glass_kit::prelude::*;

fn layout(ui: &mut Ui) {
    // Side by side, centered vertically.
    ui.horizontal(|ui| {
        ui.button("One");
        ui.button("Two");
    });
    // A row in the middle, and one at the right edge.
    ui.horizontal_centered(|ui| ui.button("Middle"));
    ui.horizontal_right(|ui| ui.button("Right"));

    // Three columns of the same width.
    ui.grid(3, 16.0, |ui, column| {
        ui.label(&format!("Column {column}"));
    });

    // A column of fixed width inside a row.
    ui.horizontal(|ui| {
        ui.vertical(180.0, |ui| {
            ui.strong("Title");
            ui.secondary("Subtitle");
        });
        ui.button("Open");
    });

    ui.padded(vec2(20.0, 10.0), |ui| ui.label("Inset"));
    ui.card(|ui| ui.label("On a card"));
    section(ui, "Title", |ui| {
        ui.label("On a card under a title");
    });
    ui.space(12.0);
    ui.separator();

    // Gap between widgets, from here on in this region.
    ui.spacing = 6.0;
}
```

`ui.available_width()` and `ui.available_height()` tell how much room is left. `ui.in_rect(id, rect, |ui| ...)` ignores the flow and lays out in a rectangle you choose. `ui.align = Align::Center` centers the widgets of a vertical layout.

`ui.add_enabled(condition, |ui| ...)` dims everything inside and blocks input while the condition is false.

Most widgets get their identity from their position in the layout. If widgets come and go, give the changing part its own `in_rect` with a stable id, or the state of the widgets after it moves along (a running animation, keyboard focus, an open menu).

## Scrolling and long lists

`ScrollArea::new()` scrolls vertically, `ScrollArea::horizontal()` sideways and `ScrollArea::both()` on two axes. An area fills the remaining height unless you call `.height(h)`. Two scroll areas in one `Ui` need different ids.

```rust
use glass_kit::prelude::*;

fn scrolling(ui: &mut Ui, photos: &[String], rows: &[String]) {
    // A row of cards. Children sit side by side.
    ScrollArea::horizontal().id("photos").height(140.0).fade_sides(24.0, 24.0).show(ui, |ui| {
        for p in photos {
            ui.button(p);
        }
    });

    // A table wider and taller than the view.
    ScrollArea::both().id("table").height(300.0).content_width(1600.0).show(ui, |ui| {
        ui.label("Wide content");
    });

    // A long list: only the rows in view are laid out.
    ScrollArea::new().id("rows").height(400.0).show_rows(ui, 28.0, rows.len(), |ui, range| {
        for i in range {
            ui.label(&rows[i]);
        }
    });
}
```

The wheel scrolls the innermost area under the pointer that scrolls on that axis. A horizontal row inside a page leaves the vertical wheel to the page and takes sideways swipes. Shift with the wheel scrolls sideways.

`show_rows` takes the height of one row and the number of rows, and calls your closure with the range that is visible, plus one row on each side. Each row has to be exactly that tall. The cost of a frame then depends on the height of the view, not on the length of the list, so a hundred thousand rows scroll as smoothly as ten.

`.fade(top, bottom)` and `.fade_sides(left, right)` dissolve content at the edges, `.insets(top, bottom)` keeps room for floating bars, and `scroll_offset` and `set_scroll_offset` in `widgets::scroll` save and restore the position.

For a readable column in a wide window, give a vertical area the full width and `.content_width(w)`. The column is centered and the scroll bar stays at the edge of the window. `.bar_inset(d)` moves the bar away from the edge. Outside a scroll area, `ui.with_max_width(w, ...)` centers a column the same way.

A widget of your own that scrolls registers its rectangle with `ui.scroll_wheel(id, rect, x, y)`, which cuts it to the clip of the `Ui` and returns the wheel movement it receives.

## Widgets

Most widgets have a short form on `Ui` and a builder with more options, added with `ui.add`.

```rust
use glass_kit::prelude::*;

#[derive(Default)]
struct Form {
    name: String,
    password: String,
    notes: String,
    query: String,
    volume: f32,
    steps: f32,
    size: f32,
    count: i32,
    wifi: bool,
    agree: bool,
    choice: usize,
    range: usize,
    quality: usize,
    tags: usize,
}

fn form(ui: &mut Ui, f: &mut Form, color: &mut Color) {
    // Text
    ui.heading("Heading");
    ui.subheading("Subheading");
    ui.label("Body text. Wraps at the width of the region.");
    ui.secondary("Less important");
    ui.caption("Small");

    // Buttons
    ui.horizontal(|ui| {
        ui.button("Regular");
        ui.prominent_button("Primary");
        ui.add(Button::new("Clear").clear());
        ui.add(Button::new("Plain").plain());
        ui.add(Button::new("Delete").icon(Icon::Trash).tinted(Color::RED));
        ui.add(Button::new("Large").large());
        ui.icon_button(Icon::Plus).on_hover_text(ui, "New item");
    });
    if let Some(i) = ButtonGroup::new(&[(Icon::Share, "Share"), (Icon::Copy, "Copy")]).show(ui) {
        println!("clicked {i}");
    }
    let drops = [(Icon::Camera, Color::ORANGE), (Icon::Photo, Color::GREEN)];
    if let Some(i) = SplitButton::new(Icon::Plus, &drops).show(ui) {
        println!("picked {i}");
    }

    // Values
    ui.slider(&mut f.volume, 0.0..=1.0);
    ui.add(Slider::new(&mut f.steps, 0.0..=8.0).step(1.0).width(300.0).tint(Color::PURPLE));
    ui.add(Stepper::new(&mut f.count, 0..=10));
    ui.add(DragValue::new(&mut f.size).range(0.0..=100.0).speed(0.5).suffix(" pt"));
    ui.color_picker(color);

    // Choices
    ui.toggle(&mut f.wifi, "Wi-Fi");
    ui.checkbox(&mut f.agree, "Agree");
    ui.radio(&mut f.choice, 0, "First");
    ui.radio(&mut f.choice, 1, "Second");
    ui.segmented(&mut f.range, &["Day", "Week", "Month"]);
    ui.add(Segmented::new(&mut f.tags, &["All", "Photos", "Links"]).fit());
    ComboBox::new(&mut f.quality, &["Low", "High"]).width(160.0).show(ui);

    // Text input
    ui.text_edit(&mut f.name, "Name");
    ui.search_field(&mut f.query, "Search");
    ui.add(TextEdit::new(&mut f.password).hint("Password").password());
    ui.add(TextEdit::new(&mut f.notes).hint("Notes").rows(4).width(400.0));

    // Status
    ui.progress(0.4);
    ui.add(ProgressBar::new(0.4).height(4.0).tint(Color::GREEN).track(Color::gray(0.8)));
    // The label shrinks until it fits inside the ring with the padding to spare.
    ui.add(Gauge::new(0.7, "Battery").size(80.0).thickness(8.0).label_padding(8.0));
    ui.spinner();

    // Grouping
    section(ui, "Network", |ui| {
        SettingsRow::new("Wi-Fi").icon(Icon::Wifi, Color::BLUE).show(ui, |ui| {
            ui.add(Toggle::new(&mut f.wifi));
        });
    });
    ui.collapsing("Details", |ui| {
        ui.label("Hidden until opened");
    });
    table(ui, &["Name", "Size"], &[vec!["readme".into(), "4 KB".into()]]);
}
```

A `Response` tells what happened: `clicked()`, `changed()`, `hovered()`, and fields such as `held`, `double_clicked`, `secondary_clicked`, `delta` and `rect`.

`Icon::ALL` lists the built in icons. They are vectors and stay sharp at any size.

## Menus, dialogs and windows

`MenuButton` turns into its menu when clicked. Items do not close it on their own, so close it when one was chosen:

```rust
use glass_kit::prelude::*;

fn options(ui: &mut Ui, sort: &mut usize) {
    let mut close = false;
    let menu = MenuButton::new("Options").icon(Icon::Sliders).show(ui, |ui| {
        for (i, name) in ["Sort by name", "Sort by date"].iter().enumerate() {
            if ui.add(MenuItem::new(name).checked(*sort == i)).clicked() {
                *sort = i;
                close = true;
            }
        }
        ui.separator();
        close |= ui.add(MenuItem::new("Delete").icon(Icon::Trash).destructive()).clicked();
    });
    if close {
        ui.ctx.set_popup(menu.id, false);
    }
}
```

The other overlays take a `&mut bool` that says whether they are open. Call them every frame, also while closed, so they can animate out:

```rust
use glass_kit::prelude::*;

#[derive(Default)]
struct Overlays {
    confirm: bool,
    details: bool,
    inspector: bool,
}

fn overlays(ctx: &mut Context, o: &mut Overlays) {
    // The last button is the primary one.
    let buttons = ["Cancel", "Delete"];
    let picked = alert(ctx, Id::new("confirm"), &mut o.confirm, "Delete file?", "It is gone for good.", &buttons);
    if picked == Some(1) {
        ctx.toast(Some(Icon::Check), "Deleted");
    }

    // Rises from the bottom edge and can be flicked away.
    sheet(ctx, Id::new("details"), &mut o.details, 460.0, 320.0, |ui| {
        ui.heading("Details");
    });

    Window::new("Inspector").pos(vec2(300.0, 120.0)).width(260.0).open(&mut o.inspector).show(ctx, |ui| {
        ui.label("Drag me by the title. Double click to fold.");
    });
}
```

`modal` is an `alert` with your own content. Escape closes menus, alerts, modals and sheets.

`context_menu(ui.ctx, &response, width, |ui| ...)` opens a menu on a right click on the widget that returned `response`. `response.on_hover_text(ui, "text")` shows a tooltip.

## Drag and drop

For cards use `Cards` with `.reorder()` or `Drag::Carry` (`kit.md`). This is for everything else.

`ui.drag_source(id, payload, |ui| ...)` makes its content draggable. A press lifts the content onto a glass plate and its place in the layout fades. Once the pointer moves a few points, the plate follows it. When the button is let go, the plate keeps the speed it had, flies on to the place of the item and sets down there; the item in the list stays hidden until it has landed. An item that can move from one list to another needs the same id in both, so it lands from where it was let go: give it one with `ui.drag_source_id(Id::new(key), payload, |ui| ...)`, which uses the id as it is. `ui.drop_zone::<P, _>(id, min_size, |ui| ...)` lights up while a payload of type `P` is over it and returns the payload in the frame it is dropped. Escape cancels a drag.

```rust
use glass_kit::prelude::*;

struct Board {
    todo: Vec<String>,
    done: Vec<String>,
}

fn board(ui: &mut Ui, b: &mut Board) {
    ui.horizontal(|ui| {
        ui.vertical(240.0, |ui| {
            for (i, task) in b.todo.iter().enumerate() {
                // The id must follow the item, not its position.
                ui.drag_source(("task", task.as_str()), i, |ui| {
                    ui.button(task);
                });
            }
        });
        let (_, dropped) = ui.drop_zone::<usize, _>("done", vec2(240.0, 200.0), |ui| {
            for task in &b.done {
                ui.label(task);
            }
        });
        if let Some(i) = dropped {
            b.done.push(b.todo.remove(i));
        }
    });
}

fn tasks(ui: &mut Ui, list: &mut Vec<String>) {
    // Drag items up and down to change the order. The others make room.
    ui.reorder("tasks", list, |ui, task| {
        ui.label(task);
    });
}
```

The payload can be any type that is `Clone` and `'static`. Zones only react to their own type, so a list of files and a list of colors on one screen do not mix. For your own drop targets, `ctx.dragged::<P>()`, `ctx.drag_over::<P>(rect)` and `ctx.take_drop::<P>(rect)` are the parts the zone is built from.

Files dropped on the window from outside arrive in `GlassApp::dropped`.

## Custom painting and your own widgets

`ui.painter()` draws into the current region. A widget is a struct with a `ui` method:

```rust
use glass_kit::prelude::*;

struct Stars<'a> {
    rating: &'a mut usize,
}

impl Widget for Stars<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let mut r = ui.allocate_response(vec2(150.0, 30.0), Sense::Click);
        if r.clicked()
            && let Some(p) = r.pointer
        {
            *self.rating = (((p.x - r.rect.min.x) / 30.0) as usize + 1).min(5);
            r.changed = true;
        }
        let off = ui.surface.strong_fill_color();
        let mut p = ui.painter();
        for i in 0..5 {
            let center = vec2(r.rect.min.x + 15.0 + 30.0 * i as f32, r.rect.center().y);
            let color = if i < *self.rating { Color::YELLOW } else { off };
            p.icon(center, 24.0, Icon::Star, color);
        }
        r
    }
}

fn rate(ui: &mut Ui, rating: &mut usize) {
    if ui.add(Stars { rating }).changed() {
        ui.ctx.toast(None, format!("{rating} stars"));
    }
}
```

The painter has `fill`, `gradient`, `stroke`, `shadow`, `line`, `arc`, `image`, `icon`, `text`, `text_centered`, `glass` and `blur`. `blur` softens what is already painted in a rectangle, for content that comes into focus as it appears. `ui.surface` gives the text and fill colors that fit what the widget is drawn on.

For a glass element of your own, `ui.glass` measures the backdrop and returns the surface to pick the label color from:

```rust
use glass_kit::prelude::*;

fn badge(ui: &mut Ui, text: &str) {
    let layout = ui.layout_text(text, &TextStyle::new(13.0).weight(Weight::Semibold));
    let r = ui.allocate(layout.size + vec2(28.0, 14.0));
    let id = ui.next_id();
    let material = ui.ctx.theme.regular;
    let surface = ui.glass(id, r, Corner::Capsule, material, true);
    ui.painter().text_centered(r, &layout, surface.text_color(), 1.0);
}

// Two shapes in one element fuse like drops.
fn drops(ui: &mut Ui, gap: f32) {
    let r = ui.allocate(vec2(200.0, 60.0));
    let left = GlassShape::new(rect(r.min.x, r.min.y, 60.0, 60.0), Corner::Capsule);
    let right = GlassShape::new(rect(r.min.x + 60.0 + gap, r.min.y, 60.0, 60.0), Corner::Capsule);
    let mut glass = Glass::group(vec![left, right], ui.ctx.theme.regular).fuse(20.0);
    let id = ui.next_id();
    ui.ctx.prepare_glass(id, &mut glass, true);
    ui.painter().glass(&glass);
}
```

`ctx.get`, `ctx.try_get` and `ctx.set` store small state for a widget under its id and type. State of a widget that is no longer drawn is dropped after a while, so keep anything that matters in your own struct.

## Images

Pictures from files or the internet: use `Pics` (`kit.md`). A single picture that belongs to the app:

```rust
use glass_kit::prelude::*;
use glass_kit::image;

// Once, in `new`. Keep the id in the app: `logo: ImageId`.
fn logo(ctx: &mut Context, png: &[u8]) -> ImageId {
    let p = image::load_from_memory(png).expect("a picture").to_rgba8();
    ctx.add_image(p.width(), p.height(), p.into_raw())
}

fn show(ui: &mut Ui, logo: ImageId) {
    let at = ui.allocate(vec2(120.0, 80.0));
    ui.painter().image(at, 12.0, logo, cover(1.5, at), Color::WHITE);
}
```

`png` is `include_bytes!("../art/logo.png")`. Never call `add_image` in every frame. Free it with
`ctx.remove_image(id)`.

## Theme

The kit sets `dark` and the glass from the settings of the user in every frame. The rest is yours, and
setting it once in `new` is enough:

```rust
use glass_kit::prelude::*;

fn my_look(ctx: &mut Context) {
    ctx.theme.accent = Color::hex(0xff7a45);
}
```

Useful fields: `accent`, `body_size` (14), `caption_size` (12), `title_size` (24), `control_height` (36), `spacing` (10),
`reduce_motion`, `dark` (read only here, the user decides). Glass materials are in `glass.md`.

Text uses the font of Windows. For another one: `ctx.text.add_font(include_bytes!("../art/font.ttf").to_vec())` in
`new`, then `ctx.text.sans = "Name of the font".into()`.

## Keyboard, clipboard and links

Tab and Shift+Tab move the focus, and scroll areas scroll to show the focused widget. Space and Enter press, arrow keys move sliders, segments and tabs.

```rust
use glass_kit::prelude::*;

fn shortcuts(ctx: &mut Context, saved: &mut bool) {
    // Control on Windows and Linux, Command on macOS.
    if ctx.input.modifiers.command && ctx.input.take_key(Key::Char('s')) {
        *saved = true;
        ctx.toast(Some(Icon::Check), "Saved");
    }
}

fn links(ui: &mut Ui) {
    ui.hyperlink("Source code", "https://github.com/MasterKPG/rust-glass");
    if ui.button("Copy").clicked() {
        ui.ctx.copy_text("text for the clipboard");
    }
}

fn quit(ctx: &mut Context) {
    // Handled by the window after this frame.
    ctx.host_commands.push(HostCommand::Close);
}
```

`take_key` consumes the press, so a widget drawn later does not see it. `ctx.input` also has the pointer position, buttons, scroll and typed text.

Text fields undo with Ctrl+Z and redo with Ctrl+Shift+Z or Ctrl+Y (Command on macOS). Typing undoes a word at a time, while paste, cut and deleting a selection are steps of their own. When the app changes the text itself, the history of that field starts over.

Input methods for Chinese, Japanese, Korean and other scripts work in every text field. The text being composed shows underlined at the caret, and the candidate window of the system opens next to it.

## Accessibility

Screen readers see every built in widget with its role, name, value and state, and can operate it: press buttons, flip switches, move sliders, pick tabs and segments, and set the text of fields. The tree goes to the platform through [AccessKit](https://accesskit.dev). It is built only while a screen reader listens, so an app without one pays nothing.

It has been checked with Windows UI Automation. VoiceOver on macOS and Orca on Linux have not been tried yet.

Widgets without text of their own, such as a slider, need a name:

```rust
use glass_kit::prelude::*;

fn volume(ui: &mut Ui, v: &mut f32) {
    let r = ui.slider(v, 0.0..=1.0);
    ui.ctx.access_label(r.id, "Volume");
}
```

`SettingsRow` names the controls at its end after its title, so a settings list needs nothing extra. Your own widgets describe themselves with `ui.access`, which returns `None` while no screen reader listens:

```rust
use glass_kit::prelude::*;

fn star(ui: &mut Ui, on: &mut bool) {
    let r = ui.allocate_response(vec2(28.0, 28.0), Sense::Click);
    if r.clicked {
        *on = !*on;
    }
    if let Some(n) = ui.access(r.id, Role::CheckBox, r.rect) {
        n.label("Favorite").toggled(*on);
    }
    ui.ctx.focusable(r.id);
    ui.painter().icon(r.rect.center(), 20.0, Icon::Star, Color::YELLOW.fade(if *on { 1.0 } else { 0.3 }));
}
```

A click from a screen reader arrives through `Response::clicked` like any other. Steps on sliders arrive as arrow keys. New text for a field arrives through `ctx.take_access_text(id)`, which `TextEdit` handles. In tests, `ctx.set_accessibility(true)` turns the tree on, `ctx.access_nodes()` lists what was described and `Event::Access` sends a request.

## Common problems

**A menu stays open after a click on an item.** Close it with `ui.ctx.set_popup(menu.id, false)`.

**Two panels share their state.** Their ids are equal. Ids of panels, regions and overlays have to be unique in the window. Windows use their title.

**A dialog disappears without an animation.** It is called only while open. Call it every frame and let the `bool` decide.

**An animation stops halfway.** Nothing asks for the next frame. Use `ctx.animate` or call `ctx.request_repaint()`.

**The page shows the old selection for one frame after a click.** The page is drawn before the control that changed it. Call `ctx.request_relayout()` when the selection changes, or draw the control first.

**Glass lost its shadow on a slow machine.** The window stepped down its quality to keep up. Set `ctx.quality = Quality::Full` to keep the full look at any frame rate.

**A screen reader reads a control without a name.** It has no text of its own. Name it with `ui.ctx.access_label(response.id, "Name")`.

**A dragged item jumps back to another one.** Its `drag_source` id comes from its position. Use something that belongs to the item, such as its name or key.

**`run` returns an error about the adapter or the surface.** The driver offers none of Vulkan, DirectX 12 and Metal, or the window cannot be drawn to. Update the GPU driver.
