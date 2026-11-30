//! İndirme sonrası yerel transkript: `whisper.cpp` (`whisper-cli.exe`) + ggml modelleri.
//!
//! İkili GitHub'daki `ggml-org/whisper.cpp` sürümlerinden, model Hugging Face'ten indirilir.
//! Video önce FFmpeg ile 16 kHz mono WAV'a çevrilir, ardından transkript medya dosyasının
//! yanına `<ad>.srt` / `<ad>.txt` olarak yazılır.

use crate::engine::{app_data_dir, download_with_progress, hidden_command, http_client, progress_text};
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Transkript çıktı biçimi.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranscriptFormat {
    #[default]
    Srt,
    Txt,
}

impl TranscriptFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Txt => "txt",
        }
    }
}

/// Seçilebilir ggml modelleri ve yaklaşık indirme boyutları.
pub const WHISPER_MODELS: &[(&str, &str)] = &[
    ("tiny", "75 MB"),
    ("base", "142 MB"),
    ("small", "466 MB"),
    ("medium", "1.5 GB"),
];

/// Seçilebilir diller (`auto` = otomatik algıla).
pub const WHISPER_LANGUAGES: &[(&str, &str)] =
    &[("auto", "Otomatik"), ("tr", "Türkçe"), ("en", "İngilizce")];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WhisperConfig {
    pub enabled: bool,
    pub model: String,
    /// Eski sürümler `null` yazabiliyordu; ayarların tamamı kaybolmasın diye tolere edilir.
    #[serde(deserialize_with = "null_as_auto")]
    pub language: String,
    pub format: TranscriptFormat,
}

fn null_as_auto<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_else(|| "auto".to_string()))
}

impl Default for WhisperConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model: "base".to_string(),
            language: "auto".to_string(),
            format: TranscriptFormat::Srt,
        }
    }
}

impl WhisperConfig {
    fn model_name(&self) -> &str {
        WHISPER_MODELS
            .iter()
            .map(|(m, _)| *m)
            .find(|m| *m == self.model)
            .unwrap_or("base")
    }
}

pub fn whisper_cli_path(bin_dir: &Path) -> PathBuf {
    bin_dir.join("whisper").join("whisper-cli.exe")
}

pub fn model_path(model: &str) -> PathBuf {
    app_data_dir().join("models").join(format!("ggml-{model}.bin"))
}

/// İkili ve seçili model indirilmiş mi?
pub fn is_ready(bin_dir: &Path, config: &WhisperConfig) -> bool {
    whisper_cli_path(bin_dir).is_file() && model_path(config.model_name()).is_file()
}

/// Eksik olan `whisper-cli.exe` (+ DLL'ler) ve seçili modeli indirir.
pub async fn install(
    bin_dir: &Path,
    config: &WhisperConfig,
    progress: impl Fn(String) + Send + Sync,
) -> Result<()> {
    let client = http_client()?;
    let cli = whisper_cli_path(bin_dir);
    if !cli.is_file() {
        progress("whisper.cpp indiriliyor...".to_string());
        let url = resolve_whisper_zip_url(&client).await?;
        let bytes = client
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
            .context("whisper.cpp arşivi indirilemedi")?
            .to_vec();
        let target = cli.parent().map(Path::to_path_buf).unwrap_or_default();
        tokio::task::spawn_blocking(move || extract_whisper_zip(&bytes, &target)).await??;
        if !cli.is_file() {
            bail!("whisper-cli.exe arşivde bulunamadı");
        }
    }

    let model = config.model_name().to_string();
    let model_file = model_path(&model);
    if !model_file.is_file() {
        let url = format!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-{model}.bin"
        );
        download_with_progress(&client, &url, &model_file, |done, total| {
            progress(format!("{model} modeli indiriliyor {}", progress_text(done, total)));
        })
        .await?;
    }
    Ok(())
}

/// En güncel `whisper-bin-x64.zip` (CPU) sürüm dosyasını bulur.
async fn resolve_whisper_zip_url(client: &reqwest::Client) -> Result<String> {
    let releases: Value = client
        .get("https://api.github.com/repos/ggml-org/whisper.cpp/releases?per_page=15")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    releases
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|r| r.get("assets").and_then(Value::as_array).into_iter().flatten())
        .find(|a| a.get("name").and_then(Value::as_str) == Some("whisper-bin-x64.zip"))
        .and_then(|a| a.get("browser_download_url").and_then(Value::as_str))
        .map(str::to_string)
        .context("whisper.cpp için Windows x64 sürümü bulunamadı")
}

