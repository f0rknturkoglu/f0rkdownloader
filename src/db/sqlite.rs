use anyhow::{Context as _, Result};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Varsayılan yerel SQLite veritabanı yolu (`%LOCALAPPDATA%\ForkDownloader\forkdownloader.db`).
pub fn default_db_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA")
        && !local_app_data.trim().is_empty()
    {
        return PathBuf::from(local_app_data)
            .join("ForkDownloader")
            .join("forkdownloader.db");
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".forkdownloader")
        .join("forkdownloader.db")
}

fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Tamamlanan veya arşivlenen indirme kaydı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadHistoryEntry {
    pub id: i64,
    pub video_id: String,
    pub url: String,
    pub title: String,
    pub channel: String,
    pub quality: String,
    pub output_dir: String,
    pub file_path: Option<String>,
    pub status: String,
    pub created_at: i64,
}

/// Kuyruk kalıcılığı için SQLite satırı.
#[derive(Debug, Clone, PartialEq)]
pub struct PersistedQueueRow {
    pub task_id: u64,
    pub title: String,
    pub channel: String,
    pub request_json: String,
    pub status: String,
    pub percent: f32,
}

/// Otomatik takip edilen YouTube kanalı / oynatma listesi kaydı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchlistEntry {
    pub id: i64,
    pub url: String,
    pub name: String,
    pub interval_minutes: u32,
    pub enabled: bool,
    pub last_checked_at: Option<i64>,
    pub new_items_found: u32,
}

/// `rusqlite` tabanlı kalıcı geçmiş, kuyruk, izleme listesi ve ayar veritabanı.
#[derive(Clone)]
pub struct Database {
    pub db_path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database")
            .field("db_path", &self.db_path)
            .finish()
    }
}

