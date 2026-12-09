//! The generated multiworld a room is hosted from.
//!
//! This is Synchro's own JSON format (written by the generator), not Archipelago's
//! `.archipelago` file. It holds everything the server needs: slots, item placements
//! and the data package of every game.

use crate::protocol::{ClassTag, GameData, NetworkItem, LOCATION_SERVER};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MultiData {
    pub seed_name: String,
    #[serde(default)]
    pub options: ServerOptions,
    pub slots: Vec<SlotInfo>,
    /// `slot → location id → placement` for every location of every slot.
    pub locations: BTreeMap<u32, BTreeMap<i64, Placement>>,
    /// Data package per game name.
    pub datapackage: BTreeMap<String, GameData>,
    /// Locations reachable at each step of a full playthrough (`slot → location ids`),
    /// sphere 1 first. Used for path hints; empty when the generator gave none.
    #[serde(default)]
    pub spheres: Vec<BTreeMap<u32, Vec<i64>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServerOptions {
    #[serde(default)]
    pub password: Option<String>,
    /// Percentage of a slot's locations a hint costs.
    #[serde(default = "default_hint_cost")]
    pub hint_cost: u32,
    #[serde(default = "default_check_points")]
    pub location_check_points: u32,
    #[serde(default = "default_release")]
    pub release: u8,
    #[serde(default = "default_release")]
    pub collect: u8,
    #[serde(default = "default_remaining")]
    pub remaining: u8,
    /// DeathLink amnesty: only one death in this many is sent to the others (1 = every death).
    #[serde(default = "default_one")]
    pub death_link_amnesty: u32,
    /// `!path` hints: a path hint costs this many normal hints; 0 turns them off.
    #[serde(default = "default_path_hint_cost")]
    pub path_hint_cost: u32,
}

fn default_one() -> u32 {
    1
}
fn default_path_hint_cost() -> u32 {
    3
}

fn default_hint_cost() -> u32 {
    10
}
fn default_check_points() -> u32 {
    1
}
fn default_release() -> u8 {
    crate::protocol::permission::AUTO
}
fn default_remaining() -> u8 {
    crate::protocol::permission::GOAL
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            password: None,
            hint_cost: default_hint_cost(),
            location_check_points: default_check_points(),
            release: default_release(),
            collect: default_release(),
            remaining: default_remaining(),
            death_link_amnesty: default_one(),
            path_hint_cost: default_path_hint_cost(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SlotInfo {
    /// Slot number, starting at 1.
    pub slot: u32,
    pub name: String,
    /// Game name exactly as the Archipelago client sends it, e.g. `Hollow Knight`.
    pub game: String,
    #[serde(default)]
    pub slot_data: serde_json::Value,
    #[serde(default)]
    pub start_inventory: Vec<StartItem>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct StartItem {
    pub item: i64,
    #[serde(default)]
    pub flags: u8,
}

/// The item sitting on a location, and who receives it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Placement {
    pub item: i64,
    /// Receiving slot.
    pub player: u32,
    #[serde(default)]
    pub flags: u8,
}

impl MultiData {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut data: MultiData = serde_json::from_str(json).map_err(|e| e.to_string())?;
        data.validate()?;
        data.fill_checksums();
        Ok(data)
    }

    pub fn slot(&self, slot: u32) -> Option<&SlotInfo> {
        self.slots.iter().find(|s| s.slot == slot)
    }

    pub fn slot_by_name(&self, name: &str) -> Option<&SlotInfo> {
        self.slots.iter().find(|s| s.name == name)
    }

    pub fn games(&self) -> Vec<String> {
        let mut games: Vec<String> = self.slots.iter().map(|s| s.game.clone()).collect();
        games.sort();
        games.dedup();
        games
    }

    /// Start inventory of a slot as Archipelago sends it (location -2, found by slot 0).
    pub fn start_items(&self, slot: u32) -> Vec<NetworkItem> {
        self.slot(slot)
            .map(|s| {
                s.start_inventory
                    .iter()
                    .map(|i| NetworkItem {
                        item: i.item,
                        location: LOCATION_SERVER,
                        player: 0,
                        flags: i.flags,
                        class: ClassTag,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn validate(&self) -> Result<(), String> {
        for s in &self.slots {
            if s.slot == 0 {
                return Err("slot numbers start at 1".into());
            }
            if self.slots.iter().filter(|o| o.slot == s.slot).count() > 1 {
                return Err(format!("duplicate slot {}", s.slot));
            }
            if self.slots.iter().filter(|o| o.name == s.name).count() > 1 {
                return Err(format!("duplicate slot name {}", s.name));
            }
        }
        for (finder, locs) in &self.locations {
            if self.slot(*finder).is_none() {
                return Err(format!("locations for unknown slot {finder}"));
            }
            for (loc, p) in locs {
                if self.slot(p.player).is_none() {
                    return Err(format!(
                        "location {loc} of slot {finder} gives an item to unknown slot {}",
                        p.player
                    ));
                }
            }
        }
        Ok(())
    }

    /// Compute missing data package checksums (SHA-256 of the sorted name→id maps).
    pub fn fill_checksums(&mut self) {
        for data in self.datapackage.values_mut() {
            if data.checksum.is_empty() {
                let canonical = serde_json::json!({
                    "item_name_to_id": data.item_name_to_id,
                    "location_name_to_id": data.location_name_to_id,
                });
                let digest = Sha256::digest(canonical.to_string().as_bytes());
                data.checksum = format!("{digest:x}");
            }
        }
    }
}
