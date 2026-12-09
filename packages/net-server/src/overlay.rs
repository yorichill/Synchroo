//! The OBS overlay: a tiny HTTP server next to the game server.
//!
//! `GET /` serves the overlay page (`apps/overlay/index.html`), which polls
//! `GET /state.json` (the room snapshot) once a second. Add the page's URL as a
//! *Browser source* in OBS.

use crate::server::SharedRoom;
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

const PAGE: &str = include_str!("../../../apps/overlay/index.html");

pub struct OverlayHandle {
    pub addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl OverlayHandle {
    pub async fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        let _ = (&mut self.task).await;
    }
}

/// Start serving the overlay of `room` on `addr` (port 0 picks a free port).
pub async fn spawn_overlay(addr: SocketAddr, room: SharedRoom) -> std::io::Result<OverlayHandle> {
    let listener = TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    let (tx, mut rx) = oneshot::channel();
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut rx => break,
                accepted = listener.accept() => {
                    if let Ok((stream, _)) = accepted {
                        let room = room.clone();
                        tokio::spawn(async move {
                            let _ = handle(stream, room).await;
                        });
                    }
                }
            }
        }
    });
    Ok(OverlayHandle {
        addr,
        shutdown: Some(tx),
        task,
    })
}

async fn handle(mut stream: TcpStream, room: SharedRoom) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 8192 {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let request = String::from_utf8_lossy(&buf);
    let mut parts = request.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default();
    let path = path.split('?').next().unwrap_or_default();

    let (status, kind, body) = match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => {
            ("200 OK", "text/html; charset=utf-8", PAGE.to_string())
        }
        ("GET", "/state.json") => {
            let snapshot = room.lock().await.snapshot();
            (
                "200 OK",
                "application/json",
                serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".into()),
            )
        }
        ("GET", _) => ("404 Not Found", "text/plain", "not found".to_string()),
        _ => (
            "405 Method Not Allowed",
            "text/plain",
            "GET only".to_string(),
        ),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.shutdown().await
}
