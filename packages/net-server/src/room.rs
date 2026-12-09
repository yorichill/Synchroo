//! Room logic: the state of one hosted multiworld and how it reacts to client packets.
//!
//! The room is transport-agnostic: each client is a channel that receives lists of
//! [`ServerPacket`]s. The WebSocket layer lives in `server.rs`.

use crate::multidata::MultiData;
use crate::protocol::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use tokio::sync::mpsc::UnboundedSender;

pub type ClientId = u64;
pub type Outbox = UnboundedSender<Vec<ServerPacket>>;

const TEAM: u32 = 0;
const NO_GAME_TAGS: &[&str] = &["HintGame", "Tracker", "TextOnly"];

/// Progress of one slot, persisted across server restarts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SlotProgress {
    pub checked: BTreeSet<i64>,
    /// Every item this slot received, in order (start inventory first).
    pub received: Vec<NetworkItem>,
    pub status: u8,
    pub hint_points: u32,
    /// When the slot completed its goal (Unix seconds).
    #[serde(default)]
    pub goal_time: Option<f64>,
    /// When the slot last checked a location (Unix seconds).
    #[serde(default)]
    pub last_check: Option<f64>,
    /// Deaths sent with DeathLink (counted before the amnesty).
    #[serde(default)]
    pub deaths: u32,
}

/// Everything that changes while a room is played; saved to disk after each change.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RoomState {
    pub slots: BTreeMap<u32, SlotProgress>,
    pub hints: Vec<Hint>,
    pub data_storage: Map<String, Value>,
    /// When the room was first opened (Unix seconds), for the session timer.
    #[serde(default)]
    pub started_at: Option<f64>,
}

/// Read-only summary for the launcher UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoomSnapshot {
    pub seed_name: String,
    pub players: Vec<PlayerSnapshot>,
    /// Latest messages, oldest first, with names resolved.
    pub events: Vec<LogEntry>,
    /// Every hint given so far, with names resolved.
    #[serde(default)]
    pub hints: Vec<HintView>,
    /// When the session started and the server's clock now (Unix seconds).
    #[serde(default)]
    pub started_at: f64,
    #[serde(default)]
    pub now: f64,
}

/// An item a player received, for the overlay.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReceivedView {
    pub item: String,
    /// Player whose world held it; empty for the start inventory.
    pub from: String,
    /// Archipelago item flags: 1 progression, 2 useful, 4 trap.
    pub flags: u8,
}

/// A hint as the launcher shows it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HintView {
    /// Player whose world holds the item.
    pub finder: String,
    /// Player the item is for.
    pub receiver: String,
    pub item: String,
    pub location: String,
    pub entrance: String,
    pub found: bool,
}

/// A broadcast message rendered as plain text for the launcher and the overlay.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LogEntry {
    /// Unix time in seconds.
    pub time: f64,
    /// PrintJSON type: ItemSend, Join, Part, Chat, Goal, Hint…
    pub kind: String,
    pub text: String,
}

const LOG_SIZE: usize = 200;
/// Received items listed per player in the snapshot.
const LAST_ITEMS: usize = 6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlayerSnapshot {
    pub slot: u32,
    pub name: String,
    pub game: String,
    pub status: u8,
    pub connected: bool,
    pub checked: usize,
    pub total_locations: usize,
    pub received: usize,
    #[serde(default)]
    pub goal_time: Option<f64>,
    #[serde(default)]
    pub last_check: Option<f64>,
    /// Latest items received, newest first.
    #[serde(default)]
    pub last_items: Vec<ReceivedView>,
    #[serde(default)]
    pub deaths: u32,
}

struct Auth {
    slot: u32,
    tags: Vec<String>,
    items_handling: u8,
    version: NetworkVersion,
}

struct Client {
    tx: Outbox,
    auth: Option<Auth>,
    notify: HashSet<String>,
}

pub struct Room {
    pub multidata: MultiData,
    state: RoomState,
    clients: HashMap<ClientId, Client>,
    next_client: ClientId,
    save_path: Option<PathBuf>,
    log: std::collections::VecDeque<LogEntry>,
    item_names: HashMap<(String, i64), String>,
    location_names: HashMap<(String, i64), String>,
}

