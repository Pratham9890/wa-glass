//! SQLite for apps with a lot of data. One thread owns the database and
//! everyone else hands it work, so the window never waits for the disk.

use std::path::Path;
use std::sync::mpsc::{Sender, channel};

pub use rusqlite;
use rusqlite::{Connection, Transaction};

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

type Change = fn(&Transaction) -> rusqlite::Result<()>;

/// Brings a database from the version before to this one, and back for somebody
/// who wants the older app again. All of it is undone if it fails.
pub struct Step {
    pub to: i64,
    pub up: Change,
    pub down: Change,
}

/// ```no_run
/// # use glass_kit::db::{Db, rusqlite::params};
/// let db = Db::open("notes.db".as_ref(), 1, "CREATE TABLE notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)", &[]).unwrap();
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
    /// Opens `file`. A new database gets `schema`. An older one goes through
    /// every one of the `steps` it has not seen, however many versions of the
    /// app were left out. One of a newer app is never touched.
    pub fn open(file: &Path, version: i64, schema: &str, steps: &[Step]) -> Result<Self, String> {
        let text = |e: rusqlite::Error| format!("Can't open the database: {e}");
        let start = || -> rusqlite::Result<(Connection, i64)> {
            let c = Connection::open(file)?;
            c.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;
            let found = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            Ok((c, found))
        };
        let (mut c, found) = start().map_err(text)?;
        if found > version {
            return Err("This data was saved by a newer version of the app. Update the app to open it.".into());
        }
        if found != 0 && found < version {
            let all = c.transaction().map_err(text)?;
            for next in found + 1..=version {
                let step = steps.iter().find(|s| s.to == next).ok_or(format!("The database can't be brought to version {next}"))?;
                (step.up)(&all).map_err(|e| format!("The database can't be brought to version {next}: {e}"))?;
            }
            all.pragma_update(None, "user_version", version).map_err(text)?;
            all.commit().map_err(text)?;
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

    /// Makes `file` one of an older `version` again, for the older app. Nobody
    /// may have it open.
    pub fn take_back(file: &Path, version: i64, steps: &[Step]) -> Result<(), String> {
        let text = |e: rusqlite::Error| format!("The database can't be taken back: {e}");
        let mut c = Connection::open(file).map_err(text)?;
        let found: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(text)?;
        if found <= version {
            return Ok(());
        }
        let all = c.transaction().map_err(text)?;
        for from in (version + 1..=found).rev() {
            let step = steps.iter().find(|s| s.to == from).ok_or(format!("The database can't be taken back from version {from}"))?;
            (step.down)(&all).map_err(text)?;
        }
        all.pragma_update(None, "user_version", version).map_err(text)?;
        all.commit().map_err(text)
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
    fn keeps_data_through_every_version() {
        let dir = std::env::temp_dir().join(format!("glass-kit-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.db");
        const STEPS: &[Step] = &[
            Step { to: 2, up: |t| t.execute_batch("ALTER TABLE t ADD COLUMN word TEXT NOT NULL DEFAULT 'old'"), down: |t| t.execute_batch("ALTER TABLE t DROP COLUMN word") },
            Step { to: 3, up: |t| t.execute_batch("UPDATE t SET word = word || ' and new'"), down: |t| t.execute_batch("UPDATE t SET word = replace(word, ' and new', '')") },
            Step { to: 4, up: |t| t.execute_batch("UPDATE t SET word = 'lost'; not a word of SQL"), down: |_| Ok(()) },
        ];
        let try_open = |v| Db::open(&file, v, "CREATE TABLE t (n INTEGER)", STEPS);
        let open = |v| try_open(v).unwrap();
        let nap = || std::thread::sleep(std::time::Duration::from_millis(200));
        let count = |d: &Db| d.ask(|c| c.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0))).unwrap();
        let d = open(1);
        d.later(|c| c.execute("INSERT INTO t VALUES (1)", []).map(drop));
        assert_eq!(count(&d), 1);
        drop(d);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let d = open(1);
        assert_eq!(count(&d), 1);
        drop(d);
        nap();
        // Two versions at once, in order.
        let word = |d: &Db| d.ask(|c| c.query_row("SELECT word FROM t", [], |r| r.get::<_, String>(0))).unwrap();
        let d = open(3);
        assert_eq!((count(&d), word(&d)), (1, "old and new".to_string()));
        drop(d);
        nap();
        // A step that breaks changes nothing, and neither does one that is missing or an older app.
        for v in [4, 5, 2] {
            assert!(try_open(v).is_err());
            nap();
        }
        let d = open(3);
        assert_eq!((count(&d), word(&d)), (1, "old and new".to_string()));
        assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|e| e == "db")).count(), 1);
        // And back for an older app, by one version and then to the first.
        drop(d);
        nap();
        Db::take_back(&file, 2, STEPS).unwrap();
        let d = open(2);
        assert_eq!((count(&d), word(&d)), (1, "old".to_string()));
        drop(d);
        nap();
        Db::take_back(&file, 1, STEPS).unwrap();
        assert_eq!(count(&open(1)), 1);
    }
}
