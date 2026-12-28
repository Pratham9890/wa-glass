# Tools, building, and giving the app to others

- [The easy way: one script](#the-easy-way-one-script)
- [With Visual Studio's tools](#with-visual-studios-tools)
- [Without tools of your own](#without-tools-of-your-own)
- [What is in a project](#what-is-in-a-project)
- [Commands](#commands)
- [Adding other crates](#adding-other-crates)
- [Giving the app to others](#giving-the-app-to-others)
- [Cleaning up](#cleaning-up)

## The easy way: one script

```powershell
powershell -ExecutionPolicy Bypass -File <skill folder>\scripts\setup_tools.ps1
```

Puts Rust and a small set of GNU tools (w64devkit) into `%LOCALAPPDATA%\glass-tools`. No admin rights, no installer,
nothing added to PATH. About 250 MB to download, 2.2 GB on the disk. Another place: `-Folder D:\glass-tools`.

It writes two commands that set everything up and then run cargo:

```powershell
& "$env:LOCALAPPDATA\glass-tools\cargo.ps1" build --release      # PowerShell
sh "$LOCALAPPDATA/glass-tools/cargo.sh" build --release          # Git Bash
```

Wherever these pages say `cargo`, use this one. If scripts are blocked:
`powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\glass-tools\cargo.ps1" build --release`.

What it takes care of, if you build such a set yourself: Rust for `x86_64-pc-windows-gnu` brings a linker, but no `as.exe`
and no working `dlltool.exe`. Take both from w64devkit, in a folder of their own on PATH. Never put all of `w64devkit\bin` on
PATH, or Rust finds the wrong gcc and linking fails. `WINDRES`, `CC_x86_64_pc_windows_gnu` and
`AR_x86_64_pc_windows_gnu` point to the other tools directly.

## With Visual Studio's tools

If Visual Studio, or its Build Tools with "Desktop development with C++", are installed, a normal Rust from
https://rustup.rs works, and plain `cargo build --release` too. Check: `rustc -vV` says `host: x86_64-pc-windows-msvc`.
`.cargo/config.toml` in the project makes the exe independent of the Visual C++ runtime.

Without `windres` the exe file has no icon there, which is only a warning. The window and the taskbar have it anyway.

## Without tools of your own

For a chat that can't run commands, or a computer that can't build. GitHub does it:

1. The user makes a repository on https://github.com and uploads the project (all files, also the folders `.github` and `.cargo`,
   which start with a dot. By drag and drop on the page they are easily forgotten).
2. `.github/workflows/build.yml` is in the starter. It starts by itself with every upload: tests, build, pictures.
3. After about 7 minutes (later 4): the page "Actions", the newest run, "Artifacts", `app`. In it are the exe and the pictures.
4. If it fails: open the run and the red step, and copy the last 40 lines into the chat.

If you can't run commands, hand over whole files, not pieces: `src/app.rs`, `src/app/`, `src/shots.rs`, and what
else changed. Say where each one goes. Keep strictly to `kit.md` and `RECIPES.md`, as nobody will tell you
about a wrong name until the build runs.

## What is in a project

| Path | What it is | Change it? |
|---|---|---|
| `src/app.rs`, `src/app/` | The app: data and `frame`, and one file for every page | Yes, here is your work |
| `src/shots.rs` | The script that uses the app for pictures | Yes, together with the app |
| `src/main.rs` | Starts it | Only the name of the type |
| `Cargo.toml` | Name, version, crates | Yes |
| `art/icon.png`, `icon.ico` | The icon | With `make_icon.ps1` |
| `art/exe.rc` | Name and version shown by Windows | Name and version |
| `kit/` | Window, live desktop, cards, viewer and so on | Rarely. It is yours too, but the tests in it should go on passing |
| `kit/RECIPES.md` | Pieces to copy | No |
| `vendor/rust-glass/` | The library with changes this kit needs, listed in `CHANGES.md` | No. `cargo add rust-glass` does not work instead |
| `examples/gallery/` | A picture app to learn from: `cargo run --release --example gallery` | Can be deleted |

## Commands

| Command | For |
|---|---|
| `cargo check` | Are there mistakes? 3 to 10 seconds. Use it all the time |
| `cargo build --release` | The exe in `target\release\`, 10 to 30 seconds after the first time |
| `cargo run --release` | Build and open |
| `cargo run --release -- --shots pictures` | Pictures without a window |
| `cargo run --release -- --check result.txt` | Six seconds of the real window, with its speed |
| `cargo test --release` | Tests of the app |
| `cargo test --release -p glass-kit` | Tests of the kit, with all recipes |
| `cargo clippy --release` | Hints for better code, if clippy is installed |

## Adding other crates

`cargo add name`. Good ones that need no C: `chrono` or `jiff` (dates), `rand`, `rodio` (sound), `notify` (watch a folder),
`regex`, `csv`, `arboard` (pictures in the clipboard), `zip` with `--no-default-features --features deflate`. JSON (`serde`), pictures (`image`), internet (feature `web`) and
SQLite (feature `sqlite`) are in the kit.

Windows itself: the crate `windows` is used by the kit. Look into `kit/src/win.rs` for how to call it.

## Giving the app to others

- `target\release\<name>.exe` is the whole app, about 11 MB. No installer, no runtime. It needs Windows 10 version 2004 or
  newer.
- It keeps its data in `%LOCALAPPDATA%\<name>`. Deleting the app means deleting the exe and this folder.
- Windows warns about an exe from the internet that is not signed ("Windows protected your PC", More info, Run
  anyway). Only a paid certificate changes that. Tell the user before they send it to somebody.
- A shortcut in the start menu or at login is made by the user with a right click on the exe.
- The licenses of rust-glass (MIT or Apache-2.0) and of the crates allow selling the app. Their texts have to come
  with it: put `vendor/rust-glass/LICENSE-MIT` beside the exe, and list the others with `cargo tree`.
- New version: raise `version` in `Cargo.toml` and in `art/exe.rc`, build, replace the exe. The data stays. New fields in
  saved data need `#[serde(default)]`.

## Cleaning up

`target` in the project gets 1 to 3 GB large and can be deleted at any time (`cargo clean`). The next build then takes
long again. When no app is built any more, delete `%LOCALAPPDATA%\glass-tools` too.
