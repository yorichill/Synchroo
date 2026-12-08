//! Synchro multiworld server, speaking the Archipelago network protocol.

pub mod multidata;
pub mod protocol;
pub mod room;
pub mod server;

pub use multidata::MultiData;
pub use room::{LogEntry, Room, RoomSnapshot};
pub use server::{ServerHandle, SynchroServer};
