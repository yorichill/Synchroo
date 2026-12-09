//! Hybrid generation with a real Archipelago install. Skipped unless
//! `SYNCHRO_ARCHIPELAGO_DIR` points to one (with the Elden Ring world installed).

use engine_generator::{generate_session, load_configs, PlayerSettings};
use std::path::PathBuf;

#[test]
fn hollow_knight_and_elden_ring_through_archipelago() {
    let Some(dir) = std::env::var_os("SYNCHRO_ARCHIPELAGO_DIR") else {
        eprintln!("SYNCHRO_ARCHIPELAGO_DIR not set: skipped");
        return;
    };
    let configs =
        load_configs(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../game-configs")).unwrap();
    let players = vec![
        PlayerSettings {
            name: "Alice".into(),
            game: "hollow-knight".into(),
            options: Default::default(),
        },
        PlayerSettings {
            name: "Bob".into(),
            game: "elden-ring".into(),
            options: Default::default(),
        },
    ];
    let work = std::env::temp_dir().join(format!("synchro-ap-gen-{}", std::process::id()));
    let result = generate_session(
        &configs,
        &players,
        4242,
        Default::default(),
        Some(PathBuf::from(dir).as_path()),
        &work,
    )
    .unwrap();
    let md = &result.multidata;
    assert_eq!(md.slots[0].game, "Hollow Knight");
    assert_eq!(md.slots[1].game, "Elden Ring");
    assert!(md.slots[1].slot_data.get("apIdsToItemIds").is_some());
    // items cross between the two worlds
    assert!(md.locations[&2].values().any(|p| p.player == 1));
    assert!(md.locations[&1].values().any(|p| p.player == 2));
    assert!(!result.spoiler.is_empty());
    std::fs::remove_dir_all(&work).ok();
}
