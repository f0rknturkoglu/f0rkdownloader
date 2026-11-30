pub mod ipc;
#[cfg(windows)]
pub mod win;

use crate::state::AppEvent;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, warn};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Uygulama ikonu (256 px PNG); bildirimlerde kullanılır.
pub const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
/// Sistem tepsisi ikonu (32 px PNG).
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../assets/icon-32.png");

/// Sistem tepsisi menüsünden gelen kullanıcı komutları.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ShowWindow,
    OpenQueue,
    Quit,
}

/// Windows sistem tepsisi (Tray) simgesini ve menüsünü canlı tutar.
pub struct TrayController {
    _tray: TrayIcon,
}

impl TrayController {
    /// Sistem tepsisi simgesini oluşturur ve menü olaylarını `AppEvent::TrayAction` olarak iletir.
    pub fn start(event_tx: mpsc::UnboundedSender<AppEvent>) -> Option<Self> {
        let icon = match decode_png_rgba(TRAY_ICON_PNG)
            .and_then(|(rgba, w, h)| Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string()))
        {
            Ok(i) => i,
            Err(err) => {
                warn!(%err, "Sistem tepsisi ikonu oluşturulamadı");
                return None;
            }
        };

        let show_item = MenuItem::with_id("tray-show", "Göster", true, None);
        let queue_item = MenuItem::with_id("tray-queue", "Kuyruk", true, None);
        let separator = PredefinedMenuItem::separator();
        let quit_item = MenuItem::with_id("tray-quit", "Çıkış", true, None);

        let menu = match Menu::with_items(&[&show_item, &queue_item, &separator, &quit_item]) {
            Ok(m) => m,
            Err(err) => {
                warn!(%err, "Sistem tepsisi menüsü oluşturulamadı");
                return None;
            }
        };

        let menu_tx = event_tx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let cmd = match event.id().0.as_str() {
                "tray-show" => Some(TrayCommand::ShowWindow),
                "tray-queue" => Some(TrayCommand::OpenQueue),
                "tray-quit" => Some(TrayCommand::Quit),
                _ => None,
            };
            if let Some(cmd) = cmd {
                let _ = menu_tx.send(AppEvent::TrayAction(cmd));
            }
        })));

        // Tepsi ikonuna sol tıklama pencereyi geri getirir.
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = event_tx.send(AppEvent::TrayAction(TrayCommand::ShowWindow));
            }
        }));

        match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("ForkDownloader")
            .with_icon(icon)
            .build()
        {
            Ok(tray) => {
                debug!("Windows sistem tepsisi başlatıldı");
                Some(Self { _tray: tray })
            }
            Err(err) => {
                warn!(%err, "Sistem tepsisi oluşturulamadı");
                None
            }
        }
    }
}

/// Gömülü PNG'yi RGBA piksel dizisine çözer.
pub fn decode_png_rgba(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (w, h) = img.dimensions();
    Ok((img.into_raw(), w, h))
}

/// Dosyayı veya klasörü Windows Dosya Gezgini'nde açar / seçili gösterir.
pub fn open_in_explorer(path: &std::path::Path) {
    #[cfg(windows)]
    {
        let target = path.to_path_buf();
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt as _;
            let mut cmd = std::process::Command::new("explorer.exe");
            if target.is_file() {
                // explorer.exe kendi argüman ayrıştırıcısını kullanır; Rust'ın otomatik
                // tırnaklaması (`"/select,C:\a b"`) boşluklu yollarda yanlış klasörü açar.
                cmd.raw_arg(format!("/select,\"{}\"", target.display()));
            } else {
                let dir = if target.exists() {
                    target
                } else {
                    target
                        .parent()
                        .map(std::path::Path::to_path_buf)
                        .unwrap_or(target)
                };
                cmd.arg(dir);
            }
            if let Err(err) = cmd.spawn() {
                warn!(%err, "Windows Gezgini açılamadı");
            }
        });
    }
    #[cfg(not(windows))]
    {
        debug!(path = %path.display(), "Gezgin yalnızca Windows'ta desteklenir");
    }
}

#[cfg(test)]
mod tests {
    use super::{APP_ICON_PNG, TRAY_ICON_PNG, decode_png_rgba};

    #[test]
    fn embedded_icons_decode_to_expected_sizes() {
        let (rgba, w, h) = decode_png_rgba(TRAY_ICON_PNG).expect("tray icon");
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        let (_, w, h) = decode_png_rgba(APP_ICON_PNG).expect("app icon");
        assert_eq!((w, h), (256, 256));
    }
}
