//! SQLite persistence. Everything Daybreak knows lives in one local database
//! file; nothing here talks to the network.

use crate::error::Result;
use crate::models::*;
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::Path;
use std::sync::Mutex;
use uuid::Uuid;

pub struct Store {
    conn: Mutex<Connection>,
}

fn ts(dt: &DateTime<Utc>) -> String {
    dt.to_rfc3339()
}

fn parse_ts(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::from_conn(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::from_conn(Connection::open_in_memory()?)
    }

    fn from_conn(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let store = Self { conn: Mutex::new(conn) };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS tasks (
                id           TEXT PRIMARY KEY,
                title        TEXT NOT NULL,
                notes        TEXT NOT NULL DEFAULT '',
                due          TEXT,
                done         INTEGER NOT NULL DEFAULT 0,
                source       TEXT NOT NULL DEFAULT 'user',
                source_label TEXT NOT NULL DEFAULT '',
                created_at   TEXT NOT NULL,
                completed_at TEXT
            );
            CREATE TABLE IF NOT EXISTS events (
                id         TEXT PRIMARY KEY,
                title      TEXT NOT NULL,
                start      TEXT NOT NULL,
                end        TEXT NOT NULL,
                location   TEXT NOT NULL DEFAULT '',
                meta       TEXT NOT NULL DEFAULT '',
                kind       TEXT NOT NULL DEFAULT 'meeting',
                ai_created INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS emails (
                id          TEXT PRIMARY KEY,
                from_name   TEXT NOT NULL,
                from_email  TEXT NOT NULL,
                subject     TEXT NOT NULL,
                snippet     TEXT NOT NULL,
                body        TEXT NOT NULL,
                received_at TEXT NOT NULL,
                unread      INTEGER NOT NULL DEFAULT 1,
                tag         TEXT NOT NULL DEFAULT 'none',
                draft       TEXT,
                archived    INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS followups (
                id       TEXT PRIMARY KEY,
                who      TEXT NOT NULL,
                email    TEXT NOT NULL,
                thread   TEXT NOT NULL,
                sent_at  TEXT NOT NULL,
                resolved INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS notes (
                id            TEXT PRIMARY KEY,
                title         TEXT NOT NULL,
                body          TEXT NOT NULL,
                meta          TEXT NOT NULL DEFAULT '',
                tag           TEXT,
                updated_at    TEXT NOT NULL,
                actions       TEXT NOT NULL DEFAULT '[]',
                actions_added INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS teams_messages (
                id               TEXT PRIMARY KEY,
                who              TEXT NOT NULL,
                channel          TEXT NOT NULL,
                text             TEXT NOT NULL,
                at               TEXT NOT NULL,
                suggested_action TEXT NOT NULL DEFAULT 'task',
                dismissed        INTEGER NOT NULL DEFAULT 0,
                handled          INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS chat (
                id   TEXT PRIMARY KEY,
                role TEXT NOT NULL,
                text TEXT NOT NULL,
                at   TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS folders (
                id         TEXT PRIMARY KEY,
                path       TEXT NOT NULL UNIQUE,
                mode       TEXT NOT NULL DEFAULT 'deny',
                file_count INTEGER NOT NULL DEFAULT 0,
                indexed_at TEXT
            );
            CREATE TABLE IF NOT EXISTS file_index (
                path      TEXT PRIMARY KEY,
                folder_id TEXT NOT NULL,
                name      TEXT NOT NULL,
                ext       TEXT NOT NULL DEFAULT '',
                size      INTEGER NOT NULL DEFAULT 0,
                modified  TEXT
            );
            CREATE TABLE IF NOT EXISTS activity (
                id     INTEGER PRIMARY KEY AUTOINCREMENT,
                at     TEXT NOT NULL,
                action TEXT NOT NULL,
                target TEXT NOT NULL DEFAULT '',
                detail TEXT NOT NULL DEFAULT ''
            );
            CREATE INDEX IF NOT EXISTS idx_emails_received ON emails(received_at DESC);
            CREATE INDEX IF NOT EXISTS idx_events_start ON events(start);
            CREATE INDEX IF NOT EXISTS idx_activity_at ON activity(at DESC);
            "#,
        )?;
        Ok(())
    }

    // ── Settings ────────────────────────────────────────────────────────────

    pub fn settings(&self) -> Result<Settings> {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'settings'", [], |r| r.get(0))
            .optional()?;
        Ok(match raw {
            Some(json) => serde_json::from_str(&json).unwrap_or_default(),
            None => Settings::default(),
        })
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings(key, value) VALUES('settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![serde_json::to_string(s)?],
        )?;
        Ok(())
    }

    // ── Tasks ───────────────────────────────────────────────────────────────

    fn row_task(row: &Row) -> rusqlite::Result<Task> {
        Ok(Task {
            id: row.get(0)?,
            title: row.get(1)?,
            notes: row.get(2)?,
            due: row
                .get::<_, Option<String>>(3)?
                .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
            done: row.get::<_, i64>(4)? != 0,
            source: row.get(5)?,
            source_label: row.get(6)?,
            created_at: parse_ts(&row.get::<_, String>(7)?),
            completed_at: row.get::<_, Option<String>>(8)?.map(|s| parse_ts(&s)),
        })
    }

    pub fn tasks(&self) -> Result<Vec<Task>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, notes, due, done, source, source_label, created_at, completed_at
             FROM tasks ORDER BY due IS NULL, due, created_at",
        )?;
        let rows = stmt.query_map([], Self::row_task)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn add_task(&self, task: &Task) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO tasks(id, title, notes, due, done, source, source_label, created_at, completed_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                task.id,
                task.title,
                task.notes,
                task.due.map(|d| d.format("%Y-%m-%d").to_string()),
                task.done as i64,
                task.source,
                task.source_label,
                ts(&task.created_at),
                task.completed_at.as_ref().map(ts),
            ],
        )?;
        Ok(())
    }

    pub fn toggle_task(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let done: i64 = conn.query_row("SELECT done FROM tasks WHERE id = ?1", params![id], |r| r.get(0))?;
        let now_done = done == 0;
        conn.execute(
            "UPDATE tasks SET done = ?2, completed_at = ?3 WHERE id = ?1",
            params![id, now_done as i64, if now_done { Some(ts(&Utc::now())) } else { None }],
        )?;
        Ok(now_done)
    }

    pub fn reschedule_task(&self, id: &str, due: Option<NaiveDate>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tasks SET due = ?2 WHERE id = ?1",
            params![id, due.map(|d| d.format("%Y-%m-%d").to_string())],
        )?;
        Ok(())
    }

    pub fn delete_task(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Events ──────────────────────────────────────────────────────────────

    fn row_event(row: &Row) -> rusqlite::Result<Event> {
        Ok(Event {
            id: row.get(0)?,
            title: row.get(1)?,
            start: parse_ts(&row.get::<_, String>(2)?),
            end: parse_ts(&row.get::<_, String>(3)?),
            location: row.get(4)?,
            meta: row.get(5)?,
            kind: row.get(6)?,
            ai_created: row.get::<_, i64>(7)? != 0,
        })
    }

    pub fn events_between(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Event>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, start, end, location, meta, kind, ai_created
             FROM events WHERE start >= ?1 AND start < ?2 ORDER BY start",
        )?;
        let rows = stmt.query_map(params![ts(&from), ts(&to)], Self::row_event)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn add_event(&self, ev: &Event) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO events(id, title, start, end, location, meta, kind, ai_created)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![ev.id, ev.title, ts(&ev.start), ts(&ev.end), ev.location, ev.meta, ev.kind, ev.ai_created as i64],
        )?;
        Ok(())
    }

    // ── Emails ──────────────────────────────────────────────────────────────

    fn row_email(row: &Row) -> rusqlite::Result<Email> {
        Ok(Email {
            id: row.get(0)?,
            from_name: row.get(1)?,
            from_email: row.get(2)?,
            subject: row.get(3)?,
            snippet: row.get(4)?,
            body: row.get(5)?,
            received_at: parse_ts(&row.get::<_, String>(6)?),
            unread: row.get::<_, i64>(7)? != 0,
            tag: TriageTag::parse(&row.get::<_, String>(8)?),
            draft: row.get(9)?,
            archived: row.get::<_, i64>(10)? != 0,
        })
    }

    pub fn emails(&self) -> Result<Vec<Email>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, from_name, from_email, subject, snippet, body, received_at, unread, tag, draft, archived
             FROM emails WHERE archived = 0 ORDER BY received_at DESC",
        )?;
        let rows = stmt.query_map([], Self::row_email)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn email(&self, id: &str) -> Result<Option<Email>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, from_name, from_email, subject, snippet, body, received_at, unread, tag, draft, archived
             FROM emails WHERE id = ?1",
        )?;
        Ok(stmt.query_row(params![id], Self::row_email).optional()?)
    }

    pub fn upsert_email(&self, e: &Email) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO emails(id, from_name, from_email, subject, snippet, body, received_at, unread, tag, draft, archived)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                e.id, e.from_name, e.from_email, e.subject, e.snippet, e.body,
                ts(&e.received_at), e.unread as i64, e.tag.as_str(), e.draft, e.archived as i64
            ],
        )?;
        Ok(())
    }

    pub fn mark_email_read(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE emails SET unread = 0 WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_email_draft(&self, id: &str, draft: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE emails SET draft = ?2 WHERE id = ?1", params![id, draft])?;
        Ok(())
    }

    pub fn archive_email(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE emails SET archived = 1, unread = 0 WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Follow-ups ──────────────────────────────────────────────────────────

    pub fn followups(&self, now: DateTime<Utc>) -> Result<Vec<FollowUp>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, who, email, thread, sent_at, resolved FROM followups
             WHERE resolved = 0 ORDER BY sent_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let sent_at = parse_ts(&row.get::<_, String>(4)?);
            Ok(FollowUp {
                id: row.get(0)?,
                who: row.get(1)?,
                email: row.get(2)?,
                thread: row.get(3)?,
                sent_at,
                age_days: 0,
                hot: false,
                resolved: row.get::<_, i64>(5)? != 0,
            })
        })?;
        let mut out = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        for f in &mut out {
            f.age_days = (now - f.sent_at).num_days();
            f.hot = f.age_days >= crate::followups::HOT_AFTER_DAYS;
        }
        Ok(out)
    }

    pub fn upsert_followup(&self, f: &FollowUp) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO followups(id, who, email, thread, sent_at, resolved)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![f.id, f.who, f.email, f.thread, ts(&f.sent_at), f.resolved as i64],
        )?;
        Ok(())
    }

    pub fn resolve_followup(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE followups SET resolved = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Notes ───────────────────────────────────────────────────────────────

    fn row_note(row: &Row) -> rusqlite::Result<Note> {
        let actions: String = row.get(6)?;
        Ok(Note {
            id: row.get(0)?,
            title: row.get(1)?,
            body: row.get(2)?,
            meta: row.get(3)?,
            tag: row.get(4)?,
            updated_at: parse_ts(&row.get::<_, String>(5)?),
            actions: serde_json::from_str(&actions).unwrap_or_default(),
            actions_added: row.get::<_, i64>(7)? != 0,
        })
    }

    pub fn notes(&self) -> Result<Vec<Note>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, body, meta, tag, updated_at, actions, actions_added
             FROM notes ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], Self::row_note)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn upsert_note(&self, n: &Note) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO notes(id, title, body, meta, tag, updated_at, actions, actions_added)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                n.id, n.title, n.body, n.meta, n.tag, ts(&n.updated_at),
                serde_json::to_string(&n.actions)?, n.actions_added as i64
            ],
        )?;
        Ok(())
    }

    pub fn mark_note_actions_added(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE notes SET actions_added = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ── Teams ───────────────────────────────────────────────────────────────

    pub fn teams_messages(&self) -> Result<Vec<TeamsMessage>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, who, channel, text, at, suggested_action, dismissed, handled
             FROM teams_messages WHERE dismissed = 0 ORDER BY at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TeamsMessage {
                id: row.get(0)?,
                who: row.get(1)?,
                channel: row.get(2)?,
                text: row.get(3)?,
                at: parse_ts(&row.get::<_, String>(4)?),
                suggested_action: row.get(5)?,
                dismissed: row.get::<_, i64>(6)? != 0,
                handled: row.get::<_, i64>(7)? != 0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn upsert_teams_message(&self, m: &TeamsMessage) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO teams_messages(id, who, channel, text, at, suggested_action, dismissed, handled)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                m.id, m.who, m.channel, m.text, ts(&m.at),
                m.suggested_action, m.dismissed as i64, m.handled as i64
            ],
        )?;
        Ok(())
    }

    pub fn set_teams_state(&self, id: &str, dismissed: bool, handled: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE teams_messages SET dismissed = ?2, handled = ?3 WHERE id = ?1",
            params![id, dismissed as i64, handled as i64],
        )?;
        Ok(())
    }

    // ── Chat ────────────────────────────────────────────────────────────────

    pub fn chat_history(&self, limit: i64) -> Result<Vec<ChatMessage>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, role, text, at FROM chat ORDER BY at DESC, rowid DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(ChatMessage {
                id: row.get(0)?,
                role: row.get(1)?,
                text: row.get(2)?,
                at: parse_ts(&row.get::<_, String>(3)?),
            })
        })?;
        let mut out = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        out.reverse();
        Ok(out)
    }

    pub fn add_chat(&self, role: &str, text: &str) -> Result<ChatMessage> {
        let msg = ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: role.into(),
            text: text.into(),
            at: Utc::now(),
        };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO chat(id, role, text, at) VALUES (?1,?2,?3,?4)",
            params![msg.id, msg.role, msg.text, ts(&msg.at)],
        )?;
        Ok(msg)
    }

    // ── Folders ─────────────────────────────────────────────────────────────

    pub fn folders(&self) -> Result<Vec<FolderRule>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, path, mode, file_count, indexed_at FROM folders ORDER BY path",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(FolderRule {
                id: row.get(0)?,
                path: row.get(1)?,
                mode: row.get(2)?,
                file_count: row.get(3)?,
                indexed_at: row.get::<_, Option<String>>(4)?.map(|s| parse_ts(&s)),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn upsert_folder(&self, f: &FolderRule) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO folders(id, path, mode, file_count, indexed_at) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(path) DO UPDATE SET mode = excluded.mode,
                 file_count = excluded.file_count, indexed_at = excluded.indexed_at",
            params![f.id, f.path, f.mode, f.file_count, f.indexed_at.as_ref().map(ts)],
        )?;
        Ok(())
    }

    pub fn set_folder_mode(&self, id: &str, mode: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE folders SET mode = ?2 WHERE id = ?1", params![id, mode])?;
        Ok(())
    }

    pub fn clear_folder_index(&self, folder_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM file_index WHERE folder_id = ?1", params![folder_id])?;
        conn.execute(
            "UPDATE folders SET file_count = 0, indexed_at = NULL WHERE id = ?1",
            params![folder_id],
        )?;
        Ok(())
    }

    pub fn insert_indexed_file(
        &self,
        folder_id: &str,
        path: &str,
        name: &str,
        ext: &str,
        size: i64,
        modified: Option<DateTime<Utc>>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO file_index(path, folder_id, name, ext, size, modified)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![path, folder_id, name, ext, size, modified.as_ref().map(ts)],
        )?;
        Ok(())
    }

    pub fn set_folder_indexed(&self, id: &str, count: i64, at: DateTime<Utc>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE folders SET file_count = ?2, indexed_at = ?3 WHERE id = ?1",
            params![id, count, ts(&at)],
        )?;
        Ok(())
    }

    // ── Activity log ────────────────────────────────────────────────────────

    pub fn log(&self, action: &str, target: &str, detail: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO activity(at, action, target, detail) VALUES (?1,?2,?3,?4)",
            params![ts(&Utc::now()), action, target, detail],
        )?;
        Ok(())
    }

    pub fn activity(&self, limit: i64) -> Result<Vec<ActivityEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, at, action, target, detail FROM activity ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(ActivityEntry {
                id: row.get(0)?,
                at: parse_ts(&row.get::<_, String>(1)?),
                action: row.get(2)?,
                target: row.get(3)?,
                detail: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn is_seeded(&self) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))?;
        let m: i64 = conn.query_row("SELECT COUNT(*) FROM emails", [], |r| r.get(0))?;
        Ok(n > 0 || m > 0)
    }
}

