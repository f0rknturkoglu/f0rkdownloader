use crate::auth::webview_login::{
    AuthStatus, ExploreEnqueueRequest, clear_cookies_file, launch_youtube_explore,
    launch_youtube_login,
};
use crate::db::sqlite::Database;
use crate::engine::ffmpeg::{GpuEncoder, detect_gpu_encoder};
use crate::engine::potoken::{
    ManagedPotServer, check_pot_server_health, download_and_install_pot_plugin,
    port_from_base_url, pot_server_path, ytdlp_plugins_dir,
};
use crate::engine::updater::{ReleaseChannel, download_missing_binaries, self_update_ytdlp};
use crate::engine::whisper::TranscriptFormat;
use crate::engine::ytdlp::{
    CodecPreference, DEFAULT_FILENAME_TEMPLATE, QualityPreset, download_thumbnail_to_cache,
    fetch_metadata, fetch_playlist_entries, is_youtube_url, parse_batch_urls,
};
use crate::state::{AppEvent, AppState, NavRoute, ToastLevel, ToolKind, WatchlistScanResult};
use crate::system::ipc::{IpcServerHandle, generate_ipc_token, start_ipc_server};
use crate::system::{TrayCommand, TrayController, open_in_explorer};
use crate::ui::{
    download_view, history_view, queue_view, settings_view, status_pill, watchlist_view,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::sidebar::{
    Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu,
    SidebarMenuItem,
};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, Theme, ThemeMode, TitleBar,
    VirtualListScrollHandle,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, ExternalPaths, InteractiveElement as _,
    IntoElement, ParentElement as _, PathPromptOptions, Render, Styled as _, Subscription,
    SystemNotification, Window, div, px,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct AppShell {
    pub state: AppState,
    pub url_input: Entity<InputState>,
    pub watchlist_url_input: Entity<InputState>,
    pub history_search_input: Entity<InputState>,
    pub subtitle_langs_input: Entity<InputState>,
    pub filename_template_input: Entity<InputState>,
    pub rate_limit_input: Entity<InputState>,
    pub proxy_url_input: Entity<InputState>,
    pub schedule_start_input: Entity<InputState>,
    pub schedule_end_input: Entity<InputState>,
    pub po_token_url_input: Entity<InputState>,
    pub trim_slider: Entity<SliderState>,
    pub queue_scroll_handle: VirtualListScrollHandle,
    _tray: Option<TrayController>,
    /// Ana pencerenin Win32 tanıtıcısı (tepsiye gizleme / geri getirme).
    hwnd: Option<isize>,
    /// Uygulamanın başlattığı yerel PO Token sunucusu.
    pub pot_server: Option<ManagedPotServer>,
    notification_seq: u64,
    tray_hint_shown: bool,
    _ipc_handle: Arc<Mutex<Option<IpcServerHandle>>>,
    _trim_sub: Subscription,
    _subscriptions: Vec<Subscription>,
}

impl AppShell {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        tokio_handle: tokio::runtime::Handle,
    ) -> Self {
        let mut state = AppState::new(tokio_handle);

        let url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("YouTube bağlantısını yapıştırın")
        });
        let watchlist_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Kanal veya oynatma listesi bağlantısı")
        });
        let history_search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Geçmişte ara...")
        });
        let initial_sub_langs = state.subtitle_langs.clone();
        let subtitle_langs_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_sub_langs)
                .placeholder("tr,en")
        });
        let initial_tpl = state.filename_template.clone();
        let filename_template_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_tpl)
                .placeholder(DEFAULT_FILENAME_TEMPLATE)
        });
        let initial_rate = state.rate_limit.clone();
        let rate_limit_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_rate)
                .placeholder("Sınırsız (örn. 5M)")
        });
        let initial_proxy = state.proxy_url.clone();
        let proxy_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_proxy)
                .placeholder("Yok (örn. socks5://127.0.0.1:9050)")
        });
        let initial_sched_start = state.schedule_start_hhmm.clone();
        let schedule_start_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_sched_start)
                .placeholder("23:00")
        });
        let initial_sched_end = state.schedule_end_hhmm.clone();
        let schedule_end_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_sched_end)
                .placeholder("07:00")
        });
        let initial_pot_url = state.po_token_config.base_url.clone();
        let po_token_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_pot_url)
                .placeholder("http://127.0.0.1:4416")
        });
        let trim_slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(300.0)
                .step(1.0)
                .default_value(SliderValue::Range(0.0, 300.0))
        });

        let enter_sub = cx.subscribe(&url_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                if this.state.power_mode {
                    this.analyze_current_url(cx);
                } else {
                    this.quick_download_current_url(cx);
                }
            }
        });
        let watchlist_enter_sub =
            cx.subscribe(&watchlist_url_input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_watchlist_from_input(cx);
                }
            });
        let history_search_sub =
            cx.subscribe(&history_search_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.state.history_query = input.read(cx).value().to_string();
                    this.state.reload_history();
                    cx.notify();
                }
            });
        let sub_langs_sub =
            cx.subscribe(&subtitle_langs_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change | InputEvent::Blur) {
                    this.state.subtitle_langs = input.read(cx).value().to_string();
                    this.state.persist_settings();
                }
            });
        let tpl_sub =
            cx.subscribe(&filename_template_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change | InputEvent::Blur) {
                    this.state.filename_template = input.read(cx).value().to_string();
                    this.state.persist_settings();
                }
            });
        let rate_sub = cx.subscribe(&rate_limit_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change | InputEvent::Blur) {
                this.state.rate_limit = input.read(cx).value().trim().to_string();
                this.state.persist_settings();
            }
        });
        let proxy_sub = cx.subscribe(&proxy_url_input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change | InputEvent::Blur) {
                this.state.proxy_url = input.read(cx).value().trim().to_string();
                this.state.persist_settings();
            }
        });
        let sched_start_sub =
            cx.subscribe(&schedule_start_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change | InputEvent::Blur) {
                    this.state.schedule_start_hhmm = input.read(cx).value().trim().to_string();
                    this.state.persist_settings();
                }
            });
        let sched_end_sub =
            cx.subscribe(&schedule_end_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change | InputEvent::Blur) {
                    this.state.schedule_end_hhmm = input.read(cx).value().trim().to_string();
                    this.state.persist_settings();
                }
            });
        let pot_url_sub =
            cx.subscribe(&po_token_url_input, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change | InputEvent::Blur) {
                    this.state.po_token_config.base_url =
                        input.read(cx).value().trim().to_string();
                    this.state.persist_settings();
                }
            });
        let trim_sub = subscribe_trim_slider(&trim_slider, cx);
        if !state.dark_mode {
            Theme::change(ThemeMode::Light, None, cx);
        }

        let tray = TrayController::start(state.event_tx.clone());
        let ipc_handle = Arc::new(Mutex::new(None));
        let hwnd = crate::system::win::window_hwnd(window);

        // X: tepsi varsa ve ayar açıksa pencereyi gizle; uygulama arka planda çalışmaya devam eder.
        let weak_for_close = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_window, cx| {
            weak_for_close
                .update(cx, |shell, cx| shell.on_close_requested(cx))
                .unwrap_or(true)
        });

        if state.ipc_enabled {
            spawn_ipc_listener(&state, Arc::clone(&ipc_handle));
        }

        // Tokio -> GPUI olay pompasını UI thread'ini kilitlemeden başlat
        if let Some(mut rx) = state.event_rx.take() {
            cx.spawn(async move |this, cx| {
                while let Some(event) = rx.recv().await {
                    let updated = this.update(cx, |shell, cx| {
                        shell.handle_background_event(event, cx);
                    });
                    if updated.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        // Pano (Clipboard) izleyici ve akıllı indirme zamanlayıcısı (1.2 sn aralık)
        let weak_for_clip = cx.entity().downgrade();
        window
            .spawn(cx, async move |cx| {
                let mut schedule_ticks = 0u32;
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(1200))
                        .await;
                    schedule_ticks = schedule_ticks.wrapping_add(1);
                    let run_schedule = schedule_ticks % 50 == 0;

                    let alive = cx.update(|window, app| {
                        let clip_text = app.read_from_clipboard().and_then(|item| item.text());
                        weak_for_clip
                            .update(app, |shell, cx| {
                                let mut changed = false;
                                if shell.state.clipboard_watch_enabled
                                    && let Some(raw) = clip_text.as_deref()
                                {
                                    let trimmed = raw.trim();
                                    if is_youtube_url(trimmed)
                                        && shell.state.last_clipboard_url.as_deref() != Some(trimmed)
                                    {
                                        shell.state.last_clipboard_url = Some(trimmed.to_string());
                                        let url_owned = trimmed.to_string();
                                        shell.url_input.update(cx, |inp, cx| {
                                            inp.set_value(url_owned.clone(), window, cx);
                                        });
                                        if shell.state.smart_mode_enabled {
                                            let _ = shell.state.event_tx.send(
                                                AppEvent::ExternalEnqueue {
                                                    url: url_owned,
                                                    title_hint: None,
                                                    auto_start: true,
                                                    source: "Pano (Akıllı Mod)".to_string(),
                                                },
                                            );
                                        } else {
                                            shell.state.push_toast(
                                                ToastLevel::Info,
                                                "Panodaki bağlantı yapıştırıldı.",
                                                Some(url_owned),
                                            );
                                            changed = true;
                                        }
                                    }
                                }
                                if run_schedule && shell.state.dispatch_queued_if_scheduled() > 0 {
                                    changed = true;
                                }
                                if shell.state.expire_toast() {
                                    changed = true;
                                }
                                if let Some(server) = shell.pot_server.as_mut()
                                    && !server.is_running()
                                {
                                    shell.pot_server = None;
                                    shell.state.push_toast(
                                        ToastLevel::Warning,
                                        "PO Token sunucusu durdu.",
                                        None,
                                    );
                                    changed = true;
                                }
                                if changed {
                                    cx.notify();
                                }
                            })
                            .is_ok()
                    });
                    if matches!(alive, Ok(false) | Err(_)) {
                        break;
                    }
                }
            })
            .detach();

        // Açılışta arka planda GPU algılama, PO Token sağlık ve sessiz yt-dlp -U kontrolü
        if state.binary_status.ffmpeg_found {
            let ffmpeg_path = state.binary_paths.ffmpeg.clone();
            let tx = state.event_tx.clone();
            state.tokio_handle.spawn(async move {
                let detected = detect_gpu_encoder(&ffmpeg_path).await;
                let _ = tx.send(AppEvent::GpuDetected(detected));
            });
        }
        if state.binary_status.yt_dlp_found {
            let paths = state.binary_paths.clone();
            let channel = state.release_channel;
            state.tokio_handle.spawn(async move {
                let _ = self_update_ytdlp(&paths, channel).await;
            });
        }
        {
            let base_url = state.po_token_config.base_url.clone();
            let tx = state.event_tx.clone();
            state.tokio_handle.spawn(async move {
                let status = check_pot_server_health(&base_url).await;
                let _ = tx.send(AppEvent::PotStatusUpdated(status));
            });
        }

        // İzleme listesi zamanlayıcısı: dakikada bir, aralığı dolan kaynakları tarar.
        if let Some(db) = state.db.clone() {
            let ytdlp_path = state.binary_paths.ytdlp.clone();
            let cookies_path = state.cookies_path.clone();
            let tx = state.event_tx.clone();
            state.tokio_handle.spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(60));
                ticker.tick().await;
                loop {
                    ticker.tick().await;
                    if !ytdlp_path.is_file() {
                        continue;
                    }
                    let res = scan_watchlist_entries(
                        db.clone(),
                        ytdlp_path.clone(),
                        cookies_path.clone(),
                        true,
                    )
                    .await
                    .map_err(|e| e.to_string());
                    if let Ok(ref batches) = res
                        && batches.is_empty()
                    {
                        continue;
                    }
                    let _ = tx.send(AppEvent::WatchlistScanFinished {
                        result: res,
                        manual: false,
                    });
                }
            });
        }

        let mut shell = Self {
            state,
            url_input,
            watchlist_url_input,
            history_search_input,
            subtitle_langs_input,
            filename_template_input,
            rate_limit_input,
            proxy_url_input,
            schedule_start_input,
            schedule_end_input,
            po_token_url_input,
            trim_slider,
            queue_scroll_handle: VirtualListScrollHandle::new(),
            _tray: tray,
            hwnd,
            pot_server: None,
            notification_seq: 0,
            tray_hint_shown: false,
            _ipc_handle: ipc_handle,
            _trim_sub: trim_sub,
            _subscriptions: vec![
                enter_sub,
                watchlist_enter_sub,
                history_search_sub,
                sub_langs_sub,
                tpl_sub,
                rate_sub,
                proxy_sub,
                sched_start_sub,
                sched_end_sub,
                pot_url_sub,
            ],
        };

        // PO Token etkin ve yerel sunucu kuruluysa açılışta başlat.
        if shell.state.po_token_config.enabled
            && shell.state.pot_server_autostart
            && pot_server_path(&shell.state.binary_paths.bin_dir).is_file()
        {
            shell.start_pot_server_inner();
        }
        // İlk açılış (ör. release'ten kurulum): yt-dlp yoksa eksik araçları kendiliğinden indir.
        if !shell.state.binary_status.yt_dlp_found {
            shell.download_missing_binaries(cx);
        }
        shell
    }

    /// Pencere kapatma isteği: `true` dönerse pencere (ve uygulama) kapanır.
    fn on_close_requested(&mut self, cx: &mut Context<Self>) -> bool {
        let (Some(hwnd), true, true) = (self.hwnd, self._tray.is_some(), self.state.close_to_tray)
        else {
            self.pot_server = None;
            return true;
        };
        crate::system::win::hide_window(hwnd);
        if !self.tray_hint_shown {
            self.tray_hint_shown = true;
            self.state.notify(
                "ForkDownloader arka planda çalışıyor",
                "Tepsi simgesinden geri açabilir veya çıkabilirsiniz.",
            );
            self.flush_notifications(cx);
        }
        false
    }

    fn show_main_window(&mut self) {
        if let Some(hwnd) = self.hwnd {
            crate::system::win::show_window(hwnd);
        }
    }

    /// Sıradaki sistem bildirimlerini ana iş parçacığında gösterir.
    fn flush_notifications(&mut self, cx: &mut Context<Self>) {
        for (title, body) in std::mem::take(&mut self.state.pending_notifications) {
            self.notification_seq += 1;
            cx.show_system_notification(SystemNotification {
                tag: format!("forkdl-{}", self.notification_seq).into(),
                title: title.into(),
                body: body.into(),
                actions: Vec::new(),
            });
        }
    }

    pub fn quit_app(&mut self, cx: &mut Context<Self>) {
        // Sunucu ve indirmeler job object sayesinde de sonlanır; yine de düzgünce durdur.
        self.pot_server = None;
        cx.quit();
    }

    fn handle_background_event(&mut self, event: AppEvent, cx: &mut Context<Self>) {
        if let AppEvent::TrayAction(cmd) = &event {
            match cmd {
                TrayCommand::ShowWindow | TrayCommand::OpenQueue => self.show_main_window(),
                TrayCommand::Quit => {
                    self.quit_app(cx);
                    return;
                }
            }
        }

        // Analiz edilen videonun storyboard karelerini arka planda hazırla (Gelişmiş Mod).
        if let AppEvent::MetadataLoaded(meta) = &event
            && !meta.is_playlist
            && let Some(sb) = meta.storyboard.clone()
        {
            let video_id = meta.id.clone();
            let cache_dir = self.state.thumbnail_cache_dir.clone();
            let tx = self.state.event_tx.clone();
            self.state.tokio_handle.spawn(async move {
                let result = crate::engine::storyboard::build_frames(&sb, &video_id, &cache_dir)
                    .await
                    .map_err(|e| e.to_string());
                let _ = tx.send(AppEvent::StoryboardReady { video_id, result });
            });
        }

        if let AppEvent::MetadataLoaded(meta) = &event
            && let Some(thumb_url) = meta.thumbnail_url.clone()
        {
            let video_id = meta.id.clone();
            let cache_dir = self.state.thumbnail_cache_dir.clone();
            let tx = self.state.event_tx.clone();
            self.state.tokio_handle.spawn(async move {
                if let Ok(path) =
                    download_thumbnail_to_cache(&thumb_url, &video_id, &cache_dir).await
                {
                    let _ = tx.send(AppEvent::ThumbnailReady { video_id, path });
                }
            });
        }

        let new_duration = match &event {
            AppEvent::MetadataLoaded(meta) => meta.duration_seconds.filter(|d| *d > 0),
            _ => None,
        };

        if let Some(dur) = new_duration {
            let max_f = dur as f32;
            let slider = cx.new(|_| {
                SliderState::new()
                    .min(0.0)
                    .max(max_f)
                    .step(1.0)
                    .default_value(SliderValue::Range(0.0, max_f))
            });
            self._trim_sub = subscribe_trim_slider(&slider, cx);
            self.trim_slider = slider;
        }

        if self.state.apply_event(event) {
            cx.notify();
        }
        if !self.state.pending_notifications.is_empty() {
            self.flush_notifications(cx);
        }
    }

    pub fn set_route(&mut self, route: NavRoute, cx: &mut Context<Self>) {
        if self.state.active_route != route {
            self.state.active_route = route;
            self.state.last_toast = None;
            if route == NavRoute::History {
                self.state.reload_history();
            } else if route == NavRoute::Watchlist {
                self.state.reload_watchlist();
            }
            cx.notify();
        }
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.state.sidebar_collapsed = !self.state.sidebar_collapsed;
        cx.notify();
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = !self.state.dark_mode;
        self.set_dark_mode(dark, window, cx);
    }

    pub fn set_dark_mode(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.state.dark_mode = dark;
        let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
        Theme::change(mode, Some(window), cx);
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_power_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.state.power_mode == enabled {
            return;
        }
        self.state.power_mode = enabled;
        if !enabled && self.state.active_route == NavRoute::Watchlist {
            self.state.active_route = NavRoute::Download;
        }
        self.state.persist_settings();
        cx.notify();
    }

    pub fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        self.state.dismiss_toast();
        cx.notify();
    }

    pub fn refresh_binaries(&mut self, cx: &mut Context<Self>) {
        self.state.refresh_binaries();
        let ready = self.state.binary_status.ready_count();
        self.state.push_toast(
            ToastLevel::Info,
            format!("{ready}/3 araç hazır"),
            None,
        );
        if self.state.binary_status.ffmpeg_found {
            let ffmpeg_path = self.state.binary_paths.ffmpeg.clone();
            let tx = self.state.event_tx.clone();
            self.state.tokio_handle.spawn(async move {
                let detected = detect_gpu_encoder(&ffmpeg_path).await;
                let _ = tx.send(AppEvent::GpuDetected(detected));
            });
        }
        cx.notify();
    }

    pub fn download_missing_binaries(&mut self, cx: &mut Context<Self>) {
        if self.state.is_downloading_binaries {
            return;
        }
        self.state.is_downloading_binaries = true;
        cx.notify();

        let paths = self.state.binary_paths.clone();
        let channel = self.state.release_channel;
        let tx = self.state.event_tx.clone();
        self.state.tokio_handle.spawn(async move {
            let progress_tx = tx.clone();
            let res = download_missing_binaries(&paths, channel, move |note| {
                let _ = progress_tx.send(AppEvent::BinaryDownloadProgress(note));
            })
            .await
            .map_err(|err| err.to_string());

            let _ = tx.send(AppEvent::BinaryDownloadFinished(res));
        });
    }

    pub fn analyze_current_url(&mut self, cx: &mut Context<Self>) {
        let url = self.url_input.read(cx).value().trim().to_string();
        if url.is_empty() {
            self.state.push_toast(
                ToastLevel::Warning,
                "Önce bir bağlantı girin.",
                None,
            );
            cx.notify();
            return;
        }
        if !self.state.binary_status.yt_dlp_found {
            self.state.push_toast(
                ToastLevel::Error,
                "yt-dlp.exe bulunamadı. Ayarlar'dan tek tıkla indirebilirsiniz.",
                None,
            );
            cx.notify();
            return;
        }

        self.state.is_analyzing = true;
        self.state.analyzed_media = None;
        cx.notify();

        let ytdlp_path = self.state.binary_paths.ytdlp.clone();
        let cookies = self
            .state
            .cookies_path
            .is_file()
            .then(|| self.state.cookies_path.clone());
        let tx = self.state.event_tx.clone();

        self.state.tokio_handle.spawn(async move {
            match fetch_metadata(&ytdlp_path, &url, cookies.as_deref()).await {
                Ok(meta) => {
                    let _ = tx.send(AppEvent::MetadataLoaded(meta));
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::MetadataFailed(err.to_string()));
                }
            }
        });
    }

    pub fn start_download_from_analyzed(&mut self, cx: &mut Context<Self>) {
        let Some(meta) = self.state.analyzed_media.clone() else {
            self.quick_download_current_url(cx);
            return;
        };

        let request =
            self.state
                .build_download_request(meta.url, Some(meta.title), meta.channel);
        self.enqueue_and_start(request, cx);
    }

    pub fn quick_download_current_url(&mut self, cx: &mut Context<Self>) {
        let raw = self.url_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.state.push_toast(
                ToastLevel::Warning,
                "Önce bir bağlantı girin.",
                None,
            );
            cx.notify();
            return;
        }

        let batch_urls = parse_batch_urls(&raw);
        if batch_urls.len() > 1 {
            self.enqueue_batch_urls(batch_urls, "Toplu Giriş", cx);
            return;
        }

        let url = batch_urls.into_iter().next().unwrap_or(raw);
        let title_hint = self
            .state
            .analyzed_media
            .as_ref()
            .filter(|m| m.url == url)
            .map(|m| m.title.clone());
        let channel_hint = self
            .state
            .analyzed_media
            .as_ref()
            .filter(|m| m.url == url)
            .and_then(|m| m.channel.clone());

        let request = self
            .state
            .build_download_request(url, title_hint, channel_hint);
        self.enqueue_and_start(request, cx);
    }

    pub fn redownload_history_item(&mut self, url: String, title: String, channel: String, cx: &mut Context<Self>) {
        let request = self
            .state
            .build_download_request(url, Some(title), Some(channel));
        self.enqueue_and_start(request, cx);
    }

    fn enqueue_batch_urls(&mut self, urls: Vec<String>, source_label: &str, cx: &mut Context<Self>) {
        if urls.is_empty() {
            self.state.push_toast(
                ToastLevel::Warning,
                "Geçerli medya URL'si bulunamadı.",
                None,
            );
            cx.notify();
            return;
        }
        let start_now = self.state.schedule_allows_download_now();
        let count = urls.len();
        for url in urls {
            let req = self
                .state
                .build_download_request(url, None, Some(source_label.to_string()));
            let task_id = self.state.enqueue_request(req.clone());
            if start_now {
                self.state.queue_manager.start_task(
                    task_id,
                    self.state.binary_paths.ytdlp.clone(),
                    req,
                    self.state.event_tx.clone(),
                    &self.state.tokio_handle,
                );
            }
        }
        self.state.active_route = NavRoute::Queue;
        let msg = if start_now {
            format!("{source_label}: {count} URL kuyruğa eklendi ve başlatıldı.")
        } else {
            format!("{source_label}: {count} URL gece zamanlayıcısı için sıraya alındı.")
        };
        self.state.push_toast(ToastLevel::Success, msg, None);
        cx.notify();
    }

    fn enqueue_and_start(
        &mut self,
        request: crate::engine::ytdlp::DownloadRequest,
        cx: &mut Context<Self>,
    ) {
        if !self.state.binary_status.yt_dlp_found {
            self.state.push_toast(
                ToastLevel::Error,
                "yt-dlp.exe bulunamadı. Ayarlar'dan tek tıkla indirebilirsiniz.",
                None,
            );
            cx.notify();
            return;
        }

        let task_id = self.state.enqueue_request(request.clone());
        let start_now = self.state.schedule_allows_download_now();
        if start_now {
            self.state.queue_manager.start_task(
                task_id,
                self.state.binary_paths.ytdlp.clone(),
                request,
                self.state.event_tx.clone(),
                &self.state.tokio_handle,
            );
        } else {
            self.state.push_toast(
                ToastLevel::Info,
                "İndirme zamanlama penceresi dışında olduğu için sıraya alındı.",
                None,
            );
        }
        self.state.active_route = NavRoute::Queue;
        cx.notify();
    }

    pub fn promote_task(&mut self, task_id: u64, cx: &mut Context<Self>) {
        if self.state.promote_queue_item(task_id) {
            cx.notify();
        }
    }

    pub fn pause_task(&mut self, task_id: u64, cx: &mut Context<Self>) {
        if self.state.queue_manager.is_tracked(task_id) {
            self.state.queue_manager.pause_task(task_id);
        } else if let Some(item) = self.state.queue.iter_mut().find(|i| i.id == task_id) {
            // Zamanlayıcı nedeniyle hiç başlatılmamış görev: motorda karşılığı yok.
            item.status = crate::engine::ytdlp::DownloadStatus::Paused;
            item.stage_note = Some("Duraklatıldı".to_string());
            let snapshot = item.clone();
            self.state.persist_queue_item(&snapshot);
        }
        cx.notify();
    }

    pub fn resume_task(&mut self, task_id: u64, cx: &mut Context<Self>) {
        if self.state.queue_manager.is_tracked(task_id) {
            return;
        }
        let Some(item) = self.state.queue.iter_mut().find(|i| i.id == task_id) else {
            return;
        };
        item.status = crate::engine::ytdlp::DownloadStatus::Queued;
        item.error_message = None;
        item.stage_note = None;
        let request = item.request.clone();

        self.state.queue_manager.start_task(
            task_id,
            self.state.binary_paths.ytdlp.clone(),
            request,
            self.state.event_tx.clone(),
            &self.state.tokio_handle,
        );
        cx.notify();
    }

    pub fn cancel_task(&mut self, task_id: u64, cx: &mut Context<Self>) {
        let tracked = self.state.queue_manager.is_tracked(task_id);
        self.state.queue_manager.cancel_task(task_id);
        self.state.remove_persisted_queue_item(task_id);
        // Duraklatılmış / geri yüklenmiş görevlerin çalışan süreci yok; durumu doğrudan güncelle.
        if !tracked
            && let Some(item) = self.state.queue.iter_mut().find(|i| i.id == task_id)
            && !item.status.is_terminal()
        {
            item.status = crate::engine::ytdlp::DownloadStatus::Cancelled;
            item.stage_note = Some("İptal Edildi".to_string());
        }
        cx.notify();
    }

    pub fn clear_finished_tasks(&mut self, cx: &mut Context<Self>) {
        let removed_ids: Vec<u64> = self
            .state
            .queue
            .iter()
            .filter(|i| i.status.is_terminal())
            .map(|i| i.id)
            .collect();
        for id in removed_ids {
            self.state.remove_persisted_queue_item(id);
        }
        self.state.queue.retain(|item| !item.status.is_terminal());
        cx.notify();
    }

    pub fn set_quality_preset(&mut self, preset: QualityPreset, cx: &mut Context<Self>) {
        self.state.selected_preset = preset;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_use_aria2c(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.use_aria2c = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_embed_metadata(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.embed_metadata = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_embed_thumbnail(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.embed_thumbnail = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_trim_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.trim_enabled = enabled;
        cx.notify();
    }

    pub fn toggle_sponsorblock_remove(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.sponsorblock.remove_sponsors = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn toggle_sponsorblock_mark(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.sponsorblock.mark_chapters = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn toggle_sponsorblock_category(&mut self, category: &'static str, cx: &mut Context<Self>) {
        let cats = &mut self.state.sponsorblock.categories;
        if let Some(pos) = cats.iter().position(|c| c == category) {
            cats.remove(pos);
        } else {
            cats.push(category.to_string());
        }
        self.state.persist_settings();
        cx.notify();
    }

    pub fn add_watchlist_from_input(&mut self, cx: &mut Context<Self>) {
        let url = self.watchlist_url_input.read(cx).value().trim().to_string();
        if url.is_empty() {
            self.state.push_toast(
                ToastLevel::Warning,
                "Lütfen takip edilecek kanal veya oynatma listesi URL'si girin.",
                None,
            );
            cx.notify();
            return;
        }
        let Some(db) = self.state.db.clone() else {
            self.state.push_toast(
                ToastLevel::Error,
                "SQLite veritabanı kullanılamıyor.",
                None,
            );
            cx.notify();
            return;
        };

        let display_name = derive_watchlist_name(&url);
        if let Err(err) = db.add_watchlist_entry(&url, &display_name, 60) {
            self.state.push_toast(
                ToastLevel::Error,
                format!("İzleme listesine eklenemedi: {err}"),
                None,
            );
            cx.notify();
            return;
        }
        self.state.reload_watchlist();
        let entry_id = self
            .state
            .watchlist
            .iter()
            .find(|w| w.url == url)
            .map(|w| w.id);

        // Varsayılan: kanaldaki mevcut videolar "görüldü" sayılır, yalnızca bundan sonra
        // yüklenenler indirilir. Seçenek açıksa ilk tarama mevcut videoları da kuyruğa alır.
        if let Some(id) = entry_id
            && !self.state.watchlist_include_existing
            && self.state.binary_status.yt_dlp_found
        {
            let db = db.clone();
            let ytdlp = self.state.binary_paths.ytdlp.clone();
            let cookies = self
                .state
                .cookies_path
                .is_file()
                .then(|| self.state.cookies_path.clone());
            let source_url = url.clone();
            let tx = self.state.event_tx.clone();
            self.state.tokio_handle.spawn(async move {
                if let Ok(entries) =
                    fetch_playlist_entries(&ytdlp, &source_url, cookies.as_deref(), 50).await
                {
                    let ids: Vec<String> = entries.into_iter().map(|e| e.video_id).collect();
                    let _ = db.mark_videos_seen(&ids);
                }
                let _ = db.update_watchlist_checked(id, 0);
                let _ = tx.send(AppEvent::WatchlistChanged);
            });
        }
        self.state.push_toast(
            ToastLevel::Success,
            format!("Takibe alındı: {display_name}"),
            None,
        );
        cx.notify();
    }

    pub fn set_watchlist_include_existing(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.watchlist_include_existing = enabled;
        cx.notify();
    }

    /// Kaynak tarama aralığını sıradaki seçeneğe geçirir (30 dk → 1 sa → 3 sa → 6 sa → 24 sa).
    pub fn cycle_watchlist_interval(&mut self, id: i64, current: u32, cx: &mut Context<Self>) {
        const STEPS: [u32; 5] = [30, 60, 180, 360, 1440];
        let next = STEPS
            .iter()
            .copied()
            .find(|m| *m > current)
            .unwrap_or(STEPS[0]);
        if let Some(db) = &self.state.db {
            let _ = db.update_watchlist_interval(id, next);
            self.state.reload_watchlist();
        }
        cx.notify();
    }

    pub fn toggle_watchlist_entry(&mut self, id: i64, enabled: bool, cx: &mut Context<Self>) {
        if let Some(db) = &self.state.db {
            let _ = db.toggle_watchlist_enabled(id, enabled);
            self.state.reload_watchlist();
        }
        cx.notify();
    }

    pub fn remove_watchlist_entry(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(db) = &self.state.db {
            let _ = db.remove_watchlist_entry(id);
            self.state.reload_watchlist();
        }
        cx.notify();
    }

    pub fn scan_watchlist_now(&mut self, cx: &mut Context<Self>) {
        if self.state.is_scanning_watchlist {
            return;
        }
        if !self.state.binary_status.yt_dlp_found {
            self.state.push_toast(
                ToastLevel::Error,
                "Tarama için yt-dlp.exe gerekli (Ayarlar'dan indirebilirsiniz).",
                None,
            );
            cx.notify();
            return;
        }
        let Some(db) = self.state.db.clone() else {
            return;
        };

        self.state.is_scanning_watchlist = true;
        cx.notify();

        let ytdlp_path = self.state.binary_paths.ytdlp.clone();
        let cookies_path = self.state.cookies_path.clone();
        let tx = self.state.event_tx.clone();
        self.state.tokio_handle.spawn(async move {
            let res = scan_watchlist_entries(db, ytdlp_path, cookies_path, false)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::WatchlistScanFinished {
                result: res,
                manual: true,
            });
        });
    }

    pub fn delete_history_item(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(db) = &self.state.db {
            let _ = db.delete_download(id);
            self.state.reload_history();
        }
        cx.notify();
    }

    pub fn clear_history(&mut self, cx: &mut Context<Self>) {
        if let Some(db) = &self.state.db {
            let _ = db.clear_downloads();
            self.state.reload_history();
            self.state
                .push_toast(ToastLevel::Info, "İndirme geçmişi temizlendi.", None);
        }
        cx.notify();
    }

    pub fn set_notifications_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.notifications_enabled = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_whisper_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.whisper_config.enabled = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_whisper_format(&mut self, fmt: TranscriptFormat, cx: &mut Context<Self>) {
        self.state.whisper_config.format = fmt;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_whisper_model(&mut self, model: &'static str, cx: &mut Context<Self>) {
        self.state.whisper_config.model = model.to_string();
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_whisper_language(&mut self, lang: &'static str, cx: &mut Context<Self>) {
        self.state.whisper_config.language = lang.to_string();
        self.state.persist_settings();
        cx.notify();
    }

    /// whisper.cpp ikilisini ve seçili modeli arka planda indirir.
    pub fn install_whisper(&mut self, cx: &mut Context<Self>) {
        if self.state.installing_tool.is_some() {
            return;
        }
        self.state.installing_tool = Some(ToolKind::Whisper);
        self.state.tool_note = Some("Hazırlanıyor...".to_string());
        cx.notify();

        let bin_dir = self.state.binary_paths.bin_dir.clone();
        let config = self.state.whisper_config.clone();
        let tx = self.state.event_tx.clone();
        self.state.tokio_handle.spawn(async move {
            let progress_tx = tx.clone();
            let result = crate::engine::whisper::install(&bin_dir, &config, move |note| {
                let _ = progress_tx.send(AppEvent::ToolProgress {
                    tool: ToolKind::Whisper,
                    note,
                });
            })
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::ToolInstalled {
                tool: ToolKind::Whisper,
                result,
            });
        });
    }

    pub fn set_close_to_tray(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.close_to_tray = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_pot_server_autostart(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.pot_server_autostart = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn pot_server_running(&self) -> bool {
        self.pot_server.is_some()
    }

    fn start_pot_server_inner(&mut self) {
        let bin = pot_server_path(&self.state.binary_paths.bin_dir);
        let port = port_from_base_url(&self.state.po_token_config.base_url);
        match ManagedPotServer::start(&bin, port) {
            Ok(server) => {
                self.pot_server = Some(server);
                // Sunucunun dinlemeye başlaması için kısa bir süre sonra durumu yenile.
                let base_url = self.state.po_token_config.base_url.clone();
                let tx = self.state.event_tx.clone();
                self.state.tokio_handle.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    let status = check_pot_server_health(&base_url).await;
                    let _ = tx.send(AppEvent::PotStatusUpdated(status));
                });
            }
            Err(err) => {
                self.state.push_toast(ToastLevel::Error, err.to_string(), None);
            }
        }
    }

    pub fn toggle_pot_server(&mut self, cx: &mut Context<Self>) {
        if self.pot_server.take().is_none() {
            self.start_pot_server_inner();
        } else {
            self.state.pot_status = None;
        }
        cx.notify();
    }

    /// Yerel PO Token sunucusunu (bgutil-pot) `bin/` klasörüne indirir.
    pub fn install_pot_server(&mut self, cx: &mut Context<Self>) {
        if self.state.installing_tool.is_some() {
            return;
        }
        self.state.installing_tool = Some(ToolKind::PotServer);
        self.state.tool_note = Some("Hazırlanıyor...".to_string());
        cx.notify();

        let bin_dir = self.state.binary_paths.bin_dir.clone();
        let tx = self.state.event_tx.clone();
        self.state.tokio_handle.spawn(async move {
            let progress_tx = tx.clone();
            let result = crate::engine::potoken::install_pot_server(&bin_dir, move |note| {
                let _ = progress_tx.send(AppEvent::ToolProgress {
                    tool: ToolKind::PotServer,
                    note,
                });
            })
            .await
            .map(|_| ())
            .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::ToolInstalled {
                tool: ToolKind::PotServer,
                result,
            });
        });
    }

    pub fn set_max_concurrent(&mut self, count: usize, cx: &mut Context<Self>) {
        self.state.max_concurrent = count;
        let handle = self.state.tokio_handle.clone();
        self.state.queue_manager.set_max_concurrent(count, &handle);
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_gpu_encoder(&mut self, encoder: GpuEncoder, cx: &mut Context<Self>) {
        self.state.gpu_encoder = encoder;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_release_channel(&mut self, channel: ReleaseChannel, cx: &mut Context<Self>) {
        self.state.release_channel = channel;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_output_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.state.output_dir = dir.clone();
        self.state.persist_settings();
        cx.notify();
    }

    pub fn pick_output_directory(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("İndirme Klasörü Seç".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |shell, cx| {
                    shell.set_output_dir(dir, cx);
                });
            }
        })
        .detach();
    }

    pub fn open_path_in_explorer(&mut self, path: PathBuf, _cx: &mut Context<Self>) {
        open_in_explorer(&path);
    }

    pub fn start_youtube_login(&mut self, cx: &mut Context<Self>) {
        if self.state.is_authenticating {
            return;
        }
        self.state.is_authenticating = true;
        cx.notify();

        let cookies_path = self.state.cookies_path.clone();
        let tx = self.state.event_tx.clone();
        self.state.tokio_handle.spawn(async move {
            let res = launch_youtube_login(cookies_path)
                .await
                .map_err(|err| err.to_string());
            let _ = tx.send(AppEvent::AuthFinished(res));
        });
    }

    pub fn sign_out_youtube(&mut self, cx: &mut Context<Self>) {
        match clear_cookies_file(&self.state.cookies_path) {
            Ok(()) => {
                self.state.auth_status = AuthStatus::SignedOut;
                self.state.push_toast(
                    ToastLevel::Info,
                    "YouTube oturum çerezleri temizlendi.",
                    None,
                );
            }
            Err(err) => {
                self.state.push_toast(
                    ToastLevel::Error,
                    format!("Çerez dosyası silinemedi: {err}"),
                    None,
                );
            }
        }
        cx.notify();
    }

    pub fn set_po_token_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.po_token_config.enabled = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_codec_preference(&mut self, codec: CodecPreference, cx: &mut Context<Self>) {
        self.state.codec_preference = codec;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn select_custom_format(&mut self, format_id: Option<String>, cx: &mut Context<Self>) {
        if self.state.selected_custom_format_id == format_id {
            self.state.selected_custom_format_id = None;
        } else {
            self.state.selected_custom_format_id = format_id;
        }
        cx.notify();
    }

    pub fn set_write_subtitles(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.write_subtitles = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_embed_subtitles(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.embed_subtitles = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_live_from_start(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.live_from_start = enabled;
        cx.notify();
    }

    pub fn cycle_wait_for_video(&mut self, cx: &mut Context<Self>) {
        self.state.wait_for_video_secs = match self.state.wait_for_video_secs {
            0 => 30,
            30 => 60,
            60 => 120,
            _ => 0,
        };
        cx.notify();
    }

    pub fn set_download_live_chat(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.download_live_chat = enabled;
        cx.notify();
    }

    pub fn set_smart_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.smart_mode_enabled = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_clipboard_watch(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.clipboard_watch_enabled = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_ipc_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.ipc_enabled = enabled;
        if let Ok(mut guard) = self._ipc_handle.lock()
            && let Some(mut handle) = guard.take()
        {
            handle.stop();
        }
        if enabled {
            spawn_ipc_listener(&self.state, Arc::clone(&self._ipc_handle));
        }
        self.state.persist_settings();
        cx.notify();
    }

    pub fn copy_ipc_token(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.state.ipc_token.clone()));
        self.state.push_toast(
            ToastLevel::Success,
            "IPC güvenlik anahtarı panoya kopyalandı.",
            None,
        );
        cx.notify();
    }

    pub fn regenerate_ipc_token(&mut self, cx: &mut Context<Self>) {
        self.state.ipc_token = generate_ipc_token();
        self.state.persist_settings();
        if self.state.ipc_enabled {
            if let Ok(mut guard) = self._ipc_handle.lock()
                && let Some(mut handle) = guard.take()
            {
                handle.stop();
            }
            spawn_ipc_listener(&self.state, Arc::clone(&self._ipc_handle));
        }
        self.state.push_toast(
            ToastLevel::Info,
            "Yeni IPC güvenlik anahtarı üretildi ve sunucu yenilendi.",
            None,
        );
        cx.notify();
    }

    pub fn set_max_retries(&mut self, retries: u32, cx: &mut Context<Self>) {
        self.state.max_retries = retries.min(25);
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_schedule_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.schedule_enabled = enabled;
        self.state.persist_settings();
        if enabled {
            let _ = self.state.dispatch_queued_if_scheduled();
        }
        cx.notify();
    }

    pub fn reset_filename_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let def = DEFAULT_FILENAME_TEMPLATE.to_string();
        self.state.filename_template = def.clone();
        self.filename_template_input.update(cx, |inp, cx| {
            inp.set_value(def, window, cx);
        });
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_generate_nfo(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.generate_nfo = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn set_fetch_comments(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.fetch_comments = enabled;
        self.state.persist_settings();
        cx.notify();
    }

    pub fn check_pot_health(&mut self, cx: &mut Context<Self>) {
        let base_url = self.state.po_token_config.base_url.clone();
        let tx = self.state.event_tx.clone();
        self.state.tokio_handle.spawn(async move {
            let status = check_pot_server_health(&base_url).await;
            let _ = tx.send(AppEvent::PotStatusUpdated(status));
        });
        cx.notify();
    }

    pub fn install_pot_plugin(&mut self, cx: &mut Context<Self>) {
        if self.state.is_installing_pot_plugin {
            return;
        }
        self.state.is_installing_pot_plugin = true;
        cx.notify();

        let dir = ytdlp_plugins_dir();
        let base_url = self.state.po_token_config.base_url.clone();
        let tx = self.state.event_tx.clone();
        self.state.tokio_handle.spawn(async move {
            let res = download_and_install_pot_plugin(&dir)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::PotPluginInstalled(res));
            let status = check_pot_server_health(&base_url).await;
            let _ = tx.send(AppEvent::PotStatusUpdated(status));
        });
    }

    pub fn open_youtube_explore(&mut self, cx: &mut Context<Self>) {
        let tx = self.state.event_tx.clone();
        let auto_start = true;
        cx.notify();

        let (exp_tx, mut exp_rx) = tokio::sync::mpsc::unbounded_channel::<ExploreEnqueueRequest>();
        self.state.tokio_handle.spawn(async move {
            let forward_tx = tx.clone();
            tokio::spawn(async move {
                while let Some(item) = exp_rx.recv().await {
                    let _ = forward_tx.send(AppEvent::ExternalEnqueue {
                        url: item.url,
                        title_hint: item.title,
                        auto_start,
                        source: "YouTube Keşfet".to_string(),
                    });
                }
            });
            if let Err(err) = launch_youtube_explore(exp_tx).await {
                let _ = tx.send(AppEvent::Toast(crate::state::ToastMessage {
                    level: ToastLevel::Error,
                    title: format!("YouTube Keşfet açılamadı: {err}"),
                    detail: None,
                }));
            }
        });
    }

    pub fn import_batch_txt_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Toplu URL listesi (.txt) seçin".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |shell, cx| {
                    shell.handle_dropped_paths(&paths, cx);
                });
            }
        })
        .detach();
    }

    pub fn handle_dropped_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut all_urls = Vec::new();
        for path in paths {
            if path.is_file()
                && let Ok(content) = std::fs::read_to_string(path)
            {
                all_urls.extend(parse_batch_urls(&content));
            }
        }
        if all_urls.is_empty() {
            self.state.push_toast(
                ToastLevel::Warning,
                "Bırakılan dosyalarda geçerli URL satırı bulunamadı.",
                None,
            );
            cx.notify();
            return;
        }
        self.enqueue_batch_urls(all_urls, "Toplu .txt İçe Aktarma", cx);
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (sidebar_foreground, muted_foreground) = {
            let theme = cx.theme();
            (theme.sidebar_foreground, theme.muted_foreground)
        };
        let collapsed = self.state.sidebar_collapsed;
        let power = self.state.power_mode;
        let pending_count = self
            .state
            .queue
            .iter()
            .filter(|i| !i.status.is_terminal())
            .count();
        let auth_label = self.state.auth_status.summary_label();

        let menu_items: Vec<SidebarMenuItem> = NavRoute::ALL
            .iter()
            .copied()
            .filter(|route| power || *route != NavRoute::Watchlist)
            .map(|route| {
                let active = self.state.active_route == route;
                let mut item = SidebarMenuItem::new(route.label())
                    .icon(route_icon(route))
                    .active(active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_route(route, cx);
                    }));

                if route == NavRoute::Queue && pending_count > 0 {
                    item = item.suffix(move |_, cx| {
                        let t = cx.theme();
                        status_pill(pending_count.to_string(), t.primary, t.primary_foreground)
                    });
                }

                item
            })
            .collect();

        Sidebar::new("main-sidebar")
            .collapsible(SidebarCollapsible::Icon)
            .collapsed(collapsed)
            .header(
                SidebarHeader::new().child(
                    div()
                        .h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            gpui_kit::img(app_logo())
                                .flex_shrink_0()
                                .size(px(28.)),
                        )
                        .when(!collapsed, |this| {
                            this.child(
                                div()
                                    .text_sm()
                                    .font_bold()
                                    .text_color(sidebar_foreground)
                                    .child("ForkDownloader"),
                            )
                        }),
                ),
            )
            .child(SidebarGroup::new("Menü").child(SidebarMenu::new().children(menu_items)))
            .footer(
                SidebarFooter::new().child(
                    div()
                        .h_flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(muted_foreground)
                        .child(Icon::new(IconName::CircleUser).small())
                        .when(!collapsed, |this| this.child(auth_label)),
                ),
            )
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let foreground = cx.theme().foreground;
        let tools_missing = !self.state.binary_status.yt_dlp_found;
        let power = self.state.power_mode;
        let theme_icon = if self.state.dark_mode {
            IconName::Sun
        } else {
            IconName::Moon
        };

        let toggle_sidebar_btn = Button::new("toggle-sidebar-btn")
            .ghost()
            .small()
            .icon(IconName::PanelLeft)
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_sidebar(cx);
            }));

        let toggle_theme_btn = Button::new("toggle-theme-btn")
            .ghost()
            .small()
            .icon(theme_icon)
            .tooltip(if self.state.dark_mode { "Açık tema" } else { "Koyu tema" })
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_theme(window, cx);
            }));

        let mode_btn = |id: &'static str, label: &'static str, selected: bool| {
            let btn = Button::new(id).xsmall().label(label);
            if selected { btn.primary() } else { btn.ghost() }
        };
        let simple_btn = mode_btn("mode-simple-btn", "Basit", !power)
            .on_click(cx.listener(|this, _, _, cx| this.set_power_mode(false, cx)));
        let power_btn = mode_btn("mode-power-btn", "Gelişmiş", power)
            .on_click(cx.listener(|this, _, _, cx| this.set_power_mode(true, cx)));

        TitleBar::new().child(
            div()
                .h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .pr_2()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        // Başlık çubuğu Windows'ta sürükleme alanı (HTCAPTION) olarak işaretli;
                        // `occlude` olmadan altındaki butonlar tıklamayı hiç almıyor.
                        .child(div().occlude().child(toggle_sidebar_btn))
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(foreground)
                                .child("ForkDownloader"),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .occlude()
                        .when(tools_missing, |this| {
                            this.child(
                                Button::new("tools-missing-btn")
                                    .xsmall()
                                    .warning()
                                    .icon(IconName::TriangleAlert)
                                    .label("yt-dlp eksik")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_route(NavRoute::Settings, cx);
                                    })),
                            )
                        })
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .child(simple_btn)
                                .child(power_btn),
                        )
                        .child(toggle_theme_btn),
                ),
        )
    }

    fn render_active_page(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        match self.state.active_route {
            NavRoute::Download => download_view::render(self, cx).into_any_element(),
            NavRoute::Queue => queue_view::render(self, cx).into_any_element(),
            NavRoute::Watchlist => watchlist_view::render(self, cx).into_any_element(),
            NavRoute::History => history_view::render(self, cx).into_any_element(),
            NavRoute::Settings => settings_view::render(self, cx).into_any_element(),
        }
    }

    fn render_toast(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let toast = self.state.last_toast.as_ref()?;
        let theme = cx.theme();
        let (accent, icon) = match toast.level {
            ToastLevel::Success => (theme.success, IconName::CircleCheck),
            ToastLevel::Warning => (theme.warning, IconName::TriangleAlert),
            ToastLevel::Error => (theme.danger, IconName::CircleX),
            ToastLevel::Info => (theme.primary, IconName::Info),
        };
        let (bg, border, fg, radius) = (theme.popover, theme.border, theme.popover_foreground, theme.radius);

        let close_btn = Button::new("toast-close-btn")
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .on_click(cx.listener(|this, _, _, cx| this.dismiss_toast(cx)));

        Some(
            div()
                .h_flex()
                .w_full()
                .items_center()
                .gap_2()
                .pl_3()
                .pr_1()
                .py_1()
                .rounded(radius)
                .bg(bg)
                .border_1()
                .border_color(border)
                .text_sm()
                .text_color(fg)
                .child(div().text_color(accent).child(Icon::new(icon).small()))
                .child(div().flex_1().min_w_0().truncate().child(toast.title.clone()))
                .child(close_btn)
                .into_any_element(),
        )
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (bg, fg) = {
            let theme = cx.theme();
            (theme.background, theme.foreground)
        };

        let is_queue_route = self.state.active_route == NavRoute::Queue;
        let toast_banner = self.render_toast(cx);
        let title_bar = self.render_title_bar(cx);
        let sidebar = self.render_sidebar(cx);
        let active_page = self.render_active_page(cx);

        let content_area = if is_queue_route {
            div()
                .v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .min_h_0()
                .p_6()
                .gap_4()
                .when_some(toast_banner, |this, banner| this.child(banner))
                .child(active_page)
                .into_any_element()
        } else {
            div()
                .flex_1()
                .h_full()
                .min_w_0()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .v_flex()
                        .w_full()
                        .p_6()
                        .gap_4()
                        .when_some(toast_banner, |this, banner| this.child(banner))
                        .child(active_page),
                )
                .into_any_element()
        };

        div()
            .v_flex()
            .size_full()
            .bg(bg)
            .text_color(fg)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                this.handle_dropped_paths(paths.paths(), cx);
            }))
            .child(title_bar)
            .child(
                div()
                    .h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(sidebar)
                    .child(content_area),
            )
    }
}