impl Room {
    /// Create a room, resuming from `save_path` when a saved state exists there.
    pub fn new(multidata: MultiData, save_path: Option<PathBuf>) -> Self {
        let saved = save_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|json| serde_json::from_str::<RoomState>(&json).ok());
        let mut state = saved.unwrap_or_default();
        state.started_at.get_or_insert_with(now);
        for slot in &multidata.slots {
            state
                .slots
                .entry(slot.slot)
                .or_insert_with(|| SlotProgress {
                    received: multidata.start_items(slot.slot),
                    ..Default::default()
                });
        }
        let mut item_names = HashMap::new();
        let mut location_names = HashMap::new();
        for (game, data) in &multidata.datapackage {
            for (name, id) in &data.item_name_to_id {
                item_names.insert((game.clone(), *id), name.clone());
            }
            for (name, id) in &data.location_name_to_id {
                location_names.insert((game.clone(), *id), name.clone());
            }
        }
        Self {
            multidata,
            state,
            clients: HashMap::new(),
            next_client: 1,
            save_path,
            log: Default::default(),
            item_names,
            location_names,
        }
    }

    pub fn state(&self) -> &RoomState {
        &self.state
    }

    pub fn snapshot(&self) -> RoomSnapshot {
        let connected: HashSet<u32> = self
            .clients
            .values()
            .filter_map(|c| c.auth.as_ref().map(|a| a.slot))
            .collect();
        RoomSnapshot {
            seed_name: self.multidata.seed_name.clone(),
            players: self
                .multidata
                .slots
                .iter()
                .map(|s| {
                    let p = &self.state.slots[&s.slot];
                    PlayerSnapshot {
                        slot: s.slot,
                        name: s.name.clone(),
                        game: s.game.clone(),
                        status: p.status,
                        connected: connected.contains(&s.slot),
                        checked: p.checked.len(),
                        total_locations: self
                            .multidata
                            .locations
                            .get(&s.slot)
                            .map_or(0, |l| l.len()),
                        received: p.received.len(),
                        goal_time: p.goal_time,
                        last_check: p.last_check,
                        deaths: p.deaths,
                        last_items: p
                            .received
                            .iter()
                            .rev()
                            .take(LAST_ITEMS)
                            .map(|i| ReceivedView {
                                item: self
                                    .item_names
                                    .get(&(s.game.clone(), i.item))
                                    .cloned()
                                    .unwrap_or_else(|| format!("Objet {}", i.item)),
                                from: if i.location < 0 {
                                    String::new()
                                } else {
                                    self.slot_name(i.player)
                                },
                                flags: i.flags,
                            })
                            .collect(),
                    }
                })
                .collect(),
            events: self.log.iter().cloned().collect(),
            started_at: self.state.started_at.unwrap_or_else(now),
            now: now(),
            hints: self
                .state
                .hints
                .iter()
                .map(|h| {
                    let finder_game = self.slot_game(h.finding_player);
                    let receiver_game = self.slot_game(h.receiving_player);
                    HintView {
                        finder: self.slot_name(h.finding_player),
                        receiver: self.slot_name(h.receiving_player),
                        item: self
                            .item_names
                            .get(&(receiver_game, h.item))
                            .cloned()
                            .unwrap_or_else(|| h.item.to_string()),
                        location: self
                            .location_names
                            .get(&(finder_game, h.location))
                            .cloned()
                            .unwrap_or_else(|| h.location.to_string()),
                        entrance: h.entrance.clone(),
                        found: h.found,
                    }
                })
                .collect(),
        }
    }

    /// Render a message's parts to text, resolving player, item and location ids.
    pub fn render(&self, msg: &PrintJson) -> String {
        msg.data
            .iter()
            .map(|part| {
                let text = part.text.clone().unwrap_or_default();
                let id = text.parse::<i64>().ok();
                let game = part.player.map(|p| self.slot_game(p)).unwrap_or_default();
                match (part.part_type.as_deref(), id) {
                    (Some("player_id"), Some(slot)) => self.slot_name(slot as u32),
                    (Some("item_id"), Some(item)) => {
                        self.item_names.get(&(game, item)).cloned().unwrap_or(text)
                    }
                    (Some("location_id"), Some(loc)) => self
                        .location_names
                        .get(&(game, loc))
                        .cloned()
                        .unwrap_or(text),
                    _ => text,
                }
            })
            .collect()
    }

    // ── Connection lifecycle ─────────────────────────────────────────────────

    /// Register a new connection and greet it with `RoomInfo`.
    pub fn add_client(&mut self, tx: Outbox) -> ClientId {
        let id = self.next_client;
        self.next_client += 1;
        let _ = tx.send(vec![ServerPacket::RoomInfo(self.room_info())]);
        self.clients.insert(
            id,
            Client {
                tx,
                auth: None,
                notify: HashSet::new(),
            },
        );
        id
    }

    pub fn remove_client(&mut self, id: ClientId) {
        if let Some(Client {
            auth: Some(auth), ..
        }) = self.clients.remove(&id)
        {
            let slot = self.slot_name(auth.slot);
            let game = self.slot_game(auth.slot);
            self.broadcast_text(PrintJson {
                data: vec![JsonMessagePart::text(format!(
                    "{slot} (Team #1) playing {game} has left the game. Client({}), {:?}.",
                    version_string(&auth.version),
                    auth.tags
                ))],
                msg_type: Some("Part".into()),
                team: Some(TEAM),
                slot: Some(auth.slot),
                ..Default::default()
            });
        }
    }

    /// Handle one packet from a client.
    pub fn handle(&mut self, id: ClientId, packet: ClientPacket) {
        match packet {
            ClientPacket::Connect(c) => self.on_connect(id, c),
            ClientPacket::GetDataPackage(g) => self.on_get_data_package(id, g),
            other => {
                let Some(slot) = self.client_slot(id) else {
                    self.send(
                        id,
                        ServerPacket::InvalidPacket(InvalidPacket {
                            problem: "cmd".into(),
                            original_cmd: Some(command_name(&other).into()),
                            text: "Connect first.".into(),
                        }),
                    );
                    return;
                };
                match other {
                    ClientPacket::ConnectUpdate(u) => self.on_connect_update(id, u),
                    ClientPacket::Sync => self.on_sync(id, slot),
                    ClientPacket::LocationChecks(c) => self.register_checks(slot, &c.locations),
                    ClientPacket::LocationScouts(s) => self.on_scouts(id, slot, s),
                    ClientPacket::CreateHints(h) => self.on_create_hints(id, slot, h),
                    ClientPacket::StatusUpdate(s) => self.on_status(slot, s.status),
                    ClientPacket::Say(s) => self.on_say(id, slot, s.text),
                    ClientPacket::Bounce(b) => self.on_bounce(slot, b),
                    ClientPacket::Get(g) => self.on_get(id, g),
                    ClientPacket::Set(s) => self.on_set(id, slot, s),
                    ClientPacket::SetNotify(n) => {
                        if let Some(c) = self.clients.get_mut(&id) {
                            c.notify.extend(n.keys);
                        }
                    }
                    ClientPacket::Connect(_) | ClientPacket::GetDataPackage(_) => unreachable!(),
                }
            }
        }
    }

    pub fn send_invalid(&mut self, id: ClientId, invalid: InvalidPacket) {
        self.send(id, ServerPacket::InvalidPacket(invalid));
    }

    // ── Handshake ────────────────────────────────────────────────────────────

    fn room_info(&self) -> RoomInfo {
        let o = &self.multidata.options;
        RoomInfo {
            version: NetworkVersion::default(),
            generator_version: NetworkVersion::default(),
            tags: vec!["Synchro".into()],
            password: o.password.is_some(),
            permissions: BTreeMap::from([
                ("release".into(), o.release),
                ("collect".into(), o.collect),
                ("remaining".into(), o.remaining),
            ]),
            hint_cost: o.hint_cost,
            location_check_points: o.location_check_points,
            games: self.multidata.games(),
            datapackage_checksums: self
                .multidata
                .datapackage
                .iter()
                .map(|(g, d)| (g.clone(), d.checksum.clone()))
                .collect(),
            seed_name: self.multidata.seed_name.clone(),
            time: now(),
        }
    }

    fn on_connect(&mut self, id: ClientId, c: Connect) {
        let mut errors = vec![];
        if let Some(pw) = &self.multidata.options.password {
            if c.password.as_deref() != Some(pw.as_str()) {
                errors.push("InvalidPassword");
            }
        }
        let slot = self.multidata.slot_by_name(&c.name).cloned();
        match &slot {
            None => errors.push("InvalidSlot"),
            Some(s) => {
                let no_game = c.tags.iter().any(|t| NO_GAME_TAGS.contains(&t.as_str()));
                if !no_game && c.game.as_deref() != Some(s.game.as_str()) {
                    errors.push("InvalidGame");
                }
            }
        }
        if c.items_handling > 0b111 {
            errors.push("InvalidItemsHandling");
        }
        let (Some(slot), true) = (slot, errors.is_empty()) else {
            self.send(
                id,
                ServerPacket::ConnectionRefused(ConnectionRefused {
                    errors: errors.into_iter().map(String::from).collect(),
                }),
            );
            return;
        };

        let players = self.players();
        let slot_info = self
            .multidata
            .slots
            .iter()
            .map(|s| {
                (
                    s.slot.to_string(),
                    NetworkSlot {
                        name: s.name.clone(),
                        game: s.game.clone(),
                        slot_type: 1,
                        group_members: vec![],
                        class: ClassTag,
                    },
                )
            })
            .collect();
        let all_locations: Vec<i64> = self
            .multidata
            .locations
            .get(&slot.slot)
            .map(|l| l.keys().copied().collect())
            .unwrap_or_default();
        let progress = self.state.slots.get_mut(&slot.slot).expect("slot state");
        if progress.status < client_status::CONNECTED {
            progress.status = client_status::CONNECTED;
        }
        let checked: Vec<i64> = progress.checked.iter().copied().collect();
        let missing = all_locations
            .into_iter()
            .filter(|l| !progress.checked.contains(l))
            .collect();
        let connected = Connected {
            team: TEAM,
            slot: slot.slot,
            players,
            missing_locations: missing,
            checked_locations: checked,
            slot_data: c.slot_data.then(|| slot.slot_data.clone()),
            slot_info,
            hint_points: progress.hint_points,
        };
        let items = visible_items(&progress.received, slot.slot, c.items_handling);
        let mut out = vec![ServerPacket::Connected(connected)];
        if !items.is_empty() {
            out.push(ServerPacket::ReceivedItems(ReceivedItems {
                index: 0,
                items,
            }));
        }
        if let Some(client) = self.clients.get_mut(&id) {
            client.auth = Some(Auth {
                slot: slot.slot,
                tags: c.tags.clone(),
                items_handling: c.items_handling,
                version: c.version.clone(),
            });
            let _ = client.tx.send(out);
        }
        self.broadcast_text(PrintJson {
            data: vec![JsonMessagePart::text(format!(
                "{} (Team #1) playing {} has joined. Client({}), {:?}.",
                slot.name,
                slot.game,
                version_string(&c.version),
                c.tags
            ))],
            msg_type: Some("Join".into()),
            team: Some(TEAM),
            slot: Some(slot.slot),
            tags: Some(c.tags),
            ..Default::default()
        });
        self.notify_key(&format!("_read_client_status_{TEAM}_{}", slot.slot), None);
        self.save();
    }

    fn on_connect_update(&mut self, id: ClientId, u: ConnectUpdate) {
        if let Some(auth) = self.clients.get_mut(&id).and_then(|c| c.auth.as_mut()) {
            if let Some(h) = u.items_handling {
                auth.items_handling = h;
            }
            if let Some(tags) = u.tags {
                auth.tags = tags;
            }
        }
    }

    fn on_get_data_package(&mut self, id: ClientId, g: GetDataPackage) {
        let games = self
            .multidata
            .datapackage
            .iter()
            .filter(|(name, _)| g.games.as_ref().is_none_or(|wanted| wanted.contains(name)))
            .map(|(n, d)| (n.clone(), d.clone()))
            .collect();
        self.send(
            id,
            ServerPacket::DataPackage(DataPackage {
                data: DataPackageObject { games },
            }),
        );
    }

    fn on_sync(&mut self, id: ClientId, slot: u32) {
        let handling = self.client_handling(id);
        let items = visible_items(&self.state.slots[&slot].received, slot, handling);
        self.send(
            id,
            ServerPacket::ReceivedItems(ReceivedItems { index: 0, items }),
        );
    }

    // ── Gameplay ─────────────────────────────────────────────────────────────

    /// Mark locations of `finder` as checked and deliver their items.
    pub fn register_checks(&mut self, finder: u32, locations: &[i64]) {
        let Some(placements) = self.multidata.locations.get(&finder) else {
            return;
        };
        let progress = self.state.slots.get_mut(&finder).expect("slot state");
        let mut new_checks = vec![];
        for loc in locations {
            if placements.contains_key(loc) && progress.checked.insert(*loc) {
                new_checks.push(*loc);
            }
        }
        if new_checks.is_empty() {
            return;
        }
        progress.last_check = Some(now());
        progress.hint_points +=
            self.multidata.options.location_check_points * new_checks.len() as u32;
        let hint_points = progress.hint_points;

        let mut per_receiver: BTreeMap<u32, Vec<NetworkItem>> = BTreeMap::new();
        let mut messages = vec![];
        for loc in &new_checks {
            let p = placements[loc];
            let item = NetworkItem {
                item: p.item,
                location: *loc,
                player: finder,
                flags: p.flags,
                class: ClassTag,
            };
            per_receiver.entry(p.player).or_default().push(item);
            messages.push(item_send_message(finder, p.player, item));
        }
        let mut hint_slots = BTreeSet::new();
        for hint in self.state.hints.iter_mut() {
            if hint.finding_player == finder && new_checks.contains(&hint.location) && !hint.found {
                hint.found = true;
                hint.status = hint_status::FOUND;
                hint_slots.insert(hint.finding_player);
                hint_slots.insert(hint.receiving_player);
            }
        }
        for (receiver, items) in per_receiver {
            self.state
                .slots
                .get_mut(&receiver)
                .expect("slot state")
                .received
                .extend(items.iter().copied());
            self.deliver(receiver, &items);
        }
        for m in messages {
            self.broadcast_text(m);
        }
        self.send_to_slot(
            finder,
            ServerPacket::RoomUpdate(RoomUpdate {
                checked_locations: Some(new_checks),
                hint_points: Some(hint_points),
                ..Default::default()
            }),
        );
        for s in hint_slots {
            self.notify_key(&format!("_read_hints_{TEAM}_{s}"), None);
        }
        self.save();
    }

    fn on_status(&mut self, slot: u32, status: u8) {
        let progress = self.state.slots.get_mut(&slot).expect("slot state");
        if progress.status == client_status::GOAL {
            return;
        }
        progress.status = status;
        if status == client_status::GOAL {
            progress.goal_time = Some(now());
            let name = self.slot_name(slot);
            self.broadcast_text(PrintJson {
                data: vec![JsonMessagePart::text(format!(
                    "{name} (Team #1) has completed their goal."
                ))],
                msg_type: Some("Goal".into()),
                team: Some(TEAM),
                slot: Some(slot),
                ..Default::default()
            });
            if self.multidata.options.release & 0b100 != 0 {
                self.release(slot);
            }
            if self.multidata.options.collect & 0b100 != 0 {
                self.collect(slot);
            }
        }
        self.notify_key(&format!("_read_client_status_{TEAM}_{slot}"), None);
        self.save();
    }

    /// Send every remaining item of `slot`'s world to its owner.
    pub fn release(&mut self, slot: u32) {
        let remaining: Vec<i64> = self
            .multidata
            .locations
            .get(&slot)
            .map(|l| l.keys().copied().collect())
            .unwrap_or_default();
        self.register_checks(slot, &remaining);
    }

    /// Give `slot` every item of theirs still sitting in other worlds.
    pub fn collect(&mut self, slot: u32) {
        let finders: Vec<(u32, Vec<i64>)> = self
            .multidata
            .locations
            .iter()
            .filter(|(finder, _)| **finder != slot)
            .map(|(finder, locs)| {
                let mine = locs
                    .iter()
                    .filter(|(_, p)| p.player == slot)
                    .map(|(l, _)| *l)
                    .collect();
                (*finder, mine)
            })
            .collect();
        for (finder, locs) in finders {
            self.register_checks(finder, &locs);
        }
    }

    fn on_say(&mut self, id: ClientId, slot: u32, text: String) {
        let name = self.slot_name(slot);
        self.broadcast_text(PrintJson {
            data: vec![JsonMessagePart::text(format!("{name}: {text}"))],
            msg_type: Some("Chat".into()),
            team: Some(TEAM),
            slot: Some(slot),
            message: Some(text.clone()),
            ..Default::default()
        });
        if let Some(command) = text.trim().strip_prefix('!') {
            self.on_command(id, slot, command);
        }
    }

    // ── Chat commands (as Archipelago's server: !hint, !release, …) ─────────

    fn reply(&self, id: ClientId, text: impl Into<String>) {
        self.send(
            id,
            ServerPacket::PrintJson(PrintJson {
                data: vec![JsonMessagePart::text(text)],
                msg_type: Some("CommandResult".into()),
                ..Default::default()
            }),
        );
    }

    fn on_command(&mut self, id: ClientId, slot: u32, command: &str) {
        let (name, args) = command.split_once(' ').unwrap_or((command, ""));
        let args = args.trim();
        match name.to_ascii_lowercase().as_str() {
            "help" => self.reply(
                id,
                "Commands: !hint [item], !path <item>, !release, !collect, !remaining, !players, !status",
            ),
            "hint" => self.command_hint(id, slot, args),
            "path" | "chemin" => self.command_path(id, slot, args),
            "release" => {
                if self.allowed(self.multidata.options.release, slot) {
                    self.release(slot);
                    self.reply(id, "Released the items left in your world.");
                } else {
                    self.reply(id, "Release is not allowed now.");
                }
            }
            "collect" => {
                if self.allowed(self.multidata.options.collect, slot) {
                    self.collect(slot);
                    self.reply(id, "Collected your items from the other worlds.");
                } else {
                    self.reply(id, "Collect is not allowed now.");
                }
            }
            "remaining" => self.command_remaining(id, slot),
            "players" | "status" => {
                let lines: Vec<String> = self
                    .snapshot()
                    .players
                    .iter()
                    .map(|p| {
                        let state = if p.status >= client_status::GOAL {
                            "goal"
                        } else if p.connected {
                            "connected"
                        } else {
                            "offline"
                        };
                        format!(
                            "{} ({}): {state}, {}/{} checks",
                            p.name, p.game, p.checked, p.total_locations
                        )
                    })
                    .collect();
                self.reply(id, lines.join("\n"));
            }
            other => self.reply(id, format!("Unknown command !{other}. Try !help.")),
        }
    }

    /// Permission bits: 0b001 always, 0b010 after the goal.
    fn allowed(&self, mode: u8, slot: u32) -> bool {
        mode & permission::ENABLED != 0
            || (mode & permission::GOAL != 0
                && self.state.slots[&slot].status >= client_status::GOAL)
    }

    /// Hint points one hint costs: `hint_cost`% of the slot's locations, at least 1.
    fn hint_price(&self, slot: u32) -> u32 {
        let cost = self.multidata.options.hint_cost;
        if cost == 0 {
            return 0;
        }
        let total = self.multidata.locations.get(&slot).map_or(0, |l| l.len()) as u32;
        (cost * total / 100).max(1)
    }

    fn command_hint(&mut self, id: ClientId, slot: u32, query: &str) {
        let price = self.hint_price(slot);
        let points = self.state.slots[&slot].hint_points;
        if query.is_empty() {
            let mine = self
                .state
                .hints
                .iter()
                .filter(|h| h.receiving_player == slot || h.finding_player == slot)
                .count();
            self.reply(
                id,
                format!("You have {points} hint points; a hint costs {price}. {mine} hint(s) so far. Use !hint <item>."),
            );
            return;
        }
        let Some((item_name, item)) = self.find_item(id, slot, query) else {
            return;
        };
        self.hint_item(id, slot, &item_name, item, price, points);
    }

    /// The item of `slot`'s game that `query` names; replies and returns None otherwise.
    fn find_item(&mut self, id: ClientId, slot: u32, query: &str) -> Option<(String, i64)> {
        let game = self.slot_game(slot);
        let Some(names) = self.multidata.datapackage.get(&game) else {
            self.reply(id, "No item names for your game.");
            return None;
        };
        // "mantis claw" finds "Mantis_Claw": case and underscores do not matter
        let simple = |s: &str| s.replace('_', " ").to_lowercase();
        let wanted = simple(query);
        let exact: Vec<(&String, &i64)> = names
            .item_name_to_id
            .iter()
            .filter(|(n, _)| simple(n) == wanted)
            .collect();
        let matches = if exact.is_empty() {
            names
                .item_name_to_id
                .iter()
                .filter(|(n, _)| simple(n).contains(&wanted))
                .collect()
        } else {
            exact
        };
        match matches.as_slice() {
            [(n, i)] => Some(((*n).clone(), **i)),
            [] => {
                self.reply(id, format!("No item called \"{query}\" in {game}."));
                None
            }
            many => {
                let names: Vec<String> = many.iter().take(8).map(|(n, _)| (*n).clone()).collect();
                self.reply(id, format!("Which one? {}", names.join(", ")));
                None
            }
        }
    }

    /// Copies of `slot`'s `item` not found yet, as (finder, location).
    fn spots_of(&self, slot: u32, item: i64) -> Vec<(u32, i64)> {
        self.multidata
            .locations
            .iter()
            .flat_map(|(finder, locs)| {
                locs.iter()
                    .filter(|(_, p)| p.player == slot && p.item == item)
                    .map(move |(l, _)| (*finder, *l))
            })
            .filter(|(finder, l)| !self.state.slots[finder].checked.contains(l))
            .collect()
    }

    fn hint_item(
        &mut self,
        id: ClientId,
        slot: u32,
        item_name: &str,
        item: i64,
        price: u32,
        points: u32,
    ) {
        // every copy of the item for this slot, not found yet
        let mut spots = self.spots_of(slot, item);
        if spots.is_empty() {
            self.reply(id, format!("{item_name}: none left to find."));
            return;
        }
        let known = |h: &Hint, f: u32, l: i64| h.finding_player == f && h.location == l;
        let already: Vec<(u32, i64)> = spots
            .iter()
            .copied()
            .filter(|(f, l)| self.state.hints.iter().any(|h| known(h, *f, *l)))
            .collect();
        spots.retain(|s| !already.contains(s));
        let Some(&(finder, loc)) = spots.first() else {
            // all copies already hinted: show them again for free
            for (finder, loc) in already {
                self.add_hints(finder, vec![loc], false);
            }
            return;
        };
        if points < price {
            self.reply(
                id,
                format!("Not enough hint points: you have {points}, a hint costs {price}."),
            );
            return;
        }
        self.state
            .slots
            .get_mut(&slot)
            .expect("slot state")
            .hint_points -= price;
        self.add_hints(finder, vec![loc], false);
        self.notify_room_points(slot);
    }

    /// `!path <item>`: hint the item and, step by step, the progression items that
    /// lead to it across the worlds (from the seed's spheres).
    fn command_path(&mut self, id: ClientId, slot: u32, query: &str) {
        let multiplier = self.multidata.options.path_hint_cost;
        if multiplier == 0 {
            self.reply(id, "Path hints are off in this session.");
            return;
        }
        if self.multidata.spheres.is_empty() {
            self.reply(
                id,
                "This seed has no playthrough data: path hints are not available.",
            );
            return;
        }
        if query.is_empty() {
            let price = self.hint_price(slot) * multiplier;
            self.reply(id, format!("!path <item> shows where the item is and the progression items on the way to it, across every world. It costs {price} hint points."));
            return;
        }
        let Some((item_name, item)) = self.find_item(id, slot, query) else {
            return;
        };
        let Some(&target) = self.spots_of(slot, item).first() else {
            self.reply(id, format!("{item_name}: none left to find."));
            return;
        };
        let price = self.hint_price(slot) * multiplier;
        let points = self.state.slots[&slot].hint_points;
        if points < price {
            self.reply(
                id,
                format!("Not enough hint points: you have {points}, a path hint costs {price}."),
            );
            return;
        }
        let chain = self.path_to(target);
        self.state
            .slots
            .get_mut(&slot)
            .expect("slot state")
            .hint_points -= price;
        let mut by_finder: BTreeMap<u32, Vec<i64>> = BTreeMap::new();
        for &(_, finder, loc) in &chain {
            by_finder.entry(finder).or_default().push(loc);
        }
        for (finder, locs) in by_finder {
            self.add_hints(finder, locs, false);
        }
        let steps = chain.iter().map(|c| c.0).collect::<BTreeSet<_>>().len();
        self.reply(
            id,
            format!("Path to {item_name}: {} hint(s) over {steps} step(s), follow them from the earliest sphere.", chain.len()),
        );
        self.notify_room_points(slot);
    }

    /// The target and the unfound progression items that may lead to it, as
    /// (sphere, finder, location), earliest sphere first. To reach a location of
    /// world W in sphere k, W may need any of its progression items placed in
    /// spheres before k; those are followed the same way, a few levels deep.
    fn path_to(&self, target: (u32, i64)) -> Vec<(usize, u32, i64)> {
        const MAX_HINTS: usize = 15;
        const MAX_DEPTH: usize = 3;
        let sphere_of: HashMap<(u32, i64), usize> = self
            .multidata
            .spheres
            .iter()
            .enumerate()
            .flat_map(|(i, s)| {
                s.iter()
                    .flat_map(move |(slot, locs)| locs.iter().map(move |l| ((*slot, *l), i)))
            })
            .collect();
        let found = |f: u32, l: i64| {
            self.state
                .slots
                .get(&f)
                .is_some_and(|p| p.checked.contains(&l))
        };
        let mut chain = vec![(
            sphere_of.get(&target).copied().unwrap_or(usize::MAX),
            target.0,
            target.1,
        )];
        let mut seen: HashSet<(u32, i64)> = HashSet::from([target]);
        let mut frontier = vec![target];
        for _ in 0..MAX_DEPTH {
            let mut next = vec![];
            for (world, loc) in frontier {
                let Some(&k) = sphere_of.get(&(world, loc)) else {
                    continue;
                };
                // progression items for `world`, placed before sphere k, closest first
                let mut needs: Vec<(usize, u32, i64)> = self
                    .multidata
                    .locations
                    .iter()
                    .flat_map(|(f, locs)| locs.iter().map(move |(l, p)| (*f, *l, *p)))
                    .filter(|(f, l, p)| p.player == world && p.flags & 1 != 0 && !found(*f, *l))
                    .filter_map(|(f, l, _)| {
                        sphere_of
                            .get(&(f, l))
                            .filter(|&&s| s < k)
                            .map(|&s| (s, f, l))
                    })
                    .collect();
                needs.sort_by_key(|n| std::cmp::Reverse(n.0));
                for (s, f, l) in needs {
                    if chain.len() >= MAX_HINTS {
                        break;
                    }
                    if seen.insert((f, l)) {
                        chain.push((s, f, l));
                        next.push((f, l));
                    }
                }
            }
            frontier = next;
        }
        chain.sort();
        chain
    }

    fn notify_room_points(&mut self, slot: u32) {
        let points = self.state.slots[&slot].hint_points;
        self.send_to_slot(
            slot,
            ServerPacket::RoomUpdate(RoomUpdate {
                hint_points: Some(points),
                ..Default::default()
            }),
        );
        self.save();
    }

    fn command_remaining(&mut self, id: ClientId, slot: u32) {
        if !self.allowed(self.multidata.options.remaining, slot) {
            self.reply(id, "!remaining is not allowed now.");
            return;
        }
        let game = self.slot_game(slot);
        let mut left: Vec<String> = self
            .multidata
            .locations
            .iter()
            .flat_map(|(finder, locs)| {
                locs.iter()
                    .filter(|(l, p)| {
                        p.player == slot && !self.state.slots[finder].checked.contains(l)
                    })
                    .map(|(_, p)| p.item)
            })
            .map(|item| {
                self.item_names
                    .get(&(game.clone(), item))
                    .cloned()
                    .unwrap_or_else(|| item.to_string())
            })
            .collect();
        left.sort();
        if left.is_empty() {
            self.reply(id, "No items left for you in any world.");
        } else {
            self.reply(
                id,
                format!("{} item(s) left: {}", left.len(), left.join(", ")),
            );
        }
    }

    fn on_bounce(&mut self, slot: u32, b: Bounce) {
        let has = |tag: &str| b.tags.as_ref().is_some_and(|t| t.iter().any(|x| x == tag));
        if has("DeathLink") {
            let name = self.slot_name(slot);
            let amnesty = self.multidata.options.death_link_amnesty.max(1);
            let progress = self.state.slots.get_mut(&slot).expect("slot state");
            progress.deaths += 1;
            let deaths = progress.deaths;
            let cause = b
                .data
                .get("cause")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if !deaths.is_multiple_of(amnesty) {
                self.push_log(LogEntry {
                    time: now(),
                    kind: "DeathLink".into(),
                    text: format!(
                        "{name} est mort ({}/{amnesty} avant le DeathLink)",
                        deaths % amnesty
                    ),
                });
                self.save();
                return;
            }
            self.push_log(LogEntry {
                time: now(),
                kind: "DeathLink".into(),
                text: if cause.is_empty() {
                    format!("💀 DeathLink : {name} est mort, tout le monde y passe")
                } else {
                    format!("💀 DeathLink : {cause}")
                },
            });
            self.save();
        } else if has("TrapLink") {
            let trap = b
                .data
                .get("trap_name")
                .and_then(Value::as_str)
                .unwrap_or("un piège");
            let text = format!(
                "🪤 TrapLink : {} envoie {trap} à tout le monde",
                self.slot_name(slot)
            );
            self.push_log(LogEntry {
                time: now(),
                kind: "TrapLink".into(),
                text,
            });
        }
        let packet = ServerPacket::Bounced(Bounced {
            teams: b.teams.clone(),
            games: b.games.clone(),
            slots: b.slots.clone(),
            tags: b.tags.clone(),
            operator: b.operator.clone(),
            data: b.data.clone(),
        });
        let targets: Vec<ClientId> = self
            .clients
            .iter()
            .filter_map(|(id, c)| {
                let auth = c.auth.as_ref()?;
                let game = self.slot_game(auth.slot);
                bounce_matches(&b, TEAM, &game, auth.slot, &auth.tags).then_some(*id)
            })
            .collect();
        for id in targets {
            self.send(id, packet.clone());
        }
    }

    // ── Hints ────────────────────────────────────────────────────────────────

    fn on_scouts(&mut self, id: ClientId, slot: u32, s: LocationScouts) {
        let placements = self
            .multidata
            .locations
            .get(&slot)
            .cloned()
            .unwrap_or_default();
        let found: Vec<(i64, crate::multidata::Placement)> = s
            .locations
            .iter()
            .filter_map(|l| placements.get(l).map(|p| (*l, *p)))
            .collect();
        let locations = found
            .iter()
            .map(|(l, p)| NetworkItem {
                item: p.item,
                location: *l,
                player: p.player,
                flags: p.flags,
                class: ClassTag,
            })
            .collect();
        self.send(id, ServerPacket::LocationInfo(LocationInfo { locations }));
        if s.create_as_hint > 0 {
            let only_new = s.create_as_hint == 2;
            self.add_hints(slot, found.iter().map(|(l, _)| *l).collect(), only_new);
        }
    }

    fn on_create_hints(&mut self, id: ClientId, slot: u32, h: CreateHints) {
        let finder = h.player.unwrap_or(slot);
        let placements = self
            .multidata
            .locations
            .get(&finder)
            .cloned()
            .unwrap_or_default();
        let locations: Vec<i64> = h
            .locations
            .iter()
            .copied()
            .filter(|l| placements.contains_key(l))
            .collect();
        if finder != slot && locations.iter().any(|l| placements[l].player != slot) {
            self.send_invalid(
                id,
                InvalidPacket {
                    problem: "arguments".into(),
                    original_cmd: Some("CreateHints".into()),
                    text: "Can only hint another player's locations holding your items.".into(),
                },
            );
            return;
        }
        self.add_hints(finder, locations, false);
    }

    fn add_hints(&mut self, finder: u32, locations: Vec<i64>, only_broadcast_new: bool) {
        let placements = self
            .multidata
            .locations
            .get(&finder)
            .cloned()
            .unwrap_or_default();
        let checked = self.state.slots[&finder].checked.clone();
        let mut touched = BTreeSet::new();
        let mut to_print = vec![];
        for loc in locations {
            let p = placements[&loc];
            let exists = self
                .state
                .hints
                .iter()
                .any(|h| h.finding_player == finder && h.location == loc);
            let found = checked.contains(&loc);
            let hint = Hint {
                receiving_player: p.player,
                finding_player: finder,
                location: loc,
                item: p.item,
                found,
                entrance: String::new(),
                item_flags: p.flags,
                status: if found {
                    hint_status::FOUND
                } else if p.flags & ITEM_FLAG_TRAP != 0 {
                    hint_status::AVOID
                } else {
                    hint_status::UNSPECIFIED
                },
                class: ClassTag,
            };
            if !exists {
                self.state.hints.push(hint.clone());
                touched.insert(finder);
                touched.insert(p.player);
            }
            if !exists || !only_broadcast_new {
                to_print.push(hint);
            }
        }
        for hint in to_print {
            let msg = hint_message(&hint);
            if let ServerPacket::PrintJson(p) = &msg {
                // the launcher and the overlay see every hint
                self.push_log(LogEntry {
                    time: now(),
                    kind: "Hint".into(),
                    text: self.render(p),
                });
            }
            self.send_to_slot(hint.receiving_player, msg.clone());
            if hint.finding_player != hint.receiving_player {
                self.send_to_slot(hint.finding_player, msg);
            }
        }
        for s in touched {
            self.notify_key(&format!("_read_hints_{TEAM}_{s}"), None);
        }
        self.save();
    }

    // ── Data storage ─────────────────────────────────────────────────────────

    fn read_key(&self, key: &str) -> Value {
        if let Some(rest) = key.strip_prefix("_read_") {
            if let Some(s) = rest.strip_prefix("hints_") {
                return match parse_team_slot(s) {
                    Some((TEAM, slot)) => serde_json::to_value(
                        self.state
                            .hints
                            .iter()
                            .filter(|h| h.receiving_player == slot || h.finding_player == slot)
                            .collect::<Vec<_>>(),
                    )
                    .unwrap_or(Value::Null),
                    _ => Value::Null,
                };
            }
            if let Some(s) = rest.strip_prefix("client_status_") {
                return parse_team_slot(s)
                    .and_then(|(_, slot)| self.state.slots.get(&slot))
                    .map_or(Value::Null, |p| Value::from(p.status));
            }
            if let Some(s) = rest.strip_prefix("slot_data_") {
                return s
                    .parse()
                    .ok()
                    .and_then(|slot| self.multidata.slot(slot))
                    .map_or(Value::Null, |s| s.slot_data.clone());
            }
            if rest.starts_with("item_name_groups_") || rest.starts_with("location_name_groups_") {
                return Value::Object(Map::new());
            }
            if rest == "race_mode" {
                return Value::from(0);
            }
            return Value::Null;
        }
        self.state
            .data_storage
            .get(key)
            .cloned()
            .unwrap_or(Value::Null)
    }

    fn on_get(&mut self, id: ClientId, g: Get) {
        let keys = g
            .keys
            .iter()
            .map(|k| (k.clone(), self.read_key(k)))
            .collect();
        self.send(
            id,
            ServerPacket::Retrieved(Retrieved {
                keys,
                extra: g.extra,
            }),
        );
    }

    fn on_set(&mut self, id: ClientId, slot: u32, s: Set) {
        if s.key.starts_with("_read") {
            self.send_invalid(
                id,
                InvalidPacket {
                    problem: "arguments".into(),
                    original_cmd: Some("Set".into()),
                    text: "Keys starting with _read cannot be set.".into(),
                },
            );
            return;
        }
        let original = self.state.data_storage.get(&s.key).cloned();
        let mut value = original.clone().unwrap_or_else(|| s.default.clone());
        for op in &s.operations {
            match apply_operation(
                value.clone(),
                &op.operation,
                &op.value,
                original.is_some(),
                &s.default,
            ) {
                Ok(v) => value = v,
                Err(text) => {
                    self.send_invalid(
                        id,
                        InvalidPacket {
                            problem: "arguments".into(),
                            original_cmd: Some("Set".into()),
                            text,
                        },
                    );
                    return;
                }
            }
        }
        self.state.data_storage.insert(s.key.clone(), value.clone());
        let reply = ServerPacket::SetReply(SetReply {
            key: s.key.clone(),
            value,
            original_value: Some(original.unwrap_or(Value::Null)),
            slot,
            extra: s.extra,
        });
        if s.want_reply {
            self.send(id, reply.clone());
        }
        self.notify_key(&s.key, Some((id, reply, s.want_reply)));
        self.save();
    }

    /// Send a `SetReply` for `key` to every client that subscribed to it.
    fn notify_key(&mut self, key: &str, prepared: Option<(ClientId, ServerPacket, bool)>) {
        let subscribers: Vec<ClientId> = self
            .clients
            .iter()
            .filter(|(_, c)| c.notify.contains(key))
            .map(|(id, _)| *id)
            .collect();
        if subscribers.is_empty() {
            return;
        }
        let (skip, packet) = match prepared {
            Some((sender, packet, already_sent)) => (already_sent.then_some(sender), packet),
            None => (
                None,
                ServerPacket::SetReply(SetReply {
                    key: key.to_string(),
                    value: self.read_key(key),
                    original_value: None,
                    slot: 0,
                    extra: Map::new(),
                }),
            ),
        };
        for id in subscribers {
            if Some(id) != skip {
                self.send(id, packet.clone());
            }
        }
    }

    // ── Helpers ──────────────────────────────────────────────────────────────

    fn players(&self) -> Vec<NetworkPlayer> {
        self.multidata
            .slots
            .iter()
            .map(|s| NetworkPlayer {
                team: TEAM,
                slot: s.slot,
                alias: s.name.clone(),
                name: s.name.clone(),
                class: ClassTag,
            })
            .collect()
    }

    fn slot_name(&self, slot: u32) -> String {
        self.multidata
            .slot(slot)
            .map(|s| s.name.clone())
            .unwrap_or_default()
    }

    fn slot_game(&self, slot: u32) -> String {
        self.multidata
            .slot(slot)
            .map(|s| s.game.clone())
            .unwrap_or_default()
    }

    fn client_slot(&self, id: ClientId) -> Option<u32> {
        self.clients.get(&id)?.auth.as_ref().map(|a| a.slot)
    }

    fn client_handling(&self, id: ClientId) -> u8 {
        self.clients
            .get(&id)
            .and_then(|c| c.auth.as_ref())
            .map_or(0, |a| a.items_handling)
    }

    fn send(&self, id: ClientId, packet: ServerPacket) {
        if let Some(c) = self.clients.get(&id) {
            let _ = c.tx.send(vec![packet]);
        }
    }

    fn send_to_slot(&self, slot: u32, packet: ServerPacket) {
        for c in self.clients.values() {
            if c.auth.as_ref().is_some_and(|a| a.slot == slot) {
                let _ = c.tx.send(vec![packet.clone()]);
            }
        }
    }

    fn push_log(&mut self, entry: LogEntry) {
        if self.log.len() == LOG_SIZE {
            self.log.pop_front();
        }
        self.log.push_back(entry);
    }

    /// Send a text message to every authenticated client that accepts text, and log it.
    fn broadcast_text(&mut self, msg: PrintJson) {
        self.push_log(LogEntry {
            time: now(),
            kind: msg.msg_type.clone().unwrap_or_default(),
            text: self.render(&msg),
        });
        let packet = ServerPacket::PrintJson(msg);
        for c in self.clients.values() {
            if let Some(auth) = &c.auth {
                if !auth.tags.iter().any(|t| t == "NoText") {
                    let _ = c.tx.send(vec![packet.clone()]);
                }
            }
        }
    }

    /// Push newly received `items` to the clients of `receiver`, with the right index.
    fn deliver(&self, receiver: u32, items: &[NetworkItem]) {
        let all = &self.state.slots[&receiver].received;
        for c in self.clients.values() {
            let Some(auth) = c.auth.as_ref().filter(|a| a.slot == receiver) else {
                continue;
            };
            let new: Vec<NetworkItem> = items
                .iter()
                .copied()
                .filter(|i| is_visible(i, receiver, auth.items_handling))
                .collect();
            if new.is_empty() {
                continue;
            }
            let total = visible_items(all, receiver, auth.items_handling).len();
            let _ = c.tx.send(vec![ServerPacket::ReceivedItems(ReceivedItems {
                index: total - new.len(),
                items: new,
            })]);
        }
    }

    fn save(&self) {
        let Some(path) = &self.save_path else { return };
        match serde_json::to_string(&self.state) {
            Ok(json) => {
                let tmp = path.with_extension("tmp");
                if let Err(e) = std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, path))
                {
                    tracing::error!("could not save room state to {}: {e}", path.display());
                }
            }
            Err(e) => tracing::error!("could not serialize room state: {e}"),
        }
    }
}

