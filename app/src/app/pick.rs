//! Picking somebody: for a new chat, and to forward a message to.

use glass_kit::prelude::*;
use glass_kit::rust_glass::widgets::scroll::{scroll_offset, set_scroll_offset};

use super::panel::Panel;
use crate::model::{Lookup, PersonId};

/// Somebody who can be picked.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: PersonId,
    pub name: String,
    /// Below the name: the number, or how many are in a group.
    pub about: String,
    pub color: Color,
    pub face: Option<ImageId>,
    /// A chat with them is there already.
    pub known: bool,
}

/// What was clicked.
#[derive(Clone, PartialEq, Debug)]
pub enum PickAct {
    /// The person, and where their face is on the screen.
    Picked(PersonId, Vec2, f32),
    /// Is this number there? Digits only.
    Lookup(String),
    /// All that were ticked.
    Send(Vec<PersonId>),
    /// No more can be ticked.
    Full,
    NewGroup,
    Join,
}

/// How tall a line of the list is, and the picture in it.
const LINE: f32 = 58.0;
const FACE: f32 = 42.0;
/// The name of the list, for its place and where it is scrolled to.
const LIST: &str = "pick rows";
/// The ink on the colored picture of somebody without a photo.
const INK: Color = Color::hex(0x12191c);

const TITLE: TextStyle =
    TextStyle { size: 22.0, weight: Weight::Semibold, mono: false, wrap: None, align: TextAlign::Left };
const NAME: TextStyle =
    TextStyle { size: 15.0, weight: Weight::Semibold, mono: false, wrap: None, align: TextAlign::Left };
const SMALL: TextStyle =
    TextStyle { size: 13.0, weight: Weight::Regular, mono: false, wrap: None, align: TextAlign::Left };
const LETTER: TextStyle =
    TextStyle { size: 17.0, weight: Weight::Semibold, mono: false, wrap: None, align: TextAlign::Left };
const HEADING: TextStyle =
    TextStyle { size: 13.0, weight: Weight::Semibold, mono: false, wrap: None, align: TextAlign::Left };
const EMPTY: TextStyle =
    TextStyle { size: 16.0, weight: Weight::Semibold, mono: false, wrap: None, align: TextAlign::Left };

/// One line of the list: a heading, or somebody.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Cell {
    Head(&'static str),
    Who(usize),
}

/// The list as the text in the field makes it.
#[derive(Default)]
struct List {
    cells: Vec<Cell>,
    /// The text and the number of rows the cells were made for.
    made: (String, usize),
    /// The line the keys are on, as a place in `cells`.
    at: Option<usize>,
}

impl List {
    /// Sorts the rows the text fits, and only looks again when something
    /// changed: the text, or how many there are.
    fn fill(&mut self, text: &str, rows: &[Row]) {
        let text = plain(text.trim());
        if self.made.0 == text && self.made.1 == rows.len() {
            return;
        }
        let (mut known, mut others) = (Vec::new(), Vec::new());
        for (i, row) in rows.iter().enumerate() {
            let Some(rank) = rank(row, &text) else { continue };
            if row.known { known.push((rank, i)) } else { others.push((rank, i)) }
        }
        // The best fit first, and the order they came in behind that.
        known.sort_by_key(|k| k.0);
        others.sort_by_key(|k| k.0);
        let both = !known.is_empty() && !others.is_empty();
        let mut cells = Vec::with_capacity(known.len() + others.len() + 2);
        if both {
            cells.push(Cell::Head("Your chats"));
        }
        cells.extend(known.iter().map(|(_, i)| Cell::Who(*i)));
        if both {
            cells.push(Cell::Head("Other contacts"));
        }
        cells.extend(others.iter().map(|(_, i)| Cell::Who(*i)));
        self.cells = cells;
        // Something typed starts on the first row, nothing typed on none.
        self.at = if text.is_empty() {
            None
        } else {
            self.cells.iter().position(|c| matches!(c, Cell::Who(_)))
        };
        self.made = (text, rows.len());
    }

