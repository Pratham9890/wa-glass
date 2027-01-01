//! The messages of one account on this PC: chats, messages, people, drafts.
//! Every account has a file of its own. No name of the library of the
//! connection appears here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glass_kit::db::{Db, Step, rusqlite};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, named_params, params, params_from_iter};

use crate::model::*;

/// A new column only needs a line in `ADDED_COLUMNS`. For everything else raise
/// this by one, write the way there into `STEPS`, and make the same change in
/// `SCHEMA`, which new files begin with. People come from any older
/// version at once, so a step that was released is never changed or removed.
/// An update tries this on the real files before it counts, see `update.rs`.
/// The way down is for people who go back to an older version of the app.
pub const VERSION: i64 = 1;
const STEPS: &[Step] = &[];

/// The numbers of `Kind` and `Status` never follow the order of the enums.
const SCHEMA: &str = "
CREATE TABLE chats (
    id TEXT PRIMARY KEY NOT NULL,
    is_group INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL DEFAULT '',
    unread INTEGER NOT NULL DEFAULT 0,
    draft TEXT NOT NULL DEFAULT '',
    last INTEGER NOT NULL DEFAULT 0,
    members INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    complete INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE messages (
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    sender TEXT NOT NULL DEFAULT '',
    own INTEGER NOT NULL DEFAULT 0,
    time INTEGER NOT NULL DEFAULT 0,
    kind INTEGER NOT NULL DEFAULT 0,
    text TEXT NOT NULL DEFAULT '',
    detail TEXT NOT NULL DEFAULT '',
    quote_id TEXT NOT NULL DEFAULT '',
    quote_sender TEXT NOT NULL DEFAULT '',
    quote_text TEXT NOT NULL DEFAULT '',
    forwarded INTEGER NOT NULL DEFAULT 0,
    status INTEGER NOT NULL DEFAULT 0,
    raw BLOB,
    PRIMARY KEY (chat, id)
);
CREATE INDEX messages_by_time ON messages (chat, time, id);
CREATE TABLE people (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    push TEXT NOT NULL DEFAULT '',
    phone TEXT NOT NULL DEFAULT '',
    face TEXT
);
CREATE TABLE receipts (
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    who TEXT NOT NULL,
    status INTEGER NOT NULL,
    PRIMARY KEY (chat, id, who)
) WITHOUT ROWID;
";

/// What version 1 did not have. A file that is opened gets what it misses,
/// so nobody loses what is in it already.
const ADDED_COLUMNS: &[(&str, &str, &str)] = &[
    ("chats", "pinned", "INTEGER NOT NULL DEFAULT 0"),
    ("chats", "muted", "INTEGER NOT NULL DEFAULT 0"),
    ("chats", "marked", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "edited", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "starred", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "mime", "TEXT NOT NULL DEFAULT ''"),
    ("messages", "size", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "width", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "height", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "preview", "BLOB NOT NULL DEFAULT x''"),
    ("messages", "file", "TEXT NOT NULL DEFAULT ''"),
    ("chats", "favorite", "INTEGER NOT NULL DEFAULT 0"),
    ("chats", "timer", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "mentions", "TEXT NOT NULL DEFAULT ''"),
    ("messages", "pinned", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "expires", "INTEGER NOT NULL DEFAULT 0"),
    // NULL: from before this app looked for it.
    ("messages", "more", "TEXT"),
    ("messages", "heard", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "due", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "due_key", "TEXT NOT NULL DEFAULT ''"),
    ("chats", "locked", "INTEGER NOT NULL DEFAULT 0"),
    ("chats", "paint", "INTEGER NOT NULL DEFAULT 0"),
    ("chats", "wall", "TEXT NOT NULL DEFAULT ''"),
    ("receipts", "got", "INTEGER NOT NULL DEFAULT 0"),
    ("receipts", "seen", "INTEGER NOT NULL DEFAULT 0"),
];

const REACTIONS_TABLE: &str = "
CREATE TABLE IF NOT EXISTS reactions (
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    who TEXT NOT NULL,
    emoji TEXT NOT NULL DEFAULT '',
    time INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, id, who)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS votes (
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    who TEXT NOT NULL,
    picks TEXT NOT NULL DEFAULT '',
    time INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chat, id, who)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sealed (
    key TEXT PRIMARY KEY NOT NULL,
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    sender TEXT NOT NULL,
    own INTEGER NOT NULL,
    time INTEGER NOT NULL,
    raw BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS marks (
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    PRIMARY KEY (kind, id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS calls (
    id TEXT PRIMARY KEY NOT NULL,
    who TEXT NOT NULL,
    own INTEGER NOT NULL,
    video INTEGER NOT NULL,
    is_group INTEGER NOT NULL,
    time INTEGER NOT NULL,
    long INTEGER NOT NULL,
    ended INTEGER NOT NULL
) WITHOUT ROWID;
";

const CHAT_COLUMNS: &str =
    "id, is_group, name, unread, draft, last, members, archived, complete, pinned, muted, marked, favorite, timer, locked, paint, wall";

const MESSAGE_COLUMNS: &str = "id, chat, sender, own, time, kind, text, detail, quote_id, quote_sender, \
     quote_text, forwarded, status, edited, starred, mime, size, width, height, preview, file, mentions, pinned, expires, more, heard, due";

/// Where `raw` is, after the columns of `MESSAGE_COLUMNS`.
const RAW_AT: usize = 27;

/// A new message, or nothing when it is there already. What it says about
/// reactions is not read here.
const INSERT_MESSAGE: &str = "
INSERT INTO messages (chat, id, sender, own, time, kind, text, detail, quote_id, quote_sender, quote_text, forwarded, status, raw, edited, starred, mime, size, width, height, preview, file, mentions, expires, more, heard, due)
VALUES (:chat, :id, :sender, :own, :time, :kind, :text, :detail, :quote_id, :quote_sender, :quote_text, :forwarded, :status, :raw, :edited, :starred, :mime, :size, :width, :height, :preview, :file, :mentions, :expires, :more, :heard, :due)
ON CONFLICT (chat, id) DO NOTHING
";

/// Text, kind, detail, quote, raw and media only when they are given, the
/// status only upwards, and from `Waiting` to `Failed`. `edited` only goes
/// up, `starred` and a file that is here are never touched.
const UPDATE_MESSAGE: &str = "
UPDATE messages SET
    text = CASE WHEN :text <> '' THEN :text ELSE text END,
    mentions = CASE WHEN :text <> '' THEN :mentions ELSE mentions END,
    expires = CASE WHEN expires = 0 THEN :expires ELSE expires END,
    more = CASE WHEN :more <> '' THEN :more ELSE more END,
    heard = CASE WHEN :heard <> 0 THEN 1 ELSE heard END,
    kind = CASE WHEN :kind <> :plain OR length(:raw) > 0 THEN :kind ELSE kind END,
    detail = CASE WHEN :detail <> '' THEN :detail ELSE detail END,
    quote_id = CASE WHEN :quote_id <> '' THEN :quote_id ELSE quote_id END,
    quote_sender = CASE WHEN :quote_id <> '' THEN :quote_sender ELSE quote_sender END,
    quote_text = CASE WHEN :quote_id <> '' THEN :quote_text ELSE quote_text END,
    raw = CASE WHEN length(:raw) > 0 THEN :raw ELSE raw END,
    mime = CASE WHEN :mime <> '' THEN :mime ELSE mime END,
    size = CASE WHEN :size > 0 THEN :size ELSE size END,
    width = CASE WHEN :width > 0 THEN :width ELSE width END,
    height = CASE WHEN :height > 0 THEN :height ELSE height END,
    preview = CASE WHEN length(:preview) > 0 THEN :preview ELSE preview END,
    file = CASE WHEN :file <> '' THEN :file ELSE file END,
    edited = CASE WHEN :edited <> 0 THEN 1 ELSE edited END,
    status = CASE
        WHEN :status > status THEN :status
        WHEN status = :waiting AND :status = :failed THEN :status
        ELSE status
    END
WHERE chat = :chat AND id = :id
";

const ADD_UNREAD: &str = "INSERT INTO chats (id, unread, is_group) VALUES (?1, ?2, ?1 LIKE '%@g.us') ON CONFLICT (id) DO UPDATE SET unread = unread + excluded.unread";

/// Makes looking for something quick. None of this is needed to read the
/// messages, so an older app does not mind it, and keeps it right by the way.
///
/// `words` knows in which rows three letters stand side by side. It does not
/// keep the text, nor where in it they are.
const QUICK: &str = "
CREATE INDEX IF NOT EXISTS messages_by_end ON messages (expires) WHERE expires > 0;
CREATE VIRTUAL TABLE IF NOT EXISTS words USING fts5(text, detail, content='', contentless_delete=1, detail=none, tokenize='trigram');
CREATE TRIGGER IF NOT EXISTS words_new AFTER INSERT ON messages BEGIN
    DELETE FROM words WHERE rowid = new.rowid;
    INSERT INTO words (rowid, text, detail) VALUES (new.rowid, new.text, new.detail);
END;
CREATE TRIGGER IF NOT EXISTS words_gone AFTER DELETE ON messages BEGIN
    DELETE FROM words WHERE rowid = old.rowid;
END;
CREATE TRIGGER IF NOT EXISTS words_changed AFTER UPDATE OF text, detail ON messages WHEN old.text <> new.text OR old.detail <> new.detail BEGIN
    DELETE FROM words WHERE rowid = new.rowid;
    INSERT INTO words (rowid, text, detail) VALUES (new.rowid, new.text, new.detail);
END;
";
/// So many old messages get into `words` at a time. Others wait that long.
const WORDS_AT_ONCE: usize = 2000;

/// A person, and the fields that are given.
const CHANGE_PERSON: &str = "
INSERT INTO people (id, name, push, phone, face)
VALUES (:id, coalesce(:name, ''), coalesce(:push, ''), coalesce(:phone, ''), :face)
ON CONFLICT (id) DO UPDATE SET
    name = coalesce(:name, name),
    push = coalesce(:push, push),
    phone = coalesce(:phone, phone),
    face = coalesce(:face, face)
";

/// Fills the empty fields of a person and leaves the others as they are.
const FILL_PERSON: &str = "
INSERT INTO people (id, name, push, phone, face)
VALUES (:id, coalesce(:name, ''), coalesce(:push, ''), coalesce(:phone, ''), :face)
ON CONFLICT (id) DO UPDATE SET
    name = CASE WHEN name = '' THEN excluded.name ELSE name END,
    push = CASE WHEN push = '' THEN excluded.push ELSE push END,
    phone = CASE WHEN phone = '' THEN excluded.phone ELSE phone END,
    face = CASE WHEN face IS NULL OR face = '' THEN excluded.face ELSE face END
";

#[derive(Clone)]
pub struct Store {
    db: Db,
    /// The number of the latest search. An older one gives up, so typing
    /// quickly does not leave a row of them for the others to wait behind.
    sought: Arc<AtomicU64>,
}

/// Changes to a chat. What is `None` stays as it is.
#[derive(Clone, Default, Debug)]
pub struct ChatChange {
    pub name: Option<String>,
    pub unread: Option<u32>,
    /// Only counts if it is later than what is there.
    pub last: Option<i64>,
    pub members: Option<u32>,
    pub archived: Option<bool>,
    pub complete: Option<bool>,
    pub pinned: Option<bool>,
    /// Until when, as in [`ChatRow::muted`].
    pub muted: Option<i64>,
    pub marked: Option<bool>,
    pub timer: Option<u32>,
    pub locked: Option<bool>,
    pub paint: Option<u8>,
    pub wall: Option<String>,
}

/// Changes to a person. What is `None` stays as it is.
#[derive(Clone, Default, Debug)]
pub struct PersonChange {
    pub id: PersonId,
    pub name: Option<String>,
    pub push: Option<String>,
    pub phone: Option<String>,
    pub face: Option<std::path::PathBuf>,
}

impl Store {
    /// For an older version of the app, which knows the tables as `version`.
    pub fn take_back(folder: &Path, version: i64) -> Result<(), String> {
        let file = folder.join("messages.db");
        if file.exists() { Db::take_back(&file, version, STEPS) } else { Ok(()) }
    }

    /// Opens or makes `messages.db` in the folder of an account.
    pub fn open(folder: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(folder).map_err(|e| format!("Can't make the folder of the account: {e}"))?;
        let db = Db::open(&folder.join("messages.db"), VERSION, SCHEMA, STEPS)?;
        // A file of an older app has the rows but not every column, and gets
        // what it misses here. Doing it twice changes nothing.
        db.ask(bring_up_to_date)?;
        // WhatsApp hears that a message arrived once it is here, so it has to
        // be on the disk for sure.
        db.ask(|c| c.execute_batch("PRAGMA synchronous = FULL"))?;
        learn_words(&db);
        Ok(Self { db, sought: Arc::default() })
    }

    /// The files of an account are written down with their whole path. When the
    /// folder of a portable app was moved, or came from an installed one, they
    /// are looked for in `folder`, where the account is now. Call it before
    /// anything reads or deletes files.
    pub fn settle(&self, folder: &Path) -> Result<(), String> {
        // Where the account was the last time.
        let note = folder.join("place.txt");
        let now = folder.to_string_lossy().into_owned();
        if std::fs::read_to_string(&note).is_ok_and(|t| t == now) {
            return Ok(());
        }
        let key = folder.file_name().ok_or("The account is in no folder")?.to_string_lossy();
        let mark = format!("\\accounts\\{}\\", key.to_ascii_lowercase());
        let new = format!("{now}\\");
        self.db
            .ask(move |c| {
                let tx = c.transaction()?;
                for (table, column) in [("messages", "file"), ("people", "face"), ("chats", "wall")] {
                    let at = format!("instr(replace(lower({column}), '/', '\\'), ?1)");
                    let sql = format!("UPDATE {table} SET {column} = ?2 || substr({column}, {at} + length(?1)) WHERE {at} > 0 AND substr({column}, 1, length(?2)) <> ?2");
                    tx.execute(&sql, params![mark, new])?;
                }
                tx.commit()
            })
            .map_err(|e| format!("The files of this account can't be found again: {e}"))?;
        // Without the note this is only done once more.
        let _ = std::fs::write(note, now);
        Ok(())
    }

    // ----- waits for the answer: never call these in `frame` -----

    /// All chats, the one that was used last first.
    pub fn chats(&self) -> Result<Vec<ChatRow>, String> {
        self.db.ask(|c| {
            let sql = format!("SELECT {CHAT_COLUMNS} FROM chats WHERE id <> '{STATUS}' ORDER BY last DESC, id ASC");
            let mut q = c.prepare(&sql)?;
            let rows = q.query_map([], chat_from)?;
            rows.collect()
        })
    }
    pub fn chat(&self, id: &str) -> Result<Option<ChatRow>, String> {
        let id = id.to_string();
        self.db.ask(move |c| {
            let sql = format!("SELECT {CHAT_COLUMNS} FROM chats WHERE id = ?1");
            c.query_row(&sql, params![id], chat_from).optional()
        })
    }
    pub fn people(&self) -> Result<Vec<Person>, String> {
        self.db.ask(|c| {
            let mut q = c.prepare("SELECT id, name, push, phone, face FROM people ORDER BY name ASC, id ASC")?;
            let rows = q.query_map([], person_from)?;
            rows.collect()
        })
    }
    pub fn person(&self, id: &str) -> Result<Option<Person>, String> {
        let id = id.to_string();
        self.db.ask(move |c| {
            c.query_row("SELECT id, name, push, phone, face FROM people WHERE id = ?1", params![id], person_from)
                .optional()
        })
    }
    /// The newest `count` messages of a chat that are older than `before`
    /// (time and id of a message), oldest first. `raw` stays empty.
    pub fn messages(&self, chat: &str, before: Option<(i64, String)>, count: usize) -> Result<Vec<Message>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let mut out = Vec::new();
            let mut read = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> rusqlite::Result<()> {
                let mut q = c.prepare_cached(sql)?;
                let mut rows = q.query(args)?;
                while let Some(row) = rows.next()? {
                    out.push(message_from(row)?);
                }
                Ok(())
            };
            match &before {
                Some((time, id)) => {
                    let sql = format!(
                        "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 AND (time < ?2 OR (time = ?2 AND id < ?3)) \
                         ORDER BY time DESC, id DESC LIMIT ?4"
                    );
                    read(&sql, &[&chat, time, id, &(count as i64)])?;
                }
                None => {
                    let sql =
                        format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 ORDER BY time DESC, id DESC LIMIT ?2");
                    read(&sql, &[&chat, &(count as i64)])?;
                }
            }
            out.reverse();
            fill_reactions(c, &mut out)?;
            Ok(out)
        })
    }
    /// One message with its `raw`.
    pub fn message(&self, chat: &str, id: &str) -> Result<Option<Message>, String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            let sql = format!("SELECT {MESSAGE_COLUMNS}, raw FROM messages WHERE chat = ?1 AND id = ?2");
            let some = c
                .query_row(&sql, params![chat, id], |row| {
                    let mut m = message_from(row)?;
                    m.raw = row.get::<_, Option<Vec<u8>>>(RAW_AT)?.unwrap_or_default();
                    Ok(m)
                })
                .optional()?;
            let mut page: Vec<Message> = some.into_iter().collect();
            fill_reactions(c, &mut page)?;
            Ok(page.pop())
        })
    }
    /// The oldest message of a chat, to ask the phone for older ones.
    pub fn oldest(&self, chat: &str) -> Result<Option<Message>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let sql = format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 ORDER BY time ASC, id ASC LIMIT 1"
            );
            let some = c.query_row(&sql, params![chat], message_from).optional()?;
            let mut page: Vec<Message> = some.into_iter().collect();
            fill_reactions(c, &mut page)?;
            Ok(page.pop())
        })
    }
    /// The newest messages of others that make the unread count: ids with
    /// their senders, `count` at most.
    pub fn newest_of_others(&self, chat: &str, count: usize) -> Result<Vec<(String, PersonId)>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let mut q = c.prepare_cached(
                "SELECT id, sender FROM messages WHERE chat = ?1 AND own = 0 AND sender <> '' \
                 ORDER BY time DESC, id DESC LIMIT ?2",
            )?;
            let rows = q.query_map(params![chat, count as i64], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect()
        })
    }
    /// Who wrote last in a group, without yourself, each once, `count` at most.
    pub fn recent_senders(&self, chat: &str, count: usize) -> Result<Vec<PersonId>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| senders(c, &chat, count))
    }
    /// The same for many groups at once.
    pub fn recent_senders_of(&self, groups: Vec<PersonId>, count: usize) -> Result<Vec<(PersonId, Vec<PersonId>)>, String> {
        self.db.ask(move |c| groups.into_iter().map(|g| senders(c, &g, count).map(|who| (g, who))).collect())
    }
    /// Your own messages that never reached the server, the oldest first.
    pub fn waiting(&self) -> Result<Vec<Message>, String> {
        self.db.ask(|c| {
            let sql = format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE own = 1 AND status = ?1 ORDER BY time, id"
            );
            let mut q = c.prepare(&sql)?;
            let mut rows = q.query(params![status_number(Status::Waiting)])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                out.push(message_from(row)?);
            }
            drop(rows);
            fill_reactions(c, &mut out)?;
            Ok(out)
        })
    }
    /// The messages that say `text`, newest first, without the deleted ones.
    /// Big and small letters are the same, also for an umlaut or Cyrillic,
    /// which the database alone can't do; so the rows are sifted here. When a
    /// newer search is asked for meanwhile, this one ends with what it has.
    pub fn search(&self, text: &str, chat: Option<&str>, count: usize) -> Result<Vec<Message>, String> {
        let needle = text.trim().to_lowercase();
        if needle.is_empty() || count == 0 {
            return Ok(Vec::new());
        }
        let only = chat.map(str::to_string);
        let sought = self.sought.clone();
        let number = sought.fetch_add(1, Ordering::Relaxed) + 1;
        self.db.ask(move |c| {
            let says = |row: &Row| -> rusqlite::Result<bool> {
                // The two columns that can say it, before the whole message
                // is taken apart.
                let (said, detail): (String, String) = (row.get(6)?, row.get(7)?);
                Ok(said.to_lowercase().contains(&needle) || detail.to_lowercase().contains(&needle))
            };
            let mut out = Vec::new();
            if let Some(ask) = letters(&needle).filter(|_| words_from(c).is_ok_and(|w| w.is_none())) {
                // Only where they are first: whole messages would take long to sort.
                let rows: Vec<i64> = {
                    let mut q = c.prepare_cached(&format!(
                        "SELECT m.rowid FROM words CROSS JOIN messages m ON m.rowid = words.rowid WHERE words MATCH ?1 AND m.kind <> ?2 \
                         AND CASE WHEN ?3 IS NULL THEN m.chat <> '{STATUS}' ELSE m.chat = ?3 END ORDER BY m.time DESC, m.id DESC"
                    ))?;
                    let rows = q.query_map(params![ask, kind_number(Kind::Deleted), only], |r| r.get(0))?;
                    rows.collect::<rusqlite::Result<_>>()?
                };
                let mut q = c.prepare_cached(&format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE rowid = ?1"))?;
                for id in rows {
                    if out.len() >= count || sought.load(Ordering::Relaxed) != number {
                        break;
                    }
                    let found = q.query_row(params![id], |row| Ok(if says(row)? { Some(message_from(row)?) } else { None })).optional()?;
                    out.extend(found.flatten());
                }
                drop(q);
                fill_reactions(c, &mut out)?;
                return Ok(out);
            }
            let mut read = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> rusqlite::Result<()> {
                let mut q = c.prepare_cached(sql)?;
                let mut rows = q.query(args)?;
                while sought.load(Ordering::Relaxed) == number
                    && let Some(row) = rows.next()?
                {
                    if !says(row)? {
                        continue;
                    }
                    out.push(message_from(row)?);
                    if out.len() >= count {
                        break;
                    }
                }
                Ok(())
            };
            match &only {
                Some(chat) => {
                    let sql = format!(
                        "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 AND kind <> ?2 \
                         ORDER BY time DESC, id DESC"
                    );
                    read(&sql, &[chat, &kind_number(Kind::Deleted)])?;
                }
                None => {
                    let sql = format!(
                        "SELECT {MESSAGE_COLUMNS} FROM messages WHERE kind <> ?1 AND chat <> '{STATUS}' ORDER BY time DESC, id DESC"
                    );
                    read(&sql, &[&kind_number(Kind::Deleted)])?;
                }
            }
            drop(read);
            fill_reactions(c, &mut out)?;
            Ok(out)
        })
    }
    /// The messages you kept, newest first.
    pub fn starred(&self, count: usize) -> Result<Vec<Message>, String> {
        self.db.ask(move |c| {
            let sql = format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE starred <> 0 ORDER BY time DESC, id DESC LIMIT ?1"
            );
            let mut q = c.prepare_cached(&sql)?;
            let rows = q.query_map(params![count as i64], message_from)?;
            let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
            fill_reactions(c, &mut out)?;
            Ok(out)
        })
    }
    /// Photos, videos and files of a chat, newest first.
    pub fn files(&self, chat: &str, count: usize) -> Result<Vec<Message>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let sql = format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 AND kind IN (?2, ?3, ?4) \
                 ORDER BY time DESC, id DESC LIMIT ?5"
            );
            let mut q = c.prepare_cached(&sql)?;
            let kinds = [kind_number(Kind::Photo), kind_number(Kind::Video), kind_number(Kind::File)];
            let rows = q.query_map(
                params![chat, kinds[0], kinds[1], kinds[2], count as i64],
                message_from,
            )?;
            let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
            fill_reactions(c, &mut out)?;
            Ok(out)
        })
    }
    /// Messages of a chat that have a link in their words, newest first.
    pub fn links(&self, chat: &str, count: usize) -> Result<Vec<Message>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let sql = format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 AND kind <> ?2 AND \
                 (instr(lower(text), 'http://') > 0 OR instr(lower(text), 'https://') > 0 \
                 OR instr(lower(text), 'www.') > 0) ORDER BY time DESC, id DESC LIMIT ?3"
            );
            let mut q = c.prepare_cached(&sql)?;
            let rows = q.query_map(params![chat, kind_number(Kind::Deleted), count as i64], message_from)?;
            let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
            fill_reactions(c, &mut out)?;
            Ok(out)
        })
    }
    /// What is starred in a chat, newest first.
    pub fn starred_in(&self, chat: &str, count: usize) -> Result<Vec<Message>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let sql = format!(
                "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 AND starred <> 0 ORDER BY time DESC, id DESC LIMIT ?2"
            );
            let mut q = c.prepare_cached(&sql)?;
            let rows = q.query_map(params![chat, count as i64], message_from)?;
            let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
            fill_reactions(c, &mut out)?;
            Ok(out)
        })
    }
    /// Stickers that are here, the one that was sent or came last first.
    pub fn stickers(&self, count: usize) -> Result<Vec<Message>, String> {
        self.db.ask(move |c| {
            // Each one once, however often it was sent. Their size says who is who.
            let sql = format!("SELECT {MESSAGE_COLUMNS}, max(time) FROM messages WHERE kind = ?1 AND file <> '' GROUP BY CASE WHEN size > 0 THEN size ELSE file END ORDER BY max(time) DESC LIMIT ?2");
            let mut q = c.prepare_cached(&sql)?;
            let rows = q.query_map(params![kind_number(Kind::Sticker), count as i64], message_from)?;
            rows.collect()
        })
    }
    pub fn unread_total(&self) -> Result<u32, String> {
        let total: i64 = self.db.ask(|c| c.query_row("SELECT coalesce(sum(unread), 0) FROM chats WHERE id NOT LIKE '%@newsletter' AND id <> ?1 AND locked = 0", params![STATUS], |r| r.get(0)))?;
        Ok(total.max(0) as u32)
    }

    // ----- changes that say when they are done -----

    /// Adds messages, or changes the ones that are there. Makes their chats
    /// if needed and moves their `last` on. A status never goes back, except
    /// from `Waiting` to `Failed`. Returns how many were new.
    pub fn add(&self, messages: Vec<Message>) -> Result<usize, String> {
        if messages.is_empty() {
            return Ok(0);
        }
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            let new = put(&tx, &messages)?;
            tx.commit()?;
            Ok(new)
        })
    }
    /// One that just came. `counts`: if it is new, its chat has one more that
    /// nobody has read.
    pub fn add_news(&self, message: Message, counts: bool) -> Result<bool, String> {
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            let new = put(&tx, std::slice::from_ref(&message))? > 0;
            if new && counts {
                tx.prepare_cached(ADD_UNREAD)?.execute(params![message.chat, 1])?;
            }
            tx.commit()?;
            Ok(new)
        })
    }
    /// Returns the ids whose status really changed.
    pub fn set_status(&self, chat: &str, ids: Vec<String>, status: Status) -> Result<Vec<String>, String> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            let mut changed = Vec::new();
            {
                let mut now = tx.prepare_cached("SELECT status FROM messages WHERE chat = ?1 AND id = ?2")?;
                let mut set = tx.prepare_cached("UPDATE messages SET status = ?1 WHERE chat = ?2 AND id = ?3")?;
                for id in &ids {
                    let was: Option<i64> = now.query_row(params![chat, id], |r| r.get(0)).optional()?;
                    let Some(was) = was else {
                        continue;
                    };
                    let was = status_from(was);
                    let going = status_up(was, status);
                    if going != was {
                        set.execute(params![status_number(going), chat, id])?;
                        changed.push(id.clone());
                    }
                }
            }
            tx.commit()?;
            Ok(changed)
        })
    }
    /// Somebody of a group has these messages. Returns the ones that `others`
    /// people have now, so everybody.
    pub fn receipt(&self, chat: &str, ids: Vec<String>, who: &str, status: Status, others: u32, time: i64) -> Result<Vec<String>, String> {
        let (chat, who) = (chat.to_string(), who.to_string());
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            let mut all = Vec::new();
            for id in ids {
                tx.prepare_cached(
                    "INSERT INTO receipts (chat, id, who, status, got, seen) VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
                     ON CONFLICT (chat, id, who) DO UPDATE SET status = max(status, excluded.status), \
                     got = CASE WHEN got = 0 THEN excluded.got ELSE got END, seen = CASE WHEN seen = 0 THEN excluded.seen ELSE seen END",
                )?
                .execute(params![chat, id, who, status_number(status), if status == Status::Read { 0 } else { time }, if status == Status::Read { time } else { 0 }])?;
                let count: u32 = tx
                    .prepare_cached("SELECT count(*) FROM receipts WHERE chat = ?1 AND id = ?2 AND status >= ?3")?
                    .query_row(params![chat, id, status_number(status)], |r| r.get(0))?;
                if others > 0 && count >= others {
                    all.push(id);
                }
            }
            tx.commit()?;
            Ok(all)
        })
    }
    /// What a message said is gone, only that there was one stays. Its file,
    /// its reactions, its star and that it was edited go, too.
    pub fn forget(&self, chat: &str, id: &str) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "UPDATE messages SET kind = ?1, text = '', detail = '', quote_id = '', quote_sender = '', quote_text = '', \
                 raw = NULL, more = '', due = 0, mentions = '', pinned = 0, mime = '', size = 0, width = 0, height = 0, preview = x'', file = '', edited = 0, starred = 0 \
                 WHERE chat = ?2 AND id = ?3",
                params![kind_number(Kind::Deleted), chat, id],
            )?;
            tx.execute("DELETE FROM reactions WHERE chat = ?1 AND id = ?2", params![chat, id])?;
            tx.commit()
        })
    }
    /// One emoji of one person on a message, or none when `emoji` is empty.
    /// An older `time` than the one that is there is ignored, so the reaction
    /// that was put on last wins. Returns all reactions of the message now.
    pub fn react(&self, chat: &str, id: &str, who: &str, emoji: &str, time: i64) -> Result<Vec<Reaction>, String> {
        let (chat, id, who, emoji) = (chat.to_string(), id.to_string(), who.to_string(), emoji.to_string());
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            let there: bool = tx
                .prepare_cached("SELECT 1 FROM messages WHERE chat = ?1 AND id = ?2")?
                .query_row(params![chat, id], |r| r.get::<_, i64>(0))
                .optional()?
                .is_some();
            let mut out = Vec::new();
            if !there {
                return Ok(out);
            }
            if emoji.is_empty() {
                tx.execute(
                    "DELETE FROM reactions WHERE chat = ?1 AND id = ?2 AND who = ?3 AND time <= ?4",
                    params![chat, id, who, time],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO reactions (chat, id, who, emoji, time) VALUES (?1, ?2, ?3, ?4, ?5) \
                     ON CONFLICT (chat, id, who) DO UPDATE SET emoji = excluded.emoji, time = excluded.time \
                     WHERE excluded.time >= reactions.time",
                    params![chat, id, who, emoji, time],
                )?;
            }
            let mut q = tx.prepare_cached(
                "SELECT who, emoji, time FROM reactions WHERE chat = ?1 AND id = ?2 ORDER BY time ASC, who ASC",
            )?;
            let rows = q.query_map(params![chat, id], reaction_from)?;
            for r in rows {
                out.push(r?);
            }
            drop(q);
            tx.commit()?;
            Ok(out)
        })
    }
    /// Says where the file of a message is on this PC now.
    pub fn set_file(&self, chat: &str, id: &str, file: &Path) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        let file = file.to_string_lossy().into_owned();
        self.db.ask(move |c| {
            c.execute("UPDATE messages SET file = ?1 WHERE chat = ?2 AND id = ?3", params![file, chat, id])
                .map(drop)
        })
    }
    /// Whether a message has this file.
    pub fn shows(&self, file: &Path) -> Result<bool, String> {
        let file = file.to_string_lossy().into_owned();
        self.db.ask(move |c| c.query_row("SELECT EXISTS (SELECT 1 FROM messages WHERE file = ?1)", params![file], |r| r.get(0)))
    }
    /// Keeps a message, or lets it go.
    pub fn star(&self, chat: &str, id: &str, on: bool) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            c.execute(
                "UPDATE messages SET starred = ?1 WHERE chat = ?2 AND id = ?3",
                params![on as i64, chat, id],
            )
            .map(drop)
        })
    }
    /// Pinned until then, or not any more with 0.
    pub fn pin(&self, chat: &str, id: &str, until: i64) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| c.execute("UPDATE messages SET pinned = ?1 WHERE chat = ?2 AND id = ?3", params![until, chat, id]).map(drop))
    }
    /// What is pinned in a chat now, the newest first.
    pub fn pins(&self, chat: &str, now: i64) -> Result<Vec<Message>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let sql = format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 AND pinned > ?2 ORDER BY pinned DESC, time DESC LIMIT 3");
            let mut q = c.prepare_cached(&sql)?;
            let rows = q.query_map(params![chat, now], message_from)?;
            rows.collect()
        })
    }
    /// A message that would disappear stays, or goes at its time after all.
    pub fn keep(&self, chat: &str, id: &str, on: bool) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        let sign = if on { -1 } else { 1 };
        self.db.ask(move |c| c.execute("UPDATE messages SET expires = abs(expires) * ?1 WHERE chat = ?2 AND id = ?3", params![sign, chat, id]).map(drop))
    }
    /// Takes out what has disappeared by now: the chats with the ids, and
    /// where the files are.
    pub fn expire(&self, now: i64) -> Result<(Vec<(PersonId, String)>, Vec<PathBuf>), String> {
        self.db.ask(move |c| {
            let gone: Vec<(PersonId, String)> = {
                let mut q = c.prepare_cached("SELECT chat, id FROM messages WHERE expires > 0 AND expires <= ?1")?;
                let rows = q.query_map(params![now], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let mut files = Vec::new();
            for (chat, id) in &gone {
                files.extend(take_out(c, chat, std::slice::from_ref(id))?);
            }
            Ok((gone, files))
        })
    }
    /// Takes out everything up to this time, with `starred` also what has a
    /// star, and with `whole` the chat itself unless something newer is in it.
    /// Returns where the files are.
    pub fn clear(&self, chat: &str, upto: i64, starred: bool, whole: bool) -> Result<Vec<PathBuf>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let ids: Vec<String> = {
                let mut q = c.prepare_cached("SELECT id FROM messages WHERE chat = ?1 AND time <= ?2 AND (starred = 0 OR ?3)")?;
                let rows = q.query_map(params![chat, upto, starred], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let files = take_out(c, &chat, &ids)?;
            // The phone has nothing older either.
            c.execute("UPDATE chats SET complete = 1, unread = min(unread, (SELECT count(*) FROM messages WHERE chat = ?1 AND own = 0 AND time > ?2)) WHERE id = ?1", params![chat, upto])?;
            if whole {
                c.execute("DELETE FROM chats WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM messages WHERE chat = ?1)", params![chat])?;
            }
            Ok(files)
        })
    }
    /// What somebody chose in a poll. An older one than the one that is there
    /// is ignored. Returns all votes of the poll now.
    pub fn vote(&self, chat: &str, id: &str, vote: Vote) -> Result<Vec<Vote>, String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            let picks = vote.picks.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
            c.execute(
                "INSERT INTO votes (chat, id, who, picks, time) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (chat, id, who) DO UPDATE SET \
                 picks = excluded.picks, time = excluded.time WHERE excluded.time >= votes.time",
                params![chat, id, vote.who, picks, vote.time],
            )?;
            votes_of(c, &chat, &id)
        })
    }
    /// A message that can't be opened before its key comes.
    pub fn seal(&self, key: &str, m: Message) -> Result<(), String> {
        let key = key.to_string();
        self.db.ask(move |c| {
            c.execute("INSERT OR REPLACE INTO sealed (key, chat, id, sender, own, time, raw) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![key, m.chat, m.id, m.sender, m.own, m.time, m.raw]).map(|_| ())
        })
    }
    /// Takes that message out.
    pub fn unseal(&self, key: &str) -> Result<Option<Message>, String> {
        let key = key.to_string();
        self.db.ask(move |c| {
            let m = c
                .query_row("SELECT chat, id, sender, own, time, raw FROM sealed WHERE key = ?1", params![key], |r| {
                    Ok(Message { chat: r.get(0)?, id: r.get(1)?, sender: r.get(2)?, own: r.get(3)?, time: r.get(4)?, raw: r.get(5)?, status: Status::Sent, ..Default::default() })
                })
                .optional()?;
            c.execute("DELETE FROM sealed WHERE key = ?1", params![key])?;
            Ok(m)
        })
    }
    /// How many people of a channel put which emoji on a post, and chose what.
    pub fn count(&self, chat: &str, id: &str, reactions: Vec<(String, u32)>, votes: Vec<(usize, u32)>) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM reactions WHERE chat = ?1 AND id = ?2 AND who LIKE '*%'", params![chat, id])?;
            for (emoji, n) in reactions.iter().filter(|r| r.1 > 0) {
                tx.execute("INSERT OR REPLACE INTO reactions (chat, id, who, emoji, time) VALUES (?1, ?2, ?3, ?4, ?5)", params![chat, id, format!("*{emoji}"), emoji, n])?;
            }
            if !votes.is_empty() {
                tx.execute("DELETE FROM votes WHERE chat = ?1 AND id = ?2 AND who LIKE '*%'", params![chat, id])?;
            }
            for (option, n) in votes {
                tx.execute("INSERT OR REPLACE INTO votes (chat, id, who, picks, time) VALUES (?1, ?2, ?3, ?4, ?5)", params![chat, id, format!("*{option}"), option.to_string(), n])?;
            }
            tx.commit()
        })
    }
    /// Something that is only on or off for somebody.
    pub fn mark(&self, kind: &str, id: &str, on: bool) -> Result<(), String> {
        let (kind, id) = (kind.to_string(), id.to_string());
        self.db.ask(move |c| {
            let sql = if on { "INSERT OR IGNORE INTO marks (kind, id) VALUES (?1, ?2)" } else { "DELETE FROM marks WHERE kind = ?1 AND id = ?2" };
            c.execute(sql, params![kind, id]).map(drop)
        })
    }
    pub fn marks(&self, kind: &str) -> Result<Vec<String>, String> {
        let kind = kind.to_string();
        self.db.ask(move |c| {
            let mut q = c.prepare_cached("SELECT id FROM marks WHERE kind = ?1 ORDER BY id")?;
            let rows = q.query_map(params![kind], |r| r.get(0))?;
            rows.collect()
        })
    }
    /// Who has a message at least as far as `status`, in the order it came.
    pub fn receipts(&self, chat: &str, id: &str, status: Status) -> Result<Vec<PersonId>, String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            let mut q = c.prepare_cached("SELECT who FROM receipts WHERE chat = ?1 AND id = ?2 AND status >= ?3 ORDER BY who")?;
            let rows = q.query_map(params![chat, id, status_number(status)], |r| r.get(0))?;
            rows.collect()
        })
    }
    /// Everybody who has a message, whoever has seen it first.
    pub fn readers(&self, chat: &str, id: &str) -> Result<Vec<Reader>, String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            let mut q = c.prepare_cached("SELECT who, status, got, seen FROM receipts WHERE chat = ?1 AND id = ?2")?;
            let read = status_number(Status::Read);
            let rows = q.query_map(params![chat, id], |r| Ok(Reader { who: r.get(0)?, read: r.get::<_, i64>(1)? >= read as i64, got: r.get(2)?, seen: r.get(3)? }))?;
            Ok(crate::model::sorted(rows.collect::<rusqlite::Result<_>>()?))
        })
    }
    /// Takes messages out for good. Returns where their files are.
    pub fn take(&self, chat: &str, ids: Vec<String>) -> Result<Vec<PathBuf>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| take_out(c, &chat, &ids))
    }
    /// A call. What is known better by now takes its place.
    pub fn call(&self, k: Call) -> Result<(), String> {
        self.db.ask(move |c| {
            c.execute(
                "INSERT INTO calls (id, who, own, video, is_group, time, long, ended) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
                 ON CONFLICT (id) DO UPDATE SET who = excluded.who, own = excluded.own, video = excluded.video, is_group = excluded.is_group, \
                 long = max(long, excluded.long), ended = CASE WHEN ended = 1 THEN 1 ELSE excluded.ended END",
                params![k.id, k.who, k.own, k.video, k.group, k.time, k.long, ended_number(k.ended)],
            )
            .map(drop)
        })
    }
    /// The newest first.
    pub fn calls(&self, count: usize) -> Result<Vec<Call>, String> {
        self.db.ask(move |c| {
            let mut q = c.prepare_cached("SELECT id, who, own, video, is_group, time, long, ended FROM calls ORDER BY time DESC, id LIMIT ?1")?;
            let rows = q.query_map(params![count as i64], |r| {
                Ok(Call { id: r.get(0)?, who: r.get(1)?, own: r.get(2)?, video: r.get(3)?, group: r.get(4)?, time: r.get(5)?, long: r.get(6)?, ended: ended_from(r.get(7)?) })
            })?;
            rows.collect()
        })
    }
    /// How much room the files of every chat take, the largest first.
    pub fn rooms(&self) -> Result<Vec<Room>, String> {
        self.db.ask(|c| {
            let mut q = c.prepare("SELECT chat, sum(size), count(*) FROM messages WHERE file <> '' GROUP BY chat ORDER BY sum(size) DESC")?;
            let rows = q.query_map([], |r| Ok(Room { chat: r.get(0)?, bytes: r.get::<_, i64>(1)?.max(0) as u64, files: r.get::<_, i64>(2)? as u32 }))?;
            rows.collect()
        })
    }
    /// The largest files on this PC, of one chat or of all.
    pub fn largest(&self, chat: &str, count: usize) -> Result<Vec<Message>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let sql = format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE file <> '' AND NOT (own = 1 AND status = 1) AND (chat = ?1 OR ?1 = '') ORDER BY size DESC, id LIMIT ?2");
            let mut q = c.prepare_cached(&sql)?;
            let rows = q.query_map(params![chat, count as i64], message_from)?;
            rows.collect()
        })
    }
    /// Messages keep what they say, but not their files. Returns the files.
    pub fn free(&self, chat: &str, ids: Option<Vec<String>>) -> Result<Vec<PathBuf>, String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            let all: Vec<(String, String)> = {
                let mut q = tx.prepare_cached("SELECT id, file FROM messages WHERE chat = ?1 AND file <> '' AND NOT (own = 1 AND status = ?2)")?;
                // One that still has to go up needs its file.
                let rows = q.query_map(params![chat, status_number(Status::Waiting)], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let mut out = Vec::new();
            for (id, file) in all.into_iter().filter(|a| ids.as_ref().is_none_or(|i| i.contains(&a.0))) {
                tx.execute("UPDATE messages SET file = '' WHERE chat = ?1 AND id = ?2", params![chat, id])?;
                out.push(PathBuf::from(file));
            }
            tx.commit()?;
            Ok(out)
        })
    }
    /// A voice message was listened to.
    pub fn hear(&self, chat: &str, ids: Vec<String>) -> Result<(), String> {
        let chat = chat.to_string();
        self.db.ask(move |c| {
            for id in ids {
                c.execute("UPDATE messages SET heard = 1 WHERE chat = ?1 AND id = ?2", params![chat, id])?;
            }
            Ok(())
        })
    }
    /// The server keeps this message until it is due, under this key.
    pub fn due(&self, chat: &str, id: &str, due: i64, key: &str) -> Result<(), String> {
        let (chat, id, key) = (chat.to_string(), id.to_string(), key.to_string());
        self.db.ask(move |c| c.execute("UPDATE messages SET due = ?3, due_key = ?4 WHERE chat = ?1 AND id = ?2", params![chat, id, due, key]).map(|_| ()))
    }
    /// The message the server keeps under this key: its chat and id.
    pub fn due_of(&self, key: &str) -> Result<Option<(PersonId, String)>, String> {
        let key = key.to_string();
        self.db.ask(move |c| c.query_row("SELECT chat, id FROM messages WHERE due_key = ?1 AND due_key <> ''", params![key], |r| Ok((r.get(0)?, r.get(1)?))).optional())
    }
    pub fn due_key(&self, chat: &str, id: &str) -> Result<String, String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| c.query_row("SELECT due_key FROM messages WHERE chat = ?1 AND id = ?2", params![chat, id], |r| r.get(0)))
    }
    /// It is out now, at this time.
    pub fn is_out(&self, chat: &str, id: &str, time: i64) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| c.execute("UPDATE messages SET due = 0, due_key = '', time = max(time, ?3) WHERE chat = ?1 AND id = ?2", params![chat, id, time]).map(|_| ()))
    }
    /// Messages from before this app knew `more`, with their `raw`.
    pub fn without_more(&self, count: usize) -> Result<Vec<Message>, String> {
        self.db.ask(move |c| {
            let sql = format!("SELECT {MESSAGE_COLUMNS}, raw FROM messages WHERE more IS NULL LIMIT ?1");
            let mut q = c.prepare_cached(&sql)?;
            let rows = q.query_map(params![count as i64], |row| {
                let mut m = message_from(row)?;
                m.raw = row.get::<_, Option<Vec<u8>>>(RAW_AT)?.unwrap_or_default();
                Ok(m)
            })?;
            rows.collect()
        })
    }
    /// What they are and what more they say, found in their `raw`.
    pub fn set_more(&self, all: Vec<Message>) -> Result<(), String> {
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            for m in all {
                tx.prepare_cached("UPDATE messages SET kind = ?3, detail = ?4, more = ?5 WHERE chat = ?1 AND id = ?2")?.execute(params![m.chat, m.id, kind_number(m.kind), m.detail, more_text(&m.more)])?;
            }
            tx.commit()
        })
    }
    /// These are the favorites now, and nobody else.
    pub fn favorites(&self, ids: Vec<PersonId>) -> Result<(), String> {
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            tx.execute("UPDATE chats SET favorite = 0", [])?;
            for id in &ids {
                tx.execute(
                    "INSERT INTO chats (id, favorite, is_group) VALUES (?1, 1, ?1 LIKE '%@g.us') ON CONFLICT (id) DO UPDATE SET favorite = 1",
                    params![id],
                )?;
            }
            tx.commit()
        })
    }
    /// Takes a message and everything that belongs to it off this PC.
    pub fn remove(&self, chat: &str, id: &str) -> Result<(), String> {
        let (chat, id) = (chat.to_string(), id.to_string());
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM messages WHERE chat = ?1 AND id = ?2", params![chat, id])?;
            tx.execute("DELETE FROM reactions WHERE chat = ?1 AND id = ?2", params![chat, id])?;
            tx.execute("DELETE FROM receipts WHERE chat = ?1 AND id = ?2", params![chat, id])?;
            tx.execute("DELETE FROM votes WHERE chat = ?1 AND id = ?2", params![chat, id])?;
            tx.commit()
        })
    }
    /// Makes the chat if it is new. Returns how it is now.
    pub fn change_chat(&self, id: &str, group: bool, change: ChatChange) -> Result<ChatRow, String> {
        let id = id.to_string();
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT INTO chats (id, is_group) VALUES (?1, ?2) ON CONFLICT (id) DO NOTHING",
                params![id, group as i64],
            )?;
            if let Some(name) = &change.name {
                tx.execute("UPDATE chats SET name = ?1 WHERE id = ?2", params![name, id])?;
            }
            if let Some(unread) = change.unread {
                tx.execute("UPDATE chats SET unread = ?1 WHERE id = ?2", params![unread as i64, id])?;
            }
            if let Some(last) = change.last {
                tx.execute("UPDATE chats SET last = max(last, ?1) WHERE id = ?2", params![last, id])?;
            }
            if let Some(members) = change.members {
                tx.execute("UPDATE chats SET members = ?1 WHERE id = ?2", params![members as i64, id])?;
            }
            if let Some(archived) = change.archived {
                tx.execute("UPDATE chats SET archived = ?1 WHERE id = ?2", params![archived as i64, id])?;
            }
            if let Some(complete) = change.complete {
                tx.execute("UPDATE chats SET complete = ?1 WHERE id = ?2", params![complete as i64, id])?;
            }
            if let Some(pinned) = change.pinned {
                tx.execute("UPDATE chats SET pinned = ?1 WHERE id = ?2", params![pinned as i64, id])?;
            }
            if let Some(muted) = change.muted {
                tx.execute("UPDATE chats SET muted = ?1 WHERE id = ?2", params![muted, id])?;
            }
            if let Some(marked) = change.marked {
                tx.execute("UPDATE chats SET marked = ?1 WHERE id = ?2", params![marked as i64, id])?;
            }
            if let Some(timer) = change.timer {
                tx.execute("UPDATE chats SET timer = ?1 WHERE id = ?2", params![timer as i64, id])?;
            }
            if let Some(locked) = change.locked {
                tx.execute("UPDATE chats SET locked = ?1 WHERE id = ?2", params![locked, id])?;
            }
            if let Some(paint) = change.paint {
                tx.execute("UPDATE chats SET paint = ?1 WHERE id = ?2", params![paint, id])?;
            }
            if let Some(wall) = change.wall {
                tx.execute("UPDATE chats SET wall = ?1 WHERE id = ?2", params![wall, id])?;
            }
            let sql = format!("SELECT {CHAT_COLUMNS} FROM chats WHERE id = ?1");
            let row = tx.query_row(&sql, params![id], chat_from)?;
            tx.commit()?;
            Ok(row)
        })
    }
    pub fn change_people(&self, changes: Vec<PersonChange>) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            {
                let mut fill = tx.prepare_cached(CHANGE_PERSON)?;
                for change in &changes {
                    let face = change.face.as_ref().map(|p| p.to_string_lossy().into_owned());
                    fill.execute(named_params! {
                        ":id": change.id,
                        ":name": change.name,
                        ":push": change.push,
                        ":phone": change.phone,
                        ":face": face,
                    })?;
                }
            }
            tx.commit()
        })
    }
    /// The same person was known by two ids: everything of `old` goes to `new`.
    pub fn merge(&self, old: &str, new: &str) -> Result<(), String> {
        if old == new {
            return Ok(());
        }
        let (old, new) = (old.to_string(), new.to_string());
        self.db.ask(move |c| {
            let tx = c.transaction()?;
            let before = chat_of(&tx, &old)?;
            let after = chat_of(&tx, &new)?;
            let merged = match (before, after) {
                (Some(before), Some(after)) => Some(ChatRow {
                    id: new.clone(),
                    group: after.group || before.group,
                    name: if after.name.is_empty() { before.name } else { after.name },
                    unread: after.unread.saturating_add(before.unread),
                    draft: if after.draft.is_empty() { before.draft } else { after.draft },
                    last: after.last.max(before.last),
                    members: after.members.max(before.members),
                    archived: after.archived,
                    complete: after.complete && before.complete,
                    pinned: after.pinned || before.pinned,
                    muted: after.muted.max(before.muted),
                    marked: after.marked || before.marked,
                    favorite: after.favorite || before.favorite,
                    timer: if after.timer > 0 { after.timer } else { before.timer },
                    locked: after.locked || before.locked,
                    paint: if after.paint > 0 { after.paint } else { before.paint },
                    wall: if after.wall.is_empty() { before.wall } else { after.wall },
                }),
                (Some(before), None) => Some(ChatRow { id: new.clone(), ..before }),
                (None, Some(after)) => Some(after),
                (None, None) => None,
            };
            if let Some(merged) = merged {
                tx.execute(
                    "INSERT INTO chats (id, is_group, name, unread, draft, last, members, archived, complete, pinned, muted, marked, favorite, timer, locked, paint, wall) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17) ON CONFLICT (id) DO UPDATE SET \
                     is_group = excluded.is_group, name = excluded.name, unread = excluded.unread, \
                     draft = excluded.draft, last = excluded.last, members = excluded.members, \
                     archived = excluded.archived, complete = excluded.complete, pinned = excluded.pinned, \
                     muted = excluded.muted, marked = excluded.marked, favorite = excluded.favorite, timer = excluded.timer, locked = excluded.locked, paint = excluded.paint, wall = excluded.wall",
                    params![
                        merged.id,
                        merged.group as i64,
                        merged.name,
                        merged.unread as i64,
                        merged.draft,
                        merged.last,
                        merged.members as i64,
                        merged.archived as i64,
                        merged.complete as i64,
                        merged.pinned as i64,
                        merged.muted,
                        merged.marked as i64,
                        merged.favorite as i64,
                        merged.timer as i64,
                        merged.locked,
                        merged.paint,
                        merged.wall,
                    ],
                )?;
            }
            // Messages of both, one copy of every id, none lost.
            tx.execute("UPDATE OR IGNORE messages SET chat = ?1 WHERE chat = ?2", params![new, old])?;
            tx.execute(
                "DELETE FROM messages WHERE chat = ?1 AND id IN (SELECT id FROM messages WHERE chat = ?2)",
                params![old, new],
            )?;
            // The same with what they say to the messages.
            tx.execute("UPDATE OR IGNORE reactions SET chat = ?1 WHERE chat = ?2", params![new, old])?;
            tx.execute(
                "DELETE FROM reactions WHERE chat = ?1 AND id IN (SELECT id FROM reactions WHERE chat = ?2)",
                params![old, new],
            )?;
            tx.execute("UPDATE OR IGNORE votes SET chat = ?1 WHERE chat = ?2", params![new, old])?;
            tx.execute("DELETE FROM votes WHERE chat = ?1", params![old])?;
            tx.execute("UPDATE OR IGNORE votes SET who = ?1 WHERE who = ?2", params![new, old])?;
            tx.execute("DELETE FROM votes WHERE who = ?1", params![old])?;
            // Who put an emoji there with the old id says so with the new one
            // now, unless the newer emoji of the same person is already there.
            tx.execute(
                "UPDATE OR IGNORE reactions SET who = ?1 WHERE who = ?2 AND time > coalesce((\
                     SELECT r.time FROM reactions r WHERE r.chat = reactions.chat AND r.id = reactions.id AND r.who = ?1\
                 ), -1)",
                params![new, old],
            )?;
            tx.execute("DELETE FROM reactions WHERE who = ?1", params![old])?;
            tx.execute("UPDATE messages SET sender = ?1 WHERE sender = ?2", params![new, old])?;
            tx.execute("UPDATE messages SET quote_sender = ?1 WHERE quote_sender = ?2", params![new, old])?;
            // Who has read what, the calls, what waits to be opened, and what was
            // marked: all of it belongs to the new id now.
            tx.execute("UPDATE OR IGNORE receipts SET chat = ?1 WHERE chat = ?2", params![new, old])?;
            tx.execute("DELETE FROM receipts WHERE chat = ?1", params![old])?;
            tx.execute("UPDATE OR IGNORE receipts SET who = ?1 WHERE who = ?2", params![new, old])?;
            tx.execute("DELETE FROM receipts WHERE who = ?1", params![old])?;
            tx.execute("UPDATE calls SET who = ?1 WHERE who = ?2", params![new, old])?;
            tx.execute("UPDATE sealed SET chat = ?1 WHERE chat = ?2", params![new, old])?;
            tx.execute("UPDATE sealed SET sender = ?1 WHERE sender = ?2", params![new, old])?;
            tx.execute("UPDATE OR IGNORE marks SET id = ?1 WHERE id = ?2", params![new, old])?;
            tx.execute("DELETE FROM marks WHERE id = ?1", params![old])?;
            if let Some(person) = person_of(&tx, &old)? {
                let face = person.face.as_ref().map(|p| p.to_string_lossy().into_owned());
                tx.execute(
                    FILL_PERSON,
                    named_params! {
                        ":id": new,
                        ":name": person.name,
                        ":push": person.push,
                        ":phone": person.phone,
                        ":face": face,
                    },
                )?;
                tx.execute("DELETE FROM people WHERE id = ?1", params![old])?;
            }
            tx.execute("DELETE FROM chats WHERE id = ?1", params![old])?;
            tx.commit()
        })
    }
    /// Adds `by` to the unread count and returns the new one.
    pub fn add_unread(&self, chat: &str, by: u32) -> Result<u32, String> {
        let chat = chat.to_string();
        let count: i64 = self.db.ask(move |c| {
            c.execute(ADD_UNREAD, params![chat, by as i64])?;
            c.query_row("SELECT unread FROM chats WHERE id = ?1", params![chat], |r| r.get(0))
        })?;
        Ok(count.max(0) as u32)
    }

    // ----- changes from the window, which does not wait -----

    pub fn draft_later(&self, chat: &str, text: &str) {
        let (chat, text) = (chat.to_string(), text.to_string());
        self.db.later(move |c| {
            c.execute(
                "INSERT INTO chats (id, draft, is_group) VALUES (?1, ?2, ?1 LIKE '%@g.us') ON CONFLICT (id) DO UPDATE SET draft = excluded.draft",
                params![chat, text],
            )
            .map(drop)
        });
    }
    pub fn read_later(&self, chat: &str) {
        let chat = chat.to_string();
        self.db.later(move |c| {
            c.execute("UPDATE chats SET unread = 0, marked = 0 WHERE id = ?1", params![chat]).map(drop)
        });
    }
}

