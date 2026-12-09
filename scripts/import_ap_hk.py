"""Import Hollow Knight from Archipelago into packages/game-configs/hollow-knight/config.yml.

Synchro aims for full Archipelago compatibility: the Hollow Knight Archipelago mod must
see exactly the item ids, location ids and slot_data that Archipelago would send. This
script builds Archipelago's own Hollow Knight world with default options and dumps:

- the item pool and location set (same names and ids as Archipelago),
- the access rules of every location and event, translated from
  worlds/hk/GeneratedRules.py into Synchro's rule language,
- the start inventory and the slot_data template the mod reads.

Usage (from a clone of https://github.com/ArchipelagoMW/Archipelago, with its
requirements installed):

    python /path/to/synchro/scripts/import_ap_hk.py /path/to/synchro/packages/game-configs/hollow-knight/config.yml

Archipelago is MIT-licensed; the Hollow Knight data comes from its worlds/hk package.
"""

import ast
import json
import os
import sys

sys.path.insert(0, os.getcwd())

from test.general import setup_solo_multiworld  # noqa: E402
from worlds.hk import HKWorld  # noqa: E402
from worlds.hk.Charms import vanilla_costs  # noqa: E402
from worlds.hk.ExtractedData import item_effects  # noqa: E402
from worlds.hk.GodhomeData import godhome_event_names  # noqa: E402

SEED = 1
GENERATED_RULES = os.path.join("worlds", "hk", "GeneratedRules.py")

# Logic goal: defeat The Hollow Knight (the weakest of Archipelago's HK endings).
# Translated from worlds/hk/Rules.py `_hk_can_beat_thk`; "2 of FIREBALL/SCREAM/QUAKE"
# is expanded because Synchro rules have no sums.
GOAL = (
    "Opened_Black_Egg_Temple && FOCUS"
    " && (LEFTSLASH || RIGHTSLASH || UPSLASH)"
    " && (LEFTDASH || RIGHTDASH || option:ProficientCombat)"
    " && (FIREBALL:2 || SCREAM:2 || QUAKE:2 || (FIREBALL && SCREAM)"
    " || (FIREBALL && QUAKE) || (SCREAM && QUAKE))"
)


class RuleTranslator(ast.NodeVisitor):
    """Translate the body of `lambda state: ...` into a Synchro rule string."""

    def __init__(self, notch_costs):
        self.notch_costs = notch_costs
        self.options = set()

    def tr(self, node, parent_and=False):
        if isinstance(node, ast.BoolOp):
            is_and = isinstance(node.op, ast.And)
            parts = [self.tr(v, parent_and=is_and) for v in node.values]
            joined = (" && " if is_and else " || ").join(parts)
            # `or` inside `and` needs parentheses; `and` binds tighter than `or`.
            return f"({joined})" if (parent_and and not is_and) else joined
        if isinstance(node, ast.Constant) and isinstance(node.value, bool):
            return "true" if node.value else "false"
        if isinstance(node, ast.Call):
            return self.call(node, threshold=1)
        if isinstance(node, ast.Compare) and len(node.ops) == 1:
            left, op, right = node.left, node.ops[0], node.comparators[0]
            if isinstance(left, ast.Call) and self.fname(left) == "_hk_option":
                name = left.args[1].value
                self.options.add(name)
                if isinstance(op, ast.Eq) and right.value == 0:
                    return f"!option:{name}"
                raise ValueError(f"unsupported option comparison {ast.unparse(node)}")
            if isinstance(left, ast.Call) and self.fname(left) == "count":
                n = self.number(right)
                if isinstance(op, ast.Gt):
                    return self.call(left, threshold=n + 1)
                if isinstance(op, ast.GtE):
                    return self.call(left, threshold=n)
        raise ValueError(f"unsupported rule expression {ast.unparse(node)}")

    def number(self, node):
        if isinstance(node, ast.Constant):
            return node.value
        if isinstance(node, ast.Call) and self.fname(node) == "_hk_notches":
            return sum(self.notch_costs[a.value] for a in node.args[1:])
        raise ValueError(f"unsupported number {ast.unparse(node)}")

    @staticmethod
    def fname(call):
        return call.func.attr if isinstance(call.func, ast.Attribute) else None

    def call(self, node, threshold):
        name = self.fname(node)
        if name == "count":
            token = node.args[0].value
            return token if threshold == 1 else f"{token}:{threshold}"
        if name == "_hk_option":
            option = node.args[1].value
            self.options.add(option)
            return f"option:{option}"
        raise ValueError(f"unsupported call {ast.unparse(node)}")


def generated_rules(notch_costs):
    tree = ast.parse(open(GENERATED_RULES, encoding="utf-8").read())
    translator = RuleTranslator(notch_costs)
    rules = {}
    for node in ast.walk(tree):
        if (
            isinstance(node, ast.Call)
            and isinstance(node.func, ast.Name)
            and node.func.id == "fn"
            and isinstance(node.args[1], ast.Lambda)
        ):
            rules[node.args[0].value] = translator.tr(node.args[1].body)
    return rules, translator.options


