use crate::auth::webview_login::{
    AuthStatus, PoTokenConfig, default_cookies_path, load_existing_cookie_status,
};
use crate::db::sqlite::{
    Database, DownloadHistoryEntry, WatchlistEntry, default_db_path, extract_video_id_from_url,
};
use crate::engine::ffmpeg::GpuEncoder;
use crate::engine::nfo::{extract_description_from_info_json, find_info_json_path, write_nfo_for_video};
use crate::engine::potoken::{PotServerStatus, current_local_hhmm, is_within_schedule_window};
use crate::engine::queue::{QueueItem, QueueManager};
use crate::engine::updater::{BinaryPaths, BinaryStatus, ReleaseChannel};
use crate::engine::whisper::{WhisperConfig, generate_transcript};
pub use crate::engine::app_data_dir;
use crate::engine::ytdlp::{
    CodecPreference, DEFAULT_FILENAME_TEMPLATE, DownloadRequest, DownloadStatus, MediaMetadata,
    PlaylistEntry, ProgressUpdate, QualityPreset, SponsorBlockConfig, TrimRange,
};
use crate::system::ipc::{DEFAULT_IPC_PORT, generate_ipc_token};
use crate::engine::storyboard::StoryboardFrame;
use crate::system::TrayCommand;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;
use tokio::sync::mpsc;
use tracing::warn;

const SETTINGS_KEY: &str = "app_settings_v1";

/// Sol kenar çubuğundaki ana uygulama görünümleri.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NavRoute {
    #[default]
    Download,
    Queue,
    Watchlist,
    History,
    Settings,
}

impl NavRoute {
    pub const ALL: &'static [Self] = &[
        Self::Download,
        Self::Queue,
        Self::Watchlist,
        Self::History,
        Self::Settings,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Download => "İndir",
            Self::Queue => "Kuyruk",
            Self::Watchlist => "İzleme Listesi",
            Self::History => "Geçmiş",
            Self::Settings => "Ayarlar",
        }
    }
}

/// Uygulama genelinde kullanıcıya okunabilir mesajlar üreten hata tipi.
#[allow(dead_code)]
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Harici araç bulunamadı: {0}")]
    BinaryMissing(String),
    #[error("yt-dlp işlemi başarısız oldu: {0}")]
    YtDlp(String),
    #[error("YouTube oturum hatası: {0}")]
    Auth(String),
    #[error("Veritabanı hatası: {0}")]
    Database(String),
    #[error("G/Ç hatası: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub level: ToastLevel,
    pub title: String,
    pub detail: Option<String>,
}

/// SQLite üzerinde kalıcı olarak saklanan kullanıcı ayarları.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedSettings {
    /// `false` = Basit Mod (yalnızca kalite seçimi), `true` = Gelişmiş (Power User) Mod.
    pub power_mode: bool,
    /// Pencere kapatılınca uygulama tepside çalışmaya devam eder.
    pub close_to_tray: bool,
    /// PO Token etkinse yerel sunucuyu açılışta başlat.
    pub pot_server_autostart: bool,
    pub dark_mode: bool,
    pub gpu_encoder: GpuEncoder,
    pub release_channel: ReleaseChannel,
    pub selected_preset: QualityPreset,
    pub use_aria2c: bool,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub max_concurrent: usize,
    pub output_dir: PathBuf,
    pub po_token_enabled: bool,
    pub po_token_base_url: String,
    pub sponsorblock: SponsorBlockConfig,
    pub whisper_config: WhisperConfig,
    pub notifications_enabled: bool,
    // Faz 5
    pub codec_preference: CodecPreference,
    pub write_subtitles: bool,
    pub embed_subtitles: bool,
    pub subtitle_langs: String,
    pub filename_template: String,
    // Faz 6
    pub clipboard_watch_enabled: bool,
    pub smart_mode_enabled: bool,
    pub ipc_enabled: bool,
    pub ipc_port: u16,
    pub ipc_token: String,
    // Faz 7
    pub rate_limit: String,
    pub proxy_url: String,
    pub max_retries: u32,
    pub schedule_enabled: bool,
    pub schedule_start_hhmm: String,
    pub schedule_end_hhmm: String,
    // Faz 8
    pub generate_nfo: bool,
    pub fetch_comments: bool,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            power_mode: false,
            close_to_tray: true,
            pot_server_autostart: true,
            dark_mode: true,
            gpu_encoder: GpuEncoder::Auto,
            release_channel: ReleaseChannel::Stable,
            selected_preset: QualityPreset::BestMp4,
            use_aria2c: true,
            embed_metadata: true,
            embed_thumbnail: true,
            max_concurrent: 3,
            output_dir: default_output_dir(),
            po_token_enabled: false,
            po_token_base_url: "http://127.0.0.1:4416".to_string(),
            sponsorblock: SponsorBlockConfig::default(),
            whisper_config: WhisperConfig::default(),
            notifications_enabled: true,
            codec_preference: CodecPreference::Auto,
            write_subtitles: false,
            embed_subtitles: false,
            subtitle_langs: "tr,en".to_string(),
            filename_template: DEFAULT_FILENAME_TEMPLATE.to_string(),
            clipboard_watch_enabled: false,
            smart_mode_enabled: false,
            ipc_enabled: true,
            ipc_port: DEFAULT_IPC_PORT,
            ipc_token: generate_ipc_token(),
            rate_limit: String::new(),
            proxy_url: String::new(),
            max_retries: 5,
            schedule_enabled: false,
            schedule_start_hhmm: "23:00".to_string(),
            schedule_end_hhmm: "07:00".to_string(),
            generate_nfo: false,
            fetch_comments: false,
        }
    }
}

/// Varsayılan indirme klasörü: `%USERPROFILE%\Downloads\ForkDownloader`.
fn default_output_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .map(|home| home.join("Downloads").join("ForkDownloader"))
        .unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("downloads")
        })
}

/// İzleme listesi taraması sonucu bulunan yeni videolar.
#[derive(Debug, Clone)]
pub struct WatchlistScanResult {
    pub watchlist_id: i64,
    pub source_name: String,
    pub new_entries: Vec<PlaylistEntry>,
    /// Bu kaynak taranamadıysa hata metni (diğer kaynaklar taranmaya devam eder).
    pub error: Option<String>,
}

/// Arka planda indirilip kurulan isteğe bağlı araçlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    PotServer,
    Whisper,
}

