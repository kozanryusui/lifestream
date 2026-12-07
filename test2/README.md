# test2

## Purpose

Compiles the test2 script and text languages into the native data of the
original PC release, and decompiles stock data into those languages.

test2 is experimental. The languages, the catalog layout and the file formats
of [doc/](doc/) are subject to change without notice.

## Responsibilities

- Parse script, text, definitions, and configuration files of a catalog
  folder and report diagnostics at source locations.
- Lower each language to native program units, and raise native units to
  source, for tutorials, battle cameras, actor streams, battle AI, world
  events, and field scripts; convert the field asset sections, field and
  world models, battle data, battle models, battle effects, the world map
  resources, music, movies, sound effects, menu resources, credits, the
  Battle Square handicaps, and the disc change and game over screens to
  source files and back.
- Check that stock data rebuilds exactly, apart from documented
  normalizations, and that the reference documents match the command tables.
- Format source files, report each compilation in a build report, and list
  the family and support status of every game data resource.

## Key Files

| Path | Content |
| --- | --- |
| [doc/formats/](doc/formats/README.md) | Reference of every catalog file format: keys, ranges, effects, invariants |
| [doc/FIELD_FAMILY.md](doc/FIELD_FAMILY.md) | Scope and decisions of the field asset family |
| [doc/FIELD_MODELS_FAMILY.md](doc/FIELD_MODELS_FAMILY.md) | Scope and decisions of the field model family |
| [doc/BATTLE_DATA_FAMILY.md](doc/BATTLE_DATA_FAMILY.md) | Scope and decisions of the battle data family |
| [doc/BATTLE_MODELS_FAMILY.md](doc/BATTLE_MODELS_FAMILY.md) | Scope and decisions of the battle model family |
| [doc/BATTLE_EFFECTS_FAMILY.md](doc/BATTLE_EFFECTS_FAMILY.md) | Scope and decisions of the battle effect family |
| [doc/WORLD_MAP_FAMILY.md](doc/WORLD_MAP_FAMILY.md) | Scope and decisions of the world map family |
| [doc/MEDIA_FAMILY.md](doc/MEDIA_FAMILY.md) | Scope and decisions of the music and movie family |
| [doc/SOUND_FAMILY.md](doc/SOUND_FAMILY.md) | Scope and decisions of the sound effect family |
| [doc/MENU_FAMILY.md](doc/MENU_FAMILY.md) | Scope and decisions of the menu resource family |
| [doc/CREDITS_FAMILY.md](doc/CREDITS_FAMILY.md) | Scope and decisions of the credits family |
| [doc/REMAINING_FAMILY.md](doc/REMAINING_FAMILY.md) | Actor stream layout, Battle Square handicaps, and disc change and game over screens |
| [doc/LANGUAGES.md](doc/LANGUAGES.md) | Index of the language specifications |
| [doc/languages/](doc/languages/) | Language manuals and references |
| [src/bin/test2.rs](src/bin/test2.rs) | Command-line interface |
| [../crates/lifestream-lang/src/](../crates/lifestream-lang/src/lib.rs) | Language core: lexer, structure, expression and declaration parsers, diagnostics, saved memory names, field language compiler and decompiler |
| [src/lang/](src/lang/) | Decompiler and compiler of each language |
| [src/asset/](src/asset/) | Decompiler and compiler of the asset families |
| [src/report.rs](src/report.rs) | Build report of `test2 compile` |
| [src/format.rs](src/format.rs) | Canonical layout of `test2 format` |
| [src/references.rs](src/references.rs) | Reference check of `test2 references` |
| [src/inventory.rs](src/inventory.rs) | Resource list of `test2 inventory` |

## Integration Links

- [Workspace overview](../README.md)
- [formats](../crates/lifestream-formats/src/README.md) and the VM crates decode and, per
  phase, encode the native units.
