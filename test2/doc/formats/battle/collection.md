# Scene collection: `battle/collections/collection<N>.toml`

A scene collection is the unit that a battle loads: three enemy records,
four formations, the attack records that its enemies use, and their AI.
Formation `M` belongs to collection `M / 4`, so formations `4N` to `4N + 3`
use this file.

## Location

| Catalog path | Native file |
| --- | --- |
| `battle/collections/collection<N>.toml` | Enemy IDs and the 32 attack slots of collection `N` in `lang-en/battle/scene.bin` |

The enemy records are in [`battle/enemies/<enemy>/enemy.toml`](enemy.md),
the formations in [`battle/formations/`](formation.md), and the attack
records in [`battle/attacks.toml`](attacks.md).

## Example

```toml
enemies = ["mu", "enemy78", "levrikon"]

[[attack]]
slot = 0
id = 259 # Í3

[[attack]]
slot = 1
id = 260 # Í4
```

## Parameters

| Key | Type and range | Effect |
| --- | --- | --- |
| `enemies` | Up to three enemy folder names | The enemy records that the collection loads, in slot order. A formation of this collection can only place these enemies. The same enemy can appear in several collections; the AI and record are then compiled into each. |
| `attack[].slot` | 0 to 31 | Slot of the collection's attack table. |
| `attack[].id` | 0 to 65534 | Attack that the battle loads: its record and its name in `battle/attacks.toml`. Enemy actions with IDs from `0x100` (256) on use these records; an enemy action whose attack is not in a slot finds no record. IDs below `0x100` resolve to the kernel's magic, summon, enemy skill, and Limit records instead. |

Slots without a record are empty.

## Invariants

- Each `enemies` name has a folder in `battle/enemies/`.
- Each attack ID has a record in `battle/attacks.toml`.
- Enemy actions and AI `action.queue` calls with attack IDs from 256 on
  should use attacks of the collection.
- A slot appears at most once.
- Collection 255 (formations 1020 to 1023) cannot be loaded by the game.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``enemy `X` has no folder ...`` | An `enemies` name without a folder |
| ``attack slot S uses attack I, which `battle/attacks.toml` does not have`` | Unknown attack ID |

## Rebuild

Identical. The scene's enemy and attack names are written from the enemy
and attack records.

## Sources

- `test2/src/asset/battle.rs`, `test2/src/lang/battle_ai/project.rs`