/// Tokio arka plan görevlerinden GPUI arayüzüne iletilen olaylar.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum AppEvent {
    Toast(ToastMessage),
    BinaryStatusRefreshed(BinaryStatus),
    BinaryDownloadProgress(String),
    BinaryDownloadFinished(Result<BinaryStatus, String>),
    GpuDetected(GpuEncoder),
    MetadataLoaded(MediaMetadata),
    MetadataFailed(String),
    ThumbnailReady {
        video_id: String,
        path: PathBuf,
    },
    AuthFinished(Result<AuthStatus, String>),
    DownloadProgress(ProgressUpdate),
    DownloadFinished {
        task_id: u64,
        status: DownloadStatus,
        output_file: Option<PathBuf>,
        error: Option<String>,
    },
    WhisperFinished(Result<PathBuf, String>),
    WatchlistScanFinished {
        result: Result<Vec<WatchlistScanResult>, String>,
        manual: bool,
    },
    WatchlistChanged,
    StoryboardReady {
        video_id: String,
        result: Result<Vec<StoryboardFrame>, String>,
    },
    ToolProgress {
        tool: ToolKind,
        note: String,
    },
    ToolInstalled {
        tool: ToolKind,
        result: Result<(), String>,
    },
    ExternalEnqueue {
        url: String,
        title_hint: Option<String>,
        auto_start: bool,
        source: String,
    },
    PotStatusUpdated(PotServerStatus),
    PotPluginInstalled(Result<PathBuf, String>),
    NfoGenerated(Result<PathBuf, String>),
    TrayAction(TrayCommand),
}

/// Uygulama geneli paylaşılan durum.
pub struct AppState {
    pub active_route: NavRoute,
    pub sidebar_collapsed: bool,
    pub power_mode: bool,
    pub close_to_tray: bool,
    pub dark_mode: bool,
    pub tokio_handle: tokio::runtime::Handle,
    pub event_tx: mpsc::UnboundedSender<AppEvent>,
    pub event_rx: Option<mpsc::UnboundedReceiver<AppEvent>>,
    pub binary_paths: BinaryPaths,
    pub binary_status: BinaryStatus,
    pub gpu_encoder: GpuEncoder,
    pub detected_gpu: Option<GpuEncoder>,
    pub release_channel: ReleaseChannel,
    pub auth_status: AuthStatus,
    pub is_authenticating: bool,
    pub po_token_config: PoTokenConfig,
    pub whisper_config: WhisperConfig,
    pub output_dir: PathBuf,
    pub cookies_path: PathBuf,
    pub last_toast: Option<ToastMessage>,
    pub last_toast_at: Option<std::time::Instant>,
    /// GPUI ana iş parçacığında gösterilmeyi bekleyen sistem bildirimleri (başlık, gövde).
    pub pending_notifications: Vec<(String, String)>,
    /// Analiz edilen videonun storyboard kareleri.
    pub storyboard_frames: Vec<StoryboardFrame>,
    pub storyboard_loading: bool,
    /// İsteğe bağlı araç kurulumları (PO Token sunucusu, Whisper).
    pub installing_tool: Option<ToolKind>,
    pub tool_note: Option<String>,
    pub pot_server_autostart: bool,
    /// İzleme listesine eklerken kanaldaki mevcut videoları da indir.
    pub watchlist_include_existing: bool,

    // Faz 2: Analiz & İndirme Motoru + Kuyruk
    pub is_analyzing: bool,
    pub analyzed_media: Option<MediaMetadata>,
    pub selected_preset: QualityPreset,
    pub use_aria2c: bool,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub max_concurrent: usize,
    pub is_downloading_binaries: bool,
    pub binary_download_note: Option<String>,
    pub queue: Vec<QueueItem>,
    pub queue_manager: QueueManager,
    pub next_task_id: u64,

    // Faz 4: Timeline Trimmer, SponsorBlock, SQLite Geçmiş/Watchlist & Sistem
    pub db: Option<Database>,
    pub trim_enabled: bool,
    pub trim_start_sec: u64,
    pub trim_end_sec: Option<u64>,
    pub trim_duration_sec: u64,
    pub sponsorblock: SponsorBlockConfig,
    pub history: Vec<DownloadHistoryEntry>,
    pub history_query: String,
    pub watchlist: Vec<WatchlistEntry>,
    pub is_scanning_watchlist: bool,
    pub notifications_enabled: bool,

    // Faz 5: Kodek, Altyazı, Küçük Resim & Şablon
    pub codec_preference: CodecPreference,
    pub selected_custom_format_id: Option<String>,
    pub write_subtitles: bool,
    pub embed_subtitles: bool,
    pub subtitle_langs: String,
    pub filename_template: String,
    pub analyzed_thumbnail_path: Option<PathBuf>,
    pub thumbnail_cache_dir: PathBuf,

    // Faz 6: Tarayıcı Eklentisi IPC, Pano İzleme & Akıllı Mod
    pub clipboard_watch_enabled: bool,
    pub smart_mode_enabled: bool,
    pub last_clipboard_url: Option<String>,
    pub ipc_enabled: bool,
    pub ipc_port: u16,
    pub ipc_token: String,

    // Faz 7: Canlı Yayın, Ağ Hızı/Proxy, Zamanlayıcı & PO Token Sağlık
    pub live_from_start: bool,
    pub wait_for_video_secs: u64,
    pub download_live_chat: bool,
    pub rate_limit: String,
    pub proxy_url: String,
    pub max_retries: u32,
    pub schedule_enabled: bool,
    pub schedule_start_hhmm: String,
    pub schedule_end_hhmm: String,
    pub pot_status: Option<PotServerStatus>,
    pub is_installing_pot_plugin: bool,

    // Faz 8: NFO Yan Dosya & FTS5 Derin Arşiv
    pub generate_nfo: bool,
    pub fetch_comments: bool,
}

impl AppState {
    pub fn new(tokio_handle: tokio::runtime::Handle) -> Self {
        let db = match Database::open(default_db_path()) {
            Ok(d) => Some(d),
            Err(err) => {
                warn!(%err, "SQLite veritabanı açılamadı");
                None
            }
        };
        Self::with_database(tokio_handle, db)
    }

