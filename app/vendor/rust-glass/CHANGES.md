# What is different from the published rust-glass 0.4.0

This folder is rust-glass 0.4.0 (https://github.com/MasterKPG/rust-glass, commit
92ca11a, MIT or Apache-2.0) with the changes below. Do not replace it with the
version from crates.io: that one only bends what is inside its own window, and
glass-kit does not compile with it. Examples and tests of the library were left
out here.

## The floating window (`src/float.rs`, `src/gpu/place.wgsl`)

- `Options.frameless`: the real window covers the whole work area of the monitor,
  is see-through and never moves. The visible window is a picture placed inside it.
  Moving it only changes a number, so it follows the mouse without a delay and
  the desktop behind it stays in place.
- `Options.place`, `Context::window_place`, `WindowPlace`: remember where it was.
- `Context::window_shape`, `WindowShape`: which rounded part is visible, and its
  shadow. Clicks beside it go to the windows behind.
- `Context::window_pos`: where the visible window is, in pixels of the desktop.
- `Context::window_goal`: the width it is growing to while it fills the screen.
- `HostCommand::{DragWindow, ResizeWindow, ZoomWindow, Minimize}`.
- While it is minimized frames keep the size and place it had before.
- `Headless::resize`.
- `Cursor::{ResizeVertical, ResizeDown, ResizeUp}`.
- Render targets grow in steps of 256 pixels, so resizing does not stutter.

## Pictures

- `Context::add_live_image`, `update_image`: a picture of which parts change, for
  the desktop.
- `Context::add_empty_image`, `update_image_level`: large pictures with smaller
  copies made on another thread, given to the graphics card in pieces.

## Motion

- `Context::fade` and `Context::ghost`: everything drawn while they are set is
  clearer, or does not react. Both go back to normal in every frame.
- `Context::inside`: whether a point is over the visible window.

## Liquid

- `Painter::liquid`, `Liquid`: up to four round rectangles that run into each
  other like drops, with a lit or shaded rim. `band` cuts a long chain into
  parts, so a see-through fill has no seams.
- `Toggle` is a drop that fills its track, `Slider` a thread that swells at the
  value. Both are white, not green and blue, and have no glass of their own.

## Widgets

- `TabBar::slim` and `TabBar::wider`.
- More icons: Maximize, List, Chart, Clock, Tag, Undo, Refresh, Pin, Lock, Globe,
  File, Code.
- `TextEdit::bare`: a text field without a shape of its own.
- The buttons of a `Window` have names: "Close Settings", "Collapse Settings".
- A tooltip at the top of the visible window goes below its button, not over it.
- `MenuItem` cuts a label that is too long with dots.
- `scroll_to`: scrolls when the height of the content is only known now.
- `TextLayout::selection`: rectangles of selected text.
- The secondary text color is stronger, and red buttons are lighter on dark
  glass, as both could hardly be read over a bright desktop.
- Glass turns light or dark later and calmer (0.70 and 0.80), and starts again
  when the theme changes.
- `Ui::card` and `section` are smoked instead of almost solid.
- `horizontal_right` inside of a row ends at the right edge, not beyond it.
- The first click after the pointer comes back into the window counts.
- `Rect::ZERO`.
- A window is never smaller than 460 by 480 points: panels need that much room.

## For tests

- `Context::focused`, `Context::hit_areas`.
- `App::woken`: runs when something woke the app, also while it is minimized.
