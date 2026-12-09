//! End-to-end tests: real WebSocket clients talking to a running server.

use futures_util::{SinkExt, StreamExt};
use net_server::{MultiData, SynchroServer};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

fn multidata() -> MultiData {
    MultiData::from_json(
        &json!({
            "seed_name": "test-seed",
            "slots": [
                {"slot": 1, "name": "Alice", "game": "Hollow Knight", "slot_data": {"seed": 42}},
                {"slot": 2, "name": "Bob", "game": "Test Game",
                 "start_inventory": [{"item": 99, "flags": 0}]}
            ],
            "locations": {
                "1": {
                    "100": {"item": 10, "player": 2, "flags": 1},
                    "101": {"item": 11, "player": 1, "flags": 0},
                    "102": {"item": 12, "player": 2, "flags": 4}
                },
                "2": {
                    "200": {"item": 20, "player": 1, "flags": 1}
                }
            },
            "datapackage": {
                "Hollow Knight": {
                    "item_name_to_id": {"Mantis Claw": 11, "Crystal Heart": 20},
                    "location_name_to_id": {"A": 100, "B": 101, "C": 102}
                },
                "Test Game": {
                    "item_name_to_id": {"Sword": 10, "Bomb Trap": 12, "Boots": 99},
                    "location_name_to_id": {"Chest": 200}
                }
            }
        })
        .to_string(),
    )
    .unwrap()
}

async fn start(save: Option<PathBuf>) -> net_server::ServerHandle {
    SynchroServer::bind("127.0.0.1:0".parse().unwrap(), multidata(), save)
        .await
        .unwrap()
        .spawn()
        .unwrap()
}

struct Client {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    pending: Vec<Value>,
}

impl Client {
    async fn open(server: &net_server::ServerHandle) -> Self {
        let (ws, _) = connect_async(format!("ws://{}", server.addr))
            .await
            .unwrap();
        let mut c = Self {
            ws,
            pending: vec![],
        };
        c.expect("RoomInfo").await;
        c
    }

    async fn connect(
        server: &net_server::ServerHandle,
        name: &str,
        game: &str,
        handling: u8,
    ) -> Self {
        let mut c = Self::open(server).await;
        c.send(json!({
            "cmd": "Connect", "password": null, "game": game, "name": name, "uuid": "u",
            "version": {"major": 0, "minor": 6, "build": 0, "class": "Version"},
            "items_handling": handling, "tags": ["AP"], "slot_data": true
        }))
        .await;
        c.expect("Connected").await;
        c
    }

    async fn send(&mut self, packet: Value) {
        self.ws
            .send(Message::Text(json!([packet]).to_string()))
            .await
            .unwrap();
    }

    /// Next packet with this `cmd`, skipping others.
    async fn expect(&mut self, cmd: &str) -> Value {
        loop {
            if let Some(pos) = self.pending.iter().position(|p| p["cmd"] == cmd) {
                return self.pending.remove(pos);
            }
            let msg = tokio::time::timeout(Duration::from_secs(2), self.ws.next())
                .await
                .unwrap_or_else(|_| panic!("timed out waiting for {cmd}; had {:?}", self.pending))
                .expect("socket closed")
                .unwrap();
            if let Message::Text(t) = msg {
                let packets: Vec<Value> = serde_json::from_str(&t).unwrap();
                self.pending.extend(packets);
            }
        }
    }

    /// Assert no packet with this `cmd` arrives within a short delay.
    async fn expect_none(&mut self, cmd: &str) {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(200);
        loop {
            assert!(
                !self.pending.iter().any(|p| p["cmd"] == cmd),
                "unexpected {cmd}: {:?}",
                self.pending
            );
            match tokio::time::timeout_at(deadline, self.ws.next()).await {
                Err(_) => return,
                Ok(Some(Ok(Message::Text(t)))) => self
                    .pending
                    .extend(serde_json::from_str::<Vec<Value>>(&t).unwrap()),
                Ok(_) => return,
            }
        }
    }
}

