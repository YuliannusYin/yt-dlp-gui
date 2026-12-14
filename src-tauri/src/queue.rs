use crate::settings::Settings;
use crate::ytdlp::args::{build_args, BuildArgsInput};
use crate::ytdlp::progress::{parse_progress_line, stage_from_line};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{Mutex, Notify, Semaphore};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum TaskState {
    Queued,
    Running,
    Done,
    Failed { message: String },
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub out_dir: String,
    pub options: crate::ytdlp::args::DownloadOptions,
    #[serde(flatten)]
    pub state: TaskState,
    pub percent: f64,
    pub speed: String,
    pub eta: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

impl Task {
    pub fn reset_for_retry(&mut self) {
        self.state = TaskState::Queued;
        self.percent = 0.0;
        self.speed = String::new();
        self.eta = String::new();
        self.stage = "queued".into();
        self.downloaded_bytes = 0;
        self.total_bytes = None;
    }
}

#[derive(Debug, Clone)]
pub struct NewTask {
    pub url: String,
    pub title: String,
    pub out_dir: String,
    pub options: crate::ytdlp::args::DownloadOptions,
}

/// 队列变化的出口；Tauri 实现 = emit 事件，测试实现 = no-op
pub trait EventSink: Send + Sync + 'static {
    fn emit_queue_changed(&self, snapshot: Vec<Task>);
}

pub struct TauriSink {
    pub app: tauri::AppHandle,
}

impl EventSink for TauriSink {
    fn emit_queue_changed(&self, snapshot: Vec<Task>) {
        use tauri::Emitter;
        let _ = self.app.emit("queue-changed", &snapshot);
    }
}

pub struct TaskHandle {
    pub task: Arc<Mutex<Task>>,
    pub child_pid: Mutex<Option<u32>>,
    pub cancel: Arc<Notify>,
}

pub struct QueueManager {
    tasks: Arc<Mutex<Vec<Arc<TaskHandle>>>>,
    sem: Arc<Semaphore>,
    next_id: AtomicU64,
    sink: Arc<dyn EventSink>,
}

impl QueueManager {
    pub fn new(sink: Arc<dyn EventSink>, concurrency: u32) -> Self {
        Self {
            tasks: Arc::new(Mutex::new(Vec::new())),
            sem: Arc::new(Semaphore::new(concurrency.max(1) as usize)),
            next_id: AtomicU64::new(1),
            sink,
        }
    }

    pub async fn enqueue(&self, reqs: Vec<NewTask>, settings: Settings) -> Vec<u64> {
        let mut ids = Vec::new();
        let mut new_handles = Vec::new();
        {
            let mut tasks = self.tasks.lock().await;
            for r in reqs {
                let id = self.next_id.fetch_add(1, Ordering::SeqCst);
                let th = Arc::new(TaskHandle {
                    task: Arc::new(Mutex::new(Task {
                        id,
                        url: r.url,
                        title: r.title,
                        out_dir: r.out_dir,
                        options: r.options,
                        state: TaskState::Queued,
                        percent: 0.0,
                        speed: String::new(),
                        eta: String::new(),
                        stage: "queued".into(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                    })),
                    child_pid: Mutex::new(None),
                    cancel: Arc::new(Notify::new()),
                });
                tasks.push(th.clone());
                new_handles.push(th);
                ids.push(id);
            }
        }
        for th in new_handles {
            self.spawn_runner(th, settings.clone());
        }
        self.emit().await;
        ids
    }

    fn spawn_runner(&self, th: Arc<TaskHandle>, settings: Settings) {
        let tasks = self.tasks.clone();
        let sem = self.sem.clone();
        let sink = self.sink.clone();
        tokio::spawn(async move {
            run_one(tasks, sem, sink, th, settings).await;
        });
    }

    async fn find(&self, id: u64) -> Option<Arc<TaskHandle>> {
        let handles = self.tasks.lock().await;
        for th in handles.iter() {
            if th.task.lock().await.id == id {
                return Some(th.clone());
            }
        }
        None
    }

    pub async fn cancel(&self, id: u64) -> Result<(), String> {
        let th = self.find(id).await.ok_or("任务不存在")?;
        {
            let mut t = th.task.lock().await;
            match t.state {
                TaskState::Queued => t.state = TaskState::Cancelled,
                TaskState::Running => th.cancel.notify_one(),
                _ => {}
            }
        }
        self.emit().await;
        Ok(())
    }

    pub async fn retry(&self, id: u64, settings: Settings) -> Result<(), String> {
        let th = self.find(id).await.ok_or("任务不存在")?;
        {
            let t = th.task.lock().await;
            match t.state {
                TaskState::Running | TaskState::Queued => return Err("任务正在进行中".into()),
                _ => {}
            }
        }
        th.task.lock().await.reset_for_retry();
        self.spawn_runner(th, settings);
        self.emit().await;
        Ok(())
    }

    pub async fn remove(&self, id: u64) -> Result<(), String> {
        let mut remove_idx: Option<usize> = None;
        {
            let handles = self.tasks.lock().await;
            for (i, th) in handles.iter().enumerate() {
                let t = th.task.lock().await;
                if t.id == id {
                    if matches!(t.state, TaskState::Running) {
                        return Err("任务正在运行，请先取消".into());
                    }
                    remove_idx = Some(i);
                    break;
                }
            }
        }
        if let Some(i) = remove_idx {
            self.tasks.lock().await.remove(i);
            self.emit().await;
            Ok(())
        } else {
            Err("任务不存在".into())
        }
    }

    pub async fn snapshot(&self) -> Vec<Task> {
        snapshot_of(&self.tasks).await
    }

    pub async fn emit(&self) {
        let snap = self.snapshot().await;
        self.sink.emit_queue_changed(snap);
    }
}

async fn snapshot_of(tasks: &Mutex<Vec<Arc<TaskHandle>>>) -> Vec<Task> {
    let handles = tasks.lock().await;
    let mut out = Vec::with_capacity(handles.len());
    for th in handles.iter() {
        out.push(th.task.lock().await.clone());
    }
    out
}

async fn emit_tasks(tasks: &Mutex<Vec<Arc<TaskHandle>>>, sink: &Arc<dyn EventSink>) {
    sink.emit_queue_changed(snapshot_of(tasks).await);
}

fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x08000000)
            .output();
    }
}

