use crate::queue::{NewTask, QueueManager};
use crate::settings::Settings;
use crate::ytdlp;
use crate::ytdlp::args::{self, DownloadOptions};
use crate::ytdlp::info;
use serde::Deserialize;
use tauri::{AppHandle, Manager, State};

pub struct AppCtx {
    pub settings: crate::settings::SettingsStore,
    pub queue: std::sync::Arc<QueueManager>,
}

fn load_settings(app: &AppHandle) -> Settings {
    app.state::<AppCtx>().settings.load()
}

fn queue_of(app: &AppHandle) -> std::sync::Arc<QueueManager> {
    let ctx: State<AppCtx> = app.state::<AppCtx>();
    ctx.queue.clone()
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<Settings, String> {
    Ok(load_settings(&app))
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    app.state::<AppCtx>().settings.save(&settings)?;
    Ok(())
}

#[tauri::command]
pub async fn extract_info(app: AppHandle, url: String) -> Result<info::ExtractResult, String> {
    let settings = load_settings(&app);
    let mut argv: Vec<String> = vec!["-J".into(), "--flat-playlist".into(), "--no-colors".into()];
    argv.extend(args::cookie_args(&settings));
    argv.extend(args::proxy_args(&settings));
    argv.push(url);
    let out = ytdlp::run_ytdlp_json(&argv, &settings).await?;
    info::parse_info_json(&out)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueItem {
    pub url: String,
    pub title: String,
    pub options: DownloadOptions,
}

#[tauri::command]
pub async fn enqueue(app: AppHandle, items: Vec<EnqueueItem>) -> Result<Vec<u64>, String> {
    let settings = load_settings(&app);
    let out_dir = settings.download_dir.clone();
    let reqs: Vec<NewTask> = items
        .into_iter()
        .map(|i| NewTask { url: i.url, title: i.title, out_dir: out_dir.clone(), options: i.options })
        .collect();
    Ok(queue_of(&app).enqueue(reqs, settings).await)
}

#[tauri::command]
pub async fn list_tasks(app: AppHandle) -> Result<Vec<crate::queue::Task>, String> {
    Ok(queue_of(&app).snapshot().await)
}

#[tauri::command]
pub async fn cancel_task(app: AppHandle, id: u64) -> Result<(), String> {
    queue_of(&app).cancel(id).await
}

#[tauri::command]
pub async fn retry_task(app: AppHandle, id: u64) -> Result<(), String> {
    let settings = load_settings(&app);
    queue_of(&app).retry(id, settings).await
}

#[tauri::command]
pub async fn remove_task(app: AppHandle, id: u64) -> Result<(), String> {
    queue_of(&app).remove(id).await
}

#[tauri::command]
pub fn check_environment(app: AppHandle) -> ytdlp::EnvStatus {
    let settings = load_settings(&app);
    ytdlp::check_environment(&settings)
}

#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |p| {
        let _ = tx.send(p.and_then(|f| f.into_path().ok()).map(|pb| pb.to_string_lossy().into_owned()));
    });
    rx.await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pick_file(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_file(move |p| {
        let _ = tx.send(p.and_then(|f| f.into_path().ok()).map(|pb| pb.to_string_lossy().into_owned()));
    });
    rx.await.map_err(|e| e.to_string())
}