// ── Seed data ────────────────────────────────────────────────────────────────

/// Returns the Monday of the week containing `date`.
pub fn week_monday(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

fn local_dt(date: NaiveDate, h: u32, m: u32) -> DateTime<Utc> {
    Utc.from_utc_datetime(&date.and_hms_opt(h, m, 0).unwrap())
}

/// Populates a fresh database with realistic sample content so the app is
/// useful before any account is connected. Dates are laid out relative to
/// `today` so agenda, follow-up ages and buckets stay meaningful.
pub fn seed(store: &Store, today: NaiveDate) -> Result<()> {
    let now = Utc::now();
    let monday = week_monday(today);
    let d = |offset: i64| monday + Duration::days(offset);
    // Weekday used for "today"-anchored rows; weekend runs anchor to Friday.
    let anchor = if today.weekday().num_days_from_monday() > 4 { monday + Duration::days(4) } else { today };

    // Tasks ------------------------------------------------------------------
    let two_days_ago = today - Duration::days(2);
    let three_days_ago = today - Duration::days(3);
    let next_monday = monday + Duration::days(7);
    let tasks = [
        ("Send Q3 budget draft to finance", Some(two_days_ago), false, "user", ""),
        ("Review contractor invoice #2214", Some(three_days_ago + Duration::days(1)), false, "email", "From Marcus's reminder"),
        ("Prep design review notes", Some(anchor), false, "user", ""),
        ("Reply to Lena — onboarding doc", Some(anchor), false, "user", ""),
        ("Book flights for the offsite", Some(anchor), false, "user", ""),
        ("Confirm dentist appointment", Some(anchor), true, "user", ""),
        ("Draft roadmap update for Monday", Some(next_monday), false, "user", ""),
        ("Performance self-review", Some(monday + Duration::days(4)), false, "user", ""),
        ("Decide on Kite Labs trial", Some(monday + Duration::days(3)), false, "email", "✦ Added by Daybreak from email"),
    ];
    for (title, due, done, source, label) in tasks {
        store.add_task(&Task {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            notes: String::new(),
            due,
            done,
            source: source.into(),
            source_label: label.into(),
            created_at: now - Duration::days(3),
            completed_at: if done { Some(now) } else { None },
        })?;
    }

    // Events -----------------------------------------------------------------
    let mk = |date: NaiveDate, sh: u32, sm: u32, eh: u32, em: u32, title: &str, loc: &str, meta: &str, kind: &str, ai: bool| Event {
        id: Uuid::new_v4().to_string(),
        title: title.into(),
        start: local_dt(date, sh, sm),
        end: local_dt(date, eh, em),
        location: loc.into(),
        meta: meta.into(),
        kind: kind.into(),
        ai_created: ai,
    };
    let events = [
        mk(d(0), 10, 0, 11, 0, "Sprint planning", "", "", "meeting", false),
        mk(d(0), 14, 0, 15, 0, "Vendor call", "", "", "meeting", false),
        mk(d(1), 9, 30, 9, 45, "Standup", "Zoom", "15 min", "meeting", false),
        mk(d(1), 13, 0, 14, 0, "Roadmap sync", "", "", "meeting", false),
        mk(d(2), 9, 30, 9, 45, "Standup", "Zoom", "15 min", "meeting", false),
        mk(d(2), 11, 0, 12, 0, "All hands", "", "", "meeting", false),
        mk(d(2), 14, 0, 16, 0, "Interviews ×2", "", "", "meeting", false),
        mk(d(2), 16, 30, 17, 30, "Budget review", "", "", "meeting", false),
        mk(d(3), 9, 30, 9, 45, "Standup", "Zoom", "15 min", "meeting", false),
        mk(d(3), 15, 0, 16, 0, "Portfolio crit", "", "", "meeting", false),
        mk(d(4), 9, 30, 9, 45, "Team standup", "Zoom", "15 min", "meeting", false),
        mk(d(4), 10, 15, 10, 45, "Prep: design review notes", "", "✦ Blocked by Daybreak", "prep", true),
        mk(d(4), 11, 0, 11, 40, "Design review — Priya", "Conf Rm B", "deck attached", "meeting", false),
        mk(d(4), 15, 0, 15, 30, "1:1 with Sam", "", "Weekly · 30 min", "meeting", false),
    ];
    for ev in &events {
        store.add_event(ev)?;
    }

    // Emails -----------------------------------------------------------------
    let at = |days_ago: i64, h: u32, m: u32| local_dt(today - Duration::days(days_ago), h, m);
    let emails = [
        Email {
            id: Uuid::new_v4().to_string(),
            from_name: "Priya Sharma".into(), from_email: "priya@northbeam.co".into(),
            subject: "Re: Design review agenda".into(),
            snippet: "Can we add 10 min for the mobile flows? I have thoughts on…".into(),
            body: "Hi Maya,\n\nLooking forward to 11. Can we add 10 minutes at the end for the mobile flows? I have thoughts on the onboarding step that I'd rather discuss live than write up.\n\nAlso — did the proposal land OK on your side? Haven't heard back from legal here yet.\n\nPriya".into(),
            received_at: at(0, 8, 12), unread: true, tag: TriageTag::NeedsReply,
            draft: Some("Hi Priya,\n\nAbsolutely — I'll extend us to 11:40 and put mobile flows last so we have room. The proposal landed fine; I was actually about to nudge you, so glad it's just legal being legal.\n\nSee you at 11,\nMaya".into()),
            archived: false,
        },
        Email {
            id: Uuid::new_v4().to_string(),
            from_name: "Sam Okafor".into(), from_email: "sam@northbeam.co".into(),
            subject: "1:1 topics for today".into(),
            snippet: "Two things: the hiring plan, and I want to talk about the on-call…".into(),
            body: "Hey Maya,\n\nTwo things for our 1:1: the hiring plan for the platform role, and I want to talk about the on-call rotation — it's getting heavy for the two juniors.\n\nSam".into(),
            received_at: at(0, 7, 48), unread: true, tag: TriageTag::NeedsReply,
            draft: Some("Hey Sam,\n\nBoth on the list. On on-call: agreed it's lopsided — bring the current rotation and let's redraw it live. I'll pull the hiring plan doc before we meet.\n\nMaya".into()),
            archived: false,
        },
        Email {
            id: Uuid::new_v4().to_string(),
            from_name: "Marcus Webb".into(), from_email: "marcus@webbdesign.io".into(),
            subject: "Invoice #2214 — gentle reminder".into(),
            snippet: "Following up on the March invoice, let me know if anything is…".into(),
            body: "Hi Maya,\n\nFollowing up on invoice #2214 from March — let me know if anything is holding it up on your end.\n\nThanks,\nMarcus".into(),
            received_at: at(1, 16, 5), unread: true, tag: TriageTag::TurnedIntoTask,
            draft: Some("Hi Marcus,\n\nApologies for the wait — it's sitting with finance and I've flagged it this morning. You should see payment confirmation by Friday; I'll chase it personally if not.\n\nMaya".into()),
            archived: false,
        },
        Email {
            id: Uuid::new_v4().to_string(),
            from_name: "Lena Ortiz".into(), from_email: "lena@northbeam.co".into(),
            subject: "Onboarding doc — v2 attached".into(),
            snippet: "Incorporated most of your notes. Two open questions inline…".into(),
            body: "Maya,\n\nV2 attached — incorporated most of your notes. Two open questions inline (marked in yellow). No rush, end of week is fine.\n\nLena".into(),
            received_at: at(1, 11, 20), unread: false, tag: TriageTag::None,
            draft: Some("Lena,\n\nThis reads much tighter — nice work. Answers to both open questions inline; the second one is really a call for Sam, so I've looped him in.\n\nMaya".into()),
            archived: false,
        },
        Email {
            id: Uuid::new_v4().to_string(),
            from_name: "Kite Labs".into(), from_email: "hello@kitelabs.dev".into(),
            subject: "Your workspace trial ends soon".into(),
            snippet: "Your team trial expires in 3 days. Upgrade now to keep…".into(),
            body: "Your team trial expires in 3 days. Upgrade now to keep your boards and integrations.\n\n— The Kite Labs team".into(),
            received_at: at(1, 9, 2), unread: false, tag: TriageTag::Fyi,
            draft: Some("(No reply needed — this is a notification. I've added \u{201c}Decide on Kite Labs trial\u{201d} to your tasks for Thursday.)".into()),
            archived: false,
        },
        Email {
            id: Uuid::new_v4().to_string(),
            from_name: "Dana Liu".into(), from_email: "dana@meridianvc.com".into(),
            subject: "Lunch next week?".into(),
            snippet: "Been too long! I'm downtown Tue/Wed — any chance you're free…".into(),
            body: "Maya!\n\nBeen too long. I'm downtown Tuesday and Wednesday next week — any chance you're free for lunch? There's a new place on 5th I keep hearing about.\n\nDana".into(),
            received_at: at(2, 13, 40), unread: false, tag: TriageTag::None,
            draft: Some("Dana!\n\nYes — Tuesday works. You're free 12–1:30 that day. Want me to suggest 12:15 at the new place on 5th and send her an invite?".into()),
            archived: false,
        },
    ];
    for e in &emails {
        store.upsert_email(e)?;
    }

    // Follow-ups -------------------------------------------------------------
    let fu = [
        ("Priya Sharma", "priya@northbeam.co", "Partnership proposal — Q3 terms", 6i64),
        ("Tom Iwata", "tom@kitelabs.dev", "Intro to Kite Labs", 9),
        ("Marcus Webb", "marcus@webbdesign.io", "Invoice #2214 approval", 4),
        ("Lena Ortiz", "lena@northbeam.co", "Onboarding doc feedback", 3),
    ];
    for (who, email, thread, days) in fu {
        store.upsert_followup(&FollowUp {
            id: Uuid::new_v4().to_string(),
            who: who.into(),
            email: email.into(),
            thread: thread.into(),
            sent_at: now - Duration::days(days),
            age_days: days,
            hot: false,
            resolved: false,
        })?;
    }

    // Notes ------------------------------------------------------------------
    store.upsert_note(&Note {
        id: Uuid::new_v4().to_string(),
        title: "Design review — prep".into(),
        body: "Agenda for 11:00 with Priya:\n\n1. Mobile flows — onboarding step (Priya has live feedback)\n2. Metrics from last sprint: activation +4.2%, drop-off still at step 3\n3. Partnership proposal status — legal on her side\n\nBring: latest Figma link, sprint dashboard.".into(),
        meta: "OneNote · Work notebook · created 10:15 AM · linked to 11:00 meeting".into(),
        tag: Some("✦ Drafted by Daybreak".into()),
        updated_at: now,
        actions: vec![
            NoteAction { text: "Redraw on-call rotation with Sam".into(), who: "Maya".into() },
            NoteAction { text: "Finalize platform role JD".into(), who: "Maya".into() },
            NoteAction { text: "Send revised deck before review".into(), who: "Priya".into() },
        ],
        actions_added: false,
    })?;

    // Teams ------------------------------------------------------------------
    let teams = [
        ("Sam Okafor", "#platform", "@Maya can you approve the deploy freeze for Friday? Need a yes before standup tomorrow.", 0i64, 9u32, 41u32, "task"),
        ("Priya Sharma", "DM", "Sending the revised deck 10 min before our review — flag anything major beforehand?", 0, 8, 55, "reply"),
        ("Lena Ortiz", "#onboarding", "@Maya reminder — two open questions in the onboarding doc are blocking v3.", 1, 15, 12, "task"),
    ];
    for (who, channel, text, days_ago, h, m, action) in teams {
        store.upsert_teams_message(&TeamsMessage {
            id: Uuid::new_v4().to_string(),
            who: who.into(),
            channel: channel.into(),
            text: text.into(),
            at: local_dt(today - Duration::days(days_ago), h, m),
            suggested_action: action.into(),
            dismissed: false,
            handled: false,
        })?;
    }

    // Folders ----------------------------------------------------------------
    let home = dirs::home_dir().map(|h| h.to_string_lossy().to_string()).unwrap_or_else(|| "~".into());
    let folders = [
        (format!("{home}/Documents/Northbeam"), "allow"),
        (format!("{home}/Desktop"), "allow"),
        (format!("{home}/Documents/Finance"), "deny"),
        (format!("{home}/Personal"), "deny"),
    ];
    for (path, mode) in folders {
        store.upsert_folder(&FolderRule {
            id: Uuid::new_v4().to_string(),
            path,
            mode: mode.into(),
            file_count: 0,
            indexed_at: None,
        })?;
    }

    store.add_chat(
        "ai",
        "Morning. I went through overnight mail: 12 new, 4 need replies. Your design review with Priya is at 11 — I blocked 10:15–10:45 to prep notes.\n\nOne flag: the partnership proposal to Priya has been quiet for 6 days. Want a gentle nudge drafted?",
    )?;

    store.log("seed", "database", "Initialized sample workspace data")?;
    Ok(())
}
