//! Tauri command layer — a thin, typed bridge between the webview and the
//! core engine. Errors cross the bridge as strings; the UI renders them.

use chrono::NaiveDate;
use daybreak_core::ai::ConnectionTest;
use daybreak_core::engine::{ChatExchange, ConnectStart, Dashboard, InboxView, WeekView};
use daybreak_core::models::*;
use daybreak_core::Engine;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

type CmdResult<T> = Result<T, String>;

fn err(e: daybreak_core::Error) -> String {
    e.to_string()
}

#[tauri::command]
pub fn get_dashboard(engine: State<'_, Engine>) -> CmdResult<Dashboard> {
    engine.dashboard().map_err(err)
}

#[tauri::command]
pub fn get_week(engine: State<'_, Engine>) -> CmdResult<WeekView> {
    engine.week().map_err(err)
}

#[tauri::command]
pub fn get_inbox(engine: State<'_, Engine>) -> CmdResult<InboxView> {
    engine.inbox().map_err(err)
}

#[tauri::command]
pub fn select_email(engine: State<'_, Engine>, id: String) -> CmdResult<Email> {
    engine.select_email(&id).map_err(err)
}

#[tauri::command]
pub async fn send_reply(
    engine: State<'_, Engine>,
    id: String,
    body: String,
    confirmed: bool,
) -> CmdResult<String> {
    engine.send_reply(&id, &body, confirmed).await.map_err(err)
}

#[tauri::command]
pub fn archive_fyi(engine: State<'_, Engine>) -> CmdResult<usize> {
    engine.archive_fyi().map_err(err)
}

#[tauri::command]
pub fn get_tasks(engine: State<'_, Engine>) -> CmdResult<Vec<TaskGroup>> {
    engine.tasks_grouped().map_err(err)
}

#[tauri::command]
pub fn toggle_task(engine: State<'_, Engine>, id: String) -> CmdResult<bool> {
    engine.toggle_task(&id).map_err(err)
}

#[tauri::command]
pub fn add_task(engine: State<'_, Engine>, title: String, due: Option<String>) -> CmdResult<Task> {
    let due = due.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok());
    engine.add_task(&title, due, "user", "").map_err(err)
}

#[tauri::command]
pub fn get_stale_task_count(engine: State<'_, Engine>) -> CmdResult<usize> {
    engine.stale_task_count().map_err(err)
}

#[tauri::command]
pub fn get_followups(engine: State<'_, Engine>) -> CmdResult<Vec<FollowUp>> {
    engine.followups().map_err(err)
}

#[tauri::command]
pub fn get_followup_nudge(engine: State<'_, Engine>, id: String) -> CmdResult<String> {
    engine.followup_nudge(&id).map_err(err)
}

#[tauri::command]
pub fn get_notes(engine: State<'_, Engine>) -> CmdResult<Vec<Note>> {
    engine.notes().map_err(err)
}

#[tauri::command]
pub fn add_note(engine: State<'_, Engine>, title: String, body: String) -> CmdResult<Note> {
    engine.add_note(&title, &body).map_err(err)
}

#[tauri::command]
pub fn note_actions_to_tasks(engine: State<'_, Engine>, id: String) -> CmdResult<usize> {
    engine.note_actions_to_tasks(&id).map_err(err)
}

#[tauri::command]
pub fn get_teams(engine: State<'_, Engine>) -> CmdResult<Vec<TeamsMessage>> {
    engine.teams().map_err(err)
}

#[tauri::command]
pub fn teams_act(engine: State<'_, Engine>, id: String) -> CmdResult<String> {
    engine.teams_act(&id).map_err(err)
}

#[tauri::command]
pub fn teams_dismiss(engine: State<'_, Engine>, id: String) -> CmdResult<()> {
    engine.teams_dismiss(&id).map_err(err)
}

#[tauri::command]
pub async fn chat(engine: State<'_, Engine>, message: String) -> CmdResult<ChatExchange> {
    engine.chat(&message).await.map_err(err)
}

#[tauri::command]
pub fn get_chat_history(engine: State<'_, Engine>) -> CmdResult<Vec<ChatMessage>> {
    engine.chat_history().map_err(err)
}

#[tauri::command]
pub fn get_settings(engine: State<'_, Engine>) -> CmdResult<Settings> {
    engine.settings().map_err(err)
}

#[tauri::command]
pub fn update_settings(engine: State<'_, Engine>, settings: Settings) -> CmdResult<Settings> {
    engine.update_settings(settings).map_err(err)
}

#[tauri::command]
pub fn save_provider(
    engine: State<'_, Engine>,
    config: ProviderConfig,
    api_key: Option<String>,
) -> CmdResult<String> {
    engine.save_provider(config, api_key).map_err(err)
}

#[tauri::command]
pub async fn test_provider(
    engine: State<'_, Engine>,
    config: ProviderConfig,
    api_key: Option<String>,
) -> CmdResult<ConnectionTest> {
    engine.test_provider(config, api_key).await.map_err(err)
}

#[tauri::command]
pub fn get_folders(engine: State<'_, Engine>) -> CmdResult<Vec<FolderRule>> {
    engine.folders().map_err(err)
}

/// Opens the native folder picker; access is granted per-folder, so the
/// assistant can never wander outside what the user approves.
#[tauri::command]
pub async fn pick_and_add_folder(
    app: tauri::AppHandle,
    engine: State<'_, Engine>,
) -> CmdResult<Option<FolderRule>> {
    let picked = app.dialog().file().blocking_pick_folder();
    match picked {
        Some(path) => {
            let path = path
                .into_path()
                .map_err(|e| format!("could not resolve folder: {e}"))?;
            let rule = engine.add_folder(&path.to_string_lossy()).map_err(err)?;
            Ok(Some(rule))
        }
        None => Ok(None),
    }
}

#[tauri::command]
pub fn set_folder_mode(engine: State<'_, Engine>, id: String, mode: String) -> CmdResult<()> {
    engine.set_folder_mode(&id, &mode).map_err(err)
}

#[tauri::command]
pub fn get_activity(engine: State<'_, Engine>) -> CmdResult<Vec<ActivityEntry>> {
    engine.activity().map_err(err)
}

#[tauri::command]
pub fn block_focus_time(engine: State<'_, Engine>) -> CmdResult<Vec<Event>> {
    engine.block_focus_time().map_err(err)
}

#[tauri::command]
pub async fn graph_connect_start(engine: State<'_, Engine>) -> CmdResult<ConnectStart> {
    engine.graph_connect_start().await.map_err(err)
}

#[tauri::command]
pub async fn graph_connect_poll(engine: State<'_, Engine>) -> CmdResult<bool> {
    engine.graph_connect_poll().await.map_err(err)
}

#[tauri::command]
pub fn graph_disconnect(engine: State<'_, Engine>) -> CmdResult<()> {
    engine.graph_disconnect().map_err(err)
}

#[tauri::command]
pub async fn sync_now(engine: State<'_, Engine>) -> CmdResult<String> {
    engine.sync_now().await.map_err(err)
}
