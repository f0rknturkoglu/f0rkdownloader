use crate::engine::ffmpeg::GpuEncoder;
use crate::engine::hidden_command;
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const DEFAULT_FILENAME_TEMPLATE: &str =
    "%(channel,uploader|Bilinmeyen Kanal)s/%(title).120B [%(id)s].%(ext)s";

/// Video kodek tercihi (Faz 5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodecPreference {
    #[default]
    Auto,
    H264,
    Vp9,
    Av1,
}

impl CodecPreference {
    pub const ALL: &'static [Self] = &[Self::Auto, Self::H264, Self::Vp9, Self::Av1];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Auto => "Otomatik",
            Self::H264 => "H.264 (AVC)",
            Self::Vp9 => "VP9",
            Self::Av1 => "AV1",
        }
    }
}

/// İndirme kalitesi ve biçim ön ayarı.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityPreset {
    #[default]
    BestMp4,
    Fhd1080p,
    Hd720p,
    AudioMp3,
    AudioOpus,
}

impl QualityPreset {
    pub const ALL: &'static [Self] = &[
        Self::BestMp4,
        Self::Fhd1080p,
        Self::Hd720p,
        Self::AudioMp3,
        Self::AudioOpus,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::BestMp4 => "En İyi (MP4)",
            Self::Fhd1080p => "1080p Full HD",
            Self::Hd720p => "720p HD",
            Self::AudioMp3 => "Ses (MP3)",
            Self::AudioOpus => "Ses (Opus)",
        }
    }

    #[allow(dead_code)]
    pub fn format_selector(&self) -> &'static str {
        self.format_selector_with_codec(CodecPreference::Auto)
    }

    pub fn format_selector_with_codec(&self, codec: CodecPreference) -> &'static str {
        match (self, codec) {
            (Self::AudioMp3 | Self::AudioOpus, _) => "ba/b",
            (Self::BestMp4, CodecPreference::Auto) => {
                "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b"
            }
            (Self::BestMp4, CodecPreference::H264) => {
                "bv*[vcodec^=avc1]+ba[ext=m4a]/bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b"
            }
            (Self::BestMp4, CodecPreference::Vp9) => {
                "bv*[vcodec^=vp9]+ba[ext=m4a]/bv*[vcodec^=vp9]+ba/bv*+ba/b"
            }
            (Self::BestMp4, CodecPreference::Av1) => {
                "bv*[vcodec^=av01]+ba[ext=m4a]/bv*[vcodec^=av01]+ba/bv*+ba/b"
            }
            (Self::Fhd1080p, CodecPreference::Auto) => {
                "bv*[height<=1080][ext=mp4]+ba[ext=m4a]/bv*[height<=1080]+ba/b[height<=1080]/b"
            }
            (Self::Fhd1080p, CodecPreference::H264) => {
                "bv*[height<=1080][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=1080][ext=mp4]+ba[ext=m4a]/bv*[height<=1080]+ba/b[height<=1080]/b"
            }
            (Self::Fhd1080p, CodecPreference::Vp9) => {
                "bv*[height<=1080][vcodec^=vp9]+ba/bv*[height<=1080]+ba/b[height<=1080]/b"
            }
            (Self::Fhd1080p, CodecPreference::Av1) => {
                "bv*[height<=1080][vcodec^=av01]+ba/bv*[height<=1080]+ba/b[height<=1080]/b"
            }
            (Self::Hd720p, CodecPreference::Auto) => {
                "bv*[height<=720][ext=mp4]+ba[ext=m4a]/bv*[height<=720]+ba/b[height<=720]/b"
            }
            (Self::Hd720p, CodecPreference::H264) => {
                "bv*[height<=720][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=720][ext=mp4]+ba[ext=m4a]/bv*[height<=720]+ba/b[height<=720]/b"
            }
            (Self::Hd720p, CodecPreference::Vp9) => {
                "bv*[height<=720][vcodec^=vp9]+ba/bv*[height<=720]+ba/b[height<=720]/b"
            }
            (Self::Hd720p, CodecPreference::Av1) => {
                "bv*[height<=720][vcodec^=av01]+ba/bv*[height<=720]+ba/b[height<=720]/b"
            }
        }
    }

    pub fn audio_extract_format(&self) -> Option<&'static str> {
        match self {
            Self::AudioMp3 => Some("mp3"),
            Self::AudioOpus => Some("opus"),
            _ => None,
        }
    }
}

