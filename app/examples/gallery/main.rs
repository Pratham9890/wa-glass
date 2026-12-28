//! Shows a folder of pictures. `cargo run --release --example gallery`

mod app;
mod shots;

fn main() {
    glass_kit::prelude::start::<app::Gallery>(include_bytes!("../../art/icon.png"), shots::script);
}
