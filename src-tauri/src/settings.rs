use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum CookieSource {
    None,
    Browser { name: String },
    File { path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub download_dir: String,
    pub concurrency: u32,
    pub default_quality: String,
    pub cookie_source: CookieSource,
    pub subtitle_langs: String,
    pub ytdlp_path: Option<String>,
    pub ffmpeg_path: Option<String>,
    /// None = 跟随系统代理；Some("") = 强制直连；Some(url) = 指定代理地址
    pub proxy: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            download_dir: default_video_dir(),
            concurrency: 2,
            default_quality: "best".into(),
            cookie_source: CookieSource::None,
            subtitle_langs: "all".into(),
            ytdlp_path: None,
            ffmpeg_path: None,
            proxy: None,
        }
    }
}

fn default_video_dir() -> String {
    // 走系统 Known Folder API，兼容被重定向/位于其他分区的视频目录
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| ".".into())
}

pub struct SettingsStore {
    path: std::path::PathBuf,
}

impl SettingsStore {
    pub fn new(path: std::path::PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> Settings {
        match std::fs::read_to_string(&self.path) {
            Ok(txt) => {
                let mut s: Settings = serde_json::from_str(&txt).unwrap_or_default();
                // 旧版本可能把回退值 "." 存进了配置，规范成真实默认目录
                if s.download_dir.trim().is_empty() || s.download_dir.trim() == "." {
                    s.download_dir = Settings::default().download_dir;
                }
                s
            }
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, s: &Settings) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let txt = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
        std::fs::write(&self.path, txt).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::CookieSource;

    #[test]
    fn default_settings_are_sane() {
        let s = Settings::default();
        assert_eq!(s.concurrency, 2);
        assert_eq!(s.default_quality, "best");
        assert_eq!(s.cookie_source, CookieSource::None);
        assert!(!s.download_dir.is_empty());
    }

    #[test]
    fn roundtrip_preserves_all_fields() {
        let s = Settings {
            cookie_source: CookieSource::Browser { name: "edge".into() },
            proxy: Some("socks5://127.0.0.1:10808".into()),
            ..Settings::default()
        };
        let p = std::env::temp_dir().join(format!("ytdlp-gui-test-{}.json", std::process::id()));
        let store = SettingsStore::new(p.clone());
        store.save(&s).unwrap();
        let s2 = store.load();
        let _ = std::fs::remove_file(&p);
        assert_eq!(s, s2);
    }

    #[test]
    fn missing_proxy_field_defaults_to_system() {
        // 旧版本配置文件没有 proxy 字段，应回退为跟随系统代理
        let p = std::env::temp_dir().join(format!("ytdlp-gui-legacy-{}.json", std::process::id()));
        std::fs::write(&p, r#"{ "downloadDir": "D:\\Videos", "concurrency": 2 }"#).unwrap();
        let s = SettingsStore::new(p.clone()).load();
        let _ = std::fs::remove_file(&p);
        assert_eq!(s.proxy, None);
    }

    #[test]
    fn load_missing_file_returns_default() {
        let p = std::env::temp_dir().join("ytdlp-gui-no-such-settings.json");
        let _ = std::fs::remove_file(&p);
        let s = SettingsStore::new(p).load();
        assert_eq!(s.concurrency, 2);
    }
}
