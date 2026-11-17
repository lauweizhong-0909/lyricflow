use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct LyricPayload {
    pub current: serde_json::Value,
    pub next: serde_json::Value,
    pub all: serde_json::Value,
}

pub fn start_webhook_server(app_handle: AppHandle, port: u16) {
    tauri::async_runtime::spawn(async move {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => {
                println!("[Webhook] Listening on http://127.0.0.1:{}/lyrics", port);
                l
            }
            Err(e) => {
                eprintln!("[Webhook] Failed to bind to port {}: {}", port, e);
                return;
            }
        };

        loop {
            if let Ok((mut stream, _)) = listener.accept().await {
                let app = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let mut buffer = [0u8; 16384];
                    let n = match stream.read(&mut buffer).await {
                        Ok(n) if n > 0 => n,
                        _ => return,
                    };

                    let req = String::from_utf8_lossy(&buffer[..n]);
                    if req.starts_with("POST /lyrics") {
                        if let Some(body_start) = req.find("\r\n\r\n") {
                            let body = &req[body_start + 4..];
                            if let Ok(payload) = serde_json::from_str::<serde_json::Value>(body) {
                                let _ = app.emit("lyrics-update", payload);
                            }
                        }
                        let response = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nok";
                        let _ = stream.write_all(response.as_bytes()).await;
                    } else {
                        let response = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
                        let _ = stream.write_all(response.as_bytes()).await;
                    }
                });
            }
        }
    });
}
