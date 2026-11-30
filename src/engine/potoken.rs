use crate::engine::hidden_command;
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tokio::process::Child;

/// PO Token sunucusunun ve `yt-dlp` eklentisinin anlık durumu.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PotServerStatus {
    pub reachable: bool,
    pub plugin_installed: bool,
    pub detail: String,
}

/// Windows üzerinde `%APPDATA%\yt-dlp\plugins` dizinini döndürür.
pub fn ytdlp_plugins_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("yt-dlp").join("plugins")
}

/// `bgutil-ytdlp-pot-provider` eklentisinin kurulu olup olmadığını kontrol eder.
pub fn is_pot_plugin_installed() -> bool {
    let dir = ytdlp_plugins_dir();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.contains("bgutil") {
                return true;
            }
        }
    }
    false
}

/// Yerel veya uzak `bgutil` PO Token HTTP sunucusuna sağlık sorgusu atar.
pub async fn check_pot_server_health(base_url: &str) -> PotServerStatus {
    let plugin_installed = is_pot_plugin_installed();
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return PotServerStatus {
            reachable: false,
            plugin_installed,
            detail: "Sunucu adresi boş".to_string(),
        };
    }

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            return PotServerStatus {
                reachable: false,
                plugin_installed,
                detail: format!("HTTP istemcisi kurulamadı: {err}"),
            };
        }
    };

    let ping_url = format!("{base}/ping");
    let reachable = match client.get(&ping_url).send().await {
        Ok(resp) => resp.status().as_u16() < 500,
        Err(_) => match client.get(base).send().await {
            Ok(resp) => resp.status().as_u16() < 500,
            Err(_) => false,
        },
    };

    let detail = match (reachable, plugin_installed) {
        (true, true) => "Sunucu erişilebilir ve eklenti kurulu".to_string(),
        (true, false) => "Sunucu çalışıyor; yt-dlp eklentisi eksik".to_string(),
        (false, true) => "Eklenti kurulu; PO Token sunucusu yanıt vermiyor".to_string(),
        (false, false) => "PO Token sunucusu ve eklentisi algılanamadı".to_string(),
    };

    PotServerStatus {
        reachable,
        plugin_installed,
        detail,
    }
}

/// GitHub'dan en güncel `bgutil-ytdlp-pot-provider` zip eklentisini indirip kurar.
pub async fn download_and_install_pot_plugin(plugins_dir: &Path) -> Result<PathBuf> {
    tokio::fs::create_dir_all(plugins_dir).await?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("forkdownloader/0.2")
        .build()?;

    let release: Value = client
        .get("https://api.github.com/repos/Brainicism/bgutil-ytdlp-pot-provider/releases/latest")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let asset_url = release
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| {
            assets.iter().find_map(|a| {
                let name = a.get("name")?.as_str()?;
                if name.ends_with(".zip") {
                    a.get("browser_download_url")?.as_str().map(str::to_string)
                } else {
                    None
                }
            })
        })
        .context("bgutil-ytdlp-pot-provider için uygun .zip release dosyası bulunamadı")?;

    let bytes = client
        .get(&asset_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    let target_dir = plugins_dir.join("bgutil-ytdlp-pot-provider");
    let bytes_vec = bytes.to_vec();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut archive = ZipArchive::new(Cursor::new(bytes_vec))
            .context("PO Token eklenti arşivi açılamadı")?;
        std::fs::create_dir_all(&target_dir)?;
        for idx in 0..archive.len() {
            let mut file = archive.by_index(idx)?;
            let Some(rel_path) = file.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let out_path = target_dir.join(rel_path);
            if file.is_dir() {
                std::fs::create_dir_all(&out_path)?;
            } else {
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out_file = std::fs::File::create(&out_path)?;
                std::io::copy(&mut file, &mut out_file)?;
            }
        }
        Ok(())
    })
    .await??;

    Ok(plugins_dir.join("bgutil-ytdlp-pot-provider"))
}

use zip::ZipArchive;

/// Yerel PO Token sunucusu ikilisi (`bgutil-ytdlp-pot-provider-rs`).
pub fn pot_server_path(bin_dir: &Path) -> PathBuf {
    bin_dir.join("bgutil-pot.exe")
}

