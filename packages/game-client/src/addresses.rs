//! The address file: where each check, item and Aloy's health live in the game's memory.
//!
//! ```yaml
//! processes: ["HorizonZeroDawn.exe", "HorizonZeroDawnRemastered.exe"]
//! checks:
//!   "Machine - Watcher": { path: [0x2A1B3C0, 0x18, 0x40], type: u32 }   # done at >= 1
//!   "Metal Flower #1":   { path: [0x2A1C000], type: u8, bit: 3 }        # done when the bit is set
//! items:
//!   "Ropecaster":        { path: [0x2A1D000, 0x20], type: u8, op: set, value: 1 }
//!   "Metal Shards (250)": { path: [0x2A1D000, 0x88], type: u32, op: add, value: 250 }
//! health: { path: [0x2A1E000, 0x10, 0x2C], type: f32 }
//! goal: { path: [0x2A1F000], type: u8 }
//! ```
//!
//! A `path` starts at the game module's base: the first number is an offset from it, each
//! next one follows a pointer (read 8 bytes there) and adds the offset. An empty path means
//! "not found yet": that check or item is skipped and listed by `--status`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    U8,
    U16,
    U32,
    I32,
    F32,
}

impl Kind {
    pub fn size(self) -> usize {
        match self {
            Kind::U8 => 1,
            Kind::U16 => 2,
            Kind::U32 | Kind::I32 | Kind::F32 => 4,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Location {
    #[serde(default)]
    pub path: Vec<u64>,
    #[serde(default, rename = "type")]
    pub kind: Kind,
    /// Read or write this one bit of the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit: Option<u8>,
}

impl Location {
    pub fn mapped(&self) -> bool {
        !self.path.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Check {
    #[serde(flatten)]
    pub at: Location,
    /// Done once the value reaches this (a counter of kills, a quest stage...).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub at_least: f64,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    /// Write `value` (or set the bit).
    #[default]
    Set,
    /// Add `value` to what is there (ammo, shards, a stack of potions).
    Add,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Grant {
    #[serde(flatten)]
    pub at: Location,
    #[serde(default)]
    pub op: Op,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub value: f64,
}

fn one() -> f64 {
    1.0
}
fn is_one(v: &f64) -> bool {
    *v == 1.0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Addresses {
    /// Executable names to attach to, first found wins.
    pub processes: Vec<String>,
    /// Module whose base the paths start from; defaults to the executable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// Location name (as in the game's world) -> where the game marks it done.
    #[serde(default)]
    pub checks: BTreeMap<String, Check>,
    /// Item name -> how to give it to the player.
    #[serde(default)]
    pub items: BTreeMap<String, Grant>,
    /// The player's health, for DeathLink: a death is health going from above 0 to 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<Location>,
    /// Set when the game is won (credits, final boss down).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Check>,
}

impl Addresses {
    pub fn from_yaml(yaml: &str) -> anyhow::Result<Self> {
        Ok(serde_yaml::from_str(yaml)?)
    }

    /// An empty file listing every check and item of the game, to fill in.
    pub fn template(config: &engine_generator::config::GameConfig, processes: &[&str]) -> Self {
        Addresses {
            processes: processes.iter().map(|p| p.to_string()).collect(),
            module: None,
            checks: config
                .locations
                .iter()
                .map(|l| (l.name.clone(), Check::default_unmapped()))
                .collect(),
            items: config
                .items
                .iter()
                .map(|i| (i.name.clone(), Grant::default_unmapped()))
                .collect(),
            health: Some(Location::default()),
            goal: Some(Check::default_unmapped()),
        }
    }

    pub fn to_yaml(&self) -> String {
        serde_yaml::to_string(self).unwrap_or_default()
    }

    /// (mapped, total) checks and items, for the status line.
    pub fn coverage(&self) -> ((usize, usize), (usize, usize)) {
        let c = self.checks.values().filter(|c| c.at.mapped()).count();
        let i = self.items.values().filter(|g| g.at.mapped()).count();
        ((c, self.checks.len()), (i, self.items.len()))
    }
}

impl Check {
    fn default_unmapped() -> Self {
        Check {
            at: Location::default(),
            at_least: 1.0,
        }
    }
}

impl Grant {
    fn default_unmapped() -> Self {
        Grant {
            at: Location::default(),
            op: Op::Set,
            value: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hex_paths_bits_and_defaults() {
        let a = Addresses::from_yaml(
            r#"
processes: ["HorizonZeroDawn.exe"]
checks:
  "Machine - Watcher": { path: [0x2A1B3C0, 0x18], type: u32, at_least: 3 }
  "Metal Flower #1": { path: [0x10], bit: 3 }
  "Vantage #1": {}
items:
  "Ropecaster": { path: [0x20] }
  "Metal Shards (250)": { path: [0x30], type: u32, op: add, value: 250 }
health: { path: [0x40, 0x8], type: f32 }
"#,
        )
        .unwrap();
        let w = &a.checks["Machine - Watcher"];
        assert_eq!(w.at.path, vec![0x2A1B3C0, 0x18]);
        assert_eq!(w.at.kind, Kind::U32);
        assert_eq!(w.at_least, 3.0);
        assert_eq!(a.checks["Metal Flower #1"].at.bit, Some(3));
        assert_eq!(a.checks["Metal Flower #1"].at_least, 1.0);
        assert!(!a.checks["Vantage #1"].at.mapped());
        assert_eq!(a.items["Ropecaster"].op, Op::Set);
        assert_eq!(a.items["Metal Shards (250)"].value, 250.0);
        assert_eq!(a.coverage(), ((2, 3), (2, 2)));
    }

    #[test]
    fn template_lists_every_check_and_item_of_horizon() {
        let config = engine_generator::config::GameConfig::from_yaml(crate::HZD_CONFIG).unwrap();
        let t = Addresses::template(&config, &["HorizonZeroDawn.exe"]);
        assert_eq!(t.checks.len(), 224);
        assert_eq!(t.items.len(), config.items.len());
        let back = Addresses::from_yaml(&t.to_yaml()).unwrap();
        assert_eq!(back, t);
        assert_eq!(back.coverage().0, (0, 224));
    }
}
