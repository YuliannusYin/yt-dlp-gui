use crate::settings::{CookieSource, Settings};
use serde::{Deserialize, Serialize};

/// 一次下载任务的选项（来自前端勾选）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOptions {
    /// "best"、"720"（高度）或具体 -f 表达式
    pub format: String,
    pub mp3: bool,
    pub subtitles: bool,
    /// 播放列表任务的子目录名（空 = 不分子目录）
    pub sub_dir: String,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self { format: "best".into(), mp3: false, subtitles: false, sub_dir: String::new() }
    }
}

pub struct BuildArgsInput<'a> {
    pub url: &'a str,
    pub out_dir: &'a str,
    pub options: &'a DownloadOptions,
    pub settings: &'a Settings,
}

pub fn quality_to_format_expr(quality: &str) -> String {
    let q = quality.trim();
    if q == "best" {
        return "bv*+ba/b".into();
    }
    let h = q.strip_suffix('p').unwrap_or(q);
    if !h.is_empty() && h.chars().all(|c| c.is_ascii_digit()) {
        return format!("bv*[height<={h}]+ba/b[height<={h}]/bv*+ba/b");
    }
    q.to_string()
}

pub fn cookie_args(settings: &Settings) -> Vec<String> {
    match &settings.cookie_source {
        CookieSource::Browser { name } => vec!["--cookies-from-browser".into(), name.clone()],
        CookieSource::File { path } => vec!["--cookies".into(), path.clone()],
        CookieSource::None => vec![],
    }
}

/// 代理参数：None = 跟随系统；Some("") = 强制直连；Some(url) = 指定代理地址
/// （yt-dlp 默认会读取 Windows 系统代理，--proxy "" 可显式绕开）
pub fn proxy_args(settings: &Settings) -> Vec<String> {
    settings
        .proxy
        .as_ref()
        .map(|p| vec!["--proxy".into(), p.clone()])
        .unwrap_or_default()
}

pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed.chars().all(|c| c == '_') {
        "playlist".into()
    } else {
        trimmed.chars().take(80).collect()
    }
}

pub fn progress_template() -> String {
    "GUIP:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s".into()
}

