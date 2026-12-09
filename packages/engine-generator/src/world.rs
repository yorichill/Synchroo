//! A game config compiled for one player: indexed tokens, rules and regions.

use crate::config::{GameConfig, ItemClassification};
use crate::rules::{Compiled, Rule};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone)]
pub struct WorldItem {
    pub id: i64,
    pub name: String,
    pub class: ItemClassification,
    pub count: u32,
    /// Tokens added to the owner's state when collected (always includes the item itself).
    pub effects: Vec<(usize, f64)>,
}

#[derive(Debug, Clone)]
pub struct WorldLocation {
    pub id: i64,
    pub name: String,
    pub region: usize,
    pub rule: Compiled,
}

#[derive(Debug, Clone)]
pub struct WorldEvent {
    pub region: usize,
    pub rule: Compiled,
    /// Tokens granted when the event is reached.
    pub grants: Vec<(usize, f64)>,
}

#[derive(Debug, Clone)]
pub struct World {
    /// Slot number, from 1.
    pub player: u32,
    pub player_name: String,
    pub game_id: String,
    pub ap_name: String,
    pub tokens: Vec<String>,
    pub items: Vec<WorldItem>,
    pub locations: Vec<WorldLocation>,
    pub events: Vec<WorldEvent>,
    pub regions: Vec<String>,
    /// `exits[region] = [(target region, rule)]`.
    pub exits: Vec<Vec<(usize, Compiled)>>,
    pub start: usize,
    pub goal: Option<Compiled>,
    pub options: BTreeMap<String, Value>,
    /// Tokens owned from the start.
    pub start_tokens: Vec<(usize, f64)>,
    /// Start inventory items that exist on the network (sent as location -2).
    pub start_items: Vec<usize>,
    pub slot_data: serde_json::Map<String, Value>,
    pub datapackage: Option<crate::config::DataPackageNames>,
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty() && s != "false" && s != "off",
        Value::Null => false,
        _ => true,
    }
}

impl World {
    pub fn build(
        config: &GameConfig,
        player: u32,
        player_name: &str,
        overrides: &BTreeMap<String, Value>,
    ) -> Result<World, String> {
        let ctx = |what: String| format!("{} ({}): {what}", config.game_id, player_name);
        let mut options = config.option_defaults();
        options.extend(overrides.iter().map(|(k, v)| (k.clone(), v.clone())));
        let option = |name: &str| options.get(name).is_some_and(truthy);

        // Tokens: item names, their effects, event grants.
        let mut tokens: Vec<String> = vec![];
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut intern = |name: &str, tokens: &mut Vec<String>| -> usize {
            *index.entry(name.to_string()).or_insert_with(|| {
                tokens.push(name.to_string());
                tokens.len() - 1
            })
        };
        let mut items = vec![];
        for item in &config.items {
            let mut effects = vec![(intern(&item.name, &mut tokens), 1.0)];
            for (token, n) in &item.effects {
                effects.push((intern(token, &mut tokens), *n));
            }
            items.push(WorldItem {
                id: item.id,
                name: item.name.clone(),
                class: item.classification,
                count: item.count,
                effects,
            });
        }
        let event_grants: Vec<Vec<(usize, f64)>> = config
            .events
            .iter()
            .map(|e| {
                let mut g = vec![(
                    intern(e.grants.as_deref().unwrap_or(&e.name), &mut tokens),
                    1.0,
                )];
                for (t, n) in &e.effects {
                    g.push((intern(t, &mut tokens), *n));
                }
                g
            })
            .collect();
        let mut start_tokens = vec![];
        let mut start_items = vec![];
        for name in &config.start_inventory {
            match items.iter().position(|i: &WorldItem| &i.name == name) {
                Some(i) => {
                    start_tokens.extend(items[i].effects.iter().copied());
                    start_items.push(i);
                }
                None => start_tokens.push((intern(name, &mut tokens), 1.0)),
            }
        }
        let token_index: HashMap<String, usize> = tokens
            .iter()
            .enumerate()
            .map(|(i, t)| (t.clone(), i))
            .collect();
        let mut lookup = |t: &str| token_index.get(t).copied();
        let compile =
            |rules: &[String], what: &str, lookup: &mut dyn FnMut(&str) -> Option<usize>| {
                let rule = Rule::parse_all(rules).map_err(|e| ctx(format!("{what}: {e}")))?;
                let mut f = |t: &str| lookup(t);
                Compiled::compile(&rule, &mut f, &option).map_err(|e| ctx(format!("{what}: {e}")))
            };

        // Regions. Without a region graph everything lives in the start region.
        let flat = config.regions.is_empty();
        let mut regions: Vec<String> = if flat {
            vec![config.start_region.clone()]
        } else {
            config.regions.iter().map(|r| r.name.clone()).collect()
        };
        if !regions.contains(&config.start_region) {
            regions.push(config.start_region.clone());
        }
        let region_of = |name: &str| -> Result<usize, String> {
            if flat {
                return Ok(0);
            }
            regions
                .iter()
                .position(|r| r == name)
                .ok_or_else(|| ctx(format!("unknown region {name:?}")))
        };
        let mut exits = vec![vec![]; regions.len()];
        for r in &config.regions {
            let from = region_of(&r.name)?;
            for c in &r.connects_to {
                let rule = compile(
                    &c.rules,
                    &format!("exit {} -> {}", r.name, c.region),
                    &mut lookup,
                )?;
                exits[from].push((region_of(&c.region)?, rule));
            }
        }

        let mut locations = vec![];
        for l in &config.locations {
            let rule = compile(&l.rules, &format!("location {}", l.name), &mut lookup)?;
            // Turned off by the player's options (a check type they don't play).
            if rule == Compiled::False {
                continue;
            }
            locations.push(WorldLocation {
                id: l.id,
                name: l.name.clone(),
                region: region_of(&l.region)?,
                rule,
            });
        }
        let mut events = vec![];
        for (e, grants) in config.events.iter().zip(event_grants) {
            events.push(WorldEvent {
                region: region_of(&e.region)?,
                rule: compile(&e.rules, &format!("event {}", e.name), &mut lookup)?,
                grants,
            });
        }
        let goal = match &config.goal {
            Some(g) => Some(compile(std::slice::from_ref(g), "goal", &mut lookup)?),
            None => None,
        };
        let start = region_of(&config.start_region)?;

        // A slot_data template with its own "options" (Archipelago imports) gets the
        // player's options written over its defaults, so the game client sees them.
        let mut slot_data = config.slot_data.clone();
        if let Some(Value::Object(defaults)) = slot_data.get_mut("options") {
            for (k, v) in overrides {
                defaults.insert(k.clone(), v.clone());
            }
        }

        Ok(World {
            player,
            player_name: player_name.to_string(),
            game_id: config.game_id.clone(),
            ap_name: config.ap_name().to_string(),
            tokens,
            items,
            locations,
            events,
            regions,
            exits,
            start,
            goal,
            options,
            start_tokens,
            start_items,
            slot_data,
            datapackage: config.datapackage.clone(),
        })
    }
}

