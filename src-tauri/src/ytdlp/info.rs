use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatInfo {
    #[serde(alias = "format_id")]
    pub format_id: String,
    pub ext: String,
    pub height: Option<u64>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize: Option<u64>,
    #[serde(alias = "filesize_approx")]
    pub filesize_approx: Option<u64>,
    #[serde(alias = "format_note")]
    pub format_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    #[serde(alias = "webpage_url")]
    pub webpage_url: String,
    #[serde(default)]
    pub formats: Vec<FormatInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub id: String,
    pub title: Option<String>,
    pub duration: Option<f64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistInfo {
    pub id: String,
    pub title: Option<String>,
    pub entries: Vec<PlaylistEntry>,
    #[serde(alias = "webpage_url")]
    pub webpage_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExtractResult {
    Video(VideoInfo),
    Playlist(PlaylistInfo),
}

/// 解析 `yt-dlp -J --flat-playlist` 的输出：_type=playlist/multi_video 视为播放列表
pub fn parse_info_json(json: &str) -> Result<ExtractResult, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("无法解析 yt-dlp 输出：{e}"))?;
    match v.get("_type").and_then(|t| t.as_str()) {
        Some("playlist") | Some("multi_video") => {
            let mut pl: PlaylistInfo = serde_json::from_value(v).map_err(|e| e.to_string())?;
            pl.entries.retain(|e| !e.url.is_empty());
            Ok(ExtractResult::Playlist(pl))
        }
        _ => {
            let vi: VideoInfo = serde_json::from_value(v).map_err(|e| e.to_string())?;
            Ok(ExtractResult::Video(vi))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINGLE_JSON: &str = r#"{
        "id": "abc123", "title": "测试视频", "uploader": "UP主",
        "duration": 754.0, "thumbnail": "https://example.com/t.jpg",
        "webpage_url": "https://example.com/watch?v=abc123", "_type": "video",
        "formats": [
            {"format_id": "137", "ext": "mp4", "height": 1080, "fps": 30.0, "vcodec": "avc1", "acodec": "none", "filesize": 104857600, "filesize_approx": null, "format_note": "1080p"},
            {"format_id": "140", "ext": "m4a", "height": null, "fps": null, "vcodec": "none", "acodec": "mp4a", "filesize": null, "filesize_approx": 4194304, "format_note": null}
        ]
    }"#;

    const PLAYLIST_JSON: &str = r#"{
        "_type": "playlist", "id": "pl1", "title": "我的合集",
        "webpage_url": "https://example.com/playlist?list=pl1",
        "entries": [
            {"id": "e1", "title": "第1集", "duration": 100.0, "url": "https://example.com/watch?v=e1"},
            {"id": "e2", "title": "第2集", "duration": null, "url": "https://example.com/watch?v=e2"},
            {"id": "e3", "title": null, "duration": null, "url": ""}
        ]
    }"#;

    #[test]
    fn parses_single_video_with_snake_case_fields() {
        let r = parse_info_json(SINGLE_JSON).unwrap();
        match r {
            ExtractResult::Video(v) => {
                assert_eq!(v.title, "测试视频");
                assert_eq!(v.webpage_url, "https://example.com/watch?v=abc123");
                assert_eq!(v.formats.len(), 2);
                assert_eq!(v.formats[0].format_id, "137");
                assert_eq!(v.formats[0].height, Some(1080));
                assert_eq!(v.formats[1].filesize_approx, Some(4194304));
            }
            _ => panic!("应为单曲"),
        }
    }

    #[test]
    fn parses_playlist_and_drops_empty_urls() {
        let r = parse_info_json(PLAYLIST_JSON).unwrap();
        match r {
            ExtractResult::Playlist(p) => {
                assert_eq!(p.title.as_deref(), Some("我的合集"));
                assert_eq!(p.entries.len(), 2);
                assert_eq!(p.entries[0].url, "https://example.com/watch?v=e1");
            }
            _ => panic!("应为播放列表"),
        }
    }

    #[test]
    fn serializes_to_camel_case_for_frontend() {
        let r = parse_info_json(SINGLE_JSON).unwrap();
        let v: serde_json::Value = serde_json::to_value(&r).unwrap();
        assert_eq!(v["kind"], "video");
        assert!(v.get("webpageUrl").is_some());
        assert_eq!(v["formats"][0]["formatId"], "137");
    }
}