impl Database {
    /// Veritabanı dosyasını açar ve şemayı oluşturur.
    pub fn open(db_path: impl Into<PathBuf>) -> Result<Self> {
        let db_path = db_path.into();
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Veritabanı klasörü oluşturulamadı: {}", parent.display()))?;
        }
        let conn = Connection::open(&db_path)
            .with_context(|| format!("SQLite açılamadı: {}", db_path.display()))?;
        let db = Self {
            db_path,
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    /// Testler için bellek içi SQLite veritabanı açar.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("Bellek içi SQLite açılamadı")?;
        let db = Self {
            db_path: PathBuf::from(":memory:"),
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS downloads (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                video_id TEXT NOT NULL UNIQUE,
                url TEXT NOT NULL,
                title TEXT NOT NULL,
                channel TEXT NOT NULL,
                quality TEXT NOT NULL,
                output_dir TEXT NOT NULL,
                file_path TEXT,
                description TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_downloads_created_at ON downloads(created_at DESC);

            CREATE VIRTUAL TABLE IF NOT EXISTS downloads_fts USING fts5(
                video_id UNINDEXED,
                title,
                channel,
                description,
                content='downloads',
                content_rowid='id'
            );

            CREATE TRIGGER IF NOT EXISTS downloads_ai AFTER INSERT ON downloads BEGIN
                INSERT INTO downloads_fts(rowid, video_id, title, channel, description)
                VALUES (new.id, new.video_id, new.title, new.channel, COALESCE(new.description, ''));
            END;

            CREATE TRIGGER IF NOT EXISTS downloads_ad AFTER DELETE ON downloads BEGIN
                INSERT INTO downloads_fts(downloads_fts, rowid, video_id, title, channel, description)
                VALUES ('delete', old.id, old.video_id, old.title, old.channel, COALESCE(old.description, ''));
            END;

            CREATE TRIGGER IF NOT EXISTS downloads_au AFTER UPDATE ON downloads BEGIN
                INSERT INTO downloads_fts(downloads_fts, rowid, video_id, title, channel, description)
                VALUES ('delete', old.id, old.video_id, old.title, old.channel, COALESCE(old.description, ''));
                INSERT INTO downloads_fts(rowid, video_id, title, channel, description)
                VALUES (new.id, new.video_id, new.title, new.channel, COALESCE(new.description, ''));
            END;

            CREATE TABLE IF NOT EXISTS queue_items (
                task_id INTEGER PRIMARY KEY,
                title TEXT NOT NULL,
                channel TEXT NOT NULL,
                request_json TEXT NOT NULL,
                status TEXT NOT NULL,
                percent REAL NOT NULL DEFAULT 0.0,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS watchlist (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                interval_minutes INTEGER NOT NULL DEFAULT 15,
                enabled INTEGER NOT NULL DEFAULT 1,
                last_checked_at INTEGER,
                new_items_found INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS watchlist_seen (
                video_id TEXT PRIMARY KEY,
                seen_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        // Eski şemadan yükseltme (sütunlar zaten varsa hata yoksayılır)
        let _ = guard.execute("ALTER TABLE downloads ADD COLUMN file_path TEXT", []);
        let _ = guard.execute(
            "ALTER TABLE downloads ADD COLUMN description TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = guard.execute("INSERT INTO downloads_fts(downloads_fts) VALUES('rebuild')", []);
        Ok(())
    }

    /// Tamamlanan indirmeyi kaydeder (aynı `video_id` varsa günceller).
    #[allow(clippy::too_many_arguments)]
    pub fn record_download(
        &self,
        video_id: &str,
        url: &str,
        title: &str,
        channel: &str,
        quality: &str,
        output_dir: &Path,
        file_path: Option<&Path>,
        status: &str,
    ) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let now = unix_now_secs();
        let out_str = output_dir.to_string_lossy();
        let file_str = file_path.map(|p| p.to_string_lossy().into_owned());
        guard.execute(
            r#"
            INSERT INTO downloads (video_id, url, title, channel, quality, output_dir, file_path, status, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(video_id) DO UPDATE SET
                url = excluded.url,
                title = excluded.title,
                channel = excluded.channel,
                quality = excluded.quality,
                output_dir = excluded.output_dir,
                file_path = COALESCE(excluded.file_path, downloads.file_path),
                status = excluded.status,
                created_at = excluded.created_at
            "#,
            params![
                video_id,
                url,
                title,
                channel,
                quality,
                out_str.as_ref(),
                file_str,
                status,
                now
            ],
        )?;
        Ok(())
    }

    /// Video açıklaması veya yorum metnini (FTS5 indeksli) günceller.
    pub fn update_download_description(&self, video_id: &str, description: &str) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute(
            "UPDATE downloads SET description = ?1 WHERE video_id = ?2",
            params![description, video_id],
        )?;
        Ok(())
    }


    /// İndirme geçmişini FTS5 (başlık, kanal, açıklama, yorum) ve LIKE geri dönüşüyle arar.
    pub fn list_downloads(&self, query: &str, limit: usize) -> Result<Vec<DownloadHistoryEntry>> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let trimmed = query.trim();
        let mut out = Vec::new();

        if trimmed.is_empty() {
            let mut stmt = guard.prepare(
                "SELECT id, video_id, url, title, channel, quality, output_dir, file_path, status, created_at
                 FROM downloads ORDER BY created_at DESC, id DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], map_download_row)?;
            for row in rows {
                out.push(row?);
            }
            return Ok(out);
        }

        if let Some(fts_query) = build_fts5_match_query(trimmed)
            && let Ok(mut stmt) = guard.prepare(
                "SELECT d.id, d.video_id, d.url, d.title, d.channel, d.quality, d.output_dir, d.file_path, d.status, d.created_at
                 FROM downloads d
                 JOIN downloads_fts ON downloads_fts.rowid = d.id
                 WHERE downloads_fts MATCH ?1
                 ORDER BY downloads_fts.rank, d.created_at DESC, d.id DESC
                 LIMIT ?2",
            )
            && let Ok(rows) = stmt.query_map(params![fts_query, limit as i64], map_download_row)
        {
            for row in rows {
                if let Ok(entry) = row {
                    out.push(entry);
                }
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }

        let pattern = format!("%{trimmed}%");
        let mut stmt = guard.prepare(
            "SELECT id, video_id, url, title, channel, quality, output_dir, file_path, status, created_at
             FROM downloads
             WHERE title LIKE ?1 OR channel LIKE ?1 OR video_id LIKE ?1 OR description LIKE ?1
             ORDER BY created_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pattern, limit as i64], map_download_row)?;
        for row in rows {
            out.push(row?);
        }

        Ok(out)
    }

    pub fn delete_download(&self, id: i64) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_downloads(&self) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute("DELETE FROM downloads", [])?;
        Ok(())
    }

    pub fn upsert_queue_item(
        &self,
        task_id: u64,
        title: &str,
        channel: &str,
        request_json: &str,
        status: &str,
        percent: f32,
    ) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let now = unix_now_secs();
        guard.execute(
            r#"
            INSERT INTO queue_items (task_id, title, channel, request_json, status, percent, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(task_id) DO UPDATE SET
                title = excluded.title,
                channel = excluded.channel,
                request_json = excluded.request_json,
                status = excluded.status,
                percent = excluded.percent,
                updated_at = excluded.updated_at
            "#,
            params![
                task_id as i64,
                title,
                channel,
                request_json,
                status,
                f64::from(percent),
                now
            ],
        )?;
        Ok(())
    }

    pub fn delete_queue_item(&self, task_id: u64) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute(
            "DELETE FROM queue_items WHERE task_id = ?1",
            params![task_id as i64],
        )?;
        Ok(())
    }

    pub fn load_queue_items(&self) -> Result<Vec<PersistedQueueRow>> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let mut stmt = guard.prepare(
            "SELECT task_id, title, channel, request_json, status, percent
             FROM queue_items ORDER BY task_id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PersistedQueueRow {
                task_id: row.get::<_, i64>(0)? as u64,
                title: row.get(1)?,
                channel: row.get(2)?,
                request_json: row.get(3)?,
                status: row.get(4)?,
                percent: row.get::<_, f64>(5)? as f32,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_watchlist_entry(
        &self,
        url: &str,
        name: &str,
        interval_minutes: u32,
    ) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute(
            r#"
            INSERT INTO watchlist (url, name, interval_minutes, enabled, new_items_found)
            VALUES (?1, ?2, ?3, 1, 0)
            ON CONFLICT(url) DO UPDATE SET
                name = excluded.name,
                interval_minutes = excluded.interval_minutes,
                enabled = 1
            "#,
            params![url.trim(), name.trim(), interval_minutes as i64],
        )?;
        Ok(())
    }

    pub fn list_watchlist(&self) -> Result<Vec<WatchlistEntry>> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let mut stmt = guard.prepare(
            "SELECT id, url, name, interval_minutes, enabled, last_checked_at, new_items_found
             FROM watchlist ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WatchlistEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                name: row.get(2)?,
                interval_minutes: row.get::<_, i64>(3)? as u32,
                enabled: row.get::<_, i64>(4)? != 0,
                last_checked_at: row.get(5)?,
                new_items_found: row.get::<_, i64>(6)? as u32,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn toggle_watchlist_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute(
            "UPDATE watchlist SET enabled = ?1 WHERE id = ?2",
            params![i64::from(enabled), id],
        )?;
        Ok(())
    }

    pub fn update_watchlist_checked(&self, id: i64, new_items: u32) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let now = unix_now_secs();
        guard.execute(
            "UPDATE watchlist SET last_checked_at = ?1, new_items_found = ?2 WHERE id = ?3",
            params![now, new_items as i64, id],
        )?;
        Ok(())
    }

    pub fn update_watchlist_interval(&self, id: i64, minutes: u32) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute(
            "UPDATE watchlist SET interval_minutes = ?1 WHERE id = ?2",
            params![minutes.max(5) as i64, id],
        )?;
        Ok(())
    }