/// Whether a client with `handling` flags gets `item` over the network.
fn is_visible(item: &NetworkItem, slot: u32, handling: u8) -> bool {
    if handling & ITEMS_HANDLING_REMOTE == 0 {
        return false;
    }
    if item.location == LOCATION_SERVER && item.player == 0 {
        return handling & ITEMS_HANDLING_START_INV != 0;
    }
    if item.player == slot {
        return handling & ITEMS_HANDLING_OWN_WORLD != 0;
    }
    true
}

fn visible_items(received: &[NetworkItem], slot: u32, handling: u8) -> Vec<NetworkItem> {
    received
        .iter()
        .copied()
        .filter(|i| is_visible(i, slot, handling))
        .collect()
}

fn item_send_message(finder: u32, receiver: u32, item: NetworkItem) -> PrintJson {
    let data = if finder == receiver {
        vec![
            JsonMessagePart::player_id(finder),
            JsonMessagePart::text(" found their "),
            JsonMessagePart::item_id(item.item, item.flags, receiver),
            JsonMessagePart::text(" ("),
            JsonMessagePart::location_id(item.location, finder),
            JsonMessagePart::text(")"),
        ]
    } else {
        vec![
            JsonMessagePart::player_id(finder),
            JsonMessagePart::text(" sent "),
            JsonMessagePart::item_id(item.item, item.flags, receiver),
            JsonMessagePart::text(" to "),
            JsonMessagePart::player_id(receiver),
            JsonMessagePart::text(" ("),
            JsonMessagePart::location_id(item.location, finder),
            JsonMessagePart::text(")"),
        ]
    };
    PrintJson {
        data,
        msg_type: Some("ItemSend".into()),
        receiving: Some(receiver),
        item: Some(item),
        ..Default::default()
    }
}