    pub fn with_database(tokio_handle: tokio::runtime::Handle, db: Option<Database>) -> Self {
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let binary_paths = BinaryPaths::resolve_default();
        let binary_status = binary_paths.check_status();
        let cookies_path = default_cookies_path();
        let auth_status = load_existing_cookie_status(&cookies_path);

        let persisted = db
            .as_ref()
            .and_then(|d| d.load_setting(SETTINGS_KEY).ok().flatten())
            .and_then(|raw| serde_json::from_str::<PersistedSettings>(&raw).ok())
            .unwrap_or_default();

        let history = db
            .as_ref()
            .and_then(|d| d.list_downloads("", 100).ok())
            .unwrap_or_default();
        let watchlist = db
            .as_ref()
            .and_then(|d| d.list_watchlist().ok())
            .unwrap_or_default();

        let mut restored_queue = Vec::new();
        let mut max_restored_id = 0u64;
        if let Some(database) = &db
            && let Ok(rows) = database.load_queue_items()
        {
            for row in rows {
                if let Ok(req) = serde_json::from_str::<DownloadRequest>(&row.request_json) {
                    max_restored_id = max_restored_id.max(row.task_id);
                    let mut item = QueueItem::from_request(row.task_id, req);
                    item.title = row.title;
                    item.channel = row.channel;
                    item.percent = row.percent;
                    item.status = if row.status == "Failed" {
                        DownloadStatus::Failed
                    } else {
                        DownloadStatus::Paused
                    };
                    item.stage_note = Some("Önceki oturumdan geri yüklendi".to_string());
                    restored_queue.push(item);
                }
            }
        }

        let max_concurrent = persisted.max_concurrent.clamp(1, 8);
        let ipc_token = if persisted.ipc_token.trim().is_empty() {
            generate_ipc_token()
        } else {
            persisted.ipc_token
        };
        let thumbnail_cache_dir = cookies_path
            .parent()
            .map(|p| p.join("thumbs"))
            .unwrap_or_else(|| PathBuf::from(".forkdownloader").join("thumbs"));

        Self {
            active_route: NavRoute::Download,
            sidebar_collapsed: false,
            power_mode: persisted.power_mode,
            close_to_tray: persisted.close_to_tray,
            dark_mode: persisted.dark_mode,
            tokio_handle,
            event_tx,
            event_rx: Some(event_rx),
            binary_paths,
            binary_status,
            gpu_encoder: persisted.gpu_encoder,
            detected_gpu: None,
            release_channel: persisted.release_channel,
            auth_status,
            is_authenticating: false,
            po_token_config: PoTokenConfig {
                enabled: persisted.po_token_enabled,
                base_url: persisted.po_token_base_url,
            },
            whisper_config: persisted.whisper_config,
            output_dir: persisted.output_dir,
            cookies_path,
            last_toast: None,
            last_toast_at: None,
            pending_notifications: Vec::new(),
            storyboard_frames: Vec::new(),
            storyboard_loading: false,
            installing_tool: None,
            tool_note: None,
            pot_server_autostart: persisted.pot_server_autostart,
            watchlist_include_existing: false,
            is_analyzing: false,
            analyzed_media: None,
            selected_preset: persisted.selected_preset,
            use_aria2c: persisted.use_aria2c,
            embed_metadata: persisted.embed_metadata,
            embed_thumbnail: persisted.embed_thumbnail,
            max_concurrent,
            is_downloading_binaries: false,
            binary_download_note: None,
            queue: restored_queue,
            queue_manager: QueueManager::new(max_concurrent),
            next_task_id: max_restored_id + 1,
            db,
            trim_enabled: false,
            trim_start_sec: 0,
            trim_end_sec: Some(300),
            trim_duration_sec: 300,
            sponsorblock: persisted.sponsorblock,
            history,
            history_query: String::new(),
            watchlist,
            is_scanning_watchlist: false,
            notifications_enabled: persisted.notifications_enabled,
            codec_preference: persisted.codec_preference,
            selected_custom_format_id: None,
            write_subtitles: persisted.write_subtitles,
            embed_subtitles: persisted.embed_subtitles,
            subtitle_langs: persisted.subtitle_langs,
            filename_template: persisted.filename_template,
            analyzed_thumbnail_path: None,
            thumbnail_cache_dir,
            clipboard_watch_enabled: persisted.clipboard_watch_enabled,
            smart_mode_enabled: persisted.smart_mode_enabled,
            last_clipboard_url: None,
            ipc_enabled: persisted.ipc_enabled,
            ipc_port: persisted.ipc_port,
            ipc_token,
            live_from_start: false,
            wait_for_video_secs: 0,
            download_live_chat: false,
            rate_limit: persisted.rate_limit,
            proxy_url: persisted.proxy_url,
            max_retries: persisted.max_retries,
            schedule_enabled: persisted.schedule_enabled,
            schedule_start_hhmm: persisted.schedule_start_hhmm,
            schedule_end_hhmm: persisted.schedule_end_hhmm,
            pot_status: None,
            is_installing_pot_plugin: false,
            generate_nfo: persisted.generate_nfo,
            fetch_comments: persisted.fetch_comments,
        }
    }

    pub fn persist_settings(&self) {
        let Some(db) = &self.db else {
            return;
        };
        let snapshot = PersistedSettings {
            power_mode: self.power_mode,
            close_to_tray: self.close_to_tray,
            pot_server_autostart: self.pot_server_autostart,
            dark_mode: self.dark_mode,
            gpu_encoder: self.gpu_encoder,
            release_channel: self.release_channel,
            selected_preset: self.selected_preset,
            use_aria2c: self.use_aria2c,
            embed_metadata: self.embed_metadata,
            embed_thumbnail: self.embed_thumbnail,
            max_concurrent: self.max_concurrent,
            output_dir: self.output_dir.clone(),
            po_token_enabled: self.po_token_config.enabled,
            po_token_base_url: self.po_token_config.base_url.clone(),
            sponsorblock: self.sponsorblock.clone(),
            whisper_config: self.whisper_config.clone(),
            notifications_enabled: self.notifications_enabled,
            codec_preference: self.codec_preference,
            write_subtitles: self.write_subtitles,
            embed_subtitles: self.embed_subtitles,
            subtitle_langs: self.subtitle_langs.clone(),
            filename_template: self.filename_template.clone(),
            clipboard_watch_enabled: self.clipboard_watch_enabled,
            smart_mode_enabled: self.smart_mode_enabled,
            ipc_enabled: self.ipc_enabled,
            ipc_port: self.ipc_port,
            ipc_token: self.ipc_token.clone(),
            rate_limit: self.rate_limit.clone(),
            proxy_url: self.proxy_url.clone(),
            max_retries: self.max_retries,
            schedule_enabled: self.schedule_enabled,
            schedule_start_hhmm: self.schedule_start_hhmm.clone(),
            schedule_end_hhmm: self.schedule_end_hhmm.clone(),
            generate_nfo: self.generate_nfo,
            fetch_comments: self.fetch_comments,
        };
        if let Ok(json) = serde_json::to_string(&snapshot) {
            let _ = db.save_setting(SETTINGS_KEY, &json);
        }
    }

