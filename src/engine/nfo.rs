use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Plex, Jellyfin ve Kodi ile uyumlu `.nfo` yan dosya metadatası.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NfoMetadata {
    pub title: String,
    pub channel: String,
    pub plot: String,
    pub aired: Option<String>,
    pub year: Option<String>,
    pub unique_id: String,
    pub tags: Vec<String>,
}

/// Standart XML özel karakterlerini güvenli biçimde kaçırır.
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Kodi / Jellyfin / Plex `<movie>` şemasında `.nfo` XML içeriği üretir.
pub fn generate_nfo_xml(meta: &NfoMetadata) -> String {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    xml.push_str("<movie>\n");
    xml.push_str(&format!("  <title>{}</title>\n", escape_xml(&meta.title)));
    xml.push_str(&format!("  <studio>{}</studio>\n", escape_xml(&meta.channel)));
    xml.push_str(&format!("  <director>{}</director>\n", escape_xml(&meta.channel)));
    if !meta.plot.is_empty() {
        xml.push_str(&format!("  <plot>{}</plot>\n", escape_xml(&meta.plot)));
    }
    if let Some(year) = &meta.year {
        xml.push_str(&format!("  <year>{}</year>\n", escape_xml(year)));
    }
    if let Some(aired) = &meta.aired {
        xml.push_str(&format!("  <aired>{}</aired>\n", escape_xml(aired)));
        xml.push_str(&format!("  <premiered>{}</premiered>\n", escape_xml(aired)));
    }
    xml.push_str(&format!(
        "  <uniqueid type=\"youtube\" default=\"true\">{}</uniqueid>\n",
        escape_xml(&meta.unique_id)
    ));
    for tag in &meta.tags {
        if !tag.trim().is_empty() {
            xml.push_str(&format!("  <tag>{}</tag>\n", escape_xml(tag.trim())));
        }
    }
    xml.push_str("</movie>\n");
    xml
}

/// İndirilen video dosyasının yanındaki `.info.json` dosyasından açıklama ve yorum özetini çıkarır.
pub fn find_info_json_path(video_path: &Path) -> PathBuf {
    video_path.with_extension("info.json")
}

/// `.info.json` dosyasından açıklama (+ varsa ilk yorumlar) metnini tam metin arama (FTS5) için okur.
pub fn extract_description_from_info_json(info_json_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(info_json_path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let mut parts = Vec::new();
    if let Some(desc) = val.get("description").and_then(Value::as_str) {
        let trimmed = desc.trim();
        if !trimmed.is_empty() {
            parts.push(trimmed.chars().take(4000).collect::<String>());
        }
    }
    if let Some(comments) = val.get("comments").and_then(Value::as_array) {
        for c in comments.iter().take(25) {
            if let Some(text) = c.get("text").and_then(Value::as_str) {
                let author = c.get("author").and_then(Value::as_str).unwrap_or("");
                let line = if author.is_empty() {
                    text.to_string()
                } else {
                    format!("{author}: {text}")
                };
                parts.push(line.chars().take(300).collect());
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n"))
    }
}

/// Video dosyasının yanına `.nfo` yan dosyası yazar (varsa `.info.json` verisini kullanır).
pub fn write_nfo_for_video(
    video_path: &Path,
    video_id: &str,
    fallback_title: &str,
    fallback_channel: &str,
) -> Result<PathBuf> {
    let info_path = find_info_json_path(video_path);
    let parsed: Option<Value> = std::fs::read_to_string(&info_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());

    let title = parsed
        .as_ref()
        .and_then(|v| v.get("title").and_then(Value::as_str))
        .unwrap_or(fallback_title)
        .to_string();
    let channel = parsed
        .as_ref()
        .and_then(|v| {
            v.get("channel")
                .or_else(|| v.get("uploader"))
                .and_then(Value::as_str)
        })
        .unwrap_or(fallback_channel)
        .to_string();
    let plot = parsed
        .as_ref()
        .and_then(|v| v.get("description").and_then(Value::as_str))
        .unwrap_or("")
        .chars()
        .take(8000)
        .collect::<String>();

    let raw_date = parsed
        .as_ref()
        .and_then(|v| v.get("upload_date").and_then(Value::as_str))
        .unwrap_or("");
    let (aired, year) = if raw_date.len() == 8 && raw_date.chars().all(|c| c.is_ascii_digit()) {
        (
            Some(format!(
                "{}-{}-{}",
                &raw_date[0..4],
                &raw_date[4..6],
                &raw_date[6..8]
            )),
            Some(raw_date[0..4].to_string()),
        )
    } else {
        (None, None)
    };

    let tags = parsed
        .as_ref()
        .and_then(|v| v.get("tags").and_then(Value::as_array))
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .take(16)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let nfo = NfoMetadata {
        title,
        channel,
        plot,
        aired,
        year,
        unique_id: video_id.to_string(),
        tags,
    };

    let nfo_path = video_path.with_extension("nfo");
    if let Some(parent) = nfo_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("NFO dizini oluşturulamadı: {}", parent.display()))?;
    }
    let xml = generate_nfo_xml(&nfo);
    std::fs::write(&nfo_path, xml)
        .with_context(|| format!("NFO dosyası yazılamadı: {}", nfo_path.display()))?;
    Ok(nfo_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_escaped_nfo_xml() {
        let xml = generate_nfo_xml(&NfoMetadata {
            title: "Rust & GPUI <Demo>".to_string(),
            channel: "Code's Lab".to_string(),
            plot: "Açıklama \"metni\"".to_string(),
            aired: Some("2026-11-30".to_string()),
            year: Some("2026".to_string()),
            unique_id: "dQw4w9WgXcQ".to_string(),
            tags: vec!["rust".to_string(), "gui".to_string()],
        });
        assert!(xml.contains("<title>Rust &amp; GPUI &lt;Demo&gt;</title>"));
        assert!(xml.contains("<studio>Code&apos;s Lab</studio>"));
        assert!(xml.contains("<uniqueid type=\"youtube\" default=\"true\">dQw4w9WgXcQ</uniqueid>"));
        assert!(xml.contains("<tag>rust</tag>"));
    }

    #[test]
    fn writes_nfo_reading_adjacent_info_json() {
        let dir = std::env::temp_dir().join("forkdownloader_nfo_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("sample [vid1].mp4");
        let info = dir.join("sample [vid1].info.json");
        std::fs::write(&video, b"").unwrap();
        std::fs::write(
            &info,
            r#"{"title":"JSON Başlık","channel":"Kanal","upload_date":"20250412","description":"Detaylı açıklama","tags":["tag1"]}"#,
        )
        .unwrap();

        let nfo_path = write_nfo_for_video(&video, "vid1", "Fallback", "FallbackCh").unwrap();
        let content = std::fs::read_to_string(&nfo_path).unwrap();
        assert!(content.contains("<title>JSON Başlık</title>"));
        assert!(content.contains("<aired>2025-04-12</aired>"));
        let desc = extract_description_from_info_json(&info).unwrap();
        assert!(desc.contains("Detaylı açıklama"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
