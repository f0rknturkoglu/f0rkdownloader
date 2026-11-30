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
use tracing::info;
use ui::app_shell::AppShell;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "forkdownloader=info".into()),
        )
        .init();

    // Ağır G/Ç, yt-dlp, aria2c ve ffmpeg süreçleri UI thread'ini bloklamadan tokio üzerinde çalışır.
    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime başlatılamadı");
    let tokio_handle = tokio_rt.handle().clone();

    info!("ForkDownloader başlatılıyor (v0.2 · GPUI + gpui-kit)");

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);

            let window_bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(window_bounds)),
                window_min_size: Some(size(px(900.), px(600.))),
                ..TitleBar::window_options()
            };

            let handle_for_window = tokio_handle.clone();
            gpui_kit::open_window(window_options, cx, move |window, cx| {
                cx.new(|cx| AppShell::new(window, cx, handle_for_window))
            })
            .expect("ana pencere açılamadı");
        });
}
