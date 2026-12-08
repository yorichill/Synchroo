//! Synchro multiworld server, speaking the Archipelago network protocol.

pub mod archipelago;
pub mod multidata;
pub mod pickle;
pub mod protocol;
pub mod room;
pub mod server;

pub use multidata::MultiData;
pub use room::{LogEntry, Room, RoomSnapshot};
pub use server::{ServerHandle, SynchroServer};
