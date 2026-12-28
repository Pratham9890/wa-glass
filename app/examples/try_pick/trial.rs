//! A window to try the panel that picks somebody, with made-up people.

use glass_kit::prelude::*;

use crate::app::pick::{PickAct, PickPage, Row};
use crate::model::Lookup;

/// Quiet colors for the pictures of people without a photo.
const PAINT: [Color; 6] = [
    Color::hex(0x3d4f5c),
    Color::hex(0x4a3f52),
    Color::hex(0x2f4b52),
    Color::hex(0x53433c),
    Color::hex(0x3a4257),
    Color::hex(0x4d4740),
];

/// Forty made-up people: twelve that are chats already, three of them groups.
const MADE: [(&str, &str, bool); 40] = [
    ("Maya Fernandes", "+49 151 0000 0001", true),
    ("Tomás Beck", "+49 151 0000 0002", true),
    ("Zoë Ångström", "+49 151 0000 0003", true),
    ("Priya Ramanathan", "+49 151 0000 0004", true),
    ("अनीता शर्मा", "+91 98110 22334", true),
    ("أحمد الراشد", "+971 50 123 4567", true),
    ("Sunday walkers", "12 people", true),
    ("Family", "6 people", true),
    ("Work team", "23 people", true),
    ("Maximiliane Konstantinopel-Wallenstein von Auersperg", "+49 151 0000 0010", true),
    ("Jonas Weber", "+49 151 0000 0011", true),
    ("Lena Hoffmann", "+49 151 0000 0012", true),
    ("खुशी वर्मा", "+91 98765 43210", false),
    ("राहुल गुप्ता", "+91 99887 76655", false),
    ("ليلى منصور", "+971 50 765 4321", false),
    ("Sarah Klein", "+49 151 0000 0016", false),
    ("Nils Petersen", "+49 151 0000 0017", false),
    ("Amelie Roth", "+49 151 0000 0018", false),
    ("Tobias Wagner", "+49 151 0000 0019", false),
    ("Ines Duarte", "+351 91 234 5678", false),
    ("Chiara Rossi", "+39 333 123 4567", false),
    ("Lukas Brandt", "+49 151 0000 0022", false),
    ("Elif Yılmaz", "+90 532 123 4567", false),
    ("Marek Nowak", "+48 601 234 567", false),
    ("Aisha Bello", "+234 803 123 4567", false),
    ("Kenji Watanabe", "+81 90 1234 5678", false),
    ("Ines Martins", "+351 92 345 6789", false),
    ("Pedro Álvarez", "+34 611 234 567", false),
    ("Sofia Lindqvist", "+46 70 123 45 67", false),
    ("Hannah Fischer", "+49 151 0000 0030", false),
    ("Yusuf Demir", "+90 533 234 5678", false),
    ("Anna Kowalska", "+48 602 345 678", false),
    ("Ravi Nair", "+91 98450 11223", false),
    ("Meera Iyer", "+91 98450 44556", false),
    ("Nora Berg", "+49 151 0000 0035", false),
    ("Paula Steiner", "+49 151 0000 0036", false),
    ("Rolf Meier", "+49 151 0000 0037", false),
    ("Selin Aydin", "+49 151 0000 0038", false),
    ("Vera Petrova", "+49 151 0000 0039", false),
    ("Clara Böhm", "+49 151 0000 0040", false),
];

pub struct Trial {
    /// The one picture the people with a photo share.
    face: ImageId,
    pub rows: Vec<Row>,
    /// What the connection answered about a number.
    pub found: Lookup,
    pick: PickPage,
    /// The last thing the panel said.
    pub act: Option<PickAct>,
    /// Where the button that opens the panel is.
    open_at: Rect,
}

impl GlassApp for Trial {
    const NAME: &'static str = "WA Glass trial";