/// 单个任务的执行体：拿并发许可 → spawn yt-dlp → 解析进度 → 收尾
async fn run_one(
    tasks: Arc<Mutex<Vec<Arc<TaskHandle>>>>,
    sem: Arc<Semaphore>,
    sink: Arc<dyn EventSink>,
    th: Arc<TaskHandle>,
    settings: Settings,
) {
    let permit = sem.acquire_owned().await.expect("semaphore open");

    // 排队期间被取消
    if matches!(th.task.lock().await.state, TaskState::Cancelled) {
        return;
    }

    {
        let mut t = th.task.lock().await;
        t.state = TaskState::Running;
        t.stage = "downloading".into();
    }
    emit_tasks(&tasks, &sink).await;

    let (url, out_dir, options) = {
        let t = th.task.lock().await;
        (t.url.clone(), t.out_dir.clone(), t.options.clone())
    };
    let argv = build_args(BuildArgsInput { url: &url, out_dir: &out_dir, options: &options, settings: &settings });
    let exe = crate::ytdlp::resolve_ytdlp_path(&settings.ytdlp_path);

    let mut cmd = tokio::process::Command::new(&exe);
    cmd.args(&argv)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let mut t = th.task.lock().await;
            t.state = TaskState::Failed { message: format!("无法启动 yt-dlp：{e}") };
            drop(t);
            emit_tasks(&tasks, &sink).await;
            return;
        }
    };
    *th.child_pid.lock().await = child.id();

    // stdout 仅排空（-J 模式才有内容），防止管道阻塞
    let mut stdout = child.stdout.take().expect("stdout piped");
    tokio::spawn(async move {
        let mut buf = Vec::new();
        use tokio::io::AsyncReadExt;
        let _ = stdout.read_to_end(&mut buf).await;
    });

    // stderr 承载全部日志：GUIP 进度行 + [Merger]/[ExtractAudio] 阶段 + 错误末行
    let stderr = child.stderr.take().expect("stderr piped");
    let th_err = th.clone();
    let sink_err = sink.clone();
    let tasks_err = tasks.clone();
    let err_reader = tokio::spawn(async move {
        let mut buf = BufReader::new(stderr);
        let mut line = String::new();
        let mut last = String::new();
        loop {
            line.clear();
            match buf.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let l = line.trim_end();
                    if !l.trim().is_empty() {
                        last = l.to_string();
                    }
                    let mut stage_changed = None;
                    if let Some(p) = parse_progress_line(l) {
                        let mut t = th_err.task.lock().await;
                        t.percent = p.percent;
                        t.speed = p.speed;
                        t.eta = p.eta;
                        t.downloaded_bytes = p.downloaded_bytes;
                        t.total_bytes = p.total_bytes;
                    } else if let Some(stage) = stage_from_line(l) {
                        stage_changed = Some(stage);
                    }
                    let need_emit = {
                        let mut t = th_err.task.lock().await;
                        if let Some(stage) = stage_changed {
                            t.stage = stage.to_string();
                        }
                        stage_changed.is_some()
                    };
                    if need_emit {
                        emit_tasks(&tasks_err, &sink_err).await;
                    }
                }
            }
        }
        last
    });
    // 进度行也要推送（与阶段不同，进度更新不 emit 会卡住进度条）
    // ——见下方 reader_progress：stderr 中 GUIP 行更新数值后统一 emit
    let th_prog = th.clone();
    let sink_prog = sink.clone();
    let tasks_prog = tasks.clone();
    let progress_notifier = tokio::spawn(async move {
        let mut last_percent = -1.0f64;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            let t = th_prog.task.lock().await;
            if (t.percent - last_percent).abs() > f64::EPSILON {
                last_percent = t.percent;
                drop(t);
                emit_tasks(&tasks_prog, &sink_prog).await;
            }
        }
    });

    tokio::select! {
        st = child.wait() => {
            progress_notifier.abort();
            let last_err = err_reader.await.unwrap_or_default();
            let mut t = th.task.lock().await;
            match st {
                Ok(s) if s.success() => {
                    t.state = TaskState::Done;
                    t.percent = 100.0;
                    t.stage = "done".into();
                }
                Ok(_) => {
                    t.state = TaskState::Failed { message: crate::ytdlp::humanize_error(&last_err) };
                }
                Err(e) => {
                    t.state = TaskState::Failed { message: format!("进程错误：{e}") };
                }
            }
        }
        _ = th.cancel.notified() => {
            progress_notifier.abort();
            if let Some(pid) = *th.child_pid.lock().await {
                kill_tree(pid);
            }
            let _ = child.kill().await;
            let _ = err_reader.await;
            let mut t = th.task.lock().await;
            t.state = TaskState::Cancelled;
            t.stage = "cancelled".into();
        }
    }
    drop(permit);
    emit_tasks(&tasks, &sink).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytdlp::args::DownloadOptions;

    fn sample_task() -> Task {
        Task {
            id: 7,
            url: "https://example.com/v".into(),
            title: "测试视频".into(),
            out_dir: "D:\\Videos".into(),
            options: DownloadOptions::default(),
            state: TaskState::Queued,
            percent: 0.0,
            speed: String::new(),
            eta: String::new(),
            stage: "queued".into(),
            downloaded_bytes: 0,
            total_bytes: None,
        }
    }

    #[test]
    fn queued_task_serializes_with_flat_state() {
        let t = sample_task();
        let v: serde_json::Value = serde_json::to_value(&t).unwrap();
        assert_eq!(v["state"], "queued");
        assert_eq!(v["outDir"], "D:\\Videos");
        assert_eq!(v["id"], 7);
    }

    #[test]
    fn failed_task_includes_message() {
        let mut t = sample_task();
        t.state = TaskState::Failed { message: "网络错误".into() };
        let v: serde_json::Value = serde_json::to_value(&t).unwrap();
        assert_eq!(v["state"], "failed");
        assert_eq!(v["message"], "网络错误");
    }

    #[test]
    fn reset_for_retry_clears_progress() {
        let mut t = sample_task();
        t.state = TaskState::Failed { message: "x".into() };
        t.percent = 55.0;
        t.downloaded_bytes = 123;
        t.total_bytes = Some(456);
        t.reset_for_retry();
        assert_eq!(t.state, TaskState::Queued);
        assert_eq!(t.percent, 0.0);
        assert_eq!(t.downloaded_bytes, 0);
        assert_eq!(t.total_bytes, None);
    }

    struct NoopSink;
    impl EventSink for NoopSink {
        fn emit_queue_changed(&self, _s: Vec<Task>) {}
    }

    #[tokio::test]
    async fn manager_starts_empty() {
        let m = QueueManager::new(std::sync::Arc::new(NoopSink), 2);
        assert!(m.snapshot().await.is_empty());
    }
}