#[tokio::test]
async fn handshake_refuses_unknown_slot_and_wrong_game() {
    let server = start(None).await;
    let mut c = Client::open(&server).await;
    let base = json!({
        "cmd": "Connect", "uuid": "u", "items_handling": 7, "tags": [],
        "version": {"major": 0, "minor": 6, "build": 0, "class": "Version"}
    });

    let mut p = base.clone();
    p["name"] = json!("Nobody");
    p["game"] = json!("Hollow Knight");
    c.send(p).await;
    assert_eq!(
        c.expect("ConnectionRefused").await["errors"],
        json!(["InvalidSlot"])
    );

    let mut p = base.clone();
    p["name"] = json!("Alice");
    p["game"] = json!("Elden Ring");
    c.send(p).await;
    assert_eq!(
        c.expect("ConnectionRefused").await["errors"],
        json!(["InvalidGame"])
    );

    // The connection stays open and a correct Connect then succeeds.
    let mut p = base;
    p["name"] = json!("Alice");
    p["game"] = json!("Hollow Knight");
    c.send(p).await;
    let connected = c.expect("Connected").await;
    assert_eq!(connected["slot"], 1);
    assert_eq!(connected["slot_data"], json!({"seed": 42}));
    assert_eq!(connected["missing_locations"], json!([100, 101, 102]));
    assert_eq!(connected["slot_info"]["2"]["game"], "Test Game");
    server.stop().await;
}

#[tokio::test]
async fn room_info_advertises_games_and_checksums() {
    let server = start(None).await;
    let (ws, _) = connect_async(format!("ws://{}", server.addr))
        .await
        .unwrap();
    let mut c = Client {
        ws,
        pending: vec![],
    };
    let info = c.expect("RoomInfo").await;
    assert_eq!(info["seed_name"], "test-seed");
    assert_eq!(info["games"], json!(["Hollow Knight", "Test Game"]));
    assert_eq!(info["password"], false);
    assert!(
        info["datapackage_checksums"]["Test Game"]
            .as_str()
            .unwrap()
            .len()
            == 64
    );

    c.send(json!({"cmd": "GetDataPackage", "games": ["Test Game"]}))
        .await;
    let dp = c.expect("DataPackage").await;
    assert_eq!(
        dp["data"]["games"]["Test Game"]["item_name_to_id"]["Sword"],
        10
    );
    assert!(dp["data"]["games"].get("Hollow Knight").is_none());
    server.stop().await;
}

#[tokio::test]
async fn checked_location_sends_item_to_other_player() {
    let server = start(None).await;
    let mut alice = Client::connect(&server, "Alice", "Hollow Knight", 0b111).await;
    let mut bob = Client::connect(&server, "Bob", "Test Game", 0b111).await;

    // Bob gets his start inventory on connect.
    let start = bob.expect("ReceivedItems").await;
    assert_eq!(start["index"], 0);
    assert_eq!(
        start["items"],
        json!([{"item": 99, "location": -2, "player": 0, "flags": 0, "class": "NetworkItem"}])
    );

    alice
        .send(json!({"cmd": "LocationChecks", "locations": [100, 100, 9999]}))
        .await;

    let got = bob.expect("ReceivedItems").await;
    assert_eq!(got["index"], 1);
    assert_eq!(
        got["items"],
        json!([{"item": 10, "location": 100, "player": 1, "flags": 1, "class": "NetworkItem"}])
    );

    let update = alice.expect("RoomUpdate").await;
    assert_eq!(update["checked_locations"], json!([100]));
    let mut msg = alice.expect("PrintJSON").await;
    while msg["type"] == "Join" {
        msg = alice.expect("PrintJSON").await;
    }
    assert_eq!(msg["type"], "ItemSend");
    assert_eq!(msg["receiving"], 2);
    // The launcher sees the same event with names resolved.
    let snapshot = server.room.lock().await.snapshot();
    assert!(
        snapshot
            .events
            .iter()
            .any(|e| e.kind == "ItemSend" && e.text == "Alice sent Sword to Bob (A)"),
        "{:?}",
        snapshot.events
    );

    // Re-sending the same check delivers nothing new.
    alice
        .send(json!({"cmd": "LocationChecks", "locations": [100]}))
        .await;
    bob.expect_none("ReceivedItems").await;

    // Sync returns the whole inventory from index 0.
    bob.send(json!({"cmd": "Sync"})).await;
    let all = bob.expect("ReceivedItems").await;
    assert_eq!(all["index"], 0);
    assert_eq!(all["items"].as_array().unwrap().len(), 2);
    server.stop().await;
}