    pub fn persist_queue_item(&self, item: &QueueItem) {
        let Some(db) = &self.db else {
            return;
        };
        if let Ok(req_json) = serde_json::to_string(&item.request) {
            let status_str = match item.status {
                DownloadStatus::Failed => "Failed",
                DownloadStatus::Paused => "Paused",
                _ => "Queued",
            };
            let _ = db.upsert_queue_item(
                item.id,
                &item.title,
                &item.channel,
                &req_json,
                status_str,
                item.percent,
            );
        }
    }

    pub fn remove_persisted_queue_item(&self, task_id: u64) {
        if let Some(db) = &self.db {
            let _ = db.delete_queue_item(task_id);
        }
    }

    pub fn refresh_binaries(&mut self) {
        self.binary_status = self.binary_paths.check_status();
    }

    pub fn reload_history(&mut self) {
        if let Some(db) = &self.db
            && let Ok(rows) = db.list_downloads(&self.history_query, 100)
        {
            self.history = rows;
        }
    }

    pub fn reload_watchlist(&mut self) {
        if let Some(db) = &self.db
            && let Ok(rows) = db.list_watchlist()
        {
            self.watchlist = rows;
        }
    }

    pub fn push_toast(&mut self, level: ToastLevel, title: impl Into<String>, detail: Option<String>) {
        self.last_toast = Some(ToastMessage {
            level,
            title: title.into(),
            detail,
        });
        self.last_toast_at = Some(std::time::Instant::now());
    }

    /// Süresi dolan bildirimi gizler; değişiklik olduysa `true` döner.
    pub fn expire_toast(&mut self) -> bool {
        let Some(toast) = &self.last_toast else {
            return false;
        };
        let ttl = match toast.level {
            ToastLevel::Error => std::time::Duration::from_secs(10),
            ToastLevel::Warning => std::time::Duration::from_secs(7),
            _ => std::time::Duration::from_secs(4),
        };
        if self.last_toast_at.is_some_and(|at| at.elapsed() >= ttl) {
            self.last_toast = None;
            self.last_toast_at = None;
            return true;
        }
        false
    }

    /// Masaüstü bildirimini sıraya alır (ayar kapalıysa yok sayılır).
    pub fn notify(&mut self, title: impl Into<String>, body: impl Into<String>) {
        if self.notifications_enabled {
            self.pending_notifications.push((title.into(), body.into()));
        }
    }

    pub fn dismiss_toast(&mut self) {
        self.last_toast = None;
        self.last_toast_at = None;
    }

    pub fn active_trim_range(&self) -> Option<TrimRange> {
        if !self.trim_enabled {
            return None;
        }
        let end = self
            .trim_end_sec
            .filter(|e| *e > self.trim_start_sec && *e < self.trim_duration_sec);
        Some(TrimRange {
            start_seconds: self.trim_start_sec,
            end_seconds: end.or(self.trim_end_sec),
        })
    }

    pub fn build_download_request(
        &self,
        url: String,
        title_hint: Option<String>,
        channel_hint: Option<String>,
    ) -> DownloadRequest {
        let effective_gpu =
            crate::engine::ffmpeg::resolve_effective_encoder(self.gpu_encoder, self.detected_gpu);
        let ffmpeg_dir = if self.binary_status.ffmpeg_found {
            Some(self.binary_paths.bin_dir.clone())
        } else {
            None
        };
        let aria2c_path = if self.use_aria2c && self.binary_status.aria2c_found {
            Some(self.binary_paths.aria2c.clone())
        } else {
            None
        };
        let cookies_file = if self.cookies_path.is_file() {
            Some(self.cookies_path.clone())
        } else {
            None
        };

        // Basit Mod: arayüzde görünmeyen gelişmiş seçenekler (kırpma, SponsorBlock, kodek,
        // altyazı, canlı yayın, GPU yeniden kodlama, NFO/yorum arşivi) indirmeye uygulanmaz.
        let power = self.power_mode;

        let sponsorblock = if power
            && (self.sponsorblock.remove_sponsors || self.sponsorblock.mark_chapters)
        {
            self.sponsorblock.clone()
        } else {
            SponsorBlockConfig {
                remove_sponsors: false,
                mark_chapters: false,
                categories: Vec::new(),
            }
        };

        // Kırpma aralığı yalnızca analiz edilen videoya aittir; başka URL'lere uygulanmaz.
        let trim_applies = self.analyzed_media.as_ref().is_some_and(|m| m.url == url);

        let custom_format_id = if power
            && self
            .analyzed_media
            .as_ref()
            .is_some_and(|m| m.url == url)
        {
            self.selected_custom_format_id.clone()
        } else {
            None
        };

        DownloadRequest {
            url,
            title_hint,
            channel_hint,
            output_dir: self.output_dir.clone(),
            quality_preset: self.selected_preset,
            format_selector: String::new(),
            custom_format_id,
            codec_preference: if power {
                self.codec_preference
            } else {
                CodecPreference::Auto
            },
            write_subtitles: power && self.write_subtitles,
            embed_subtitles: power && self.embed_subtitles,
            subtitle_langs: self.subtitle_langs.clone(),
            filename_template: self.filename_template.clone(),
            use_aria2c: self.use_aria2c,
            aria2c_path,
            ffmpeg_dir,
            gpu_encoder: match self.gpu_encoder {
                _ if !power => GpuEncoder::Auto,
                GpuEncoder::Auto => GpuEncoder::Auto,
                _ => effective_gpu,
            },
            cookies_file,
            trim: if power && trim_applies { self.active_trim_range() } else { None },
            sponsorblock,
            embed_metadata: self.embed_metadata,
            embed_thumbnail: self.embed_thumbnail,
            po_token_args: self.po_token_config.extractor_args(),
            live_from_start: power && self.live_from_start,
            wait_for_video_secs: (power && self.wait_for_video_secs > 0)
                .then_some(self.wait_for_video_secs),
            download_live_chat: power && self.download_live_chat,
            rate_limit: Some(self.rate_limit.trim().to_string()).filter(|s| !s.is_empty()),
            proxy_url: Some(self.proxy_url.trim().to_string()).filter(|s| !s.is_empty()),
            retries: Some(self.max_retries),
            write_info_json: power && (self.generate_nfo || self.fetch_comments),
            write_comments: power && self.fetch_comments,
        }
    }