    /// Moves the highlight on by `dir` lines that are somebody.
    fn step(&mut self, dir: i32) {
        let n = self.cells.len() as i32;
        let mut i = match self.at {
            Some(i) => i as i32 + dir,
            None if dir > 0 => 0,
            None => n - 1,
        };
        while i >= 0 && i < n {
            if matches!(self.cells[i as usize], Cell::Who(_)) {
                self.at = Some(i as usize);
                return;
            }
            i += dir;
        }
    }
}

#[derive(Default)]
pub struct PickPage {
    pub panel: Panel,
    /// What is typed in the field.
    text: String,
    list: List,
    /// The digits that were asked about last.
    asked: String,
    /// The field gets the keyboard next.
    focus: bool,
    /// The panel was open in the frame before.
    was: bool,
    /// It opens with this in the field.
    first: String,
    /// Several can be ticked, and one button takes them all.
    pub several: bool,
    /// "Write to yourself" was clicked.
    pub yourself: bool,
    pub ticked: Vec<PersonId>,
    /// It opens with these ticked, for the files that are handed over.
    pub ticks: Vec<PersonId>,
}

impl PickPage {
    /// Opens with this number in the field, which is being asked about.
    pub fn look_for(&mut self, phone: &str) {
        self.first = phone.into();
    }

