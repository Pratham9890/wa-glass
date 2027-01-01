//! Pages on two sheets of glass. At the left is what belongs to you: updates,
//! calls and locked chats. At the right is one person or one
//! group. A page can lead to another one, the arrow leads back.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use glass_kit::prelude::*;
use glass_kit::win;

use super::form::{self, At, Form};
use super::{Pools, lock, talk};
use crate::model::*;

#[derive(Clone, PartialEq, Debug)]
pub enum Page {
    // At the left.
    Updates,
    /// The channels you follow.
    Channels,
    /// A new status post.
    Post,
    /// Follows a channel.
    Follow,
    Calls,
    /// Whom to call.
    Dial,
    Locked,
    // At the right.
    Person(PersonId),
    /// A channel you follow.
    Channel(PersonId),
    /// Somebody, seen from this group.
    Member(PersonId, PersonId),
    Code(PersonId),
    Group(PersonId),
    Edit(PersonId),
    Rules(PersonId),
    Label(PersonId),
    Asking(PersonId),
    Add(PersonId),
    NewGroup,
    Join,
    /// Who has this message of yours.
    Readers(PersonId, String),
    /// The colors of a chat.
    Look(PersonId),
    /// Who is in the call that is on.
    Bring,
    /// A question before something that is hard to bring back.
    Sure(super::sure::Sure),
}

/// What a click on a page does to the page itself.
pub enum Go {
    To(Page),
    Back,
    /// Also over the page before.
    Twice,
    Close,
}

#[derive(Default)]
pub struct Stack {
    form: Form,
    pages: Vec<Page>,
    /// How much of the page is there. It goes before the next one comes.
    turn: Spring,
    /// The step to take once this page has gone, and in which direction the
    /// pages move: 1 further in, -1 back.
    next: Option<Go>,
    way: f32,
}

impl Stack {
    pub fn on(&self) -> bool {
        self.form.panel.on
    }
    pub fn there(&self) -> bool {
        self.form.panel.there()
    }
    pub fn close(&mut self) {
        self.form.panel.close();
    }
    /// The page that is open.
    pub fn page(&self) -> Option<&Page> {
        self.pages.last().filter(|_| self.on())
    }
    /// The page it was opened with.
    pub fn first(&self) -> Option<&Page> {
        self.pages.first()
    }
    pub fn shows(&self, page: &Page) -> bool {
        self.on() && self.pages.contains(page)
    }
}

/// A file was chosen for a page.
pub enum Chosen {
    Face(PathBuf, Option<((u32, u32), Vec<u8>)>),
    Post(Result<super::updates::Picked, String>),
    Wrong(String),
    /// A picture for behind this chat, or behind all without a name.
    Wall(PersonId, PathBuf),
}

pub struct Sheets {
    pub left: Stack,
    pub right: Stack,
    pub go: Option<Go>,
    /// The field that gets the keyboard next.
    pub focus: bool,
    /// The fields of the page that is open.
    pub text: String,
    pub more: String,
    pub seek: String,
    pub picks: Vec<PersonId>,
    /// A picture that was chosen for a group or for you.
    pub photo: Option<(PathBuf, Option<ImageId>)>,
    pub post: Option<super::updates::Picked>,
    pub paint: usize,
    pub wrong: String,
    /// Log out, once everything is drawn.
    pub leave: bool,
    pub jobs: Jobs<Chosen>,

    pub groups: HashMap<PersonId, GroupInfo>,
    /// What people say about themselves, and their names behind the "@".
    pub abouts: HashMap<PersonId, (String, String)>,
    pub codes: HashMap<PersonId, Result<String, String>>,
    pub channels: Option<Vec<Channel>>,
    /// The channel at the address that was typed.
    pub found: Option<Result<Channel, String>>,
    pub hushed: HashSet<PersonId>,
    pub privacy: Vec<(String, String)>,
    pub calls: Vec<Call>,
    pub rooms: Option<Vec<Room>>,
    pub large: Option<(PersonId, Vec<Message>)>,
    pub taken: HashSet<String>,
    /// How many bytes and files go when nobody undoes it.
    pub freeing: (u64, u32),
    /// Who has the message of the page that is open.
    pub readers: Option<(String, Vec<crate::model::Reader>)>,
}

