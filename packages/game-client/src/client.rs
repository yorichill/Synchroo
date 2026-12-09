//! The connection to the Synchro server (Archipelago protocol), driving a [`Bridge`].

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::bridge::Bridge;
use crate::memory::Memory;

#[derive(Debug, Clone)]
pub struct ClientConfig {
    /// `ws://host:port` or `host:port`.
    pub server: String,
    pub name: String,
    pub password: Option<String>,
    pub game: String,
    pub death_link: bool,
    /// How many received items were already given, per seed and slot, so a restart of the
    /// client does not give them twice. None keeps it in memory only.
    pub state_file: Option<PathBuf>,
    pub poll: Duration,
}

impl ClientConfig {
    pub fn new(server: &str, name: &str) -> Self {
        ClientConfig {
            server: server.to_string(),
            name: name.to_string(),
            password: None,
            game: "Horizon Zero Dawn".into(),
            death_link: false,
            state_file: None,
            poll: Duration::from_millis(250),
        }
    }

    fn url(&self) -> String {
        if self.server.contains("://") {
            self.server.clone()
        } else {
            format!("ws://{}", self.server)
        }
    }
}

/// What happened, for the console or a UI.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connected { slot: u32, missing: usize },
    Checked(String),
    Received { item: String, given: bool },
    DeathSent,
    DeathReceived(String),
    Goal,
}