    fn new(ctx: &mut Context, _shell: &mut Shell) -> Self {
        ctx.text.add_font(include_bytes!("../../art/font/InstrumentSans.ttf").to_vec());
        ctx.text.sans = "Instrument Sans".into();
        let face = picture(ctx);
        Self {
            face,
            rows: people(face),
            found: Lookup::Nothing,
            pick: PickPage::default(),
            act: None,
            open_at: Rect::ZERO,
        }
    }

    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let at = Rect::from_center_size(vec2(shell.body.max.x - 76.0, shell.body.max.y - 38.0), vec2(152.0, 44.0));
        self.open_at = at;
        let mut open = false;
        region(ctx, "trial", shell.body, |ui| {
            ui.surface = Surface::Glass { dark: 1.0 };
            open = plate(ui, Id::new("open pick"), at, "New chat");
        });
        if open {
            self.pick.panel.open(at);
            ctx.request_repaint();
        }
        if let Some(act) = self.pick.show(ctx, shell, "New chat", &self.rows, &self.found, false) {
            self.act = Some(act);
        }
    }
}

impl Trial {
    pub fn face(&self) -> ImageId {
        self.face
    }

    /// Five thousand people, to see that only the rows in view are drawn.
    pub fn many(face: ImageId, n: usize) -> Vec<Row> {
        let names = ["Maya", "Tomás", "Zoë", "Amina", "Jonas", "Priya", "Ahmed", "Lena", "Ravi", "Sofia"];
        (0..n)
            .map(|i| Row {
                id: format!("{}@s.whatsapp.net", 4915100000000u64 + i as u64),
                name: format!("{} {:04}", names[i % names.len()], i),
                about: format!("+49 151 {:04} {:04}", i / 10000, i % 10000),
                color: PAINT[i % PAINT.len()],
                face: (i % 5 == 0).then_some(face),
                known: i % 7 == 0,
            })
            .collect()
    }
}

/// The forty people of the trial, with an id of the kind the app uses.
fn people(face: ImageId) -> Vec<Row> {
    MADE.iter()
        .enumerate()
        .map(|(i, (name, about, known))| Row {
            id: name_id(name, about),
            name: (*name).into(),
            about: (*about).into(),
            color: PAINT[i % PAINT.len()],
            face: (i % 4 == 1).then_some(face),
            known: *known,
        })
        .collect()
}

/// A made-up id: a number for somebody, a name for a group.
fn name_id(name: &str, about: &str) -> String {
    let digits: String = about.chars().filter(char::is_ascii_digit).collect();
    if digits.len() >= 7 {
        format!("{digits}@s.whatsapp.net")
    } else {
        format!("{}@g.us", name.to_lowercase().replace(' ', "-"))
    }
}

/// One small picture, so some of the people have a photo and not a letter.
fn picture(ctx: &mut Context) -> ImageId {
    let (w, h) = (64u32, 64u32);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let k = (x + y) as f32 / (w + h - 2) as f32;
            let px = [(58.0 + 92.0 * k) as u8, (88.0 + 42.0 * k) as u8, (112.0 - 24.0 * k) as u8, 255];
            pixels.extend_from_slice(&px);
        }
    }
    ctx.add_image(w, h, pixels)
}

