mod commands;

use daybreak_core::Engine;
use tauri::Manager;

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let engine = Engine::new(&data_dir)
                .map_err(|e| format!("failed to open local database: {e}"))?;
            app.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard,
            commands::get_week,
            commands::get_inbox,
            commands::select_email,
            commands::send_reply,
            commands::archive_fyi,
            commands::get_tasks,
            commands::toggle_task,
            commands::add_task,
            commands::get_stale_task_count,
            commands::get_followups,
            commands::get_followup_nudge,
            commands::get_notes,
            commands::add_note,
            commands::note_actions_to_tasks,
            commands::get_teams,
            commands::teams_act,
            commands::teams_dismiss,
            commands::chat,
            commands::get_chat_history,
            commands::get_settings,
            commands::update_settings,
            commands::save_provider,
            commands::test_provider,
            commands::get_folders,
            commands::pick_and_add_folder,
            commands::set_folder_mode,
            commands::get_activity,
            commands::block_focus_time,
            commands::graph_connect_start,
            commands::graph_connect_poll,
            commands::graph_disconnect,
            commands::sync_now,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Daybreak");
}
