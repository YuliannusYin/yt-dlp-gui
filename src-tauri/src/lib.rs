mod commands;
mod queue;
mod settings;
mod ytdlp;

use queue::TauriSink;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            use tauri::Manager;
            let data_dir = app.path().app_data_dir()?;
            let store = settings::SettingsStore::new(data_dir.join("settings.json"));
            let init = store.load();
            let sink: std::sync::Arc<dyn queue::EventSink> =
                std::sync::Arc::new(TauriSink { app: app.handle().clone() });
            let queue = std::sync::Arc::new(queue::QueueManager::new(sink, init.concurrency));
            app.manage(commands::AppCtx { settings: store, queue });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::extract_info,
            commands::enqueue,
            commands::list_tasks,
            commands::cancel_task,
            commands::retry_task,
            commands::remove_task,
            commands::check_environment,
            commands::open_folder,
            commands::pick_folder,
            commands::pick_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
