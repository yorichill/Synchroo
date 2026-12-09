//! Synchro client for PC games without a mod of their own, played through their memory.
//!
//! - [`addresses`]: where the game keeps each check, item and Aloy's health (a YAML file
//!   filled in with a memory scanner such as Cheat Engine).
//! - [`memory`]: reading and writing the game process (Windows), or a fake one for tests.
//! - [`bridge`]: turns memory into checks, gives items, watches deaths.
//! - [`client`]: talks to the Synchro server (Archipelago protocol).

pub mod addresses;
pub mod bridge;
pub mod client;
pub mod memory;

/// Horizon Zero Dawn's world, as the generator uses it.
pub const HZD_CONFIG: &str = include_str!("../../game-configs/horizon-zero-dawn/config.yml");
