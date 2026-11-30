pub mod ffmpeg;
pub mod nfo;
pub mod potoken;
pub mod queue;
pub mod storyboard;
pub mod updater;
pub mod whisper;
pub mod ytdlp;

use anyhow::{Context as _, Result};
use futures_util::StreamExt as _;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt as _;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Windows'ta konsol penceresi açmadan arka plan `tokio::process::Command` oluşturur.
pub(crate) fn hidden_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Kullanıcıya ait yazılabilir uygulama veri klasörü (`%LOCALAPPDATA%\ForkDownloader`).
pub fn app_data_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(local).join("ForkDownloader");
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".forkdownloader")
}

pub(crate) fn http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("forkdownloader/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .build()?)
}

/// Dosyayı `.part` uzantısıyla akış halinde indirir, bitince yerine taşır.
/// `progress(indirilen, toplam)` yaklaşık her %1'de bir çağrılır.
pub(crate) async fn download_with_progress(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    progress: impl Fn(u64, Option<u64>),
) -> Result<()> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let resp = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("İndirilemedi: {url}"))?
        .error_for_status()
        .with_context(|| format!("Sunucu hata döndürdü: {url}"))?;
    let total = resp.content_length();
    let part = dest.with_extension("part");
    let mut file = tokio::fs::File::create(&part).await?;
    let mut stream = resp.bytes_stream();
    let mut done = 0u64;
    let mut last_reported = 0u64;
    let step = total.map(|t| (t / 100).max(1)).unwrap_or(1 << 20);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("İndirme bağlantısı koptu")?;
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        if done - last_reported >= step {
            last_reported = done;
            progress(done, total);
        }
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&part, dest).await?;
    progress(done, total);
    Ok(())
}

/// Yüzde metni: `"%42"` veya bilinmiyorsa indirilen boyut.
pub(crate) fn progress_text(done: u64, total: Option<u64>) -> String {
    match total {
        Some(t) if t > 0 => format!("%{}", (done * 100 / t).min(100)),
        _ => queue::format_bytes(done),
    }
}