    /// Kuyruğa yeni indirme öğesi ekler, SQLite'a kaydeder ve kimliğini döndürür.
    pub fn enqueue_request(&mut self, request: DownloadRequest) -> u64 {
        let task_id = self.next_task_id;
        self.next_task_id += 1;
        let item = QueueItem::from_request(task_id, request);
        self.persist_queue_item(&item);
        self.queue.insert(0, item);
        task_id
    }

    /// Bekleyen bir görevi kuyruk listesinde öncelikli konuma taşır.
    pub fn promote_queue_item(&mut self, task_id: u64) -> bool {
        let Some(pos) = self.queue.iter().position(|i| i.id == task_id) else {
            return false;
        };
        let first_waiting = self
            .queue
            .iter()
            .position(|i| matches!(i.status, DownloadStatus::Queued | DownloadStatus::Paused))
            .unwrap_or(0);
        if pos > first_waiting {
            let item = self.queue.remove(pos);
            self.queue.insert(first_waiting, item);
            true
        } else {
            false
        }
    }

    /// Zamanlayıcı etkinse şu an indirme penceresinde olup olmadığımızı kontrol eder.
    pub fn schedule_allows_download_now(&self) -> bool {
        if !self.schedule_enabled {
            return true;
        }
        let now = current_local_hhmm();
        is_within_schedule_window(&now, &self.schedule_start_hhmm, &self.schedule_end_hhmm)
    }

    /// Zamanlama penceresi açıldığında bekleyen (takipsiz) `Queued` görevleri başlatır.
    pub fn dispatch_queued_if_scheduled(&mut self) -> usize {
        if !self.schedule_allows_download_now() {
            return 0;
        }
        let mut to_start = Vec::new();
        for item in &self.queue {
            if item.status == DownloadStatus::Queued && !self.queue_manager.is_tracked(item.id) {
                to_start.push((item.id, item.request.clone()));
            }
        }
        let started = to_start.len();
        for (task_id, req) in to_start {
            self.queue_manager.start_task(
                task_id,
                self.binary_paths.ytdlp.clone(),
                req,
                self.event_tx.clone(),
                &self.tokio_handle,
            );
        }
        started
    }

