//! The application facade. The desktop shell (and the test suite) talk to
//! this one type; it owns the store and coordinates planner, triage,
//! assistant, providers, indexing and the Microsoft Graph connection.

use crate::ai::{ChatTurn, ConnectionTest, Provider};
use crate::assistant::{self, Snapshot};
use crate::db::{self, Store};
use crate::error::{Error, Result};
use crate::followups as fu;
use crate::graph::{self, DeviceCodeSession, GraphAuth, GraphSync};
use crate::indexer;
use crate::models::*;
use crate::planner;
use crate::secrets;
use crate::triage;
use chrono::{Datelike, Duration, Local, NaiveDate, Utc};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;
use uuid::Uuid;

pub struct Engine {
    pub store: Store,
    device_session: Mutex<Option<DeviceCodeSession>>,
}

#[derive(Serialize)]
pub struct Dashboard {
    pub greeting: String,
    pub date_line: String,
    pub briefing: String,
    pub agenda: Vec<Event>,
    pub focus_windows: Vec<FocusWindow>,
    pub due_today: Vec<Task>,
    pub nudges: Vec<FollowUp>,
    pub last_sync: Option<String>,
}

#[derive(Serialize)]
pub struct WeekView {
    pub label: String,
    pub days: Vec<DayColumn>,
    pub busiest_day: String,
    pub best_focus: String,
}

#[derive(Serialize)]
pub struct InboxView {
    pub emails: Vec<Email>,
    pub needs_reply: usize,
    pub turned_into_tasks: usize,
    pub fyi: usize,
    pub unread: usize,
}

#[derive(Serialize)]
pub struct ChatExchange {
    pub messages: Vec<ChatMessage>,
    pub kind: String,
}

#[derive(Serialize)]
pub struct ConnectStart {
    pub user_code: String,
    pub verification_uri: String,
    pub message: String,
}

fn today_local() -> NaiveDate {
    Local::now().date_naive()
}

impl Engine {
    pub fn new(data_dir: &Path) -> Result<Self> {
        let store = Store::open(&data_dir.join("daybreak.db"))?;
        if !store.is_seeded()? {
            db::seed(&store, today_local())?;
        }
        Ok(Self { store, device_session: Mutex::new(None) })
    }

    #[cfg(test)]
    pub fn new_in_memory() -> Result<Self> {
        let store = Store::open_in_memory()?;
        db::seed(&store, today_local())?;
        Ok(Self { store, device_session: Mutex::new(None) })
    }

    // ── Snapshot & assistant ────────────────────────────────────────────────

    fn snapshot(&self) -> Result<Snapshot> {
        let settings = self.store.settings()?;
        let today = today_local();
        let (from, to) = planner::day_bounds(today);
        Ok(Snapshot {
            user_name: settings.user_name,
            today,
            events_today: self.store.events_between(from, to)?,
            tasks: self.store.tasks()?,
            followups: self.store.followups(Utc::now())?,
            emails: self.store.emails()?,
            teams_open: self.store.teams_messages()?.iter().filter(|m| !m.handled).count(),
        })
    }

    async fn provider(&self) -> Result<Provider> {
        let settings = self.store.settings()?;
        let key = secrets::get(secrets::PROVIDER_API_KEY).unwrap_or(None);
        Provider::from_config(&settings.provider, &settings.security, key)
    }

    pub async fn chat(&self, message: &str) -> Result<ChatExchange> {
        let user_msg = self.store.add_chat("me", message)?;
        let snap = self.snapshot()?;
        let builtin = assistant::respond(&snap, message);

        let (text, kind) = match self.provider().await {
            Ok(p) if !p.is_builtin() => {
                self.store.log("ai.request", "assistant", "Sent one grounded request to the configured model")?;
                let system = assistant::system_prompt(&snap);
                let history: Vec<ChatTurn> = self
                    .store
                    .chat_history(12)?
                    .into_iter()
                    .map(|m| ChatTurn {
                        role: if m.role == "me" { "user".into() } else { "assistant".into() },
                        content: m.text,
                    })
                    .collect();
                match p.complete(&system, &history).await {
                    Ok(t) => (t, "none".to_string()),
                    // Model unreachable → degrade gracefully to the local answer.
                    Err(_) => (builtin.text, builtin.kind),
                }
            }
            // Offline-only with a remote provider selected, or plain builtin:
            // the local assistant always answers.
            _ => (builtin.text, builtin.kind),
        };

        let ai_msg = self.store.add_chat("ai", &text)?;
        Ok(ChatExchange { messages: vec![user_msg, ai_msg], kind })
    }