// ----- the numbers in the file, written out so the enums can move -----

fn kind_number(kind: Kind) -> i64 {
    match kind {
        Kind::Text => 0,
        Kind::Photo => 1,
        Kind::Video => 2,
        Kind::Voice => 3,
        Kind::File => 4,
        Kind::Sticker => 5,
        Kind::Contact => 6,
        Kind::Place => 7,
        Kind::Poll => 8,
        Kind::Once => 9,
        Kind::Deleted => 10,
        Kind::Note => 11,
        Kind::Other => 12,
        Kind::Event => 13,
    }
}

fn kind_from(number: i64) -> Kind {
    match number {
        0 => Kind::Text,
        1 => Kind::Photo,
        2 => Kind::Video,
        3 => Kind::Voice,
        4 => Kind::File,
        5 => Kind::Sticker,
        6 => Kind::Contact,
        7 => Kind::Place,
        8 => Kind::Poll,
        9 => Kind::Once,
        10 => Kind::Deleted,
        11 => Kind::Note,
        13 => Kind::Event,
        _ => Kind::Other,
    }
}

fn ended_number(e: Ended) -> i64 {
    match e {
        Ended::Missed => 0,
        Ended::Talked => 1,
        Ended::Refused => 2,
        Ended::Elsewhere => 3,
        Ended::Failed => 4,
    }
}

