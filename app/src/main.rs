// The finished exe opens no black console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
#[allow(dead_code)]
mod format;
mod link;
#[allow(dead_code)]
mod model;
#[allow(dead_code)]
mod notify;
mod quality;
mod shots;
#[allow(dead_code)]
mod store;
mod update;

fn main() {
    // An update: this exe only helps, and is no app.
    if let Some(code) = update::helper() {
        std::process::exit(code);
    }
    glass_kit::prelude::start::<app::Pools>(include_bytes!("../art/icon.png"), shots::script);
}