fn hint_message(h: &Hint) -> ServerPacket {
    ServerPacket::PrintJson(PrintJson {
        data: vec![
            JsonMessagePart::text("[Hint]: "),
            JsonMessagePart::player_id(h.receiving_player),
            JsonMessagePart::text("'s "),
            JsonMessagePart::item_id(h.item, h.item_flags, h.receiving_player),
            JsonMessagePart::text(" is at "),
            JsonMessagePart::location_id(h.location, h.finding_player),
            JsonMessagePart::text(" in "),
            JsonMessagePart::player_id(h.finding_player),
            JsonMessagePart::text(if h.found {
                "'s World. (found)"
            } else {
                "'s World. (not found)"
            }),
        ],
        msg_type: Some("Hint".into()),
        receiving: Some(h.receiving_player),
        item: Some(NetworkItem {
            item: h.item,
            location: h.location,
            player: h.finding_player,
            flags: h.item_flags,
            class: ClassTag,
        }),
        found: Some(h.found),
        ..Default::default()
    })
}

fn bounce_matches(b: &Bounce, team: u32, game: &str, slot: u32, tags: &[String]) -> bool {
    let teams_ok = b.teams.as_ref().map(|t| t.contains(&team));
    let games_ok = b.games.as_ref().map(|g| g.iter().any(|x| x == game));
    let slots_ok = b.slots.as_ref().map(|s| s.contains(&slot));
    let tags_ok = b.tags.as_ref().map(|t| t.iter().any(|x| tags.contains(x)));
    match b.operator.as_deref() {
        Some("and") => [teams_ok, games_ok, slots_ok, tags_ok]
            .iter()
            .all(|c| c.unwrap_or(true)),
        Some("or") => [teams_ok, games_ok, slots_ok, tags_ok]
            .iter()
            .any(|c| c.unwrap_or(false)),
        _ => {
            teams_ok.unwrap_or(true)
                && (games_ok.unwrap_or(false)
                    || slots_ok.unwrap_or(false)
                    || tags_ok.unwrap_or(false))
        }
    }
}

