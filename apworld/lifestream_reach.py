"""Prints the locations that the Lifestream APWorld logic reaches with an item set.

Copy it into an Archipelago checkout that has the world in `custom_worlds`.
Usage: python lifestream_reach.py [--items key,key] [--option KEY=VALUE ...]
Mirrors `tools randomizer reach`, for comparing the Rust and the APWorld logic.
"""
import argparse
import random
from argparse import Namespace

import ModuleUpdate
ModuleUpdate.update_ran = True
from BaseClasses import CollectionState, MultiWorld
from Generate import get_seed_name
from worlds import AutoWorld
from worlds.AutoWorld import call_all

GAME = "Lifestream"
STEPS = ("generate_early", "create_regions", "create_items", "set_rules", "connect_entrances", "generate_basic")

parser = argparse.ArgumentParser()
parser.add_argument("--items", default="")
parser.add_argument("--option", action="append", default=[])
args = parser.parse_args()

world_type = AutoWorld.AutoWorldRegister.world_types[GAME]
from worlds.lifestream import DEFINITION  # noqa: E402

overrides = dict(text.split("=", 1) for text in args.option)
multiworld = MultiWorld(1)
multiworld.game[1] = GAME
multiworld.player_name = {1: "Tester"}
multiworld.set_seed(1)
random.seed(multiworld.seed)
multiworld.seed_name = get_seed_name(random)
namespace = Namespace()
for name, option in world_type.options_dataclass.type_hints.items():
    value = overrides.get(name, option.default)
    setattr(namespace, name, {1: option.from_any(int(value) if isinstance(value, str) and value.isdigit() else value)})
multiworld.set_options(namespace)
multiworld.state = CollectionState(multiworld)
for step in STEPS:
    call_all(multiworld, step)

world = multiworld.worlds[1]
name_of = {item["key"]: item["name"] for item in DEFINITION["items"]}
state = CollectionState(multiworld)
for key in filter(None, args.items.split(",")):
    state.collect(world.create_item(name_of[key]), prevent_sweep=True)
# Events (boss wins, victory) follow from the reachable event locations.
state.sweep_for_advancements(locations=[location for location in multiworld.get_locations(1) if location.address is None])
names = sorted(location.name for location in multiworld.get_locations(1)
               if location.address is not None and location.can_reach(state))
print("\n".join(names))