fn ended_from(n: i64) -> Ended {
    [Ended::Missed, Ended::Talked, Ended::Refused, Ended::Elsewhere, Ended::Failed].get(n as usize).copied().unwrap_or_default()
}

fn status_number(status: Status) -> i64 {
    match status {
        Status::Failed => 0,
        Status::Waiting => 1,
        Status::Sent => 2,
        Status::Delivered => 3,
        Status::Read => 4,
    }
}

fn status_from(number: i64) -> Status {
    match number {
        0 => Status::Failed,
        1 => Status::Waiting,
        2 => Status::Sent,
        3 => Status::Delivered,
        _ => Status::Read,
    }
}

/// The status it becomes: never lower, except from `Waiting` to `Failed`.
fn status_up(was: Status, going: Status) -> Status {
    if going > was || (was == Status::Waiting && going == Status::Failed) {
        going
    } else {
        was
    }
}

// ----- rows -----

fn chat_from(row: &Row) -> rusqlite::Result<ChatRow> {
    Ok(ChatRow {
        id: row.get(0)?,
        group: row.get::<_, i64>(1)? != 0,
        name: row.get(2)?,
        unread: row.get::<_, i64>(3)?.max(0) as u32,
        draft: row.get(4)?,
        last: row.get(5)?,
        members: row.get::<_, i64>(6)?.max(0) as u32,
        archived: row.get::<_, i64>(7)? != 0,
        complete: row.get::<_, i64>(8)? != 0,
        pinned: row.get::<_, i64>(9)? != 0,
        // Older versions kept the -1 of the phone, which means always.
        muted: row.get(10).map(|t: i64| if t < 0 { i64::MAX } else { t })?,
        marked: row.get::<_, i64>(11)? != 0,
        favorite: row.get::<_, i64>(12)? != 0,
        timer: row.get::<_, i64>(13)?.max(0) as u32,
        locked: row.get::<_, i64>(14)? != 0,
        paint: row.get(15)?,
        wall: row.get(16)?,
    })
}

