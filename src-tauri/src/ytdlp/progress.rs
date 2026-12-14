use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub percent: f64,
    pub speed: String,
    pub eta: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub stage: String,
}

/// 解析一行 progress-template 输出（stdout/stderr 均可）；非进度行返回 None
pub fn parse_progress_line(line: &str) -> Option<Progress> {
    let rest = line.trim().strip_prefix("GUIP:")?;
    let parts: Vec<&str> = rest.split('|').collect();
    if parts.len() != 6 {
        return None;
    }
    let num: String = parts[0].chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let percent = num.parse::<f64>().ok()?;
    let clean = |s: &str| s.trim().to_string();
    Some(Progress {
        percent,
        speed: clean(parts[1]),
        eta: clean(parts[2]),
        downloaded_bytes: parse_opt_u64(parts[3]).unwrap_or(0),
        total_bytes: parse_opt_u64(parts[4]).or_else(|| parse_opt_u64(parts[5])),
        stage: "downloading".into(),
    })
}

fn parse_opt_u64(s: &str) -> Option<u64> {
    let t = s.trim();
    if t.is_empty() || t == "NA" || t == "None" {
        return None;
    }
    t.parse::<u64>().ok()
}

/// 从 stderr 行推断后处理阶段
pub fn stage_from_line(line: &str) -> Option<&'static str> {
    if line.contains("[Merger]") {
        Some("merging")
    } else if line.contains("[ExtractAudio]") {
        Some("converting")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_progress_line() {
        let p = parse_progress_line("GUIP:  42.3%| 2.50MiB/s|00:10|123456|300000|NA").unwrap();
        assert!((p.percent - 42.3).abs() < 0.01);
        assert_eq!(p.speed, "2.50MiB/s");
        assert_eq!(p.eta, "00:10");
        assert_eq!(p.downloaded_bytes, 123456);
        assert_eq!(p.total_bytes, Some(300000));
        assert_eq!(p.stage, "downloading");
    }

    #[test]
    fn falls_back_to_estimate_when_total_na() {
        let p = parse_progress_line("GUIP:  10%|NA|NA|123456|NA|450000").unwrap();
        assert_eq!(p.total_bytes, Some(450000));
        assert_eq!(p.downloaded_bytes, 123456);
    }

    #[test]
    fn non_progress_line_returns_none() {
        assert!(parse_progress_line("[download] Destination: x.mp4").is_none());
        assert!(parse_progress_line("").is_none());
    }

    #[test]
    fn stage_detection_from_stderr() {
        assert_eq!(stage_from_line("[Merger] Merging formats into \"a.mp4\""), Some("merging"));
        assert_eq!(stage_from_line("[ExtractAudio] Destination: a.mp3"), Some("converting"));
        assert_eq!(stage_from_line("[download] 50%"), None);
    }
}
