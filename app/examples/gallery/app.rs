//! The app: what it shows and what it does. This is the file to change.
//!
//! It shows the pictures of a folder: a grid that loads while you scroll, a
//! viewer that grows out of the grid with a panel for details, two pictures
//! compared, favorites, and work on other threads.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use glass_kit::prelude::*;
use glass_kit::{scan, win};

/// Pictures are often portraits: height divided by width of a card.
const SHAPE: f32 = 1.3;

#[derive(Clone)]
struct Photo {
    key: u64,
    file: std::rc::Rc<scan::File>,
    name: String,
}

impl Item for Photo {
    fn key(&self) -> u64 {
        self.key
    }
    fn name(&self) -> String {
        self.name.clone()
    }
}

/// What comes back from other threads.
enum News {
    Folder(PathBuf),
    Found(Vec<scan::File>),
    Failed(String),
}

pub struct Gallery {
    folder: Option<PathBuf>,
    photos: Vec<Photo>,
    loading: bool,
    favorites: HashSet<String>,
    view: usize,
    search: String,
    grid: Cards<Photo>,
    files: Files,
    pics: Pics,
    jobs: Jobs<News>,
    viewer: Option<Viewer>,
    compare: Option<Compare>,
}

impl GlassApp for Gallery {
    const NAME: &'static str = "Glass Gallery";

    fn new(ctx: &mut Context, shell: &mut Shell) -> Self {
        let files = Files::default();
        let mut app = Self {
            folder: None,
            photos: Vec::new(),
            loading: false,
            favorites: load(&shell.folder.join("favorites.json")).unwrap_or_default(),
            view: shell.settings.read("view").unwrap_or(0),
            search: String::new(),
            grid: Cards::new("photos"),
            pics: Pics::of_files(ctx, files.clone(), Some(shell.folder.join("small"))),
            files,
            jobs: Jobs::new(ctx),
            viewer: None,
            compare: None,
        };
        app.grid.zoom = shell.settings.read("zoom").unwrap_or(0);
        if let Some(f) = shell.settings.get("folder").map(PathBuf::from) {
            app.open(f, shell);
        }
        app
    }

    fn frame(&mut self, ctx: &mut Context, shell: &mut Shell) {
        for news in self.jobs.done() {
            match news {
                News::Folder(f) => self.open(f, shell),
                News::Found(found) => {
                    self.loading = false;
                    self.photos = found.into_iter().map(|f| self.photo(f)).collect();
                }
                News::Failed(why) => {
                    self.loading = false;
                    shell.say(why);
                }
            }
        }

        if self.folder.is_none() || self.photos.is_empty() {
            self.show_empty(ctx, shell);
        } else {
            self.show_grid(ctx, shell);
        }

        // While a picture is open the bars make room for it.
        let calm = self.viewer.is_none() && self.compare.is_none();
        if shell.views(ctx, "sort", calm, &mut self.view, &["Newest", "Name", "Favorites"]) {
            shell.settings.set("view", self.view);
        }
        shell.search(ctx, "find", Place::TopRight, calm, 180.0, "Search", &mut self.search);
        self.show_selection(ctx, shell, calm);
        self.show_large(ctx, shell);

        // Once at the end of every frame.
        self.pics.update(ctx);
    }

    fn settings(&mut self, ui: &mut Ui, shell: &mut Shell) {
        ui.strong("Folder");
        let name = self.folder.as_ref().map_or("None yet".into(), |f| f.display().to_string());
        ui.caption(&name);
        ui.space(4.0);
        if small_button(ui, Id::new("other folder"), "Choose folder", true).clicked {
            self.choose(shell);
        }
    }

    fn dropped(&mut self, _ctx: &mut Context, shell: &mut Shell, path: &Path) {
        let folder = if path.is_dir() { Some(path) } else { path.parent() };
        if let Some(f) = folder {
            self.open(f.into(), shell);
        }
    }
}

impl Gallery {
    /// Asks for a folder on another thread, as the dialog waits for an answer.
    fn choose(&self, shell: &Shell) {
        let window = shell.window;
        self.jobs.run_with(move |tell| {
            if let Some(f) = win::choose_folder(window, "Choose a folder with pictures") {
                tell.send(News::Folder(f));
            }
        });
    }

    pub fn open(&mut self, folder: PathBuf, shell: &mut Shell) {
        shell.settings.set("folder", folder.display());
        self.folder = Some(folder.clone());
        self.loading = true;
        self.jobs.run(move || match scan::files(&folder, &scan::is_picture) {
            Ok(found) => News::Found(found),
            Err(e) => News::Failed(format!("Can't open {}: {e}", folder.display())),
        });
    }

    fn photo(&self, file: scan::File) -> Photo {
        let name = file.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Photo { key: self.files.add(&file.path), file: file.into(), name }
    }

    fn show_empty(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let middle = Rect::from_center_size(shell.body.center(), vec2(380.0, 150.0));
        region(ctx, "empty", middle, |ui| {
            let (title, text) = match (self.loading, &self.folder) {
                (true, _) => ("Looking for pictures", "This takes a moment for a large folder."),
                (_, None) => ("No folder yet", "Choose a folder, or drop one here."),
                _ => ("No pictures here", "This folder has no PNG or JPEG files."),
            };
            ui.horizontal_centered(|ui| ui.heading(title));
            ui.horizontal_centered(|ui| ui.secondary(text));
            ui.space(10.0);
            ui.horizontal_centered(|ui| {
                if !self.loading && ui.prominent_button("Choose folder").clicked {
                    self.choose(shell);
                }
            });
        });
    }

