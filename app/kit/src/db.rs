//! SQLite for apps with a lot of data. One thread owns the database and
//! everyone else hands it work, so the window never waits for the disk.

use std::path::Path;
use std::sync::mpsc::{Sender, channel};

pub use rusqlite;
use rusqlite::Connection;

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// ```no_run
/// # use glass_kit::db::{Db, rusqlite::params};
/// let db = Db::open("notes.db".as_ref(), 1, "CREATE TABLE notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)").unwrap();
/// // Does not wait, for changes made in the window:
/// db.later(|c| c.execute("INSERT INTO notes (text) VALUES (?)", params!["Hi"]).map(drop));
/// // Waits for the answer, so only in `new` or in a job:
/// let count: i64 = db.ask(|c| c.query_row("SELECT count(*) FROM notes", [], |r| r.get(0))).unwrap();
/// ```
#[derive(Clone)]
pub struct Db {
    tx: Sender<Job>,
}

impl Db {
    /// Opens `file`. A new database gets `schema`. One that another `version`
    /// of the app made is moved aside, not changed.
    pub fn open(file: &Path, version: i64, schema: &str) -> Result<Self, String> {
        let text = |e: rusqlite::Error| format!("Can't open the database: {e}");
        let start = || -> rusqlite::Result<(Connection, i64)> {
            let c = Connection::open(file)?;
            c.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;
            let found = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            Ok((c, found))
        };
        let (mut c, mut found) = start().map_err(text)?;
        if found != 0 && found != version {
            drop(c);
            let aside = file.with_extension(format!("version-{found}.db"));
            std::fs::rename(file, aside).map_err(|e| format!("Can't move the old database: {e}"))?;
            (c, found) = start().map_err(text)?;
        }
        if found == 0 {
            let all = format!("BEGIN; {schema}; PRAGMA user_version = {version}; COMMIT;");
            c.execute_batch(&all).map_err(text)?;
        }
        let (tx, rx) = channel::<Job>();
        let _ = std::thread::Builder::new().name("database".into()).spawn(move || {
            for job in rx {
                job(&mut c);
            }
        });
        Ok(Self { tx })
    }

    /// Runs `f` and waits for its result.
    pub fn ask<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, String> {
        let (tx, rx) = channel();
        let _ = self.tx.send(Box::new(move |c| drop(tx.send(f(c)))));
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())
    }

    /// Runs `f` some time soon, after everything that was asked before.
    pub fn later(&self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<()> + Send + 'static) {
        let _ = self.tx.send(Box::new(move |c| {
            if let Err(e) = f(c) {
                eprintln!("database: {e}");
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_data_and_moves_other_versions_aside() {
        let dir = std::env::temp_dir().join(format!("glass-kit-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.db");
        let open = |v| Db::open(&file, v, "CREATE TABLE t (n INTEGER)").unwrap();
        let count = |d: &Db| d.ask(|c| c.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0))).unwrap();
        let d = open(1);
        d.later(|c| c.execute("INSERT INTO t VALUES (1)", []).map(drop));
        assert_eq!(count(&d), 1);
        drop(d);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let d = open(1);
        assert_eq!(count(&d), 1);
        drop(d);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(count(&open(2)), 0);
        assert!(dir.join("a.version-1.db").exists());
    }
}
