"""Archipelago world of Lifestream, a Final Fantasy VII reimplementation.

The world reads the randomizer definition that `tools randomizer build`
writes (data/lifestream.json): items, locations, regions, events, options and
rules. Rules arrive as Rule Builder dicts. Before `rule_from_dict`, the world
replaces three forms that the Rule Builder does not know:

- `Option` dicts become `True_` or `False_` from the slot options.
- Counts of the form {"option": KEY} become the option value.
- Derived counts become event items: "boss_defeated" and "<group>_defeated"
  are event items at an event location per boss location, so a boss counts
  also with boss locations off, as in the game; "characters" tests the item
  group of the character items.

The item pool follows the local generator of the game
(crates/lifestream-randomizer-logic/src/generate.rs).
"""

import dataclasses
import json
import pkgutil
import textwrap
from typing import Any

from BaseClasses import Item, ItemClassification, Location, Region
from Options import (Choice, DefaultOnToggle, NamedRange, OptionError, OptionGroup, PerGameCommonOptions, Range,
                     Toggle)
from worlds.AutoWorld import WebWorld, World

DEFINITION: dict[str, Any] = json.loads(pkgutil.get_data(__name__, "data/lifestream.json") or b"{}")

# Location kinds and the toggle option that enables them; other kinds do not take part yet.
KIND_OPTIONS = {"original": "locations_original", "boss": "locations_boss", "enemy": "locations_enemy",
                "enemy_steal": "locations_enemy_steals", "enemy_skill": "locations_enemy_skills",
                "enemy_morph": "locations_enemy_morphs", "shop": "locations_shop"}

# Pairs of range options where the first must not exceed the second.
LIMITS = [("huge_materia_needed", "huge_materia_total"), ("holy_needed", "holy_total")]
# Start locations by key, and the option value that draws one.
START_LOCATIONS: dict[str, dict[str, Any]] = {start["key"]: start for start in DEFINITION["start_locations"]}
RANDOM_START = "draw"

CHARACTER_GROUP = "Characters"
VICTORY = "victory"

# Characters in roster order, as the game's Character::ALL.
CHARACTERS = ["cloud", "barret", "tifa", "aerith", "red_xiii", "yuffie", "cait_sith", "vincent", "cid",
              "sephiroth"]
RANDOM_SLOT = "draw"


# Characters per help line; the tooltips of the Options Creator do not wrap.
HELP_WIDTH = 65
# Help of the choices whose values are plain names; it replaces the help per value.
NAME_CHOICE_HELP = {
    "start_location": "The place where the game begins. Random draws one of the enabled places.",
    "roster_slot_1": "The character who leads the party at the start.",
    **{f"roster_slot_{slot}": "A character you have at the start." for slot in range(2, len(CHARACTERS) + 1)},
}


def option_help(option: dict[str, Any]) -> str:
    """Returns the help text of an option: its help or a line per value of a
    choice, and the condition under which the game shows the option."""
    lines = [NAME_CHOICE_HELP.get(option["key"]) or option["help"]]
    if not lines[0]:
        lines = [f"{label}: {text}" for label, text in zip(option.get("labels", []), option.get("value_help", []))]
    if option["condition"]:
        lines += ["", f"Only used when {option['condition']}."]
    return "\n".join(textwrap.fill(line, HELP_WIDTH, subsequent_indent="  ") for line in lines)


def make_option(option: dict[str, Any]) -> type:
    """Returns an option class for an option of the definition."""
    attributes: dict[str, Any] = {"__doc__": option_help(option), "display_name": option["name"]}
    kind = option["kind"]
    if kind == "toggle":
        base: type = DefaultOnToggle if option["default"] else Toggle
    elif kind == "choice":
        base = Choice
        for index, value in enumerate(option["values"]):
            attributes[f"option_{value}"] = index
        labels = option["labels"]
        attributes["get_option_name"] = classmethod(lambda cls, value: labels[value])
        attributes["default"] = option["values"].index(option["default"])
    else:
        base = Range
        attributes["range_start"] = option["min"]
        attributes["range_end"] = option["max"]
        attributes["default"] = option["default"]
        if option.get("min_label"):
            base = NamedRange
            attributes["special_range_names"] = {option["min_label"].lower(): option["min"]}
    return type("".join(part.title() for part in option["key"].split("_")), (base,), attributes)


