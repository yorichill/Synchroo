"""Convert an Archipelago generation output into Synchro's multidata.json.

Some worlds (Elden Ring, and most modern apworlds) build their logic and their
slot_data in Python at generation time, so they cannot be frozen into a static
Synchro config. For those games Synchro lets Archipelago's own generator do the
fill and hosts the result with synchro-server.

Run with the Python of an Archipelago checkout (it needs `Utils`):

    cd path/to/Archipelago
    python Generate.py --player_files_path players --outputpath out
    python path/to/scripts/ap_to_synchro.py out/AP_<seed>.zip multidata.json

The input may be the output .zip or the .archipelago file inside it.
"""

import json
import os
import sys
import zipfile
import zlib

PERMISSIONS = {
    "disabled": 0b000,
    "enabled": 0b001,
    "goal": 0b010,
    "auto": 0b110,
    "auto-enabled": 0b111,
}


def load_archipelago(path: str) -> dict:
    import Utils  # from the Archipelago checkout (current directory)

    if zipfile.is_zipfile(path):
        with zipfile.ZipFile(path) as z:
            names = [n for n in z.namelist() if n.endswith(".archipelago")]
            if not names:
                raise SystemExit(f"{path}: no .archipelago file in the archive")
            raw = z.read(names[0])
    else:
        with open(path, "rb") as f:
            raw = f.read()
    return Utils.restricted_loads(zlib.decompress(raw[1:]))


def to_json(value):
    """slot_data may hold tuples, sets or enum values: make it plain JSON."""
    if isinstance(value, dict):
        return {str(k): to_json(v) for k, v in value.items()}
    if isinstance(value, (list, tuple, set, frozenset)):
        return [to_json(v) for v in value]
    if isinstance(value, bool) or value is None or isinstance(value, (str, float)):
        return value
    if isinstance(value, int):
        return int(value)
    if hasattr(value, "value"):
        return to_json(value.value)
    return str(value)


def convert(data: dict) -> dict:
    opts = data.get("server_options", {})
    teams = {team for (team, _slot) in data.get("connect_names", {}).values()}
    if len(teams) > 1:
        raise SystemExit("multi-team games are not supported by synchro-server yet")

    slots = []
    for slot, info in sorted(data["slot_info"].items()):
        if getattr(info, "type", 1) != 1:  # 1 = player, 2 = item-link group
            raise SystemExit(f"slot {slot} ({info.name}) is a group: item links are not supported yet")
        start = [
            {"item": int(item), "flags": 0}
            for item in data.get("precollected_items", {}).get(slot, [])
        ]
        slots.append({
            "slot": int(slot),
            "name": info.name,
            "game": info.game,
            "slot_data": to_json(data.get("slot_data", {}).get(slot, {})),
            "start_inventory": start,
        })

    locations = {}
    for slot, locs in data["locations"].items():
        locations[str(slot)] = {
            str(loc): {"item": int(item), "player": int(player), "flags": int(flags)}
            for loc, (item, player, flags) in locs.items()
        }

    datapackage = {}
    for game, pkg in data["datapackage"].items():
        datapackage[game] = {
            "item_name_to_id": {k: int(v) for k, v in pkg["item_name_to_id"].items()},
            "location_name_to_id": {k: int(v) for k, v in pkg["location_name_to_id"].items()},
            "checksum": pkg.get("checksum", ""),
        }

    return {
        "seed_name": data["seed_name"],
        "options": {
            "password": opts.get("server_password") or opts.get("password"),
            "hint_cost": int(opts.get("hint_cost", 10)),
            "location_check_points": int(opts.get("location_check_points", 1)),
            "release": PERMISSIONS.get(opts.get("release_mode", "auto"), 0b110),
            "collect": PERMISSIONS.get(opts.get("collect_mode", "auto"), 0b110),
            "remaining": PERMISSIONS.get(opts.get("remaining_mode", "goal"), 0b010),
            "death_link_amnesty": 1,
            "path_hint_cost": 3,
        },
        "slots": slots,
        "locations": locations,
        "datapackage": datapackage,
        "spheres": [
            {str(slot): sorted(int(loc) for loc in locs) for slot, locs in sphere.items()}
            for sphere in data.get("spheres", [])
        ],
    }


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    sys.path.insert(0, os.getcwd())
    result = convert(load_archipelago(sys.argv[1]))
    with open(sys.argv[2], "w", encoding="utf-8") as f:
        json.dump(result, f, ensure_ascii=False)
    for s in result["slots"]:
        n = len(result["locations"].get(str(s["slot"]), {}))
        print(f"slot {s['slot']}: {s['name']} ({s['game']}), {n} locations")


if __name__ == "__main__":
    main()
