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
    // 中文 Windows 上 Python 子进程管道输出默认是 ANSI/GBK，强制 UTF-8，
    // 保证日志、错误信息不出现乱码
    cmd.env("PYTHONUTF8", "1");
    #[cfg(windows)]
    {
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

    // yt-dlp 将常规日志与 GUIP 进度行写到 stdout，ERROR 信息写到 stderr，
    // 两个流都必须解析；返回值仅 stderr 的才有意义（用于错误摘要）
    let stdout = child.stdout.take().expect("stdout piped");
    let stdout_reader = tokio::spawn(pump_stream(stdout, th.clone(), tasks.clone(), sink.clone()));

    let stderr = child.stderr.take().expect("stderr piped");
    let err_reader = tokio::spawn(pump_stream(stderr, th.clone(), tasks.clone(), sink.clone()));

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
            let _ = stdout_reader.await;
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
            let _ = stdout_reader.await;
            let _ = err_reader.await;
            let mut t = th.task.lock().await;
            t.state = TaskState::Cancelled;
            t.stage = "cancelled".into();
        }
    }
    drop(permit);
    emit_tasks(&tasks, &sink).await;
}

/// 逐行读取子进程输出流：GUIP 进度行与阶段行更新任务数据，
/// 阶段变化立即推送事件，进度数值交给 400ms 节流器统一推送。
/// 返回最后一条非空行（stderr 用作错误摘要）。
///
/// 必须按字节读取后宽容解码（而不是 read_line 的严格 UTF-8）：
/// 中文 Windows 上 yt-dlp 管道输出可能是 GBK 等非 UTF-8 字节，
/// 严格解码一旦失败会提前关闭管道读端，yt-dlp 写进度时随即
/// 崩溃退出（OSError: [Errno 22] Invalid argument），任务假性失败。
async fn pump_stream(
    stream: impl tokio::io::AsyncRead + Unpin,
    th: Arc<TaskHandle>,
    tasks: Arc<Mutex<Vec<Arc<TaskHandle>>>>,
    sink: Arc<dyn EventSink>,
) -> String {
    let mut buf = BufReader::new(stream);
    let mut raw: Vec<u8> = Vec::new();
    let mut last = String::new();
    loop {
        raw.clear();
        match buf.read_until(b'\n', &mut raw).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&raw);
                let l = line.trim_end();
                if !l.trim().is_empty() {
                    last = l.to_string();
                }
                let progress = parse_progress_line(l);
                let stage = if progress.is_none() { stage_from_line(l) } else { None };
                if progress.is_some() || stage.is_some() {
                    {
                        let mut t = th.task.lock().await;
                        if let Some(p) = progress {
                            t.percent = p.percent;
                            t.speed = p.speed;
                            t.eta = p.eta;
                            t.downloaded_bytes = p.downloaded_bytes;
                            t.total_bytes = p.total_bytes;
                        }
                        if let Some(s) = stage {
                            t.stage = s.to_string();
                        }
                    }
                    if stage.is_some() {
                        emit_tasks(&tasks, &sink).await;
                    }
                }
            }
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::ytdlp::args::DownloadOptions;

    struct CaptureSink(std::sync::Mutex<Vec<Vec<Task>>>);
    impl EventSink for CaptureSink {
        fn emit_queue_changed(&self, s: Vec<Task>) {
            self.0.lock().unwrap().push(s);
        }
    }

    /// 真实下载集成测试：验证中间进度会被推送到 sink。
    /// 需要网络与系统 yt-dlp，手动运行：cargo test integration_download -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "需要网络与系统 yt-dlp"]
    async fn integration_download_emits_intermediate_progress() {
        let sink = std::sync::Arc::new(CaptureSink(std::sync::Mutex::new(Vec::new())));
        let manager = QueueManager::new(sink.clone() as Arc<dyn EventSink>, 1);
        let out_dir_path = std::env::temp_dir().join("ytdlp-gui-it");
        // 清掉上次运行的产物，否则 yt-dlp 会因"文件已存在"秒退，测不到下载进度
        let _ = std::fs::remove_dir_all(&out_dir_path);
        let out_dir = out_dir_path.to_string_lossy().into_owned();
        let ids = manager
            .enqueue(
                vec![NewTask {
                    url: "https://download.samplelib.com/mp4/sample-5s.mp4".into(),
                    title: "集成测试".into(),
                    out_dir,
                    options: DownloadOptions::default(),
                }],
                Settings::default(),
            )
            .await;
        assert_eq!(ids.len(), 1);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        loop {
            let snap = manager.snapshot().await;
            if matches!(
                snap[0].state,
                TaskState::Done | TaskState::Failed { .. } | TaskState::Cancelled
            ) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "任务 90s 未完成");
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        let final_state = manager.snapshot().await.remove(0).state;
        assert!(
            matches!(final_state, TaskState::Done),
            "最终状态应为 Done，实际 {final_state:?}"
        );

        let caps = sink.0.lock().unwrap();
        let snapshot_count = caps.len();
        // 必须存在"运行中且百分比 > 5"的快照——Done 快照自带 100%，不能作为证据
        let saw_running_progress = caps
            .iter()
            .flatten()
            .any(|t| matches!(t.state, TaskState::Running) && t.percent > 5.0);
        assert!(
            saw_running_progress,
            "中间进度未推送：共 {snapshot_count} 次事件，无任何 Running 快照百分比超过 5"
        );
    }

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

    /// 回归测试：yt-dlp 在中文 Windows 上可能输出 GBK 等非 UTF-8 字节，
    /// 读取端必须宽容解码并排空管道，否则管道读端提前关闭，
    /// yt-dlp 写进度时崩溃（OSError: [Errno 22] Invalid argument）。
    #[cfg(windows)]
    #[tokio::test]
    async fn pump_stream_drains_non_utf8_output() {
        let dir = std::env::temp_dir().join(format!("ytdlp-gui-pump-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("gbk-out.txt");
        // 首行含 GBK 编码的"新"（0xD0 0xC2，非 UTF-8），尾行是 GUIP 进度行
        std::fs::write(&f, b"[download] Destination: \xd0\xc2.mp4\nGUIP: 100.0%|NA|NA|1|NA|NA\n").unwrap();

        let mut cmd = tokio::process::Command::new("cmd");
        cmd.args(["/C", "type", &f.to_string_lossy()])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        cmd.creation_flags(0x08000000);
        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();

        let sink: Arc<dyn EventSink> = Arc::new(NoopSink);
        let th = Arc::new(TaskHandle {
            task: Arc::new(Mutex::new(sample_task())),
            child_pid: Mutex::new(None),
            cancel: Arc::new(Notify::new()),
        });
        let tasks: Arc<Mutex<Vec<Arc<TaskHandle>>>> = Arc::new(Mutex::new(Vec::new()));

        let last = pump_stream(stdout, th, tasks, sink).await;
        child.wait().await.unwrap();
        assert_eq!(last, "GUIP: 100.0%|NA|NA|1|NA|NA");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
