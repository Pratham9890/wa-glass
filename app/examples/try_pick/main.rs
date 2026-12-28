//! A window to try parts of the app with made-up data.
#![allow(dead_code)]
#[path = "../../src/model.rs"]
mod model;
#[path = "../../src/format.rs"]
mod format;
#[path = "."]
mod app {
    use glass_kit::prelude::*;
    pub mod water {
        use super::Color;
        pub const DARK: Color = Color::rgb(0.05, 0.085, 0.10);
    }
    pub mod people {
        use super::Color;
        pub const MILK: Color = Color::hex(0xf3f6f4);
        pub const INK: Color = Color::hex(0x12191c);
    }
    #[path = "../../src/app/panel.rs"]
    pub mod panel;
    #[path = "../../src/app/pick.rs"]
    pub mod pick;
    #[path = "../../src/app/trade.rs"]
    #[allow(dead_code)]
    pub mod trade;
}
mod trial;

fn main() {
    glass_kit::prelude::start::<trial::Trial>(include_bytes!("../../art/icon.png"), trial::script);
}