#[tokio::test]
async fn own_world_items_follow_items_handling() {
    let server = start(None).await;
    let mut remote_only = Client::connect(&server, "Alice", "Hollow Knight", 0b001).await;
    let mut full = Client::connect(&server, "Alice", "Hollow Knight", 0b011).await;

    remote_only
        .send(json!({"cmd": "LocationChecks", "locations": [101]}))
        .await;
    let got = full.expect("ReceivedItems").await;
    assert_eq!(got["items"][0]["item"], 11);
    remote_only.expect_none("ReceivedItems").await;
    // The other client of the same slot learns about the check (coop).
    assert_eq!(
        full.expect("RoomUpdate").await["checked_locations"],
        json!([101])
    );
    server.stop().await;
}

#[tokio::test]
async fn deathlink_bounce_reaches_tagged_clients_only() {
    let server = start(None).await;
    let mut alice = Client::open(&server).await;
    alice
        .send(json!({
            "cmd": "Connect", "game": "Hollow Knight", "name": "Alice", "uuid": "u",
            "version": {"major": 0, "minor": 6, "build": 0}, "items_handling": 7,
            "tags": ["DeathLink"]
        }))
        .await;
    alice.expect("Connected").await;
    let mut bob = Client::connect(&server, "Bob", "Test Game", 7).await;

    bob.send(json!({"cmd": "Bounce", "tags": ["DeathLink"],
        "data": {"time": 1.0, "source": "Bob", "cause": "Bob fell"}}))
        .await;
    let b = alice.expect("Bounced").await;
    assert_eq!(b["data"]["source"], "Bob");
    bob.expect_none("Bounced").await;
    server.stop().await;
}

