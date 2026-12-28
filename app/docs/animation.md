# Animation: the full guide

- [How it works](#how-it-works)
- [What you get without doing anything](#what-you-get-without-doing-anything)
- [The table of movements](#the-table-of-movements)
- [How to animate something](#how-to-animate-something)
- [Things that change their place](#things-that-change-their-place)
- [Appear and leave](#appear-and-leave)
- [Pages](#pages)
- [Something grows out of something](#something-grows-out-of-something)
- [Dragging](#dragging)
- [Pictures, zoom and swiping](#pictures-zoom-and-swiping)
- [Scrolling by itself](#scrolling-by-itself)
- [Clocks, progress, numbers](#clocks-progress-numbers)
- [A spring of your own](#a-spring-of-your-own)
- [How to check a movement](#how-to-check-a-movement)
- [When it feels wrong](#when-it-feels-wrong)

## How it works

`frame` draws the whole window anew, up to 240 times a second. A movement is a number that is a bit different in
every frame. `ctx.animate(id, goal, tuning)` keeps such a number for you: it follows `goal` on a **spring** and
returns where it is now.

A spring has no start and end time. When the goal changes halfway, it turns around from where it is, with the
speed it has. That is why springs feel alive and timed animations feel stiff.

`Tuning::new(response, damping)`:

- `response`: seconds until it is about there. 0.2 is quick, 0.4 is calm, above 0.5 is slow.
- `damping`: 1.0 arrives without going too far, 0.85 has a touch of life, 0.6 bounces.

`ctx.animate` asks for the next frame as long as it moves, and stops asking when it has arrived. Then the window
sleeps and uses nothing.

## What you get without doing anything

`Cards`: sorting, filtering, adding, deleting, dragging, zooming, resizing, hover, selection. Give it another list,
that is all. `shell.tabs`, `views`, `bar`, `search`, `say`: coming and going. `Pages`: sliding. `Unfold`, `Viewer`, `Compare`,
`popup`: growing out of where they come from and back. All buttons, switches, sliders: hover and press.

So the usual work is: call them, and don't stand in the way. For that:

- Call them in **every** frame, also when they are not there. `on` says whether they are. A bar inside `if` can't
  leave smoothly.
- Give everything an **id from its item**.
- Never build a new `Cards`, `Pages` or `Unfold` in `frame`. They live in the app.

## The table of movements

These values were tuned by hand, many rounds, on a 240 Hz screen. Use them.

| What moves | Tuning or time | Details |
|---|---|---|
| Hover, small switches | `Tuning::SNAP` (0.22, 1.0) | |
| Press | `Tuning::PRESS` (0.36, 0.62) | to 92 to 96 percent of the size |
| Things in general | `Tuning::SMOOTH` (0.38, 0.86) | charts, sizes, bars that change their width |
| Turned on: check, heart | `motion::POP` (0.34, 0.55) | from 0 to full size, only if it was on screen before |
| Playful, large | `Tuning::BOUNCY` (0.48, 0.68) | rarely |
| Cards to a new place | `motion::GLIDE` (0.44, 0.82) | |
| Cards that appear | 0.24 s, size 0.84 to 1 | from top to bottom, the last 0.07 s later |
| Cards that leave | 0.2 s, to size 0.78, clear | before the others close the gap |
| Pages | (0.3, 1.0), 40 points sideways | the old one fades out the other way |
| Bars come, go | (0.3, 1.0), (0.2, 1.0) | 16 points from their edge |
| Opening out of a card | middle (0.38, 0.86), size (0.38, 0.92) | |
| Closing back | (0.30, 1.0) | |
| Dark behind a viewer | 0.36 s in, 0.30 s out | |
| Next picture | (0.32, 1.0) | faster than every 0.18 s: a fade of 0.14 s instead |
| Zoom and moving a picture | (0.18, 1.0) | the point below the mouse stays there |
| Dragged cards behind the first | response 0.26, 0.29, 0.32 | at most 3 are shown |
| Dropped cards land | response 0.34 and 0.012 more for each, damping 0.86 | |
| Selection ring | (0.2, 0.8) | |
| Scrolling to an item | (0.5, 1.0) | at most 1.4 heights of the view |
| Light on a found item | 0.9 s on, 0.7 s fade | |
| Message | (0.36, 0.78) | stays 4.5 s, with Undo 6 s |
| Picture that has loaded | 0.18 s fade, full size 0.12 s | |
| Window fills the screen | 0.26 s | |

Three rules behind it:

1. **Coming 0.3, going 0.2.** What leaves is not interesting any more.
2. **What a finger does is quick, what the app does is calm.** Hover, press and zoom around 0.2, moving around 0.4.
3. **A bounce only for what the user touched**: a press, a check, a drop. Panels and pages don't bounce.

## How to animate something

Always these steps: where is it now (goal), the spring, draw with its value.

```rust
use glass_kit::prelude::*;

/// A round button that grows under the pointer, gives way when pressed, and fills when it is on.
fn round(ui: &mut Ui, id: Id, icon: Icon, name: &str, on: &mut bool) {
    let at = ui.allocate(vec2(44.0, 44.0));
    let r = ui.interact(id, at, Sense::Click);
    *on ^= r.clicked;
    if let Some(a) = ui.access(id, Role::Button, at) {
        a.label(name).toggled(*on);
    }
    // One spring for each thing that changes, each with an id of its own.
    let hover = ui.ctx.animate_bool(id.with("hover"), r.hovered, Tuning::SNAP);
    let press = ui.ctx.animate_bool(id.with("press"), r.held, Tuning::PRESS);
    let lit = ui.ctx.animate_bool(id.with("lit"), *on, Tuning::SMOOTH);
    let size = 1.0 + 0.04 * hover - 0.08 * press;
    let (accent, fill, text) = (ui.ctx.theme.accent, ui.surface.fill_color(), ui.surface.text_color());
    let mut p = ui.painter();
    let shape = at.scale_from_center(size, size);
    p.fill(shape, Corner::Capsule, fill.fade(0.6 + 0.6 * hover));
    // Colors: draw the second one over it, more or less clear.
    p.fill(shape, Corner::Capsule, accent.fade(lit.clamp(0.0, 1.0)));
    p.icon(at.center(), 20.0 * size, icon, text.lerp(Color::WHITE, lit.clamp(0.0, 1.0)));
}
```

- A spring with a bounce goes a little above 1 and below 0. Use `.clamp(0.0, 1.0)` for opacity and colors, not for sizes.
- Animate place, size and opacity. Don't animate the width of text, the text jumps from line to line.
- Several springs at once are fine. Thousands of them only for what is on screen.

## Things that change their place

In `Cards` it happens by itself. For your own layout use `glide`:

```rust
use glass_kit::prelude::*;

/// Rows that swap their places smoothly when `order` changes.
fn ranking(ui: &mut Ui, order: &[(u64, String)]) {
    for (id, name) in order {
        let place = ui.allocate(vec2(ui.available_width(), 34.0));
        // The id belongs to the player, so the spring follows the player.
        let origin = ui.max_rect.min;
        let at = glide(ui.ctx, Id::new(("player", id)), place, origin);
        let text = ui.surface.text_color();
        text_line(ui, at.min + vec2(0.0, 8.0), name, &TextStyle::new(14.0), text, at.width());
    }
}
```

`origin` is where the content starts. In a scroll area it moves with the scrolling, so scrolling is not smoothed:
content sticks to the wheel, only real changes glide.

## Appear and leave

```rust
use glass_kit::prelude::*;

/// Something that is there while `on`. It comes from below and leaves faster.
fn badge(ctx: &mut Context, shell: &Shell, on: bool, text: &str) {
    let tuning = if on { Tuning::new(0.3, 1.0) } else { Tuning::new(0.2, 1.0) };
    let t = ctx.animate_bool(Id::new("badge"), on, tuning);
    if t < 0.01 {
        return; // Gone. Up to here it is drawn, also when `on` is false.
    }
    let middle = shell.body.center() + vec2(0.0, 16.0 * (1.0 - t));
    region(ctx, "badge", Rect::from_center_size(middle, vec2(260.0, 40.0)), |ui| {
        ui.opacity = t;
        ui.horizontal_centered(|ui| ui.strong(text));
    });
}
```

What is about to leave often has no data any more (the note is deleted, the number is 0). Keep the last value to
draw until it is gone, or the text changes while it fades.

Don't let things appear when a page opens for the first time or scrolls into view. Movement means "something
has changed". `Cards` and `pop` know the difference (`known`).

## Pages

`Pages::show(ctx, tab, area, |ctx, page, area| ...)`. While they change, the closure runs twice in a frame, once
for the old page and once for the new one. So draw what the number `page` says, never `self.tab`. The old page
gets no clicks. Bars of one page use `on = self.tab == n`, not `page`.

A tab further right comes from the right, one further left from the left.

## Something grows out of something

A click on a card opens an editor: the card itself becomes the editor. People then know where it is and where
it goes back to.

1. Remember where the card is: `cards.place(id)`.
2. `self.open = Some((id, Unfold::new(place)))`.
3. In every frame: `cards.hidden = Some(id)` (the card is out), `unfold.show(ctx, shell.body, id, large, home, ..)`.
4. `home` is `cards.place(id)` again, as the card can have moved meanwhile. `None` if it is gone: then it fades.
5. When `show` returns `false`: `self.open = None; cards.hidden = None`.

The content of the panel is laid out for the large size from the beginning and fades in, so text doesn't
wrap differently in every frame. The starter does all of this in `show_editor`.

For a button that becomes a menu: `popup(ctx, id, button_rect, width, ..)` does the same.

## Dragging

`Cards` does it all: the card lifts onto a plate of glass and follows the pointer exactly, no spring, as a delay
between hand and card feels broken. The others make room with `GLIDE`. On letting go it flies to its place from
where it was, with the speed of the hand. At the edge of the view it scrolls.

Your own target: light it up with `ctx.drag_over::<Carry>(rect)` and an `animate_bool`, take it with
`ctx.take_drop::<Carry>(rect)`.

For a slider or a divider of your own: `Sense::Drag` and `value += r.delta.x`. Nothing between hand and value.

## Pictures, zoom and swiping

`Viewer` does all of this. The ideas, for something of your own:

- The picture flies from its card with one spring for the middle and one for the size, cropped like the card at
  first and whole at the end.
- Show the small picture at once, large and soft, and fade the full one over it. Never wait for it.
- Zoom goes to a goal on a (0.18, 1.0) spring, and the point below the mouse is kept: the middle follows from
  the size, not from a second spring.
- The next picture starts with the speed of the last one, so quick presses become one movement. Above five a
  second it fades.

## Scrolling by itself

`cards.reveal(id)` scrolls to a card and lights it up. For your own page: `Roll`. It never travels more than 1.4
heights: from further away it jumps closer first and then rolls the rest, so it always takes the same short time. A
touch of the wheel stops it.

## Clocks, progress, numbers

Things that change on their own must not keep the window awake at 240 frames a second.

- A clock: `ctx.request_repaint_after(Duration::from_millis(100))`, and draw what the time says.
- The ring of a timer: `ctx.animate(id, whole_seconds / 60.0, Tuning::SMOOTH)`. With a goal that changes in every
  frame the spring never rests, and the window never sleeps.
- Progress of a job: the job sends a step, which wakes the window. `ctx.animate` on the part that is done makes
  it smooth. Don't send more than about 30 steps a second.
- Something that turns: `ui.spinner()`. It keeps the window awake, so only while there is work.
- A number that counts up: `ctx.animate(id, value as f32, Tuning::SMOOTH).round()`.

`ctx.request_repaint()` is for something that moves in this very frame and is not a spring, like a fade by time:

```rust
use glass_kit::prelude::*;

/// Fades in over 0.2 seconds from `since` (a value of `ctx.time`).
fn fade_in(ctx: &mut Context, since: f64) -> f32 {
    let t = ((ctx.time - since) / 0.2).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease(t)
}
```

## A spring of your own

When a movement needs its speed, or two goals (such as throwing something), keep the spring in your struct:

```rust
use glass_kit::prelude::*;

struct Card {
    at: Spring2d,
}

impl Card {
    /// Moves to `goal` and returns where it is.
    fn go(&mut self, ctx: &mut Context, goal: Vec2) -> Vec2 {
        let (tuning, dt) = (ctx.tuning(Tuning::new(0.4, 0.85)), ctx.dt);
        // `step` returns `true` while it moves.
        if self.at.step(goal, tuning, dt) {
            ctx.request_repaint();
        }
        self.at.value()
    }

    /// Lets go of it with the speed of the hand.
    fn throw(&mut self, hand: Vec2, speed: Vec2) {
        self.at.set(hand);
        self.at.x.velocity = speed.x;
        self.at.y.velocity = speed.y;
    }
}
```

There are `Spring` (a number), `Spring2d` and `SpringRect`. `ctx.tuning(..)` turns bounces off for people who
don't want movement (`ctx.theme.reduce_motion`). `ctx.animate` does that by itself.

## How to check a movement

`s.press_on("Name")?; s.film("name")?;` makes one picture with eight moments, 50 ms apart. `press_on` does not wait,
`click_on` waits until all is still, so a film after it shows nothing. Look for:

- Is it there in every moment? Nothing blinks, nothing is there twice.
- Does it start where it was and end where it belongs?
- Does text wrap differently halfway?
- Do things fly across each other? Then far ones have to fade instead.
- Is it done in the sixth picture (0.3 s)? The last ones should be nearly the same.

Can't see pictures? The text file beside the film has the places of the last moment. Take two or three
`s.step(&[])` and `s.save(..)` in between and compare the places in the text files: they have to go evenly from the
start to the end.

## When it feels wrong

| It feels | Because | Do |
|---|---|---|
| Stiff, mechanical | timed, linear | a spring |
| Slow | response above 0.45, or one thing waits for the other | 0.3 to 0.4, and start all at once |
| Nervous | too much bounce, too many things | damping 0.85 to 1.0, move only what changed |
| It jumps at the start | another id, or the start is not where it was drawn | the id of the item, `cards.place(id)` |
| It jumps at the end | rounding, or another thing is drawn from then on | draw the same thing before and after |
| Everything moves when scrolling | `glide` without the right `origin` | `ui.max_rect.min` of the scroll area |
| Cards fly in from the corner | the first place was (0, 0) | don't draw before the place is known |
| Wrong cards move | ids from the position | ids from the item |
| It never stops, the fan turns on | goal changes in every frame, `request_repaint` without a condition | see "Clocks" |
| Stutters at the start | slow work in that frame: a file, a large text, a big picture | `Jobs`, `Pics`, or prepare it the frame before |
| A lag behind the mouse | a spring between hand and thing | none while dragging |