    /// Arka plandan gelen olayı uygular ve UI yeniden çiziminin gerekip gerekmediğini döner.
    pub fn apply_event(&mut self, event: AppEvent) -> bool {
        match event {
            AppEvent::Toast(toast) => {
                self.last_toast = Some(toast);
                self.last_toast_at = Some(std::time::Instant::now());
                true
            }
            AppEvent::BinaryStatusRefreshed(status) => {
                self.binary_status = status;
                true
            }
            AppEvent::BinaryDownloadProgress(note) => {
                self.binary_download_note = Some(note);
                true
            }
            AppEvent::BinaryDownloadFinished(result) => {
                self.is_downloading_binaries = false;
                self.binary_download_note = None;
                match result {
                    Ok(status) => {
                        let ready = status.ready_count();
                        self.binary_status = status;
                        self.push_toast(
                            ToastLevel::Success,
                            format!("Araçlar güncellendi ({ready}/3 hazır)"),
                            None,
                        );
                    }
                    Err(err) => {
                        self.push_toast(
                            ToastLevel::Error,
                            format!("Araç indirme hatası: {err}"),
                            None,
                        );
                    }
                }
                true
            }
            AppEvent::GpuDetected(enc) => {
                self.detected_gpu = Some(enc);
                true
            }
            AppEvent::MetadataLoaded(meta) => {
                self.is_analyzing = false;
                self.storyboard_frames.clear();
                self.storyboard_loading = meta.storyboard.is_some() && !meta.is_playlist;
                self.analyzed_thumbnail_path = None;
                self.selected_custom_format_id = None;
                if let Some(dur) = meta.duration_seconds
                    && dur > 0
                {
                    self.trim_duration_sec = dur;
                    self.trim_start_sec = 0;
                    self.trim_end_sec = Some(dur);
                }
                self.analyzed_media = Some(meta);
                true
            }
            AppEvent::MetadataFailed(err) => {
                self.is_analyzing = false;
                self.push_toast(ToastLevel::Error, err, None);
                true
            }
            AppEvent::ThumbnailReady { video_id, path } => {
                if self
                    .analyzed_media
                    .as_ref()
                    .is_some_and(|m| m.id == video_id)
                {
                    self.analyzed_thumbnail_path = Some(path);
                    return true;
                }
                false
            }
            AppEvent::AuthFinished(res) => {
                self.is_authenticating = false;
                match res {
                    Ok(status) => {
                        match &status {
                            AuthStatus::SignedIn { cookie_count } => {
                                self.push_toast(
                                    ToastLevel::Success,
                                    format!(
                                        "YouTube oturumu bağlandı ({cookie_count} çerez kaydedildi)"
                                    ),
                                    None,
                                );
                            }
                            AuthStatus::SignedOut => {
                                self.push_toast(
                                    ToastLevel::Info,
                                    "YouTube oturum penceresi çerez alınmadan kapatıldı.",
                                    None,
                                );
                            }
                            AuthStatus::Error(msg) => {
                                self.push_toast(ToastLevel::Error, msg.clone(), None);
                            }
                        }
                        self.auth_status = status;
                    }
                    Err(err) => {
                        self.auth_status = AuthStatus::Error(err.clone());
                        self.push_toast(
                            ToastLevel::Error,
                            format!("WebView2 giriş hatası: {err}"),
                            None,
                        );
                    }
                }
                true
            }
            AppEvent::DownloadProgress(update) => {
                if let Some(item) = self.queue.iter_mut().find(|i| i.id == update.task_id) {
                    item.apply_progress(&update);
                    return true;
                }
                false
            }
            AppEvent::DownloadFinished {
                task_id,
                status,
                output_file,
                error,
            } => {
                let mut completed_snapshot = None;
                let mut updated_snapshot = None;
                if let Some(item) = self.queue.iter_mut().find(|i| i.id == task_id) {
                    item.status = status;
                    item.speed_bytes_per_sec = None;
                    item.eta_seconds = None;
                    if status == DownloadStatus::Completed {
                        item.percent = 100.0;
                        item.stage_note = Some("Tamamlandı".to_string());
                        completed_snapshot = Some((
                            item.request.url.clone(),
                            item.title.clone(),
                            item.channel.clone(),
                            item.request.quality_preset.label().to_string(),
                            item.request.output_dir.clone(),
                        ));
                    } else if status == DownloadStatus::Paused {
                        item.stage_note = Some("Duraklatıldı".to_string());
                        updated_snapshot = Some(item.clone());
                    } else if status == DownloadStatus::Failed {
                        updated_snapshot = Some(item.clone());
                    } else if status == DownloadStatus::Cancelled {
                        item.stage_note = Some("İptal Edildi".to_string());
                    }
                    item.error_message = error.clone();
                }

                if let Some(item_to_save) = updated_snapshot {
                    self.persist_queue_item(&item_to_save);
                }

                match status {
                    DownloadStatus::Completed => {
                        self.remove_persisted_queue_item(task_id);
                        if let Some((url, title, channel, quality, out_dir)) = completed_snapshot {
                            let video_id = extract_video_id_from_url(&url)
                                .unwrap_or_else(|| format!("task-{task_id}"));
                            if let Some(db) = &self.db {
                                let _ = db.record_download(
                                    &video_id,
                                    &url,
                                    &title,
                                    &channel,
                                    &quality,
                                    &out_dir,
                                    output_file.as_deref(),
                                    "Tamamlandı",
                                );
                                if let Some(desc) = self
                                    .analyzed_media
                                    .as_ref()
                                    .filter(|m| m.url == url)
                                    .and_then(|m| m.description.as_deref())
                                {
                                    let _ = db.update_download_description(&video_id, desc);
                                }
                            }
                            self.reload_history();
                            self.push_toast(
                                ToastLevel::Success,
                                format!("İndirme tamamlandı: {title}"),
                                None,
                            );
                            if self.notifications_enabled {
                                self.pending_notifications
                                    .push(("İndirme tamamlandı".to_string(), title.clone()));
                            }

                            if let Some(media_path) = output_file.clone() {
                                let write_nfo = self.power_mode && self.generate_nfo;
                                let db_opt = self.db.clone();
                                let tx = self.event_tx.clone();
                                let vid_clone = video_id.clone();
                                let title_clone = title.clone();
                                let channel_clone = channel.clone();
                                self.tokio_handle.spawn_blocking(move || {
                                    let info_path = find_info_json_path(&media_path);
                                    if info_path.is_file()
                                        && let Some(desc) = extract_description_from_info_json(&info_path)
                                        && let Some(db) = db_opt
                                    {
                                        let _ = db.update_download_description(&vid_clone, &desc);
                                    }
                                    if write_nfo {
                                        let res = write_nfo_for_video(
                                            &media_path,
                                            &vid_clone,
                                            &title_clone,
                                            &channel_clone,
                                        )
                                        .map_err(|e| e.to_string());
                                        let _ = tx.send(AppEvent::NfoGenerated(res));
                                    }
                                });
                            }

                            if self.power_mode
                                && self.whisper_config.enabled
                                && let Some(media_path) = output_file
                            {
                                let cfg = self.whisper_config.clone();
                                let tx = self.event_tx.clone();
                                let ffmpeg = self.binary_paths.ffmpeg.clone();
                                let bin_dir = self.binary_paths.bin_dir.clone();
                                self.tokio_handle.spawn(async move {
                                    let res = generate_transcript(&media_path, &ffmpeg, &bin_dir, &cfg)
                                        .await
                                        .map_err(|e| e.to_string());
                                    let _ = tx.send(AppEvent::WhisperFinished(res));
                                });
                            }
                        }
                    }
                    DownloadStatus::Cancelled => {
                        self.remove_persisted_queue_item(task_id);
                    }
                    DownloadStatus::Failed => {
                        let msg = error.unwrap_or_else(|| "Bilinmeyen hata".to_string());
                        self.push_toast(ToastLevel::Error, format!("İndirme hatası: {msg}"), None);
                        if self.notifications_enabled {
                            self.pending_notifications
                            .push(("İndirme başarısız".to_string(), msg.clone()));
                        }
                    }
                    _ => {}
                }
                true
            }
            AppEvent::WhisperFinished(res) => {
                match res {
                    Ok(out_path) => {
                        self.push_toast(
                            ToastLevel::Success,
                            format!(
                                "Transkript hazır: {}",
                                out_path.file_name().unwrap_or_default().to_string_lossy()
                            ),
                            None,
                        );
                    }
                    Err(err) => {
                        self.push_toast(
                            ToastLevel::Warning,
                            format!("Whisper transkripti oluşturulamadı: {err}"),
                            None,
                        );
                    }
                }
                true
            }
            AppEvent::WatchlistScanFinished { result, manual } => {
                if manual {
                    self.is_scanning_watchlist = false;
                }
                match result {
                    Ok(batches) => {
                        let start_now = self.schedule_allows_download_now();
                        let mut queued_total = 0usize;
                        let mut failed_sources = Vec::new();
                        for batch in batches {
                            if let Some(err) = batch.error {
                                failed_sources.push(format!("{}: {err}", batch.source_name));
                                continue;
                            }
                            let count = batch.new_entries.len() as u32;
                            if let Some(db) = &self.db {
                                let _ = db.update_watchlist_checked(batch.watchlist_id, count);
                                let ids: Vec<String> =
                                    batch.new_entries.iter().map(|e| e.video_id.clone()).collect();
                                let _ = db.mark_videos_seen(&ids);
                            }
                            for entry in batch.new_entries {
                                let req = self.build_download_request(
                                    entry.url.clone(),
                                    Some(entry.title.clone()),
                                    entry.channel.clone().or_else(|| Some(batch.source_name.clone())),
                                );
                                let task_id = self.enqueue_request(req.clone());
                                // Zaman penceresi dışındaysa sırada bekler; pencere açılınca
                                // `dispatch_queued_if_scheduled` başlatır.
                                if start_now {
                                    self.queue_manager.start_task(
                                        task_id,
                                        self.binary_paths.ytdlp.clone(),
                                        req,
                                        self.event_tx.clone(),
                                        &self.tokio_handle,
                                    );
                                }
                                queued_total += 1;
                            }
                        }
                        self.reload_watchlist();
                        if queued_total > 0 {
                            self.push_toast(
                                ToastLevel::Success,
                                format!("İzleme listesinden {queued_total} yeni video kuyruğa eklendi"),
                                None,
                            );
                            self.notify(
                                "Yeni videolar",
                                format!("İzleme listesinden {queued_total} video kuyruğa alındı."),
                            );
                        } else if manual && failed_sources.is_empty() {
                            self.push_toast(ToastLevel::Info, "Yeni video yok.", None);
                        }
                        if manual && !failed_sources.is_empty() {
                            self.push_toast(
                                ToastLevel::Warning,
                                format!("Taranamayan kaynak: {}", failed_sources.join(" · ")),
                                None,
                            );
                        }
                    }
                    Err(err) => {
                        if manual {
                            self.push_toast(
                                ToastLevel::Error,
                                format!("İzleme listesi taranamadı: {err}"),
                                None,
                            );
                        }
                    }
                }
                true
            }
            AppEvent::WatchlistChanged => {
                self.reload_watchlist();
                true
            }
            AppEvent::StoryboardReady { video_id, result } => {
                if self.analyzed_media.as_ref().is_none_or(|m| m.id != video_id) {
                    return false;
                }
                self.storyboard_loading = false;
                match result {
                    Ok(frames) => self.storyboard_frames = frames,
                    Err(err) => warn!(%err, "Storyboard alınamadı"),
                }
                true
            }
            AppEvent::ToolProgress { tool, note } => {
                if self.installing_tool == Some(tool) {
                    self.tool_note = Some(note);
                    return true;
                }
                false
            }
            AppEvent::ToolInstalled { tool, result } => {
                self.installing_tool = None;
                self.tool_note = None;
                let name = match tool {
                    ToolKind::PotServer => "PO Token sunucusu",
                    ToolKind::Whisper => "Whisper",
                };
                match result {
                    Ok(()) => self.push_toast(ToastLevel::Success, format!("{name} kuruldu."), None),
                    Err(err) => self.push_toast(
                        ToastLevel::Error,
                        format!("{name} kurulamadı: {err}"),
                        None,
                    ),
                }
                true
            }
            AppEvent::ExternalEnqueue {
                url,
                title_hint,
                auto_start,
                source,
            } => {
                let req = self.build_download_request(url.clone(), title_hint, Some(source.clone()));
                let task_id = self.enqueue_request(req.clone());
                let start_now = auto_start && self.schedule_allows_download_now();
                if start_now {
                    self.queue_manager.start_task(
                        task_id,
                        self.binary_paths.ytdlp.clone(),
                        req,
                        self.event_tx.clone(),
                        &self.tokio_handle,
                    );
                    self.push_toast(
                        ToastLevel::Success,
                        format!("{source} üzerinden kuyruğa eklenip başlatıldı"),
                        Some(url),
                    );
                } else {
                    self.push_toast(
                        ToastLevel::Info,
                        format!("{source} üzerinden sıraya alındı"),
                        Some(url),
                    );
                }
                true
            }
            AppEvent::PotStatusUpdated(status) => {
                self.pot_status = Some(status);
                true
            }
            AppEvent::PotPluginInstalled(res) => {
                self.is_installing_pot_plugin = false;
                match res {
                    Ok(dir) => {
                        self.push_toast(
                            ToastLevel::Success,
                            format!("PO Token eklentisi kuruldu: {}", dir.display()),
                            None,
                        );
                    }
                    Err(err) => {
                        self.push_toast(
                            ToastLevel::Error,
                            format!("PO Token eklentisi kurulamadı: {err}"),
                            None,
                        );
                    }
                }
                true
            }
            AppEvent::NfoGenerated(res) => {
                match res {
                    Ok(path) => {
                        self.reload_history();
                        let _ = path;
                    }
                    Err(err) => {
                        self.push_toast(
                            ToastLevel::Warning,
                            format!("NFO yazılamadı: {err}"),
                            None,
                        );
                    }
                }
                true
            }
            AppEvent::TrayAction(cmd) => match cmd {
                TrayCommand::ShowWindow => false,
                TrayCommand::OpenQueue => {
                    self.active_route = NavRoute::Queue;
                    true
                }
                TrayCommand::Quit => false,
            },
        }
    }