def rule_tokens(rule):
    """Token names read by a Synchro rule (mirrors the Rust tokenizer)."""
    out, term, name_parens = [], "", 0
    i = 0
    while i < len(rule):
        c = rule[i]
        if rule[i:i + 2] in ("&&", "||"):
            out.append(term)
            term, name_parens = "", 0
            i += 2
            continue
        if c == "(" and term.strip():
            name_parens += 1
            term += c
        elif c == ")" and name_parens:
            name_parens -= 1
            term += c
        elif c in "()":
            out.append(term)
            term = ""
        else:
            term += c
        i += 1
    out.append(term)
    tokens = set()
    for t in (t.strip() for t in out):
        if not t or t in ("true", "false") or t.startswith(("option:", "!option:")):
            continue
        name, _, count = t.rpartition(":")
        tokens.add(name if count.isdigit() and name else t)
    return tokens


def cost_rule(location):
    costs = getattr(location, "costs", None) or {}
    return [f"{term}:{amount}" for term, amount in sorted(costs.items()) if term != "GEO"]


def classification(item):
    c = item.classification
    if c & c.progression:
        return "progression"
    if c & c.trap:
        return "trap"
    if c & c.useful:
        return "useful"
    return "filler"


def main(out_path):
    mw = setup_solo_multiworld(HKWorld, seed=SEED)
    world = mw.worlds[1]
    notch_costs = list(world.charm_costs)
    assert notch_costs == list(vanilla_costs), "default options should keep vanilla charm costs"
    rules, option_names = generated_rules(notch_costs)

    # Multi-locations (shops): the rule of "Sly" applies to Sly_1..Sly_N.
    multi = {}
    for base, locs in world.created_multi_locations.items():
        for loc in locs:
            multi[loc.name] = base

    def rule_for(location):
        base = multi.get(location.name, location.name)
        parts = []
        if base in rules and rules[base] != "true":
            parts.append(rules[base])
        parts.extend(cost_rule(location))
        return parts

    # Items: the default pool, with Archipelago ids.
    pool = {}
    for item in mw.itempool:
        entry = pool.setdefault(item.name, {"item": item, "count": 0})
        entry["count"] += 1
    precollected = [i for i in mw.precollected_items[1]]
    items = []
    for name, entry in sorted(pool.items(), key=lambda kv: world.item_name_to_id[kv[0]]):
        items.append({
            "id": world.item_name_to_id[name],
            "name": name,
            "classification": classification(entry["item"]),
            "count": entry["count"],
            "effects": dict(item_effects.get(name, {})),
        })
    for item in precollected:
        if item.code is not None and item.name not in pool:
            items.append({
                "id": item.code,
                "name": item.name,
                "classification": classification(item),
                "count": 0,
                "effects": dict(item_effects.get(item.name, {})),
            })

    locations, events = [], []
    for loc in sorted(mw.get_locations(1), key=lambda l: (l.address is None, l.address or 0, l.name)):
        if loc.address is not None:
            locations.append({"id": loc.address, "name": loc.name, "region": "Menu", "rules": rule_for(loc)})
        elif loc.item is not None and loc.name not in godhome_event_names:
            grants = loc.item.name
            events.append({
                "name": loc.name,
                "region": "Menu",
                "rules": rule_for(loc),
                "grants": grants,
                "effects": dict(item_effects.get(grants, {})),
            })

    # Archipelago counts unknown names as 0: transitions that lead nowhere are never owned.
    granted = {i["name"] for i in items} | {e["grants"] for e in events}
    granted |= {t for i in items for t in i["effects"]} | {t for e in events for t in e["effects"]}
    granted |= {i.name for i in precollected}
    referenced = set()
    for entry in locations + events:
        for r in entry["rules"]:
            referenced |= rule_tokens(r)
    referenced |= rule_tokens(GOAL)
    for token in sorted(referenced - granted):
        events.append({"name": token, "region": "Menu", "rules": ["false"], "grants": token, "effects": {}})

    options = {}
    for name in sorted(option_names | {"ProficientCombat"}):
        value = getattr(world.options, name).value
        options[name] = {"type": "toggle" if value in (0, 1) else "range", "default": value}

    slot_data = world.fill_slot_data()
    slot_data.pop("seed", None)

    config = {
        "name": "Hollow Knight",
        "version": "ap-0.6",
        "game_id": "hollow-knight",
        "platform": "steam",
        "steam_app_id": 367520,
        "archipelago_name": "Hollow Knight",
        "death_link_option": "DeathLink",
        "start_region": "Menu",
        "goal": GOAL,
        "start_inventory": [i.name for i in precollected],
        "items": items,
        "locations": locations,
        "events": events,
        "options": options,
        "slot_data": slot_data,
        "datapackage": {
            "item_name_to_id": dict(sorted(world.item_name_to_id.items())),
            "location_name_to_id": dict(sorted(world.location_name_to_id.items())),
        },
    }
    header = (
        "# Hollow Knight, imported from Archipelago's worlds/hk (MIT) with default options.\n"
        "# Do not edit by hand: regenerate with scripts/import_ap_hk.py.\n"
        f"# {len(items)} item kinds, {len(locations)} locations, {len(events)} events.\n"
    )
    with open(out_path, "w", encoding="utf-8") as f:
        f.write(header)
        # JSON is valid YAML and keeps this large file fast to load and diff-friendly.
        json.dump(config, f, ensure_ascii=False, indent=1)
        f.write("\n")
    print(f"wrote {out_path}: {len(items)} items, {len(locations)} locations, {len(events)} events")


if __name__ == "__main__":
    main(sys.argv[1])
