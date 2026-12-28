# The glass, the floating window and the live desktop

- [What makes it look like liquid glass](#what-makes-it-look-like-liquid-glass)
- [The four materials](#the-four-materials)
- [Changing the look](#changing-the-look)
- [Every number of a material](#every-number-of-a-material)
- [Your own piece of glass](#your-own-piece-of-glass)
- [How the window floats](#how-the-window-floats)
- [How the desktop gets behind the glass](#how-the-desktop-gets-behind-the-glass)
- [Why it is fast](#why-it-is-fast)
- [Limits](#limits)

## What makes it look like liquid glass

Frosted glass (blur) is the old look. Liquid glass is **clear and bends**: like a drop of water or a thick piece
of glass, it shows what is behind it nearly sharp in the middle and pulls it around at the edge.

1. **Bend at the edge, strongly.** The window pulls the desktop 110 points around in a zone of 56 points. Bars: 32
   in 20. This is the effect. With less it looks like a gray plate.
2. **Little blur.** 3.5 for the window, 1.4 for bars. Things behind can be recognized. Only menus and panels,
   which carry much text, get more (about 12).
3. **A thin bright rim**, brighter toward the light, not a border of one color.
4. **A touch of color at the edge** (dispersion 0.16), as in a prism. More looks cheap.
5. **It fits itself to what is behind.** The brightness of the desktop is squeezed into a range in which the text can
   be read. Small glass turns light or dark by itself.
6. **Something has to pass below it.** Glass over an empty area shows nothing. So content scrolls below the bars.
7. **Never glass on glass.** Two layers make both muddy. Bars contain flat buttons.

## The four materials

| Function | Used for | Look |
|---|---|---|
| `shell.tune.sheet()` | the window | strong bend, blur 3.5, dimmed |
| `shell.tune.control()` | bars, tabs, glass buttons. It is `ctx.theme.regular` | clear, bend 32, blur 1.4 |
| `shell.tune.thick()` | popups, `Unfold`, dragged cards, messages. It is `ctx.theme.thick` | frosted, darker |
| `shell.tune.veil()` | the whole window behind a viewer | blur 34, very dark or light |

The widgets take the right one by themselves.

## Changing the look

The user has sliders for it: gear, Glass. If the app should start with something else, set it in `new`, but only as
long as the user has not chosen anything:

```rust
use glass_kit::prelude::*;

fn first_look(shell: &mut Shell) {
    if shell.settings.get("glass").is_none() {
        shell.tune = Tune { dim: 0.55, blur: 6.0, ..Tune::default() };
    }
}
```

| Field of `Tune` | Default | More of it |
|---|---|---|
| `bend` | 110 | the edge of the window pulls the desktop further around |
| `edge` | 56 | the zone that bends gets wider |
| `blur` | 3.5 | softer desktop. Above 12 it is frosted glass, not liquid |
| `dim` | 0.4 | darker (or lighter, in light mode) and calmer. For apps with much text 0.5 to 0.6 |
| `control_bend`, `control_edge`, `control_blur` | 32, 20, 1.4 | the same for bars |
| `split` | 0.16 | colors at the edge |
| `rim` | 0.9 | brighter rim |
| `shadow` | 0.3 | shadow of bars and window |

`shell.dark` is dark or light mode, dark by default. Look at both.

## Every number of a material

`Material { .., ..shell.tune.control() }` changes some fields of a ready one.

- `refraction`, `depth`: how far the edge bends light, and how wide the zone is.
- `outer_refraction`, `outer_depth`: a small bend right outside of the edge.
- `dispersion`: color fringes, as a part of the bend.
- `blur`: radius of the blur.
- `light_range`, `dark_range`: the darkest and brightest the backdrop may get, in light and dark mode. The most
  important numbers for reading. `(0.03, 0.66)` means: white behind it becomes 66 percent gray.
- `saturation`: 1.3 keeps colors lively after dimming.
- `rim`, `rim_width`, `dark_edge`, `inner_glow`: light at the edge.
- `shadow`, `shadow_radius`, `shadow_tint`.
- `glass_tint_response`: how much `ctx.theme.glass_tint` counts. The kit sets that to 0.2.
- `liquidity`: how much moving glass stretches and wobbles.

Start from `Material::REGULAR`, `CLEAR` or `THICK` if you want something entirely different.

## Your own piece of glass

A bar is `shell.bar`, a panel is `Unfold` or `Panel`. If you need glass of your own, for example a round play
button directly on the sheet:

```rust
use glass_kit::prelude::*;

fn play(ui: &mut Ui, center: Vec2, plays: bool) -> bool {
    let id = Id::new("play");
    let at = Rect::from_center_size(center, Vec2::splat(72.0));
    let r = ui.interact(id, at, Sense::Click);
    if let Some(a) = ui.access(id, Role::Button, at) {
        a.label("Play");
    }
    let press = ui.ctx.animate_bool(id.with("press"), r.held, Tuning::PRESS);
    let size = 1.0 - 0.06 * press;
    let material = ui.ctx.theme.regular;
    // Draws the glass and says which color can be read on it.
    let surface = ui.glass(id, at.scale_from_center(size, size), Corner::Capsule, material, true);
    let icon = if plays { Icon::Pause } else { Icon::Play };
    ui.painter().icon(center, 28.0 * size, icon, surface.text_color());
    r.clicked
}
```

## How the window floats

A normal frameless window has two problems. Windows moves it at another moment than it shows the new picture, so
the desktop inside trembles while dragging. And around the rounded corners a strip of a stale desktop picture
can be seen.

So the real window works differently (`vendor/rust-glass/src/float.rs`, `gpu/place.wgsl`):

1. The real window covers the whole desktop of the monitor (without the taskbar), has no frame, and is
   **see-through**. It never moves. For that: DirectX 12 with `DxgiFromVisual`, alpha mode
   `PreMultiplied`, no redirection bitmap.
2. The app is drawn into a picture of its own. A last step puts it at a place in the real window, cuts the rounded
   corners out and paints a shadow around. Everything else is clear, there the real desktop is seen.
3. Dragging changes one number, the place. The mouse is asked again (`GetCursorPos`) right before drawing, so it is
   not one frame behind. Glass, desktop and content move in the same picture, so nothing can tremble.
4. `SetWindowRgn` tells Windows which part belongs to the app. Clicks beside it go to the windows behind.
5. Resizing changes the size of the picture. The textures grow in steps of 256 pixels, so that it does not
   stutter.
6. Fill the screen: the place and the size run over 0.26 s.

You need none of this in an app. The shell calls `HostCommand::DragWindow`, `ResizeWindow`, `ZoomWindow` and `Minimize`.
The window can't lie over the taskbar, and it lives on one monitor at a time.

## How the desktop gets behind the glass

`kit/src/capture.rs`, 355 lines. The steps, if you want to change it or need it somewhere else:

1. **Hide the own window from capturing**: `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`. Without it the
   glass would see itself, over and over. Needs Windows 10 version 2004. This is also why screenshots and screen
   sharing don't show the app.
2. **A thread of its own** finds the monitor (`MonitorFromWindow`), the graphics card it is plugged into, and
   starts `IDXGIOutput1::DuplicateOutput`. Windows then hands over every new picture of the desktop.
3. **Take the whole monitor, not only the part behind the window.** Then the window can move without waiting for a new
   picture: only the place in the picture changes.
4. **Only what changed**: `GetFrameDirtyRects` and `GetFrameMoveRects` give the areas. Copy them to a staging texture, map
   it, and compare the rows with the last picture, because Windows reports the own window as changed each time it
   draws. Without that comparison the app wakes itself up for ever.
5. **Send the pieces to the window** through a mailbox and wake it. As long as the mailbox is not empty, take nothing
   new. Windows adds up what changes in the meantime. So nothing piles up.
6. **Pace**: 4 ms between two looks while something changes, 14 ms if not.
7. **It ends sometimes**: another resolution, the lock screen, a game in full screen. Then wait 400 ms and start
   again. Until then the last picture stays.
8. **Draw it** as an image behind everything, larger than the window: `ctx.screen.expand(64.0)`, because the edge of
   the glass bends things in from outside. The part of the picture (`uv`) follows from the place of the window
   (`ctx.window_pos`) and of the monitor.
9. **Freeze**: stop taking pictures first, then switch the hiding off, and the window can be seen in screenshots.
10. **No desktop at all** (too old Windows, remote desktop): a color gradient, and the app works all the same.

What didn't work: Windows' own Acrylic and Mica only blur and can't bend. A see-through window without
capturing can't bend either, since Windows doesn't tell what is behind. Taking screenshots with GDI is too slow. The
Magnification API needs asking all the time.

Privacy: the picture of the desktop only exists in memory. Never save it, never send it, never write it to a log.

## Why it is fast

- Nothing moves: nothing is drawn. No timers, no polling in the window.
- Something changes: only the changed part is drawn again, and glass only if something below it changed.
- `Cards` draw only visible cards. 20,000 cards cost the same as 50.
- Pictures are loaded on other threads, small versions are kept, and large ones go to the graphics card in pieces of
  3 MB for each frame, so there is no hitch.
- Texts are laid out once and kept.
- Measured with the starter on a good laptop: 240 frames a second, 0.12 ms for `frame`, 0.7 ms to encode, 1.1 ms on
  the graphics card, on a 2560 x 1600 screen.
- On a slow graphics card the glass gets simpler by itself (`ctx.quality`).

## Limits

- Windows 10 version 2004 or newer, DirectX 12 graphics. No Mac and no Linux with this kit.
- The window is missing in screenshots, recordings and screen sharing, unless "Freeze for a screenshot" is on.
  Tell the user, or they think it is broken.
- Videos with copy protection behind the window are black.
- One monitor at a time. On another monitor it starts the capturing again, which takes a moment.
- In a game in full screen there is nothing to capture. Close or minimize the app while playing.