impl Sheets {
    pub fn new(ctx: &Context) -> Self {
        Self {
            left: Stack::default(),
            right: Stack::default(),
            go: None,
            focus: false,
            text: String::new(),
            more: String::new(),
            seek: String::new(),
            picks: Vec::new(),
            photo: None,
            post: None,
            paint: 0,
            wrong: String::new(),
            leave: false,
            jobs: Jobs::new(ctx),
            groups: HashMap::new(),
            abouts: HashMap::new(),
            codes: HashMap::new(),
            channels: None,
            found: None,
            hushed: HashSet::new(),
            privacy: Vec::new(),
            calls: Vec::new(),
            rooms: None,
            large: None,
            taken: HashSet::new(),
            freeing: (0, 0),
            readers: None,
        }
    }

    /// Another account: nothing of the old one stays.
    pub fn clear(&mut self) {
        self.left.close();
        self.right.close();
        self.groups.clear();
        self.abouts.clear();
        self.codes.clear();
        (self.channels, self.found, self.rooms, self.large) = (None, None, None, None);
        self.hushed.clear();
        self.readers = None;
        self.privacy.clear();
        self.calls.clear();
    }
}

fn at_left(p: &Page) -> bool {
    matches!(p, Page::Updates | Page::Post | Page::Channels | Page::Follow | Page::Calls | Page::Dial | Page::Locked)
}

impl Pools {
    /// Opens a page on its sheet, which grows out of `home`.
    pub fn page_open(&mut self, page: Page, home: Rect) {
        if page == Page::Updates && self.flow.side.is_none() {
            return self.board_open(home);
        }
        self.pond_close();
        // These belong to the page with the status and lie over it.
        if !matches!(page, Page::Post | Page::Channels | Page::Follow | Page::Channel(_)) {
            self.board_close();
        }
        let left = at_left(&page);
        self.page_ready(&page);
        if page == Page::Calls {
            self.shown.full = None;
        }
        // Whoever opens the locked ones is asked every time.
        self.lock.forget();
        let (s, other) = if left { (&mut self.sheets.left, &mut self.sheets.right) } else { (&mut self.sheets.right, &mut self.sheets.left) };
        other.close();
        s.pages = vec![page];
        s.turn = Spring::new(1.0);
        s.next = None;
        s.form.open(home);
        self.pick.panel.close();
        self.list.close();
        self.accounts_page.panel.close();
        self.dirty = true;
    }

    /// The same button again closes it.
    pub(super) fn page_toggle(&mut self, page: Page, home: Rect) {
        if page == Page::Updates && self.board.on {
            self.sheets.left.close();
            self.sheets.right.close();
            return self.board_close();
        }
        let s = if at_left(&page) { &mut self.sheets.left } else { &mut self.sheets.right };
        if s.on() && s.pages.first() == Some(&page) {
            s.close();
            self.dirty = true;
        } else {
            self.page_open(page, home);
        }
    }

    /// Its fields are filled, and what it shows is asked for.
    fn page_ready(&mut self, page: &Page) {
        let s = &mut self.sheets;
        s.wrong.clear();
        s.seek.clear();
        s.focus = matches!(page, Page::Post | Page::Follow | Page::Label(_) | Page::NewGroup | Page::Join | Page::Add(_) | Page::Locked);
        s.text.clear();
        s.more.clear();
        s.picks.clear();
        s.taken.clear();
        s.photo = None;
        match page {
            Page::Updates => {
                self.ask(Ask::Channels);
                self.status_load();
            }
            Page::Post => (s.post, s.paint) = (None, (talk::now() / 60_000) as usize % PAINTS.len()),
            Page::Readers(chat, id) => {
                s.readers = None;
                let ask = Ask::Readers { chat: chat.clone(), id: id.clone() };
                self.ask(ask);
            }
            Page::Channels => self.ask(Ask::Channels),
            Page::Follow => s.found = None,
            Page::Calls => self.look_up_calls(),
            Page::Person(who) | Page::Member(_, who) => self.ask(Ask::About(who.clone())),
            Page::Code(who) => self.ask(Ask::Code(who.clone())),
            Page::Channel(who) => {
                // What is known of it comes from the list of channels.
                let here = s.channels.as_ref().is_some_and(|all| all.iter().any(|c| c.id == *who));
                if !here {
                    self.ask(Ask::Channels);
                }
            }
            Page::Group(chat) => self.ask(Ask::Group(chat.clone())),
            Page::Edit(chat) => {
                if let Some(g) = s.groups.get(chat) {
                    (s.text, s.more) = (g.name.clone(), g.about.clone());
                }
            }
            Page::Label(chat) => {
                let me = self.me();
                if let Some(m) = self.sheets.groups.get(chat).and_then(|g| g.members.iter().find(|m| m.who == me)) {
                    self.sheets.text = m.label.clone();
                }
            }
            _ => {}
        }
    }

