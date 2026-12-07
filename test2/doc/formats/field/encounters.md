# Field encounters: `encounters.toml`

The random battles of a field: how often they start and which formations
appear. A field has two tables; scripts choose one with `battle.table` and
switch random battles off and on with `battle.encounters`.

## Location

| Catalog path | Native file |
| --- | --- |
| `fields/<field>/encounters.toml` | Section 6 of the field file in `field/flevel.lgp` |

## Example

```toml
schema_version = 1

[[table]]
enabled = true
rate = 32
normal = [
    { formation = 788, probability = 18 }, # Rilfsak x3
    { formation = 789, probability = 17 }, # Epiolnis x2
    { formation = 790, probability = 15 }, # Diablo
    { formation = 0, probability = 0 },
    { formation = 0, probability = 0 },
    { formation = 791, probability = 14 }, # Rilfsak, Epiolnis
]
back_attack = [
    { formation = 792, probability = 2 }, # Diablo x2
    { formation = 0, probability = 0 },
]
side_attack = { formation = 0, probability = 0 }
pincer_attack = { formation = 0, probability = 0 }
```

## Structure

Exactly two `[[table]]` records: table 0, then table 1. A slot is an inline
table `{ formation = n, probability = n }`.

## Parameters

| Key | Type and range | Effect |
| --- | --- | --- |
| `table[].enabled` | Boolean | `false`: no random battles while this table is active. |
| `table[].rate` | 0 to 255 | How slowly the danger counter fills. The danger grows by `step speed / rate` on every eighth frame that the player moves; a battle becomes more likely as it grows. A larger value gives fewer battles; running fills the counter four times faster than walking. |
| `table[].normal` | Six slots | Ordinary battles. Slots 1 to 5 each start with `probability` out of 64; slot 6 takes the remaining chance, so its own `probability` has no effect. |
| `table[].back_attack` | Two slots | Back attacks: the party starts with its back to the enemies. Each has `probability` out of 64. A party member with mastered Pre-Emptive materia halves the chance. |
| `table[].side_attack` | One slot | Side attack: the party surrounds the enemies. Chance `probability` out of 64. |
| `table[].pincer_attack` | One slot | Pincer attack: the enemies surround the party. Chance `probability` out of 64. Mastered Pre-Emptive halves the chance. |

| Slot key | Type and range | Effect |
| --- | --- | --- |
| `formation` | 0 to 1023 | The [formation](../battle/formation.md) that the battle uses. |
| `probability` | 0 to 63 | Chance of the slot, out of 64. 0 disables the slot. |

### Battle selection

When a battle starts, the special slots are tried first, in order (back
attack 1, back attack 2, side attack, pincer attack), each with its chance.
When none hits, a normal slot is chosen. When the chosen formation is the
same as the previous random battle's, the choice is rolled once more.

The formation's own layout decides the battle setup; a formation placed in
a back attack slot gets its back attack layout from the formation, not from
the slot. Pre-Emptive materia can turn a normal battle into a preemptive
one when the formation allows it.

## Invariants

- The file has two tables.
- Formations 1020 to 1023 belong to scene collection 255, which the game
  cannot load. The compiler rejects them in any slot.
- The chances of normal slots 1 to 5 together should stay at or below 64.
- Keep each chance below 32. The game reads chances as signed 6-bit values,
  so a chance of 32 to 63 counts as `chance - 64`. Nine stock tables have a
  first chance of 34 followed by 30: their first formation always wins, and
  the second never appears.
- Do not combine `enabled = true` with `rate = 0`: the game divides by
  `rate`.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``` `encounters.toml` needs two `[[table]]` records ``` | Another table count |
| `` `<key>` needs N slots `` | Wrong slot count in `normal` or `back_attack` |
| `` `<key>` needs slots `{ formation = n, probability = n }` `` | A slot of another shape |
| `formation N is in collection 255, which the game cannot load; formations end at 1019` | A formation of 1020 to 1023 (checked when the field compiles) |

## Rebuild

Identical.

## Sources

- `test2/src/asset/field/encounters.rs`