    pub fn active_count(&self) -> usize {
        self.queue
            .iter()
            .filter(|i| {
                matches!(
                    i.status,
                    DownloadStatus::FetchingMetadata
                        | DownloadStatus::Downloading
                        | DownloadStatus::PostProcessing
                )
            })
            .count()
    }

    pub fn queued_count(&self) -> usize {
        self.queue
            .iter()
            .filter(|i| i.status == DownloadStatus::Queued)
            .count()
    }

    pub fn completed_count(&self) -> usize {
        self.queue
            .iter()
            .filter(|i| i.status == DownloadStatus::Completed)
            .count()
    }

    pub fn total_speed_bytes_per_sec(&self) -> u64 {
        self.queue
            .iter()
            .filter(|i| i.status == DownloadStatus::Downloading)
            .filter_map(|i| i.speed_bytes_per_sec)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::{AppEvent, AppState, NavRoute};
    use crate::db::sqlite::Database;
    use crate::engine::ffmpeg::GpuEncoder;
    use crate::engine::ytdlp::{DownloadStatus, MediaMetadata, ProgressUpdate, QualityPreset};
    use std::path::PathBuf;

    #[test]
    fn default_state_starts_in_dark_mode_on_download_route() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let db = Database::open_in_memory().expect("db");
        let state = AppState::with_database(rt.handle().clone(), Some(db));
        assert_eq!(state.active_route, NavRoute::Download);
        assert!(state.dark_mode);
        assert_eq!(state.queue.len(), 0);
        assert_eq!(state.selected_preset, QualityPreset::BestMp4);
    }

