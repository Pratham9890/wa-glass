//! [`Settings`] in a small text file, one `name=value` per line, for choices.
//! [`load`] and [`save`] keep whole lists as JSON, which is fine up to about
//! 10,000 entries. Use the feature `sqlite` for more.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Serialize, de::DeserializeOwned};

/// ```no_run
/// # let mut settings = glass_kit::store::Settings::open("x".as_ref());
/// settings.set("volume", 0.5);
/// let volume: f32 = settings.read("volume").unwrap_or(1.0);
/// ```
pub struct Settings {
    file: PathBuf,
    values: BTreeMap<String, String>,
}

impl Settings {
    /// Reads `settings.txt` in `folder`, which is made if it is not there.
    pub fn open(folder: &Path) -> Self {
        let _ = std::fs::create_dir_all(folder);
        let file = folder.join("settings.txt");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let line = |l: &str| l.split_once('=').map(|(k, v)| (plain(k), plain(v)));
        Self { file, values: text.lines().filter_map(line).collect() }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    /// The value as a number, `bool` or anything else that can be parsed.
    pub fn read<T: std::str::FromStr>(&self, name: &str) -> Option<T> {
        self.get(name)?.parse().ok()
    }

    /// Changes a value and saves at once.
    pub fn set(&mut self, name: &str, value: impl ToString) {
        let value = value.to_string();
        if self.get(name) != Some(&value) {
            self.values.insert(name.into(), value);
            self.save();
        }
    }

    pub fn remove(&mut self, name: &str) {
        if self.values.remove(name).is_some() {
            self.save();
        }
    }

    /// The names and values whose name starts with `start`.
    pub fn all<'a>(&'a self, start: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.values.iter().filter(move |v| v.0.starts_with(start)).map(|v| (v.0.as_str(), v.1.as_str()))
    }

    fn save(&self) {
        let text: String = self.values.iter().map(|(k, v)| format!("{}={}\n", safe(k, true), safe(v, false))).collect();
        write(&self.file, text.as_bytes());
    }
}

/// Reads what [`save`] wrote. `None` if there is nothing yet. A file that can't
/// be read is kept beside it as `.broken`, so it is not written over.
pub fn load<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let text = std::fs::read(file).ok()?;
    let data = serde_json::from_slice(&text).ok();
    if data.is_none() {
        let _ = std::fs::rename(file, file.with_extension("broken"));
    }
    data
}

/// Saves anything with `#[derive(Serialize, Deserialize)]` as JSON. New fields
/// need `#[serde(default)]` so that older files can still be read.
pub fn save<T: Serialize + ?Sized>(file: &Path, data: &T) -> bool {
    serde_json::to_vec_pretty(data).is_ok_and(|text| write(file, &text))
}

/// Writes a file so that it is never half written, not even when the
/// computer loses power.
pub fn write(file: &Path, data: &[u8]) -> bool {
    let new = file.with_extension("new");
    std::fs::write(&new, data).and_then(|()| std::fs::rename(&new, file)).is_ok()
}

fn safe(t: &str, name: bool) -> String {
    let t = t.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r");
    if name { t.replace('=', "\\e") } else { t }
}

fn plain(t: &str) -> String {
    let mut out = String::new();
    let mut chars = t.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('e') => out.push('='),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_any_text() {
        let dir = std::env::temp_dir().join(format!("glass-kit-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Settings::open(&dir);
        s.set("a=b", "x=1\ny\\n\r\n");
        s.set("n", 0.25);
        s.set("on", true);
        let s = Settings::open(&dir);
        assert_eq!(s.get("a=b"), Some("x=1\ny\\n\r\n"));
        assert_eq!((s.read("n"), s.read("on")), (Some(0.25f32), Some(true)));
        assert_eq!(s.all("a").count(), 1);

        let file = dir.join("list.json");
        assert_eq!(load::<Vec<String>>(&file), None);
        assert!(save(&file, &["one", "two"]));
        assert_eq!(load::<Vec<String>>(&file).unwrap(), ["one", "two"]);
        assert_eq!(load::<u32>(&file), None);
        assert!(dir.join("list.broken").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