/// What one player has collected so far.
#[derive(Debug, Clone)]
pub struct PlayerState {
    pub counts: Vec<f64>,
    pub regions: Vec<bool>,
    pub events: Vec<bool>,
}

impl PlayerState {
    pub fn new(world: &World) -> Self {
        let mut regions = vec![false; world.regions.len()];
        regions[world.start] = true;
        let mut counts = vec![0.0; world.tokens.len()];
        for (t, n) in &world.start_tokens {
            counts[*t] += n;
        }
        Self {
            counts,
            regions,
            events: vec![false; world.events.len()],
        }
    }

    pub fn collect(&mut self, item: &WorldItem) {
        for (t, n) in &item.effects {
            self.counts[*t] += n;
        }
    }

    pub fn remove(&mut self, item: &WorldItem) {
        for (t, n) in &item.effects {
            self.counts[*t] -= n;
        }
    }

    /// Expand reachable regions; returns true if any region was added.
    pub fn update_regions(&mut self, world: &World) -> bool {
        let mut any = false;
        loop {
            let mut changed = false;
            for (from, exits) in world.exits.iter().enumerate() {
                if !self.regions[from] {
                    continue;
                }
                for (to, rule) in exits {
                    if !self.regions[*to] && rule.eval(&self.counts) {
                        self.regions[*to] = true;
                        changed = true;
                    }
                }
            }
            if !changed {
                return any;
            }
            any = true;
        }
    }

    /// Reach every event possible with the current tokens; returns true on change.
    pub fn update_events(&mut self, world: &World) -> bool {
        let mut any = false;
        loop {
            let mut changed = self.update_regions(world);
            for (e, ev) in world.events.iter().enumerate() {
                if !self.events[e] && self.regions[ev.region] && ev.rule.eval(&self.counts) {
                    self.events[e] = true;
                    for (t, n) in &ev.grants {
                        self.counts[*t] += n;
                    }
                    changed = true;
                }
            }
            if !changed {
                return any;
            }
            any = true;
        }
    }

    pub fn can_reach(&self, world: &World, loc: usize) -> bool {
        let l = &world.locations[loc];
        self.regions[l.region] && l.rule.eval(&self.counts)
    }

    pub fn goal_met(&self, world: &World) -> Option<bool> {
        world.goal.as_ref().map(|g| g.eval(&self.counts))
    }
}
