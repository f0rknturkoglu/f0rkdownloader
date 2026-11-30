use crate::engine::hidden_command;
use anyhow::{Context as _, Result, bail};
use futures_util::StreamExt as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt as _;
use tracing::{info, warn};

const YTDLP_STABLE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const YTDLP_NIGHTLY_URL: &str =
    "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download/yt-dlp.exe";
const FFMPEG_ZIP_URL: &str =
    "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
const ARIA2_API_URL: &str = "https://api.github.com/repos/aria2/aria2/releases/latest";

/// `yt-dlp` güncelleme kanalı.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReleaseChannel {
    #[default]
    Stable,
    Nightly,
}

impl ReleaseChannel {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Stable => "Stable (Kararlı)",
            Self::Nightly => "Nightly (Gecelik)",
        }
    }

    pub fn update_target(&self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }

    pub fn download_url(&self) -> &'static str {
        match self {
            Self::Stable => YTDLP_STABLE_URL,
            Self::Nightly => YTDLP_NIGHTLY_URL,
        }
    }
}

/// Uygulamanın `bin/` dizinindeki harici araç yolları.
#[derive(Debug, Clone)]
pub struct BinaryPaths {
    pub bin_dir: PathBuf,
    pub ytdlp: PathBuf,
    pub ffmpeg: PathBuf,
    pub aria2c: PathBuf,
}

/// Harici araçların disk üzerindeki mevcutluk özeti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryStatus {
    pub bin_dir: PathBuf,
    pub yt_dlp_found: bool,
    pub ffmpeg_found: bool,
    pub aria2c_found: bool,
}

impl BinaryStatus {
    pub fn all_ready(&self) -> bool {
        self.yt_dlp_found && self.ffmpeg_found && self.aria2c_found
    }

    pub fn ready_count(&self) -> usize {
        [self.yt_dlp_found, self.ffmpeg_found, self.aria2c_found]
            .into_iter()
            .filter(|present| *present)
            .count()
    }
}

impl BinaryPaths {
    /// Verilen `bin` klasörü altında `yt-dlp.exe`, `ffmpeg.exe` ve `aria2c.exe` yollarını hazırlar.
    pub fn from_bin_dir(bin_dir: impl AsRef<Path>) -> Self {
        let bin_dir = bin_dir.as_ref().to_path_buf();
        Self {
            ytdlp: bin_dir.join("yt-dlp.exe"),
            ffmpeg: bin_dir.join("ffmpeg.exe"),
            aria2c: bin_dir.join("aria2c.exe"),
            bin_dir,
        }
    }

    /// Çalışan ikilinin yanındaki `bin/` veya çalışma dizinindeki `bin/` klasörünü çözer.
    pub fn resolve_default() -> Self {
        // exe yanındaki bin/ → üst klasörler (target/release/ içinden çalıştırınca proje kökü)
        // → çalışma dizini → %LOCALAPPDATA%\ForkDownloader\bin. Hiçbiri yoksa eksik araçlar
        // %LOCALAPPDATA% altına indirilir (MSI ile kurulan exe klasörü yazılabilir olmayabilir).
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        if let Some(dir) = &exe_dir {
            for ancestor in dir.ancestors().take(4) {
                let candidate = ancestor.join("bin");
                if candidate.join("yt-dlp.exe").is_file() {
                    return Self::from_bin_dir(candidate);
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            let candidate = cwd.join("bin");
            if candidate.join("yt-dlp.exe").is_file() {
                return Self::from_bin_dir(candidate);
            }
        }
        let _ = exe_dir;
        Self::from_bin_dir(crate::engine::app_data_dir().join("bin"))
    }

    pub fn check_status(&self) -> BinaryStatus {
        BinaryStatus {
            bin_dir: self.bin_dir.clone(),
            yt_dlp_found: self.ytdlp.is_file(),
            ffmpeg_found: self.ffmpeg.is_file(),
            aria2c_found: self.aria2c.is_file(),
        }
    }
}

/// Arka planda sessizce `yt-dlp --update-to <channel>` çalıştırır.
pub async fn self_update_ytdlp(paths: &BinaryPaths, channel: ReleaseChannel) -> Result<String> {
    if !paths.ytdlp.is_file() {
        bail!("yt-dlp.exe bulunamadı");
    }

    let output = hidden_command(&paths.ytdlp)
        .args(["--update-to", channel.update_target()])
        .output()
        .await
        .context("yt-dlp güncelleme komutu çalıştırılamadı")?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        info!(channel = ?channel, summary = %stdout, "yt-dlp güncelleme kontrolü tamamlandı");
        Ok(if stdout.is_empty() {
            "yt-dlp güncel".to_string()
        } else {
            stdout
        })
    } else {
        warn!(%stderr, "yt-dlp -U başarısız");
        bail!("yt-dlp güncellenemedi: {stderr}");
    }
}

/// Eksik `yt-dlp.exe`, `ffmpeg.exe` ve `aria2c.exe` araçlarını `bin/` klasörüne indirir.
pub async fn download_missing_binaries(
    paths: &BinaryPaths,
    channel: ReleaseChannel,
    on_status: impl Fn(String) + Send + Sync + 'static,
) -> Result<BinaryStatus> {
    tokio::fs::create_dir_all(&paths.bin_dir)
        .await
        .with_context(|| format!("bin klasörü oluşturulamadı: {}", paths.bin_dir.display()))?;

    let client = reqwest::Client::builder()
        .user_agent("ForkDownloader/0.2 (Windows)")
        .build()
        .context("HTTP istemcisi oluşturulamadı")?;

    if !paths.ytdlp.is_file() {
        on_status("yt-dlp.exe indiriliyor...".to_string());
        download_file(&client, channel.download_url(), &paths.ytdlp).await?;
    }

    if !paths.ffmpeg.is_file() {
        on_status("ffmpeg.exe paketi indiriliyor...".to_string());
        let zip_bytes = download_bytes(&client, FFMPEG_ZIP_URL).await?;
        on_status("ffmpeg.exe arşivden çıkarılıyor...".to_string());
        let bin_dir = paths.bin_dir.clone();
        tokio::task::spawn_blocking(move || {
            extract_executables_from_zip(&zip_bytes, &bin_dir, &["ffmpeg.exe", "ffprobe.exe"])
        })
        .await
        .context("ffmpeg çıkarma görevi başarısız")??;
    }

    if !paths.aria2c.is_file() {
        on_status("aria2c.exe sürümü sorgulanıyor...".to_string());
        let aria2_url = resolve_aria2_win64_zip_url(&client).await?;
        on_status("aria2c.exe indiriliyor...".to_string());
        let zip_bytes = download_bytes(&client, &aria2_url).await?;
        on_status("aria2c.exe arşivden çıkarılıyor...".to_string());
        let bin_dir = paths.bin_dir.clone();
        tokio::task::spawn_blocking(move || {
            extract_executables_from_zip(&zip_bytes, &bin_dir, &["aria2c.exe"])
        })
        .await
        .context("aria2c çıkarma görevi başarısız")??;
    }

    Ok(paths.check_status())
}

async fn download_file(client: &reqwest::Client, url: &str, dest: &Path) -> Result<()> {
    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("İndirme isteği başarısız: {url}"))?
        .error_for_status()
        .with_context(|| format!("HTTP hata yanıtı: {url}"))?;