    /// İzleme listesinin gördüğü (kuyruğa aldığı veya mevcut sayıp atladığı) videoları işaretler.
    /// Böylece indirme sürerken ya da başarısız olduğunda bir sonraki tarama aynı videoyu
    /// tekrar kuyruğa almaz.
    pub fn mark_videos_seen(&self, video_ids: &[String]) -> Result<()> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let now = unix_now_secs();
        let tx = guard.transaction()?;
        for id in video_ids {
            tx.execute(
                "INSERT OR IGNORE INTO watchlist_seen (video_id, seen_at) VALUES (?1, ?2)",
                params![id, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Video daha önce indirildi mi ya da izleme listesi tarafından görüldü mü?
    pub fn is_video_known(&self, video_id: &str) -> Result<bool> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let exists: i64 = guard.query_row(
            "SELECT EXISTS(SELECT 1 FROM downloads WHERE video_id = ?1)
                 OR EXISTS(SELECT 1 FROM watchlist_seen WHERE video_id = ?1)",
            params![video_id],
            |row| row.get(0),
        )?;
        Ok(exists != 0)
    }

    pub fn remove_watchlist_entry(&self, id: i64) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute("DELETE FROM watchlist WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn save_setting(&self, key: &str, value: &str) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        guard.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn load_setting(&self, key: &str) -> Result<Option<String>> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite kilidi bozuldu"))?;
        let mut stmt = guard.prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }
}

fn build_fts5_match_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .map(|t| t.replace('"', ""))
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

fn map_download_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadHistoryEntry> {
    Ok(DownloadHistoryEntry {
        id: row.get(0)?,
        video_id: row.get(1)?,
        url: row.get(2)?,
        title: row.get(3)?,
        channel: row.get(4)?,
        quality: row.get(5)?,
        output_dir: row.get(6)?,
        file_path: row.get(7)?,
        status: row.get(8)?,
        created_at: row.get(9)?,
    })
}