    pub fn show(&mut self, ctx: &mut Context, shell: &mut Shell, title: &str, rows: &[Row], found: &Lookup, more: bool) -> Option<PickAct> {
        // Nothing typed, the list at the top, every time it opens.
        let opened = self.panel.on && !self.was;
        if opened {
            self.text = std::mem::take(&mut self.first);
            // What is asked about is the number or the name in it, not the words around it.
            self.asked = number(&self.text).or_else(|| username(&self.text)).unwrap_or_else(|| self.text.clone());
            self.list = List::default();
            self.ticked = std::mem::take(&mut self.ticks);
            self.focus = true;
        }
        self.was = self.panel.on;
        let target = target(shell.body);
        let PickPage { panel, text, list, asked, focus, several, ticked, yourself, .. } = self;
        let several = *several;
        let mut act = None;
        let mut close = false;
        panel.show(ctx, shell, "pick", target, false, |ui, _shell| {
            // The keys steer the list, not the caret in the field.
            let (up, down, enter) = if ui.enabled {
                (ui.ctx.input.take_key(Key::Up), ui.ctx.input.take_key(Key::Down), ui.ctx.input.take_key(Key::Enter))
            } else {
                (false, false, false)
            };
            if opened {
                set_scroll_offset(ui, LIST, Vec2::ZERO);
            }
            let mut area = ui.max_rect;
            // The one button at the bottom, once somebody is ticked.
            let rise = ui.ctx.animate_bool(Id::new("pick send"), several && !ticked.is_empty(), Tuning::SNAP).clamp(0.0, 1.0);
            if rise > 0.01 {
                let r = Rect { min: vec2(area.min.x, area.max.y - 44.0 * rise), max: vec2(area.max.x, area.max.y + 44.0 * (1.0 - rise)) };
                // For files it only says who: nothing is sent here.
                let name = match ticked.len() {
                    _ if title == "Send to" => "Done".to_string(),
                    1 => "Forward to one chat".to_string(),
                    n => format!("Forward to {n} chats"),
                };
                let old = ui.opacity;
                ui.opacity *= rise;
                if send_button(ui, r, &name) && !ticked.is_empty() {
                    act = Some(PickAct::Send(std::mem::take(ticked)));
                    close = true;
                }
                ui.opacity = old;
                area.max.y -= 52.0 * rise;
            }
            // The title, and the way out.
            let head = Rect { min: area.min, max: vec2(area.max.x, area.min.y + 30.0) };
            let line = fit(ui, title, &TITLE, area.width() - 52.0);
            let at = Rect::from_min_size(vec2(area.min.x, head.center().y - line.size.y * 0.5), line.size);
            let said = ui.make_id("pick title");
            if let Some(n) = ui.access(said, Role::Label, at) {
                n.label(title);
            }
            ui.painter().text(at.min, &line, Color::WHITE);
            let cross = ui.make_id("pick close");
            let middle = vec2(area.max.x - 15.0, head.center().y);
            if tap(ui, cross, middle, 30.0, Icon::Close, "Close", Color::TRANSPARENT, Color::white(0.85)) {
                close = true;
            }
            // The field, on a plate of its own.
            let plate = Rect { min: vec2(area.min.x, head.max.y + 14.0), max: vec2(area.max.x, head.max.y + 54.0) };
            ui.painter().fill(plate, 14.0, Color::white(0.12));
            let inner = Rect { min: plate.min + vec2(16.0, 2.0), max: plate.max - vec2(16.0, 2.0) };
            let wide = inner.width();
            let e = ui.in_rect("pick field", inner, |ui| {
                ui.add(TextEdit::new(&mut *text).bare().hint("Name, number or @username").width(wide))
            });
            if std::mem::take(focus) {
                ui.ctx.set_focus(Some(e.id));
                ui.ctx.request_repaint();
            }
            if e.changed {
                ui.ctx.request_repaint();
            }
            list.fill(&*text, rows);
            if up {
                list.step(-1);
            }
            if down {
                list.step(1);
            }
            // An unknown number: writing to somebody new.
            let mut top = plate.max.y + 12.0;
            if more && text.is_empty() {
                let w = (area.width() - 8.0) * 0.5;
                for (n, (name, icon, a)) in [("New group", Icon::Plus, PickAct::NewGroup), ("Join a group", Icon::Link, PickAct::Join)].into_iter().enumerate() {
                    let r = Rect::from_min_size(vec2(area.min.x + (w + 8.0) * n as f32, top), vec2(w, 40.0));
                    if small(ui, r, icon, name) {
                        close = true;
                        act = Some(a);
                    }
                }
                top += 50.0;
                // A line of its own across the whole width.
                let r = Rect::from_min_size(vec2(area.min.x, top), vec2(area.width(), 40.0));
                if small(ui, r, Icon::User, "Message yourself") {
                    close = true;
                    *yourself = true;
                }
                top += 48.0;
            }
            let digits = number(&*text).or_else(|| username(&*text));
            let nothing = Lookup::Nothing;
            let answer = match digits.as_deref() {
                Some(d) if d == asked.as_str() => found,
                _ => &nothing,
            };
            let stranger = digits.as_deref().is_some_and(|d| d.starts_with('@') || !rows.iter().any(|row| holds(row, d)));
            // The line for an unknown number makes room above the list, and gives it back.
            let rises = ui.ctx.animate_bool(Id::new("stranger"), stranger, Tuning::SMOOTH).clamp(0.0, 1.0);
            if let Some(d) = &digits
                && stranger
                && rises > 0.02
            {
                let rect = Rect { min: vec2(area.min.x, top), max: vec2(area.max.x, top + LINE) };
                let keyed = enter && list.at.is_none();
                let whole = ui.opacity;
                ui.opacity *= rises;
                if let Some(a) = stranger_row(ui, rect, d, answer, keyed) {
                    close = matches!(a, PickAct::Picked(..));
                    let a = match a {
                        PickAct::Picked(id, ..) if several => {
                            ticked.push(id);
                            PickAct::Send(std::mem::take(ticked))
                        }
                        a => a,
                    };
                    if matches!(a, PickAct::Lookup(_)) {
                        *asked = d.clone();
                    }
                    act = Some(a);
                }
                ui.opacity = whole;
            }
            top += (LINE + 6.0) * rises;
            // Only the lines in view are drawn: there can be thousands.
            let cells = &list.cells;
            let lit = list.at;
            let room = (area.max.y - top).max(0.0);
            if let Some(i) = lit {
                let seen = scroll_offset(ui, LIST).y;
                let most = (cells.len() as f32 * LINE - room).max(0.0);
                let y = i as f32 * LINE;
                let want = if y < seen {
                    y
                } else if y + LINE > seen + room {
                    y + LINE - room
                } else {
                    seen
                };
                if want != seen {
                    set_scroll_offset(ui, LIST, vec2(0.0, want.min(most)));
                }
            }
            let mut faces: Vec<(usize, Rect)> = Vec::new();
            let mut picked: Option<(PersonId, Rect)> = None;
            // Down to below what was drawn above, where the list begins.
            ui.space(top - area.min.y);
            ui.spacing = 0.0;
            // The lines glide when the text sorts them anew, and come with it.
            let t = super::trade::turned(ui.ctx, Id::new("pick rows"), &list.made.0);
            ScrollArea::new()
                .id(LIST)
                .height(room)
                .bar_inset(8.0)
                .fade(16.0, 12.0)
                .show_rows(ui, LINE, cells.len(), |ui, range| {
                    for i in range {
                        let rect = ui.allocate(vec2(ui.max_rect.width(), LINE));
                        match cells[i] {
                            Cell::Head(word) => {
                                let (at, came) = super::trade::row(ui.ctx, Id::new(("pick head", word)), rect, ui.max_rect.min, t);
                                let whole = ui.opacity;
                                ui.opacity *= came;
                                heading(ui, at, word);
                                ui.opacity = whole;
                            }
                            Cell::Who(k) => {
                                let (at, came) = super::trade::row(ui.ctx, Id::new(("pick row", &rows[k].id)), rect, ui.max_rect.min, t);
                                let whole = ui.opacity;
                                ui.opacity *= came;
                                let (pic, hit) = person(ui, at, &rows[k], lit == Some(i), several.then(|| ticked.contains(&rows[k].id)));
                                ui.opacity = whole;
                                faces.push((i, pic));
                                if hit {
                                    picked = Some((rows[k].id.clone(), pic));
                                }
                            }
                        }
                    }
                });
            if picked.is_none()
                && enter
                && let Some(i) = lit
                && let Some(Cell::Who(k)) = cells.get(i)
            {
                let fallback = vec2(area.min.x + 6.0 + FACE * 0.5, top + LINE * 0.5);
                let pic = faces
                    .iter()
                    .find(|f| f.0 == i)
                    .map(|f| f.1)
                    .unwrap_or_else(|| Rect::from_center_size(fallback, Vec2::splat(FACE)));
                picked = Some((rows[*k].id.clone(), pic));
            }
            // Enter on an empty field sends to the ones that are ticked.
            if several && picked.is_none() && enter && text.is_empty() && !ticked.is_empty() {
                close = true;
                act = Some(PickAct::Send(std::mem::take(ticked)));
            }
            if let Some((id, pic)) = picked {
                if !several {
                    close = true;
                    act = Some(PickAct::Picked(id, pic.center(), pic.width()));
                } else if let Some(n) = ticked.iter().position(|t| *t == id) {
                    ticked.remove(n);
                } else if ticked.len() >= crate::model::CHATS {
                    act = Some(PickAct::Full);
                } else {
                    ticked.push(id);
                    // The next name can be typed at once.
                    text.clear();
                    *focus = true;
                }
                ui.ctx.request_repaint();
            }
            // Nobody fits, and it is not a number either.
            if !stranger && !cells.iter().any(|c| matches!(c, Cell::Who(_))) {
                let rest = Rect { min: vec2(area.min.x, top), max: area.max };
                if rest.height() > 60.0 {
                    empty_list(ui, rest);
                }
            }
        });
        if close {
            panel.close();
            ctx.request_repaint();
        }
        act
    }
}

