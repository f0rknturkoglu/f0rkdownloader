use crate::engine::hidden_command;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tracing::debug;

/// FFmpeg donanım hızlandırmalı video kodlayıcı seçimi.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuEncoder {
    #[default]
    Auto,
    Nvenc,
    Amf,
    Qsv,
    Cpu,
}

impl GpuEncoder {
    pub const ALL: &'static [Self] = &[Self::Auto, Self::Nvenc, Self::Amf, Self::Qsv, Self::Cpu];

    #[allow(dead_code)]
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Auto => "Otomatik (Önerilen)",
            Self::Nvenc => "NVIDIA NVENC",
            Self::Amf => "AMD AMF",
            Self::Qsv => "Intel QSV",
            Self::Cpu => "Yazılım (CPU)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Auto => "Oto",
            Self::Nvenc => "NVENC",
            Self::Amf => "AMF",
            Self::Qsv => "QSV",
            Self::Cpu => "CPU",
        }
    }

    /// Seçili kodlayıcıya göre `ffmpeg` video kodlama argümanlarını üretir.
    #[allow(dead_code)]
    pub fn video_encoder_args(&self) -> Vec<&'static str> {
        match self {
            Self::Auto => vec!["-c:v", "copy"],
            Self::Nvenc => vec!["-hwaccel", "cuda", "-c:v", "h264_nvenc", "-preset", "p4"],
            Self::Amf => vec!["-c:v", "h264_amf", "-quality", "balanced"],
            Self::Qsv => vec!["-hwaccel", "qsv", "-c:v", "h264_qsv"],
            Self::Cpu => vec!["-c:v", "libx264", "-preset", "medium"],
        }
    }

    /// `yt-dlp --postprocessor-args` için yalnızca yeniden kodlama gerektiren donanım hızlandırma
    /// argümanını üretir; `Auto` veya `Cpu` durumunda kayıpsız birleştirme (`copy`) korunur.
    pub fn ytdlp_postprocessor_args(&self) -> Option<String> {
        match self {
            // Yalnızca birleştirme (Merger) çıktısına uygulanır; `ffmpeg:` tüm post-processor'lara
            // (ses çıkarma, kapak gömme, metadata) yayılıp onları bozuyordu. `-hwaccel` bir girdi
            // seçeneği olduğundan çıktı argümanı olarak verilemez.
            Self::Nvenc => Some("Merger+ffmpeg_o:-c:v h264_nvenc -preset p4 -c:a copy".to_string()),
            Self::Amf => Some("Merger+ffmpeg_o:-c:v h264_amf -quality balanced -c:a copy".to_string()),
            Self::Qsv => Some("Merger+ffmpeg_o:-c:v h264_qsv -c:a copy".to_string()),
            Self::Auto | Self::Cpu => None,
        }
    }
}

/// `ffmpeg -hide_banner -encoders` çıktısından desteklenen en uygun GPU kodlayıcıyı çıkarır.
pub fn parse_encoders_output(stdout: &str) -> GpuEncoder {
    if stdout.contains("h264_nvenc") {
        GpuEncoder::Nvenc
    } else if stdout.contains("h264_amf") {
        GpuEncoder::Amf
    } else if stdout.contains("h264_qsv") {
        GpuEncoder::Qsv
    } else {
        GpuEncoder::Cpu
    }
}

/// Kullanıcı `Auto` seçtiyse algılanan donanım kodlayıcıya çözümler; aksi halde kullanıcı seçimini korur.
pub fn resolve_effective_encoder(
    selected: GpuEncoder,
    detected: Option<GpuEncoder>,
) -> GpuEncoder {
    match selected {
        GpuEncoder::Auto => detected.unwrap_or(GpuEncoder::Cpu),
        other => other,
    }
}

/// `ffmpeg.exe -hide_banner -encoders` çalıştırarak sistemdeki GPU kodlayıcıyı algılar.
pub async fn detect_gpu_encoder(ffmpeg_path: &Path) -> GpuEncoder {
    if !ffmpeg_path.is_file() {
        return GpuEncoder::Cpu;
    }

    let output = hidden_command(ffmpeg_path)
        .args(["-hide_banner", "-encoders"])
        .output()
        .await;

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let detected = parse_encoders_output(&stdout);
            debug!(?detected, "FFmpeg GPU taraması tamamlandı");
            detected
        }
        Ok(out) => {
            debug!(code = ?out.status.code(), "FFmpeg -encoders başarısız, CPU kullanılacak");
            GpuEncoder::Cpu
        }
        Err(err) => {
            debug!(%err, "FFmpeg başlatılamadı, CPU kullanılacak");
            GpuEncoder::Cpu
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        GpuEncoder, parse_encoders_output, resolve_effective_encoder,
    };

    #[test]
    fn encoder_args_match_expected_codecs() {
        assert!(GpuEncoder::Nvenc.video_encoder_args().contains(&"h264_nvenc"));
        assert!(GpuEncoder::Amf.video_encoder_args().contains(&"h264_amf"));
        assert!(GpuEncoder::Qsv.video_encoder_args().contains(&"h264_qsv"));
        assert!(GpuEncoder::Cpu.video_encoder_args().contains(&"libx264"));
        assert!(GpuEncoder::Auto.video_encoder_args().contains(&"copy"));
    }

    #[test]
    fn parses_nvidia_amd_intel_and_cpu_from_ffmpeg_output() {
        let nvenc_out = " V..... h264_nvenc NVIDIA NVENC H.264 encoder\n V..... h264_qsv";
        assert_eq!(parse_encoders_output(nvenc_out), GpuEncoder::Nvenc);

        let amf_out = " V..... h264_amf AMD AMF H.264 Encoder\n";
        assert_eq!(parse_encoders_output(amf_out), GpuEncoder::Amf);

        let qsv_out = " V..... h264_qsv H.264 / AVC / MPEG-4 AVC (Intel Quick Sync Video)\n";
        assert_eq!(parse_encoders_output(qsv_out), GpuEncoder::Qsv);

        let cpu_only = " V..... libx264 libx264 H.264 / AVC\n";
        assert_eq!(parse_encoders_output(cpu_only), GpuEncoder::Cpu);
    }

    #[test]
    fn resolves_auto_encoder_to_detected_gpu_and_formats_pp_args() {
        assert_eq!(
            resolve_effective_encoder(GpuEncoder::Auto, Some(GpuEncoder::Nvenc)),
            GpuEncoder::Nvenc
        );
        assert_eq!(
            resolve_effective_encoder(GpuEncoder::Auto, None),
            GpuEncoder::Cpu
        );
        assert_eq!(
            resolve_effective_encoder(GpuEncoder::Amf, Some(GpuEncoder::Nvenc)),
            GpuEncoder::Amf
        );

        assert!(
            GpuEncoder::Nvenc
                .ytdlp_postprocessor_args()
                .expect("nvenc args")
                .contains("h264_nvenc")
        );
        assert!(GpuEncoder::Auto.ytdlp_postprocessor_args().is_none());
        assert!(GpuEncoder::Cpu.ytdlp_postprocessor_args().is_none());
    }
}