    fn page_title(&self, page: &Page) -> &'static str {
        match page {
            Page::Updates => "Updates",
            Page::Post => "Your status",
            Page::Channels => "Channels",
            Page::Follow => "Follow a channel",
            Page::Calls => "Calls",
            Page::Dial => "New call",
            Page::Bring => "In this call",
            Page::Locked => "Locked chats",
            Page::Person(_) => "Contact info",
            Page::Channel(_) => "Channel info",
            Page::Member(..) => "In this group",
            Page::Code(_) => "Security code",
            Page::Group(_) => "Group info",
            Page::Edit(_) => "Name and description",
            Page::Rules(_) => "Group permissions",
            Page::Label(_) => "Your role",
            Page::Asking(_) => "Requests to join",
            Page::Add(_) => "Add people",
            Page::NewGroup => "New group",
            Page::Join => "Join a group",
            Page::Look(_) => "Chat theme",
            Page::Readers(..) => "Message info",
            Page::Sure(what) => what.title(),
        }
    }

    /// Draws both sheets.
    pub(super) fn sheets(&mut self, ctx: &mut Context, shell: &mut Shell) {
        // "Write to yourself", opened the way a picked person is.
        if std::mem::take(&mut self.pick.yourself) {
            let me = self.me();
            self.pick.panel.close();
            if !me.is_empty() {
                let k = self.chat_or_new(&me);
                self.open(ctx, shell, k);
                self.write = Some(k);
            }
            ctx.request_repaint();
        }
        for got in self.sheets.jobs.done() {
            match got {
                Chosen::Face(path, small) => {
                    let image = small.map(|(size, rgba)| ctx.add_image(size.0, size.1, rgba));
                    if image.is_none() {
                        self.sheets.wrong = "This picture can't be opened".into();
                    } else {
                        self.sheets.photo = Some((path, image));
                        self.face_chosen();
                    }
                }
                Chosen::Post(Ok(mut p)) => {
                    let (size, rgba) = std::mem::take(&mut p.rgba);
                    p.image = Some((ctx.add_image(size.0, size.1, rgba), size.0 as f32 / size.1.max(1) as f32));
                    self.sheets.post = Some(p);
                    self.sheets.wrong.clear();
                }
                Chosen::Wall(chat, path) => self.wall_chosen(shell, &chat, path),
                Chosen::Post(Err(e)) | Chosen::Wrong(e) => self.sheets.wrong = e,
            }
            ctx.request_repaint();
        }
        for left in [true, false] {
            self.stack(ctx, shell, left);
        }
    }

    fn stack(&mut self, ctx: &mut Context, shell: &mut Shell, left: bool) {
        let mut s = std::mem::take(if left { &mut self.sheets.left } else { &mut self.sheets.right });
        let page = s.pages.last().cloned();
        if let Some(page) = page.filter(|_| s.there()) {
            s.form.back = s.pages.len() > 1;
            let was = s.on();
            // A post lies over it and closes first.
            let under = self.look.panel.on;
            // The calls are a pool beside the people, who can still be used.
            let pool = !shell.side() && s.pages.first() == Some(&Page::Calls);
            s.form.panel.free = under || pool;
            s.form.panel.head = pool.then_some(Icon::Phone);
            s.form.feet = if pool && page == Page::Calls { &[(Icon::Phone, "New call"), (Icon::Link, "Create a call link")] } else { &[] };
            // From one page to the next with one click.
            s.form.panel.through = if shell.side() {
                None
            } else {
                left.then(|| super::flow::bars(shell.sheet_at)[0])
            };
            if s.form.back && was && !under && ctx.input.take_key(Key::Escape) {
                self.sheets.go = Some(Go::Back);
            }
            let goes = s.next.is_some();
            let (to, tuning) = if goes { (0.0, Tuning::new(0.13, 1.0)) } else { (1.0, Tuning::new(0.28, 1.0)) };
            if s.turn.step(to, ctx.tuning(tuning), ctx.dt * shell.pace) || goes {
                ctx.request_repaint();
            }
            let title = self.page_title(&page);
            s.form.away = 1.0 - s.turn.value.clamp(0.0, 1.0);
            // Further in: this one leaves to the left, the next comes from the right.
            s.form.shift = s.form.away * s.way * if goes { -16.0 } else { 30.0 };
            // Long texts and codes need more room than lists.
            let wide = if matches!(page, Page::Code(_) | Page::Edit(_) | Page::Post) { 390.0 } else { 370.0 };
            let at = if pool {
                At::Pool(Self::calls_pool(shell.body))
            } else if left && !self.board.on {
                At::Left
            } else {
                At::Right
            };
            let name = format!("page {page:?}");
            let back = s.form.show(ctx, shell, &name, title, wide, at, false, |ui, shell| {
                ui.enabled &= !goes;
                self.page(ui, shell, &page);
                if !self.sheets.wrong.is_empty() {
                    ui.styled_text(&self.sheets.wrong, TextStyle::new(13.0).wrap(ui.available_width()), Color::hex(0xffb3a8));
                }
            });
            if back {
                self.sheets.go = Some(Go::Back);
            }
            match s.form.foot.take() {
                Some(0) => self.sheets.go = Some(Go::To(Page::Dial)),
                Some(_) => self.call_link(ctx, shell, false),
                None => {}
            }
            match self.sheets.go.take() {
                Some(Go::To(p)) if s.next.is_none() => (s.next, s.way) = (Some(Go::To(p)), 1.0),
                Some(back @ (Go::Back | Go::Twice)) if s.pages.len() > 1 => {
                    if s.next.is_none() {
                        (s.next, s.way) = (Some(back), -1.0);
                    }
                }
                Some(Go::To(_)) | None => {}
                Some(_) => s.form.panel.close(),
            }
            if s.next.is_some() && s.on() && s.turn.value < 0.3 {
                match s.next.take() {
                    Some(Go::To(p)) => {
                        self.page_ready(&p);
                        s.pages.push(p);
                    }
                    back => {
                        s.pages.pop();
                        if matches!(back, Some(Go::Twice)) && s.pages.len() > 1 {
                            s.pages.pop();
                        }
                        if let Some(p) = s.pages.last().cloned() {
                            self.page_ready(&p);
                        }
                    }
                }
                // Not from nothing: the sheet would be empty for a moment.
                s.turn = Spring::new(0.22);
            }
            if was != s.on() {
                self.dirty = true;
                self.lock.forget();
            }
        }
        *(if left { &mut self.sheets.left } else { &mut self.sheets.right }) = s;
    }

    fn page(&mut self, ui: &mut Ui, shell: &mut Shell, page: &Page) {
        match page {
            Page::Updates => self.updates_page(ui, shell),
            Page::Post => self.post_page(ui, shell),
            Page::Channels => self.channels_page(ui, shell),
            Page::Follow => self.follow_page(ui, shell),
            Page::Calls => self.calls_page(ui, shell),
            Page::Dial => self.dial_page(ui, shell),
            Page::Bring => self.bring_page(ui, shell),
            Page::Locked => self.locked_page(ui, shell),
            Page::Person(who) => self.person_page(ui, shell, who, None),
            Page::Channel(who) => self.channel_page(ui, shell, who),
            Page::Member(chat, who) => self.person_page(ui, shell, who, Some(chat)),
            Page::Code(who) => self.code_page(ui, who),
            Page::Group(chat) => self.group_page(ui, shell, chat),
            Page::Edit(chat) => self.edit_page(ui, chat),
            Page::Rules(chat) => self.rules_page(ui, shell, chat),
            Page::Label(chat) => self.label_page(ui, chat),
            Page::Asking(chat) => self.asking_page(ui, chat),
            Page::Add(chat) => self.add_page(ui, chat),
            Page::NewGroup => self.new_group_page(ui, shell),
            Page::Join => self.join_page(ui),
            Page::Sure(what) => self.sure_page(ui, shell, what),
            Page::Readers(chat, id) => self.readers_page(ui, chat, id),
            Page::Look(chat) => self.colors_page(ui, shell, chat),
        }
    }

    /// The color, letter and picture of a person, group or channel.
    pub(super) fn look_of(&self, id: &str) -> (Color, String, Option<ImageId>) {
        let k = self.chat_of(id).filter(|k| !self.chats[*k].group());
        if let Some(f) = k.and_then(|k| self.chats[k].faces.first()) {
            return (self.color(id), f.letter.clone(), f.image);
        }
        let name = if id == self.me() { self.your_name() } else { self.title_of(id) };
        let f = talk::Face::new(id, &name, self.images.get(id).copied());
        (self.color(id), f.letter, f.image)
    }

    /// The name of a person, group or channel.
    pub(super) fn title_of(&self, id: &str) -> String {
        match self.chats.iter().find(|c| c.row.id == id) {
            Some(c) => c.name.clone(),
            None => talk::name_of(id, &self.people),
        }
    }

    pub(super) fn your_name(&self) -> String {
        let a = self.office.acc().map(|a| a.info.clone()).unwrap_or_default();
        if a.name.is_empty() { format!("+{}", a.phone) } else { a.name }
    }

    /// One line for somebody.
    pub(super) fn face_row(&self, ui: &mut Ui, id: Id, who: &str, about: &str, end: form::End) -> Response {
        let (color, letter, image) = self.look_of(who);
        let name = if who == self.me() { "You".to_string() } else { self.title_of(who) };
        form::row(ui, id, form::Pic::Face(color, &letter, image), &name, about, end)
    }

    /// Asks Windows for a picture of a group or of you.
    pub(super) fn choose_face(&mut self, shell: &Shell) {
        let window = shell.window;
        self.sheets.jobs.run_with(move |tell| {
            let Some(p) = win::choose_file(window, "Choose a picture", "*.jpg;*.jpeg;*.png;*.webp;*.bmp") else { return };
            let small = std::fs::read(&p).ok().and_then(|d| crate::link::manage::square(&d)).and_then(|d| glass_kit::image::load_from_memory(&d).ok()).map(|i| {
                let i = i.thumbnail_exact(256, 256).to_rgba8();
                (i.dimensions(), i.into_raw())
            });
            tell.send(Chosen::Face(p, small));
        });
    }

    /// A list of people to choose from, with a field above it.
    pub(super) fn choose_people(&mut self, ui: &mut Ui, not: &[PersonId]) {
        let hint = if self.sheets.picks.is_empty() { "Search contacts".to_string() } else { format!("{} chosen, search for more", self.sheets.picks.len()) };
        let mut focus = std::mem::take(&mut self.sheets.focus);
        form::line(ui, "seek", &mut self.sheets.seek, &hint, &mut focus);
        let want = self.sheets.seek.trim().to_lowercase();
        let me = self.me();
        let mut all: Vec<(bool, String, PersonId)> = self
            .people
            .values()
            .filter(|p| p.id != me && !is_channel(&p.id) && !not.contains(&p.id) && (!p.name.is_empty() || self.sheets.picks.contains(&p.id)))
            .map(|p| (!self.sheets.picks.contains(&p.id), p.title(), p.id.clone()))
            .filter(|p| !p.0 || want.is_empty() || p.1.to_lowercase().contains(&want))
            .collect();
        all.sort_by_key(|p| (p.0, p.1.to_lowercase()));
        if all.is_empty() {
            form::words(ui, "No results");
        }
        let rest = all.len().saturating_sub(MOST);
        for (off, _, id) in all.into_iter().take(MOST) {
            // Whoever is ticked glides up to the others that are.
            let place = Rect::from_min_size(ui.cursor, vec2(ui.available_width(), 48.0));
            let by = glide(ui.ctx, Id::new(("choose at", &id)), place, ui.max_rect.min).min - place.min;
            ui.cursor += by;
            let hit = self.face_row(ui, Id::new(("choose", &id)), &id, "", form::End::Check(!off)).clicked;
            ui.cursor -= by;
            if hit {
                if off {
                    self.sheets.picks.push(id);
                    self.sheets.seek.clear();
                } else {
                    self.sheets.picks.retain(|p| *p != id);
                }
                ui.ctx.request_repaint();
            }
        }
        if rest > 0 {
            form::words(ui, &format!("{rest} more. Search to find them."));
        }
    }

    /// Opens a chat from a page. The page goes.
    pub(super) fn talk_to(&mut self, ctx: &mut Context, shell: &mut Shell, id: &str) {
        self.sheets.go = Some(Go::Close);
        let k = self.chat_or_new(id);
        self.open(ctx, shell, k);
        self.write = Some(k);
    }

    /// Whether anything about this chat may be seen now.
    pub(super) fn secret(&self, k: usize) -> bool {
        self.chats[k].row.locked && self.lock.how != lock::How::Open
    }
}

/// More people nobody scrolls through.
pub const MOST: usize = 60;
