//! Game definitions loaded from `packages/game-configs/<game-id>/config.yml`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameConfig {
    pub name: String,
    pub version: String,
    pub game_id: String,
    pub platform: Platform,
    #[serde(default)]
    pub steam_app_id: Option<u64>,
    /// Game name the Archipelago client sends in `Connect`; defaults to `name`.
    #[serde(default)]
    pub archipelago_name: Option<String>,
    pub items: Vec<Item>,
    pub locations: Vec<Location>,
    /// Region graph. When empty, every location is in reach and only its rules matter.
    #[serde(default)]
    pub regions: Vec<Region>,
    /// Logical milestones: when reachable they grant a token of the same name (or `grants`).
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default = "default_start_region")]
    pub start_region: String,
    /// Rule the player must satisfy to finish. Defaults to "every location is reachable".
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub options: serde_yaml::Value,
    /// Items or tokens every player of this game starts with.
    #[serde(default)]
    pub start_inventory: Vec<String>,
    /// Full Archipelago data package of the game, when it holds more names than this
    /// config uses (clients resolve names through it). Derived from items/locations otherwise.
    #[serde(default)]
    pub datapackage: Option<DataPackageNames>,
    /// Fixed `slot_data` sent to the game client; the generator adds `seed`.
    #[serde(default)]
    pub slot_data: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataPackageNames {
    pub item_name_to_id: BTreeMap<String, i64>,
    pub location_name_to_id: BTreeMap<String, i64>,
}

fn default_start_region() -> String {
    "Menu".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Steam,
    Emulator,
    Native,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub classification: ItemClassification,
    /// Copies of this item in the pool.
    #[serde(default = "one")]
    pub count: u32,
    /// Extra logic tokens granted when collected, e.g. `Mantis Claw` → `LEFTCLAW: 1`.
    /// Fractions are allowed (Archipelago's King Fragment counts as half a charm).
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ItemClassification {
    Progression,
    Useful,
    Filler,
    Trap,
}

impl ItemClassification {
    /// `NetworkItem.flags` value for this classification.
    pub fn flags(self) -> u8 {
        match self {
            ItemClassification::Progression => 0b001,
            ItemClassification::Useful => 0b010,
            ItemClassification::Trap => 0b100,
            ItemClassification::Filler => 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    pub id: i64,
    pub name: String,
    pub region: String,
    #[serde(default)]
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Region {
    pub name: String,
    #[serde(default)]
    pub connects_to: Vec<RegionConnection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionConnection {
    pub region: String,
    #[serde(default)]
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub name: String,
    #[serde(default = "default_start_region")]
    pub region: String,
    #[serde(default)]
    pub rules: Vec<String>,
    /// Token granted; defaults to the event name.
    #[serde(default)]
    pub grants: Option<String>,
    /// Extra tokens granted, like an item's `effects`.
    #[serde(default)]
    pub effects: BTreeMap<String, f64>,
}

impl GameConfig {
    pub fn from_yaml(yaml: &str) -> Result<Self, serde_yaml::Error> {
        serde_yaml::from_str(yaml)
    }

    pub fn ap_name(&self) -> &str {
        self.archipelago_name.as_deref().unwrap_or(&self.name)
    }

    /// Default value of each option declared under `options:` (`{ type, default }` entries).
    pub fn option_defaults(&self) -> BTreeMap<String, serde_json::Value> {
        let mut out = BTreeMap::new();
        if let serde_yaml::Value::Mapping(map) = &self.options {
            for (k, v) in map {
                let (Some(key), Some(default)) = (k.as_str(), v.get("default")) else {
                    continue;
                };
                if let Ok(json) = serde_json::to_value(default) {
                    out.insert(key.to_string(), json);
                }
            }
        }
        out
    }
}
