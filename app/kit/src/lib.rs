//! Everything a liquid glass desktop app needs around `rust-glass`.
//!
//! | Module | What it does |
//! |---|---|
//! | [`shell`] | The floating glass window: desktop behind it, moving, resizing, bars, toasts, settings |
//! | [`capture`] | The live picture of the desktop, taken without the window itself |
//! | [`look`] | The glass materials, and small buttons, chips and sliders |
//! | [`motion`] | Springs and transitions: glide, pop, pages, unfold, scroll to |
//! | [`cards`] | A grid or list that animates by itself: come, go, reorder, select, zoom |
//! | [`viewer`] | Pictures large, growing out of their card, with zoom and a film strip |
//! | [`compare`] | Two pictures on top of each other with a line to drag |
//! | [`pics`] | Loads pictures on other threads, small and large, without a stutter |
//! | [`jobs`] | Runs slow work beside the window |
//! | [`scan`] | Walks folders fast, and does work on many files in order |
//! | [`store`] | Settings in a small file, and data as JSON |
//! | [`dates`] | Days, months and the clock, in the local time of the user |
//! | `db` | SQLite on its own thread, with the feature `sqlite` |
//! | `web` | Pages, JSON and downloads from the internet, with the feature `web` |
//! | [`secret`] | Saves a password or key encrypted for the Windows user |
//! | [`tray`] | An icon beside the clock, and messages of Windows |
//! | [`place`] | Where the data is, also for a portable app |
//! | [`win`] | Folder dialog, taskbar progress and other things only Windows does |
//! | [`shots`] | Pictures and a text of every screen without a window, for testing |

pub mod capture;
pub mod cards;
pub mod compare;
pub mod dates;
#[cfg(windows)]
pub mod film;
#[cfg(feature = "sqlite")]
pub mod db;
pub mod jobs;
pub mod live;
pub mod look;
pub mod motion;
pub mod ogg;
pub mod page;
pub mod pics;
pub mod place;
pub mod reel;
pub mod scan;
pub mod secret;
pub mod shell;
pub mod shots;
#[cfg(windows)]
pub mod sound;
pub mod store;
pub mod tray;
pub mod viewer;
#[cfg(feature = "web")]
pub mod web;
pub mod win;

pub use image;
pub use rust_glass;

/// Everything an app usually needs: `use glass_kit::prelude::*;`
pub mod prelude {
    pub use crate::cards::{CardStyle, Carry, Cards, Drag, Item, Move, Section, State};
    pub use crate::compare::Compare;
    pub use crate::dates::{Day, MONTHS, WEEKDAYS, until_tomorrow};
    pub use crate::jobs::Jobs;
    pub use crate::look::{Chip, Flow, Tune, cell, contain, cover, empty, fit, quiet, small_button, text_block, text_line, value_row};
    pub use crate::motion::{Pages, Roll, Unfold, ease, glide, pop};
    pub use crate::pics::{Files, Pic, Pics};
    pub use crate::shell::{BOTTOM, EDGE, GlassApp, MARGIN, Place, RADIUS, Shell, TOP, TOP_TWO, start};
    pub use crate::shots::Shots;
    pub use crate::store::{Settings, load, save};
    pub use crate::viewer::Viewer;
    pub use rust_glass::accessibility::Role;
    pub use rust_glass::animation::{Spring2d, SpringRect};
    pub use rust_glass::context::{Cursor, HostCommand};
    pub use rust_glass::geometry::{lerp, smoothstep};
    pub use rust_glass::input::{Event, Key};
    pub use rust_glass::{Liquid, Painter};
    pub use rust_glass::prelude::*;
}

/// Complete pieces to copy, all of them compiled by the tests.
#[doc = include_str!("../RECIPES.md")]
pub mod recipes {}