/// Video veya oynatma listesi analizinden (`yt-dlp --dump-single-json`) dönen metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaMetadata {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: Option<String>,
    pub duration_seconds: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub is_playlist: bool,
    pub entry_count: Option<usize>,
    pub formats: Vec<VideoFormat>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub subtitle_langs: Vec<String>,
    #[serde(default)]
    pub storyboard: Option<crate::engine::storyboard::Storyboard>,
}

/// Tek bir akış / format seçeneği.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoFormat {
    pub format_id: String,
    pub ext: String,
    pub resolution: Option<String>,
    pub fps: Option<f32>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize_approx: Option<u64>,
}

/// Kısmi indirme (`--download-sections`) için saniye cinsinden zaman aralığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimRange {
    pub start_seconds: u64,
    pub end_seconds: Option<u64>,
}

impl TrimRange {
    /// `yt-dlp --download-sections` argümanı için `*SS-EE` biçimini üretir.
    pub fn to_ytdlp_section(&self) -> String {
        match self.end_seconds {
            Some(end) => format!("*{}-{}", self.start_seconds, end),
            None => format!("*{}-inf", self.start_seconds),
        }
    }
}

/// SponsorBlock kesme/bölüm işareti ayarları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SponsorBlockConfig {
    pub remove_sponsors: bool,
    pub mark_chapters: bool,
    pub categories: Vec<String>,
}

impl SponsorBlockConfig {
    pub const ALL_CATEGORIES: &'static [(&'static str, &'static str)] = &[
        ("sponsor", "Sponsor"),
        ("intro", "Giriş"),
        ("outro", "Bitiş"),
        ("selfpromo", "Öz Tanıtım"),
        ("interaction", "Abone Hatırlatma"),
        ("filler", "Boş Sohbet"),
    ];
}

impl Default for SponsorBlockConfig {
    fn default() -> Self {
        Self {
            remove_sponsors: false,
            mark_chapters: false,
            categories: vec![
                "sponsor".to_string(),
                "intro".to_string(),
                "outro".to_string(),
                "selfpromo".to_string(),
            ],
        }
    }
}

/// İzleme listesi taramasından dönen tek bir video girdisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistEntry {
    pub video_id: String,
    pub title: String,
    pub url: String,
    pub channel: Option<String>,
}

/// Kuyruğa eklenecek bir indirme isteği.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub title_hint: Option<String>,
    pub channel_hint: Option<String>,
    pub output_dir: PathBuf,
    pub quality_preset: QualityPreset,
    pub format_selector: String,
    #[serde(default)]
    pub custom_format_id: Option<String>,
    #[serde(default)]
    pub codec_preference: CodecPreference,
    #[serde(default)]
    pub write_subtitles: bool,
    #[serde(default)]
    pub embed_subtitles: bool,
    #[serde(default)]
    pub subtitle_langs: String,
    #[serde(default)]
    pub filename_template: String,
    pub use_aria2c: bool,
    pub aria2c_path: Option<PathBuf>,
    pub ffmpeg_dir: Option<PathBuf>,
    pub gpu_encoder: GpuEncoder,
    pub cookies_file: Option<PathBuf>,
    pub trim: Option<TrimRange>,
    pub sponsorblock: SponsorBlockConfig,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub po_token_args: Vec<String>,
    #[serde(default)]
    pub live_from_start: bool,
    #[serde(default)]
    pub wait_for_video_secs: Option<u64>,
    #[serde(default)]
    pub download_live_chat: bool,
    #[serde(default)]
    pub rate_limit: Option<String>,
    #[serde(default)]
    pub proxy_url: Option<String>,
    #[serde(default)]
    pub retries: Option<u32>,
    #[serde(default)]
    pub write_info_json: bool,
    #[serde(default)]
    pub write_comments: bool,
}

