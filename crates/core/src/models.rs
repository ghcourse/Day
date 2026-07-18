use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

// ── Tasks ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub notes: String,
    /// Local calendar date the task is due, if any.
    pub due: Option<NaiveDate>,
    pub done: bool,
    /// Where the task came from: "user", "email", "teams", "note".
    pub source: String,
    /// Human label shown next to the source, e.g. "Added by Daybreak from email".
    pub source_label: String,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskBucket {
    Overdue,
    Today,
    ThisWeek,
    Later,
    NoDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskGroup {
    pub bucket: TaskBucket,
    pub label: String,
    pub items: Vec<Task>,
}

// ── Calendar ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub title: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub location: String,
    pub meta: String,
    /// "meeting" | "focus" | "prep"
    pub kind: String,
    /// True when Daybreak created the event (e.g. a prep block).
    pub ai_created: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayColumn {
    pub name: String,
    pub date: NaiveDate,
    pub is_today: bool,
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FocusWindow {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub minutes: i64,
}

// ── Mail ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriageTag {
    NeedsReply,
    TurnedIntoTask,
    Fyi,
    None,
}

impl TriageTag {
    pub fn as_str(&self) -> &'static str {
        match self {
            TriageTag::NeedsReply => "needs_reply",
            TriageTag::TurnedIntoTask => "turned_into_task",
            TriageTag::Fyi => "fyi",
            TriageTag::None => "none",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "needs_reply" => TriageTag::NeedsReply,
            "turned_into_task" => TriageTag::TurnedIntoTask,
            "fyi" => TriageTag::Fyi,
            _ => TriageTag::None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Email {
    pub id: String,
    pub from_name: String,
    pub from_email: String,
    pub subject: String,
    pub snippet: String,
    pub body: String,
    pub received_at: DateTime<Utc>,
    pub unread: bool,
    pub tag: TriageTag,
    /// Locally drafted suggested reply. Never sent without explicit approval.
    pub draft: Option<String>,
    pub archived: bool,
}

// ── Follow-ups ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FollowUp {
    pub id: String,
    pub who: String,
    pub email: String,
    pub thread: String,
    pub sent_at: DateTime<Utc>,
    /// Age in whole days, computed at read time.
    pub age_days: i64,
    /// True when the thread has waited long enough to flag prominently.
    pub hot: bool,
    pub resolved: bool,
}

// ── Notes ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteAction {
    pub text: String,
    pub who: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    pub meta: String,
    pub tag: Option<String>,
    pub updated_at: DateTime<Utc>,
    pub actions: Vec<NoteAction>,
    pub actions_added: bool,
}

// ── Teams ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamsMessage {
    pub id: String,
    pub who: String,
    pub channel: String,
    pub text: String,
    pub at: DateTime<Utc>,
    /// "task" → offer to add as task, "reply" → offer to draft a reply.
    pub suggested_action: String,
    pub dismissed: bool,
    pub handled: bool,
}

// ── Assistant ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    /// "me" | "ai"
    pub role: String,
    pub text: String,
    pub at: DateTime<Utc>,
}

// ── Settings ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OutlookScopes {
    pub mail: bool,
    pub calendar: bool,
    pub contacts: bool,
}

impl Default for OutlookScopes {
    fn default() -> Self {
        Self { mail: true, calendar: true, contacts: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityOptions {
    /// Drafts always need explicit approval before any email leaves.
    pub confirm_before_send: bool,
    /// Block all network calls from the assistant.
    pub offline_only: bool,
    /// Lock the app after 10 minutes idle.
    pub idle_lock: bool,
}

impl Default for SecurityOptions {
    fn default() -> Self {
        Self { confirm_before_send: true, offline_only: true, idle_lock: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Integrations {
    pub teams: bool,
    pub onenote: bool,
}

impl Default for Integrations {
    fn default() -> Self {
        Self { teams: true, onenote: true }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    Local,
    Claude,
    Openai,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    /// Endpoint base URL for remote providers (private gateway).
    pub url: String,
    /// Model name, e.g. "claude-sonnet-4-5" or "gpt-4o".
    pub model: String,
    /// Optional URL of a local llama.cpp / Ollama-compatible server. When
    /// empty, the built-in deterministic assistant answers from local data.
    pub local_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub accent: String,
    pub user_name: String,
    pub user_email: String,
    pub outlook_connected: bool,
    pub outlook_scopes: OutlookScopes,
    pub security: SecurityOptions,
    pub integrations: Integrations,
    pub provider: ProviderConfig,
    /// Azure AD application (client) id used for Microsoft Graph sign-in.
    pub graph_client_id: String,
    pub last_sync: Option<DateTime<Utc>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "light".into(),
            accent: "#4f6df5".into(),
            user_name: "Maya Chen".into(),
            user_email: "maya.chen@northbeam.co".into(),
            outlook_connected: false,
            outlook_scopes: OutlookScopes::default(),
            security: SecurityOptions::default(),
            integrations: Integrations::default(),
            provider: ProviderConfig::default(),
            graph_client_id: String::new(),
            last_sync: None,
        }
    }
}

// ── Folders / local file access ──────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderRule {
    pub id: String,
    pub path: String,
    /// "allow" | "deny"
    pub mode: String,
    pub file_count: i64,
    pub indexed_at: Option<DateTime<Utc>>,
}

// ── Activity log ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub id: i64,
    pub at: DateTime<Utc>,
    /// e.g. "mail.read", "calendar.read", "file.index", "ai.request"
    pub action: String,
    pub target: String,
    pub detail: String,
}
