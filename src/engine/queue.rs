use crate::engine::hidden_command;
use crate::engine::ytdlp::{
    DownloadRequest, DownloadStatus, ProgressUpdate, build_download_args,
    parse_output_filepath_line, parse_progress_line,
};
use crate::state::AppEvent;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::sync::{Semaphore, mpsc, watch};
use tracing::{debug, error, warn};

/// Tek bir indirme görevinin UI ve motor tarafındaki durumu.
#[derive(Debug, Clone)]
pub struct QueueItem {
    pub id: u64,
    pub title: String,
    pub channel: String,
    pub request: DownloadRequest,
    pub status: DownloadStatus,
    pub percent: f32,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_seconds: Option<u64>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub stage_note: Option<String>,
    pub error_message: Option<String>,
}

impl QueueItem {
    pub fn from_request(id: u64, request: DownloadRequest) -> Self {
        let title = request
            .title_hint
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| request.url.clone());
        let channel = request
            .channel_hint
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "YouTube".to_string());

        Self {
            id,
            title,
            channel,
            request,
            status: DownloadStatus::Queued,
            percent: 0.0,
            speed_bytes_per_sec: None,
            eta_seconds: None,
            downloaded_bytes: None,
            total_bytes: None,
            stage_note: None,
            error_message: None,
        }
    }

    pub fn apply_progress(&mut self, update: &ProgressUpdate) {
        self.status = update.status;
        if let Some(p) = update.percent {
            self.percent = p;
        }
        if update.speed_bytes_per_sec.is_some() {
            self.speed_bytes_per_sec = update.speed_bytes_per_sec;
        }
        if update.eta_seconds.is_some() {
            self.eta_seconds = update.eta_seconds;
        }
        if update.downloaded_bytes.is_some() {
            self.downloaded_bytes = update.downloaded_bytes;
        }
        if update.total_bytes.is_some() {
            self.total_bytes = update.total_bytes;
        }
        if update.stage_note.is_some() {
            self.stage_note = update.stage_note.clone();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskSignal {
    Running,
    Paused,
    Cancelled,
}

/// Paralel indirme kuyruğunu (`yt-dlp` süreçleri, duraklatma, devam ve iptal) yönetir.
#[derive(Clone)]
pub struct QueueManager {
    semaphore: Arc<Semaphore>,
    max_concurrent: usize,
    controls: Arc<Mutex<HashMap<u64, watch::Sender<TaskSignal>>>>,
}

impl QueueManager {
    pub fn new(max_concurrent: usize) -> Self {
        let clamped = max_concurrent.clamp(1, 8);
        Self {
            semaphore: Arc::new(Semaphore::new(clamped)),
            max_concurrent: clamped,
            controls: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Eşzamanlı indirme limitini, bekleyen ve çalışan görevleri bozmadan değiştirir.
    /// Semafor yeniden oluşturulmaz: sırada bekleyenler eski limite takılı kalıyordu.
    pub fn set_max_concurrent(&mut self, max_concurrent: usize, handle: &tokio::runtime::Handle) {
        let clamped = max_concurrent.clamp(1, 8);
        let old = self.max_concurrent;
        self.max_concurrent = clamped;
        if clamped > old {
            self.semaphore.add_permits(clamped - old);
        } else if clamped < old {
            // Çalışan indirmeleri kesmeden, izinler serbest kaldıkça fazlasını geri al.
            let semaphore = Arc::clone(&self.semaphore);
            let diff = (old - clamped) as u32;
            handle.spawn(async move {
                if let Ok(permits) = semaphore.acquire_many_owned(diff).await {
                    permits.forget();
                }
            });
        }
    }

    pub fn start_task(
        &self,
        task_id: u64,
        ytdlp_path: PathBuf,
        request: DownloadRequest,
        event_tx: mpsc::UnboundedSender<AppEvent>,
        tokio_handle: &tokio::runtime::Handle,
    ) {
        let (signal_tx, mut signal_rx) = watch::channel(TaskSignal::Running);
        if let Ok(mut guard) = self.controls.lock() {
            guard.insert(task_id, signal_tx);
        }

        let semaphore = Arc::clone(&self.semaphore);
        let controls = Arc::clone(&self.controls);

        tokio_handle.spawn(async move {
            let permit = tokio::select! {
                res = semaphore.acquire_owned() => match res {
                    Ok(p) => Some(p),
                    Err(_) => None,
                },
                _ = wait_for_stop(&mut signal_rx) => None,
            };

            let signal_now = *signal_rx.borrow();
            if signal_now != TaskSignal::Running || permit.is_none() {
                let status = match signal_now {
                    TaskSignal::Paused => DownloadStatus::Paused,
                    _ => DownloadStatus::Cancelled,
                };
                cleanup_control(&controls, task_id);
                let _ = event_tx.send(AppEvent::DownloadFinished {
                    task_id,
                    status,
                    output_file: None,
                    error: None,
                });
                return;
            }
            let _permit = permit;

            if !ytdlp_path.is_file() {
                cleanup_control(&controls, task_id);
                let _ = event_tx.send(AppEvent::DownloadFinished {
                    task_id,
                    status: DownloadStatus::Failed,
                    output_file: None,
                    error: Some(format!(
                        "yt-dlp.exe bulunamadı ({}). Ayarlar'dan indirin.",
                        ytdlp_path.display()
                    )),
                });
                return;
            }

            if let Err(err) = tokio::fs::create_dir_all(&request.output_dir).await {
                cleanup_control(&controls, task_id);
                let _ = event_tx.send(AppEvent::DownloadFinished {
                    task_id,
                    status: DownloadStatus::Failed,
                    output_file: None,
                    error: Some(format!("Çıktı klasörü oluşturulamadı: {err}")),
                });
                return;
            }

            let _ = event_tx.send(AppEvent::DownloadProgress(ProgressUpdate {
                task_id,
                status: DownloadStatus::Downloading,
                percent: None,
                speed_bytes_per_sec: None,
                eta_seconds: None,
                downloaded_bytes: None,
                total_bytes: None,
                stage_note: Some("Başlatılıyor...".to_string()),
            }));

            let args = build_download_args(&request);
            debug!(task_id, ?args, "yt-dlp indirme süreci başlatılıyor");

            let mut cmd = hidden_command(&ytdlp_path);
            cmd.args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(err) => {
                    cleanup_control(&controls, task_id);
                    let _ = event_tx.send(AppEvent::DownloadFinished {
                        task_id,
                        status: DownloadStatus::Failed,
                        output_file: None,
                        error: Some(format!("yt-dlp çalıştırılamadı: {err}")),
                    });
                    return;
                }
            };
            // Uygulama kapanırsa yarım kalan yt-dlp/ffmpeg süreçleri yetim kalmasın.
            #[cfg(windows)]
            crate::system::win::bind_child_to_app(&child);

            let stdout = child.stdout.take();
            let stderr = child.stderr.take();

            let last_stderr: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
            let captured_output_file: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
            let stdout_tx = event_tx.clone();
            let stdout_file_buf = Arc::clone(&captured_output_file);
            let stdout_task = stdout.map(|out| {
                tokio::spawn(async move {
                    let mut lines = BufReader::new(out).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if let Some(path) = parse_output_filepath_line(&line)
                            && let Ok(mut g) = stdout_file_buf.lock()
                        {
                            *g = Some(path);
                            continue;
                        }
                        if let Some(update) = parse_progress_line(task_id, &line) {
                            let _ = stdout_tx.send(AppEvent::DownloadProgress(update));
                        }
                    }
                })
            });

            let stderr_buf = Arc::clone(&last_stderr);
            let stderr_task = stderr.map(|err_stream| {
                tokio::spawn(async move {
                    let mut lines = BufReader::new(err_stream).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        let trimmed = line.trim();
                        if !trimmed.is_empty() {
                            warn!(task_id, stderr = trimmed, "yt-dlp stderr");
                            if let Ok(mut g) = stderr_buf.lock() {
                                *g = Some(trimmed.to_string());
                            }
                        }
                    }
                })
            });

            let final_status = tokio::select! {
                exit = child.wait() => {
                    match exit {
                        Ok(status) if status.success() => (DownloadStatus::Completed, None),
                        Ok(status) => {
                            let detail = last_stderr
                                .lock()
                                .ok()
                                .and_then(|g| g.clone())
                                .unwrap_or_else(|| format!("Çıkış kodu: {:?}", status.code()));
                            (DownloadStatus::Failed, Some(detail))
                        }
                        Err(err) => (DownloadStatus::Failed, Some(err.to_string())),
                    }
                }
                stop_sig = wait_for_stop(&mut signal_rx) => {
                    if let Err(err) = child.kill().await {
                        error!(task_id, %err, "yt-dlp süreci sonlandırılamadı");
                    }
                    let _ = child.wait().await;
                    match stop_sig {
                        TaskSignal::Paused => (DownloadStatus::Paused, None),
                        _ => (DownloadStatus::Cancelled, None),
                    }
                }
            };

            if let Some(t) = stdout_task {
                let _ = t.await;
            }
            if let Some(t) = stderr_task {
                let _ = t.await;
            }

            cleanup_control(&controls, task_id);
            let output_file = captured_output_file.lock().ok().and_then(|g| g.clone());
            let _ = event_tx.send(AppEvent::DownloadFinished {
                task_id,
                status: final_status.0,
                output_file,
                error: final_status.1,
            });
        });
    }

    pub fn pause_task(&self, task_id: u64) {
        if let Ok(guard) = self.controls.lock()
            && let Some(tx) = guard.get(&task_id)
        {
            let _ = tx.send(TaskSignal::Paused);
        }
    }

    pub fn cancel_task(&self, task_id: u64) {
        if let Ok(guard) = self.controls.lock()
            && let Some(tx) = guard.get(&task_id)
        {
            let _ = tx.send(TaskSignal::Cancelled);
        }
    }

    pub fn is_tracked(&self, task_id: u64) -> bool {
        self.controls
            .lock()
            .map(|guard| guard.contains_key(&task_id))
            .unwrap_or(false)
    }
}

fn cleanup_control(controls: &Arc<Mutex<HashMap<u64, watch::Sender<TaskSignal>>>>, task_id: u64) {
    if let Ok(mut guard) = controls.lock() {
        guard.remove(&task_id);
    }
}

async fn wait_for_stop(rx: &mut watch::Receiver<TaskSignal>) -> TaskSignal {
    loop {
        let current = *rx.borrow();
        if current != TaskSignal::Running {
            return current;
        }
        if rx.changed().await.is_err() {
            return TaskSignal::Cancelled;
        }
    }
}

/// Bayt değerini okunabilir metne (`KB`, `MB`, `GB`) çevirir.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Hız değerini (`MB/s`, `KB/s`) olarak biçimlendirir.
pub fn format_speed(bytes_per_sec: Option<u64>) -> String {
    match bytes_per_sec {
        Some(bps) if bps > 0 => format!("{}/s", format_bytes(bps)),
        _ => "—".to_string(),
    }
}

/// Kalan süreyi (`ss:dd:sn` veya `dd:sn`) biçimlendirir.
pub fn format_eta(seconds: Option<u64>) -> String {
    match seconds {
        Some(secs) => format_duration(secs),
        None => "—".to_string(),
    }
}

/// Saniyeyi `HH:MM:SS` veya `MM:SS` olarak biçimlendirir.
pub fn format_duration(total_seconds: u64) -> String {
    let hrs = total_seconds / 3600;
    let mins = (total_seconds % 3600) / 60;
    let secs = total_seconds % 60;
    if hrs > 0 {
        format!("{hrs:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::{QueueManager, format_bytes, format_duration, format_speed};

    #[test]
    fn resizes_concurrency_without_replacing_semaphore() {
        let rt = tokio::runtime::Runtime::new().expect("rt");
        let mut qm = QueueManager::new(2);
        let sem = std::sync::Arc::clone(&qm.semaphore);
        qm.set_max_concurrent(5, rt.handle());
        assert!(std::sync::Arc::ptr_eq(&sem, &qm.semaphore));
        assert_eq!(qm.semaphore.available_permits(), 5);
        qm.set_max_concurrent(1, rt.handle());
        rt.block_on(async {
            for _ in 0..50 {
                if qm.semaphore.available_permits() == 1 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        });
        assert_eq!(qm.semaphore.available_permits(), 1);
    }

    #[test]
    fn formats_human_readable_sizes_speeds_and_durations() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2 * 1024 * 1024), "2.0 MB");
        assert_eq!(format_speed(Some(3 * 1024 * 1024)), "3.0 MB/s");
        assert_eq!(format_speed(None), "—");
        assert_eq!(format_duration(75), "01:15");
        assert_eq!(format_duration(3665), "01:01:05");
    }
}
