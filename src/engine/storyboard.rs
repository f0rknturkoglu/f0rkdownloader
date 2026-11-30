//! YouTube storyboard (önizleme kareleri) desteği.
//!
//! `yt-dlp --dump-single-json` çıktısındaki `sb0/sb1/...` biçimleri, her biri
//! `rows × columns` karelik sprite sayfalarından (`fragments`) oluşur. Sayfalar indirilip
//! tek tek karelere bölünür ve zaman damgalarıyla önbelleğe yazılır.

use crate::engine::http_client;
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Bir videonun önizleme sprite sayfaları.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Storyboard {
    pub rows: u32,
    pub columns: u32,
    pub fragments: Vec<StoryboardFragment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoryboardFragment {
    pub url: String,
    pub duration: f64,
}

/// Önbelleğe yazılmış tek bir kare.
#[derive(Debug, Clone, PartialEq)]
pub struct StoryboardFrame {
    pub time: f64,
    pub path: PathBuf,
}

/// En fazla bu kadar sprite sayfası indirilir (çok uzun videolarda ağ yükünü sınırlar).
const MAX_FRAGMENTS: usize = 80;

/// `formats` dizisinden ~160 px genişliğe en yakın storyboard seviyesini seçer.
pub fn pick_storyboard(formats: &[Value]) -> Option<Storyboard> {
    formats
        .iter()
        .filter(|f| {
            f.get("format_note").and_then(Value::as_str) == Some("storyboard")
                || f.get("format_id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id.starts_with("sb"))
        })
        .filter_map(|f| {
            let rows = f.get("rows")?.as_u64()? as u32;
            let columns = f.get("columns")?.as_u64()? as u32;
            let width = f.get("width").and_then(Value::as_u64).unwrap_or(0);
            let fragments: Vec<StoryboardFragment> = f
                .get("fragments")?
                .as_array()?
                .iter()
                .filter_map(|fr| {
                    Some(StoryboardFragment {
                        url: fr.get("url")?.as_str()?.to_string(),
                        duration: fr.get("duration")?.as_f64()?,
                    })
                })
                .collect();
            (rows > 0 && columns > 0 && !fragments.is_empty())
                .then_some((width.abs_diff(160), Storyboard { rows, columns, fragments }))
        })
        .min_by_key(|(dist, _)| *dist)
        .map(|(_, sb)| sb)
}

/// Sprite sayfalarını indirip karelere böler; `(zaman, dosya)` listesini döndürür.
pub async fn build_frames(
    sb: &Storyboard,
    video_id: &str,
    cache_root: &Path,
) -> Result<Vec<StoryboardFrame>> {
    let safe_id: String = video_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe_id.is_empty() {
        bail!("Geçersiz video kimliği");
    }
    let dir = cache_root.join("storyboards").join(&safe_id);
    tokio::fs::create_dir_all(&dir).await?;

    let per_sheet = (sb.rows * sb.columns) as f64;
    // Her kare sabit aralığı temsil eder; tam dolu ilk sayfadan hesaplanır.
    let interval = sb.fragments[0].duration / per_sheet;
    if !(interval > 0.0) {
        bail!("Storyboard aralığı hesaplanamadı");
    }

    let client = http_client()?;
    let mut frames = Vec::new();
    let mut sheet_start = 0.0f64;
    for (sheet_idx, fragment) in sb.fragments.iter().take(MAX_FRAGMENTS).enumerate() {
        let bytes = client
            .get(&fragment.url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .with_context(|| format!("Storyboard sayfası {sheet_idx} indirilemedi"))?
            .bytes()
            .await?
            .to_vec();

        let (rows, columns, dir_c) = (sb.rows, sb.columns, dir.clone());
        let duration = fragment.duration;
        let start = sheet_start;
        let sheet_frames = tokio::task::spawn_blocking(move || {
            split_sheet(&bytes, rows, columns, start, duration, interval, sheet_idx, &dir_c)
        })
        .await??;
        frames.extend(sheet_frames);
        sheet_start += fragment.duration;
    }
    Ok(frames)
}

#[allow(clippy::too_many_arguments)]
fn split_sheet(
    bytes: &[u8],
    rows: u32,
    columns: u32,
    start: f64,
    duration: f64,
    interval: f64,
    sheet_idx: usize,
    dir: &Path,
) -> Result<Vec<StoryboardFrame>> {
    let sheet = image::load_from_memory(bytes).context("Storyboard görseli çözülemedi")?;
    let tile_w = sheet.width() / columns;
    let tile_h = sheet.height() / rows;
    if tile_w == 0 || tile_h == 0 {
        bail!("Storyboard karesi boyutu geçersiz");
    }
    let mut out = Vec::new();
    for k in 0..rows * columns {
        let t = start + k as f64 * interval;
        if t >= start + duration - 1e-6 {
            break;
        }
        let (r, c) = (k / columns, k % columns);
        let tile = sheet.crop_imm(c * tile_w, r * tile_h, tile_w, tile_h).into_rgb8();
        let path = dir.join(format!("{sheet_idx:03}-{k:03}.jpg"));
        if !path.is_file() {
            tile.save_with_format(&path, image::ImageFormat::Jpeg)?;
        }
        out.push(StoryboardFrame { time: t, path });
    }
    Ok(out)
}

/// Verilen saniyeyi gösteren kare (öncesindeki en yakın kare).
pub fn frame_at(frames: &[StoryboardFrame], seconds: f64) -> Option<&StoryboardFrame> {
    if frames.is_empty() {
        return None;
    }
    let idx = frames.partition_point(|f| f.time <= seconds);
    frames.get(idx.saturating_sub(1))
}

/// Şerit için eşit aralıklı `count` kare seçer.
pub fn filmstrip(frames: &[StoryboardFrame], total: f64, count: usize) -> Vec<&StoryboardFrame> {
    if frames.is_empty() || count == 0 {
        return Vec::new();
    }
    (0..count)
        .filter_map(|i| frame_at(frames, total * (i as f64 + 0.5) / count as f64))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{StoryboardFrame, frame_at, pick_storyboard};
    use serde_json::json;
    use std::path::PathBuf;

    #[test]
    fn picks_storyboard_level_closest_to_160px() {
        let formats = vec![
            json!({"format_id": "18", "vcodec": "avc1"}),
            json!({"format_id": "sb0", "format_note": "storyboard", "width": 320, "rows": 3, "columns": 3,
                   "fragments": [{"url": "https://x/0.jpg", "duration": 90.0}]}),
            json!({"format_id": "sb1", "format_note": "storyboard", "width": 160, "rows": 5, "columns": 5,
                   "fragments": [{"url": "https://x/a.jpg", "duration": 250.0}, {"url": "https://x/b.jpg", "duration": 40.0}]}),
        ];
        let sb = pick_storyboard(&formats).expect("storyboard");
        assert_eq!((sb.rows, sb.columns), (5, 5));
        assert_eq!(sb.fragments.len(), 2);
    }

    #[test]
    fn finds_frame_for_time() {
        let frames: Vec<_> = (0..5)
            .map(|i| StoryboardFrame { time: i as f64 * 10.0, path: PathBuf::from(format!("{i}.jpg")) })
            .collect();
        assert_eq!(frame_at(&frames, 0.0).unwrap().time, 0.0);
        assert_eq!(frame_at(&frames, 25.0).unwrap().time, 20.0);
        assert_eq!(frame_at(&frames, 999.0).unwrap().time, 40.0);
    }
}
