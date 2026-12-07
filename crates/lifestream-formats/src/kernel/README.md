# crates/lifestream-formats/src/kernel

Parsers for FF7's kernel data archives containing core gameplay tables and text.

## Overview

FF7 stores its gameplay data in two companion archives:

- **KERNEL.BIN** (`kernel1/`) — gzip-compressed binary sections for commands, attacks, characters, items, equipment, and materia
- **KERNEL2.BIN** (`kernel2/`) — LZSS-compressed text tables with names and descriptions for all game entities

The `Kernel` struct in `mod.rs` parses both archives from byte slices.

## Architecture

```
kernel/
  mod.rs        - Kernel (combined), Kernel1, Kernel2 re-exports
  kernel1/
    mod.rs      - KERNEL.BIN section dispatch (gzip decompression + type routing)
    types.rs    - Shared parser types: EquipFlags, TargetFlags, packed element and status lists, etc.
    command.rs  - Battle command definitions
    equipment_effects.rs - Conversion helpers for semantic equipment effects
    attack.rs   - Attack/ability stat blocks (also used by scene.bin)
    character.rs- Playable character base stats and growth curves
    init.rs     - Initial party/inventory setup
    item.rs     - Consumable item definitions
    weapon.rs   - Weapon stats, materia slots, equip restrictions
    armor.rs    - Armor stats, materia slots, equip restrictions
    accessory.rs- Accessory stats and equip restrictions
    materia.rs  - Materia types, AP curves, linked abilities
  kernel2/
    mod.rs      - KERNEL2.BIN text table extraction (LZSS + offset-table text sections)
```

## KERNEL.BIN format

Each section is stored as:
```
u16  compressed_length
u16  uncompressed_length
u16  section_type        (KernelSectionType enum)
[compressed_length bytes of gzip data]
```

Sections are read until the four-byte zero padding suffix. The parser requires
exactly one Command, Attack, Character, Init, Item, Weapon, Armor, Accessory,
and Materia section. It rejects truncated headers, duplicate gameplay
sections, missing gameplay sections, malformed records, and unconsumed bytes
inside gameplay section payloads. Type-9 text sections may repeat because this
parser does not consume their payloads.

The item-family tables contain 128 items, 128 weapons, 32 armor records, 32 accessories, and 96 materia records.

## KERNEL2.BIN format

The entire file is LZSS-compressed. After decompression, it contains 18 sequential sections, each with:
```
u32  section_length
[section_length bytes of text data]
```

Within each section, text entries use a `u16` offset table (first `u16` divided by 2 gives the entry count). Text uses FF7's custom character encoding, parsed by `common::text`.

The parser requires all 18 sections and validates the item-family name and description counts against the corresponding KERNEL.BIN tables.

## Shared types

Game-domain values are defined under `crates/lifestream-formats/src/game`; parser-specific packed
types remain under `kernel1/types.rs`.

| Type | Description |
|------|-------------|
| `Element` | 16 elemental/physical damage types (Fire, Ice, Bolt, Cut, etc.) |
| `StatusEffect` | 32 status conditions (Poison, Haste, Berserk, Death, etc.) |
| `EquipFlags` | Per-character equipment eligibility bitfield |
| `MateriaSlotType` | Materia slot layout values (empty, unlinked, linked) |
| `TargetFlags` | Targeting rules (enemies, row, all, random, etc.) |
| `SpecialAttackType` | Attack modifier flags (drain, reflect, ignore defense, etc.) |
| `ReductionType` | Elemental resistance levels (absorb, nullify, halve) |
| `GrowthRate` | Materia AP growth multipliers (Normal, Double, Triple) |

Character equipment and socket accessors convert raw init-record values into
validated identities. Parsed materia records retain
the canonical `Element`, `MateriaCategory`, `MateriaAbility`, `Stat`, and
`StatChange` values produced by parsing. Weapon, armor, and accessory records
normalize their different effect fields into `EquipmentEffects`. Item records
remain grouped by their kernel table.