    let tmp_path = dest.with_extension("download");
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .with_context(|| format!("Geçici dosya açılamadı: {}", tmp_path.display()))?;

    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let data = chunk.context("Akış okuma hatası")?;
        file.write_all(&data).await.context("Dosyaya yazma hatası")?;
    }
    file.flush().await?;
    drop(file);

    tokio::fs::rename(&tmp_path, dest)
        .await
        .with_context(|| format!("Dosya taşınamadı: {}", dest.display()))?;
    Ok(())
}

async fn download_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let bytes = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Arşiv indirilemedi: {url}"))?
        .error_for_status()
        .with_context(|| format!("HTTP hata yanıtı: {url}"))?
        .bytes()
        .await
        .context("Arşiv gövdesi okunamadı")?;
    Ok(bytes.to_vec())
}

async fn resolve_aria2_win64_zip_url(client: &reqwest::Client) -> Result<String> {
    let release: Value = client
        .get(ARIA2_API_URL)
        .send()
        .await
        .context("aria2 GitHub API isteği başarısız")?
        .error_for_status()
        .context("aria2 GitHub API HTTP hatası")?
        .json()
        .await
        .context("aria2 JSON yanıtı çözümlenemedi")?;

    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .context("aria2 sürüm varlıkları bulunamadı")?;

    for asset in assets {
        let name = asset.get("name").and_then(Value::as_str).unwrap_or("");
        if name.contains("win-64bit") && name.ends_with(".zip")
            && let Some(url) = asset.get("browser_download_url").and_then(Value::as_str)
        {
            return Ok(url.to_string());
        }
    }

    bail!("aria2 için Windows 64-bit zip paketi bulunamadı")
}

fn extract_executables_from_zip(
    zip_bytes: &[u8],
    dest_dir: &Path,
    target_names: &[&str],
) -> Result<()> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader).context("Zip arşivi açılamadı")?;
    let mut extracted = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("Zip girdisi okunamadı")?;
        if entry.is_dir() {
            continue;
        }
        let Some(file_name) = Path::new(entry.name())
            .file_name()
            .and_then(|n| n.to_str())
        else {
            continue;
        };

        if target_names.iter().any(|target| target.eq_ignore_ascii_case(file_name)) {
            let out_path = dest_dir.join(file_name);
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            std::fs::write(&out_path, &buf)
                .with_context(|| format!("Çıkarılan dosya yazılamadı: {}", out_path.display()))?;
            extracted += 1;
        }
    }

    if extracted == 0 {
        bail!("Zip arşivinde beklenen çalıştırılabilir dosya bulunamadı");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{BinaryPaths, ReleaseChannel};
    use std::path::PathBuf;

    #[test]
    fn binary_status_reports_missing_in_empty_dir() {
        let paths = BinaryPaths::from_bin_dir(PathBuf::from("non_existent_bin_dir_for_test"));
        let status = paths.check_status();
        assert!(!status.yt_dlp_found);
        assert!(!status.ffmpeg_found);
        assert!(!status.aria2c_found);
        assert!(!status.all_ready());
        assert_eq!(status.ready_count(), 0);
    }

    #[test]
    fn release_channel_maps_update_targets() {
        assert_eq!(ReleaseChannel::Stable.update_target(), "stable");
        assert_eq!(ReleaseChannel::Nightly.update_target(), "nightly");
    }
}