impl Default for DownloadRequest {
    fn default() -> Self {
        Self {
            url: String::new(),
            title_hint: None,
            channel_hint: None,
            output_dir: PathBuf::from("downloads"),
            quality_preset: QualityPreset::default(),
            format_selector: String::new(),
            custom_format_id: None,
            codec_preference: CodecPreference::default(),
            write_subtitles: false,
            embed_subtitles: false,
            subtitle_langs: "tr,en".to_string(),
            filename_template: DEFAULT_FILENAME_TEMPLATE.to_string(),
            use_aria2c: false,
            aria2c_path: None,
            ffmpeg_dir: None,
            gpu_encoder: GpuEncoder::default(),
            cookies_file: None,
            trim: None,
            sponsorblock: SponsorBlockConfig::default(),
            embed_metadata: true,
            embed_thumbnail: true,
            po_token_args: Vec::new(),
            live_from_start: false,
            wait_for_video_secs: None,
            download_live_chat: false,
            rate_limit: None,
            proxy_url: None,
            retries: None,
            write_info_json: false,
            write_comments: false,
        }
    }
}

/// Kuyruktaki öğenin anlık indirme durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Queued,
    FetchingMetadata,
    Downloading,
    PostProcessing,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Queued => "Sırada",
            Self::FetchingMetadata => "Analiz",
            Self::Downloading => "İndiriliyor",
            Self::PostProcessing => "İşleniyor",
            Self::Paused => "Duraklatıldı",
            Self::Completed => "Tamamlandı",
            Self::Failed => "Hata",
            Self::Cancelled => "İptal Edildi",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// `yt-dlp` stdout/stderr akışından parse edilen ilerleme bilgisi.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressUpdate {
    pub task_id: u64,
    pub status: DownloadStatus,
    pub percent: Option<f32>,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_seconds: Option<u64>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub stage_note: Option<String>,
}

/// `yt-dlp --dump-single-json` ham JSON çıktısını `MediaMetadata` yapısına dönüştürür.
pub fn parse_metadata_json(raw: &str, source_url: &str) -> Result<MediaMetadata> {
    let val: Value = serde_json::from_str(raw).context("yt-dlp JSON çıktısı ayrıştırılamadı")?;

    let is_playlist = val.get("_type").and_then(Value::as_str) == Some("playlist")
        || val.get("entries").and_then(Value::as_array).is_some();

    let entry_count = val
        .get("entries")
        .and_then(Value::as_array)
        .map(Vec::len)
        .or_else(|| {
            val.get("playlist_count")
                .and_then(Value::as_u64)
                .map(|c| c as usize)
        });

    let id = val
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();

    let title = val
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Başlıksız Medya")
        .to_string();

    let channel = val
        .get("channel")
        .or_else(|| val.get("uploader"))
        .or_else(|| val.get("playlist_uploader"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let duration_seconds = val
        .get("duration")
        .and_then(Value::as_f64)
        .map(|d| d.max(0.0).round() as u64);

    let thumbnail_url = val
        .get("thumbnail")
        .and_then(Value::as_str)
        .map(str::to_string);

    let mut formats = Vec::new();
    if let Some(arr) = val.get("formats").and_then(Value::as_array) {
        for item in arr {
            let Some(format_id) = item.get("format_id").and_then(Value::as_str) else {
                continue;
            };
            let ext = item
                .get("ext")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            let resolution = item
                .get("resolution")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    match (
                        item.get("width").and_then(Value::as_u64),
                        item.get("height").and_then(Value::as_u64),
                    ) {
                        (Some(w), Some(h)) => Some(format!("{w}x{h}")),
                        _ => None,
                    }
                });
            let fps = item.get("fps").and_then(Value::as_f64).map(|f| f as f32);
            let vcodec = item
                .get("vcodec")
                .and_then(Value::as_str)
                .filter(|s| *s != "none")
                .map(str::to_string);
            let acodec = item
                .get("acodec")
                .and_then(Value::as_str)
                .filter(|s| *s != "none")
                .map(str::to_string);
            let filesize_approx = item
                .get("filesize")
                .or_else(|| item.get("filesize_approx"))
                .and_then(Value::as_u64);

            formats.push(VideoFormat {
                format_id: format_id.to_string(),
                ext,
                resolution,
                fps,
                vcodec,
                acodec,
                filesize_approx,
            });
        }
    }

    let description = val
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(4000).collect::<String>());

    let mut sub_langs = BTreeSet::new();
    if let Some(subs) = val.get("subtitles").and_then(Value::as_object) {
        for key in subs.keys() {
            if key != "live_chat" {
                sub_langs.insert(key.clone());
            }
        }
    }

    Ok(MediaMetadata {
        id,
        url: source_url.to_string(),
        title,
        channel,
        duration_seconds,
        thumbnail_url,
        is_playlist,
        entry_count,
        formats,
        description,
        subtitle_langs: sub_langs.into_iter().take(24).collect(),
        storyboard: val
            .get("formats")
            .and_then(Value::as_array)
            .and_then(|f| crate::engine::storyboard::pick_storyboard(f)),
    })
}