    pub fn chat_history(&self) -> Result<Vec<ChatMessage>> {
        self.store.chat_history(200)
    }

    // ── Views ───────────────────────────────────────────────────────────────

    pub fn dashboard(&self) -> Result<Dashboard> {
        let settings = self.store.settings()?;
        let today = today_local();
        let (from, to) = planner::day_bounds(today);
        let agenda = self.store.events_between(from, to)?;
        let tasks = self.store.tasks()?;
        let followups = self.store.followups(Utc::now())?;

        let due_today: Vec<Task> = tasks
            .iter()
            .filter(|t| {
                matches!(planner::bucket_for(t, today), TaskBucket::Today | TaskBucket::Overdue)
            })
            .cloned()
            .collect();
        let meetings = agenda.iter().filter(|e| e.kind == "meeting").count();
        let due_open = due_today.iter().filter(|t| !t.done).count();
        let first = triage::first_name(&settings.user_name).to_string();
        let hour = chrono::Timelike::hour(&Local::now());
        let greeting = format!(
            "Good {}, {}",
            if hour < 12 { "morning" } else if hour < 17 { "afternoon" } else { "evening" },
            first
        );
        let mut nudges = followups.clone();
        nudges.sort_by(|a, b| b.age_days.cmp(&a.age_days));
        nudges.truncate(3);

        Ok(Dashboard {
            greeting,
            date_line: format!(
                "{} · {} meeting{} · {} task{} due",
                today.format("%A, %B %-d"),
                meetings,
                if meetings == 1 { "" } else { "s" },
                due_open,
                if due_open == 1 { "" } else { "s" }
            ),
            briefing: planner::briefing(&first, today, &agenda, &tasks, &followups),
            focus_windows: planner::focus_windows(&agenda, today),
            agenda,
            due_today,
            nudges,
            last_sync: settings.last_sync.map(|t| t.with_timezone(&Local).format("%-I:%M %p").to_string()),
        })
    }

    pub fn week(&self) -> Result<WeekView> {
        let today = today_local();
        let monday = db::week_monday(today);
        let mut days = vec![];
        for i in 0..5 {
            let date = monday + Duration::days(i);
            let (from, to) = planner::day_bounds(date);
            days.push(DayColumn {
                name: planner::weekday_short(date).into(),
                date,
                is_today: date == today,
                events: self.store.events_between(from, to)?,
            });
        }
        let insight = planner::week_insight(&days, today);
        Ok(WeekView {
            label: format!(
                "{} – {}",
                monday.format("%B %-d"),
                (monday + Duration::days(4)).format(if monday.month() == (monday + Duration::days(4)).month() { "%-d" } else { "%B %-d" })
            ),
            days,
            busiest_day: insight.busiest_day,
            best_focus: insight.best_focus,
        })
    }

    pub fn inbox(&self) -> Result<InboxView> {
        let emails = self.store.emails()?;
        let s = triage::summarize(&emails);
        Ok(InboxView {
            emails,
            needs_reply: s.needs_reply,
            turned_into_tasks: s.turned_into_tasks,
            fyi: s.fyi,
            unread: s.unread,
        })
    }

    pub fn tasks_grouped(&self) -> Result<Vec<TaskGroup>> {
        Ok(planner::group_tasks(&self.store.tasks()?, today_local()))
    }

