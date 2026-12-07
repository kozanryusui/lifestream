# crates/lifestream-formats/src/kernel/kernel2

Parser for KERNEL2.BIN — the game text archive containing names and descriptions for all game entities.

## Format

LZSS decoding validates the declared compressed size and token boundaries before text parsing.

The entire file is LZSS-compressed (using `common::compression::decompress_lzss`). After decompression, it contains 18 sequential sections:

```
For each section:
  u32  section_length
  [section_length bytes of text data]
```

Within each section, text entries are organized as:
```
  u16  first_offset    (divided by 2 = entry count)
  u16  offset[1]
  u16  offset[2]
  ...
  [text data bytes, each entry terminated by 0xFF]
```

## Text sections

| Index | Struct field | Text type | Content |
|-------|-------------|-----------|---------|
| 0 | `command_descs` | Battle | Command descriptions |
| 1 | `magic_descs` | Battle | Magic and skill descriptions |
| 2 | `item_descs` | Battle | Consumable item descriptions |
| 3 | `weapon_descs` | Battle | Weapon descriptions |
| 4 | `armor_descs` | Battle | Armor descriptions |
| 5 | `accessory_descs` | Battle | Accessory descriptions |
| 6 | `material_descs` | Battle | Materia descriptions |
| 7 | `key_item_descs` | Battle | Key item descriptions |
| 8 | `command_names` | Field | Command names (menu/field display) |
| 9 | `skill_names` | Battle | Skill names (battle UI display) |
| 10 | `item_names` | Field | Item names |
| 11 | `weapon_names` | Field | Weapon names |
| 12 | `armor_names` | Field | Armor names |
| 13 | `accessory_names` | Field | Accessory names |
| 14 | `material_names` | Field | Materia names |
| 15 | `key_item_names` | Field | Key item names |
| 16 | `battle_texts` | Battle | Battle-only text used by scripts |
| 17 | `summon_names` | Field | Summon attack names |

The item, weapon, armor, accessory, and materia name and description tables contain `128`, `128`, `32`, `32`, and `96` entries respectively. Parsing rejects a different section count or item-family table count.

## Text encoding

"Battle" and "Field" refer to the two text encoding variants defined in `common::text`:

- **Field text** (`Text<Field>`) — supports character name placeholders (Cloud, Barret, etc.), party member names, text color changes, and window timing controls
- **Battle text** (`Text<Battle>`) — supports skill/item/target name substitution, window color changes, and an inline compression scheme (`0xF9`) for space savings

Battle-text sections expand `0xF9` references against their section bytes before character decoding. Invalid reference ranges return errors. Field-text sections decode without battle expansion. Both variants can be converted to UTF-8 via `Text::to_utf8()`.

## Relationship to KERNEL.BIN

The text sections here correspond by index to the data sections in KERNEL.BIN (`kernel1/`). For example, `weapon_names[i]` is the display name for the weapon defined by the i-th record in the KERNEL.BIN weapon section.
