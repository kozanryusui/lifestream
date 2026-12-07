# World encounters: `world/encounters.toml`

The random battles of the world map: the encounter tables of each region
and terrain, the chocobo battles, and Yuffie's battles.

## Location

| Catalog path | Native file |
| --- | --- |
| `world/encounters.toml` | `wm/enc_w.bin` |

## Example

```toml
schema_version = 1

yuffie = [
    { level = 20, formation = 268 }, # Mystery Ninja
]

chocobo = [
    { formation = 56, rating = 7 }, # Chocobo, Mandragora x2
]

[[table]] # region 0, terrain slot 0
enabled = true
divisor = 32
normal = [
    { formation = 38, weight = 16 }, # Kalm Fang x3
    { formation = 0, weight = 0 },
]
back_attack = [
    { formation = 42, weight = 2 }, # Kalm Fang, Prowler x2
    { formation = 42, weight = 2 },
]
side_attack = [{ formation = 0, weight = 0 }]
pincer = [{ formation = 43, weight = 4 }]
chocobo = [{ formation = 0, weight = 0 }, ...]
```

## Structure

Eight `yuffie` records, 32 `chocobo` records, and 64 `[[table]]` records:
16 regions times 4 terrain slots, region after region.

## Selecting a table

The triangle under the party gives the region (its `area`, 0 to 15) and the
terrain type ([terrain](terrain.md)). A fixed list per region maps terrain
types to the four slots; an unlisted type uses slot 0:

| Region | Slot 0 | Slot 1 | Slot 2 | Slot 3 |
| --- | --- | --- | --- | --- |
| 0 | grass | wasteland | grass | beach |
| 1 | grass | grass | grass | beach |
| 2 | grass | wasteland | forest | beach |
| 3 | grass | mountain pass | grass | beach |
| 4 | grass | wasteland | desert | beach |
| 5 | grass | grass | jungle | beach |
| 6 | grass | wasteland | canyon | beach |
| 7 | grass | grass | forest | beach |
| 8 | grass | grass | forest | beach |
| 9 | grass | wasteland | Wutai bridge | beach |
| 10 | grass | wasteland | jungle | beach |
| 11 | grass | snow | wasteland | beach |
| 12 | grass | wasteland | jungle | beach |
| 13 | grass | grass | desert | riverside |
| 14 | grass | grass | desert | grass |
| 15 | grass | grass | forest | grass |

Hillside counts as grass and Gold Saucer desert as desert for this lookup.

When a battle starts, the game tries in order: a Yuffie battle, a chocobo
battle (on chocobo tracks), then the back attacks, the side attack, and the
pincer attack, each with its weight, and finally the normal slots. A normal
pick that repeats the previous random battle's formation is rolled once
more. A mastered Pre-Emptive materia halves the chance of back and pincer
attacks.

## Parameters

### `[[table]]`

| Key | Type and range | Effect |
| --- | --- | --- |
| `enabled` | Boolean | `false`: no random battles in this region and terrain. |
| `divisor` | 0 to 255 | How slowly the encounter meter fills: each step adds `(rate << 10) / divisor`, where `rate` is the party's encounter rate (doubled above 16; Enemy Lure raises it). A larger value gives fewer battles; 0 fills the meter at once. |
| `normal` | Six slots | Ordinary battles; each slot's `weight` is its chance out of 64. |
| `back_attack` | Two slots | Back attacks, each with `weight` out of 64. |
| `side_attack` | One slot | Side attack; needs at least two party members. |
| `pincer` | One slot | Pincer attack. |
| `chocobo` | Four slots | Battles on chocobo tracks (triangles with `chocobo`); the battle shows a chocobo that the party can catch. |

| Slot key | Range | Effect |
| --- | --- | --- |
| `formation` | 0 to 1023 | The [formation](../battle/formation.md) of the battle. |
| `weight` | 0 to 63 | Chance out of 64. |

### `yuffie`

Eight records `{ level, formation }`, in order of rising `level`. Once the
story allows Yuffie battles, a random battle on forest or jungle terrain
can become a Yuffie battle, with a chance that depends on the region
(regions 2, 5, 7, 8, 10, 12, and 15 only). The game then uses the first
record whose `level` (0 to 65535) is at least Cloud's level (the last
record if none), and fights `formation` (0 to 1022); on jungle terrain it
fights `formation + 1`. After the battle, the game goes to a field, whose
scripts continue the Yuffie scene.

### `chocobo`

32 records `{ formation, rating }` (each 0 to 65535). When a chocobo slot
picks `formation`, the game stores the record's `rating`; the world scripts
that run after the battle read it to decide which chocobo the party
catches. Formation 9999 marks unused records.

## Invariants

- Exactly 64 tables; slot counts as above.
- The normal weights of a table should add up to 64.
- Formations 1020 to 1023 cannot load.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the file needs 64 `[[table]]` records`` | Other table count |
| ``a record needs `X` `` | Missing slot key |
| `` `X` needs an inline table `` / `` `X` needs N inline tables `` | Wrong slot shape or count |
| ``unknown key `X` `` | Misspelled key |

## Rebuild

Identical.

## Unknowns

- How the world scripts turn `rating` into a chocobo.

## Sources

- `test2/src/asset/world_map/tables.rs`