/// Arşivden yalnızca `whisper-cli.exe` ve DLL'leri düz biçimde çıkarır.
fn extract_whisper_zip(bytes: &[u8], target: &Path) -> Result<()> {
    std::fs::create_dir_all(target)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).context("whisper.cpp arşivi açılamadı")?;
    for idx in 0..archive.len() {
        let mut file = archive.by_index(idx)?;
        let Some(name) = file
            .enclosed_name()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if file.is_dir() || !(lower == "whisper-cli.exe" || lower.ends_with(".dll")) {
            continue;
        }
        let mut out = std::fs::File::create(target.join(&name))?;
        std::io::copy(&mut file, &mut out)?;
    }
    Ok(())
}

/// `whisper-cli` argümanları.
pub fn build_whisper_args(
    wav: &Path,
    out_base: &Path,
    model: &Path,
    config: &WhisperConfig,
    threads: usize,
) -> Vec<String> {
    let lang = if config.language.trim().is_empty() {
        "auto".to_string()
    } else {
        config.language.trim().to_string()
    };
    vec![
        "-m".to_string(),
        model.to_string_lossy().into_owned(),
        "-f".to_string(),
        wav.to_string_lossy().into_owned(),
        "-l".to_string(),
        lang,
        "-t".to_string(),
        threads.to_string(),
        "-np".to_string(),
        format!("-o{}", config.format.as_str()),
        "-of".to_string(),
        out_base.to_string_lossy().into_owned(),
    ]
}

/// Medya dosyasından transkript üretir ve çıktı yolunu döndürür.
pub async fn generate_transcript(
    media_path: &Path,
    ffmpeg_path: &Path,
    bin_dir: &Path,
    config: &WhisperConfig,
) -> Result<PathBuf> {
    let cli = whisper_cli_path(bin_dir);
    let model = model_path(config.model_name());
    if !cli.is_file() || !model.is_file() {
        bail!("Whisper kurulu değil (Ayarlar → Transkript)");
    }
    if !ffmpeg_path.is_file() {
        bail!("Transkript için ffmpeg gerekli");
    }

    let wav = std::env::temp_dir().join(format!(
        "forkdl-whisper-{}-{}.wav",
        std::process::id(),
        media_path
            .file_stem()
            .map(|s| s.to_string_lossy().chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect::<String>())
            .unwrap_or_default()
    ));
    let status = hidden_command(ffmpeg_path)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(media_path)
        .args(["-vn", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(&wav)
        .status()
        .await
        .context("ffmpeg çalıştırılamadı")?;
    if !status.success() {
        let _ = tokio::fs::remove_file(&wav).await;
        bail!("Ses WAV'a dönüştürülemedi");
    }

    let out_base = media_path.with_extension("");
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 8))
        .unwrap_or(4);
    let args = build_whisper_args(&wav, &out_base, &model, config, threads);
    let output = hidden_command(&cli)
        .args(&args)
        .current_dir(cli.parent().unwrap_or(bin_dir))
        .output()
        .await
        .context("whisper-cli çalıştırılamadı");
    let _ = tokio::fs::remove_file(&wav).await;
    let output = output?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("bilinmeyen hata");
        bail!("Transkript başarısız: {last}");
    }

    let out = PathBuf::from(format!(
        "{}.{}",
        out_base.to_string_lossy(),
        config.format.as_str()
    ));
    if !out.is_file() {
        bail!("Transkript dosyası oluşmadı");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{TranscriptFormat, WhisperConfig, build_whisper_args};
    use std::path::Path;

    #[test]
    fn builds_whisper_cpp_cli_args() {
        let cfg = WhisperConfig {
            enabled: true,
            model: "small".to_string(),
            language: "tr".to_string(),
            format: TranscriptFormat::Srt,
        };
        let args = build_whisper_args(
            Path::new("a.wav"),
            Path::new("downloads/video"),
            Path::new("ggml-small.bin"),
            &cfg,
            4,
        );
        assert!(args.contains(&"-osrt".to_string()));
        assert!(args.windows(2).any(|w| w[0] == "-l" && w[1] == "tr"));
        assert!(args.windows(2).any(|w| w[0] == "-of" && w[1] == "downloads/video"));
    }

    #[test]
    fn old_settings_without_new_fields_still_deserialize() {
        let cfg: WhisperConfig =
            serde_json::from_str(r#"{"enabled":true,"model":"small","language":"tr","format":"Txt","binary_path":null}"#)
                .expect("old config");
        assert!(cfg.enabled);
        assert_eq!(cfg.format, TranscriptFormat::Txt);
        let cfg: WhisperConfig =
            serde_json::from_str(r#"{"enabled":false,"language":null}"#).expect("null language");
        assert_eq!(cfg.language, "auto");
    }
}
