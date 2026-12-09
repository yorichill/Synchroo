//! Archipelago-compatible network protocol.
//!
//! Reference: Archipelago `docs/network protocol.md`. Every WebSocket message is a JSON
//! *list* of commands, each command being an object with a `cmd` key.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

// ── Server → Client ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd")]
pub enum ServerPacket {
    RoomInfo(RoomInfo),
    ConnectionRefused(ConnectionRefused),
    Connected(Connected),
    ReceivedItems(ReceivedItems),
    LocationInfo(LocationInfo),
    RoomUpdate(RoomUpdate),
    #[serde(rename = "PrintJSON")]
    PrintJson(PrintJson),
    DataPackage(DataPackage),
    Bounced(Bounced),
    InvalidPacket(InvalidPacket),
    Retrieved(Retrieved),
    SetReply(SetReply),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoomInfo {
    pub version: NetworkVersion,
    pub generator_version: NetworkVersion,
    pub tags: Vec<String>,
    pub password: bool,
    pub permissions: BTreeMap<String, u8>,
    pub hint_cost: u32,
    pub location_check_points: u32,
    pub games: Vec<String>,
    pub datapackage_checksums: BTreeMap<String, String>,
    pub seed_name: String,
    pub time: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConnectionRefused {
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Connected {
    pub team: u32,
    pub slot: u32,
    pub players: Vec<NetworkPlayer>,
    pub missing_locations: Vec<i64>,
    pub checked_locations: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot_data: Option<Value>,
    /// Keys are slot numbers serialized as strings (JSON object keys).
    pub slot_info: BTreeMap<String, NetworkSlot>,
    pub hint_points: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReceivedItems {
    pub index: usize,
    pub items: Vec<NetworkItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocationInfo {
    pub locations: Vec<NetworkItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RoomUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_locations: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub players: Option<Vec<NetworkPlayer>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint_points: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PrintJson {
    pub data: Vec<JsonMessagePart>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub msg_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receiving: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<NetworkItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct JsonMessagePart {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub part_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player: Option<u32>,
}

impl JsonMessagePart {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Default::default()
        }
    }

    pub fn player_id(slot: u32) -> Self {
        Self {
            part_type: Some("player_id".into()),
            text: Some(slot.to_string()),
            ..Default::default()
        }
    }

    pub fn item_id(item: i64, flags: u8, owner: u32) -> Self {
        Self {
            part_type: Some("item_id".into()),
            text: Some(item.to_string()),
            flags: Some(flags),
            player: Some(owner),
            ..Default::default()
        }
    }

    pub fn location_id(location: i64, owner: u32) -> Self {
        Self {
            part_type: Some("location_id".into()),
            text: Some(location.to_string()),
            player: Some(owner),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DataPackage {
    pub data: DataPackageObject,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DataPackageObject {
    pub games: BTreeMap<String, GameData>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GameData {
    pub item_name_to_id: BTreeMap<String, i64>,
    pub location_name_to_id: BTreeMap<String, i64>,
    #[serde(default)]
    pub checksum: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Bounced {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teams: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub games: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slots: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    #[serde(default)]
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InvalidPacket {
    #[serde(rename = "type")]
    pub problem: String,
    pub original_cmd: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Retrieved {
    pub keys: Map<String, Value>,
    /// Extra arguments of the `Get` packet, echoed back.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetReply {
    pub key: String,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_value: Option<Value>,
    pub slot: u32,
    /// Extra arguments of the `Set` packet, echoed back.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

// ── Client → Server ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd")]
pub enum ClientPacket {
    Connect(Connect),
    ConnectUpdate(ConnectUpdate),
    Sync,
    LocationChecks(LocationChecks),
    LocationScouts(LocationScouts),
    CreateHints(CreateHints),
    StatusUpdate(StatusUpdate),
    Say(Say),
    GetDataPackage(GetDataPackage),
    Bounce(Bounce),
    Get(Get),
    Set(Set),
    SetNotify(SetNotify),
}

/// Commands this server understands; anything else is answered with `InvalidPacket`.
pub const KNOWN_CLIENT_COMMANDS: &[&str] = &[
    "Connect",
    "ConnectUpdate",
    "Sync",
    "LocationChecks",
    "LocationScouts",
    "CreateHints",
    "StatusUpdate",
    "Say",
    "GetDataPackage",
    "Bounce",
    "Get",
    "Set",
    "SetNotify",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Connect {
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub game: Option<String>,
    pub name: String,
    #[serde(default)]
    pub uuid: String,
    pub version: NetworkVersion,
    pub items_handling: u8,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_true")]
    pub slot_data: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConnectUpdate {
    #[serde(default)]
    pub items_handling: Option<u8>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocationChecks {
    pub locations: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocationScouts {
    pub locations: Vec<i64>,
    #[serde(default)]
    pub create_as_hint: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CreateHints {
    pub locations: Vec<i64>,
    #[serde(default)]
    pub player: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusUpdate {
    pub status: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Say {
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GetDataPackage {
    #[serde(default)]
    pub games: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Bounce {
    #[serde(default)]
    pub teams: Option<Vec<u32>>,
    #[serde(default)]
    pub games: Option<Vec<String>>,
    #[serde(default)]
    pub slots: Option<Vec<u32>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub operator: Option<String>,
    #[serde(default)]
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Get {
    pub keys: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Set {
    pub key: String,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub want_reply: bool,
    pub operations: Vec<DataStorageOperation>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DataStorageOperation {
    pub operation: String,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SetNotify {
    pub keys: Vec<String>,
}

/// The `"class"` key Archipelago's Python clients use to rebuild NamedTuples
/// (`NetworkItem`, `NetworkSlot`…). Without it they get plain dicts and crash.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ClassTag<const K: u8>;

pub const CLASS_NETWORK_ITEM: u8 = 0;
pub const CLASS_NETWORK_PLAYER: u8 = 1;
pub const CLASS_NETWORK_SLOT: u8 = 2;
pub const CLASS_HINT: u8 = 3;

impl<const K: u8> ClassTag<K> {
    pub const fn name() -> &'static str {
        match K {
            CLASS_NETWORK_ITEM => "NetworkItem",
            CLASS_NETWORK_PLAYER => "NetworkPlayer",
            CLASS_NETWORK_SLOT => "NetworkSlot",
            _ => "Hint",
        }
    }
}

impl<const K: u8> Serialize for ClassTag<K> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(Self::name())
    }
}

impl<'de, const K: u8> Deserialize<'de> for ClassTag<K> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let _ = serde::de::IgnoredAny::deserialize(d)?;
        Ok(ClassTag)
    }
}

// ── Shared structures ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkItem {
    pub item: i64,
    pub location: i64,
    /// Finding player, except in `LocationInfo` where it is the receiving player.
    pub player: u32,
    pub flags: u8,
    #[serde(default)]
    pub class: ClassTag<CLASS_NETWORK_ITEM>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkPlayer {
    pub team: u32,
    pub slot: u32,
    pub alias: String,
    pub name: String,
    #[serde(default)]
    pub class: ClassTag<CLASS_NETWORK_PLAYER>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkSlot {
    pub name: String,
    pub game: String,
    #[serde(rename = "type")]
    pub slot_type: u8,
    pub group_members: Vec<u32>,
    #[serde(default)]
    pub class: ClassTag<CLASS_NETWORK_SLOT>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetworkVersion {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    #[serde(default = "version_class")]
    pub class: String,
}

fn version_class() -> String {
    "Version".into()
}

impl Default for NetworkVersion {
    /// Archipelago protocol version this server speaks.
    fn default() -> Self {
        Self {
            major: 0,
            minor: 6,
            build: 0,
            class: version_class(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hint {
    pub receiving_player: u32,
    pub finding_player: u32,
    pub location: i64,
    pub item: i64,
    pub found: bool,
    #[serde(default)]
    pub entrance: String,
    #[serde(default)]
    pub item_flags: u8,
    #[serde(default)]
    pub status: u8,
    #[serde(default)]
    pub class: ClassTag<CLASS_HINT>,
}

pub mod client_status {
    pub const UNKNOWN: u8 = 0;
    pub const CONNECTED: u8 = 5;
    pub const READY: u8 = 10;
    pub const PLAYING: u8 = 20;
    pub const GOAL: u8 = 30;
}

pub mod hint_status {
    pub const UNSPECIFIED: u8 = 0;
    pub const AVOID: u8 = 20;
    pub const PRIORITY: u8 = 30;
    pub const FOUND: u8 = 40;
}

pub mod permission {
    pub const DISABLED: u8 = 0b000;
    pub const ENABLED: u8 = 0b001;
    pub const GOAL: u8 = 0b010;
    pub const AUTO: u8 = 0b110;
    pub const AUTO_ENABLED: u8 = 0b111;
}

// items_handling flags
pub const ITEMS_HANDLING_REMOTE: u8 = 0b001;
pub const ITEMS_HANDLING_OWN_WORLD: u8 = 0b010;
pub const ITEMS_HANDLING_START_INV: u8 = 0b100;

// NetworkItem flags
pub const ITEM_FLAG_PROGRESSION: u8 = 0b001;
pub const ITEM_FLAG_USEFUL: u8 = 0b010;
pub const ITEM_FLAG_TRAP: u8 = 0b100;

/// Location id Archipelago uses for items granted by the server (start inventory).
pub const LOCATION_SERVER: i64 = -2;

/// Parse one WebSocket text message into its commands.
///
/// Each entry is either a parsed packet or an `InvalidPacket` to send back.
pub fn parse_client_message(
    text: &str,
) -> Result<Vec<Result<ClientPacket, InvalidPacket>>, String> {
    let raw: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    let commands = match raw {
        Value::Array(items) => items,
        other => vec![other],
    };
    Ok(commands.into_iter().map(parse_command).collect())
}

fn parse_command(value: Value) -> Result<ClientPacket, InvalidPacket> {
    let cmd = value.get("cmd").and_then(Value::as_str).map(str::to_owned);
    match cmd.as_deref() {
        Some(name) if KNOWN_CLIENT_COMMANDS.contains(&name) => serde_json::from_value(value)
            .map_err(|e| InvalidPacket {
                problem: "arguments".into(),
                original_cmd: cmd.clone(),
                text: e.to_string(),
            }),
        _ => Err(InvalidPacket {
            problem: "cmd".into(),
            text: format!("unknown command {cmd:?}"),
            original_cmd: cmd,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_connect_packet_from_an_archipelago_client() {
        let msg = r#"[{"cmd":"Connect","password":null,"game":"Hollow Knight","name":"Alice",
            "uuid":"abc","version":{"major":0,"minor":6,"build":1,"class":"Version"},
            "items_handling":7,"tags":["AP","DeathLink"],"slot_data":true}]"#;
        let packets = parse_client_message(msg).unwrap();
        match &packets[0] {
            Ok(ClientPacket::Connect(c)) => {
                assert_eq!(c.name, "Alice");
                assert_eq!(c.items_handling, 7);
                assert_eq!(c.tags, vec!["AP", "DeathLink"]);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn unknown_command_yields_invalid_packet() {
        let packets = parse_client_message(r#"[{"cmd":"Nope"}]"#).unwrap();
        let err = packets[0].as_ref().unwrap_err();
        assert_eq!(err.problem, "cmd");
        assert_eq!(err.original_cmd.as_deref(), Some("Nope"));
    }

    #[test]
    fn bad_arguments_yield_invalid_packet() {
        let packets =
            parse_client_message(r#"[{"cmd":"LocationChecks","locations":"x"}]"#).unwrap();
        assert_eq!(packets[0].as_ref().unwrap_err().problem, "arguments");
    }

    #[test]
    fn sync_has_no_arguments() {
        let packets = parse_client_message(r#"[{"cmd":"Sync"}]"#).unwrap();
        assert_eq!(packets[0], Ok(ClientPacket::Sync));
    }

    #[test]
    fn server_packets_serialize_with_ap_command_names() {
        let p = ServerPacket::PrintJson(PrintJson {
            data: vec![JsonMessagePart::text("hi")],
            msg_type: Some("Chat".into()),
            ..Default::default()
        });
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["cmd"], "PrintJSON");
        assert_eq!(v["type"], "Chat");
        assert!(v.get("receiving").is_none());
    }

    #[test]
    fn retrieved_echoes_extra_arguments_at_top_level() {
        let mut extra = Map::new();
        extra.insert("request_id".into(), Value::from(7));
        let p = ServerPacket::Retrieved(Retrieved {
            keys: Map::new(),
            extra,
        });
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["request_id"], 7);
    }
}
