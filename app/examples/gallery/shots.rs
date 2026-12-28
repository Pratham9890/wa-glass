//! Uses the app without a window and saves pictures: `--shots pictures`.

use glass_kit::image::{Rgb, RgbImage};
use glass_kit::prelude::*;

use crate::app::Gallery;

pub fn script(s: &mut Shots<Gallery>) -> Result<(), String> {
    s.save("no folder")?;

    // Test with pictures made here, never with someone's own.
    let folder = s.shell().folder.join("examples");
    make_pictures(&folder, 48).map_err(|e| e.to_string())?;
    s.with(|app, _, shell| app.open(folder.clone(), shell));
    s.wait(1.5);
    s.save("grid")?;

    s.click_on("Name")?;
    s.save("by name")?;
    s.double_click_on("Picture 07")?;
    s.film("viewer opens")?;
    s.save("viewer")?;
    s.step(&[Event::Key(Key::Right)]);
    s.film("next")?;
    s.step(&[Event::Key(Key::Escape)]);
    s.film("viewer closes")?;

    s.click_on("Picture 03")?;
    s.click_on("Picture 12")?;
    s.save("two selected")?;
    s.press_on("Compare")?;
    s.film("compare opens")?;
    s.save("compare")?;
    s.key(Key::Escape);
    s.key(Key::Escape);

    s.click_on("Search")?;
    s.step(&[Event::Text("1".into())]);
    s.film("search")?;
    s.save("found")?;
    Ok(())
}

/// Colorful pictures with rings, in different shapes.
fn make_pictures(folder: &std::path::Path, count: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for n in 0..count {
        let (w, h) = [(600, 780), (780, 600), (640, 640)][(n % 3) as usize];
        let a = Color::from_hsv(n as f32 / count as f32, 0.75, 0.95);
        let b = Color::from_hsv((n as f32 / count as f32 + 0.22) % 1.0, 0.8, 0.45);
        let middle = vec2(w as f32 * (0.3 + 0.1 * (n % 5) as f32), h as f32 * 0.42);
        let p = RgbImage::from_fn(w, h, |x, y| {
            let far = (vec2(x as f32, y as f32) - middle).length();
            let ring = if (far / 46.0) as u32 % 3 == 0 && far < 260.0 { 0.35 } else { 0.0 };
            let c = a.lerp(b, y as f32 / h as f32).lerp(Color::WHITE, ring);
            Rgb([c.r, c.g, c.b].map(|v| (v * 255.0) as u8))
        });
        p.save(folder.join(format!("Picture {n:02}.jpg"))).map_err(std::io::Error::other)?;
    }
    Ok(())
}
