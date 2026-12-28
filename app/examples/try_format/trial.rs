//! A window with made-up messages, in two columns: white text on the glass and
//! dark text on light plates, to look at how a message is shown.

use glass_kit::prelude::*;

use crate::app::people::{INK, MILK};
use crate::format::Rich;

/// On the glass, in white.
const ON_GLASS: [&str; 6] = [
    "*Family dinner* on Friday at _seven_! Bring ~nothing~ and a good mood 😀",
    "`cargo build --release` and then it is done.",
    "> We should try this on a light plate as well, and this one line is long enough \
     to wrap onto a second line that is still part of the same quote.",
    "- milk\n- bread\n- *coffee*\n1. first\n2. second",
    "Look at https://example.com/design and www.example.org for the rest.",
    "😀👨‍👩‍👧🇩🇪",
];

/// On the light plates, in dark ink.
const ON_PLATE: [&str; 6] = [
    "*Bold*, _italic_, ~struck out~ and `inline code` in one line.",
    "Write to ada@example.com, or see example.de/path for the plan.",
    "> A quote on a light plate.\n> It is drawn a little dimmer than the rest.",
    "- one\n- two\n- *three*",
    "```\nlet x = *not bold*;\nlet y = 2;\n```",
    "👍🏽",
];

pub struct Trial {}

impl GlassApp for Trial {
    const NAME: &'static str = "WA Glass trial";
    fn new(ctx: &mut Context, _shell: &mut Shell) -> Self {
        ctx.text.add_font(include_bytes!("../../art/font/InstrumentSans.ttf").to_vec());
        ctx.text.sans = "Instrument Sans".into();
        Self {}
    }
    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // The room that the buttons at the top and the tabs leave free.
        let room = shell.inside();
        let said = region(ctx, "format", shell.body, |ui| {
            let (gap, inner) = (22.0, 16.0);
            let wide = ((room.width() - gap) * 0.5).max(120.0);
            let mut said = None;
            for (k, (list, ink, plate)) in
                [(&ON_GLASS, Color::WHITE, false), (&ON_PLATE, INK, true)].into_iter().enumerate()
            {
                let x = room.min.x + k as f32 * (wide + gap);
                let mut y = room.min.y;
                for (n, raw) in list.iter().enumerate() {
                    let rich = Rich::new(raw);
                    let pad = if plate { inner } else { 0.0 };
                    let layout = rich.layout(ui, 14.5, wide - pad * 2.0);
                    let mut at = vec2(x, y);
                    if plate {
                        ui.painter().fill(Rect::from_min_size(at, layout.size + Vec2::splat(pad * 2.0)), 18.0, MILK);
                        at += Vec2::splat(pad);
                    }
                    if let Some(link) = rich.draw(ui, Id::new(("message", k, n)), at, &layout, ink, true) {
                        said = Some(format!("Clicked {link}"));
                    }
                    y += layout.size.y + pad * 2.0 + 14.0;
                }
            }
            said
        });
        if let Some(s) = said {
            ctx.toast(None, s);
        }
    }
}

/// Uses it without a window: `--shots <folder>`.
pub fn script(s: &mut Shots<Trial>) -> Result<(), String> {
    s.save("start")?;
    // On the link of the fifth message on the glass: the pointer, then a click.
    s.point(120.0, 333.0);
    s.save("link under the pointer")?;
    s.click(120.0, 333.0);
    s.wait(0.4);
    s.save("link clicked")
}