fn message_from(row: &Row) -> rusqlite::Result<Message> {
    let quote_id: String = row.get(8)?;
    let quote = if quote_id.is_empty() {
        None
    } else {
        Some(Quoted { id: quote_id, sender: row.get(9)?, text: row.get(10)? })
    };
    let mime: String = row.get(15)?;
    let size: i64 = row.get(16)?;
    let width: i64 = row.get(17)?;
    let height: i64 = row.get(18)?;
    let preview: Vec<u8> = row.get::<_, Option<Vec<u8>>>(19)?.unwrap_or_default();
    let file: String = row.get(20)?;
    // Nothing is known about a file when all of this is empty.
    let media = if mime.is_empty() && size == 0 && preview.is_empty() && file.is_empty() {
        None
    } else {
        Some(Media {
            mime,
            size: size.max(0) as u64,
            width: width.max(0) as u32,
            height: height.max(0) as u32,
            preview,
            file: (!file.is_empty()).then(|| PathBuf::from(file)),
        })
    };
    Ok(Message {
        id: row.get(0)?,
        chat: row.get(1)?,
        sender: row.get(2)?,
        own: row.get::<_, i64>(3)? != 0,
        time: row.get(4)?,
        kind: kind_from(row.get(5)?),
        text: row.get(6)?,
        detail: row.get(7)?,
        quote,
        forwarded: row.get::<_, i64>(11)? != 0,
        status: status_from(row.get(12)?),
        raw: Vec::new(),
        edited: row.get::<_, i64>(13)? != 0,
        starred: row.get::<_, i64>(14)? != 0,
        media,
        reactions: Vec::new(),
        mentions: mentions_from(&row.get::<_, String>(21)?),
        pinned: row.get(22)?,
        expires: row.get(23)?,
        more: row.get::<_, Option<String>>(24)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
        votes: Vec::new(),
        heard: row.get::<_, i64>(25)? != 0,
        due: row.get(26)?,
    })
}

fn more_text(more: &More) -> String {
    if *more == More::None { String::new() } else { serde_json::to_string(more).unwrap_or_default() }
}

fn picks_from(text: &str) -> Vec<usize> {
    text.split(',').filter_map(|p| p.parse().ok()).collect()
}

/// One line for everybody who is named: the id, a tab, the name.
fn mentions_text(all: &[Mention]) -> String {
    all.iter().map(|m| format!("{}\t{}", m.who, m.name.replace(['\n', '\t'], " "))).collect::<Vec<_>>().join("\n")
}

fn mentions_from(text: &str) -> Vec<Mention> {
    text.lines().filter_map(|l| l.split_once('\t')).map(|(who, name)| Mention { who: who.into(), name: name.into() }).collect()
}