/// `yt-dlp --dump-single-json --flat-playlist` ile video/playlist bilgisini çeker.
pub async fn fetch_metadata(
    ytdlp_path: &Path,
    url: &str,
    cookies_file: Option<&Path>,
) -> Result<MediaMetadata> {
    if !ytdlp_path.is_file() {
        bail!(
            "yt-dlp.exe bulunamadı: {}. Ayarlar sayfasından indirebilirsiniz.",
            ytdlp_path.display()
        );
    }

    let trimmed_url = url.trim();
    if trimmed_url.is_empty() {
        bail!("Lütfen geçerli bir YouTube URL'si girin.");
    }

    let mut cmd = hidden_command(ytdlp_path);
    cmd.args([
        "--dump-single-json",
        "--no-warnings",
        "--flat-playlist",
        "--no-color",
    ]);

    if let Some(cookies) = cookies_file
        && cookies.is_file()
    {
        cmd.arg("--cookies").arg(cookies);
    }

    cmd.arg(trimmed_url);

    let output = cmd
        .output()
        .await
        .with_context(|| format!("yt-dlp başlatılamadı: {}", ytdlp_path.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = stderr.lines().last().unwrap_or("Bilinmeyen yt-dlp hatası");
        bail!("Metadata analizi başarısız: {msg}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_metadata_json(&stdout, trimmed_url)
}

/// `DownloadRequest` ayarlarına göre eksiksiz `yt-dlp` CLI argüman listesini üretir.
pub fn build_download_args(request: &DownloadRequest) -> Vec<String> {
    let mut args = vec![
        "--newline".to_string(),
        "--no-colors".to_string(),
        "--progress".to_string(),
        "--continue".to_string(),
        "--no-mtime".to_string(),
        "--progress-template".to_string(),
        "download:FORKDL|%(progress.status)s|%(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s".to_string(),
        "--progress-template".to_string(),
        "postprocess:FORKDL_PP|%(progress.status)s|%(progress.postprocessor)s".to_string(),
        "--print".to_string(),
        "after_move:FORKDL_FILE|%(filepath)s".to_string(),
    ];

    let raw_tpl = if request.filename_template.trim().is_empty() {
        DEFAULT_FILENAME_TEMPLATE
    } else {
        request.filename_template.trim()
    };
    let mut template = request.output_dir.clone();
    for part in raw_tpl.split(['/', '\\']).filter(|p| !p.is_empty()) {
        template = template.join(part);
    }
    args.push("-o".to_string());
    args.push(template.to_string_lossy().into_owned());

    let custom_fmt = request
        .custom_format_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let format_expr = if let Some(id) = custom_fmt {
        if id.contains('+') || id.contains('/') || request.quality_preset.audio_extract_format().is_some() {
            id.to_string()
        } else {
            format!("{id}+ba[ext=m4a]/{id}+ba/{id}")
        }
    } else if !request.format_selector.trim().is_empty() {
        request.format_selector.trim().to_string()
    } else {
        request
            .quality_preset
            .format_selector_with_codec(request.codec_preference)
            .to_string()
    };
    args.push("-f".to_string());
    args.push(format_expr);

    if let Some(audio_fmt) = request.quality_preset.audio_extract_format() {
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push(audio_fmt.to_string());
    } else {
        args.push("--merge-output-format".to_string());
        args.push("mp4".to_string());
    }

    if let Some(ffmpeg_dir) = &request.ffmpeg_dir {
        args.push("--ffmpeg-location".to_string());
        args.push(ffmpeg_dir.to_string_lossy().into_owned());
    }

    if request.use_aria2c
        && let Some(aria2c) = &request.aria2c_path
        && aria2c.is_file()
    {
        args.push("--downloader".to_string());
        args.push(aria2c.to_string_lossy().into_owned());
        args.push("--downloader-args".to_string());
        args.push("aria2c:-x 16 -s 16 -k 1M --summary-interval=1".to_string());
    }

    if let Some(pp_args) = request.gpu_encoder.ytdlp_postprocessor_args() {
        args.push("--postprocessor-args".to_string());
        args.push(pp_args);
    }

    if let Some(cookies) = &request.cookies_file
        && cookies.is_file()
    {
        args.push("--cookies".to_string());
        args.push(cookies.to_string_lossy().into_owned());
    }

    if let Some(trim) = request.trim {
        args.push("--download-sections".to_string());
        args.push(trim.to_ytdlp_section());
    }

    if !request.sponsorblock.categories.is_empty() {
        let cats = request.sponsorblock.categories.join(",");
        if request.sponsorblock.remove_sponsors {
            args.push("--sponsorblock-remove".to_string());
            args.push(cats.clone());
        }
        if request.sponsorblock.mark_chapters {
            args.push("--sponsorblock-mark".to_string());
            args.push(cats);
        }
    }

    if request.write_subtitles || request.embed_subtitles || request.download_live_chat {
        let mut langs = request.subtitle_langs.trim().to_string();
        if langs.is_empty() && (request.write_subtitles || request.embed_subtitles) {
            langs = "tr,en".to_string();
        }
        if request.download_live_chat && !langs.split(',').any(|l| l.trim() == "live_chat") {
            if !langs.is_empty() {
                langs.push(',');
            }
            langs.push_str("live_chat");
        }
        if request.write_subtitles || request.download_live_chat {
            args.push("--write-subs".to_string());
        }
        if request.write_subtitles || request.embed_subtitles {
            args.push("--write-auto-subs".to_string());
        }
        if !langs.is_empty() {
            args.push("--sub-langs".to_string());
            args.push(langs);
        }
        if request.embed_subtitles && request.quality_preset.audio_extract_format().is_none() {
            args.push("--embed-subs".to_string());
        }
    }

    if request.live_from_start {
        args.push("--live-from-start".to_string());
    }
    if let Some(wait_secs) = request.wait_for_video_secs.filter(|&w| w > 0) {
        args.push("--wait-for-video".to_string());
        args.push(wait_secs.to_string());
    }

    if let Some(limit) = request
        .rate_limit
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--limit-rate".to_string());
        args.push(limit.to_string());
    }
    if let Some(proxy) = request
        .proxy_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--proxy".to_string());
        args.push(proxy.to_string());
    }
    if let Some(retries) = request.retries {
        args.push("--retries".to_string());
        args.push(retries.to_string());
    }

    if request.write_info_json || request.write_comments {
        args.push("--write-info-json".to_string());
    }
    if request.write_comments {
        args.push("--write-comments".to_string());
    }

    if request.embed_metadata {
        args.push("--embed-metadata".to_string());
    }

    if request.embed_thumbnail {
        args.push("--embed-thumbnail".to_string());
    }

    for extra in &request.po_token_args {
        args.push(extra.clone());
    }

    args.push(request.url.trim().to_string());
    args
}

/// Metin veya `.txt` dosya içeriğinden geçerli medya URL'lerini ayıklar.
pub fn parse_batch_urls(raw: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut urls = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        for token in trimmed.split_whitespace() {
            if (token.starts_with("https://") || token.starts_with("http://"))
                && seen.insert(token.to_string())
            {
                urls.push(token.to_string());
            }
        }
    }
    urls
}