fn parse_team_slot(s: &str) -> Option<(u32, u32)> {
    let (team, slot) = s.split_once('_')?;
    Some((team.parse().ok()?, slot.parse().ok()?))
}

fn version_string(v: &NetworkVersion) -> String {
    format!("{}.{}.{}", v.major, v.minor, v.build)
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn command_name(p: &ClientPacket) -> &'static str {
    match p {
        ClientPacket::Connect(_) => "Connect",
        ClientPacket::ConnectUpdate(_) => "ConnectUpdate",
        ClientPacket::Sync => "Sync",
        ClientPacket::LocationChecks(_) => "LocationChecks",
        ClientPacket::LocationScouts(_) => "LocationScouts",
        ClientPacket::CreateHints(_) => "CreateHints",
        ClientPacket::StatusUpdate(_) => "StatusUpdate",
        ClientPacket::Say(_) => "Say",
        ClientPacket::GetDataPackage(_) => "GetDataPackage",
        ClientPacket::Bounce(_) => "Bounce",
        ClientPacket::Get(_) => "Get",
        ClientPacket::Set(_) => "Set",
        ClientPacket::SetNotify(_) => "SetNotify",
    }
}

/// Apply one data storage operation (see Archipelago's `Set` packet).
pub fn apply_operation(
    current: Value,
    operation: &str,
    value: &Value,
    key_exists: bool,
    default: &Value,
) -> Result<Value, String> {
    let bad_msg = format!("operation {operation} cannot apply {value} to {current}");
    let bad = || bad_msg.clone();
    Ok(match operation {
        "replace" => value.clone(),
        "default" => {
            if key_exists {
                current
            } else {
                default.clone()
            }
        }
        "add" => match (&current, value) {
            (Value::Array(a), Value::Array(b)) => {
                Value::Array(a.iter().chain(b).cloned().collect())
            }
            _ => num_op(&current, value, |a, b| a + b, |a, b| a.checked_add(b)).ok_or_else(bad)?,
        },
        "mul" => num_op(&current, value, |a, b| a * b, |a, b| a.checked_mul(b)).ok_or_else(bad)?,
        "pow" => num_op(&current, value, f64::powf, |a, b| {
            u32::try_from(b).ok().and_then(|b| a.checked_pow(b))
        })
        .ok_or_else(bad)?,
        "mod" => num_op(
            &current,
            value,
            |a, b| a.rem_euclid(b),
            |a, b| a.checked_rem_euclid(b),
        )
        .ok_or_else(bad)?,
        "max" => num_op(&current, value, f64::max, |a, b| Some(a.max(b))).ok_or_else(bad)?,
        "min" => num_op(&current, value, f64::min, |a, b| Some(a.min(b))).ok_or_else(bad)?,
        "floor" => current
            .as_f64()
            .map(|f| Value::from(f.floor() as i64))
            .ok_or_else(bad)?,
        "ceil" => current
            .as_f64()
            .map(|f| Value::from(f.ceil() as i64))
            .ok_or_else(bad)?,
        "and" | "or" | "xor" | "left_shift" | "right_shift" => {
            let (a, b) = (
                current.as_i64().ok_or_else(bad)?,
                value.as_i64().ok_or_else(bad)?,
            );
            Value::from(match operation {
                "and" => a & b,
                "or" => a | b,
                "xor" => a ^ b,
                "left_shift" => a
                    .checked_shl(u32::try_from(b).map_err(|_| bad())?)
                    .ok_or_else(bad)?,
                _ => a
                    .checked_shr(u32::try_from(b).map_err(|_| bad())?)
                    .ok_or_else(bad)?,
            })
        }
        "remove" => match current {
            Value::Array(mut a) => {
                if let Some(pos) = a.iter().position(|v| v == value) {
                    a.remove(pos);
                }
                Value::Array(a)
            }
            _ => return Err(bad()),
        },
        "pop" => match current {
            Value::Array(mut a) => {
                let idx = value.as_i64().ok_or_else(bad)?;
                let idx = if idx < 0 { a.len() as i64 + idx } else { idx };
                if idx >= 0 && (idx as usize) < a.len() {
                    a.remove(idx as usize);
                }
                Value::Array(a)
            }
            Value::Object(mut m) => {
                m.remove(value.as_str().ok_or_else(bad)?);
                Value::Object(m)
            }
            _ => return Err(bad()),
        },
        "update" => match (current, value) {
            (Value::Array(mut a), Value::Array(b)) => {
                for v in b {
                    if !a.contains(v) {
                        a.push(v.clone());
                    }
                }
                Value::Array(a)
            }
            (Value::Object(mut m), Value::Object(b)) => {
                for (k, v) in b {
                    m.insert(k.clone(), v.clone());
                }
                Value::Object(m)
            }
            _ => return Err(format!("operation update cannot apply {value}")),
        },
        other => return Err(format!("unknown operation {other}")),
    })
}

