//! Synchro seed generator: game configs, access rules and multiworld fill.

pub mod config;
pub mod generator;
pub mod pathfinder;
pub mod rules;
pub mod world;

pub use generator::{GenerationResult, Generator, PlayerSettings};
pub use pathfinder::Pathfinder;

/// Load every `config.yml` under a `game-configs` directory.
pub fn load_configs(dir: &std::path::Path) -> Result<Vec<config::GameConfig>, String> {
    let mut configs = vec![];
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path().join("config.yml");
        if !path.exists() {
            continue;
        }
        let yaml =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        configs.push(
            config::GameConfig::from_yaml(&yaml).map_err(|e| format!("{}: {e}", path.display()))?,
        );
    }
    Ok(configs)
}