const POT_SERVER_URL: &str = "https://github.com/jim60105/bgutil-ytdlp-pot-provider-rs/releases/latest/download/bgutil-pot-windows-x86_64.exe";

/// Yerel sunucu ikilisini `bin/` klasörüne indirir.
pub async fn install_pot_server(
    bin_dir: &Path,
    progress: impl Fn(String) + Send + Sync,
) -> Result<PathBuf> {
    let client = crate::engine::http_client()?;
    let dest = pot_server_path(bin_dir);
    crate::engine::download_with_progress(&client, POT_SERVER_URL, &dest, |done, total| {
        progress(format!(
            "PO Token sunucusu indiriliyor {}",
            crate::engine::progress_text(done, total)
        ));
    })
    .await?;
    Ok(dest)
}

/// `http://127.0.0.1:4416` gibi bir adresten port numarasını çıkarır.
pub fn port_from_base_url(base_url: &str) -> u16 {
    base_url
        .trim()
        .trim_end_matches('/')
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or(4416)
}

/// Uygulamanın başlattığı yerel `bgutil-pot server` alt süreci.
/// Uygulama kapanınca (çökme dahil) job object sayesinde birlikte sonlanır.
pub struct ManagedPotServer {
    child: Child,
}

impl ManagedPotServer {
    pub fn start(bin_path: &Path, port: u16) -> Result<Self> {
        if !bin_path.is_file() {
            bail!("PO Token sunucusu bulunamadı: {}", bin_path.display());
        }
        let mut cmd = hidden_command(bin_path);
        cmd.args(["server", "--host", "127.0.0.1", "--port"])
            .arg(port.to_string())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        let child = cmd
            .spawn()
            .with_context(|| format!("PO Token sunucusu başlatılamadı: {}", bin_path.display()))?;
        #[cfg(windows)]
        crate::system::win::bind_child_to_app(&child);
        Ok(Self { child })
    }

    /// Süreç hâlâ çalışıyor mu?
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn stop(&mut self) {
        let _ = self.child.start_kill();
    }
}

impl Drop for ManagedPotServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Yerel sistem saatini `HH:MM` biçiminde döndürür.
pub fn current_local_hhmm() -> String {
    #[cfg(windows)]
    {
        let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    }
    #[cfg(not(windows))]
    {
        "12:00".to_string()
    }
}

fn parse_hhmm_minutes(s: &str) -> Option<u16> {
    let (h_str, m_str) = s.trim().split_once(':')?;
    let h: u16 = h_str.parse().ok()?;
    let m: u16 = m_str.parse().ok()?;
    if h < 24 && m < 60 {
        Some(h * 60 + m)
    } else {
        None
    }
}

/// `now_hhmm` saatinin `[start_hhmm, end_hhmm)` zaman aralığı içinde olup olmadığını kontrol eder.
/// Gece yarısını aşan pencereleri (örn. `23:00` - `07:00`) doğru hesaplar.
pub fn is_within_schedule_window(now_hhmm: &str, start_hhmm: &str, end_hhmm: &str) -> bool {
    let (Some(now), Some(start), Some(end)) = (
        parse_hhmm_minutes(now_hhmm),
        parse_hhmm_minutes(start_hhmm),
        parse_hhmm_minutes(end_hhmm),
    ) else {
        return true;
    };

    if start == end {
        true
    } else if start < end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_port_from_base_url() {
        assert_eq!(port_from_base_url("http://127.0.0.1:4416"), 4416);
        assert_eq!(port_from_base_url("http://127.0.0.1:8080/"), 8080);
        assert_eq!(port_from_base_url("garbage"), 4416);
    }

    #[test]
    fn evaluates_daytime_and_overnight_schedule_windows() {
        assert!(is_within_schedule_window("02:30", "23:00", "07:00"));
        assert!(is_within_schedule_window("23:15", "23:00", "07:00"));
        assert!(!is_within_schedule_window("14:00", "23:00", "07:00"));

        assert!(is_within_schedule_window("10:00", "09:00", "17:00"));
        assert!(!is_within_schedule_window("18:00", "09:00", "17:00"));
    }

    #[test]
    fn returns_valid_local_hhmm_string() {
        let now = current_local_hhmm();
        assert_eq!(now.len(), 5);
        assert_eq!(&now[2..3], ":");
    }
}