/// Adds messages, or changes the ones that are there. Returns how many were new.
fn put(tx: &Transaction, messages: &[Message]) -> rusqlite::Result<usize> {
    let mut new = 0usize;
    let mut touched: HashMap<String, i64> = HashMap::new();
    {
        let mut insert = tx.prepare_cached(INSERT_MESSAGE)?;
        let mut update = tx.prepare_cached(UPDATE_MESSAGE)?;
        for m in messages {
            let quote = m.quote.clone().unwrap_or_default();
            let media = m.media.clone().unwrap_or_default();
            let file = media.file.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let added = insert.execute(named_params! {
                ":chat": m.chat,
                ":id": m.id,
                ":sender": m.sender,
                ":own": m.own as i64,
                ":time": m.time,
                ":kind": kind_number(m.kind),
                ":text": m.text,
                ":detail": m.detail,
                ":quote_id": quote.id,
                ":quote_sender": quote.sender,
                ":quote_text": quote.text,
                ":forwarded": m.forwarded as i64,
                ":status": status_number(m.status),
                ":raw": m.raw,
                ":edited": m.edited as i64,
                ":starred": m.starred as i64,
                ":mime": media.mime,
                ":size": media.size as i64,
                ":width": media.width as i64,
                ":height": media.height as i64,
                ":preview": media.preview,
                ":file": file,
                ":mentions": mentions_text(&m.mentions),
                ":expires": m.expires,
                ":more": more_text(&m.more),
                ":heard": m.heard as i64,
                ":due": m.due,
            })?;
            if added > 0 {
                new += 1;
            } else {
                update.execute(named_params! {
                    ":chat": m.chat,
                    ":id": m.id,
                    ":text": m.text,
                    ":kind": kind_number(m.kind),
                    ":plain": kind_number(Kind::Text),
                    ":detail": m.detail,
                    ":quote_id": quote.id,
                    ":quote_sender": quote.sender,
                    ":quote_text": quote.text,
                    ":raw": m.raw,
                    ":status": status_number(m.status),
                    ":waiting": status_number(Status::Waiting),
                    ":failed": status_number(Status::Failed),
                    ":edited": m.edited as i64,
                    ":mime": media.mime,
                    ":size": media.size as i64,
                    ":width": media.width as i64,
                    ":height": media.height as i64,
                    ":preview": media.preview,
                    ":file": file,
                    ":mentions": mentions_text(&m.mentions),
                    ":expires": m.expires,
                    ":more": more_text(&m.more),
                    ":heard": m.heard as i64,
                })?;
            }
            let last = touched.entry(m.chat.clone()).or_insert(i64::MIN);
            *last = (*last).max(m.time);
        }
    }
    let mut move_on = tx.prepare_cached(
        "INSERT INTO chats (id, last, is_group) VALUES (?1, ?2, ?1 LIKE '%@g.us') ON CONFLICT (id) DO UPDATE SET last = max(last, excluded.last)",
    )?;
    for (chat, last) in touched {
        move_on.execute(params![chat, last])?;
    }
    drop(move_on);
    Ok(new)
}

/// Takes these messages out, with everything that belongs to them. Returns
/// where their files are.
fn take_out(c: &mut Connection, chat: &str, ids: &[String]) -> rusqlite::Result<Vec<PathBuf>> {
    let tx = c.transaction()?;
    let mut files = Vec::new();
    for id in ids {
        let file: Option<String> = tx.prepare_cached("SELECT file FROM messages WHERE chat = ?1 AND id = ?2")?.query_row(params![chat, id], |r| r.get(0)).optional()?;
        files.extend(file.filter(|f| !f.is_empty()).map(PathBuf::from));
        for table in ["messages", "reactions", "receipts", "votes"] {
            tx.prepare_cached(&format!("DELETE FROM {table} WHERE chat = ?1 AND id = ?2"))?.execute(params![chat, id])?;
        }
    }
    tx.commit()?;
    Ok(files)
}

fn reaction_from(row: &Row) -> rusqlite::Result<Reaction> {
    reaction_at(row, 0)
}

/// `who`, `emoji` and `time` from the column `at` on.
fn reaction_at(row: &Row, at: usize) -> rusqlite::Result<Reaction> {
    let (who, emoji, time): (String, String, i64) = (row.get(at)?, row.get(at + 1)?, row.get(at + 2)?);
    // In a channel only how many it were is known.
    if who.starts_with('*') {
        return Ok(Reaction { who: String::new(), emoji, time: 0, count: time.max(0) as u32 });
    }
    Ok(Reaction { who, emoji, time, count: 0 })
}

fn person_from(row: &Row) -> rusqlite::Result<Person> {
    let face: Option<String> = row.get(4)?;
    Ok(Person {
        id: row.get(0)?,
        name: row.get(1)?,
        push: row.get(2)?,
        phone: row.get(3)?,
        face: face.filter(|f| !f.is_empty()).map(PathBuf::from),
    })
}

fn chat_of(c: &Connection, id: &str) -> rusqlite::Result<Option<ChatRow>> {
    let sql = format!("SELECT {CHAT_COLUMNS} FROM chats WHERE id = ?1");
    c.query_row(&sql, params![id], chat_from).optional()
}

fn person_of(c: &Connection, id: &str) -> rusqlite::Result<Option<Person>> {
    c.query_row("SELECT id, name, push, phone, face FROM people WHERE id = ?1", params![id], person_from)
        .optional()
}

/// The reactions of a whole page of messages in one query, each message with
/// its own, the oldest first.
fn fill_reactions(c: &Connection, page: &mut [Message]) -> rusqlite::Result<()> {
    for part in page.chunks_mut(400) {
        let marks = vec!["(?, ?)"; part.len()].join(", ");
        let sql = format!(
            "SELECT chat, id, who, emoji, time FROM reactions WHERE (chat, id) IN (VALUES {marks}) \
             ORDER BY chat ASC, id ASC, time ASC, who ASC"
        );
        let mut found: HashMap<(String, String), Vec<Reaction>> = HashMap::new();
        {
            let args: Vec<&dyn rusqlite::ToSql> = part
                .iter()
                .flat_map(|m| [&m.chat as &dyn rusqlite::ToSql, &m.id as &dyn rusqlite::ToSql])
                .collect();
            let mut q = c.prepare_cached(&sql)?;
            let mut rows = q.query(params_from_iter(args))?;
            while let Some(row) = rows.next()? {
                let key: (String, String) = (row.get(0)?, row.get(1)?);
                found.entry(key).or_default().push(reaction_at(row, 2)?);
            }
        }
        for m in part.iter_mut() {
            m.reactions = found.remove(&(m.chat.clone(), m.id.clone())).unwrap_or_default();
        }
    }
    for m in page.iter_mut().filter(|m| m.kind == Kind::Poll) {
        m.votes = votes_of(c, &m.chat, &m.id)?;
    }
    Ok(())
}

fn votes_of(c: &Connection, chat: &str, id: &str) -> rusqlite::Result<Vec<Vote>> {
    let mut q = c.prepare_cached("SELECT who, picks, time FROM votes WHERE chat = ?1 AND id = ?2 AND picks <> '' ORDER BY time, who")?;
    let rows = q.query_map(params![chat, id], |r| Ok(Vote { who: r.get(0)?, picks: picks_from(&r.get::<_, String>(1)?), time: r.get(2)? }))?;
    let mut out: Vec<Vote> = rows.collect::<rusqlite::Result<_>>()?;
    for v in out.iter_mut().filter(|v| v.who.starts_with('*')) {
        v.who.clear();
    }
    Ok(out)
}

/// Gives a file what version 1 did not have, without touching what is in it.
fn bring_up_to_date(c: &mut Connection) -> rusqlite::Result<()> {
    let tx = c.transaction()?;
    for (table, column, kind) in ADDED_COLUMNS {
        if !has_column(&tx, table, column)? {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
        }
    }
    tx.execute_batch(REACTIONS_TABLE)?;
    tx.execute_batch(QUICK)?;
    tx.commit()
}

/// How far `words` has come: everything from this row on. Nothing once it is
/// done.
fn words_from(c: &Connection) -> rusqlite::Result<Option<i64>> {
    let said: Option<String> = c.prepare_cached("SELECT id FROM marks WHERE kind = 'words'")?.query_row([], |r| r.get(0)).optional()?;
    Ok(match said.as_deref() {
        Some("all") => None,
        from => Some(from.and_then(|f| f.parse().ok()).unwrap_or(i64::MAX)),
    })
}

