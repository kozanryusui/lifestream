# Randomizer Data

## Purpose

Shared definition and field patches of the randomizer. The game embeds and
reads these files at runtime; nothing here contains original game data.

## Responsibilities

- `data/`: items, regions, locations, events and options in TOML, with stable
  ids that are also the Archipelago ids.
- `patches/`: field patches in the `field_patch` language; they report
  locations, hints and stable events with `host.signal` and read the game
  state with `host.query`.
- `generated/lifestream.json`: the definition for the APWorld, written by
  `tools randomizer build`. `tools randomizer apworld` packs it with the
  world source of [`apworld/lifestream`](../apworld/lifestream/__init__.py)
  into `generated/lifestream.apworld`.

## Key Files

| Path | Content |
| --- | --- |
| `data/items.toml` | Items and their effects |
| `data/regions.toml` | Town and dungeon regions, the exit rules inside them and their fields with random encounters |
| `data/start_locations.toml` | Towns where a game can begin: region, area key and start position |
| `data/world.toml` | Inputs of the world map graph: start region, land region names, entrances with their rules, vehicles with their positions per start location, chocobos, manual cases; field tables and excluded fields of the enemies |
| `data/world.generated.toml` | World map regions, exits and encounter areas that `tools randomizer world` writes from `world.toml` and the terrain |
| `data/enemies.generated.toml` | Regions per enemy whose random encounters contain it, from the same command, the world encounter tables and the `fields` of `regions.toml` |
| `data/locations/*.toml` | Locations per survey region |
| `data/start.toml` | Flags that a randomizer game sets at its start to skip scenes and tutorials |
| `patches/test/` | Development patches for scene tests |

After a change of `world.toml` or of the `fields` of `regions.toml`, run
`cargo run -p tools -- randomizer world` and build the tools again;
`randomizer build` fails while a generated file is out of date. After a change, run `cargo run -p tools -- randomizer build`
once per data set and language; `cargo run -p tools -- randomizer patch
<files> --update` adds the fingerprints of a data set to new patches.

## Integration Links

- [Player guide](../doc/randomizer.md)
- [Definition crate](../crates/lifestream-randomizer-logic/src/lib.rs)
- [Patch language](../crates/lifestream-lang/src/field/patch.rs)