    #[test]
    fn persists_settings_and_restores_queue_across_restarts() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let db = Database::open_in_memory().expect("db");
        {
            let mut state = AppState::with_database(rt.handle().clone(), Some(db.clone()));
            state.gpu_encoder = GpuEncoder::Nvenc;
            state.max_concurrent = 5;
            state.persist_settings();

            let req = state.build_download_request(
                "https://youtube.com/watch?v=persist1".to_string(),
                Some("Kalıcı Video".to_string()),
                Some("Kanal".to_string()),
            );
            state.enqueue_request(req);
        }

        let restored = AppState::with_database(rt.handle().clone(), Some(db));
        assert_eq!(restored.gpu_encoder, GpuEncoder::Nvenc);
        assert_eq!(restored.max_concurrent, 5);
        assert_eq!(restored.queue.len(), 1);
        assert_eq!(restored.queue[0].status, DownloadStatus::Paused);
        assert_eq!(restored.next_task_id, 2);
    }

    #[test]
    fn applies_queue_progress_completion_and_records_sqlite_history() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let db = Database::open_in_memory().expect("db");
        let mut state = AppState::with_database(rt.handle().clone(), Some(db));
        state.notifications_enabled = false;
        let req = state.build_download_request(
            "https://youtube.com/watch?v=testVid99".to_string(),
            Some("Test Video".to_string()),
            Some("Test Kanal".to_string()),
        );
        let id = state.enqueue_request(req);
        assert_eq!(state.queued_count(), 1);

        state.apply_event(AppEvent::DownloadProgress(ProgressUpdate {
            task_id: id,
            status: DownloadStatus::Downloading,
            percent: Some(55.0),
            speed_bytes_per_sec: Some(1_048_576),
            eta_seconds: Some(12),
            downloaded_bytes: Some(5_000_000),
            total_bytes: Some(9_000_000),
            stage_note: None,
        }));
        assert_eq!(state.active_count(), 1);
        assert_eq!(state.total_speed_bytes_per_sec(), 1_048_576);

        state.apply_event(AppEvent::DownloadFinished {
            task_id: id,
            status: DownloadStatus::Completed,
            output_file: Some(PathBuf::from("downloads/Test Kanal/Test Video.mp4")),
            error: None,
        });
        assert_eq!(state.completed_count(), 1);
        assert_eq!(state.active_count(), 0);
        assert_eq!(state.queue[0].percent, 100.0);
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.history[0].video_id, "testVid99");
        assert_eq!(
            state.history[0].file_path.as_deref(),
            Some("downloads/Test Kanal/Test Video.mp4")
        );
    }

    #[test]
    fn attaches_po_token_trim_and_sponsorblock_when_enabled() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let db = Database::open_in_memory().expect("db");
        let mut state = AppState::with_database(rt.handle().clone(), Some(db));
        state.power_mode = true;
        state.po_token_config.enabled = true;
        state.trim_enabled = true;
        state.trim_start_sec = 20;
        state.trim_end_sec = Some(80);
        state.trim_duration_sec = 200;
        state.sponsorblock.remove_sponsors = true;
        // Kırpma yalnızca analiz edilen videoya uygulanır.
        state.analyzed_media = Some(MediaMetadata {
            id: "123".to_string(),
            url: "https://youtube.com/watch?v=123".to_string(),
            title: "Test".to_string(),
            channel: None,
            duration_seconds: Some(200),
            thumbnail_url: None,
            is_playlist: false,
            entry_count: None,
            formats: Vec::new(),
            description: None,
            subtitle_langs: Vec::new(),
            storyboard: None,
        });

        let other = state.build_download_request(
            "https://youtube.com/watch?v=other".to_string(),
            None,
            None,
        );
        assert!(other.trim.is_none(), "kırpma başka videoya sızmamalı");

        let req = state.build_download_request(
            "https://youtube.com/watch?v=123".to_string(),
            None,
            None,
        );
        assert_eq!(
            req.po_token_args,
            vec![
                "--extractor-args".to_string(),
                "youtubepot-bgutilhttp:base_url=http://127.0.0.1:4416".to_string(),
            ]
        );
        assert_eq!(
            req.trim.expect("trim").to_ytdlp_section(),
            "*20-80"
        );
        assert!(req.sponsorblock.remove_sponsors);
        assert!(!req.sponsorblock.categories.is_empty());
    }

    #[test]
    fn simple_mode_ignores_hidden_power_user_options() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let db = Database::open_in_memory().expect("db");
        let mut state = AppState::with_database(rt.handle().clone(), Some(db));
        assert!(!state.power_mode);
        state.trim_enabled = true;
        state.sponsorblock.remove_sponsors = true;
        state.write_subtitles = true;
        state.gpu_encoder = GpuEncoder::Nvenc;
        state.selected_preset = QualityPreset::Hd720p;

        let req = state.build_download_request(
            "https://youtube.com/watch?v=simple1".to_string(),
            None,
            None,
        );
        assert_eq!(req.quality_preset, QualityPreset::Hd720p);
        assert!(req.trim.is_none());
        assert!(!req.sponsorblock.remove_sponsors);
        assert!(!req.write_subtitles);
        assert_eq!(req.gpu_encoder, GpuEncoder::Auto);
    }

    #[test]
    fn promotes_queued_item_and_handles_external_enqueue() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let db = Database::open_in_memory().expect("db");
        let mut state = AppState::with_database(rt.handle().clone(), Some(db));
        state.notifications_enabled = false;
        state.power_mode = true;
        state.codec_preference = crate::engine::ytdlp::CodecPreference::Vp9;
        state.rate_limit = "3M".to_string();
        state.generate_nfo = true;

        let req1 = state.build_download_request(
            "https://youtube.com/watch?v=first1".to_string(),
            Some("İlk".to_string()),
            None,
        );
        assert_eq!(req1.rate_limit.as_deref(), Some("3M"));
        assert!(req1.write_info_json);
        let id1 = state.enqueue_request(req1);

        state.apply_event(AppEvent::ExternalEnqueue {
            url: "https://youtube.com/watch?v=second2".to_string(),
            title_hint: Some("İkinci".to_string()),
            auto_start: false,
            source: "Tarayıcı".to_string(),
        });
        assert_eq!(state.queue.len(), 2);
        // `enqueue_request` en başa eklediği için ilk eleman second2 (id=2), ikinci eleman id1.
        assert_eq!(state.queue[1].id, id1);
        assert!(state.promote_queue_item(id1));
        assert_eq!(state.queue[0].id, id1);
    }
}