/// A flat button with an icon and words.
fn small(ui: &mut Ui, r: Rect, icon: Icon, name: &str) -> bool {
    let id = Id::new(("pick button", name));
    let p = ui.interact(id, r, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, r) {
        n.label(name);
    }
    if p.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), p.hovered || ui.ctx.shows_focus(id), Tuning::SNAP);
    let l = ui.layout_text(name, &TextStyle::new(13.5).weight(Weight::Semibold));
    let x = r.center().x - (l.size.x + 24.0) * 0.5;
    let mut q = ui.painter();
    q.fill(r, 14.0, Color::white(0.10 + 0.08 * over));
    q.icon(vec2(x + 8.0, r.center().y), 17.0, icon, Color::WHITE);
    q.text(vec2(x + 24.0, r.center().y - l.size.y * 0.5), &l, Color::WHITE);
    p.clicked
}

/// The one button below the list.
fn send_button(ui: &mut Ui, r: Rect, name: &str) -> bool {
    let id = Id::new("pick send button");
    let p = ui.interact(id, r, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, r) {
        n.label(name);
    }
    if p.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let down = 1.0 - 0.02 * ui.ctx.animate_bool(id.with("down"), p.held, Tuning::PRESS);
    let l = ui.layout_text(name, &NAME);
    let focus = ui.ctx.shows_focus(id);
    let mut q = ui.painter();
    q.fill(r.scale_from_center(down, down), 16.0, super::people::MILK);
    q.text_centered(r, &l, INK, down);
    if focus {
        q.stroke(r.expand(1.5), 17.0, 2.0, Color::WHITE);
    }
    p.clicked
}

