# Something is wrong

Find what you see, do what stands beside it. All of these really happened.

- [It does not build](#it-does-not-build)
- [It does not start, or ends by itself](#it-does-not-start-or-ends-by-itself)
- [The glass looks wrong](#the-glass-looks-wrong)
- [The layout looks wrong](#the-layout-looks-wrong)
- [Clicks and keys](#clicks-and-keys)
- [Movement](#movement)
- [Slow, or the fan turns on](#slow-or-the-fan-turns-on)
- [Pictures](#pictures)
- [Data and work in the background](#data-and-work-in-the-background)
- [Finding a mistake that is not here](#finding-a-mistake-that-is-not-here)

## It does not build

| Message | Fix |
|---|---|
| `error calling dlltool 'dlltool.exe'`, or `dlltool` with `CreateProcess` | `as.exe` and `dlltool.exe` are missing. Build with the `cargo.ps1` from `setup_tools.ps1` |
| `linker link.exe not found` | No Visual Studio tools. Use `setup_tools.ps1`, see `setup.md` |
| `undefined reference to ...`, `cannot find -lgcc_eh` or similar while linking | The whole `w64devkit\bin` is on PATH. Only the folder `as` with two files may be |
| `failed to find tool "gcc.exe"`, `error occurred in cc-rs` | A crate with C code (SQLite). `CC_x86_64_pc_windows_gnu` has to point to `gcc.exe`. `cargo.ps1` does it |
| `Access is denied` or `failed to remove file ... .exe` | The app is still running. Close it, then build. If it can't be closed, build with another name in `Cargo.toml` or restart the computer |
| `package requires rustc 1.90` | `rustup update stable` |
| `feature edition2024 is required` | The same, Rust is too old |
| `download of ... failed`, `transfer too slow` | Run it again, it goes on where it was. With everything downloaded once: `--offline` |
| `no matching package`, `cannot find rust_glass::...` after editing `Cargo.toml` | Somebody replaced the library in `vendor` by the one from crates.io. Put `path` back |
| `lock file needs to be updated` | Leave out `--locked` once |
| `The exe gets no icon, windres did not run` | Only a warning. The exe works, its file has no icon. `cargo.ps1` sets `WINDRES` |
| It stands still at the first build | It doesn't. 300 packages take 3 to 10 minutes. Look for `rustc` in the task manager |
| Many errors after a change | Fix the first one only, then build again. The others are often caused by it |
| `field ... of struct ... is private` in `shots.rs` | Write `pub` before the field in `app.rs` |
| Borrow errors (`E0499`, `E0502`, `E0500`) | See "Patterns that keep the compiler happy" in `kit.md` |

A crate you add should not need C code or a build script. Look for pure Rust ones first.

## It does not start, or ends by itself

| What happens | Fix |
|---|---|
| Nothing appears, no error | It runs already: a second start only shows the first window. Or see `crash.txt` in `%LOCALAPPDATA%\<name>` |
| `--shots x` opens the window instead | A PowerShell script between you and cargo swallowed the `--`. The `cargo.ps1` from the setup puts it back. Or start the exe itself: `target\release\<name>.exe --shots x` |
| The shell does not wait for the exe, output is missing | Normal for windowed exes. `cargo run`, or `Start-Process -Wait` |
| Error about the adapter or the surface | Graphics driver too old, or DirectX 12 is missing |
| It stays in the task manager after closing, and can't be ended | A COM object (taskbar, WinRT) in a `thread_local!` or `static` was released while the process ends. Wrap it: `ManuallyDrop<Option<ITaskbarList3>>`. The kit does this in `win.rs` |
| It ends without a word when another thread fails | Never call `std::process::exit` or `unwrap()` in a job, send an error back |
| Panic: `already borrowed` | A `RefCell` was borrowed twice, often with a closure inside of another. Copy the value out first |
| `Provider is Rustls but feature is not enabled` | `ureq` without the right settings. Use `web::agent()` |

## The glass looks wrong

| What you see | Cause | Fix |
|---|---|---|
| A flat gray plate | Nothing behind it, or the capture doesn't run | Look at `--check`. Let content scroll below the bars |
| It looks frosted, not liquid | Too much blur, too little bend | `Tune::default()` |
| Muddy, milky buttons | Glass on glass | Flat `small_button` and `quiet` in bars |
| Color gradient instead of the desktop | Windows too old, remote desktop, or it just started | See `glass.md`, Limits |
| Endless mirror, or the glass shows the app itself | The window is not hidden from desktop duplication | `Capture::start` has to run with the right window handle |
| Black behind the glass | A video with copy protection, or a game in full screen | Can't be changed |
| The window is missing in a recording | The recorder uses desktop duplication, like the glass | Choose Windows Graphics Capture in the recorder |
| Glass stays light after switching to dark | It turns slowly on purpose. If it never does, the id of the glass changes | A fixed id |
| Text can't be read over a white desktop | No plate, or colored text | `state.plate`, `section`, `surface.text_color()`, `tune.dim` 0.55 |
| Red text can't be read | Red on glass never can | White on `look::WARN` |
| Bars have hard edges where they leave the window | The scene is only as large as the window | Draw backgrounds into `ctx.screen.expand(64.0)` |

## The layout looks wrong

| What you see | Fix |
|---|---|
| Buttons lie behind the content | They were drawn in a `region`. Bars belong into `shell.bar`, which has its own layer |
| The last row can't be seen, the tabs cover it | `insets(TOP, BOTTOM)` |
| The first row starts below the bars on the wrong page | `TOP` for one row of bars, `TOP_TWO` for two |
| The scroll bar covers the last column | Give the scroll area the whole width, and the content a smaller one: `.content_width(w)` |
| Pictures are stretched | `cover(aspect, at)` as `uv`, not the whole picture |
| Text runs out of the card | `text_line` with a width, `text_block` with a rectangle |
| Something is missing without an error | It was drawn outside of `ui.clip` or with `opacity` 0, or something lies above it. The text file of `--shots` shows its place |
| A `horizontal` row is too tall or too low | Its height comes from the tallest thing in it. Use `ui.row_in_rect(id, rect, ..)` for an exact place |
| It changes its place when something above appears | Give it a place of its own: `ui.in_rect("id", rect, ..)` |
| An `arc` or `line` doesn't show | Order of the arguments: center, radius, **width of the line**, start, how far |
| A bar comes, but is empty | Its content depends on data that is already gone. Keep the last one until it has left |

## Clicks and keys

| What happens | Fix |
|---|---|
| A click on a button on a card opens the card | That only happens if the button is just painted. It needs its own `ui.interact` with `state.id.with("name")`, inside of the closure of the card. Then the card gets no click |
| The wrong thing reacts, or two at once | Two things with the same id. `Id::new(("delete", item.id))` |
| A button doesn't react | Something lies above it, even if it can't be seen. Later calls and higher layers win. Or `ui.enabled` is false |
| A menu stays open after a click | `ctx.set_popup(id, false)` |
| A menu never opens | `popup(..)` is called only in the frame of the click. Call it in every frame |
| A popup out of a popup doesn't work | It can't. Show a second page in the same popup |
| Letters typed in a field also start shortcuts | `shell.key` and `shell.ctrl` instead of `ctx.input` |
| Escape closes two things | The first one takes it: `ctx.input.take_key(Key::Escape)` |
| Dragging something of your own moves the window | It counts as an empty spot until it calls `ui.interact` |

## Movement

See the table at the end of `animation.md`. The most common ones: ids from the position, a new `Cards` in every frame,
a bar inside of an `if`, `self.tab` instead of `page` in `Pages`.

## Slow, or the fan turns on

| What you see | Cause | Fix |
|---|---|---|
| It draws all the time while nothing moves | `request_repaint()` without a condition | Only while something moves, `request_repaint_after` for clocks |
| The same with a spring | Its goal changes in every frame | A goal in steps, such as whole seconds |
| `ui` takes many milliseconds | Work in `frame`: sorting 10,000 things, making texts, reading a file | Do it when the data changes and keep the result. Files into `Jobs` |
| It stutters when a picture opens | A large picture was unpacked or uploaded in one frame | `Pics` does it in pieces |
| Slow with many things | A loop over all of them that draws | `Cards`, or `ScrollArea::show_rows` |
| It stutters only at the first start | Windows checks a new exe. The second start is normal | Nothing |
| Slow in `cargo run` without `--release` | Not optimized | Always `--release` |
| Pictures by `--shots` take minutes on GitHub | No graphics card there | Fewer pictures, or make them at home |
| The build slows the computer down | It uses all cores | `cargo.ps1` runs with low priority. Or `-j 8` |

## Pictures

| What you see | Fix |
|---|---|
| Nothing appears | `pics.update(ctx)` is missing at the end of `frame` |
| They come and go | `small(key)` has to be asked in every frame in which it is on screen |
| The wrong picture | The key is a position. Use the number from `files.add` |
| A new file with the same name shows the old picture | `pics.forget(ctx, &[key])` |
| WebP, HEIC or GIF don't open | The kit reads PNG and JPEG. Add the feature `webp` to `image` in `kit/Cargo.toml` and the ending in `scan::is_picture` |

## Data and work in the background

| What happens | Fix |
|---|---|
| "Today" is wrong in the evening or at night | It was made from `SystemTime`, which is UTC. `Day::today()` |
| It still shows yesterday in the morning | The app slept. `ctx.request_repaint_after(until_tomorrow())` |
| A job never answers | It panicked. Give back errors, see `crash.txt` |
| The result is there, but shows only when the mouse moves | It came through a channel of your own. `jobs.tell()` wakes the window |
| Progress is behind | Too many messages. At most 30 a second |
| Data is gone after an update of the app | A new field without `#[serde(default)]`. The old file is kept beside it as `.broken` |
| All files count as deleted | The drive was not there. An error of `scan::files` means "unknown", not "gone" |
| The same file is there twice | Paths with `/` and `\`. Compare them after `std::path::absolute` |
| Something is sent twice after a lost connection | Ask the service what arrived before sending again |

## Finding a mistake that is not here

1. Make it small: comment out half of `frame`. Still there? The other half.
2. Look at the values: `eprintln!("{x:?}")` shows up in `cargo run` with `--shots`.
3. Take single frames: `s.film_with("slowly", 16, 1)?`.
4. Compare with the starter, which works: `src/app.rs` and `src/app/` in the skill folder.
5. Search the source, it is all there and short: `kit/src`, `vendor/rust-glass/src`.
6. After three tries that didn't work, go back to the last state that worked and take another way.
   That is why it pays to save the project (`git commit`) after each step that works, if the user agrees.
