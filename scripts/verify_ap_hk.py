"""Check Synchro's Hollow Knight placements with Archipelago's own logic.

Generates nothing itself: it takes Synchro multidata files (one Hollow Knight player in
slot 1), places their items into Archipelago's Hollow Knight world and asks
Archipelago whether every location is reachable and The Hollow Knight can be beaten.

Usage (from a clone of Archipelago, its requirements installed):

    python /path/to/synchro/scripts/verify_ap_hk.py seed1.multidata.json [seed2.multidata.json ...]
"""

import json
import os
import sys

sys.path.insert(0, os.getcwd())

from BaseClasses import CollectionState  # noqa: E402
from test.general import setup_solo_multiworld  # noqa: E402
from worlds.hk import HKWorld  # noqa: E402
from worlds.hk.Rules import _hk_can_beat_thk  # noqa: E402


def check(path):
    data = json.load(open(path, encoding="utf-8"))
    mw = setup_solo_multiworld(HKWorld, seed=1)
    world = mw.worlds[1]
    id_to_item = {v: k for k, v in world.item_name_to_id.items()}
    by_address = {loc.address: loc for loc in mw.get_locations(1) if loc.address is not None}
    placements = data["locations"]["1"]
    assert len(placements) == len(by_address), f"{len(placements)} placements for {len(by_address)} locations"
    mw.itempool.clear()
    for address, placement in placements.items():
        by_address[int(address)].place_locked_item(world.create_item(id_to_item[placement["item"]]))
    state = CollectionState(mw)
    state.sweep_for_advancements()
    unreachable = [loc.name for loc in by_address.values() if not loc.can_reach(state)]
    beaten = _hk_can_beat_thk(state, 1)
    ok = not unreachable and beaten
    print(f"{'OK ' if ok else 'BAD'} {os.path.basename(path)}: unreachable={unreachable[:5]} thk={beaten}")
    return ok


if __name__ == "__main__":
    results = [check(p) for p in sys.argv[1:]]
    print(f"{sum(results)}/{len(results)} seeds valid for Archipelago")
    sys.exit(0 if all(results) else 1)