#[tokio::test]
async fn goal_releases_remaining_items() {
    let server = start(None).await;
    let mut alice = Client::connect(&server, "Alice", "Hollow Knight", 7).await;
    let mut bob = Client::connect(&server, "Bob", "Test Game", 7).await;
    bob.expect("ReceivedItems").await; // start inventory

    alice
        .send(json!({"cmd": "StatusUpdate", "status": 30}))
        .await;
    let got = bob.expect("ReceivedItems").await;
    let items: Vec<i64> = got["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["item"].as_i64().unwrap())
        .collect();
    assert_eq!(items, vec![10, 12]);
    // Collect: Alice gets her item from Bob's world too.
    let mut mine = vec![];
    for _ in 0..2 {
        let got = alice.expect("ReceivedItems").await;
        mine.extend(
            got["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["item"].clone()),
        );
    }
    assert_eq!(mine, vec![json!(11), json!(20)]);

    let snapshot = server.room.lock().await.snapshot();
    assert_eq!(snapshot.players[0].status, 30);
    assert_eq!(snapshot.players[0].checked, 3);
    server.stop().await;
}

#[tokio::test]
async fn scouts_and_hints() {
    let server = start(None).await;
    let mut alice = Client::connect(&server, "Alice", "Hollow Knight", 7).await;
    let mut bob = Client::connect(&server, "Bob", "Test Game", 7).await;

    alice
        .send(json!({"cmd": "LocationScouts", "locations": [100], "create_as_hint": 0}))
        .await;
    let info = alice.expect("LocationInfo").await;
    // In LocationInfo, `player` is the receiving slot.
    assert_eq!(
        info["locations"],
        json!([{"item": 10, "location": 100, "player": 2, "flags": 1, "class": "NetworkItem"}])
    );

    bob.send(json!({"cmd": "SetNotify", "keys": ["_read_hints_0_2"]}))
        .await;
    alice
        .send(json!({"cmd": "LocationScouts", "locations": [102], "create_as_hint": 1}))
        .await;
    let hint = bob.expect("SetReply").await;
    assert_eq!(hint["key"], "_read_hints_0_2");
    assert_eq!(hint["value"][0]["location"], 102);
    assert_eq!(hint["value"][0]["status"], 20); // trap → avoid
    server.stop().await;
}

#[tokio::test]
async fn data_storage_get_set_notify() {
    let server = start(None).await;
    let mut alice = Client::connect(&server, "Alice", "Hollow Knight", 7).await;
    let mut bob = Client::connect(&server, "Bob", "Test Game", 7).await;

    bob.send(json!({"cmd": "SetNotify", "keys": ["counter"]}))
        .await;
    alice
        .send(
            json!({"cmd": "Set", "key": "counter", "default": 0, "want_reply": true,
            "operations": [{"operation": "add", "value": 5}], "tag": "mine"}),
        )
        .await;
    let reply = alice.expect("SetReply").await;
    assert_eq!(reply["value"], 5);
    assert_eq!(reply["tag"], "mine");
    assert_eq!(bob.expect("SetReply").await["value"], 5);

    alice
        .send(json!({"cmd": "Get", "keys": ["counter", "missing", "_read_slot_data_1", "_read_client_status_0_2"], "id": 3}))
        .await;
    let got = alice.expect("Retrieved").await;
    assert_eq!(got["keys"]["counter"], 5);
    assert_eq!(got["keys"]["missing"], Value::Null);
    assert_eq!(got["keys"]["_read_slot_data_1"], json!({"seed": 42}));
    assert_eq!(got["keys"]["_read_client_status_0_2"], 5);
    assert_eq!(got["id"], 3);

    alice
        .send(json!({"cmd": "Set", "key": "_read_x", "operations": []}))
        .await;
    assert_eq!(alice.expect("InvalidPacket").await["original_cmd"], "Set");
    server.stop().await;
}

#[tokio::test]
async fn unauthenticated_and_unknown_packets_are_rejected() {
    let server = start(None).await;
    let mut c = Client::open(&server).await;
    c.send(json!({"cmd": "LocationChecks", "locations": [1]}))
        .await;
    assert_eq!(
        c.expect("InvalidPacket").await["original_cmd"],
        "LocationChecks"
    );
    c.send(json!({"cmd": "Teleport"})).await;
    assert_eq!(c.expect("InvalidPacket").await["type"], "cmd");
    server.stop().await;
}

#[tokio::test]
async fn progress_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("room.json");

    let server = start(Some(save.clone())).await;
    let mut alice = Client::connect(&server, "Alice", "Hollow Knight", 7).await;
    alice
        .send(json!({"cmd": "LocationChecks", "locations": [100]}))
        .await;
    alice.expect("RoomUpdate").await;
    server.stop().await;

    let server = start(Some(save)).await;
    let mut bob = Client::open(&server).await;
    bob.send(json!({
        "cmd": "Connect", "game": "Test Game", "name": "Bob", "uuid": "u",
        "version": {"major": 0, "minor": 6, "build": 0}, "items_handling": 7, "tags": []
    }))
    .await;
    bob.expect("Connected").await;
    let items = bob.expect("ReceivedItems").await;
    assert_eq!(items["items"].as_array().unwrap().len(), 2); // start item + Sword

    let mut alice = Client::open(&server).await;
    alice
        .send(json!({
            "cmd": "Connect", "game": "Hollow Knight", "name": "Alice", "uuid": "u",
            "version": {"major": 0, "minor": 6, "build": 0}, "items_handling": 7, "tags": []
        }))
        .await;
    let connected = alice.expect("Connected").await;
    assert_eq!(connected["checked_locations"], json!([100]));
    server.stop().await;
}

#[tokio::test]
async fn overlay_serves_the_page_and_the_room_state() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let data =
        net_server::MultiData::from_json(include_str!("../examples/demo-multidata.json")).unwrap();
    let server = net_server::SynchroServer::bind(([127, 0, 0, 1], 0).into(), data, None)
        .await
        .unwrap()
        .spawn()
        .unwrap();
    let overlay =
        net_server::overlay::spawn_overlay(([127, 0, 0, 1], 0).into(), server.room.clone())
            .await
            .unwrap();
    async fn get(addr: std::net::SocketAddr, path: &str) -> String {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }
    let page = get(overlay.addr, "/?events=3").await;
    assert!(page.starts_with("HTTP/1.1 200"));
    assert!(page.contains("SYNCHRO"));
    let state = get(overlay.addr, "/state.json").await;
    let body = state.split("\r\n\r\n").nth(1).unwrap();
    let json: serde_json::Value = serde_json::from_str(body).unwrap();
    assert!(json["players"].as_array().unwrap().len() >= 2);
    assert!(json["hints"].is_array());
    assert!(get(overlay.addr, "/nope").await.starts_with("HTTP/1.1 404"));
    overlay.stop().await;
    server.stop().await;
}

