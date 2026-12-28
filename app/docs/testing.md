# Testing: see the app without opening it

- [The command](#the-command)
- [Write the script](#write-the-script)
- [All steps](#all-steps)
- [Read the result without seeing pictures](#read-the-result-without-seeing-pictures)
- [What report.txt says, and what to do](#what-reporttxt-says-and-what-to-do)
- [Checklist for every screen](#checklist-for-every-screen)
- [The real window](#the-real-window)
- [Tests of the logic](#tests-of-the-logic)
- [What this does not test](#what-this-does-not-test)

## The command

```powershell
cargo run --release -- --shots pictures
cargo run --release -- --shots pictures-small --size 900x600
```

No window opens. The app gets an empty data folder and a made-up desktop, clicks through `src/shots.rs` and writes
pictures, a text for each picture, and `report.txt`. Dialogs, taskbar and messages do nothing in a test. Real
data is never touched. It takes 5 to 20 seconds. If the script stops at an error, the program ends with code 1, says why, and
saves a picture `failed`.

In PowerShell a windowed exe does not make the shell wait. `cargo run` waits, or use
`Start-Process -Wait .\target\release\my-app.exe "--shots pictures"`.

## Write the script

Go to every page, open everything that opens, and do every important thing once. Look at the screen before and
after.

```rust
use glass_kit::prelude::*;

fn script<A: GlassApp>(s: &mut Shots<A>) -> Result<(), String> {
    s.save("start")?;

    // Something opens: film the movement, then save how it looks at rest.
    s.press_on("New note")?;
    s.film("new note opens")?;
    s.click_on("Title")?; // A field is found by its hint
    s.text("Milk");
    s.save("new note")?;
    s.click_on("Done")?;
    s.save("one more card")?;

    // The page it was, is it still there after deleting and Undo?
    s.right_click_on("Milk")?;
    s.save("menu")?;
    s.click_on("Delete")?;
    s.click_on("Undo")?;
    s.save("back again")?;

    s.click_on("Settings")?;
    s.save("settings")?;
    s.click_on("Glass")?;
    s.click_on("Dark")?;
    s.save("light")?;
    Ok(())
}
```

If the app starts empty, fill it with made-up things, so there is something to see: `s.with(|app, ctx, shell| app.fill(shell))`, or in
`new` when `shell.testing` is `true`. Include a very long title, an empty text and a few hundred things. Made-up
things belong only there, a real app starts empty:

```rust,ignore
notes: load(&shell.folder.join("notes.json")).unwrap_or_else(|| if shell.testing { examples() } else { Vec::new() }),
```

## All steps

| Step | What it does |
|---|---|
| `s.save("name")?` | Picture and text |
| `s.film("name")?` | Eight moments, 50 ms apart, in one picture |
| `s.film_with("name", 12, 1)?` | 12 moments, one frame (17 ms) apart |
| `s.click_on("Text")?` | Clicks what has this text or name, scrolls to it if needed, waits until all is still |
| `s.press_on("Text")?` | The same without waiting. Use it before `film` |
| `s.double_click_on`, `s.right_click_on` | |
| `s.drag_on("Text", vec2(500.0, 300.0))?` | Drags it there and lets go |
| `s.hold(from, to)`, then `s.save(..)`, `s.let_go()` | To see it while it is dragged |
| `s.click(x, y)`, `press`, `double_click`, `right_click`, `point(x, y)` | By place, in points |
| `s.scroll(x, y, 400.0)` | The wheel, down |
| `s.text("abc")`, `s.key(Key::Enter)`, `s.ctrl('a')` | The keyboard |
| `s.find("Text")` | `Option<Rect>`, where it is |
| `s.wait(1.5)` | Real time, for jobs |
| `s.rest()`, `s.step(&[])` | Until all is still, or a single frame |
| `s.app()`, `s.with(\|app, ctx, shell\| ..)`, `s.shell()`, `s.ctx()` | Look into the app, or change it |

**Which one is meant by "Text"?** Upper and lower case are the same. The whole name comes first, then a part of a
name. Buttons, cards and fields come before plain text, and what lies above comes before what lies below. So
`click_on("Reading")` finds the card "Reading", not the check "Reading Today". If two things have the same name, give
them different ones in `ui.access(..)`, that is better for screen readers too: "Delete Milk", not "Delete".

**Closing.** Panels, menus and pictures: `s.key(Key::Escape); s.rest();`. The settings: `s.click_on("Close Settings")?`.
Only `Close` is the button that ends the app.

Check facts too, not only pictures. `shots.rs` is another file than `app.rs`, so it only sees what is `pub` there:
write `pub notes: Vec<Note>` (and `pub struct Note`), or add a small `pub fn`:

```rust,ignore
if s.app().notes.len() != 11 {
    return Err(format!("expected 11 notes, there are {}", s.app().notes.len()));
}
```

## Read the result without seeing pictures

`01-board.txt` looks like this:

```text
The sheet of glass is at 22,22 1196 x 776. Places are x,y width x height in points.
This frame took 0.4 ms on the processor.

Label        75,117 60 x 20         "Drag me"
Button       56,101 208 x 150       "Drag me"
Tab          501,722 86 x 54        "Board" (selected)
Switch       64,192 244 x 31        "Hide what is done"
```

Only things with a name are in it. `text_line` and all widgets do this by themselves. What you paint yourself with
`ui.painter()` is **not** in it: use `text_line` for text, and `ui.access(..)` for own controls. The title of a card
is there twice, as the card and as its text. That is right.

Go through it like this:

1. **Is everything there?** Every button, every card, every text you expect. What is missing was not drawn, has no name, or lies outside.
2. **Is it inside?** Left at least 22 + 18, right at most 1218 - 18, for a window of 1240.
3. **Same distances?** The left edges of things below each other are equal. Gaps are equal.
4. **Do things overlap?** Two rectangles that share space, and neither is inside the other. Content below a
   bar is fine.
5. **Is it large enough?** Buttons at least 26 x 26, text at least 14 high.
6. **Is a text cut?** The text is in the file as a whole. If it ends with "..." it did not fit.
7. **Is the state right?** `(on)`, `(selected)`, `value`.

Colors and glass can't be checked this way. Don't change them then, the ready parts are right, and say that you
could not look at it.

## What report.txt says, and what to do

| Message | Cause and fix |
|---|---|
| `No mistakes found.` | Go on with the checklist. It only knows places and names. It can't see a missing plate, a wrong color, text that is hard to read, or a painted text that runs over the edge |
| `STOPPED: There is nothing with "X" on the screen` | It lists what is there. Take the name from the list. Own controls need `ui.access(..)` with a label |
| `The app crashed: ...` | A panic in `frame`. Usually an index that is too large, or `unwrap()` on `None` |
| `X uses the same id at A and B` | Ids come from the text or the kind, not from the item. `Id::new(("delete", item.id))` |
| `X and Y lie on top of each other` | One of them has to move. Rows: use `ui.horizontal`. Bars: only one for each `Place` |
| `X at .. is partly outside of the sheet` | Too wide or at a fixed place. Make places from `shell.body` |
| `X is only .. large, hard to hit` | At least 26 x 26, make `interact` larger than the icon |
| `a Button at .. has no name` | `ui.access(id, Role::Button, rect)` with `.label("..")` |
| `X jumps N points from one frame to the next` | The id changes during the movement, or the start is wrong. See `animation.md` |
| `something never stops moving` | `request_repaint()` without a condition, or a goal that changes in every frame. Work with a running progress bar is fine |

## Checklist for every screen

- [ ] Read `report.txt`, nothing left in it that is wrong
- [ ] The same for `--size 900x600`
- [ ] Looked at every picture (or read every text)
- [ ] Every page once empty, once with a few, once with many things
- [ ] The longest text you can think of
- [ ] Dark and light
- [ ] Opening, closing, deleting, Undo
- [ ] A film of every movement you made yourself
- [ ] After the last click it rests

## The real window

```powershell
cargo run --release -- --check result.txt
```

Opens the real window for 6 seconds and closes it. It uses the real data folder. `result.txt`:

```text
desktop: live, 2560 x 1600
window: Vec2 { x: 1240.0, y: 820.0 } points, 1.5 pixels per point
frames a second: 240
frame: ui 0.12 ms, encode 0.67 ms, graphics card Some(1.1) ms
slowest ui: 9.0 ms
```

- `desktop: live` is what you want. `waiting for the desktop` means that Windows didn't allow it just now.
- `frames a second` should be that of the screen (60, 144, 240).
- `ui` above 4 ms, or `slowest ui` above 16 ms: something slow is in `frame`.

Ask the user before you open windows or move the mouse on their computer while they work, and don't test on the
graphics card while they play a game. Never use their real files for a test, make some up.

If the app crashed for the user: `crash.txt` in its data folder says where.

## Tests of the logic

Everything that calculates, sorts, reads or writes goes into functions without `ctx` and `ui`, with a normal test:

```rust,ignore
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_title() {
        let notes = vec![note("Milk"), note("Bread")];
        assert_eq!(found(&notes, "mil").len(), 1);
    }
}
```

`cargo test --release` runs them. With `--release` nothing has to be compiled twice.

## What this does not test

Say so to the user when it matters: how it feels under the hand, the real desktop behind the glass, several
monitors, other people's computers, and services on the internet that you only pretended to have.
