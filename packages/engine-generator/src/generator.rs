//! Multiworld seed generation with Archipelago-style assumed fill.
//!
//! 1. Each player's item pool is sized to their own location count.
//! 2. Progression items are placed one by one, assuming every other unplaced
//!    progression item is already owned: an item only goes to a location that is
//!    reachable without it, so every seed is beatable.
//! 3. Useful, trap and filler items fill the remaining locations at random.
//! 4. A final sweep from an empty inventory checks that every goal is reachable.

use crate::config::{GameConfig, ItemClassification};
use crate::world::{PlayerState, World};
use net_server::multidata::{MultiData, Placement, ServerOptions, SlotInfo, StartItem};
use net_server::protocol::GameData;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSettings {
    pub name: String,
    /// `game_id` of a config in `packages/game-configs`.
    pub game: String,
    #[serde(default)]
    pub options: BTreeMap<String, Value>,
}

#[derive(Debug, Clone)]
pub struct GenerationResult {
    pub seed: u64,
    pub multidata: MultiData,
    pub spoiler: String,
}

/// An item in the shared pool: (owner player index, item index in that world).
type PoolItem = (usize, usize);
/// A location: (player index, location index).
type Slot = (usize, usize);

pub struct Generator {
    pub seed: u64,
    /// Fill attempts before giving up (a dead-end fill restarts with a new shuffle).
    pub attempts: u32,
}

impl Generator {
    pub fn new(seed: u64) -> Self {
        Self { seed, attempts: 20 }
    }

    pub fn generate(
        &self,
        configs: &[GameConfig],
        players: &[PlayerSettings],
        server: ServerOptions,
    ) -> Result<GenerationResult, String> {
        if players.is_empty() {
            return Err("at least one player is needed".into());
        }
        let mut names = std::collections::HashSet::new();
        let mut worlds = vec![];
        for (i, p) in players.iter().enumerate() {
            if !names.insert(p.name.as_str()) {
                return Err(format!("player name {:?} is used twice", p.name));
            }
            let config = configs
                .iter()
                .find(|c| c.game_id == p.game)
                .ok_or_else(|| format!("unknown game {:?}", p.game))?;
            worlds.push(World::build(config, i as u32 + 1, &p.name, &p.options)?);
        }

        let mut rng = StdRng::seed_from_u64(self.seed);
        let mut last_error = String::new();
        for attempt in 0..self.attempts {
            let pools = build_pools(&worlds, &mut rng)?;
            match fill(&worlds, pools, &mut rng) {
                Ok(placements) => {
                    verify(&worlds, &placements)?;
                    let spoiler = spoiler(&worlds, &placements, self.seed);
                    let multidata = to_multidata(&worlds, &placements, server, self.seed, &mut rng);
                    return Ok(GenerationResult {
                        seed: self.seed,
                        multidata,
                        spoiler,
                    });
                }
                Err(e) => {
                    tracing::debug!("fill attempt {attempt} failed: {e}");
                    last_error = e;
                }
            }
        }
        Err(format!(
            "no valid placement after {} attempts: {last_error}",
            self.attempts
        ))
    }
}

/// Item pool of every world, sized to that world's location count.
fn build_pools(worlds: &[World], rng: &mut StdRng) -> Result<Vec<Vec<usize>>, String> {
    let mut pools = vec![];
    for w in worlds {
        let mut pool: Vec<usize> = w
            .items
            .iter()
            .enumerate()
            .flat_map(|(i, it)| std::iter::repeat_n(i, it.count as usize))
            .collect();
        let target = w.locations.len();
        // Too many items: drop filler, then traps, then useful ones.
        for class in [
            ItemClassification::Filler,
            ItemClassification::Trap,
            ItemClassification::Useful,
        ] {
            while pool.len() > target {
                let candidates: Vec<usize> = (0..pool.len())
                    .filter(|&k| w.items[pool[k]].class == class)
                    .collect();
                let Some(&k) = candidates.choose(rng) else {
                    break;
                };
                pool.swap_remove(k);
            }
        }
        if pool.len() > target {
            return Err(format!(
                "{} ({}): {} progression items for {} locations",
                w.game_id,
                w.player_name,
                pool.len(),
                target
            ));
        }
        let fillers: Vec<usize> = (0..w.items.len())
            .filter(|&i| w.items[i].class == ItemClassification::Filler)
            .collect();
        while pool.len() < target {
            let Some(&f) = fillers.choose(rng) else {
                return Err(format!(
                    "{} ({}): {} items for {} locations and no filler item to pad with",
                    w.game_id,
                    w.player_name,
                    pool.len(),
                    target
                ));
            };
            pool.push(f);
        }
        pools.push(pool);
    }
    Ok(pools)
}