/// Where the panel stands: at the right, low, and never taller than 600.
fn target(body: Rect) -> Rect {
    let tall = (body.height() - 74.0 - 92.0).clamp(240.0, 600.0);
    Rect {
        min: vec2(body.max.x - 20.0 - 400.0, body.max.y - 92.0 - tall),
        max: vec2(body.max.x - 20.0, body.max.y - 92.0),
    }
}

/// Small letters without accents, so "tomas" finds Tomás.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// The digits of a number that was typed, if it looks like one.
fn number(text: &str) -> Option<String> {
    let phone = text.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c));
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    (phone && digits.len() >= 7).then_some(digits)
}

/// The digits of a part of a number, however it is written: without the zeros
/// in front that are dialled at home or for another country.
pub(super) fn part_of_number(text: &str) -> Option<String> {
    let phone = text.chars().all(|c| c.is_ascii_digit() || " +-()/.".contains(c));
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_start_matches('0');
    (phone && !digits.is_empty()).then(|| digits.to_string())
}

/// "@name", maybe with a key behind it, if it looks like a username.
fn username(text: &str) -> Option<String> {
    let mut parts = text.trim().strip_prefix('@')?.split_whitespace();
    let (name, key) = (parts.next()?, parts.next());
    let fits = (3..=35).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_');
    (fits && parts.next().is_none()).then(|| match key {
        Some(key) => format!("@{name} {key}"),
        None => format!("@{name}"),
    })
}

/// The digits in what is under the name, such as the number of somebody.
fn digits_of(row: &Row) -> String {
    row.about.chars().filter(char::is_ascii_digit).collect()
}

/// Whether this person is the one with that number.
fn holds(row: &Row, digits: &str) -> bool {
    digits_of(row).contains(digits)
}

/// 0 for the start of a word in the name, 1 for anywhere in the name, and 2
/// for the digits in what is under it. `None` for no fit at all.
fn rank(row: &Row, text: &str) -> Option<u8> {
    let name = plain(&row.name);
    if name.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(text)) {
        return Some(0);
    }
    if name.contains(text) {
        return Some(1);
    }
    part_of_number(text).is_some_and(|d| digits_of(row).contains(&d)).then_some(2)
}