fn spawn_ipc_listener(state: &AppState, slot: Arc<Mutex<Option<IpcServerHandle>>>) {
    let port = state.ipc_port;
    let token = state.ipc_token.clone();
    let app_tx = state.event_tx.clone();
    state.tokio_handle.spawn(async move {
        let (req_tx, mut req_rx) = tokio::sync::mpsc::unbounded_channel();
        match start_ipc_server(port, token, req_tx).await {
            Ok(handle) => {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(handle);
                }
                while let Some(item) = req_rx.recv().await {
                    let _ = app_tx.send(AppEvent::ExternalEnqueue {
                        url: item.url,
                        title_hint: item.title,
                        auto_start: item.auto_start,
                        source: "Tarayıcı Eklentisi".to_string(),
                    });
                }
            }
            Err(err) => {
                tracing::warn!(%err, "Yerel IPC köprüsü başlatılamadı");
            }
        }
    });
}

fn subscribe_trim_slider(
    slider: &Entity<SliderState>,
    cx: &mut Context<AppShell>,
) -> Subscription {
    cx.subscribe(slider, |this, _, event: &SliderEvent, cx| {
        let val = match event {
            SliderEvent::Change(v) | SliderEvent::Release(v) => *v,
        };
        this.state.trim_start_sec = val.start().max(0.0).round() as u64;
        this.state.trim_end_sec = Some(val.end().max(0.0).round() as u64);
        cx.notify();
    })
}

