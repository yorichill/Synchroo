//! Seed generation: beatability, determinism and clear errors.

use engine_generator::config::GameConfig;
use engine_generator::{load_configs, Generator, PlayerSettings};
use net_server::multidata::MultiData;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

/// A small game with a strict progression chain spread over regions:
/// Key A opens region 2, Key B opens region 3, the goal needs 2 Gems.
const CHAIN: &str = r#"
name: "Chain Game"
version: "1"
game_id: "chain"
platform: native
items:
  - { id: 1, name: "Key A", classification: progression }
  - { id: 2, name: "Key B", classification: progression }
  - { id: 3, name: "Gem", classification: progression, count: 2 }
  - { id: 4, name: "Boots", classification: useful, effects: { SPEED: 1 } }
  - { id: 5, name: "Coin", classification: filler }
  - { id: 6, name: "Slime Trap", classification: trap }
locations:
  - { id: 101, name: "Start Chest", region: "Menu" }
  - { id: 102, name: "Start Shelf", region: "Menu" }
  - { id: 201, name: "Cave Chest", region: "Cave" }
  - { id: 202, name: "Cave Ledge", region: "Cave", rules: ["SPEED || Key B"] }
  - { id: 301, name: "Tower Top", region: "Tower" }
  - { id: 302, name: "Tower Vault", region: "Tower", rules: ["Gem:1"] }
  - { id: 303, name: "Tower Secret", region: "Tower", rules: ["option:Secrets"] }
  - { id: 304, name: "Tower Bonus", region: "Tower" }
regions:
  - name: "Menu"
    connects_to: [ { region: "Cave", rules: ["Key A"] } ]
  - name: "Cave"
    connects_to: [ { region: "Tower", rules: ["Key B"] } ]
  - name: "Tower"
events:
  - { name: "Victory", region: "Tower", rules: ["Gem:2"] }
goal: "Victory"
options:
  Secrets: { type: toggle, default: true }
"#;

fn chain() -> GameConfig {
    GameConfig::from_yaml(CHAIN).unwrap()
}

fn players(names: &[&str]) -> Vec<PlayerSettings> {
    names
        .iter()
        .map(|n| PlayerSettings {
            name: n.to_string(),
            game: "chain".into(),
            options: BTreeMap::new(),
        })
        .collect()
}

