use crate::engine::hidden_command;
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Yerel Whisper transkript çıktı biçimi.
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

/// Altyazısız videolar için opsiyonel `faster-whisper` post-processor ayarları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhisperConfig {
    pub enabled: bool,
    pub model: String,
    pub language: Option<String>,
    pub format: TranscriptFormat,
    pub binary_path: Option<PathBuf>,
}

impl Default for WhisperConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model: "small".to_string(),
            language: Some("tr".to_string()),
            format: TranscriptFormat::Srt,
            binary_path: None,
        }
    }
}

/// `faster-whisper` CLI çağrısı için argüman listesini oluşturur.
pub fn build_whisper_args(media_path: &Path, config: &WhisperConfig) -> Vec<String> {
    let mut args = vec![
        media_path.to_string_lossy().into_owned(),
        "--model".to_string(),
        config.model.clone(),
        "--output_format".to_string(),
        config.format.as_str().to_string(),
    ];

    if let Some(lang) = &config.language
        && !lang.trim().is_empty()
    {
        args.push("--language".to_string());
        args.push(lang.trim().to_string());
    }

    if let Some(parent) = media_path.parent() {
        args.push("--output_dir".to_string());
        args.push(parent.to_string_lossy().into_owned());
    }

    args
}

/// İndirme sonrası yerel `faster-whisper` CLI çağrısı için post-processing kancası.
pub async fn generate_transcript(media_path: &Path, config: &WhisperConfig) -> Result<PathBuf> {
    if !config.enabled {
        bail!("Yerel Whisper transkripti devre dışı");
    }

    let binary = config
        .binary_path
        .clone()
        .unwrap_or_else(|| PathBuf::from("faster-whisper-xxl.exe"));

    let args = build_whisper_args(media_path, config);
    let output = hidden_command(&binary)
        .args(&args)
        .output()
        .await
        .with_context(|| format!("Whisper ikilisi çalıştırılamadı: {}", binary.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Whisper transkripti başarısız oldu: {}", stderr.trim());
    }

    Ok(media_path.with_extension(config.format.as_str()))
}

#[cfg(test)]
mod tests {
    use super::{TranscriptFormat, WhisperConfig, build_whisper_args};
    use std::path::Path;

    #[test]
    fn builds_faster_whisper_cli_args() {
        let cfg = WhisperConfig {
            enabled: true,
            model: "medium".to_string(),
            language: Some("tr".to_string()),
            format: TranscriptFormat::Srt,
            binary_path: None,
        };
        let args = build_whisper_args(Path::new("downloads/video.mp4"), &cfg);
        assert!(args.contains(&"medium".to_string()));
        assert!(args.contains(&"srt".to_string()));
        assert!(args.contains(&"tr".to_string()));
    }
}