fn load_given(path: &Option<PathBuf>) -> BTreeMap<String, usize> {
    path.as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_given(path: &Option<PathBuf>, given: &BTreeMap<String, usize>) {
    if let Some(p) = path {
        let _ = std::fs::write(p, serde_json::to_string_pretty(given).unwrap_or_default());
    }
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Connect, then play until `stop` resolves or the server closes the connection.
pub async fn run<M: Memory>(
    cfg: ClientConfig,
    bridge: &mut Bridge<M>,
    mut on_event: impl FnMut(Event),
    stop: impl Future<Output = ()>,
) -> Result<()> {
    let (mut ws, _) = connect_async(cfg.url())
        .await
        .with_context(|| format!("connexion au serveur {}", cfg.url()))?;
    let mut inbox: Vec<Value> = vec![];

    macro_rules! send {
        ($packet:expr) => {
            ws.send(Message::Text(json!([$packet]).to_string())).await?
        };
    }

    // Wait for a packet with this cmd, keeping the others for later.
    async fn wait(
        ws: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin),
        inbox: &mut Vec<Value>,
        cmds: &[&str],
    ) -> Result<Value> {
        let cmd = cmds.join("/");
        loop {
            if let Some(i) = inbox
                .iter()
                .position(|p| cmds.iter().any(|c| p["cmd"] == *c))
            {
                return Ok(inbox.remove(i));
            }
            match tokio::time::timeout(Duration::from_secs(15), ws.next()).await {
                Err(_) => bail!("le serveur n'a pas répondu ({cmd})"),
                Ok(None) => bail!("connexion fermée par le serveur"),
                Ok(Some(msg)) => {
                    if let Message::Text(t) = msg? {
                        inbox.extend(serde_json::from_str::<Vec<Value>>(&t)?);
                    }
                }
            }
        }
    }

    let room = wait(&mut ws, &mut inbox, &["RoomInfo"]).await?;
    let seed = room["seed_name"].as_str().unwrap_or("").to_string();

    send!(json!({"cmd": "GetDataPackage", "games": [cfg.game]}));
    let dp = wait(&mut ws, &mut inbox, &["DataPackage"]).await?;
    let game = &dp["data"]["games"][&cfg.game];
    let names = |key: &str| -> HashMap<i64, String> {
        game[key]
            .as_object()
            .map(|m| {
                m.iter()
                    .filter_map(|(n, id)| Some((id.as_i64()?, n.clone())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let item_names = names("item_name_to_id");
    let location_names = names("location_name_to_id");
    if location_names.is_empty() {
        bail!("le serveur ne connaît pas le jeu {}", cfg.game);
    }
    let location_ids: HashMap<&str, i64> = location_names
        .iter()
        .map(|(id, n)| (n.as_str(), *id))
        .collect();

    let mut tags = vec!["AP"];
    if cfg.death_link {
        tags.push("DeathLink");
    }
    send!(json!({
        "cmd": "Connect", "password": cfg.password, "game": cfg.game, "name": cfg.name,
        "uuid": format!("synchro-client-{}", cfg.name),
        "version": {"major": 0, "minor": 6, "build": 0, "class": "Version"},
        "items_handling": 7, "tags": tags, "slot_data": true
    }));
    let reply = wait(&mut ws, &mut inbox, &["Connected", "ConnectionRefused"]).await?;
    if reply["cmd"] == "ConnectionRefused" {
        bail!("connexion refusée : {}", reply["errors"]);
    }
    let slot = reply["slot"].as_u64().unwrap_or(0) as u32;
    let checked: Vec<&str> = reply["checked_locations"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|id| location_names.get(&id.as_i64()?).map(String::as_str))
                .collect()
        })
        .unwrap_or_default();
    bridge.already_done(checked);
    on_event(Event::Connected {
        slot,
        missing: reply["missing_locations"].as_array().map_or(0, Vec::len),
    });

    let key = format!("{seed}/{slot}");
    let mut given = load_given(&cfg.state_file);
    let mut tick = tokio::time::interval(cfg.poll);
    tokio::pin!(stop);

    loop {
        // Packets that arrived while waiting for the handshake come first.
        for p in std::mem::take(&mut inbox) {
            handle(
                &p,
                bridge,
                &item_names,
                &cfg,
                &key,
                &mut given,
                &mut on_event,
            )?;
        }
        tokio::select! {
            _ = &mut stop => return Ok(()),
            msg = ws.next() => {
                let Some(msg) = msg else { return Ok(()) };
                if let Message::Text(t) = msg? {
                    inbox.extend(serde_json::from_str::<Vec<Value>>(&t)?);
                }
            }
            _ = tick.tick() => {
                let fresh = bridge.new_checks();
                if !fresh.is_empty() {
                    let ids: Vec<i64> = fresh.iter().filter_map(|n| location_ids.get(n.as_str()).copied()).collect();
                    send!(json!({"cmd": "LocationChecks", "locations": ids}));
                    for n in fresh {
                        on_event(Event::Checked(n));
                    }
                }
                if cfg.death_link && bridge.died() {
                    send!(json!({
                        "cmd": "Bounce", "tags": ["DeathLink"],
                        "data": {"time": now(), "source": cfg.name, "cause": format!("{} est mort.", cfg.name)}
                    }));
                    on_event(Event::DeathSent);
                }
                if bridge.goal_reached() {
                    send!(json!({"cmd": "StatusUpdate", "status": 30}));
                    on_event(Event::Goal);
                }
            }
        }
    }
}

fn handle<M: Memory>(
    p: &Value,
    bridge: &mut Bridge<M>,
    item_names: &HashMap<i64, String>,
    cfg: &ClientConfig,
    key: &str,
    given: &mut BTreeMap<String, usize>,
    on_event: &mut impl FnMut(Event),
) -> Result<()> {
    match p["cmd"].as_str() {
        Some("ReceivedItems") => {
            let index = p["index"]
                .as_u64()
                .ok_or_else(|| anyhow!("ReceivedItems sans index"))?
                as usize;
            let items = p["items"].as_array().cloned().unwrap_or_default();
            let done = given.get(key).copied().unwrap_or(0);
            for (i, it) in items.iter().enumerate() {
                if index + i < done {
                    continue; // given in an earlier run
                }
                let id = it["item"].as_i64().unwrap_or(0);
                let name = item_names
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("#{id}"));
                let ok = bridge.give(&name).unwrap_or(false);
                on_event(Event::Received {
                    item: name,
                    given: ok,
                });
                given.insert(key.to_string(), index + i + 1);
            }
            save_given(&cfg.state_file, given);
        }
        Some("Bounced") if cfg.death_link => {
            let is_death = p["tags"]
                .as_array()
                .is_some_and(|t| t.iter().any(|x| x == "DeathLink"));
            let source = p["data"]["source"].as_str().unwrap_or("");
            if is_death && source != cfg.name {
                bridge.kill()?;
                on_event(Event::DeathReceived(source.to_string()));
            }
        }
        _ => {}
    }
    Ok(())
}