pub fn build_args(input: BuildArgsInput) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();

    // 输出目录
    let base = std::path::PathBuf::from(input.out_dir);
    let target = if input.options.sub_dir.is_empty() {
        base
    } else {
        base.join(sanitize_filename(&input.options.sub_dir))
    };
    a.extend(["-P".into(), target.to_string_lossy().into_owned()]);

    // 画质 / MP3
    if input.options.mp3 {
        a.extend([
            "-f".into(),
            "ba/b".into(),
            "-x".into(),
            "--audio-format".into(),
            "mp3".into(),
            "--audio-quality".into(),
            "0".into(),
        ]);
    } else {
        a.extend(["-f".into(), quality_to_format_expr(&input.options.format)]);
    }

    // 字幕
    if input.options.subtitles {
        a.extend(["--write-subs".into(), "--sub-langs".into(), input.settings.subtitle_langs.clone()]);
    }

    // Cookie
    a.extend(cookie_args(input.settings));

    // 代理
    a.extend(proxy_args(input.settings));

    // ffmpeg 路径覆盖（传目录，yt-dlp 自动定位 ffmpeg/ffprobe）
    if let Some(dir) = input.settings.ffmpeg_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        a.extend(["--ffmpeg-location".into(), dir.to_string()]);
    }

    // 结构化进度
    a.extend([
        "--newline".into(),
        "--no-colors".into(),
        "--progress-template".into(),
        progress_template(),
        "--".into(),
        input.url.into(),
    ]);
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CookieSource, Settings};

    fn base_settings() -> Settings {
        Settings::default()
    }

    fn opts(format: &str, mp3: bool, subtitles: bool, sub_dir: &str) -> DownloadOptions {
        DownloadOptions { format: format.into(), mp3, subtitles, sub_dir: sub_dir.into() }
    }

    fn contains_pair(v: &[String], k: &str, val: &str) -> bool {
        v.windows(2).any(|w| w[0] == k && w[1] == val)
    }

    #[test]
    fn best_quality_uses_merge_format() {
        let s = base_settings();
        let o = opts("best", false, false, "");
        let a = build_args(BuildArgsInput { url: "https://e.com/1", out_dir: "D:\\Videos", options: &o, settings: &s });
        assert!(contains_pair(&a, "-f", "bv*+ba/b"));
        assert!(a.contains(&"--newline".to_string()));
        assert_eq!(a.last().unwrap(), "https://e.com/1");
    }

    #[test]
    fn height_quality_builds_height_expr() {
        let s = base_settings();
        let o = opts("720", false, false, "");
        let a = build_args(BuildArgsInput { url: "https://e.com/1", out_dir: "D:\\Videos", options: &o, settings: &s });
        assert!(contains_pair(&a, "-f", "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b"));
    }

    #[test]
    fn mp3_forces_audio_extract() {
        let s = base_settings();
        let o = opts("best", true, false, "");
        let a = build_args(BuildArgsInput { url: "https://e.com/1", out_dir: "D:\\Videos", options: &o, settings: &s });
        assert!(contains_pair(&a, "-f", "ba/b"));
        assert!(contains_pair(&a, "-x", "--audio-format"));
        assert!(a.contains(&"mp3".to_string()));
    }

    #[test]
    fn playlist_uses_subdir_output() {
        let s = base_settings();
        let o = opts("best", false, false, "我的 合集");
        let a = build_args(BuildArgsInput { url: "https://e.com/1", out_dir: "D:\\Videos", options: &o, settings: &s });
        assert!(contains_pair(&a, "-P", "D:\\Videos\\我的 合集"));
    }

    #[test]
    fn cookies_from_browser_and_file() {
        let mut s = base_settings();
        s.cookie_source = CookieSource::Browser { name: "edge".into() };
        let o = opts("best", false, false, "");
        let a = build_args(BuildArgsInput { url: "u", out_dir: "D", options: &o, settings: &s });
        assert!(contains_pair(&a, "--cookies-from-browser", "edge"));

        s.cookie_source = CookieSource::File { path: "C:\\ck.txt".into() };
        let a = build_args(BuildArgsInput { url: "u", out_dir: "D", options: &o, settings: &s });
        assert!(contains_pair(&a, "--cookies", "C:\\ck.txt"));
    }

    #[test]
    fn ffmpeg_override_and_subtitles_passed() {
        let mut s = base_settings();
        s.ffmpeg_path = Some("C:\\ffmpeg\\bin".into());
        let o = opts("best", false, true, "");
        let a = build_args(BuildArgsInput { url: "u", out_dir: "D", options: &o, settings: &s });
        assert!(contains_pair(&a, "--ffmpeg-location", "C:\\ffmpeg\\bin"));
        assert!(a.contains(&"--write-subs".to_string()));
        assert!(contains_pair(&a, "--sub-langs", "all"));
    }

    #[test]
    fn proxy_modes_pass_through() {
        let mut s = base_settings();
        let o = opts("best", false, false, "");
        let a = build_args(BuildArgsInput { url: "u", out_dir: "D", options: &o, settings: &s });
        assert!(!a.contains(&"--proxy".to_string()));

        s.proxy = Some(String::new());
        let a = build_args(BuildArgsInput { url: "u", out_dir: "D", options: &o, settings: &s });
        assert!(contains_pair(&a, "--proxy", ""));

        s.proxy = Some("socks5://127.0.0.1:10808".into());
        let a = build_args(BuildArgsInput { url: "u", out_dir: "D", options: &o, settings: &s });
        assert!(contains_pair(&a, "--proxy", "socks5://127.0.0.1:10808"));
    }

    #[test]
    fn sanitize_replaces_illegal_chars() {
        assert_eq!(sanitize_filename("a/b:c*\"d"), "a_b_c__d");
        assert_eq!(sanitize_filename("  name.. "), "name");
        assert_eq!(sanitize_filename("???"), "playlist");
    }
}
