//! `synchro-generate <players.yaml> [--configs dir] [--seed N] [--out dir]`
//!
//! players.yaml:
//! ```yaml
//! - { name: Alice, game: hollow-knight }
//! - { name: Bob, game: alttp, options: { goal: ganon } }
//! ```
//! Writes `<out>/<seed>.multidata.json` (for synchro-server) and `<out>/<seed>.spoiler.txt`.

use engine_generator::{load_configs, Generator, PlayerSettings};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut players_path = None;
    let mut configs = PathBuf::from("packages/game-configs");
    let mut out = PathBuf::from(".");
    let mut seed: Option<u64> = None;
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--configs" => configs = PathBuf::from(value()?),
            "--out" => out = PathBuf::from(value()?),
            "--seed" => seed = Some(value()?.parse().map_err(|e| format!("--seed: {e}"))?),
            "-h" | "--help" => {
                println!(
                    "usage: synchro-generate <players.yaml> [--configs dir] [--seed N] [--out dir]"
                );
                return Ok(());
            }
            _ if players_path.is_none() => players_path = Some(PathBuf::from(&a)),
            _ => return Err(format!("unexpected argument {a}")),
        }
    }
    let players_path = players_path.ok_or("missing players.yaml (see --help)")?;
    let players: Vec<PlayerSettings> = serde_yaml::from_str(
        &std::fs::read_to_string(&players_path)
            .map_err(|e| format!("{}: {e}", players_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", players_path.display()))?;
    let seed = seed.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(42, |d| d.as_nanos() as u64)
    });
    let configs = load_configs(&configs)?;
    let result = Generator::new(seed).generate(&configs, &players, Default::default())?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let base = out.join(&result.multidata.seed_name);
    let multidata_path = base.with_extension("multidata.json");
    std::fs::write(
        &multidata_path,
        serde_json::to_string_pretty(&result.multidata).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(base.with_extension("spoiler.txt"), &result.spoiler)
        .map_err(|e| e.to_string())?;
    println!("seed {seed} -> {}", multidata_path.display());
    Ok(())
}