/// URL'den veya başlık bilgisinden kararlı bir YouTube video kimliği çıkarır.
pub fn extract_video_id_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if let Some(idx) = trimmed.find("v=") {
        let rest = &trimmed[idx + 2..];
        let id = rest.split(['&', '#', '/']).next().unwrap_or("").trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    if let Some(idx) = trimmed.find("youtu.be/") {
        let rest = &trimmed[idx + "youtu.be/".len()..];
        let id = rest.split(['?', '&', '#', '/']).next().unwrap_or("").trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    if let Some(idx) = trimmed.find("/shorts/") {
        let rest = &trimmed[idx + "/shorts/".len()..];
        let id = rest.split(['?', '&', '#', '/']).next().unwrap_or("").trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Database, extract_video_id_from_url};
    use std::path::Path;

    #[test]
    fn records_searches_and_deduplicates_downloads_with_file_path() {
        let db = Database::open_in_memory().expect("in-memory db");
        db.record_download(
            "dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "Rust GPUI Rehberi",
            "Teknoloji Kanalı",
            "1080p Full HD",
            Path::new("downloads"),
            Some(Path::new("downloads/Teknoloji/Rust.mp4")),
            "Tamamlandı",
        )
        .expect("record download");

        assert!(db.is_video_known("dQw4w9WgXcQ").expect("archived"));
        assert!(!db.is_video_known("other123").expect("not archived"));

        let matches = db.list_downloads("GPUI", 20).expect("search");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].channel, "Teknoloji Kanalı");
        assert_eq!(
            matches[0].file_path.as_deref(),
            Some("downloads/Teknoloji/Rust.mp4")
        );

        db.delete_download(matches[0].id).expect("delete");
        assert!(db.list_downloads("", 20).expect("empty").is_empty());
    }

    #[test]
    fn persists_and_removes_queue_items() {
        let db = Database::open_in_memory().expect("in-memory db");
        db.upsert_queue_item(7, "Video 7", "Kanal", "{}", "Paused", 42.5)
            .expect("upsert");
        let rows = db.load_queue_items().expect("load");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].task_id, 7);
        assert_eq!(rows[0].status, "Paused");

        db.delete_queue_item(7).expect("delete");
        assert!(db.load_queue_items().expect("empty").is_empty());
    }

    #[test]
    fn manages_watchlist_and_settings() {
        let db = Database::open_in_memory().expect("in-memory db");
        db.add_watchlist_entry("https://www.youtube.com/@rustlang", "Rust Lang", 15)
            .expect("add watchlist");

        let list = db.list_watchlist().expect("list");
        assert_eq!(list.len(), 1);
        assert!(list[0].enabled);

        db.toggle_watchlist_enabled(list[0].id, false)
            .expect("toggle");
        db.update_watchlist_checked(list[0].id, 3)
            .expect("update checked");
        let list2 = db.list_watchlist().expect("list2");
        assert!(!list2[0].enabled);
        assert_eq!(list2[0].new_items_found, 3);

        db.save_setting("gpu_encoder", "Nvenc").expect("save");
        assert_eq!(
            db.load_setting("gpu_encoder").expect("load").as_deref(),
            Some("Nvenc")
        );
    }

    #[test]
    fn extracts_youtube_video_ids() {
        assert_eq!(
            extract_video_id_from_url("https://www.youtube.com/watch?v=abc123XYZ&t=10s").as_deref(),
            Some("abc123XYZ")
        );
        assert_eq!(
            extract_video_id_from_url("https://youtu.be/xyz987?si=foo").as_deref(),
            Some("xyz987")
        );
        assert_eq!(
            extract_video_id_from_url("https://www.youtube.com/shorts/shortID42").as_deref(),
            Some("shortID42")
        );
    }

    #[test]
    fn watchlist_seen_videos_are_known_and_interval_updates() {
        let db = Database::open_in_memory().expect("db");
        assert!(!db.is_video_known("abc").expect("known"));
        db.mark_videos_seen(&["abc".to_string(), "abc".to_string()])
            .expect("seen");
        assert!(db.is_video_known("abc").expect("known"));

        db.add_watchlist_entry("https://www.youtube.com/@kanal", "kanal", 15)
            .expect("add");
        let id = db.list_watchlist().expect("list")[0].id;
        db.update_watchlist_interval(id, 60).expect("interval");
        assert_eq!(db.list_watchlist().expect("list")[0].interval_minutes, 60);
    }

    #[test]
    fn searches_description_and_comments_via_fts5() {
        let db = Database::open_in_memory().expect("in-memory db");
        db.record_download(
            "fts123",
            "https://www.youtube.com/watch?v=fts123",
            "Sistem Programlama",
            "Rust Türkiye",
            "En İyi (MP4)",
            Path::new("downloads"),
            None,
            "Tamamlandı",
        )
        .unwrap();
        db.update_download_description(
            "fts123",
            "Bu videoda bellek güvenliği ve tokio async anlatılıyor.",
        )
        .unwrap();

        let hits = db.list_downloads("güvenliği", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].video_id, "fts123");
    }
}