/// One person: their picture, their name, and what is under it.
fn person(ui: &mut Ui, rect: Rect, row: &Row, lit: bool, tick: Option<bool>) -> (Rect, bool) {
    let id = ui.make_id(("pick", row.id.as_str()));
    let r = ui.interact(id, rect, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, rect) {
        n.label(&row.name);
        if let Some(on) = tick {
            n.toggled(on);
        }
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let on = ui.ctx.animate_bool(id.with("tick"), tick == Some(true), Tuning::SNAP).clamp(0.0, 1.1);
    let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
    let focus = ui.ctx.shows_focus(id);
    let plate = (0.10 * over).max(if lit { 0.14 } else { 0.0 });
    let pic = Rect::from_center_size(vec2(rect.min.x + 6.0 + FACE * 0.5, rect.center().y), Vec2::splat(FACE));
    let wide = rect.width() - FACE - if tick.is_some() { 72.0 } else { 40.0 };
    let name = fit(ui, &row.name, &NAME, wide);
    let about = fit(ui, &row.about, &SMALL, wide);
    let letter = row.name.chars().next().unwrap_or('?').to_uppercase().to_string();
    let glyph = ui.layout_text(&letter, &LETTER);
    let mut p = ui.painter();
    if plate > 0.0 {
        p.fill(rect, 16.0, Color::white(plate));
    }
    match row.face {
        Some(face) => p.image(pic, Corner::Capsule, face, cover(1.0, pic), Color::WHITE),
        None => {
            p.fill(pic, Corner::Capsule, row.color);
            p.text_centered(pic, &glyph, INK, 1.0);
        }
    }
    let x = pic.max.x + 14.0;
    let top = rect.center().y - (name.size.y + 3.0 + about.size.y) * 0.5;
    p.text(vec2(x, top), &name, Color::WHITE);
    p.text(vec2(x, top + name.size.y + 3.0), &about, Color::white(0.74));
    if tick.is_some() {
        let c = Rect::from_center_size(vec2(rect.max.x - 24.0, rect.center().y), Vec2::splat(24.0));
        p.stroke(c, Corner::Capsule, 1.8, Color::white(0.6));
        p.fill(c.scale_from_center(on, on), Corner::Capsule, super::people::MILK.fade(on.min(1.0)));
        p.icon(c.center(), 15.0 * on, Icon::Check, INK.fade(on.min(1.0)));
    }
    if focus {
        p.stroke(rect.shrink(1.0), 16.0, 2.0, Color::WHITE);
    }
    (pic, r.clicked)
}

/// A number that is in nobody's list, and what can be done with it.
fn stranger_row(ui: &mut Ui, rect: Rect, digits: &str, answer: &Lookup, keyed: bool) -> Option<PickAct> {
    let id = ui.make_id("pick stranger");
    let r = ui.interact(id, rect, Sense::Click);
    ui.ctx.focusable(id);
    let user = digits.starts_with('@');
    let name = if user { format!("Message {}", digits.split(' ').next().unwrap_or(digits)) } else { format!("Message +{digits}") };
    if let Some(n) = ui.access(id, Role::Button, rect) {
        n.label(&name);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
    let focus = ui.ctx.shows_focus(id);
    let (word, dim) = match answer {
        Lookup::Nothing => ("Look it up".to_string(), 0.74),
        Lookup::Asking => ("Looking it up".to_string(), 0.74),
        Lookup::Found(_) => ("Start chat".to_string(), 0.88),
        Lookup::Nobody if user => ("Nobody has that username".to_string(), 0.74),
        Lookup::Nobody => ("This number has no WhatsApp account".to_string(), 0.74),
        Lookup::Failed(why) => (why.clone(), 0.74),
    };
    let pic = Rect::from_center_size(vec2(rect.min.x + 6.0 + FACE * 0.5, rect.center().y), Vec2::splat(FACE));
    let wide = rect.width() - FACE - 40.0;
    let line = fit(ui, &name, &NAME, wide);
    let small = fit(ui, &word, &SMALL, wide);
    let x = pic.max.x + 14.0;
    let top = rect.center().y - (line.size.y + 3.0 + small.size.y) * 0.5;
    {
        let mut p = ui.painter();
        if over > 0.0 {
            p.fill(rect, 16.0, Color::white(0.10 * over));
        }
        p.fill(pic, Corner::Capsule, Color::white(0.14));
        p.icon(pic.center(), 18.0, Icon::Plus, Color::WHITE);
        p.text(vec2(x, top), &line, Color::WHITE);
        p.text(vec2(x, top + line.size.y + 3.0), &small, Color::white(dim));
        if focus {
            p.stroke(rect.shrink(1.0), 16.0, 2.0, Color::WHITE);
        }
    }
    if matches!(answer, Lookup::Asking) {
        let y = top + line.size.y + 3.0 + small.size.y * 0.5;
        let at = vec2(x + small.size.x + 13.0, y);
        let turn = Rect::from_center_size(at, Vec2::splat(14.0));
        ui.in_rect("pick spin", turn, |ui| {
            ui.add(Spinner::new().size(14.0));
        });
        ui.ctx.request_repaint();
    }
    if !r.clicked && !keyed {
        return None;
    }
    match answer {
        Lookup::Found(who) => Some(PickAct::Picked(who.clone(), pic.center(), pic.width())),
        Lookup::Nothing | Lookup::Failed(_) => Some(PickAct::Lookup(digits.to_string())),
        Lookup::Asking | Lookup::Nobody => None,
    }
}

/// Says who a group of rows is, in a row of the same height.
fn heading(ui: &mut Ui, rect: Rect, word: &str) {
    let line = ui.layout_text(word, &HEADING);
    let at = vec2(rect.min.x + 8.0, rect.center().y - line.size.y * 0.5);
    ui.painter().text(at, &line, Color::white(0.58));
}

/// There is nobody by that name.
fn empty_list(ui: &mut Ui, area: Rect) {
    let wide = (area.width() - 40.0).max(80.0);
    let title = ui.layout_text("No results", &EMPTY);
    let hint = ui.layout_text(
        "Type a phone number with its country code, or a username with @, to message someone new",
        &TextStyle::new(13.0).wrap(wide).align(TextAlign::Center),
    );
    let top = area.center().y - (title.size.y + 10.0 + hint.size.y) * 0.5;
    let mid = area.center().x;
    let say = Rect::from_min_size(vec2(mid - title.size.x * 0.5, top), title.size);
    let id = ui.make_id("pick nobody");
    if let Some(n) = ui.access(id, Role::Label, say) {
        n.label("No results");
    }
    let mut p = ui.painter();
    p.text(say.min, &title, Color::WHITE);
    p.text(vec2(mid - hint.size.x * 0.5, top + title.size.y + 10.0), &hint, Color::white(0.60));
}

/// A flat round button on glass. Glass never lies on glass.
#[allow(clippy::too_many_arguments)]
fn tap(ui: &mut Ui, id: Id, at: Vec2, size: f32, icon: Icon, name: &str, plate: Color, ink: Color) -> bool {
    let rect = Rect::from_center_size(at, Vec2::splat(size));
    let r = ui.interact(id, rect, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, rect) {
        n.label(name);
    }
    if r.hovered {
        ui.ctx.cursor = Cursor::Pointer;
    }
    let over = ui.ctx.animate_bool(id.with("over"), r.hovered, Tuning::SNAP);
    let down = ui.ctx.animate_bool(id.with("down"), r.held, Tuning::PRESS);
    let focus = ui.ctx.shows_focus(id);
    let mut p = ui.painter();
    let shape = Rect::from_center_size(at, Vec2::splat(size * (1.0 - 0.08 * down)));
    if plate.a > 0.0 {
        p.fill(shape, Corner::Capsule, plate);
    }
    p.fill(shape, Corner::Capsule, Color::white(0.16 * over));
    p.icon(at, 20.0 * (1.0 - 0.08 * down), icon, ink);
    if focus {
        p.stroke(rect.expand(1.0), Corner::Capsule, 2.0, Color::WHITE);
    }
    r.clicked
}
