# Kernel texts: `kernel/texts/<table>.fftext`

The names and descriptions of commands, skills, items, equipment, materia,
key items, and summons, and the battle messages.

## Location

| Catalog path | Native file |
| --- | --- |
| `kernel/texts/<table>.fftext` | Table of `lang-en/kernel/kernel2.bin` (and the text sections of `KERNEL.BIN`) |

The files use the [text language](../../languages/TEXT.md); a `text` block
is an entry, in ID order, named after the record it describes.

| File | Entries | Content |
| --- | --- | --- |
| `command_names`, `command_descriptions` | 32 | Battle commands |
| `skill_names`, `skill_descriptions` | 256 | Attacks 0 to 127 and the Limits (`0x80` on) |
| `item_names`, `item_descriptions` | 128 | Items |
| `weapon_names`, `weapon_descriptions` | 128 | Weapons |
| `armor_names`, `armor_descriptions` | 32 | Armor |
| `accessory_names`, `accessory_descriptions` | 32 | Accessories |
| `materia_names`, `materia_descriptions` | 96 | Materia |
| `key_item_names`, `key_item_descriptions` | 64 | Key items |
| `battle_messages` | 128 | Battle messages (the `battle` text domain) |
| `summon_names` | 16 | Summon names |

## Invariants

- Each table has its exact entry count, one per ID; an entry is defined
  once.
- `battle_messages` uses the `battle` domain; the other tables the `kernel`
  domain.
- An entry has at most 255 encoded bytes; the game expands texts in
  256-byte buffers.
- All tables together decode to at most 27,648 bytes; the game loads the
  `kernel2.bin` text into a buffer of that size.

## Diagnostics

| Message | Cause |
| --- | --- |
| `this table needs N texts, one per native ID` | Wrong entry count |
| ``this table uses the `X` domain`` | Wrong domain header |
| ``text `X` is defined twice`` | Duplicate entry |
| `the text has N bytes; the game expands at most 256 bytes with its terminator` | Entry too long |
| `the kernel2.bin text needs N bytes; the game loads at most 27648` | Tables too long together |

## Rebuild

The PC game loads `kernel2.bin` and replaces the `KERNEL.BIN` text
sections with it at startup. The compiler writes the same tables to both,
so the stock compression and spelling of the `KERNEL.BIN` copies are not
kept (normalized).

## Sources

- `test2/src/asset/kernel/texts.rs`