/// Reachability of every location given placed items and a base inventory.
///
/// Returns each player's final state and which locations were reached.
fn sweep(
    worlds: &[World],
    placements: &[Vec<Option<PoolItem>>],
    mut states: Vec<PlayerState>,
) -> (Vec<PlayerState>, Vec<Vec<bool>>) {
    let mut reached: Vec<Vec<bool>> = worlds
        .iter()
        .map(|w| vec![false; w.locations.len()])
        .collect();
    loop {
        let mut changed = false;
        for (p, w) in worlds.iter().enumerate() {
            changed |= states[p].update_events(w);
            for l in 0..w.locations.len() {
                if reached[p][l] || !states[p].can_reach(w, l) {
                    continue;
                }
                reached[p][l] = true;
                if let Some((owner, item)) = placements[p][l] {
                    states[owner].collect(&worlds[owner].items[item]);
                    changed = true;
                }
            }
        }
        if !changed {
            return (states, reached);
        }
    }
}

fn fill(
    worlds: &[World],
    pools: Vec<Vec<usize>>,
    rng: &mut StdRng,
) -> Result<Vec<Vec<Option<PoolItem>>>, String> {
    let mut placements: Vec<Vec<Option<PoolItem>>> = worlds
        .iter()
        .map(|w| vec![None; w.locations.len()])
        .collect();

    let mut progression: Vec<PoolItem> = vec![];
    let mut others: Vec<PoolItem> = vec![];
    for (p, pool) in pools.into_iter().enumerate() {
        for i in pool {
            if worlds[p].items[i].class == ItemClassification::Progression {
                progression.push((p, i));
            } else {
                others.push((p, i));
            }
        }
    }
    progression.shuffle(rng);

    // Base inventory: every unplaced progression item, assumed owned.
    let mut base: Vec<PlayerState> = worlds.iter().map(PlayerState::new).collect();
    for &(p, i) in &progression {
        base[p].collect(&worlds[p].items[i]);
    }

    while let Some((owner, item)) = progression.pop() {
        base[owner].remove(&worlds[owner].items[item]);
        let (_, reached) = sweep(worlds, &placements, base.clone());
        let candidates: Vec<Slot> = reached
            .iter()
            .enumerate()
            .flat_map(|(p, locs)| {
                locs.iter()
                    .enumerate()
                    .filter(|&(_, r)| *r)
                    .map(move |(l, _)| (p, l))
            })
            .filter(|&(p, l)| placements[p][l].is_none())
            .collect();
        let Some(&(p, l)) = candidates.choose(rng) else {
            return Err(format!(
                "no reachable location left for {} ({})",
                worlds[owner].items[item].name, worlds[owner].player_name
            ));
        };
        placements[p][l] = Some((owner, item));
    }

    let mut empty: Vec<Slot> = placements
        .iter()
        .enumerate()
        .flat_map(|(p, locs)| {
            locs.iter()
                .enumerate()
                .filter(|(_, x)| x.is_none())
                .map(move |(l, _)| (p, l))
        })
        .collect();
    empty.shuffle(rng);
    others.shuffle(rng);
    if empty.len() != others.len() {
        return Err(format!(
            "{} locations left for {} items",
            empty.len(),
            others.len()
        ));
    }
    for ((p, l), item) in empty.into_iter().zip(others) {
        placements[p][l] = Some(item);
    }
    Ok(placements)
}

fn verify(worlds: &[World], placements: &[Vec<Option<PoolItem>>]) -> Result<(), String> {
    let start = worlds.iter().map(PlayerState::new).collect();
    let (states, reached) = sweep(worlds, placements, start);
    for (p, w) in worlds.iter().enumerate() {
        let ok = match states[p].goal_met(w) {
            Some(goal) => goal,
            None => reached[p].iter().all(|r| *r),
        };
        if !ok {
            let missing: Vec<&str> = w
                .locations
                .iter()
                .zip(&reached[p])
                .filter(|(_, r)| !**r)
                .map(|(l, _)| l.name.as_str())
                .take(5)
                .collect();
            return Err(format!(
                "{} ({}) cannot finish; unreachable: {}",
                w.game_id,
                w.player_name,
                missing.join(", ")
            ));
        }
    }
    Ok(())
}