/// Pano algılayıcı için tekil YouTube URL'si olup olmadığını kontrol eder.
pub fn is_youtube_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.contains(' ') {
        return false;
    }
    let Some(after_scheme) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    else {
        return false;
    };
    let host = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    matches!(
        host.to_ascii_lowercase().as_str(),
        "youtube.com"
            | "www.youtube.com"
            | "m.youtube.com"
            | "music.youtube.com"
            | "youtu.be"
    )
}

/// Küçük resmi yerel önbellek dizinine indirir (zaten varsa yeniden indirmez).
pub async fn download_thumbnail_to_cache(
    url: &str,
    video_id: &str,
    cache_dir: &Path,
) -> Result<PathBuf> {
    tokio::fs::create_dir_all(cache_dir).await?;
    let safe_id: String = video_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_id = if safe_id.is_empty() {
        "thumb".to_string()
    } else {
        safe_id
    };

    for ext in ["jpg", "webp", "png"] {
        let existing = cache_dir.join(format!("{safe_id}.{ext}"));
        if let Ok(meta) = tokio::fs::metadata(&existing).await
            && meta.len() > 0
        {
            return Ok(existing);
        }
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()?;
    let resp = client.get(url).send().await?.error_for_status()?;
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = if content_type.contains("png") || url.contains(".png") {
        "png"
    } else if content_type.contains("webp") || url.contains(".webp") {
        "webp"
    } else {
        "jpg"
    };
    let dest = cache_dir.join(format!("{safe_id}.{ext}"));
    let bytes = resp.bytes().await?;
    tokio::fs::write(&dest, &bytes).await?;
    Ok(dest)
}

/// `yt-dlp --print after_move:FORKDL_FILE|%(filepath)s` satırından nihai dosya yolunu çıkarır.
pub fn parse_output_filepath_line(line: &str) -> Option<PathBuf> {
    let path = line.trim().strip_prefix("FORKDL_FILE|")?.trim();
    if path.is_empty() || path == "NA" {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

/// `yt-dlp` stdout satırını parse ederek ilerleme güncellemesi döndürür.
pub fn parse_progress_line(task_id: u64, line: &str) -> Option<ProgressUpdate> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("FORKDL|") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() < 7 {
            return None;
        }
        let raw_status = parts[0].trim();
        let percent = parse_percent(parts[1]);
        let downloaded_bytes = parse_opt_u64(parts[2]);
        let total_bytes = parse_opt_u64(parts[3]).or_else(|| parse_opt_u64(parts[4]));
        let speed_bytes_per_sec = parse_opt_f64_as_u64(parts[5]);
        let eta_seconds = parse_opt_f64_as_u64(parts[6]);

        let status = match raw_status {
            "finished" => DownloadStatus::PostProcessing,
            "error" => DownloadStatus::Failed,
            _ => DownloadStatus::Downloading,
        };

        return Some(ProgressUpdate {
            task_id,
            status,
            percent: percent.or_else(|| {
                if status == DownloadStatus::PostProcessing {
                    Some(100.0)
                } else {
                    None
                }
            }),
            speed_bytes_per_sec,
            eta_seconds,
            downloaded_bytes,
            total_bytes,
            stage_note: None,
        });
    }

    if let Some(rest) = trimmed.strip_prefix("FORKDL_PP|") {
        let mut parts = rest.split('|');
        let pp_status = parts.next().unwrap_or("").trim();
        let pp_name = parts.next().unwrap_or("FFmpeg").trim();
        let note = match pp_status {
            "finished" => format!("Tamamlandı: {pp_name}"),
            _ => format!("İşleniyor: {pp_name}"),
        };
        return Some(ProgressUpdate {
            task_id,
            status: DownloadStatus::PostProcessing,
            percent: Some(100.0),
            speed_bytes_per_sec: None,
            eta_seconds: Some(0),
            downloaded_bytes: None,
            total_bytes: None,
            stage_note: Some(note),
        });
    }

    // aria2c veya standart yt-dlp `[download]  42.3% ...` fallback satırı
    if trimmed.starts_with("[download]") && trimmed.contains('%') {
        let percent = trimmed
            .split_whitespace()
            .find(|tok| tok.ends_with('%'))
            .and_then(parse_percent);
        if percent.is_some() {
            return Some(ProgressUpdate {
                task_id,
                status: DownloadStatus::Downloading,
                percent,
                speed_bytes_per_sec: None,
                eta_seconds: None,
                downloaded_bytes: None,
                total_bytes: None,
                stage_note: None,
            });
        }
    }

    None
}

/// İzleme listesi taraması için `--dump-single-json --flat-playlist` çıktısından son videoları ayrıştırır.
pub fn parse_playlist_entries_json(raw: &str) -> Result<Vec<PlaylistEntry>> {
    let val: Value = serde_json::from_str(raw).context("Playlist JSON çıktısı ayrıştırılamadı")?;
    let default_channel = val
        .get("channel")
        .or_else(|| val.get("uploader"))
        .or_else(|| val.get("playlist_uploader"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let Some(entries) = val.get("entries").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for entry in entries {
        let Some(video_id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        let title = entry
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Başlıksız Video")
            .to_string();
        let url = entry
            .get("webpage_url")
            .or_else(|| entry.get("url"))
            .and_then(Value::as_str)
            .map(|s| {
                if s.starts_with("http") {
                    s.to_string()
                } else {
                    format!("https://www.youtube.com/watch?v={s}")
                }
            })
            .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={video_id}"));
        let channel = entry
            .get("channel")
            .or_else(|| entry.get("uploader"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| default_channel.clone());

        out.push(PlaylistEntry {
            video_id: video_id.to_string(),
            title,
            url,
            channel,
        });
    }
    Ok(out)
}

/// Kanal veya oynatma listesindeki son `max_entries` videoyu düz tarama ile getirir.
pub async fn fetch_playlist_entries(
    ytdlp_path: &Path,
    url: &str,
    cookies_file: Option<&Path>,
    max_entries: usize,
) -> Result<Vec<PlaylistEntry>> {
    if !ytdlp_path.is_file() {
        bail!("yt-dlp.exe bulunamadı: {}", ytdlp_path.display());
    }
    let limit = max_entries.clamp(1, 50).to_string();
    let mut cmd = hidden_command(ytdlp_path);
    cmd.args([
        "--dump-single-json",
        "--flat-playlist",
        "--no-warnings",
        "--no-color",
        "--playlist-end",
        &limit,
    ]);
    if let Some(cookies) = cookies_file
        && cookies.is_file()
    {
        cmd.arg("--cookies").arg(cookies);
    }
    cmd.arg(url.trim());

    let output = cmd.output().await.context("yt-dlp watchlist taraması başarısız")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Watchlist tarama hatası: {}", stderr.trim());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_playlist_entries_json(&stdout)
}

fn parse_percent(raw: &str) -> Option<f32> {
    let cleaned = raw.trim().trim_end_matches('%').trim();
    if cleaned.is_empty() || cleaned == "NA" || cleaned == "N/A" {
        return None;
    }
    cleaned.parse::<f32>().ok().map(|v| v.clamp(0.0, 100.0))
}

fn parse_opt_u64(raw: &str) -> Option<u64> {
    let cleaned = raw.trim();
    if cleaned.is_empty() || cleaned == "NA" || cleaned == "None" {
        return None;
    }
    cleaned
        .parse::<u64>()
        .ok()
        .or_else(|| cleaned.parse::<f64>().ok().map(|f| f.max(0.0) as u64))
}

fn parse_opt_f64_as_u64(raw: &str) -> Option<u64> {
    let cleaned = raw.trim();
    if cleaned.is_empty() || cleaned == "NA" || cleaned == "None" {
        return None;
    }
    cleaned.parse::<f64>().ok().map(|f| f.max(0.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_video_metadata_json() {
        let sample = r#"{
            "id": "dQw4w9WgXcQ",
            "title": "Sample Video",
            "channel": "Demo Channel",
            "duration": 212.4,
            "thumbnail": "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg",
            "formats": [
                {
                    "format_id": "137",
                    "ext": "mp4",
                    "width": 1920,
                    "height": 1080,
                    "fps": 60,
                    "vcodec": "avc1.640028",
                    "acodec": "none",
                    "filesize": 104857600
                }
            ]
        }"#;

        let meta = parse_metadata_json(sample, "https://youtube.com/watch?v=dQw4w9WgXcQ")
            .expect("valid metadata");
        assert_eq!(meta.id, "dQw4w9WgXcQ");
        assert_eq!(meta.title, "Sample Video");
        assert_eq!(meta.channel.as_deref(), Some("Demo Channel"));
        assert_eq!(meta.duration_seconds, Some(212));
        assert!(!meta.is_playlist);
        assert_eq!(meta.formats.len(), 1);
        assert_eq!(meta.formats[0].resolution.as_deref(), Some("1920x1080"));
    }

    #[test]
    fn parses_progress_template_lines() {
        let line = "FORKDL|downloading| 42.5%|5242880|12345678|NA|2097152.0|4.0";
        let update = parse_progress_line(7, line).expect("progress update");
        assert_eq!(update.task_id, 7);
        assert_eq!(update.status, DownloadStatus::Downloading);
        assert_eq!(update.percent, Some(42.5));
        assert_eq!(update.downloaded_bytes, Some(5_242_880));
        assert_eq!(update.total_bytes, Some(12_345_678));
        assert_eq!(update.speed_bytes_per_sec, Some(2_097_152));
        assert_eq!(update.eta_seconds, Some(4));

        let pp_line = "FORKDL_PP|started|Merger";
        let pp = parse_progress_line(7, pp_line).expect("pp update");
        assert_eq!(pp.status, DownloadStatus::PostProcessing);
        assert_eq!(pp.stage_note.as_deref(), Some("İşleniyor: Merger"));
    }

    #[test]
    fn builds_download_args_with_nvenc_trim_and_metadata() {
        let req = DownloadRequest {
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            output_dir: PathBuf::from("downloads"),
            quality_preset: QualityPreset::Fhd1080p,
            ffmpeg_dir: Some(PathBuf::from("bin")),
            gpu_encoder: GpuEncoder::Nvenc,
            trim: Some(TrimRange {
                start_seconds: 15,
                end_seconds: Some(90),
            }),
            sponsorblock: SponsorBlockConfig {
                remove_sponsors: true,
                mark_chapters: false,
                categories: vec!["sponsor".to_string()],
            },
            embed_metadata: true,
            embed_thumbnail: true,
            ..Default::default()
        };

        let args = build_download_args(&req);
        assert!(args.contains(&"--download-sections".to_string()));
        assert!(args.contains(&"*15-90".to_string()));
        assert!(args.contains(&"--sponsorblock-remove".to_string()));
        assert!(args.contains(&"--embed-metadata".to_string()));
        assert!(args.contains(&"--postprocessor-args".to_string()));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/watch?v=abc123")
        );
    }

    #[test]
    fn builds_download_args_for_faz5_7_8_flags() {
        let req = DownloadRequest {
            url: "https://www.youtube.com/watch?v=live1".to_string(),
            quality_preset: QualityPreset::BestMp4,
            codec_preference: CodecPreference::Av1,
            write_subtitles: true,
            embed_subtitles: true,
            subtitle_langs: "tr,en".to_string(),
            live_from_start: true,
            wait_for_video_secs: Some(30),
            download_live_chat: true,
            rate_limit: Some("2.5M".to_string()),
            proxy_url: Some("socks5://127.0.0.1:9050".to_string()),
            retries: Some(10),
            write_info_json: false,
            write_comments: true,
            ..Default::default()
        };
        let args = build_download_args(&req);
        assert!(args.iter().any(|a| a.contains("av01")));
        assert!(args.contains(&"--write-subs".to_string()));
        assert!(args.contains(&"--embed-subs".to_string()));
        assert!(args.contains(&"tr,en,live_chat".to_string()));
        assert!(args.contains(&"--live-from-start".to_string()));
        assert!(args.contains(&"--wait-for-video".to_string()));
        assert!(args.contains(&"30".to_string()));
        assert!(args.contains(&"--limit-rate".to_string()));
        assert!(args.contains(&"2.5M".to_string()));
        assert!(args.contains(&"--proxy".to_string()));
        assert!(args.contains(&"socks5://127.0.0.1:9050".to_string()));
        assert!(args.contains(&"--retries".to_string()));
        assert!(args.contains(&"10".to_string()));
        assert!(args.contains(&"--write-info-json".to_string()));
        assert!(args.contains(&"--write-comments".to_string()));
    }

    #[test]
    fn parses_batch_urls_and_youtube_url_detection() {
        let raw = r#"
        # Açıklama satırı
        https://www.youtube.com/watch?v=abc123
        https://youtu.be/xyz789
        https://www.youtube.com/watch?v=abc123
        not-a-url
        "#;
        let urls = parse_batch_urls(raw);
        assert_eq!(urls.len(), 2);
        assert!(is_youtube_url("https://www.youtube.com/watch?v=abc123"));
        assert!(is_youtube_url("https://youtu.be/xyz789"));
        assert!(!is_youtube_url("https://example.com/video.mp4"));
    }

    #[test]
    fn parses_playlist_entries_from_flat_json() {
        let raw = r#"{
            "channel": "Rust Kanalı",
            "entries": [
                {"id": "vid1", "title": "Bölüm 1", "url": "vid1"},
                {"id": "vid2", "title": "Bölüm 2", "webpage_url": "https://www.youtube.com/watch?v=vid2"}
            ]
        }"#;
        let entries = parse_playlist_entries_json(raw).expect("playlist entries");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].url, "https://www.youtube.com/watch?v=vid1");
        assert_eq!(entries[1].channel.as_deref(), Some("Rust Kanalı"));
    }

    #[test]
    fn parses_output_filepath_line_from_ytdlp_print() {
        assert_eq!(
            parse_output_filepath_line("FORKDL_FILE|C:\\Videos\\sample.mp4"),
            Some(PathBuf::from("C:\\Videos\\sample.mp4"))
        );
        assert_eq!(parse_output_filepath_line("FORKDL_FILE|NA"), None);
    }
}