    fn show_grid(&mut self, ctx: &mut Context, shell: &mut Shell) {
        let find = self.search.to_lowercase();
        let mut shown: Vec<&Photo> = self.photos.iter().filter(|p| p.name.to_lowercase().contains(&find)).collect();
        match self.view {
            0 => shown.sort_by_key(|p| std::cmp::Reverse(p.file.changed)),
            1 => shown.sort_by_key(|p| p.name.to_lowercase()),
            _ => shown.retain(|p| self.favorites.contains(&p.name)),
        }
        let style = CardStyle::pictures(170.0, SHAPE);
        self.grid.hidden = self.viewer.as_ref().map(Viewer::key);
        let mut heart = None;
        let e = self.grid.show(ctx, shell.page(), &style, &[Section::new(shown)], |ui, p, at, s| {
            draw_picture(ui, &self.pics, p.key, at, s.corner);
            // The heart shows on favorites, and faintly under the pointer.
            let on = ui.ctx.animate_bool(s.id.with("heart on"), self.favorites.contains(&p.name), Tuning::new(0.34, 0.55));
            let show = on.max(s.hover * 0.8);
            if show > 0.01 {
                let place = Rect::from_center_size(vec2(at.min.x + 18.0, at.max.y - 18.0), Vec2::splat(30.0));
                let id = s.id.with("heart");
                if ui.interact(id, place, Sense::Click).clicked {
                    heart = Some(p.name.clone());
                }
                if let Some(a) = ui.access(id, Role::Button, place) {
                    a.label(format!("Favorite {}", p.name));
                }
                let color = Color::WHITE.lerp(Color::PINK, on.clamp(0.0, 1.0));
                let mut q = ui.painter();
                q.shadow(place.shrink(8.0), Corner::Capsule, 8.0, Color::black(0.4 * show.min(1.0)));
                q.icon(place.center(), 17.0 * (0.8 + 0.2 * on), Icon::Heart, color.fade(show.min(1.0)));
            }
        });
        if let Some(name) = heart {
            if !self.favorites.remove(&name) {
                self.favorites.insert(name);
            }
            save(&shell.folder.join("favorites.json"), &self.favorites);
        }
        if e.zoomed {
            shell.settings.set("zoom", self.grid.zoom);
        }
        if let Some(key) = e.opened {
            self.viewer = Some(Viewer::new(self.grid.order(), key, self.grid.place(key), shell));
        }
    }

    /// A bar that comes when something is selected.
    fn show_selection(&mut self, ctx: &mut Context, shell: &mut Shell, calm: bool) {
        let picked = self.grid.picked();
        let (mut clear, mut compare, mut find) = (false, false, false);
        shell.bar(ctx, "selection", Place::BottomCenter, calm && !picked.is_empty(), |ui| {
            // While it goes away nothing is selected any more.
            ui.strong(&format!("{} selected", picked.len()));
            if picked.len() == 2 {
                compare = small_button(ui, Id::new("compare"), "Compare", true).clicked;
            }
            if picked.len() == 1 {
                find = small_button(ui, Id::new("in folder"), "Show in folder", false).clicked;
            }
            clear = small_button(ui, Id::new("clear"), "Clear", false).clicked;
        });
        if compare && let [a, b] = picked[..] {
            self.compare = Some(Compare::new([a, b], [self.grid.place(a), self.grid.place(b)], shell));
        }
        if find && let Some(path) = picked.first().and_then(|k| self.files.path(*k)) {
            win::show_file(&path);
        }
        if clear || shell.key(ctx, Key::Escape) && calm {
            self.grid.selected.clear();
        }
        if calm && shell.ctrl(ctx, 'a') {
            self.grid.select_all();
        }
    }

    fn show_large(&mut self, ctx: &mut Context, shell: &mut Shell) {
        if let Some(mut c) = self.compare.take() {
            let home = c.keys.map(|k| self.grid.place(k));
            if c.show(ctx, shell, &self.pics, home) {
                self.compare = Some(c);
            }
        }
        let Some(mut v) = self.viewer.take() else { return };
        let home = self.grid.place(v.key());
        let there = v.show(ctx, shell, &self.pics, home, 300.0, |ui, key| {
            let Some(p) = self.photos.iter().find(|p| p.key == key) else { return };
            ui.subheading(&p.name);
            ui.caption(&format!("{} KB", p.file.size / 1000));
            ui.space(8.0);
            if small_button(ui, Id::new("show file"), "Show in folder", false).clicked {
                win::show_file(&p.file.path);
            }
        });
        if there {
            self.viewer = Some(v);
        }
    }
}

/// A picture that fills its card and fades in when it arrives.
fn draw_picture(ui: &mut Ui, pics: &Pics, key: u64, at: Rect, corner: f32) {
    let empty = ui.surface.fill_color();
    let now = ui.ctx.time;
    let pic = pics.small(key);
    let clear = pic.map_or(0.0, |p| p.clear(now));
    if clear < 1.0 {
        ui.painter().fill(at, corner, empty.fade(1.0 - clear));
    }
    if let Some(p) = pic {
        ui.painter().image(at, corner, p.image, cover(p.aspect, at), Color::WHITE.fade(clear));
        if clear < 1.0 {
            ui.ctx.request_repaint();
        }
    }
}
