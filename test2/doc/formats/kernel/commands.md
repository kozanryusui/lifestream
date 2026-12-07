# Commands: `kernel/commands.toml`

The 32 battle command records: what the command menu opens, and the
targeting and cameras of the command. The command's behavior itself is in
the executable. Names and descriptions are in [kernel texts](texts.md).

## Location

| Catalog path | Native file |
| --- | --- |
| `kernel/commands.toml` | Section 0 of `lang-en/kernel/KERNEL.BIN` |

## Example

```toml
[[command]]
id = 1
name = "attack"
action = "target_reachable"
inherit_targeting = true
camera_single = 65535
camera_multiple = 65535
```

## Parameters

| Key | Range | Effect |
| --- | --- | --- |
| `id` | 0 to 31, its position | Command ID; materia and AI scripts use it. Commands 28 to 31 are empty. |
| `name` | Identifier | No effect in the game. |
| `action` | Action name | What happens when the player picks the command (see below). |
| `inherit_targeting` | Boolean | `true`: use the weapon's or attack's targeting. |
| `target_<bit>` | Boolean each, a key per [targeting](../battle/attacks.md#targeting) bit | Target rules of the command. Required when `inherit_targeting` is `false`, not allowed when it is `true`. |
| `camera_single`, `camera_multiple` | Camera ID, 65535 | Camera programs for one and several targets. 65535: use the weapon's or attack's cameras. |

| `action` | Number | Opens |
| --- | --- | --- |
| `target` | 0 | Target selection |
| `magic` | 1 | Magic list |
| `summon` | 2 | Summon list |
| `item` | 3 | Item list |
| `abilities` | 4 | Ability list (Enemy Skill) |
| `throw` | 5 | Inventory for Throw |
| `limit` | 6 | Limit list, Tifa's reels, or Cait Sith's slots |
| `target_reachable` | 7 | Target selection limited to reachable (short range) targets |
| `w_magic` | 8 | Two Magic selections (W-Magic) |
| `w_summon` | 9 | Two Summon selections (W-Summon) |
| `w_item` | 10 | Two Item selections (W-Item) |
| `coin` | 11 | Coin amount entry, or the Throw inventory |
| `none` | 255 | Nothing (empty command) |

Values 12 to 254 have no name and an unknown effect; they are integers.

## Invariants

- Exactly 32 records, `id` equal to the position.

## Diagnostics

As for the [inventory records](inventory.md#diagnostics), and:

| Message | Cause |
| --- | --- |
| `` `target_<bit>` needs `inherit_targeting = false` `` | A targeting key with `inherit_targeting = true` |

## Rebuild

Identical.

## Sources

- `test2/src/asset/kernel/inventory.rs`