OPTION_CLASSES = {option["key"]: make_option(option) for option in DEFINITION["options"]}

LifestreamOptions = dataclasses.make_dataclass(
    "LifestreamOptions",
    list(OPTION_CLASSES.items()),
    bases=(PerGameCommonOptions,),
)


def option_groups() -> list[OptionGroup]:
    """Returns an option group per page of the options window of the game."""
    pages: dict[str, list[type]] = {}
    for option in DEFINITION["options"]:
        pages.setdefault(option["page"], []).append(OPTION_CLASSES[option["key"]])
    return [OptionGroup(page, options) for page, options in pages.items()]


class LifestreamWeb(WebWorld):
    option_groups = option_groups()


class LifestreamItem(Item):
    game = "Lifestream"


class LifestreamLocation(Location):
    game = "Lifestream"


class LifestreamWorld(World):
    """Final Fantasy VII in Lifestream, as an open world: the game starts in
    a town at the end of the story, and items, characters and vehicles open the
    world."""

    game = "Lifestream"
    web = LifestreamWeb()
    options_dataclass = LifestreamOptions
    topology_present = True
    item_name_to_id = {item["name"]: item["id"] for item in DEFINITION["items"]}
    location_name_to_id = {location["name"]: location["id"] for location in DEFINITION["locations"]}
    item_name_groups = {CHARACTER_GROUP: {item["name"] for item in DEFINITION["items"] if item["character"]}}
    origin_region_name = next(region["name"] for region in DEFINITION["regions"] if region["start"])
    # Universal Tracker regenerates the world from the slot data alone.
    ut_can_gen_without_yaml = True

    @staticmethod
    def interpret_slot_data(slot_data: dict[str, Any]) -> dict[str, Any]:
        """Returns the slot data that Universal Tracker passes to its regeneration."""
        return slot_data

    def option_value(self, key: str) -> int | str:
        """Returns the value of an option as the game stores it: choices as
        their value name, toggles as 0 or 1, ranges as numbers."""
        option = getattr(self.options, key)
        if isinstance(option, Choice):
            return option.current_key
        return int(option.value)

    start: str
    roster: list[str]
    open_keys: list[str]
    boss_map: dict[int, int]
    formation_map: dict[int, int]
    entrance_map: dict[int, int]

    def draw_start(self) -> str:
        """Draws the start location, as the game's `draw_start`, and returns its key."""
        value = self.option_value("start_location")
        if value != RANDOM_START:
            return str(value)
        enabled = [key for key in START_LOCATIONS if self.option_value(f"start_random_{key}")]
        if not enabled:
            raise OptionError("Lifestream: turn on a random start location")
        return self.random.choice(enabled)

    def draw_open_keys(self) -> list[str]:
        """Draws the locked areas, as the game's `draw_open_keys`, and returns
        the item keys of the area keys owned from the start: the key of the start location,
        every key of a group whose toggle is off and the keys that the draw
        leaves open."""
        groups: dict[tuple[str, str | None], list[str]] = {}
        for item in DEFINITION["items"]:
            if item["key_toggle"] and item["name"] != START_LOCATIONS[self.start]["area_key"]:
                groups.setdefault((item["key_toggle"], item["key_locked_count"]), []).append(item["key"])
        locked: set[str] = set()
        for (toggle, count_option), keys in groups.items():
            if not self.option_value(toggle):
                continue
            count = self.option_value(count_option) if count_option else len(keys)
            locked.update(self.random.sample(keys, min(int(count), len(keys))))
        return [item["key"] for item in DEFINITION["items"] if item["key_toggle"] and item["key"] not in locked]

    def draw_boss_map(self) -> dict[int, int]:
        """Draws the bosses of the boss shuffle, as the game's `draw_boss_map`,
        and returns the boss location id by site location id: a permutation of
        the shuffled boss locations in the game, empty while the option is off."""
        if not self.option_value("boss_shuffle"):
            return {}
        sites = [location["id"] for location in DEFINITION["locations"]
                 if location["shuffled"]
                 and (location["shuffle_option"] is None or self.option_value(location["shuffle_option"]))
                 and self.rule_holds_options(location["pool"])]
        bosses = list(sites)
        self.random.shuffle(bosses)
        return dict(zip(sites, bosses))

    def draw_formation_map(self) -> dict[int, int]:
        """Draws the formations of the enemy shuffle, as the game's
        `draw_formation_map`, and returns the placed formation id by site
        formation id: a permutation of the shuffled formations whose pool rule
        holds, empty while the option is off."""
        if not self.option_value("enemy_shuffle"):
            return {}
        sites = [formation["id"] for formation in DEFINITION["formations"]
                 if formation["shuffled"] and self.rule_holds_options(formation["pool"])]
        placed = list(sites)
        self.random.shuffle(placed)
        return dict(zip(sites, placed))

    def draw_entrance_map(self) -> dict[int, int]:
        """Draws the areas of the entrance shuffle, as the game's
        `draw_entrance_map`, and returns the area destination by trigger
        destination: a permutation of the world entrances other than the
        entrances of the start location, empty while the option is off. A
        trigger without an arrival, where the party returns on its vehicle,
        takes a closed area first, so that no other way leads the party out
        at that arrival."""
        if not self.option_value("entrance_shuffle"):
            return {}
        start = START_LOCATIONS[self.start]["region"]
        pool = [entrance for entrance in DEFINITION["world_entrances"] if entrance["region"] != start]
        areas = [entrance["destination"] for entrance in pool]
        closed = {entrance["destination"] for entrance in pool if entrance["closed"]}
        drawn: dict[int, int] = {}
        for entrance in pool:
            if entrance["arrival"] is not None:
                continue
            candidates = [area for area in areas if area in closed]
            if not candidates:
                raise OptionError(f"Lifestream: no closed area is left for world entrance {entrance['destination']}")
            area = self.random.choice(candidates)
            areas.remove(area)
            drawn[entrance["destination"]] = area
        self.random.shuffle(areas)
        triggers = [entrance["destination"] for entrance in pool if entrance["destination"] not in drawn]
        return {**drawn, **dict(zip(triggers, areas))}

    def draw_roster(self) -> list[str]:
        """Draws the characters of the start roster, as the game's
        `draw_roster`: fixed slots first, then random slots from the enabled
        characters that no slot holds, in slot order. A random roster size
        is drawn from roster_size to roster_size_max."""
        size = self.option_value("roster_size")
        if self.option_value("roster_size_random"):
            most = self.option_value("roster_size_max")
            if size > most:
                raise OptionError("Lifestream: option roster_size is above roster_size_max")
            size = self.random.randint(size, most)
        enabled = [key for key in CHARACTERS if self.option_value(f"character_{key}") == 1]
        if size > len(enabled):
            raise OptionError(f"Lifestream: the start roster of {size} needs {size} enabled "
                              f"characters, {len(enabled)} are enabled")
        slots: list[str | None] = []
        for slot in range(1, size + 1):
            value = self.option_value(f"roster_slot_{slot}")
            if value == RANDOM_SLOT:
                slots.append(None)
                continue
            if value not in enabled:
                raise OptionError(f"Lifestream: roster_slot_{slot} names {value}, whose character option is off")
            if value in slots:
                raise OptionError(f"Lifestream: roster_slot_{slot} names {value}, which an earlier slot holds")
            slots.append(value)
        free = [key for key in enabled if key not in slots]
        return [slot if slot else free.pop(self.random.randrange(len(free))) for slot in slots]

    def generate_early(self) -> None:
        # Universal Tracker passes the slot data of the tracked slot; its
        # options replace the options of the YAML.
        passthrough = getattr(self.multiworld, "re_gen_passthrough", {}).get(self.game)
        if passthrough:
            for key, value in passthrough["options"].items():
                option = getattr(self.options, key, None)
                if isinstance(option, Choice):
                    option.value = option.options[value]
                elif option is not None:
                    option.value = int(value)
        for needed, total in LIMITS:
            if self.option_value(needed) > self.option_value(total):
                raise OptionError(f"Lifestream: option {needed} is above {total}")
        # The rules test the option for the drawn location, so the draw
        # replaces its value. The slot data then holds the drawn location.
        self.start = self.draw_start()
        self.options.start_location.value = self.options.start_location.options[self.start]
        if passthrough:
            self.roster = list(passthrough.get("roster", []))
            self.open_keys = list(passthrough.get("open_keys", []))
            # JSON object keys are strings.
            self.boss_map = {int(site): int(boss) for site, boss in passthrough.get("boss_map", {}).items()}
            self.formation_map = {int(site): int(placed)
                                  for site, placed in passthrough.get("formation_map", {}).items()}
            self.entrance_map = {int(trigger): int(area)
                                 for trigger, area in passthrough.get("entrance_map", {}).items()}
        else:
            self.roster = self.draw_roster()
            self.open_keys = self.draw_open_keys()
            self.boss_map = self.draw_boss_map()
            self.formation_map = self.draw_formation_map()
            self.entrance_map = self.draw_entrance_map()
        # The start roster is owned from the start; the game finds these
        # characters available already and ignores their items.
        for key in self.roster:
            self.multiworld.push_precollected(self.create_item(self.character_item(key)))
        # The keys of the open areas are owned from the start too.
        for name in self.open_key_names():
            self.multiworld.push_precollected(self.create_item(name))
        # A town with few locations gets one of its ways out early in this world.
        early = START_LOCATIONS[self.start]["early"]
        if early and not passthrough:
            self.multiworld.local_early_items[self.player][self.random.choice(early)] = 1
        # Items whose start rule holds, as the game's `start_items`.
        for name in self.start_item_names():
            self.multiworld.push_precollected(self.create_item(name))

    def start_item_names(self) -> list[str]:
        """Returns the names of the items whose start rule holds."""
        return [item["name"] for item in DEFINITION["items"]
                if item["start"] is not None and self.rule_holds_options(item["start"])]

    def open_key_names(self) -> list[str]:
        """Returns the item names of the open area keys."""
        return [item["name"] for item in DEFINITION["items"] if item["key"] in self.open_keys]

    @staticmethod
    def character_item(key: str) -> str:
        """Returns the item name of a character key."""
        return next(item["name"] for item in DEFINITION["items"] if item["key"] == f"character_{key}")

    def create_item(self, name: str) -> Item:
        item = next(item for item in DEFINITION["items"] if item["name"] == name)
        if self.is_progression(item):
            classification = ItemClassification.progression
        elif "unique" in item["categories"]:
            classification = ItemClassification.useful
        elif "trap" in item["categories"]:
            classification = ItemClassification.trap
        else:
            classification = ItemClassification.filler
        return LifestreamItem(name, classification, item["id"], self.player)

    def is_progression(self, item: dict[str, Any]) -> bool:
        """Returns whether an item opens checks with these options, as the game's
        `is_progression`."""
        rule = item["progression_when"]
        return "progression" in item["categories"] or (rule is not None and self.rule_holds_options(rule))

    def create_event(self, region: Region, location_name: str, item_name: str) -> LifestreamLocation:
        """Adds an event location with a locked event item to the region."""
        location = LifestreamLocation(self.player, location_name, None, region)
        location.place_locked_item(LifestreamItem(item_name, ItemClassification.progression, None, self.player))
        region.locations.append(location)
        return location

    def option_holds(self, args: dict[str, Any]) -> bool:
        """Evaluates an Option dict: a toggle test without value, else an equality
        or, with `at_least`, a minimum test."""
        current = self.option_value(args["option"])
        if args["value"] is None:
            matched = current == 1
        elif args.get("at_least"):
            matched = current >= args["value"]
        else:
            matched = current == args["value"]
        return matched != args["negated"]

    def convert(self, rule: dict[str, Any]) -> dict[str, Any]:
        """Replaces the Option dicts, option counts and the character count of a rule dict."""
        name = rule["rule"]
        if name == "Option":
            return {"rule": "True_" if self.option_holds(rule["args"]) else "False_", "args": {}}
        if "children" in rule:
            return {**rule, "children": [self.convert(child) for child in rule["children"]]}
        args = dict(rule.get("args", {}))
        if isinstance(args.get("count"), dict):
            args["count"] = self.option_value(args["count"]["option"])
        if name == "Has" and args.get("item_name") == "characters":
            return {"rule": "HasGroup", "args": {"item_name_group": CHARACTER_GROUP, "count": args["count"]}}
        return {**rule, "args": args}

    def rule(self, rule: dict[str, Any]) -> Any:
        return self.rule_from_dict(self.convert(rule))

    def location_enabled(self, location: dict[str, Any]) -> bool:
        option = KIND_OPTIONS.get(location["kind"])
        return option is not None and self.option_value(option) == 1

    def create_regions(self) -> None:
        regions = {region["name"]: Region(region["name"], self.player, self.multiworld) for region in DEFINITION["regions"]}
        self.multiworld.regions.extend(regions.values())
        # Rules by source and destination: a world entrance can join two
        # regions that an exit or another entrance joins too, and Archipelago
        # names an entrance after its source and destination.
        connections: dict[tuple[str, str], list[dict[str, Any]]] = {}
        for region in DEFINITION["regions"]:
            for exit_ in region["exits"]:
                connections.setdefault((region["name"], exit_["to"]), []).append(exit_["rule"])
        # As the game's `Logic::with_entrances`: a trigger leads into the
        # region of its area under the rule of the area, and the area back to
        # the arrival of the trigger. A trigger without an arrival returns the
        # party on the vehicle that it came with.
        by_destination = {entrance["destination"]: entrance for entrance in DEFINITION["world_entrances"]}
        free = {"rule": "True_", "options": [], "filtered_resolution": False, "args": {}}
        for trigger in DEFINITION["world_entrances"]:
            area = by_destination[self.entrance_map.get(trigger["destination"], trigger["destination"])]
            for source in trigger["from"]:
                connections.setdefault((source, area["region"]), []).append(area["rule"])
            if trigger["arrival"] is not None:
                connections.setdefault((area["region"], trigger["arrival"]), []).append(free)
        for (source, destination), rules in connections.items():
            rule = rules[0] if len(rules) == 1 else {
                "rule": "Or", "options": [], "filtered_resolution": False, "children": rules}
            self.create_entrance(regions[source], regions[destination], self.rule(rule))
        groups = {derived["source"]["group"]: derived["key"] for derived in DEFINITION["derived"]
                  if isinstance(derived["source"], dict)}
        by_id = {location["id"]: location for location in DEFINITION["locations"]}
        site_of = {boss: site for site, boss in self.boss_map.items()}
        for location in DEFINITION["locations"]:
            # A location whose pool rule fails is not in the game, for example
            # one that needs a character that is off.
            if not self.rule_holds_options(location["pool"]):
                continue
            # A boss that the boss shuffle moves takes the region and the rule of its site.
            site = by_id[site_of.get(location["id"], location["id"])]
            region = regions[site["region"]]
            rule = site["rule"]
            if self.location_enabled(location):
                created = LifestreamLocation(self.player, location["name"], location["id"], region)
                region.locations.append(created)
                self.set_rule(created, self.rule(rule))
            elif location["kind"] == "original" and location["vanilla"]:
                # A disabled original location keeps its vanilla item.
                created = LifestreamLocation(self.player, location["name"], location["id"], region)
                region.locations.append(created)
                self.set_rule(created, self.rule(rule))
                created.place_locked_item(self.create_item(location["vanilla"]))
            if location["kind"] == "boss":
                # Boss wins count whether the boss location takes part or not.
                counts = ["boss_defeated"] + ([groups[location["group"]]] if location["group"] in groups else [])
                for count in counts:
                    event = self.create_event(region, f"{location['name']} ({count})", count)
                    self.set_rule(event, self.rule(rule))
        enemy_rules = self.enemy_event_rules()
        for event in DEFINITION["events"]:
            # An event of switched-off content does not exist.
            if not self.rule_holds_options(event["pool"]):
                continue
            created = self.create_event(regions[event["region"]], event["name"], event["name"])
            self.set_rule(created, self.rule(enemy_rules.get(event["name"], event["rule"])))

    def enemy_event_rules(self) -> dict[str, dict[str, Any]]:
        """Returns the rule of each enemy event by event name, as the game's
        `Logic::with_formations`: a source of the site of a formation with the
        enemy holds. A formation that the enemy shuffle does not move is its
        own site."""
        by_id = {formation["id"]: formation for formation in DEFINITION["formations"]}
        site_of = {placed: site for site, placed in self.formation_map.items()}
        rules: dict[str, dict[str, Any]] = {}
        for enemy_event in DEFINITION["enemy_events"]:
            children = [by_id[site_of.get(formation["id"], formation["id"])]["rule"]
                        for formation in DEFINITION["formations"] if enemy_event["enemy"] in formation["enemies"]]
            rules[enemy_event["name"]] = {"rule": "Or", "options": [], "filtered_resolution": False,
                                          "children": children}
        return rules

    def create_items(self) -> None:
        in_game = [location for location in DEFINITION["locations"] if self.rule_holds_options(location["pool"])]
        open_locations = [location for location in in_game if self.location_enabled(location)]
        fixed = [location["vanilla"] for location in in_game
                 if not self.location_enabled(location) and location["kind"] == "original" and location["vanilla"]]
        roster_items = {self.character_item(key) for key in self.roster}
        roster_items.update(self.open_key_names())
        roster_items.update(self.start_item_names())
        progression: list[str] = []
        unique: list[str] = []
        filler: list[str] = []
        for item in DEFINITION["items"]:
            if not self.rule_holds_options(item["pool"]) or item["name"] in roster_items:
                continue
            count = (
                self.option_value(item["count_option"])
                if item["count_option"] and self.rule_holds_options(item["count_when"])
                else item["count"]
            )
            if self.is_progression(item):
                progression += [item["name"]] * count
            elif "unique" in item["categories"]:
                unique += [item["name"]] * count
            if "filler" in item["categories"]:
                filler.append(item["name"])
        # A vanilla item that a disabled location keeps leaves the pool once.
        for name in fixed:
            if name in unique:
                unique.remove(name)
        if len(progression) > len(open_locations):
            raise OptionError(
                f"Lifestream: {len(progression)} progression items do not fit {len(open_locations)} open locations")
        rest = len(open_locations) - len(progression)
        traps = [(item["name"], self.option_value(f"trap_weight_{item['effect_trap']}"))
                 for item in DEFINITION["items"] if item.get("effect_trap")]
        traps = [(name, weight) for name, weight in traps if weight > 0]
        # As the game's generator: traps take `trap_percent` of the open locations,
        # by weight, before the unique items.
        trap_count = min(len(open_locations) * self.option_value("trap_percent") // 100, rest) if traps else 0
        trap_items = self.random.choices([name for name, _ in traps], [weight for _, weight in traps],
                                         k=trap_count) if trap_count else []
        self.random.shuffle(unique)
        pool = progression + trap_items + unique[:rest - trap_count]
        pool += [self.random.choice(filler) for _ in range(len(open_locations) - len(pool))]
        self.multiworld.itempool += [self.create_item(name) for name in pool]

    def rule_holds_options(self, rule: dict[str, Any]) -> bool:
        """Evaluates a pool rule, which tests options only."""
        name = rule["rule"]
        if name == "Option":
            return self.option_holds(rule["args"])
        if name == "And":
            return all(self.rule_holds_options(child) for child in rule["children"])
        if name == "Or":
            return any(self.rule_holds_options(child) for child in rule["children"])
        return name == "True_"

    def set_rules(self) -> None:
        victory = next(event["name"] for event in DEFINITION["events"] if event["key"] == VICTORY)
        self.set_completion_rule(self.rule_from_dict({"rule": "Has", "args": {"item_name": victory}}))

    def get_filler_item_name(self) -> str:
        return self.random.choice([item["name"] for item in DEFINITION["items"] if "filler" in item["categories"]])

    def fill_slot_data(self) -> dict[str, Any]:
        return {
            "format": DEFINITION["format"],
            "version": DEFINITION["version"],
            "options": {option["key"]: self.option_value(option["key"]) for option in DEFINITION["options"]},
            "start": self.start,
            "roster": self.roster,
            "open_keys": self.open_keys,
            "boss_map": self.boss_map,
            "formation_map": self.formation_map,
            "entrance_map": self.entrance_map,
        }
