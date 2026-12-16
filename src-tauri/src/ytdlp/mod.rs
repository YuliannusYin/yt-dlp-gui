pub mod args;
pub mod info;
pub mod progress;

use crate::settings::Settings;
use serde::Serialize;
use std::path::PathBuf;
use tokio::io::AsyncReadExt;

/// 依据设置解析 yt-dlp 可执行文件：显式配置优先，否则交给 PATH
pub fn resolve_ytdlp_path(override_path: &Option<String>) -> String {
    match override_path.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => "yt-dlp".into(),
    }
}

/// 在 PATH 中查找可执行文件（Windows 补 .exe）
pub fn find_in_path(program: &str) -> Option<PathBuf> {
    let exe = if program.ends_with(".exe") { program.to_string() } else { format!("{program}.exe") };
    let path_var = std::env::var("PATH").ok()?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(&exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn no_window(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// 运行 yt-dlp 并收集完整 stdout（用于 -J）；失败时返回人话错误
pub async fn run_ytdlp_json(argv: &[String], settings: &Settings) -> Result<String, String> {
    let exe = resolve_ytdlp_path(&settings.ytdlp_path);
    let mut cmd = tokio::process::Command::new(&exe);
    cmd.args(argv)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    no_window(&mut cmd);

    let mut child = cmd.spawn().map_err(|e| format!("无法启动 yt-dlp（{exe}）：{e}"))?;
    let mut stdout = child.stdout.take().expect("stdout piped");
    let mut stderr = child.stderr.take().expect("stderr piped");

    let (mut out_buf, mut err_buf) = (String::new(), String::new());
    let (r_out, r_err) = tokio::join!(stdout.read_to_string(&mut out_buf), stderr.read_to_string(&mut err_buf));
    r_out.map_err(|e| e.to_string())?;
    r_err.map_err(|e| e.to_string())?;
    let status = child.wait().await.map_err(|e| e.to_string())?;

    if !status.success() {
        let last = pick_error_line(&err_buf);
        return Err(humanize_error(last));
    }
    Ok(out_buf)
}

/// 从 stderr 全文挑最有信息量的一行：优先 yt-dlp 的 "ERROR:" 摘要行
/// （崩溃时 traceback 末行只是异常本体，上下文不如 ERROR 行全）
pub fn pick_error_line(stderr: &str) -> &str {
    let mut last_non_empty = "";
    let mut last_error = "";
    for line in stderr.lines() {
        let t = line.trim_end();
        if t.trim().is_empty() {
            continue;
        }
        last_non_empty = t;
        if t.trim_start().starts_with("ERROR:") {
            last_error = t;
        }
    }
    if last_error.is_empty() { last_non_empty } else { last_error }
}

/// 把 stderr 摘要行翻译成用户能懂的错误
pub fn humanize_error(last_line: &str) -> String {
    let l = last_line.trim();
    if l.contains("Sign in to confirm") || l.contains("login required") || l.contains("members-only") || l.contains("Private video") {
        "该内容需要登录（请在设置中配置 Cookie）".into()
    } else if l.contains("Video unavailable") || l.contains("has been removed") {
        "视频不可用或已删除".into()
    } else if l.contains("is not a valid URL") || l.contains("Unsupported URL") {
        "链接无效或不支持该网站".into()
    } else if l.contains("[Errno 22]") || l.contains("Invalid argument") || l.contains("WinError 87") {
        format!(
            "连接/写入被中断（多为代理或网络问题，少数为文件名含特殊字符）：挂代理可更换节点或改为直连，否则请重试一次｜原始信息：{}",
            l.chars().take(200).collect::<String>()
        )
    } else if l.contains("unable to download") || l.contains("timed out") || l.contains("Connection") || l.contains("network") {
        "网络错误，请检查连接后重试".into()
    } else if l.is_empty() {
        "yt-dlp 运行失败（无错误详情）".into()
    } else {
        l.chars().take(200).collect()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvStatus {
    pub ytdlp_found: bool,
    pub ytdlp_version: String,
    pub ytdlp_path: Option<String>,
    pub ffmpeg_found: bool,
    pub ffmpeg_path: Option<String>,
}

/// 启动自检：yt-dlp 版本 + ffmpeg 可用性
pub fn check_environment(settings: &Settings) -> EnvStatus {
    let ytdlp_path = match settings.ytdlp_path.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => Some(p.to_string()),
        _ => find_in_path("yt-dlp").map(|p| p.to_string_lossy().into_owned()),
    };
    let ytdlp_version = ytdlp_path
        .as_deref()
        .map(|exe| {
            let mut c = std::process::Command::new(exe);
            c.arg("--version");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x08000000);
            }
            c.output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let ffmpeg_path = match settings.ffmpeg_path.as_deref().map(str::trim) {
        Some(dir) if !dir.is_empty() => {
            let p = std::path::Path::new(dir).join("ffmpeg.exe");
            if p.is_file() { Some(p.to_string_lossy().into_owned()) } else { None }
        }
        _ => find_in_path("ffmpeg").map(|p| p.to_string_lossy().into_owned()),
    };
    EnvStatus {
        ytdlp_found: ytdlp_path.is_some(),
        ytdlp_version,
        ytdlp_path,
        ffmpeg_found: ffmpeg_path.is_some(),
        ffmpeg_path,
    }
}

#[cfg(test)]
mod tests {
    use super::{humanize_error, pick_error_line};

    #[test]
    fn humanizes_common_errors() {
        assert_eq!(humanize_error("ERROR: Sign in to confirm you're not a bot"), "该内容需要登录（请在设置中配置 Cookie）");
        assert_eq!(humanize_error("ERROR: [youtube] x: Video unavailable"), "视频不可用或已删除");
        assert_eq!(humanize_error("ERROR: Unsupported URL: xyz"), "链接无效或不支持该网站");
        assert_eq!(humanize_error("ERROR: unable to download video data: timeout"), "网络错误，请检查连接后重试");
        assert_eq!(humanize_error(""), "yt-dlp 运行失败（无错误详情）");
        assert_eq!(humanize_error("ERROR: something else"), "ERROR: something else");
    }

    #[test]
    fn humanizes_invalid_argument() {
        assert_eq!(
            humanize_error("OSError: [Errno 22] Invalid argument"),
            "连接/写入被中断（多为代理或网络问题，少数为文件名含特殊字符）：挂代理可更换节点或改为直连，否则请重试一次｜原始信息：OSError: [Errno 22] Invalid argument"
        );
        assert_eq!(
            humanize_error("[download] Unable to open file: [Errno 22] Invalid argument: 'x.mp4'"),
            "连接/写入被中断（多为代理或网络问题，少数为文件名含特殊字符）：挂代理可更换节点或改为直连，否则请重试一次｜原始信息：[download] Unable to open file: [Errno 22] Invalid argument: 'x.mp4'"
        );
    }

    #[test]
    fn picks_error_line_over_traceback_tail() {
        let stderr = "ERROR: [download] unable to open for writing: [Errno 22] Invalid argument: 'x.mp4'\n\
                      Traceback (most recent call last):\n  File \"yt_dlp\\__init__.py\", line 1\nOSError: [Errno 22] Invalid argument";
        assert_eq!(
            pick_error_line(stderr),
            "ERROR: [download] unable to open for writing: [Errno 22] Invalid argument: 'x.mp4'"
        );
    }

    #[test]
    fn falls_back_to_last_line_without_error_prefix() {
        assert_eq!(pick_error_line("warning a\n[download] Unable to open file: boom"), "[download] Unable to open file: boom");
        assert_eq!(pick_error_line(""), "");
    }
}
