//! Every `config.yml` shipped in `packages/game-configs` must load as a `GameConfig`.

use engine_generator::config::GameConfig;
use std::collections::HashSet;
use std::path::PathBuf;

fn configs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../game-configs")
}

#[test]
fn all_game_configs_parse_and_are_consistent() {
    let mut count = 0;
    for entry in std::fs::read_dir(configs_dir()).expect("game-configs dir") {
        let path = entry.unwrap().path().join("config.yml");
        if !path.exists() {
            continue;
        }
        let yaml = std::fs::read_to_string(&path).unwrap();
        let cfg = GameConfig::from_yaml(&yaml)
            .unwrap_or_else(|e| panic!("{} does not parse: {e}", path.display()));

        let item_ids: HashSet<i64> = cfg.items.iter().map(|i| i.id).collect();
        assert_eq!(
            item_ids.len(),
            cfg.items.len(),
            "{}: duplicate item id",
            cfg.game_id
        );
        let loc_ids: HashSet<i64> = cfg.locations.iter().map(|l| l.id).collect();
        assert_eq!(
            loc_ids.len(),
            cfg.locations.len(),
            "{}: duplicate location id",
            cfg.game_id
        );

        // Configs without a region graph (like the Archipelago import) put everything in reach.
        if cfg.regions.is_empty() {
            count += 1;
            continue;
        }
        let regions: HashSet<&str> = cfg.regions.iter().map(|r| r.name.as_str()).collect();
        for loc in &cfg.locations {
            assert!(
                regions.contains(loc.region.as_str()),
                "{}: location '{}' is in unknown region '{}'",
                cfg.game_id,
                loc.name,
                loc.region
            );
        }
        for region in &cfg.regions {
            for exit in &region.connects_to {
                assert!(
                    regions.contains(exit.region.as_str()),
                    "{}: region '{}' connects to unknown region '{}'",
                    cfg.game_id,
                    region.name,
                    exit.region
                );
            }
        }
        count += 1;
    }
    assert!(
        count >= 6,
        "expected at least 6 game configs, found {count}"
    );
}

#[test]
fn archipelago_games_have_a_pinned_world() {
    for game in ["elden-ring", "breath-of-the-wild", "silksong"] {
        let yaml = std::fs::read_to_string(configs_dir().join(game).join("config.yml")).unwrap();
        let cfg = GameConfig::from_yaml(&yaml).unwrap();
        let world = cfg.world.unwrap_or_else(|| panic!("{game}: no world"));
        assert!(world.file.ends_with(".apworld"), "{game}");
        assert!(world.url.starts_with("https://"), "{game}");
        assert_eq!(world.sha256.len(), 64, "{game}");
        assert!(
            world.sha256.chars().all(|c| c.is_ascii_hexdigit()),
            "{game}"
        );
    }
}
