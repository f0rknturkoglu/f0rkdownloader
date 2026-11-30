use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tracing::{debug, info, warn};

pub const DEFAULT_IPC_PORT: u16 = 48921;
const MAX_BODY_BYTES: usize = 32 * 1024;

/// Tarayıcı eklentisinden veya harici IPC istemcisinden gelen kuyruk isteği.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcEnqueueRequest {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default = "default_true")]
    pub auto_start: bool,
}

fn default_true() -> bool {
    true
}

/// Çalışan IPC sunucusunu durdurmak veya yerel adresini okumak için tutamaç.
pub struct IpcServerHandle {
    #[allow(dead_code)]
    pub local_addr: SocketAddr,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl IpcServerHandle {
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for IpcServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 32 karakterlik rastgele görünümlü yerel paylaşım anahtarı üretir.
pub fn generate_ipc_token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5eed_cafe_u64);
    let pid = std::process::id() as u64;
    let stack_hint = (&nanos as *const u64) as usize as u64;
    let mut s1 = nanos ^ pid.rotate_left(17) ^ stack_hint;
    let mut s2 = nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xBF58_476D_1CE4_E5B9;
    s1 = splitmix64(s1);
    s2 = splitmix64(s2 ^ s1);
    format!("{s1:016x}{s2:016x}")
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// `127.0.0.1:<port>` üzerinde hafif HTTP/JSON IPC köprüsünü başlatır.
pub async fn start_ipc_server(
    port: u16,
    token: String,
    enqueue_tx: mpsc::UnboundedSender<IpcEnqueueRequest>,
) -> Result<IpcServerHandle> {
    let bind_addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("IPC portu dinlenemedi: {bind_addr}"))?;
    let local_addr = listener.local_addr()?;
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();

    info!(addr = %local_addr, "ForkDownloader tarayıcı IPC köprüsü dinlemede");

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    debug!("IPC sunucusu kapatılıyor");
                    break;
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _peer)) => {
                            let tok = token.clone();
                            let tx = enqueue_tx.clone();
                            tokio::spawn(async move {
                                if let Err(err) = handle_connection(stream, &tok, &tx).await {
                                    warn!(error = %err, "IPC istemci isteği işlenemedi");
                                }
                            });
                        }
                        Err(err) => {
                            warn!(error = %err, "IPC accept hatası");
                            break;
                        }
                    }
                }
            }
        }
    });

    Ok(IpcServerHandle {
        local_addr,
        shutdown_tx: Some(shutdown_tx),
    })
}

async fn handle_connection(
    mut stream: TcpStream,
    expected_token: &str,
    enqueue_tx: &mpsc::UnboundedSender<IpcEnqueueRequest>,
) -> Result<()> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end;

    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            header_end = pos;
            break;
        }
        if buf.len() > MAX_BODY_BYTES {
            write_json_response(&mut stream, 413, r#"{"ok":false,"error":"header too large"}"#)
                .await?;
            return Ok(());
        }
    }

    let head_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut req_parts = request_line.split_whitespace();
    let method = req_parts.next().unwrap_or("").to_string();
    let path = req_parts.next().unwrap_or("/").to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    if method.eq_ignore_ascii_case("OPTIONS") {
        write_cors_preflight(&mut stream).await?;
        return Ok(());
    }

    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_BODY_BYTES);

    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > body_start + MAX_BODY_BYTES {
            write_json_response(&mut stream, 413, r#"{"ok":false,"error":"body too large"}"#)
                .await?;
            return Ok(());
        }
    }

    if method.eq_ignore_ascii_case("GET") && path == "/health" {
        write_json_response(
            &mut stream,
            200,
            r#"{"ok":true,"app":"forkdownloader","version":"0.2.0"}"#,
        )
        .await?;
        return Ok(());
    }

    let provided_token = headers
        .get("x-forkdownloader-token")
        .map(String::as_str)
        .unwrap_or("");
    if provided_token != expected_token {
        write_json_response(
            &mut stream,
            401,
            r#"{"ok":false,"error":"invalid X-ForkDownloader-Token"}"#,
        )
        .await?;
        return Ok(());
    }

    if method.eq_ignore_ascii_case("POST") && path == "/enqueue" {
        let end = (body_start + content_length).min(buf.len());
        let body_bytes = &buf[body_start..end];
        let payload: IpcEnqueueRequest = match serde_json::from_slice(body_bytes) {
            Ok(req) => req,
            Err(err) => {
                let err_json = serde_json::json!({
                    "ok": false,
                    "error": format!("invalid JSON: {err}")
                });
                write_json_response(&mut stream, 400, &err_json.to_string()).await?;
                return Ok(());
            }
        };

        let trimmed = payload.url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
            write_json_response(
                &mut stream,
                400,
                r#"{"ok":false,"error":"url must start with http:// or https://"}"#,
            )
            .await?;
            return Ok(());
        }

        let _ = enqueue_tx.send(IpcEnqueueRequest {
            url: trimmed.to_string(),
            title: payload.title,
            auto_start: payload.auto_start,
        });

        write_json_response(
            &mut stream,
            200,
            r#"{"ok":true,"queued":true}"#,
        )
        .await?;
        return Ok(());
    }

    write_json_response(&mut stream, 404, r#"{"ok":false,"error":"not found"}"#).await?;
    Ok(())
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn write_cors_preflight(stream: &mut TcpStream) -> Result<()> {
    let resp = concat!(
        "HTTP/1.1 204 No Content\r\n",
        "Access-Control-Allow-Origin: *\r\n",
        "Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n",
        "Access-Control-Allow-Headers: Content-Type, X-ForkDownloader-Token\r\n",
        "Connection: close\r\n\r\n"
    );
    stream.write_all(resp.as_bytes()).await?;
    Ok(())
}

async fn write_json_response(stream: &mut TcpStream, status: u16, body: &str) -> Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, X-ForkDownloader-Token\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_hex_token_of_expected_length() {
        let token = generate_ipc_token();
        assert_eq!(token.len(), 32);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[tokio::test]
    async fn ipc_server_enqueues_with_valid_token_and_rejects_unauthorized() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut handle = start_ipc_server(0, "secret-token".to_string(), tx)
            .await
            .expect("bind ephemeral port");
        let addr = handle.local_addr;

        // 1. Unauthorized POST
        let mut s1 = TcpStream::connect(addr).await.expect("connect 1");
        let req1 = concat!(
            "POST /enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 43\r\n\r\n",
            r#"{"url":"https://www.youtube.com/watch?v=1"}"#
        );
        s1.write_all(req1.as_bytes()).await.unwrap();
        let mut resp1 = String::new();
        s1.read_to_string(&mut resp1).await.unwrap();
        assert!(resp1.contains("401 Unauthorized"));

        // 2. Authorized POST
        let body = r#"{"url":"https://www.youtube.com/watch?v=abc","title":"Demo","auto_start":true}"#;
        let req2 = format!(
            "POST /enqueue HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nX-ForkDownloader-Token: secret-token\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let mut s2 = TcpStream::connect(addr).await.expect("connect 2");
        s2.write_all(req2.as_bytes()).await.unwrap();
        let mut resp2 = String::new();
        s2.read_to_string(&mut resp2).await.unwrap();
        assert!(resp2.contains("200 OK"));

        let item = rx.recv().await.expect("received enqueue request");
        assert_eq!(item.url, "https://www.youtube.com/watch?v=abc");
        assert_eq!(item.title.as_deref(), Some("Demo"));
        assert!(item.auto_start);

        handle.stop();
    }
}
