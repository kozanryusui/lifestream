# crates/lifestream-formats/src/kernel/kernel1

Parser for KERNEL.BIN — the primary gameplay data archive.

## Format

KERNEL.BIN is a sequence of independently gzip-compressed sections. Each section has a 6-byte header:

```
Offset  Size  Field
0x00    u16   compressed_length
0x02    u16   uncompressed_length
0x04    u16   section_type (KernelSectionType)
0x06    ...   [compressed_length bytes of gzip data]
```

## Sections

| Type ID | Enum variant | Module | Record size | Description |
|---------|-------------|--------|-------------|-------------|
| 0 | `Command` | `command.rs` | 8 B | Battle command definitions (Attack, Magic, Item, Summon, etc.) |
| 1 | `Attack` | `attack.rs` | 28 B | Attack/ability data: damage formula, power, accuracy, elements, status effects, MP cost, targeting |
| 2 | `Character` | `character.rs` | — | Playable character base stats, stat growth curves, and level-up tables |
| 3 | `Init` | `init.rs` | — | Initial game state: starting party, inventory, equipment, materia, and binary-writable character records |
| 4 | `Item` | `item.rs` | — | Consumable items: effect type, power, targeting, restrictions |
| 5 | `Weapon` | `weapon.rs` | — | Weapons: attack power, hit rate, materia slots, growth rate, equip restrictions |
| 6 | `Armor` | `armor.rs` | — | Armor: defense values, materia slots, growth rate, equip restrictions |
| 7 | `Accessory` | `accessory.rs` | — | Accessories: stat bonuses, elemental defense, status immunity, equip restrictions |
| 8 | `Materia` | `materia.rs` | — | Materia: type, AP thresholds, linked abilities, stat modifiers |
| 9 | `Text` | — | — | Text section (not yet parsed — names/descriptions are in KERNEL2.BIN) |

The fixed item-family table counts are:

| Table | Records |
|-------|---------|
| Item | 128 |
| Weapon | 128 |
| Armor | 32 |
| Accessory | 32 |
| Materia | 96 |

The archive ends with four zero padding bytes. Gameplay section types `0`
through `8` are required and must occur exactly once. Their decompressed
payloads must be consumed completely. Type-9 text sections may repeat.

The Command section contains 32 records. Its final four records use cursor
action `0xFF` to mark unused commands. The Character section ends with a
random-byte permutation, `scene.bin` chunk boundaries, and Magic-menu ordering
positions. `Kernel1` exposes these as `random_byte_table`,
`scene_bin_chunk_first_block_indices`, and `magic_menu_order_positions`.
Command, attack, item, weapon, armor, accessory, and materia tables use
fixed-size arrays, so truncated and oversized sections fail parsing.

## Table identities

`lifestream-formats` defines validated `WeaponId`, `ArmorId`, `AccessoryId`, and
`MateriaId` values. `CharacterRecord` parses weapon and armor bytes into
required identities, parses raw accessory `0xFF` as `None`, and rejects other
invalid equipment identities. Its status byte parses into
`CharacterStatusEffects`, which queries and mutates representable effects
through canonical `StatusEffect` values. Its row byte parses bit `0` into
`CharacterRow`, retaining the other seven bits when serializing or toggling rows.
Native Steam saves contain both `0xFE` and `0xFF` row bytes. Packed item positions decode into `ItemSlot` values, packed
materia positions decode into optional semantic instances, and initial party
positions decode into three `CharacterId` values.

## Shared types

The `types.rs` module defines parser-specific enums and bitflag wrappers shared
across sections. Game-domain values live under `crates/lifestream-formats/src/game`.

- **`Element`** (16 values) — Fire, Ice, Bolt, Earth, Poison, Gravity, Water, Wind, Holy, Restore, Cut, Hit, Punch, Shoot, Shout, Hidden
- **`StatusEffect`** (32 values) — Death, Sleep, Poison, Haste, Slow, Stop, Frog, Berserk, Barrier, Reflect, etc.
- **`EquipFlags`** — bitfield for which characters can equip an item (Cloud, Barret, Tifa, Aerith, Red XIII, Yuffie, Cait Sith, Vincent, Cid, Young Cloud, Sephiroth)
- **`MateriaSlotType`** — None, EmptyUnlinked, EmptyLeftLinked, EmptyRightLinked, Unlinked, LeftLinked, RightLinked
- Equipment records expose comparison values, character eligibility, materia
  growth and slot layouts, and a common `EquipmentEffects` value. Effects
  retain statistic changes, offensive elements and statuses, elemental defense
  categories, status immunities, and equipment-specific effects.
- Character records expose weapon and armor materia as eight-position arrays of
  optional [`MateriaInstance`](../../game/materia.rs) values.
- **`TargetFlags`** — selection_enabled, select_enemies, select_row, can_toggle_single_multi, forced_side, short_range, select_all, random
- **`SpecialAttackType`** — MP damage, darkness-affected, drain, reflectable, ignore defense, always critical, etc.
- **`ReductionType`** — Absorb, Nullify, Halve, Normal
- **`GrowthRate`** — None, Normal, Double, Triple

The `Attack` type from `attack.rs` is also used by `scene.rs` for enemy attack definitions in battle data.

## Integration

- Item-family records expose kernel operation permissions through `RestrictionFlags::permits`.
- `CharacterRecord::learn_final_limit` validates the exact prerequisite attack set before learning the final attack; existing final or unrelated learned bits reject the change.

- Materia exposes decoded linked status effects for Added Effect resolution.
- Character records expose defeated-enemy and Limit usage counters for owned snapshots.

- `kernel2/` provides the text names and descriptions that correspond to these data records
- `Kernel1` guarantees the presence of every gameplay section and stores each
  section's values in typed fields without exposing parser section wrappers
- `parser.rs` assembles the required sections into `Kernel1`, while `archive.rs`
  owns compressed section framing and decompression
- `Kernel1` owns item, weapon, armor, accessory, and materia tables
- Scalar element bytes and element bitfields decode into the canonical `Element`; bitfields produce `Vec<Element>` in ascending bit order
- Materia property-byte patterns decode directly into the canonical `MateriaCategory`
- Statistic identifiers and materia modifiers decode into canonical `Stat` and `StatChange` values
- Magic, summon, and command properties decode into canonical `MateriaAbility` values
- Item, weapon, armor, and accessory records remain available through their domain types
- `CharacterRecord` exposes typed equipment and materia identities to the memory crate
- `CharacterRecord` exposes persisted menu values for Limit level and gauge,
  typed status effects, typed battle row, level progress, HP, MP, and experience while
  preserving the serialized 132-byte layout
- `CharacterRecord::has_learned_limit` and `has_learned_limit_level` query
  learned flags using typed `LimitLevel` and `LimitAttackSlot` identities.
  Character kernel definitions assign attacks independently of learned flags.
- `CharacterRecord::to_savemap_bytes` and `CharacterRecord::from_savemap_bytes`
  write and parse the canonical 132-byte record used by savemap storage
- The init section retains 32 reserved bytes that original-format saves include
  in their checksum and preserve across save and load through
  `initial_reserved_after_stolen_materia`
- `scene.rs` imports `Attack` and kernel types for battle enemy data
- `common::compression::decompress_gzip` handles section decompression
