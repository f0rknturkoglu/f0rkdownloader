// Windows'ta GUI alt sistemi: uygulama açılırken arkada konsol (PowerShell/cmd) penceresi açılmaz.
#![windows_subsystem = "windows"]

mod auth;
mod db;
mod engine;
mod state;
mod system;
mod ui;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};
use system::win::{APP_DISPLAY_NAME, APP_USER_MODEL_ID};
use tracing::info;
use ui::app_shell::AppShell;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "forkdownloader=info".into()),
        )
        .init();

    // Tek örnek: uygulama zaten çalışıyorsa (tepsiye gizlenmiş olsa bile) onu öne getir ve çık.
    let Some(_instance_guard) = system::win::acquire_single_instance() else {
        if !system::win::activate_existing_instance() {
            info!("ForkDownloader zaten çalışıyor");
        }
        return;
    };

    // Ağır G/Ç, yt-dlp, aria2c ve ffmpeg süreçleri UI thread'ini bloklamadan tokio üzerinde çalışır.
    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime başlatılamadı");
    let tokio_handle = tokio_rt.handle().clone();

    info!("ForkDownloader başlatılıyor (v{})", env!("CARGO_PKG_VERSION"));
    system::win::register_notification_identity(
        system::APP_ICON_PNG,
        &crate::state::app_data_dir(),
    );

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            // Bildirimler "Windows PowerShell" yerine ForkDownloader adıyla görünür.
            cx.set_app_identity(APP_USER_MODEL_ID, APP_DISPLAY_NAME);
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);

            let window_bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(window_bounds)),
                window_min_size: Some(size(px(900.), px(600.))),
                app_id: Some(APP_USER_MODEL_ID.to_string()),
                ..TitleBar::window_options()
            };

            let handle_for_window = tokio_handle.clone();
            gpui_kit::open_window(window_options, cx, move |window, cx| {
                // İkinci örnek pencereyi bu başlıkla bulur.
                window.set_window_title(APP_DISPLAY_NAME);
                cx.new(|cx| AppShell::new(window, cx, handle_for_window))
            })
            .expect("ana pencere açılamadı");
        });
}