/// Integer arithmetic when both sides are integers, float otherwise.
fn num_op(
    a: &Value,
    b: &Value,
    float: impl Fn(f64, f64) -> f64,
    int: impl Fn(i64, i64) -> Option<i64>,
) -> Option<Value> {
    if let (Some(x), Some(y)) = (a.as_i64(), b.as_i64()) {
        return int(x, y).map(Value::from);
    }
    let r = float(a.as_f64()?, b.as_f64()?);
    serde_json::Number::from_f64(r).map(Value::Number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn demo_room() -> Room {
        Room::new(
            MultiData::from_json(include_str!("../examples/demo-multidata.json")).unwrap(),
            None,
        )
    }

    #[test]
    fn path_hint_follows_the_spheres_across_worlds() {
        let mut room = demo_room();
        let a = room.multidata.slots[0].slot;
        let b = room.multidata.slots[1].slot;
        let loc_a = *room.multidata.locations[&a].keys().next().unwrap();
        let loc_b = *room.multidata.locations[&b].keys().next().unwrap();
        // the target (for b) sits in a's world in sphere 2; a's key item is in b's world, sphere 1
        let target = room
            .multidata
            .locations
            .get_mut(&a)
            .unwrap()
            .get_mut(&loc_a)
            .unwrap();
        target.player = b;
        let key = room
            .multidata
            .locations
            .get_mut(&b)
            .unwrap()
            .get_mut(&loc_b)
            .unwrap();
        key.player = a;
        key.flags = 1;
        room.multidata.spheres = vec![
            BTreeMap::from([(b, vec![loc_b])]),
            BTreeMap::from([(a, vec![loc_a])]),
        ];
        assert_eq!(room.path_to((a, loc_a)), vec![(0, b, loc_b), (1, a, loc_a)]);
        // once the key is found it is no longer part of the path
        room.register_checks(b, &[loc_b]);
        assert_eq!(room.path_to((a, loc_a)), vec![(1, a, loc_a)]);
    }

    #[test]
    fn death_link_amnesty_lets_some_deaths_through() {
        let mut room = demo_room();
        room.multidata.options.death_link_amnesty = 2;
        let slot = room.multidata.slots[0].slot;
        let death = || Bounce {
            tags: Some(vec!["DeathLink".into()]),
            data: json!({"cause": "Yori fell", "source": "Yori", "time": 1.0}),
            ..Default::default()
        };
        room.on_bounce(slot, death());
        room.on_bounce(slot, death());
        assert_eq!(room.snapshot().players[0].deaths, 2);
        let texts: Vec<String> = room.log.iter().map(|e| e.text.clone()).collect();
        assert!(texts[0].contains("1/2"), "{texts:?}");
        assert!(texts[1].contains("DeathLink : Yori fell"), "{texts:?}");
    }

    #[test]
    fn snapshot_tracks_progress_for_the_overlay() {
        let data = MultiData::from_json(include_str!("../examples/demo-multidata.json")).unwrap();
        let mut room = Room::new(data, None);
        let snap = room.snapshot();
        assert!(snap.started_at > 0.0 && snap.now >= snap.started_at);
        let finder = snap.players[0].slot;
        assert_eq!(snap.players[0].last_check, None);

        let (&loc, placement) = room.multidata.locations[&finder].iter().next().unwrap();
        let receiver = placement.player;
        room.register_checks(finder, &[loc]);
        room.on_status(finder, client_status::GOAL);

        let snap = room.snapshot();
        let f = snap.players.iter().find(|p| p.slot == finder).unwrap();
        assert!(f.last_check.is_some());
        assert!(f.goal_time.is_some());
        let r = snap.players.iter().find(|p| p.slot == receiver).unwrap();
        let newest = &r.last_items[0];
        assert_eq!(newest.from, f.name);
        assert!(
            !newest.item.starts_with("Objet "),
            "item name resolved: {}",
            newest.item
        );
    }

    #[test]
    fn storage_operations() {
        let d = Value::Null;
        assert_eq!(
            apply_operation(json!(5), "add", &json!(3), true, &d).unwrap(),
            json!(8)
        );
        assert_eq!(
            apply_operation(json!(1.5), "add", &json!(1), true, &d).unwrap(),
            json!(2.5)
        );
        assert_eq!(
            apply_operation(json!([1]), "add", &json!([2, 3]), true, &d).unwrap(),
            json!([1, 2, 3])
        );
        assert_eq!(
            apply_operation(json!(5), "max", &json!(9), true, &d).unwrap(),
            json!(9)
        );
        assert_eq!(
            apply_operation(json!(6), "and", &json!(3), true, &d).unwrap(),
            json!(2)
        );
        assert_eq!(
            apply_operation(json!(1), "left_shift", &json!(4), true, &d).unwrap(),
            json!(16)
        );
        assert_eq!(
            apply_operation(json!([1, 2, 1]), "remove", &json!(1), true, &d).unwrap(),
            json!([2, 1])
        );
        assert_eq!(
            apply_operation(json!({"a": 1}), "update", &json!({"b": 2}), true, &d).unwrap(),
            json!({"a": 1, "b": 2})
        );
        assert_eq!(
            apply_operation(json!(3), "default", &json!(0), true, &json!(7)).unwrap(),
            json!(3)
        );
        assert_eq!(
            apply_operation(json!(7), "default", &json!(0), false, &json!(7)).unwrap(),
            json!(7)
        );
        assert!(apply_operation(json!("x"), "mul", &json!(2), true, &d).is_err());
    }

    #[test]
    fn items_handling_filters() {
        let remote = NetworkItem {
            item: 1,
            location: 10,
            player: 2,
            flags: 0,
            class: ClassTag,
        };
        let own = NetworkItem {
            item: 1,
            location: 10,
            player: 1,
            flags: 0,
            class: ClassTag,
        };
        let start = NetworkItem {
            item: 1,
            location: LOCATION_SERVER,
            player: 0,
            flags: 0,
            class: ClassTag,
        };
        assert!(is_visible(&remote, 1, 0b001));
        assert!(!is_visible(&own, 1, 0b001));
        assert!(is_visible(&own, 1, 0b011));
        assert!(!is_visible(&start, 1, 0b011));
        assert!(is_visible(&start, 1, 0b101));
        assert!(!is_visible(&remote, 1, 0b000));
    }

    #[test]
    fn bounce_operators() {
        let tags = vec!["DeathLink".to_string()];
        let deathlink = Bounce {
            tags: Some(vec!["DeathLink".into()]),
            ..Default::default()
        };
        assert!(bounce_matches(&deathlink, 0, "Hollow Knight", 1, &tags));
        assert!(!bounce_matches(&deathlink, 0, "Hollow Knight", 1, &[]));
        let and = Bounce {
            games: Some(vec!["Hollow Knight".into()]),
            slots: Some(vec![2]),
            operator: Some("and".into()),
            ..Default::default()
        };
        assert!(!bounce_matches(&and, 0, "Hollow Knight", 1, &tags));
        assert!(bounce_matches(&and, 0, "Hollow Knight", 2, &tags));
    }
}