/// Next CommandResult text.
async fn command_result(c: &mut Client) -> String {
    let p = c.expect("PrintJSON").await;
    if p["type"] == "CommandResult" {
        return p["data"][0]["text"].as_str().unwrap().to_string();
    }
    Box::pin(command_result(c)).await
}

#[tokio::test]
async fn chat_commands() {
    let server = start(None).await;
    let mut alice = Client::connect(&server, "Alice", "Hollow Knight", 7).await;

    // no points yet: a hint costs 1 (10% of 3 locations, at least 1)
    alice
        .send(json!({"cmd": "Say", "text": "!hint crystal"}))
        .await;
    assert!(command_result(&mut alice)
        .await
        .contains("Not enough hint points"));

    // one check gives a point; the hint names Bob's Chest
    alice
        .send(json!({"cmd": "LocationChecks", "locations": [101]}))
        .await;
    alice.expect("RoomUpdate").await;
    alice
        .send(json!({"cmd": "Say", "text": "!hint crystal"}))
        .await;
    let points = alice.expect("RoomUpdate").await;
    assert_eq!(points["hint_points"], 0);
    let snapshot = server.room.lock().await.snapshot();
    assert_eq!(snapshot.hints.len(), 1);
    assert_eq!(snapshot.hints[0].item, "Crystal Heart");
    assert_eq!(snapshot.hints[0].location, "Chest");
    assert_eq!(snapshot.hints[0].finder, "Bob");

    alice
        .send(json!({"cmd": "Say", "text": "!hint Nothing Like It"}))
        .await;
    assert!(command_result(&mut alice).await.contains("No item called"));

    // remaining is "goal": only after the goal
    alice
        .send(json!({"cmd": "Say", "text": "!remaining"}))
        .await;
    assert!(command_result(&mut alice).await.contains("not allowed"));

    // release is "auto": only after the goal
    alice.send(json!({"cmd": "Say", "text": "!release"})).await;
    assert!(command_result(&mut alice).await.contains("not allowed"));

    alice.send(json!({"cmd": "Say", "text": "!players"})).await;
    let players = command_result(&mut alice).await;
    assert!(
        players.contains("Alice (Hollow Knight): connected, 1/3 checks"),
        "{players}"
    );
    assert!(players.contains("Bob (Test Game): offline"), "{players}");

    // after the goal, !remaining lists what is still out there
    alice
        .send(json!({"cmd": "StatusUpdate", "status": 30}))
        .await;
    alice
        .send(json!({"cmd": "Say", "text": "!remaining"}))
        .await;
    let left = command_result(&mut alice).await;
    assert!(
        left.contains("Crystal Heart") || left.contains("No items left"),
        "{left}"
    );
    server.stop().await;
}