    pub fn stale_task_count(&self) -> Result<usize> {
        let cutoff = Utc::now() - Duration::days(7);
        Ok(self
            .store
            .tasks()?
            .iter()
            .filter(|t| !t.done && t.created_at < cutoff)
            .count())
    }

    pub fn followups(&self) -> Result<Vec<FollowUp>> {
        self.store.followups(Utc::now())
    }

    pub fn followup_nudge(&self, id: &str) -> Result<String> {
        let f = self
            .followups()?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| Error::NotFound(format!("follow-up {id}")))?;
        Ok(fu::nudge_draft(&f))
    }

    pub fn notes(&self) -> Result<Vec<Note>> {
        self.store.notes()
    }

    pub fn teams(&self) -> Result<Vec<TeamsMessage>> {
        self.store.teams_messages()
    }

    pub fn activity(&self) -> Result<Vec<ActivityEntry>> {
        self.store.activity(200)
    }

    // ── Actions ─────────────────────────────────────────────────────────────

    pub fn toggle_task(&self, id: &str) -> Result<bool> {
        self.store.toggle_task(id)
    }

    pub fn add_task(&self, title: &str, due: Option<NaiveDate>, source: &str, source_label: &str) -> Result<Task> {
        let task = Task {
            id: Uuid::new_v4().to_string(),
            title: title.trim().to_string(),
            notes: String::new(),
            due,
            done: false,
            source: source.into(),
            source_label: source_label.into(),
            created_at: Utc::now(),
            completed_at: None,
        };
        if task.title.is_empty() {
            return Err(Error::Invalid("task title cannot be empty".into()));
        }
        self.store.add_task(&task)?;
        Ok(task)
    }

    pub fn select_email(&self, id: &str) -> Result<Email> {
        self.store.mark_email_read(id)?;
        self.store.log("mail.read", id, "Opened message")?;
        self.store.email(id)?.ok_or_else(|| Error::NotFound(format!("email {id}")))
    }

    /// "Use draft" / send flow. Enforces the confirm-before-send gate; when no
    /// account is connected, records the reply in the local outbox log so
    /// nothing is silently dropped.
    pub async fn send_reply(&self, email_id: &str, body: &str, confirmed: bool) -> Result<String> {
        let settings = self.store.settings()?;
        if settings.security.confirm_before_send && !confirmed {
            return Err(Error::ConfirmationRequired(
                "Confirm before sending is on — approve this draft to send it".into(),
            ));
        }
        let email = self
            .store
            .email(email_id)?
            .ok_or_else(|| Error::NotFound(format!("email {email_id}")))?;

        if settings.outlook_connected && settings.outlook_scopes.mail {
            let token = self.fresh_access_token().await?;
            let sync = GraphSync::new(&token);
            sync.send_mail(&self.store, &email.from_email, &format!("Re: {}", email.subject), body)
                .await?;
            self.store.archive_email(email_id)?;
            Ok(format!("Reply sent to {}.", email.from_name))
        } else {
            self.store.log("mail.outbox", &email.from_email, &format!("Re: {}", email.subject))?;
            self.store.mark_email_read(email_id)?;
            Ok("Outlook isn't connected — the reply is saved to the activity log outbox instead.".into())
        }
    }

    pub fn archive_fyi(&self) -> Result<usize> {
        let emails = self.store.emails()?;
        let mut n = 0;
        for e in emails.iter().filter(|e| e.tag == TriageTag::Fyi) {
            self.store.archive_email(&e.id)?;
            n += 1;
        }
        self.store.log("mail.archive", "inbox", &format!("Archived {n} FYI messages"))?;
        Ok(n)
    }

    /// "Plan my afternoon → block these": writes the suggested focus blocks
    /// onto the calendar as Daybreak-created events.
    pub fn block_focus_time(&self) -> Result<Vec<Event>> {
        let today = today_local();
        let (from, to) = planner::day_bounds(today);
        let events = self.store.events_between(from, to)?;
        let windows = planner::focus_windows(&events, today);
        let mut created = vec![];
        for w in windows.iter().filter(|w| w.minutes >= 60).take(2) {
            let ev = Event {
                id: Uuid::new_v4().to_string(),
                title: "Focus window".into(),
                start: w.start,
                end: w.end,
                location: String::new(),
                meta: "No meetings · protect it".into(),
                kind: "focus".into(),
                ai_created: true,
            };
            self.store.add_event(&ev)?;
            created.push(ev);
        }
        self.store.log("calendar.write", "today", &format!("Blocked {} focus window(s)", created.len()))?;
        Ok(created)
    }

    pub fn note_actions_to_tasks(&self, note_id: &str) -> Result<usize> {
        let settings = self.store.settings()?;
        let me = triage::first_name(&settings.user_name).to_string();
        let notes = self.store.notes()?;
        let note = notes
            .iter()
            .find(|n| n.id == note_id)
            .ok_or_else(|| Error::NotFound(format!("note {note_id}")))?;
        if note.actions_added {
            return Ok(0);
        }
        let mut n = 0;
        for a in note.actions.iter().filter(|a| a.who == me) {
            self.add_task(&a.text, Some(today_local()), "note", &format!("✦ From note \u{201c}{}\u{201d}", note.title))?;
            n += 1;
        }
        self.store.mark_note_actions_added(note_id)?;
        Ok(n)
    }

    pub fn add_note(&self, title: &str, body: &str) -> Result<Note> {
        let note = Note {
            id: Uuid::new_v4().to_string(),
            title: if title.trim().is_empty() { "Untitled".into() } else { title.trim().into() },
            body: body.into(),
            meta: format!("Local · created {}", Local::now().format("%-I:%M %p")),
            tag: None,
            updated_at: Utc::now(),
            actions: vec![],
            actions_added: false,
        };
        self.store.upsert_note(&note)?;
        Ok(note)
    }

    /// Teams card action: either turn the mention into a task or produce a
    /// reply draft. Marks the message handled either way.
    pub fn teams_act(&self, id: &str) -> Result<String> {
        let msgs = self.store.teams_messages()?;
        let m = msgs
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| Error::NotFound(format!("teams message {id}")))?;
        let outcome = if m.suggested_action == "task" {
            let title = format!("{} ({}, {})", summarize_request(&m.text), triage::first_name(&m.who), m.channel);
            self.add_task(&title, Some(today_local() + Duration::days(1)), "teams", "✦ Added by Daybreak from Teams")?;
            format!("Added \u{201c}{}\u{201d} to Tasks, due tomorrow.", title)
        } else {
            format!(
                "Draft: \u{201c}Will do — I'll take a look as soon as it lands and ping you if anything looks off.\u{201d} Send it to {}?",
                triage::first_name(&m.who)
            )
        };
        self.store.set_teams_state(id, false, true)?;
        Ok(outcome)
    }

    pub fn teams_dismiss(&self, id: &str) -> Result<()> {
        self.store.set_teams_state(id, true, true)
    }

    // ── Settings, provider, folders ─────────────────────────────────────────

    pub fn settings(&self) -> Result<Settings> {
        self.store.settings()
    }

    pub fn update_settings(&self, s: Settings) -> Result<Settings> {
        self.store.save_settings(&s)?;
        Ok(s)
    }

    pub fn save_provider(&self, cfg: ProviderConfig, api_key: Option<String>) -> Result<String> {
        if let Some(key) = &api_key {
            secrets::set(secrets::PROVIDER_API_KEY, key)?;
        }
        let mut settings = self.store.settings()?;
        let msg = match cfg.kind {
            ProviderKind::Local => "Saved — Daybreak is using the on-device model. Nothing leaves this machine.".to_string(),
            ProviderKind::Claude | ProviderKind::Openai => format!(
                "Saved — assistant requests now go to your private {} endpoint{}. The API key is in the system keychain; only per-request text is sent, and the offline-only toggle will block this while enabled.",
                if cfg.kind == ProviderKind::Claude { "Claude" } else { "OpenAI" },
                if cfg.model.is_empty() { String::new() } else { format!(" ({})", cfg.model) },
            ),
        };
        settings.provider = cfg;
        self.store.save_settings(&settings)?;
        Ok(msg)
    }

    pub async fn test_provider(&self, cfg: ProviderConfig, api_key: Option<String>) -> Result<ConnectionTest> {
        let settings = self.store.settings()?;
        let key = match api_key {
            Some(k) if !k.is_empty() => Some(k),
            _ => secrets::get(secrets::PROVIDER_API_KEY).unwrap_or(None),
        };
        let provider = match Provider::from_config(&cfg, &settings.security, key) {
            Ok(p) => p,
            Err(Error::OfflineOnly) => {
                return Ok(ConnectionTest {
                    ok: false,
                    message: "✕ Offline-only mode is on — turn it off under Security to use a remote endpoint".into(),
                    latency_ms: 0,
                })
            }
            Err(e) => {
                return Ok(ConnectionTest { ok: false, message: format!("✕ {e}"), latency_ms: 0 })
            }
        };
        Ok(provider.test_connection().await)
    }

    pub fn folders(&self) -> Result<Vec<FolderRule>> {
        self.store.folders()
    }

    pub fn add_folder(&self, path: &str) -> Result<FolderRule> {
        let rule = FolderRule {
            id: Uuid::new_v4().to_string(),
            path: path.trim().to_string(),
            mode: "allow".into(),
            file_count: 0,
            indexed_at: None,
        };
        if rule.path.is_empty() {
            return Err(Error::Invalid("folder path cannot be empty".into()));
        }
        self.store.upsert_folder(&rule)?;
        // Fresh folders index immediately; failures surface but don't lose the rule.
        let stored = self
            .store
            .folders()?
            .into_iter()
            .find(|f| f.path == rule.path)
            .unwrap_or(rule);
        indexer::index_folder(&self.store, &stored)?;
        Ok(stored)
    }

    pub fn set_folder_mode(&self, id: &str, mode: &str) -> Result<()> {
        if mode != "allow" && mode != "deny" {
            return Err(Error::Invalid(format!("unknown folder mode {mode}")));
        }
        self.store.set_folder_mode(id, mode)?;
        if let Some(f) = self.store.folders()?.into_iter().find(|f| f.id == id) {
            indexer::index_folder(&self.store, &f)?;
        }
        self.store.log(
            "folder.mode",
            id,
            if mode == "allow" { "Folder allowed and indexed" } else { "Folder denied — index purged" },
        )?;
        Ok(())
    }

    // ── Microsoft Graph connection ──────────────────────────────────────────

    pub async fn graph_connect_start(&self) -> Result<ConnectStart> {
        let settings = self.store.settings()?;
        let auth = GraphAuth::new(&settings.graph_client_id)?;
        let scopes = graph::scopes_for(&settings.outlook_scopes, &settings.integrations);
        let session = auth.start_device_code(&scopes).await?;
        let out = ConnectStart {
            user_code: session.user_code.clone(),
            verification_uri: session.verification_uri.clone(),
            message: session.message.clone(),
        };
        *self.device_session.lock().unwrap() = Some(session);
        Ok(out)
    }

    /// Poll the pending device-code session once. Returns true when connected.
    pub async fn graph_connect_poll(&self) -> Result<bool> {
        let session = self
            .device_session
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| Error::NotConnected("no sign-in in progress".into()))?;
        let settings = self.store.settings()?;
        let auth = GraphAuth::new(&settings.graph_client_id)?;
        match auth.poll_device_code(&session).await? {
            None => Ok(false),
            Some(tokens) => {
                if let Some(rt) = &tokens.refresh_token {
                    secrets::set(secrets::GRAPH_REFRESH_TOKEN, rt)?;
                }
                let mut s = settings;
                s.outlook_connected = true;
                self.store.save_settings(&s)?;
                *self.device_session.lock().unwrap() = None;
                self.store.log("account.connect", "outlook", "Signed in via device code")?;
                // First sync happens right away with the fresh access token.
                let _ = self.run_sync(&tokens.access_token).await;
                Ok(true)
            }
        }
    }

    pub fn graph_disconnect(&self) -> Result<()> {
        secrets::delete(secrets::GRAPH_REFRESH_TOKEN)?;
        let mut s = self.store.settings()?;
        s.outlook_connected = false;
        s.last_sync = None;
        self.store.save_settings(&s)?;
        self.store.log("account.disconnect", "outlook", "Signed out — mail & calendar paused")?;
        Ok(())
    }

    async fn fresh_access_token(&self) -> Result<String> {
        let settings = self.store.settings()?;
        let refresh = secrets::get(secrets::GRAPH_REFRESH_TOKEN)?
            .ok_or_else(|| Error::NotConnected("Outlook is not connected".into()))?;
        let auth = GraphAuth::new(&settings.graph_client_id)?;
        let scopes = graph::scopes_for(&settings.outlook_scopes, &settings.integrations);
        let tokens = auth.refresh(&refresh, &scopes).await?;
        if let Some(rt) = &tokens.refresh_token {
            secrets::set(secrets::GRAPH_REFRESH_TOKEN, rt)?;
        }
        Ok(tokens.access_token)
    }

    pub async fn sync_now(&self) -> Result<String> {
        let settings = self.store.settings()?;
        if !settings.outlook_connected {
            return Err(Error::NotConnected("Outlook is not connected".into()));
        }
        let token = self.fresh_access_token().await?;
        self.run_sync(&token).await
    }

    async fn run_sync(&self, access_token: &str) -> Result<String> {
        let mut settings = self.store.settings()?;
        let sync = GraphSync::new(access_token);
        let mut parts = vec![];
        if settings.outlook_scopes.mail {
            parts.push(format!("{} mail", sync.sync_mail(&self.store, &settings.user_name).await?));
            sync.sync_followups(&self.store).await?;
        }
        if settings.outlook_scopes.calendar {
            parts.push(format!("{} events", sync.sync_calendar(&self.store).await?));
        }
        if settings.integrations.teams {
            parts.push(format!("{} mentions", sync.sync_teams(&self.store, &settings.user_name).await?));
        }
        if settings.integrations.onenote {
            parts.push(format!("{} notes", sync.sync_onenote(&self.store).await?));
        }
        settings.last_sync = Some(Utc::now());
        self.store.save_settings(&settings)?;
        Ok(format!("Synced: {}", parts.join(", ")))
    }
}

