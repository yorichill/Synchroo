//! WebSocket transport for a [`Room`].

use crate::multidata::MultiData;
use crate::protocol::parse_client_message;
use crate::room::Room;
use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::tungstenite::Message;
use tracing::{info, warn};

pub type SharedRoom = Arc<Mutex<Room>>;

pub struct SynchroServer {
    listener: TcpListener,
    room: SharedRoom,
}

/// A server running in the background; dropping it does not stop it, call [`ServerHandle::stop`].
pub struct ServerHandle {
    pub addr: SocketAddr,
    pub room: SharedRoom,
    shutdown: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl ServerHandle {
    pub async fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        let _ = self.task.await;
    }
}

impl SynchroServer {
    /// Bind to `addr` (port 0 picks a free port) and load the room.
    pub async fn bind(
        addr: SocketAddr,
        multidata: MultiData,
        save_path: Option<PathBuf>,
    ) -> Result<Self> {
        let listener = TcpListener::bind(addr).await?;
        let room = Arc::new(Mutex::new(Room::new(multidata, save_path)));
        Ok(Self { listener, room })
    }

    pub fn local_addr(&self) -> Result<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    pub fn room(&self) -> SharedRoom {
        self.room.clone()
    }

    /// Run in a background task until [`ServerHandle::stop`] is called.
    pub fn spawn(self) -> Result<ServerHandle> {
        let addr = self.local_addr()?;
        let room = self.room.clone();
        let (tx, rx) = oneshot::channel();
        let task = tokio::spawn(async move {
            tokio::select! {
                res = self.run() => if let Err(e) = res { tracing::error!("server stopped: {e}") },
                _ = rx => info!("server on {addr} shutting down"),
            }
        });
        Ok(ServerHandle {
            addr,
            room,
            shutdown: Some(tx),
            task,
        })
    }

    pub async fn run(self) -> Result<()> {
        info!(
            "Synchro server listening on {}",
            self.listener.local_addr()?
        );
        loop {
            let (stream, peer) = self.listener.accept().await?;
            let room = self.room.clone();
            tokio::spawn(async move {
                if let Err(e) = handle_connection(stream, peer, room).await {
                    warn!("connection {peer} ended with error: {e}");
                }
            });
        }
    }
}

async fn handle_connection(stream: TcpStream, peer: SocketAddr, room: SharedRoom) -> Result<()> {
    let ws = tokio_tungstenite::accept_async(stream).await?;
    info!("client connected from {peer}");
    let (mut sink, mut source) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel();

    let writer = tokio::spawn(async move {
        while let Some(packets) = rx.recv().await {
            let text = match serde_json::to_string(&packets) {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!("cannot serialize packets: {e}");
                    continue;
                }
            };
            if sink.send(Message::Text(text)).await.is_err() {
                break;
            }
        }
        // The room dropped this client: finish the closing handshake cleanly.
        let _ = sink.close().await;
    });

    let id = room.lock().await.add_client(tx);
    while let Some(msg) = source.next().await {
        let text = match msg {
            Ok(Message::Text(t)) => t,
            Ok(Message::Binary(b)) => String::from_utf8_lossy(&b).into_owned(),
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => continue,
        };
        let parsed = parse_client_message(&text);
        let mut room = room.lock().await;
        match parsed {
            Ok(packets) => {
                for packet in packets {
                    match packet {
                        Ok(p) => room.handle(id, p),
                        Err(invalid) => room.send_invalid(id, invalid),
                    }
                }
            }
            Err(e) => warn!("{peer} sent unreadable message: {e}"),
        }
    }
    // Dropping the client's outbox ends the writer task, which closes the socket.
    room.lock().await.remove_client(id);
    let _ = writer.await;
    info!("client {peer} disconnected");
    Ok(())
}
