pub mod ipc;

use crate::state::AppEvent;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, warn};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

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
        let icon_rgba = build_tray_icon_rgba();
        let icon = match Icon::from_rgba(icon_rgba, 32, 32) {
            Ok(i) => i,
            Err(err) => {
                warn!(%err, "Sistem tepsisi ikonu oluşturulamadı");
                return None;
            }
        };

        let show_item = MenuItem::with_id("tray-show", "ForkDownloader'ı Göster", true, None);
        let queue_item = MenuItem::with_id("tray-queue", "Kuyruğu Aç", true, None);
        let quit_item = MenuItem::with_id("tray-quit", "Çıkış", true, None);

        let menu = match Menu::with_items(&[&show_item, &queue_item, &quit_item]) {
            Ok(m) => m,
            Err(err) => {
                warn!(%err, "Sistem tepsisi menüsü oluşturulamadı");
                return None;
            }
        };

        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let cmd = match event.id().0.as_str() {
                "tray-show" => Some(TrayCommand::ShowWindow),
                "tray-queue" => Some(TrayCommand::OpenQueue),
                "tray-quit" => Some(TrayCommand::Quit),
                _ => None,
            };
            if let Some(cmd) = cmd {
                let _ = event_tx.send(AppEvent::TrayAction(cmd));
            }
        })));

        match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("ForkDownloader · YouTube İndirici")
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

/// Programatik 32×32 RGBA uygulama simgesi üretir (harici `.ico` dosyası gerektirmez).
pub fn build_tray_icon_rgba() -> Vec<u8> {
    const SIZE: usize = 32;
    let mut buf = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 14.5 {
                // YouTube kırmızı dairesi içinde beyaz oynatma/indirme üçgeni
                let in_arrow =
                    x >= 12 && x <= 21 && (y as i32 - 16).abs() <= ((21 - x as i32) * 5 / 9 + 1);
                if in_arrow {
                    buf[idx] = 255;
                    buf[idx + 1] = 255;
                    buf[idx + 2] = 255;
                    buf[idx + 3] = 255;
                } else {
                    buf[idx] = 220;
                    buf[idx + 1] = 38;
                    buf[idx + 2] = 38;
                    buf[idx + 3] = 255;
                }
            }
        }
    }
    buf
}

/// UI thread'ini bloklamadan yerel Windows bildirimi gönderir.
pub fn send_windows_notification(title: impl Into<String>, body: impl Into<String>) {
    let title = title.into();
    let body = body.into();
    std::thread::spawn(move || {
        if let Err(err) = notify_rust::Notification::new()
            .summary(&title)
            .body(&body)
            .show()
        {
            debug!(%err, "Masaüstü bildirimi gösterilemedi");
        }
    });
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
    use super::build_tray_icon_rgba;

    #[test]
    fn tray_icon_rgba_has_expected_32x32_byte_length() {
        let rgba = build_tray_icon_rgba();
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }
}