/// Compress a Teams mention into a short task title.
fn summarize_request(text: &str) -> String {
    let cleaned = text.replace('@', "");
    let lower = cleaned.to_lowercase();
    for cue in ["can you ", "reminder — ", "reminder - ", "reminder: "] {
        if let Some(idx) = lower.find(cue) {
            let rest = &cleaned[idx + cue.len()..];
            let end = rest.find(['?', '.', '!']).unwrap_or(rest.len());
            let mut s = rest[..end].trim().to_string();
            if let Some(first) = s.get(0..1) {
                s = format!("{}{}", first.to_uppercase(), &s[1..]);
            }
            return s;
        }
    }
    cleaned.chars().take(60).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn confirm_before_send_gate_blocks_unconfirmed_sends() {
        let engine = Engine::new_in_memory().unwrap();
        let email_id = engine.inbox().unwrap().emails[0].id.clone();
        let err = engine.send_reply(&email_id, "hello", false).await.unwrap_err();
        assert!(matches!(err, Error::ConfirmationRequired(_)));

        // Confirmed but offline → outbox, not a silent drop.
        let msg = engine.send_reply(&email_id, "hello", true).await.unwrap();
        assert!(msg.contains("outbox"));
    }

    #[tokio::test]
    async fn chat_answers_locally_and_persists() {
        let engine = Engine::new_in_memory().unwrap();
        let ex = engine.chat("plan my afternoon").await.unwrap();
        assert_eq!(ex.messages.len(), 2);
        assert_eq!(ex.messages[0].role, "me");
        assert_eq!(ex.messages[1].role, "ai");
        assert!(ex.messages[1].text.to_lowercase().contains("afternoon"));
        // Seed message + the two new ones.
        assert!(engine.chat_history().unwrap().len() >= 3);
    }

    #[test]
    fn dashboard_has_agenda_tasks_and_nudges() {
        let engine = Engine::new_in_memory().unwrap();
        let d = engine.dashboard().unwrap();
        assert!(d.greeting.starts_with("Good"));
        assert!(!d.due_today.is_empty());
        assert_eq!(d.nudges.len(), 3);
        assert!(d.nudges[0].age_days >= d.nudges[1].age_days);
        assert!(d.briefing.contains("Maya"));
    }

    #[test]
    fn week_view_covers_five_days() {
        let engine = Engine::new_in_memory().unwrap();
        let w = engine.week().unwrap();
        assert_eq!(w.days.len(), 5);
        assert_eq!(w.days.iter().filter(|d| d.is_today).count(), if today_local().weekday().num_days_from_monday() > 4 { 0 } else { 1 });
        assert!(!w.busiest_day.is_empty());
    }

    #[test]
    fn archive_fyi_clears_notifications() {
        let engine = Engine::new_in_memory().unwrap();
        let before = engine.inbox().unwrap();
        assert!(before.fyi > 0);
        let n = engine.archive_fyi().unwrap();
        assert_eq!(n, before.fyi);
        assert_eq!(engine.inbox().unwrap().fyi, 0);
    }

    #[test]
    fn note_actions_become_my_tasks_once() {
        let engine = Engine::new_in_memory().unwrap();
        let note_id = engine.notes().unwrap()[0].id.clone();
        let n = engine.note_actions_to_tasks(&note_id).unwrap();
        assert_eq!(n, 2, "only Maya's action items become tasks");
        assert_eq!(engine.note_actions_to_tasks(&note_id).unwrap(), 0, "idempotent");
        let tasks = engine.store.tasks().unwrap();
        assert!(tasks.iter().any(|t| t.title.contains("on-call rotation")));
    }

    #[test]
    fn teams_task_action_creates_task_and_marks_handled() {
        let engine = Engine::new_in_memory().unwrap();
        let msg = engine.teams().unwrap().into_iter().find(|m| m.suggested_action == "task").unwrap();
        let outcome = engine.teams_act(&msg.id).unwrap();
        assert!(outcome.contains("Added"));
        assert!(engine.teams().unwrap().iter().find(|m| m.id == msg.id).unwrap().handled);
        assert!(engine.store.tasks().unwrap().iter().any(|t| t.source == "teams"));
    }

    #[test]
    fn summarize_request_extracts_the_ask() {
        assert_eq!(
            summarize_request("@Maya can you approve the deploy freeze for Friday? Need a yes."),
            "Approve the deploy freeze for Friday"
        );
    }

    #[test]
    fn folder_deny_purges_index() {
        let engine = Engine::new_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("doc.txt"), "x").unwrap();
        let rule = engine.add_folder(dir.path().to_str().unwrap()).unwrap();
        let f = engine.folders().unwrap().into_iter().find(|f| f.id == rule.id).unwrap();
        assert_eq!(f.file_count, 1);
        engine.set_folder_mode(&rule.id, "deny").unwrap();
        let f = engine.folders().unwrap().into_iter().find(|f| f.id == rule.id).unwrap();
        assert_eq!(f.file_count, 0);
    }

    #[test]
    fn block_focus_time_writes_ai_events() {
        let engine = Engine::new_in_memory().unwrap();
        let created = engine.block_focus_time().unwrap();
        for ev in &created {
            assert!(ev.ai_created);
            assert_eq!(ev.kind, "focus");
        }
    }
}