/// A flat plate with a word on it, the way the panel draws its own.
fn plate(ui: &mut Ui, id: Id, rect: Rect, text: &str) -> bool {
    let r = ui.interact(id, rect, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, rect) {
        n.label(text);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
    let focus = ui.ctx.shows_focus(id);
    let line = ui.layout_text(text, &TextStyle::new(15.0).weight(Weight::Semibold));
    let mut p = ui.painter();
    p.fill(rect, 16.0, Color::white(0.14 + 0.06 * over));
    p.text_centered(rect, &line, Color::WHITE, 1.0);
    if focus {
        p.stroke(rect.shrink(1.0), 16.0, 2.0, Color::WHITE);
    }
    r.clicked
}

/// Uses it without a window: `--shots <folder>`.
pub fn script(s: &mut Shots<Trial>) -> Result<(), String> {
    s.save("start")?;
    s.press_on("New chat")?;
    s.film_with("panel opens", 12, 1)?;
    s.save("open")?;
    if s.app().act.is_some() {
        return Err("opening the panel already said something".into());
    }
    // A name, also with a letter it does not have.
    s.text("tom");
    s.save("tom")?;
    if s.find("Tomás Beck").is_none() {
        return Err("typing \"tom\" did not find Tomás Beck".into());
    }
    // A name nobody has.
    s.text("qqq");
    s.save("nobody has that name")?;
    if s.find("Nobody has that name").is_none() {
        return Err("typing a name nobody has did not say so".into());
    }
    // A number that is in nobody's list, and every answer there is.
    s.ctrl('a');
    s.text("+49 151 9999 8888");
    s.save("a number nobody has")?;
    if s.find("Message +4915199998888").is_none() {
        return Err("a number that is in no list did not get a row".into());
    }
    s.press_on("Message +4915199998888")?;
    s.step(&[]);
    match s.app().act.clone() {
        Some(PickAct::Lookup(digits)) if digits == "4915199998888" => {}
        other => return Err(format!("clicking the number said {other:?}, not Lookup")),
    }
    s.with(|app, _, _| app.found = Lookup::Asking);
    s.step(&[]);
    s.step(&[]);
    s.save("looking it up")?;
    s.with(|app, _, _| app.found = Lookup::Nobody);
    s.step(&[]);
    s.save("this number has no account")?;
    s.with(|app, _, _| app.found = Lookup::Failed("The phone did not answer".into()));
    s.step(&[]);
    s.save("the look up failed")?;
    s.with(|app, _, _| app.found = Lookup::Found("4915199998888@s.whatsapp.net".into()));
    s.step(&[]);
    s.save("this number is there")?;
    s.press_on("Message +4915199998888")?;
    s.step(&[]);
    match s.app().act.clone() {
        Some(PickAct::Picked(id, _, size)) if id == "4915199998888@s.whatsapp.net" && (size - 42.0).abs() < 0.5 => {}
        other => return Err(format!("clicking the number that is there said {other:?}, not Picked")),
    }
    s.rest();
    s.save("after picking")?;
    // Opened again it is empty, and at the top.
    s.press_on("New chat")?;
    s.rest();
    if s.find("Nobody has that name").is_some() {
        return Err("the text was kept when the panel was opened again".into());
    }
    s.save("open again")?;
    // The keys move the highlight, and Enter picks it.
    s.key(Key::Down);
    s.save("highlighted with the keys")?;
    s.key(Key::Enter);
    match s.app().act.clone() {
        Some(PickAct::Picked(id, _, size)) if id == "4915100000001@s.whatsapp.net" && (size - 42.0).abs() < 0.5 => {}
        other => return Err(format!("Enter on the first row said {other:?}, not Maya")),
    }
    s.save("picked with the keys")?;
    // Down the list, and a name among them.
    s.press_on("New chat")?;
    s.rest();
    let first = s.find("Maya Fernandes").ok_or("Maya is not in the list")?;
    s.scroll(first.center().x, first.center().y, 620.0);
    s.save("scrolled down")?;
    s.text("pri");
    s.save("pri")?;
    s.key(Key::Enter);
    match s.app().act.clone() {
        Some(PickAct::Picked(id, _, size)) if id == "4915100000004@s.whatsapp.net" && (size - 42.0).abs() < 0.5 => {}
        other => return Err(format!("Enter on the only match said {other:?}, not Priya")),
    }
    s.save("picked after searching")?;
    // Five thousand people: only the rows in view may cost anything.
    s.with(|app, _, _| {
        let rows = Trial::many(app.face(), 5000);
        app.rows = rows;
    });
    s.press_on("New chat")?;
    s.rest();
    s.save("five thousand people")?;
    let top = s.find("Maya 0000").ok_or("the first of the five thousand is not there")?;
    s.scroll(top.center().x, top.center().y, 2400.0);
    s.save("far down the list")?;
    if s.find("Maya 0000").is_some() {
        return Err("scrolling down left the first row where it was".into());
    }
    // And a name is still found among them.
    s.text("lena 0047");
    s.save("one of five thousand")?;
    if s.find("Lena 0047").is_none() {
        return Err("with 5000 people, typing a name did not find it".into());
    }
    s.key(Key::Escape);
    s.rest();
    s.save("closed")?;
    Ok(())
}