/// Etkin izleme kaynaklarını tarar. `only_due` ise yalnızca tarama aralığı dolanlar taranır.
/// Bir kaynağın hatası diğerlerini durdurmaz; hata o kaynağın sonucunda raporlanır.
async fn scan_watchlist_entries(
    db: Database,
    ytdlp_path: PathBuf,
    cookies_path: PathBuf,
    only_due: bool,
) -> anyhow::Result<Vec<WatchlistScanResult>> {
    let entries = db.list_watchlist()?;
    let cookies = cookies_path.is_file().then_some(cookies_path);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut results = Vec::new();

    for source in entries.into_iter().filter(|w| w.enabled) {
        let due = source
            .last_checked_at
            .is_none_or(|last| now - last >= i64::from(source.interval_minutes.max(5)) * 60);
        if only_due && !due {
            continue;
        }
        match fetch_playlist_entries(&ytdlp_path, &source.url, cookies.as_deref(), 15).await {
            Ok(fetched) => {
                let new_entries = fetched
                    .into_iter()
                    .filter(|item| !db.is_video_known(&item.video_id).unwrap_or(false))
                    .collect();
                results.push(WatchlistScanResult {
                    watchlist_id: source.id,
                    source_name: source.name,
                    new_entries,
                    error: None,
                });
            }
            Err(err) => {
                // Hatalı kaynağı bir sonraki aralığa kadar ertele, diğerlerine devam et.
                let _ = db.update_watchlist_checked(source.id, source.new_items_found);
                results.push(WatchlistScanResult {
                    watchlist_id: source.id,
                    source_name: source.name,
                    new_entries: Vec::new(),
                    error: Some(err.to_string()),
                });
            }
        }
    }
    Ok(results)
}

fn derive_watchlist_name(url: &str) -> String {
    url.trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Takip Edilen Kaynak")
        .to_string()
}

fn route_icon(route: NavRoute) -> IconName {
    match route {
        NavRoute::Download => IconName::ArrowDown,
        NavRoute::Queue => IconName::GalleryVerticalEnd,
        NavRoute::Watchlist => IconName::Eye,
        NavRoute::History => IconName::HardDrive,
        NavRoute::Settings => IconName::Settings,
    }
}

/// Kenar çubuğu logosu: gömülü uygulama ikonu (bir kez çözülüp paylaşılır).
fn app_logo() -> Arc<gpui_kit::Image> {
    static LOGO: std::sync::OnceLock<Arc<gpui_kit::Image>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        Arc::new(gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            crate::system::APP_ICON_PNG.to_vec(),
        ))
    })
    .clone()
}