/// Replay the seed from an empty inventory and check every player reaches Victory.
fn beatable(config: &GameConfig, data: &MultiData) -> bool {
    use engine_generator::rules::Rule;
    let slots: Vec<u32> = data.slots.iter().map(|s| s.slot).collect();
    let mut owned: BTreeMap<u32, BTreeMap<String, f64>> = BTreeMap::new();
    let mut checked: HashSet<(u32, i64)> = HashSet::new();
    let item_name = |id: i64| config.items.iter().find(|i| i.id == id).unwrap();
    let has = |inv: &BTreeMap<String, f64>, rule: &[String]| {
        let r = Rule::parse_all(rule).unwrap();
        let names: Vec<String> = inv.keys().cloned().collect();
        let mut lookup = |t: &str| names.iter().position(|n| n == t).or(Some(usize::MAX));
        let c = engine_generator::rules::Compiled::compile(&r, &mut lookup, &|_| true).unwrap();
        let counts: Vec<f64> = names.iter().map(|n| inv[n]).collect();
        // Unknown tokens map to usize::MAX: treat as 0 by checking manually.
        eval(&c, &counts)
    };
    fn eval(c: &engine_generator::rules::Compiled, counts: &[f64]) -> bool {
        use engine_generator::rules::Compiled::*;
        match c {
            True => true,
            False => false,
            Has(i, n) => counts.get(*i).copied().unwrap_or(0.0) >= f64::from(*n),
            All(v) => v.iter().all(|r| eval(r, counts)),
            Any(v) => v.iter().any(|r| eval(r, counts)),
        }
    }
    loop {
        let mut progress = false;
        for &slot in &slots {
            let inv = owned.entry(slot).or_default().clone();
            let region_ok = |region: &str| match region {
                "Menu" => true,
                "Cave" => has(&inv, &["Key A".into()]),
                _ => has(&inv, &["Key A && Key B".into()]),
            };
            for loc in &config.locations {
                if checked.contains(&(slot, loc.id))
                    || !region_ok(&loc.region)
                    || !has(&inv, &loc.rules)
                {
                    continue;
                }
                checked.insert((slot, loc.id));
                let p = data.locations[&slot][&loc.id];
                let item = item_name(p.item);
                let inv = owned.entry(p.player).or_default();
                *inv.entry(item.name.clone()).or_default() += 1.0;
                for (t, n) in &item.effects {
                    *inv.entry(t.clone()).or_default() += n;
                }
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    slots.iter().all(|s| {
        let inv = owned.get(s).cloned().unwrap_or_default();
        region_ok_all(&inv) && inv.get("Gem").copied().unwrap_or(0.0) >= 2.0
    })
}

fn region_ok_all(inv: &BTreeMap<String, f64>) -> bool {
    inv.contains_key("Key A") && inv.contains_key("Key B")
}

#[test]
fn every_seed_is_beatable_and_fills_every_location() {
    let config = chain();
    for seed in 0..200 {
        let result = Generator::new(seed)
            .generate(
                std::slice::from_ref(&config),
                &players(&["Alice", "Bob", "Cleo"]),
                Default::default(),
            )
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let data = &result.multidata;
        for slot in 1..=3 {
            assert_eq!(
                data.locations[&slot].len(),
                config.locations.len(),
                "seed {seed}"
            );
        }
        assert!(
            beatable(&config, data),
            "seed {seed} is not beatable:\n{}",
            result.spoiler
        );
    }
}

#[test]
fn items_cross_worlds() {
    let config = chain();
    let crossed = (0..50).any(|seed| {
        let r = Generator::new(seed)
            .generate(
                std::slice::from_ref(&config),
                &players(&["Alice", "Bob"]),
                Default::default(),
            )
            .unwrap();
        r.multidata.locations[&1].values().any(|p| p.player == 2)
    });
    assert!(crossed, "no item ever went from Alice's world to Bob");
}

#[test]
fn same_seed_same_result_different_seed_different_result() {
    let config = chain();
    let gen = |seed| {
        Generator::new(seed)
            .generate(
                std::slice::from_ref(&config),
                &players(&["Alice", "Bob"]),
                Default::default(),
            )
            .unwrap()
            .multidata
            .locations
    };
    assert_eq!(gen(7), gen(7));
    assert!((8..20).any(|s| gen(s) != gen(7)));
}

#[test]
fn multidata_is_ready_for_the_server() {
    let config = chain();
    let r = Generator::new(3)
        .generate(&[config], &players(&["Alice", "Bob"]), Default::default())
        .unwrap();
    let json = serde_json::to_string(&r.multidata).unwrap();
    let data = MultiData::from_json(&json).unwrap();
    let game = &data.datapackage["Chain Game"];
    assert_eq!(game.item_name_to_id["Key A"], 1);
    assert_eq!(game.location_name_to_id["Tower Vault"], 302);
    assert_eq!(game.checksum.len(), 64);
    assert_eq!(data.slots[1].game, "Chain Game");
    assert_eq!(data.slots[0].slot_data["options"]["Secrets"], true);
    // Progression items carry the progression flag.
    let key_a = data
        .locations
        .values()
        .flat_map(|l| l.values())
        .find(|p| p.item == 1)
        .unwrap();
    assert_eq!(key_a.flags, 1);
    assert!(r.spoiler.contains("Sphere 1:"));
}

#[test]
fn options_change_logic() {
    let mut config = chain();
    // With Secrets off, Tower Secret is left out of the seed instead of blocking it.
    let mut p = players(&["Alice"]);
    p[0].options
        .insert("Secrets".into(), serde_json::json!(false));
    config.goal = None; // goal = every location reachable
    let r = Generator::new(1)
        .generate(&[config], &p, Default::default())
        .unwrap();
    assert!(!r.multidata.locations[&1].contains_key(&303));
    assert_eq!(r.multidata.locations[&1].len(), 7);
}

#[test]
fn impossible_logic_is_reported() {
    let mut config = chain();
    config.locations[5].rules = vec!["Gem:3".into()];
    config.goal = None;
    let err = Generator::new(1)
        .generate(&[config], &players(&["Alice"]), Default::default())
        .unwrap_err();
    assert!(err.contains("Tower Vault"), "{err}");
}

#[test]
fn unknown_game_and_unknown_items_are_reported() {
    let err = Generator::new(1)
        .generate(
            &[chain()],
            &[PlayerSettings {
                name: "A".into(),
                game: "nope".into(),
                options: BTreeMap::new(),
            }],
            Default::default(),
        )
        .unwrap_err();
    assert!(err.contains("unknown game"));

    let mut config = chain();
    config.locations[0].rules = vec!["Hookshot".into()];
    let err = Generator::new(1)
        .generate(&[config], &players(&["Alice"]), Default::default())
        .unwrap_err();
    assert!(err.contains("Hookshot"), "{err}");
}

#[test]
fn every_shipped_config_compiles() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../game-configs");
    for config in load_configs(&dir).unwrap() {
        engine_generator::world::World::build(&config, 1, "P", &BTreeMap::new())
            .unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn hollow_knight_from_archipelago_generates_for_three_players() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../game-configs");
    let configs = load_configs(&dir).unwrap();
    let players: Vec<PlayerSettings> = ["A", "B", "C"]
        .iter()
        .map(|n| PlayerSettings {
            name: n.to_string(),
            game: "hollow-knight".into(),
            options: BTreeMap::new(),
        })
        .collect();
    let r = Generator::new(11)
        .generate(&configs, &players, Default::default())
        .unwrap();
    let data = &r.multidata;
    assert_eq!(data.slots[0].game, "Hollow Knight");
    // Archipelago ids: items and locations start at 0x1000000.
    assert!(data.locations[&1].keys().all(|id| *id >= 0x1000000));
    assert_eq!(data.locations[&1].len(), 203);
    let dp = &data.datapackage["Hollow Knight"];
    assert_eq!(dp.item_name_to_id["Mothwing_Cloak"], 0x1000005);
    // slot_data the Hollow Knight mod reads.
    for key in [
        "options",
        "location_costs",
        "notch_costs",
        "grub_count",
        "seed",
    ] {
        assert!(
            data.slots[0].slot_data.get(key).is_some(),
            "slot_data.{key} missing"
        );
    }
    assert!(!data.slots[0].start_inventory.is_empty());
}

#[test]
fn horizon_zero_dawn_generates_for_every_check_type() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../game-configs");
    let configs = load_configs(&dir).unwrap();
    // Enemies only, items only, quests only, everything; with and without the DLC.
    let modes = [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (true, true, true),
    ];
    for (enemies, collectibles, quests) in modes {
        for frozen_wilds in [true, false] {
            let options: BTreeMap<String, serde_json::Value> = [
                ("enemy_checks", enemies),
                ("collectible_checks", collectibles),
                ("quest_checks", quests),
                ("frozen_wilds", frozen_wilds),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), serde_json::json!(v)))
            .collect();
            let players = vec![
                PlayerSettings {
                    name: "Aloy".into(),
                    game: "horizon-zero-dawn".into(),
                    options,
                },
                PlayerSettings {
                    name: "Knight".into(),
                    game: "hollow-knight".into(),
                    options: BTreeMap::new(),
                },
            ];
            for seed in 1..=3 {
                let r = Generator::new(seed)
                    .generate(&configs, &players, Default::default())
                    .unwrap_or_else(|e| {
                        panic!(
                            "{enemies}/{collectibles}/{quests} dlc={frozen_wilds} seed={seed}: {e}"
                        )
                    });
                assert_eq!(r.multidata.slots[0].game, "Horizon Zero Dawn");
                // Checks per type, base game + Frozen Wilds.
                let dlc = usize::from(frozen_wilds);
                let expected = usize::from(enemies) * (38 + 6 * dlc)
                    + usize::from(collectibles) * (103 + 16 * dlc)
                    + usize::from(quests) * (42 + 19 * dlc);
                assert_eq!(r.multidata.locations[&1].len(), expected);
            }
        }
    }
}
