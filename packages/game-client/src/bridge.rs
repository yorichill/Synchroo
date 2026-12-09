//! Between the game's memory and Synchro: which checks are done, giving items, deaths.

use std::collections::BTreeSet;
use std::io;

use crate::addresses::{Addresses, Check, Grant, Kind, Location, Op};
use crate::memory::Memory;

pub struct Bridge<M: Memory> {
    pub mem: M,
    pub addresses: Addresses,
    /// Checks already reported, never sent twice.
    done: BTreeSet<String>,
    last_health: Option<f64>,
    goal_sent: bool,
}

impl<M: Memory> Bridge<M> {
    pub fn new(mem: M, addresses: Addresses) -> Self {
        Bridge {
            mem,
            addresses,
            done: BTreeSet::new(),
            last_health: None,
            goal_sent: false,
        }
    }

    /// Final address of a location, following its pointer path.
    fn resolve(&self, at: &Location) -> io::Result<u64> {
        let (first, rest) = at
            .path
            .split_first()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "adresse inconnue"))?;
        let mut addr = self.mem.base().wrapping_add(*first);
        for off in rest {
            let ptr = self.mem.read_u64(addr)?;
            if ptr == 0 {
                return Err(io::Error::new(io::ErrorKind::NotFound, "pointeur nul"));
            }
            addr = ptr.wrapping_add(*off);
        }
        Ok(addr)
    }

    fn read_raw(&self, addr: u64, kind: Kind) -> io::Result<f64> {
        let mut b = [0u8; 4];
        self.mem.read(addr, &mut b[..kind.size()])?;
        Ok(match kind {
            Kind::U8 => b[0] as f64,
            Kind::U16 => u16::from_le_bytes([b[0], b[1]]) as f64,
            Kind::U32 => u32::from_le_bytes(b) as f64,
            Kind::I32 => i32::from_le_bytes(b) as f64,
            Kind::F32 => f32::from_le_bytes(b) as f64,
        })
    }

    fn write_raw(&self, addr: u64, kind: Kind, v: f64) -> io::Result<()> {
        let bytes: Vec<u8> = match kind {
            Kind::U8 => vec![v.clamp(0.0, 255.0) as u8],
            Kind::U16 => (v.clamp(0.0, 65535.0) as u16).to_le_bytes().to_vec(),
            Kind::U32 => (v.max(0.0) as u32).to_le_bytes().to_vec(),
            Kind::I32 => (v as i32).to_le_bytes().to_vec(),
            Kind::F32 => (v as f32).to_le_bytes().to_vec(),
        };
        self.mem.write(addr, &bytes)
    }

    /// The value at a location (a bit reads as 0 or 1).
    pub fn read(&self, at: &Location) -> io::Result<f64> {
        let addr = self.resolve(at)?;
        let v = self.read_raw(addr, at.kind)?;
        Ok(match at.bit {
            Some(bit) => ((v as u64 >> bit) & 1) as f64,
            None => v,
        })
    }

    fn is_done(&self, c: &Check) -> bool {
        c.at.mapped() && self.read(&c.at).is_ok_and(|v| v >= c.at_least)
    }

    /// Mark checks the server already has, so they are not sent again.
    pub fn already_done<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        self.done.extend(names.into_iter().map(str::to_owned));
    }

    /// Checks done in the game since the last call.
    pub fn new_checks(&mut self) -> Vec<String> {
        let fresh: Vec<String> = self
            .addresses
            .checks
            .iter()
            .filter(|(name, c)| !self.done.contains(*name) && self.is_done(c))
            .map(|(name, _)| name.clone())
            .collect();
        self.done.extend(fresh.iter().cloned());
        fresh
    }

    /// Give an item. `Ok(false)` when its address is not known yet.
    pub fn give(&mut self, item: &str) -> io::Result<bool> {
        let Some(g) = self.addresses.items.get(item).cloned() else {
            return Ok(false);
        };
        if !g.at.mapped() {
            return Ok(false);
        }
        self.apply(&g)?;
        Ok(true)
    }

    fn apply(&self, g: &Grant) -> io::Result<()> {
        let addr = self.resolve(&g.at)?;
        let cur = self.read_raw(addr, g.at.kind)?;
        let next = match (g.at.bit, g.op) {
            (Some(bit), _) => {
                let mask = 1u64 << bit;
                let raw = cur as u64;
                (if g.value != 0.0 {
                    raw | mask
                } else {
                    raw & !mask
                }) as f64
            }
            (None, Op::Set) => g.value,
            (None, Op::Add) => cur + g.value,
        };
        self.write_raw(addr, g.at.kind, next)
    }

    /// True once when the player's health drops from above 0 to 0.
    pub fn died(&mut self) -> bool {
        let Some(at) = self.addresses.health.clone().filter(Location::mapped) else {
            return false;
        };
        let Ok(hp) = self.read(&at) else {
            // Loading screen or menu: forget the last value rather than guess.
            self.last_health = None;
            return false;
        };
        let died = matches!(self.last_health, Some(prev) if prev > 0.0) && hp <= 0.0;
        self.last_health = Some(hp);
        died
    }

    /// DeathLink from someone else: health to 0.
    pub fn kill(&mut self) -> io::Result<()> {
        let Some(at) = self.addresses.health.clone().filter(Location::mapped) else {
            return Ok(());
        };
        let addr = self.resolve(&at)?;
        self.write_raw(addr, at.kind, 0.0)?;
        // Our own kill is not a death to send back.
        self.last_health = Some(0.0);
        Ok(())
    }

    /// True once when the goal is reached.
    pub fn goal_reached(&mut self) -> bool {
        if self.goal_sent {
            return false;
        }
        let reached = self
            .addresses
            .goal
            .as_ref()
            .is_some_and(|g| self.is_done(g));
        self.goal_sent = reached;
        reached
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::FakeMemory;

    fn bridge() -> (FakeMemory, Bridge<FakeMemory>) {
        let mem = FakeMemory::new();
        let a = Addresses::from_yaml(
            r#"
processes: ["HorizonZeroDawn.exe"]
checks:
  "Machine - Watcher": { path: [0x100, 0x8], type: u32, at_least: 1 }
  "Metal Flower #1": { path: [0x200], bit: 2 }
  "Vantage #1": {}
items:
  "Ropecaster": { path: [0x300], bit: 0 }
  "Metal Shards (250)": { path: [0x304], type: u32, op: add, value: 250 }
health: { path: [0x400], type: f32 }
goal: { path: [0x500] }
"#,
        )
        .unwrap();
        // 0x100 holds a pointer to a stats block.
        mem.put(FakeMemory::BASE + 0x100, &(0x2000u64).to_le_bytes());
        (mem.clone(), Bridge::new(mem, a))
    }

    #[test]
    fn follows_pointers_and_reports_each_check_once() {
        let (mem, mut b) = bridge();
        assert!(b.new_checks().is_empty());
        mem.put(0x2008, &1u32.to_le_bytes());
        mem.put(FakeMemory::BASE + 0x200, &[0b100]);
        assert_eq!(b.new_checks(), vec!["Machine - Watcher", "Metal Flower #1"]);
        assert!(b.new_checks().is_empty());
    }

    #[test]
    fn gives_items_by_bit_and_by_adding() {
        let (mem, mut b) = bridge();
        mem.put(FakeMemory::BASE + 0x300, &[0b1000_0000]);
        assert!(b.give("Ropecaster").unwrap());
        assert_eq!(mem.get(FakeMemory::BASE + 0x300, 1), vec![0b1000_0001]);
        mem.put(FakeMemory::BASE + 0x304, &100u32.to_le_bytes());
        b.give("Metal Shards (250)").unwrap();
        b.give("Metal Shards (250)").unwrap();
        assert_eq!(mem.get(FakeMemory::BASE + 0x304, 4), 600u32.to_le_bytes());
        assert!(!b.give("Tripcaster").unwrap(), "not in the file");
    }

    #[test]
    fn deaths_and_goal_fire_once() {
        let (mem, mut b) = bridge();
        let hp = FakeMemory::BASE + 0x400;
        mem.put(hp, &100f32.to_le_bytes());
        assert!(!b.died());
        mem.put(hp, &0f32.to_le_bytes());
        assert!(b.died());
        assert!(!b.died(), "still dead is not a new death");
        mem.put(hp, &80f32.to_le_bytes());
        assert!(!b.died());
        b.kill().unwrap();
        assert_eq!(mem.get(hp, 4), 0f32.to_le_bytes());
        assert!(!b.died(), "a DeathLink kill is not sent back");

        assert!(!b.goal_reached());
        mem.put(FakeMemory::BASE + 0x500, &[1]);
        assert!(b.goal_reached());
        assert!(!b.goal_reached());
    }
}