/// Playthrough by spheres: what becomes reachable after each round of collection.
fn spoiler(worlds: &[World], placements: &[Vec<Option<PoolItem>>], seed: u64) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Synchro seed {seed}\n");
    for w in worlds {
        let _ = writeln!(
            out,
            "Player {}: {} ({})",
            w.player, w.player_name, w.ap_name
        );
    }

    let _ = writeln!(out, "\nPlaythrough (progression items by sphere):");
    let mut states: Vec<PlayerState> = worlds.iter().map(PlayerState::new).collect();
    let mut taken: Vec<Vec<bool>> = worlds
        .iter()
        .map(|w| vec![false; w.locations.len()])
        .collect();
    let mut sphere = 0;
    loop {
        for (p, w) in worlds.iter().enumerate() {
            states[p].update_events(w);
        }
        let mut this_sphere = vec![];
        for (p, w) in worlds.iter().enumerate() {
            for (l, done) in taken[p].iter_mut().enumerate() {
                if !*done && states[p].can_reach(w, l) {
                    *done = true;
                    this_sphere.push((p, l));
                }
            }
        }
        if this_sphere.is_empty() {
            break;
        }
        sphere += 1;
        let mut lines = vec![];
        for &(p, l) in &this_sphere {
            if let Some((owner, item)) = placements[p][l] {
                let it = &worlds[owner].items[item];
                states[owner].collect(it);
                if it.class == ItemClassification::Progression {
                    lines.push(format!(
                        "  {} — {}: {} ({})",
                        worlds[p].player_name,
                        worlds[p].locations[l].name,
                        it.name,
                        worlds[owner].player_name
                    ));
                }
            }
        }
        if !lines.is_empty() {
            let _ = writeln!(out, "Sphere {sphere}:");
            for line in lines {
                let _ = writeln!(out, "{line}");
            }
        }
    }

    let _ = writeln!(out, "\nAll locations:");
    for (p, w) in worlds.iter().enumerate() {
        for (l, loc) in w.locations.iter().enumerate() {
            if let Some((owner, item)) = placements[p][l] {
                let _ = writeln!(
                    out,
                    "  {} — {}: {} ({})",
                    w.player_name,
                    loc.name,
                    worlds[owner].items[item].name,
                    worlds[owner].player_name
                );
            }
        }
    }
    out
}

fn to_multidata(
    worlds: &[World],
    placements: &[Vec<Option<PoolItem>>],
    options: ServerOptions,
    seed: u64,
    rng: &mut StdRng,
) -> MultiData {
    let mut datapackage: BTreeMap<String, GameData> = BTreeMap::new();
    for w in worlds {
        let game = datapackage.entry(w.ap_name.clone()).or_default();
        if let Some(full) = &w.datapackage {
            game.item_name_to_id.extend(full.item_name_to_id.clone());
            game.location_name_to_id
                .extend(full.location_name_to_id.clone());
        }
        for it in &w.items {
            game.item_name_to_id.insert(it.name.clone(), it.id);
        }
        for l in &w.locations {
            game.location_name_to_id.insert(l.name.clone(), l.id);
        }
    }
    let slots = worlds
        .iter()
        .map(|w| {
            let mut slot_data = w.slot_data.clone();
            if !slot_data.contains_key("options") {
                slot_data.insert(
                    "options".into(),
                    serde_json::to_value(&w.options).unwrap_or_default(),
                );
            }
            slot_data.insert("seed".into(), Value::from(rng.gen::<i32>()));
            SlotInfo {
                slot: w.player,
                name: w.player_name.clone(),
                game: w.ap_name.clone(),
                slot_data: Value::Object(slot_data),
                start_inventory: w
                    .start_items
                    .iter()
                    .map(|&i| StartItem {
                        item: w.items[i].id,
                        flags: w.items[i].class.flags(),
                    })
                    .collect(),
            }
        })
        .collect();
    let locations = worlds
        .iter()
        .enumerate()
        .map(|(p, w)| {
            let locs = w
                .locations
                .iter()
                .enumerate()
                .filter_map(|(l, loc)| {
                    let (owner, item) = placements[p][l]?;
                    let it = &worlds[owner].items[item];
                    Some((
                        loc.id,
                        Placement {
                            item: it.id,
                            player: worlds[owner].player,
                            flags: it.class.flags(),
                        },
                    ))
                })
                .collect();
            (w.player, locs)
        })
        .collect();
    let mut multidata = MultiData {
        seed_name: format!("{seed:020}"),
        options,
        slots,
        locations,
        datapackage,
    };
    multidata.fill_checksums();
    multidata
}