/// The messages from before there was `words` get into it, the newest first
/// and in small parts, so nobody waits for all of them.
fn learn_words(db: &Db) {
    let more = db.clone();
    db.later(move |c| {
        let Some(from) = words_from(c)? else { return Ok(()) };
        let tx = c.transaction()?;
        let rows: Vec<i64> = {
            let mut q = tx.prepare_cached("SELECT rowid FROM messages WHERE rowid < ?1 ORDER BY rowid DESC LIMIT ?2")?;
            let rows = q.query_map(params![from, WORDS_AT_ONCE as i64], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if let (Some(last), Some(first)) = (rows.first(), rows.last()) {
            tx.execute("INSERT OR REPLACE INTO words (rowid, text, detail) SELECT rowid, text, detail FROM messages WHERE rowid BETWEEN ?1 AND ?2", params![first, last])?;
        }
        let done = rows.len() < WORDS_AT_ONCE;
        let at = rows.last().filter(|_| !done).map_or("all".to_string(), i64::to_string);
        tx.execute("DELETE FROM marks WHERE kind = 'words'", [])?;
        tx.execute("INSERT INTO marks (kind, id) VALUES ('words', ?1)", params![at])?;
        tx.commit()?;
        if !done {
            learn_words(&more);
        }
        Ok(())
    });
}

/// What `words` is asked for a text: every three letters of it. That also finds
/// rows that have them in other places, so those are looked at again. `None` for
/// a text that is too short for it.
fn letters(needle: &str) -> Option<String> {
    let all: Vec<char> = needle.chars().collect();
    if all.len() < 3 || all.contains(&'\0') {
        return None;
    }
    let mut out: Vec<String> = all.windows(3).take(40).map(|w| format!("\"{}\"", w.iter().collect::<String>().replace('"', "\"\""))).collect();
    out.sort();
    out.dedup();
    Some(out.join(" AND "))
}

fn senders(c: &Connection, chat: &str, count: usize) -> rusqlite::Result<Vec<PersonId>> {
    let mut q = c.prepare_cached(
        "SELECT sender FROM messages WHERE chat = ?1 AND own = 0 AND sender <> '' \
         GROUP BY sender ORDER BY max(time) DESC, max(id) DESC LIMIT ?2",
    )?;
    let rows = q.query_map(params![chat, count as i64], |row| row.get(0))?;
    rows.collect()
}

fn has_column(c: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut q = c.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = q.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAYA: &str = "4915111@s.whatsapp.net";
    const NOOR: &str = "4915222@s.whatsapp.net";
    const GROUP: &str = "120363@g.us";

    /// A new, empty folder for one test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wa-glass-store-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn said(chat: &str, sender: &str, id: &str, time: i64, text: &str) -> Message {
        Message { id: id.into(), chat: chat.into(), sender: sender.into(), time, text: text.into(), ..Message::default() }
    }

    fn mine(chat: &str, id: &str, time: i64, text: &str) -> Message {
        Message { own: true, status: Status::Waiting, ..said(chat, NOOR, id, time, text) }
    }

    fn ids(page: &[Message]) -> Vec<String> {
        page.iter().map(|m| m.id.clone()).collect()
    }

    #[test]
    fn adds_and_pages_in_order() {
        let store = Store::open(&folder("page")).unwrap();
        let mut all = Vec::new();
        for i in 1..=5 {
            all.push(said(MAYA, MAYA, &format!("m{i}"), i * 1000, &format!("line {i}")));
        }
        assert_eq!(store.add(all).unwrap(), 5);

        let newest = store.messages(MAYA, None, 2).unwrap();
        assert_eq!(ids(&newest), ["m4", "m5"]);
        let before = (newest[0].time, newest[0].id.clone());
        assert_eq!(ids(&store.messages(MAYA, Some(before), 2).unwrap()), ["m2", "m3"]);
        assert_eq!(ids(&store.messages(MAYA, Some((2000, "m2".into())), 2).unwrap()), ["m1"]);

        // The chat knows when the last thing was said, without a message of its own.
        let chat = store.chat(MAYA).unwrap().unwrap();
        assert_eq!(chat.last, 5000);
        assert!(!chat.group);
        // Raw comes only with one message.
        assert_eq!(store.message(MAYA, "m3").unwrap().unwrap().text, "line 3");
        assert!(newest[0].raw.is_empty());
        assert!(store.oldest(MAYA).unwrap().unwrap().raw.is_empty());
        assert!(store.message(MAYA, "gone").unwrap().is_none());
    }

    #[test]
    fn same_time_goes_by_id() {
        let store = Store::open(&folder("same")).unwrap();
        let mut all = Vec::new();
        for id in ["b", "c", "a"] {
            all.push(said(MAYA, MAYA, id, 700, id));
        }
        store.add(all).unwrap();
        let page = store.messages(MAYA, None, 3).unwrap();
        assert_eq!(ids(&page), ["a", "b", "c"]);
        assert_eq!(ids(&store.messages(MAYA, Some((700, "c".into())), 3).unwrap()), ["a", "b"]);
        assert_eq!(store.oldest(MAYA).unwrap().unwrap().id, "a");
    }

    #[test]
    fn one_message_twice_keeps_the_best() {
        let store = Store::open(&folder("twice")).unwrap();
        assert_eq!(store.add(vec![said(MAYA, MAYA, "m1", 100, "hi")]).unwrap(), 1);

        // Nothing new is said, so nothing is lost.
        let mut photo = said(MAYA, MAYA, "m1", 100, "");
        photo.kind = Kind::Photo;
        photo.detail = "cat.jpg".into();
        photo.raw = vec![1, 2, 3];
        assert_eq!(store.add(vec![photo]).unwrap(), 0);
        let one = store.message(MAYA, "m1").unwrap().unwrap();
        assert_eq!((one.text.as_str(), one.kind, one.detail.as_str()), ("hi", Kind::Photo, "cat.jpg"));
        assert_eq!(one.raw, vec![1, 2, 3]);

        // A plain text again does not take the photo away.
        assert_eq!(store.add(vec![said(MAYA, MAYA, "m1", 100, "hello")]).unwrap(), 0);
        let one = store.message(MAYA, "m1").unwrap().unwrap();
        assert_eq!((one.text.as_str(), one.kind), ("hello", Kind::Photo));

        // An answer goes in, none takes it away.
        let mut answer = said(MAYA, MAYA, "m1", 100, "");
        answer.quote = Some(Quoted { id: "m0".into(), sender: NOOR.into(), text: "before".into() });
        store.add(vec![answer]).unwrap();
        let one = store.message(MAYA, "m1").unwrap().unwrap();
        assert_eq!(one.quote.unwrap().id, "m0");
        store.add(vec![said(MAYA, MAYA, "m1", 100, "")]).unwrap();
        assert!(store.message(MAYA, "m1").unwrap().unwrap().quote.is_some());

        // The chat keeps the newest time it saw.
        assert_eq!(store.add(vec![said(MAYA, MAYA, "m0", 50, "older")]).unwrap(), 1);
        assert_eq!(store.chat(MAYA).unwrap().unwrap().last, 100);
        assert_eq!(store.messages(MAYA, None, 10).unwrap().len(), 2);
    }

    #[test]
    fn a_status_never_goes_back() {
        let store = Store::open(&folder("status")).unwrap();
        let mut seen = mine(MAYA, "m1", 100, "ok");
        seen.status = Status::Read;
        store.add(vec![seen]).unwrap();

        store.add(vec![mine(MAYA, "m1", 100, "ok")]).unwrap();
        assert_eq!(store.message(MAYA, "m1").unwrap().unwrap().status, Status::Read);

        assert_eq!(store.set_status(MAYA, vec!["m1".into()], Status::Delivered).unwrap(), Vec::<String>::new());
        assert_eq!(store.set_status(MAYA, vec!["m1".into(), "gone".into()], Status::Read).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn a_status_moves_up_and_failed_is_allowed_from_waiting() {
        let store = Store::open(&folder("up")).unwrap();
        store.add(vec![mine(MAYA, "m1", 100, "one"), mine(MAYA, "m2", 200, "two")]).unwrap();

        assert_eq!(store.set_status(MAYA, vec!["m1".into()], Status::Delivered).unwrap(), ["m1"]);
        assert_eq!(store.set_status(MAYA, vec!["m1".into()], Status::Read).unwrap(), ["m1"]);
        assert_eq!(store.message(MAYA, "m1").unwrap().unwrap().status, Status::Read);

        // Waiting to Failed is the one way down.
        assert_eq!(store.set_status(MAYA, vec!["m2".into()], Status::Failed).unwrap(), ["m2"]);
        assert_eq!(store.message(MAYA, "m2").unwrap().unwrap().status, Status::Failed);
        // And up again afterwards.
        assert_eq!(store.set_status(MAYA, vec!["m2".into()], Status::Sent).unwrap(), ["m2"]);
        // Read to Failed is not.
        assert_eq!(store.set_status(MAYA, vec!["m1".into()], Status::Failed).unwrap(), Vec::<String>::new());
        assert_eq!(store.message(MAYA, "m1").unwrap().unwrap().status, Status::Read);

        // The same through add, for a message that waited.
        let mut failed = mine(MAYA, "m3", 300, "three");
        failed.status = Status::Failed;
        store.add(vec![failed]).unwrap();
        assert_eq!(store.message(MAYA, "m3").unwrap().unwrap().status, Status::Failed);
        // A message that failed goes up again when the phone tries once more.
        store.add(vec![mine(MAYA, "m3", 300, "three")]).unwrap();
        assert_eq!(store.message(MAYA, "m3").unwrap().unwrap().status, Status::Waiting);
        assert_eq!(store.set_status(MAYA, vec!["m3".into()], Status::Sent).unwrap(), ["m3"]);
    }

    #[test]
    fn unread_adds_up() {
        let store = Store::open(&folder("unread")).unwrap();
        store
            .add(vec![
                said(MAYA, MAYA, "a", 100, "one"),
                said(MAYA, MAYA, "b", 200, "two"),
                mine(MAYA, "c", 300, "mine"),
                said(NOOR, NOOR, "d", 400, "other chat"),
            ])
            .unwrap();

        assert_eq!(store.add_unread(MAYA, 2).unwrap(), 2);
        assert_eq!(store.add_unread(MAYA, 3).unwrap(), 5);
        assert_eq!(store.add_unread(NOOR, 1).unwrap(), 1);
        assert_eq!(store.unread_total().unwrap(), 6);

        // Mine does not count.
        let newest = store.newest_of_others(MAYA, 5).unwrap();
        assert_eq!(newest, vec![("b".to_string(), MAYA.to_string()), ("a".to_string(), MAYA.to_string())]);
        assert_eq!(store.newest_of_others(MAYA, 1).unwrap().len(), 1);

        assert_eq!(store.recent_senders(MAYA, 5).unwrap(), vec![MAYA.to_string()]);
        assert_eq!(store.recent_senders(NOOR, 5).unwrap(), vec![NOOR.to_string()]);
    }

    #[test]
    fn recent_senders_are_each_once_and_newest_first() {
        let store = Store::open(&folder("senders")).unwrap();
        store
            .add(vec![
                said(GROUP, MAYA, "a", 100, "one"),
                said(GROUP, NOOR, "b", 200, "two"),
                said(GROUP, MAYA, "c", 300, "three"),
                mine(GROUP, "d", 400, "mine"),
            ])
            .unwrap();
        assert_eq!(store.recent_senders(GROUP, 5).unwrap(), vec![MAYA.to_string(), NOOR.to_string()]);
        assert_eq!(store.recent_senders(GROUP, 1).unwrap(), vec![MAYA.to_string()]);
        assert_eq!(store.recent_senders_of(vec![GROUP.into()], 1).unwrap(), vec![(GROUP.to_string(), vec![MAYA.to_string()])]);
    }

    #[test]
    fn drafts_and_reading_wait_their_turn() {
        let store = Store::open(&folder("draft")).unwrap();
        store.add(vec![said(MAYA, MAYA, "a", 100, "one")]).unwrap();
        store.add_unread(MAYA, 4).unwrap();

        store.draft_later(MAYA, "half a sen");
        assert_eq!(store.chat(MAYA).unwrap().unwrap().draft, "half a sen");
        store.read_later(MAYA);
        assert_eq!(store.chat(MAYA).unwrap().unwrap().unread, 0);
        assert_eq!(store.chat(MAYA).unwrap().unwrap().last, 100);
        // A draft makes a chat, too.
        store.draft_later(NOOR, "hey");
        assert_eq!(store.chat(NOOR).unwrap().unwrap().draft, "hey");
    }

    #[test]
    fn chats_without_messages_are_there() {
        let store = Store::open(&folder("chats")).unwrap();
        let change = ChatChange { name: Some("Family".into()), members: Some(4), ..ChatChange::default() };
        store.change_chat(GROUP, true, change).unwrap();
        assert_eq!(store.change_chat(MAYA, false, ChatChange::default()).unwrap().id, MAYA);
        store.add(vec![said(NOOR, NOOR, "a", 900, "hi")]).unwrap();

        let chats = store.chats().unwrap();
        assert_eq!(chats.len(), 3);
        assert_eq!(chats[0].id, NOOR);
        assert!(chats.iter().any(|c| c.id == GROUP && c.group && c.members == 4));

        // What is there stays, `last` only moves forwards.
        let again = store.change_chat(GROUP, false, ChatChange { last: Some(5), ..ChatChange::default() }).unwrap();
        assert_eq!((again.name.as_str(), again.group, again.members, again.last), ("Family", true, 4, 5));
        let later = store.change_chat(GROUP, false, ChatChange { last: Some(50), archived: Some(true), ..ChatChange::default() }).unwrap();
        assert_eq!((later.last, later.archived), (50, true));

        store
            .change_people(vec![
                PersonChange { id: MAYA.into(), name: Some("Maya".into()), ..PersonChange::default() },
                PersonChange { id: NOOR.into(), face: Some(PathBuf::from("faces/noor.png")), ..PersonChange::default() },
            ])
            .unwrap();
        let people = store.people().unwrap();
        assert_eq!(people.len(), 2);
        assert_eq!(people.iter().find(|p| p.id == MAYA).unwrap().title(), "Maya");
        assert_eq!(people.iter().find(|p| p.id == NOOR).unwrap().title(), "Unknown");

        // What is given is written, what is `None` stays.
        store
            .change_people(vec![
                PersonChange { id: MAYA.into(), name: Some("Maya K".into()), phone: Some("4915111".into()), ..PersonChange::default() },
            ])
            .unwrap();
        let maya = store.person(MAYA).unwrap().unwrap();
        assert_eq!(maya.name, "Maya K");
        assert_eq!(maya.phone, "4915111");
        assert_eq!(store.person(NOOR).unwrap().unwrap().face, Some(PathBuf::from("faces/noor.png")));
        assert!(store.person(GROUP).unwrap().is_none());
    }

    #[test]
    fn merges_two_ids_of_one_person() {
        let store = Store::open(&folder("merge")).unwrap();
        let old = "999@lid";
        store
            .add(vec![
                said(old, old, "a", 100, "from the old id"),
                said(old, old, "same", 200, "older copy"),
                said(MAYA, MAYA, "same", 200, "newer copy"),
                said(MAYA, MAYA, "b", 300, "there already"),
            ])
            .unwrap();
        store.add_unread(old, 2).unwrap();
        store.add_unread(MAYA, 3).unwrap();
        store.draft_later(old, "draft in the old id");
        store
            .change_people(vec![PersonChange {
                id: old.into(),
                name: Some("Noor".into()),
                push: Some("n".into()),
                ..PersonChange::default()
            }])
            .unwrap();
        store.change_people(vec![PersonChange { id: MAYA.into(), phone: Some("4915".into()), ..PersonChange::default() }]).unwrap();

        store.mark("hush", old, true).unwrap();
        store.merge(old, MAYA).unwrap();
        assert_eq!(store.marks("hush").unwrap(), vec![MAYA.to_string()]);

        // Every id is still there once, the copy that was there first stays.
        assert_eq!(ids(&store.messages(MAYA, None, 10).unwrap()), ["a", "same", "b"]);
        assert_eq!(store.message(MAYA, "same").unwrap().unwrap().text, "newer copy");
        let chat = store.chat(MAYA).unwrap().unwrap();
        assert_eq!(chat.unread, 5);
        assert_eq!(chat.draft, "draft in the old id");
        assert_eq!(chat.last, 300);
        assert!(store.chat(old).unwrap().is_none());
        // Nobody says the old id any more.
        assert_eq!(store.recent_senders(MAYA, 5).unwrap(), vec![MAYA.to_string()]);
        // The person is filled where it is empty, and there once.
        let person = store.person(MAYA).unwrap().unwrap();
        assert_eq!((person.name.as_str(), person.push.as_str(), person.phone.as_str()), ("Noor", "n", "4915"));
        assert!(store.person(old).unwrap().is_none());
        assert_eq!(store.unread_total().unwrap(), 5);
        // Merging into itself changes nothing.
        store.merge(MAYA, MAYA).unwrap();
        assert_eq!(store.messages(MAYA, None, 10).unwrap().len(), 3);
    }

    #[test]
    fn merge_keeps_a_draft_that_is_there() {
        let store = Store::open(&folder("merge-draft")).unwrap();
        store.add(vec![said("old@s.whatsapp.net", MAYA, "a", 100, "one")]).unwrap();
        store.draft_later("old@s.whatsapp.net", "old words");
        store.draft_later(MAYA, "new words");
        store.merge("old@s.whatsapp.net", MAYA).unwrap();
        assert_eq!(store.chat(MAYA).unwrap().unwrap().draft, "new words");
        assert_eq!(store.messages(MAYA, None, 5).unwrap().len(), 1);
    }

    #[test]
    fn files_are_found_after_the_folder_was_moved() {
        let folder = folder("moved").join("Dätä").join("accounts").join("account-7");
        let store = Store::open(&folder).unwrap();
        store.add(["a", "b", "c", "d"].map(|id| said(MAYA, MAYA, id, 1, "")).to_vec()).unwrap();
        let here = folder.join("media").join("b.jpg");
        store.set_file(MAYA, "a", Path::new(r"E:\Öld\Data\Accounts\account-7\media\a.jpg")).unwrap();
        store.set_file(MAYA, "b", &here).unwrap();
        // Something else, and another account whose name only starts the same.
        store.set_file(MAYA, "c", Path::new(r"E:\photos\c.jpg")).unwrap();
        store.set_file(MAYA, "d", Path::new(r"E:\Data\accounts\account-77\media\d.jpg")).unwrap();
        store.change_people(vec![PersonChange { id: MAYA.into(), face: Some(r"E:\Data\accounts\account-7\faces\m.jpg".into()), ..PersonChange::default() }]).unwrap();
        store.db.ask(|c| c.execute("UPDATE chats SET wall = ?1", params![r"E:\Data\accounts\account-7\walls\w.jpg"])).unwrap();
        let file = |id: &str| store.message(MAYA, id).unwrap().unwrap().media.unwrap().file.unwrap();
        // The second time nothing is left to do.
        for _ in 0..2 {
            store.settle(&folder).unwrap();
            assert_eq!(file("a"), folder.join("media").join("a.jpg"));
            assert_eq!(file("b"), here);
            assert_eq!(file("c"), PathBuf::from(r"E:\photos\c.jpg"));
            assert_eq!(file("d"), PathBuf::from(r"E:\Data\accounts\account-77\media\d.jpg"));
            assert_eq!(store.person(MAYA).unwrap().unwrap().face, Some(folder.join("faces").join("m.jpg")));
            assert_eq!(PathBuf::from(store.chat(MAYA).unwrap().unwrap().wall), folder.join("walls").join("w.jpg"));
            std::fs::remove_file(folder.join("place.txt")).unwrap();
        }
    }

    #[test]
    fn reopening_the_file_keeps_everything() {
        let dir = folder("reopen");
        {
            let store = Store::open(&dir).unwrap();
            store
                .add(vec![
                    said(MAYA, MAYA, "a", 100, "one"),
                    mine(MAYA, "b", 200, "two"),
                    said(NOOR, NOOR, "c", 300, "three"),
                ])
                .unwrap();
            store.set_status(MAYA, vec!["b".into()], Status::Delivered).unwrap();
            store.add_unread(NOOR, 1).unwrap();
            store.draft_later(NOOR, "later");
            store
                .change_people(vec![PersonChange { id: MAYA.into(), push: Some("Maya".into()), ..PersonChange::default() }])
                .unwrap();
        }
        // Give the database thread a moment to close the file.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let store = Store::open(&dir).unwrap();
        assert_eq!(store.chats().unwrap().len(), 2);
        assert_eq!(store.messages(MAYA, None, 10).unwrap().len(), 2);
        assert_eq!(store.message(MAYA, "b").unwrap().unwrap().status, Status::Delivered);
        assert_eq!(store.chat(NOOR).unwrap().unwrap().draft, "later");
        assert_eq!(store.unread_total().unwrap(), 1);
        assert_eq!(store.person(MAYA).unwrap().unwrap().title(), "Maya");
        assert_eq!(store.oldest(NOOR).unwrap().unwrap().id, "c");
    }

    #[test]
    fn channels_status_calls_and_room() {
        let store = Store::open(&folder("stage4")).unwrap();
        let channel = "77@newsletter";
        let poll = Message { kind: Kind::Poll, more: More::Poll { options: vec!["a".into(), "b".into()], most: 1, right: None, by: String::new() }, ..said(channel, channel, "5", 10, "") };
        let post = said(STATUS, MAYA, "s", 20, "a day at the lake");
        store.add(vec![poll, post, said(MAYA, MAYA, "x", 30, "the lake")]).unwrap();
        // Status posts are in no list of chats, and are not found by search.
        assert!(store.chats().unwrap().iter().all(|c| c.id != STATUS));
        assert_eq!(ids(&store.search("lake", None, 10).unwrap()), ["x"]);
        // Counts may also get smaller, and yours stands beside them.
        store.count(channel, "5", vec![("👍".into(), 40)], vec![(0, 3), (1, 9)]).unwrap();
        store.react(channel, "5", MAYA, "👍", 1).unwrap();
        store.count(channel, "5", vec![("👍".into(), 12)], vec![(0, 4), (1, 9)]).unwrap();
        let m = store.message(channel, "5").unwrap().unwrap();
        assert_eq!(m.reactions.iter().map(|r| (r.who.as_str(), r.count)).collect::<Vec<_>>(), [(MAYA, 0), ("", 12)]);
        assert_eq!((m.chose(0), m.chose(1)), (4, 9));
        store.add_unread(channel, 3).unwrap();
        assert_eq!(store.unread_total().unwrap(), 0);

        store.mark("hush", NOOR, true).unwrap();
        store.mark("hush", NOOR, true).unwrap();
        assert_eq!(store.marks("hush").unwrap(), [NOOR]);
        store.mark("hush", NOOR, false).unwrap();
        assert!(store.marks("hush").unwrap().is_empty());

        let ring = Call { id: "c".into(), who: MAYA.into(), time: 100, ..Default::default() };
        store.call(ring.clone()).unwrap();
        store.call(Call { long: 65, ended: Ended::Talked, ..ring.clone() }).unwrap();
        // The phone says it once more, later.
        store.call(Call { ended: Ended::Missed, ..ring }).unwrap();
        let all = store.calls(10).unwrap();
        assert_eq!((all.len(), all[0].long, all[0].ended), (1, 65, Ended::Talked));

        let file = |id: &str, size: u64| Message { kind: Kind::File, media: Some(Media { size, file: Some(format!("C:/x/{id}").into()), ..Default::default() }), ..said(MAYA, MAYA, id, 50, "") };
        store.add(vec![file("small", 5), file("large", 500)]).unwrap();
        assert_eq!(store.rooms().unwrap(), [Room { chat: MAYA.into(), bytes: 505, files: 2 }]);
        assert_eq!(ids(&store.largest("", 1).unwrap()), ["large"]);
        assert_eq!(store.free(MAYA, Some(vec!["large".into()])).unwrap(), [PathBuf::from("C:/x/large")]);
        assert_eq!(ids(&store.largest(MAYA, 9).unwrap()), ["small"]);
        assert!(store.message(MAYA, "large").unwrap().unwrap().media.unwrap().file.is_none());

        assert!(!store.chat(MAYA).unwrap().unwrap().locked);
        assert!(store.change_chat(MAYA, false, ChatChange { locked: Some(true), ..Default::default() }).unwrap().locked);
        assert!(store.chats().unwrap().iter().any(|c| c.locked));
    }

    #[test]
    fn twenty_thousand_messages_are_quick() {
        let store = Store::open(&folder("speed")).unwrap();
        let mut all = Vec::with_capacity(20_000);
        for i in 0..20_000i64 {
            all.push(said(MAYA, MAYA, &format!("m{i:05}"), 1_700_000_000_000 + i, &format!("message {i}")));
        }
        let start = std::time::Instant::now();
        assert_eq!(store.add(all).unwrap(), 20_000);
        let took = start.elapsed();
        // A third of a second on a PC of its own, words of the search included. The rest is for a busy one.
        assert!(took < std::time::Duration::from_secs(10), "20,000 messages took {took:?}");

        let page = store.messages(MAYA, None, 50).unwrap();
        assert_eq!(page.len(), 50);
        assert_eq!(page[0].id, "m19950");
        assert_eq!(page[49].id, "m19999");
        let older = store.messages(MAYA, Some((page[0].time, page[0].id.clone())), 50).unwrap();
        assert_eq!(older[49].id, "m19949");
        assert_eq!(store.chat(MAYA).unwrap().unwrap().last, 1_700_000_000_000 + 19_999);
    }

    #[test]
    fn a_group_is_a_group_from_its_first_message() {
        let dir = std::env::temp_dir().join(format!("wa-glass-group-{}", std::process::id()));
        let store = Store::open(&dir).unwrap();
        store.add(vec![Message { id: "a".into(), chat: "1-2@g.us".into(), sender: MAYA.into(), ..Default::default() }]).unwrap();
        assert!(store.chat("1-2@g.us").unwrap().unwrap().group);
        store.add(vec![Message { id: "a".into(), chat: MAYA.into(), sender: MAYA.into(), ..Default::default() }]).unwrap();
        assert!(!store.chat(MAYA).unwrap().unwrap().group);
    }

    #[test]
    fn readable_later_deleted_and_never_sent() {
        let dir = std::env::temp_dir().join(format!("wa-glass-later-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        let m = Message { id: "a".into(), chat: MAYA.into(), sender: MAYA.into(), kind: Kind::Other, ..Default::default() };
        store.add(vec![m.clone()]).unwrap();
        store.add(vec![Message { kind: Kind::Text, text: "Hi".into(), raw: vec![1], ..m }]).unwrap();
        let now = store.message(MAYA, "a").unwrap().unwrap();
        assert_eq!((now.kind, now.text.as_str()), (Kind::Text, "Hi"));
        store.forget(MAYA, "a").unwrap();
        let now = store.message(MAYA, "a").unwrap().unwrap();
        assert_eq!((now.kind, now.text.as_str(), now.raw.len()), (Kind::Deleted, "", 0));
        store.add(vec![Message { id: "b".into(), chat: MAYA.into(), own: true, ..Default::default() }]).unwrap();
        assert_eq!(store.waiting().unwrap().len(), 1);
        store.set_status(MAYA, vec!["b".into()], Status::Sent).unwrap();
        assert!(store.waiting().unwrap().is_empty());
    }

    #[test]
    fn everybody_of_a_group_has_it() {
        let dir = std::env::temp_dir().join(format!("wa-glass-receipts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir).unwrap();
        let ask = |who: &str, status| store.receipt("1-2@g.us", vec!["a".into()], who, status, 2, 7).unwrap().len();
        assert_eq!(ask(MAYA, Status::Read), 0);
        assert_eq!(ask(MAYA, Status::Read), 0);
        // Who read it has it, too.
        assert_eq!(ask(NOOR, Status::Delivered), 1);
        assert_eq!(ask(NOOR, Status::Read), 1);
    }

    // ----- what version 2 added -----

    /// The tables of version 1, as the app made them then.
    const OLD_SCHEMA: &str = "
CREATE TABLE chats (
    id TEXT PRIMARY KEY NOT NULL,
    is_group INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL DEFAULT '',
    unread INTEGER NOT NULL DEFAULT 0,
    draft TEXT NOT NULL DEFAULT '',
    last INTEGER NOT NULL DEFAULT 0,
    members INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    complete INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE messages (
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    sender TEXT NOT NULL DEFAULT '',
    own INTEGER NOT NULL DEFAULT 0,
    time INTEGER NOT NULL DEFAULT 0,
    kind INTEGER NOT NULL DEFAULT 0,
    text TEXT NOT NULL DEFAULT '',
    detail TEXT NOT NULL DEFAULT '',
    quote_id TEXT NOT NULL DEFAULT '',
    quote_sender TEXT NOT NULL DEFAULT '',
    quote_text TEXT NOT NULL DEFAULT '',
    forwarded INTEGER NOT NULL DEFAULT 0,
    status INTEGER NOT NULL DEFAULT 0,
    raw BLOB,
    PRIMARY KEY (chat, id)
);
CREATE INDEX messages_by_time ON messages (chat, time, id);
CREATE TABLE people (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    push TEXT NOT NULL DEFAULT '',
    phone TEXT NOT NULL DEFAULT '',
    face TEXT
);
CREATE TABLE receipts (
    chat TEXT NOT NULL,
    id TEXT NOT NULL,
    who TEXT NOT NULL,
    status INTEGER NOT NULL,
    PRIMARY KEY (chat, id, who)
) WITHOUT ROWID;
";

    /// A file the app of version 1 left behind, with rows in it.
    fn old_file(dir: &Path) {
        let c = rusqlite::Connection::open(dir.join("messages.db")).unwrap();
        c.execute_batch(&format!("BEGIN; {OLD_SCHEMA}; PRAGMA user_version = 1; COMMIT;")).unwrap();
        c.execute(
            "INSERT INTO chats (id, name, unread, last) VALUES (?1, 'Maya', 2, 2000)",
            params![MAYA],
        )
        .unwrap();
        c.execute(
            "INSERT INTO messages (chat, id, sender, time, kind, text) VALUES (?1, 'old1', ?1, 1000, 0, 'from before')",
            params![MAYA],
        )
        .unwrap();
        c.execute(
            "INSERT INTO messages (chat, id, sender, time, kind, text, detail) VALUES (?1, 'old2', ?1, 2000, 4, '', 'a file')",
            params![MAYA],
        )
        .unwrap();
        c.execute("INSERT INTO receipts (chat, id, who, status) VALUES (?1, 'old1', ?2, 4)", params![MAYA, NOOR])
            .unwrap();
    }

    #[test]
    fn an_old_file_keeps_its_rows_and_learns_the_new_things() {
        let dir = folder("old");
        old_file(&dir);

        let store = Store::open(&dir).unwrap();
        // Everything that was there is still there.
        assert_eq!(ids(&store.messages(MAYA, None, 10).unwrap()), ["old1", "old2"]);
        let chat = store.chat(MAYA).unwrap().unwrap();
        assert_eq!((chat.name.as_str(), chat.unread, chat.last), ("Maya", 2, 2000));
        assert_eq!((chat.pinned, chat.muted, chat.marked), (false, 0, false));
        let one = store.message(MAYA, "old1").unwrap().unwrap();
        assert_eq!(one.text, "from before");
        assert!(!one.edited && !one.starred && one.media.is_none() && one.reactions.is_empty());
        assert_eq!(store.oldest(MAYA).unwrap().unwrap().id, "old1");
        assert_eq!(store.message(MAYA, "old2").unwrap().unwrap().kind, Kind::File);

        // And everything new works on the old rows.
        store.star(MAYA, "old1", true).unwrap();
        store.react(MAYA, "old1", NOOR, "like", 5000).unwrap();
        store.set_file(MAYA, "old2", Path::new("files/old2.pdf")).unwrap();
        let change = ChatChange { pinned: Some(true), muted: Some(i64::MAX), marked: Some(true), ..ChatChange::default() };
        let chat = store.change_chat(MAYA, false, change).unwrap();
        assert_eq!((chat.pinned, chat.muted, chat.marked), (true, i64::MAX, true));
        assert_eq!(ids(&store.starred(5).unwrap()), ["old1"]);
        assert_eq!(ids(&store.files(MAYA, 5).unwrap()), ["old2"]);
        assert_eq!(ids(&store.search("BEFORE", None, 5).unwrap()), ["old1"]);
        assert_eq!(store.message(MAYA, "old1").unwrap().unwrap().reactions.len(), 1);
        assert_eq!(store.receipt(MAYA, vec!["old1".into()], NOOR, Status::Read, 1, 7).unwrap(), ["old1"]);

        // Opened once more, nothing is added twice and nothing is lost.
        drop(store);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let again = Store::open(&dir).unwrap();
        assert_eq!(ids(&again.messages(MAYA, None, 10).unwrap()), ["old1", "old2"]);
        assert_eq!(again.message(MAYA, "old1").unwrap().unwrap().reactions.len(), 1);
        assert_eq!(again.chat(MAYA).unwrap().unwrap().muted, i64::MAX);
        drop(again);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let third = Store::open(&dir).unwrap();
        assert_eq!(ids(&third.starred(5).unwrap()), ["old1"]);
        assert_eq!(third.message(MAYA, "old2").unwrap().unwrap().media.unwrap().file, Some(PathBuf::from("files/old2.pdf")));
    }

    fn photo_of(id: &str, time: i64) -> Message {
        let media = Media {
            mime: "image/jpeg".into(),
            size: 4321,
            width: 800,
            height: 600,
            preview: vec![1, 2, 3],
            file: None,
        };
        Message { kind: Kind::Photo, detail: "cat.jpg".into(), media: Some(media), ..said(MAYA, MAYA, id, time, "a cat") }
    }

    #[test]
    fn a_message_keeps_its_media_and_its_flags() {
        let store = Store::open(&folder("media")).unwrap();
        let mut first = photo_of("m1", 100);
        first.edited = true;
        store.add(vec![first]).unwrap();

        let one = store.message(MAYA, "m1").unwrap().unwrap();
        let media = one.media.clone().unwrap();
        assert_eq!((media.mime.as_str(), media.size, media.width, media.height), ("image/jpeg", 4321, 800, 600));
        assert_eq!((media.preview, media.file), (vec![1, 2, 3], None));
        assert!(one.edited);
        assert!(!one.starred);

        // What is already here is neither taken back nor lost.
        store.set_file(MAYA, "m1", Path::new("files/cat.jpg")).unwrap();
        store.star(MAYA, "m1", true).unwrap();
        store.add(vec![said(MAYA, MAYA, "m1", 100, "")]).unwrap();
        let one = store.message(MAYA, "m1").unwrap().unwrap();
        assert!(one.edited);
        assert!(one.starred);
        assert_eq!(one.media.unwrap().file, Some(PathBuf::from("files/cat.jpg")));

        // A copy without a file keeps the file that is here, and an edit stays one.
        let mut again = photo_of("m1", 100);
        again.edited = false;
        store.add(vec![again]).unwrap();
        let one = store.message(MAYA, "m1").unwrap().unwrap();
        assert!(one.edited);
        assert!(one.starred);
        assert_eq!(one.media.unwrap().file, Some(PathBuf::from("files/cat.jpg")));

        // `add` reads nothing of the reactions of a message.
        let mut nosy = said(NOOR, NOOR, "n1", 200, "kept");
        nosy.starred = true;
        nosy.reactions = vec![Reaction { who: MAYA.into(), emoji: "like".into(), time: 10, count: 0 }];
        store.add(vec![nosy]).unwrap();
        let one = store.message(NOOR, "n1").unwrap().unwrap();
        assert!(one.starred);
        assert!(one.reactions.is_empty());
        // A star is not taken away by `add` either.
        store.add(vec![said(NOOR, NOOR, "n1", 200, "kept")]).unwrap();
        assert!(store.message(NOOR, "n1").unwrap().unwrap().starred);

        // A page and the oldest message have the media, too.
        assert_eq!(store.messages(MAYA, None, 10).unwrap()[0].media.clone().unwrap().mime, "image/jpeg");
        assert_eq!(store.oldest(MAYA).unwrap().unwrap().media.unwrap().size, 4321);
    }

    #[test]
    fn a_reaction_is_one_for_each_person() {
        let store = Store::open(&folder("react")).unwrap();
        store.add(vec![said(MAYA, MAYA, "m1", 100, "hi")]).unwrap();
        // A message that is not here gets nothing.
        assert!(store.react(MAYA, "gone", NOOR, "like", 10).unwrap().is_empty());

        let all = store.react(MAYA, "m1", NOOR, "like", 10).unwrap();
        assert_eq!(all, vec![Reaction { who: NOOR.into(), emoji: "like".into(), time: 10, count: 0 }]);

        // The same person changes it and is still there once.
        let all = store.react(MAYA, "m1", NOOR, "love", 20).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].emoji, "love");

        // An older time than the one that is there is ignored.
        let all = store.react(MAYA, "m1", NOOR, "like", 15).unwrap();
        assert_eq!((all[0].emoji.as_str(), all[0].time), ("love", 20));

        // Oldest first, and at the same time by who.
        store.react(MAYA, "m1", MAYA, "love", 5).unwrap();
        let all = store.react(MAYA, "m1", GROUP, "wow", 20).unwrap();
        assert_eq!(all.iter().map(|r| r.who.as_str()).collect::<Vec<_>>(), [MAYA, GROUP, NOOR]);
        assert_eq!(store.messages(MAYA, None, 10).unwrap()[0].reactions, all);

        // A newer empty emoji takes it back, an older one does not.
        let left = store.react(MAYA, "m1", NOOR, "", 25).unwrap();
        assert_eq!(left.len(), 2);
        assert!(left.iter().all(|r| r.who != NOOR));
        store.react(MAYA, "m1", NOOR, "like", 30).unwrap();
        assert_eq!(store.react(MAYA, "m1", NOOR, "", 10).unwrap().len(), 3);
    }

    #[test]
    fn what_still_has_to_go_keeps_its_file_and_locked_chats_do_not_count() {
        let store = Store::open(&folder("still-to-go")).unwrap();
        store.add(vec![mine(MAYA, "waits", 100, "a film")]).unwrap();
        let file = PathBuf::from("C:/x/film.mp4");
        store.set_file(MAYA, "waits", &file).unwrap();
        assert!(store.largest(MAYA, 9).unwrap().is_empty());
        assert!(store.free(MAYA, None).unwrap().is_empty());
        store.set_status(MAYA, vec!["waits".into()], Status::Sent).unwrap();
        assert_eq!(store.free(MAYA, None).unwrap(), [file]);

        store.add_unread(MAYA, 3).unwrap();
        assert_eq!(store.unread_total().unwrap(), 3);
        store.change_chat(MAYA, false, ChatChange { locked: Some(true), ..Default::default() }).unwrap();
        assert_eq!(store.unread_total().unwrap(), 0);
    }

    #[test]
    fn waiting_and_merging_carry_their_reactions() {
        let store = Store::open(&folder("react-more")).unwrap();
        store.add(vec![mine(MAYA, "m1", 100, "on its way")]).unwrap();
        store.react(MAYA, "m1", NOOR, "like", 10).unwrap();
        let waiting = store.waiting().unwrap();
        assert_eq!(waiting[0].reactions, vec![Reaction { who: NOOR.into(), emoji: "like".into(), time: 10, count: 0 }]);

        // Two ids of one person: what they put on a message comes along.
        let old = "999@lid";
        store.add(vec![said(old, old, "a", 200, "from the old id"), said(MAYA, MAYA, "b", 300, "there already")]).unwrap();
        store.react(old, "a", old, "love", 20).unwrap();
        store.react(old, "a", MAYA, "wow", 30).unwrap();
        store.react(MAYA, "b", NOOR, "love", 40).unwrap();
        store.react(MAYA, "b", old, "wow", 50).unwrap();

        store.merge(old, MAYA).unwrap();

        // One person keeps one emoji on a message: the newer one.
        let a = store.message(MAYA, "a").unwrap().unwrap();
        assert_eq!(a.reactions.len(), 1);
        assert_eq!((a.reactions[0].who.as_str(), a.reactions[0].emoji.as_str()), (MAYA, "wow"));
        let b = store.message(MAYA, "b").unwrap().unwrap();
        assert_eq!(b.reactions.iter().map(|r| r.who.as_str()).collect::<Vec<_>>(), [NOOR, MAYA]);
        // Nobody says the old id any more.
        assert!(store.chats().unwrap().iter().all(|c| c.id != old));
    }

    #[test]
    fn search_is_the_same_in_big_and_small_letters() {
        let store = Store::open(&folder("search")).unwrap();
        let mut deleted = said(MAYA, MAYA, "d1", 500, "Grüße, this is deleted");
        deleted.kind = Kind::Deleted;
        store
            .add(vec![
                said(MAYA, MAYA, "a1", 100, "Grüße aus Köln"),
                said(MAYA, MAYA, "a2", 200, "The CAFÉ is open"),
                said(MAYA, MAYA, "a3", 300, "Привет, мир"),
                Message { kind: Kind::File, detail: "Köln-report.pdf".into(), ..said(NOOR, NOOR, "a4", 400, "") },
                deleted,
            ])
            .unwrap();

        // An umlaut, an accent and Cyrillic, said large or small.
        assert_eq!(ids(&store.search("GRÜ", None, 10).unwrap()), ["a1"]);
        assert_eq!(ids(&store.search("grüße aus", None, 10).unwrap()), ["a1"]);
        assert_eq!(ids(&store.search("café", None, 10).unwrap()), ["a2"]);
        assert_eq!(ids(&store.search("CAFÉ", None, 10).unwrap()), ["a2"]);
        assert_eq!(ids(&store.search("ПРИВЕТ", None, 10).unwrap()), ["a3"]);
        assert_eq!(ids(&store.search("привет", None, 10).unwrap()), ["a3"]);
        // The name of a file is looked at, too.
        assert_eq!(ids(&store.search("KÖLN-REPORT", None, 10).unwrap()), ["a4"]);
        // Newest first, one chat only when it is given, and `count` at most.
        assert_eq!(ids(&store.search("k", None, 10).unwrap()), ["a4", "a1"]);
        assert_eq!(ids(&store.search("k", Some(MAYA), 10).unwrap()), ["a1"]);
        assert_eq!(store.search("k", None, 1).unwrap().len(), 1);
        // A message that was deleted says nothing.
        assert!(store.search("this is deleted", None, 10).unwrap().is_empty());
        assert_eq!(ids(&store.search("Grüße", None, 10).unwrap()), ["a1"]);
        // Nothing, and nothing that could break the database.
        assert!(store.search("", None, 10).unwrap().is_empty());
        assert!(store.search("   ", None, 10).unwrap().is_empty());
        assert!(store.search("%", None, 10).unwrap().is_empty());
        assert!(store.search("' OR 1 = 1 --", None, 10).unwrap().is_empty());
        assert!(store.search("k", None, 0).unwrap().is_empty());

        // A page of results has its reactions.
        store.react(MAYA, "a2", NOOR, "like", 10).unwrap();
        assert_eq!(store.search("café", None, 10).unwrap()[0].reactions.len(), 1);
    }

    /// With `words` the same is found as without, also for messages from before
    /// it was there, and after they were changed or taken out.
    #[test]
    fn a_quick_search_finds_the_same() {
        let dir = folder("words");
        let store = Store::open(&dir).unwrap();
        let some = ["Gr\u{fc}\u{df}e aus K\u{f6}ln", "GR\u{dc}NE Wiese", "\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442} Maya", "she said \"no no\" twice", "100% sure", "nonono", "a_b", "ab cab", "Hello \u{1f600}\u{1f600}\u{1f600}", "\u{4f60}\u{597d}\u{4e16}\u{754c}"];
        let all: Vec<Message> = (0..5000).map(|n| said(if n % 3 == 0 { GROUP } else { MAYA }, MAYA, &format!("w{n:05}"), n, &format!("{} {n}", some[n as usize % some.len()]))).collect();
        store.add(all).unwrap();
        // As a file of an older app has it.
        store.db.ask(|c| c.execute_batch("DROP TRIGGER words_new; DROP TRIGGER words_gone; DROP TRIGGER words_changed; DROP TABLE words; DELETE FROM marks WHERE kind = 'words'")).unwrap();
        drop(store);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let store = Store::open(&dir).unwrap();
        while store.db.ask(|c| words_from(c)).unwrap().is_some() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        store.add(vec![Message { edited: true, ..said(MAYA, MAYA, "w04999", 4999, "changed to zebra") }]).unwrap();
        store.add(vec![said(MAYA, MAYA, "new", 9000, "another Zebra, and gr\u{fc}ne")]).unwrap();
        store.forget(MAYA, "w04990").unwrap();
        let try_all = |store: &Store| -> Vec<Vec<String>> {
            let mut out = Vec::new();
            for what in ["gr\u{fc}", "GR\u{dc}\u{df}E", "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442}", "no no", "\"no", "0% s", "nono", "a_b", "b cab", "\u{1f600}\u{1f600}\u{1f600}", "\u{4f60}\u{597d}\u{4e16}", "zebra", "499", "AND", "no* OR", "changed to zebra", "ab"] {
                for chat in [None, Some(MAYA), Some(GROUP)] {
                    for count in [7, 10_000] {
                        out.push(store.search(what, chat, count).unwrap().iter().map(|m| m.id.clone()).collect());
                    }
                }
            }
            out
        };
        let quick = try_all(&store);
        // Without it, every message is looked at.
        store.db.ask(|c| c.execute("DELETE FROM marks WHERE kind = 'words'", [])).unwrap();
        assert_eq!(quick, try_all(&store));
        assert!(quick.iter().filter(|q| !q.is_empty()).count() > 60);
    }

    #[test]
    fn what_ends_is_found_without_looking_at_all() {
        let store = Store::open(&folder("ends")).unwrap();
        let how: String = store.db.ask(|c| c.query_row("EXPLAIN QUERY PLAN SELECT chat, id FROM messages WHERE expires > 0 AND expires <= ?1", params![5], |r| r.get(3))).unwrap();
        assert!(how.contains("messages_by_end"), "{how}");
    }

    #[test]
    fn what_just_came_counts_once() {
        let store = Store::open(&folder("news")).unwrap();
        assert!(store.add_news(said(MAYA, MAYA, "a", 5, "Hi"), true).unwrap());
        assert!(!store.add_news(said(MAYA, MAYA, "a", 5, "Hi"), true).unwrap());
        assert!(store.add_news(said(MAYA, MAYA, "b", 6, "Ho"), false).unwrap());
        assert_eq!(store.chat(MAYA).unwrap().unwrap().unread, 1);
    }

    #[test]
    fn search_of_twenty_thousand_is_quick() {
        let store = Store::open(&folder("search-speed")).unwrap();
        let mut all = Vec::with_capacity(20_000);
        for i in 0..20_000i64 {
            let text = if i % 1000 == 0 { format!("message {i} with a needle") } else { format!("message {i}") };
            all.push(said(MAYA, MAYA, &format!("m{i:05}"), 1_700_000_000_000 + i, &text));
        }
        store.add(all).unwrap();

        // The worst case finds nothing and sifts all of them.
        let start = std::time::Instant::now();
        assert!(store.search("nothing at all like this", None, 20).unwrap().is_empty());
        let took = start.elapsed();
        assert!(took < std::time::Duration::from_millis(300), "searching 20,000 messages took {took:?}");

        // What is found comes newest first.
        assert_eq!(ids(&store.search("NEEDLE", None, 5).unwrap()), ["m19000", "m18000", "m17000", "m16000", "m15000"]);
    }

    #[test]
    fn stars_files_and_taking_a_message_away() {
        let store = Store::open(&folder("stars")).unwrap();
        let mut video = said(MAYA, MAYA, "v1", 200, "");
        video.kind = Kind::Video;
        let mut doc = said(MAYA, MAYA, "f1", 300, "");
        doc.kind = Kind::File;
        let mut voice = said(MAYA, MAYA, "w1", 400, "");
        voice.kind = Kind::Voice;
        let mut sticker = said(MAYA, MAYA, "s1", 450, "");
        sticker.kind = Kind::Sticker;
        store
            .add(vec![photo_of("p1", 100), video, doc, voice, sticker, said(NOOR, NOOR, "x1", 500, "elsewhere")])
            .unwrap();

        // Photos, videos and files of one chat, newest first.
        assert_eq!(ids(&store.files(MAYA, 10).unwrap()), ["f1", "v1", "p1"]);
        assert_eq!(ids(&store.files(MAYA, 2).unwrap()), ["f1", "v1"]);
        assert!(store.files(NOOR, 10).unwrap().is_empty());

        store.star(MAYA, "v1", true).unwrap();
        store.star(NOOR, "x1", true).unwrap();
        assert_eq!(ids(&store.starred(10).unwrap()), ["x1", "v1"]);
        assert_eq!(ids(&store.starred(1).unwrap()), ["x1"]);
        store.star(MAYA, "v1", false).unwrap();
        assert_eq!(ids(&store.starred(10).unwrap()), ["x1"]);
        // What is not there changes nothing.
        store.star(MAYA, "gone", true).unwrap();
        store.set_file(MAYA, "gone", Path::new("files/none")).unwrap();

        // The row, its reactions and its receipts go.
        store.receipt(MAYA, vec!["v1".into()], NOOR, Status::Read, 0, 7).unwrap();
        store.react(MAYA, "v1", NOOR, "like", 10).unwrap();
        store.remove(MAYA, "v1").unwrap();
        assert!(store.message(MAYA, "v1").unwrap().is_none());
        assert!(store.react(MAYA, "v1", MAYA, "like", 20).unwrap().is_empty());
        // Nobody has it any more, so it is asked for again.
        assert_eq!(store.receipt(MAYA, vec!["v1".into()], MAYA, Status::Read, 1, 7).unwrap(), ["v1"]);

        // Forgetting takes the file, the reactions, the star and the edit away.
        store.set_file(MAYA, "f1", Path::new("files/a.pdf")).unwrap();
        store.star(MAYA, "f1", true).unwrap();
        store.react(MAYA, "f1", NOOR, "like", 10).unwrap();
        let mut changed = said(MAYA, MAYA, "f1", 300, "new words");
        changed.edited = true;
        store.add(vec![changed]).unwrap();
        store.forget(MAYA, "f1").unwrap();
        let one = store.message(MAYA, "f1").unwrap().unwrap();
        assert_eq!((one.kind, one.edited, one.starred), (Kind::Deleted, false, false));
        assert!(one.media.is_none());
        assert!(one.reactions.is_empty());
        assert!(store.files(MAYA, 10).unwrap().iter().all(|m| m.id != "f1"));
        assert!(store.starred(10).unwrap().iter().all(|m| m.id != "f1"));
    }

    #[test]
    fn links_and_stars_of_one_chat() {
        let store = Store::open(&folder("links")).unwrap();
        store
            .add(vec![
                said(MAYA, MAYA, "l1", 100, "the ridge is here: https://example.com/ridge"),
                said(MAYA, MAYA, "l2", 200, "no link in this one"),
                said(MAYA, MAYA, "l3", 300, "old website: www.example.org"),
                said(MAYA, MAYA, "l4", 400, "plain http://works too"),
                said(MAYA, MAYA, "l5", 500, "a mail is not a link: hi@example.com"),
                said(NOOR, NOOR, "l6", 600, "https://elsewhere.example"),
            ])
            .unwrap();

        // The links of one chat only, newest first.
        assert_eq!(ids(&store.links(MAYA, 10).unwrap()), ["l4", "l3", "l1"]);
        assert_eq!(ids(&store.links(MAYA, 2).unwrap()), ["l4", "l3"]);
        assert_eq!(ids(&store.links(NOOR, 10).unwrap()), ["l6"]);
        assert!(store.links(GROUP, 10).unwrap().is_empty());
        // A message that was deleted is no link any more.
        store.forget(MAYA, "l4").unwrap();
        assert_eq!(ids(&store.links(MAYA, 10).unwrap()), ["l3", "l1"]);

        // The stars of one chat only.
        store.star(MAYA, "l1", true).unwrap();
        store.star(MAYA, "l2", true).unwrap();
        store.star(NOOR, "l6", true).unwrap();
        assert_eq!(ids(&store.starred_in(MAYA, 10).unwrap()), ["l2", "l1"]);
        assert_eq!(ids(&store.starred_in(MAYA, 1).unwrap()), ["l2"]);
        assert_eq!(ids(&store.starred_in(NOOR, 10).unwrap()), ["l6"]);
        assert!(store.starred_in(GROUP, 10).unwrap().is_empty());
        store.star(MAYA, "l1", false).unwrap();
        assert_eq!(ids(&store.starred_in(MAYA, 10).unwrap()), ["l2"]);
    }

    #[test]
    fn a_chat_can_be_pinned_muted_and_marked() {
        let store = Store::open(&folder("pin")).unwrap();
        store.add(vec![said(MAYA, MAYA, "a", 100, "one")]).unwrap();
        let change = ChatChange { pinned: Some(true), muted: Some(1_700_000_000_000), marked: Some(true), ..ChatChange::default() };
        let chat = store.change_chat(MAYA, false, change).unwrap();
        assert_eq!((chat.pinned, chat.muted, chat.marked), (true, 1_700_000_000_000, true));

        // What is `None` stays as it is.
        let chat = store.change_chat(MAYA, true, ChatChange { pinned: Some(false), ..ChatChange::default() }).unwrap();
        assert_eq!((chat.pinned, chat.muted, chat.marked, chat.group), (false, 1_700_000_000_000, true, false));

        // Reading a chat takes the mark and the unread count away.
        store.add_unread(MAYA, 2).unwrap();
        store.read_later(MAYA);
        let chat = store.chat(MAYA).unwrap().unwrap();
        assert_eq!((chat.unread, chat.marked), (0, false));
        assert_eq!(chat.muted, 1_700_000_000_000);

        // Muted for good, in the list of chats as well.
        store.change_chat(MAYA, false, ChatChange { muted: Some(i64::MAX), ..ChatChange::default() }).unwrap();
        assert_eq!(store.chats().unwrap()[0].muted, i64::MAX);
    }

    #[test]
    fn pins_favorites_and_what_disappears() {
        let store = Store::open(&folder("second")).unwrap();
        let named = Message { mentions: vec![Mention { who: NOOR.into(), name: "Noor K".into() }], ..said(GROUP, MAYA, "a", 1000, "Hi @Noor K") };
        let short = Message { expires: 5000, ..said(GROUP, MAYA, "b", 2000, "soon gone") };
        let kept = Message { expires: 5000, ..said(GROUP, MAYA, "c", 3000, "kept") };
        store.add(vec![named.clone(), short, kept]).unwrap();
        assert_eq!(store.message(GROUP, "a").unwrap().unwrap().mentions, named.mentions);

        store.pin(GROUP, "a", 9000).unwrap();
        assert_eq!(ids(&store.pins(GROUP, 8000).unwrap()), ["a"]);
        assert!(store.pins(GROUP, 9000).unwrap().is_empty());

        store.keep(GROUP, "c", true).unwrap();
        assert!(store.expire(4999).unwrap().0.is_empty());
        assert_eq!(store.expire(5000).unwrap().0, [(GROUP.to_string(), "b".to_string())]);
        store.keep(GROUP, "c", false).unwrap();
        assert_eq!(store.expire(5000).unwrap().0.len(), 1);

        store.favorites(vec![GROUP.into()]).unwrap();
        assert!(store.chat(GROUP).unwrap().unwrap().favorite);
        store.favorites(vec![MAYA.into()]).unwrap();
        assert!(!store.chat(GROUP).unwrap().unwrap().favorite && store.chat(MAYA).unwrap().unwrap().favorite);
        assert_eq!(store.change_chat(MAYA, false, ChatChange { timer: Some(86_400), ..Default::default() }).unwrap().timer, 86_400);
    }

    #[test]
    fn clearing_leaves_stars_and_what_is_newer() {
        let store = Store::open(&folder("clear")).unwrap();
        store.add(vec![said(MAYA, MAYA, "a", 1000, "old"), said(MAYA, MAYA, "b", 2000, "star"), said(MAYA, MAYA, "c", 3000, "new"), said(NOOR, NOOR, "a", 1, "other")]).unwrap();
        store.star(MAYA, "b", true).unwrap();
        store.clear(MAYA, 2000, false, false).unwrap();
        assert_eq!(ids(&store.messages(MAYA, None, 9).unwrap()), ["b", "c"]);
        // What was read does not become unread, and nobody counts what is gone.
        assert_eq!(store.chat(MAYA).unwrap().unwrap().unread, 0);
        store.add_unread(MAYA, 7).unwrap();
        store.clear(MAYA, 2000, false, false).unwrap();
        assert_eq!(store.chat(MAYA).unwrap().unwrap().unread, 1);
        // Something came after the chat was deleted: it stays.
        store.clear(MAYA, 2000, true, true).unwrap();
        assert_eq!(ids(&store.messages(MAYA, None, 9).unwrap()), ["c"]);
        assert!(store.chat(MAYA).unwrap().is_some());
        store.clear(MAYA, 3000, true, true).unwrap();
        assert!(store.chat(MAYA).unwrap().is_none());
        assert_eq!(store.messages(NOOR, None, 9).unwrap().len(), 1);
    }
}
