# Battle Square handicaps: `battle/battle_square.txt`

The handicap reels of the Gold Saucer Battle Square. Between rounds the
player stops a reel; the handicap that lands applies to the party, and its
points add to the score.

## Location

| Catalog path | Native file |
| --- | --- |
| `battle/battle_square.txt` | Handicap table of `lang-en/battle/co.bin` |

## Example

```text
battle_square 1
0 0 4:poison 18:accessory 37:summon_materia 99:independent_materia 355:item_seal 1602:weapon 9425:magic_materia
0 1 5:half_speed 7:no_handicap 26:time_x30_damage 19:half_speed 204:half_hp 775:half_hp_mp 10000:all_materia
```

## Structure

`battle_square 1`, then 384 lines: 128 sets times 3 candidates, in order.

```text
<set> <candidate> <points>:<handicap> x7
```

When a Battle Square visit starts, the game picks set `play time in seconds
mod 128` and keeps it for the visit. Each round, the reel shows the three
candidates of that set for the round; the one that lands applies.

## Fields

| Field | Range | Effect |
| --- | --- | --- |
| `set` | 0 to 127 | Set number; must follow the line order. |
| `candidate` | 0 to 2 | Reel position; must follow the line order. |
| `points` | 0 to `0xFFFFFF` | Points added to the score when this choice lands. |
| `handicap` | Name, or icon 0 to 255 | Handicap of the choice, with its reel icon, colors, and result text. See below. |

Choice n of a line belongs to round n + 1. The handicap applies to the last
party member in the party order.

| Icon | Handicap | Effect |
| --- | --- | --- |
| 0 | `magic_materia` | Removes the equipped Magic materia |
| 1 | `summon_materia` | Removes the equipped Summon materia |
| 2 | `support_materia` | Removes the equipped Support materia |
| 3 | `independent_materia` | Removes the equipped Independent materia |
| 4 | `command_materia` | Removes the equipped Command materia |
| 5 | `all_materia` | Removes all equipped materia |
| 6 | `accessory` | Removes the accessory |
| 7 | `item_seal` | Disables Item and W-Item for the rest of the visit |
| 8 | `armor` | Halves armor defense for the rest of the visit |
| 9 | `weapon` | Halves weapon attack for the rest of the visit |
| 10 | `half_speed` | Halves Dexterity |
| 11 | `half_accuracy` | Halves weapon accuracy for the rest of the visit (no stock set uses it) |
| 12 | `mini` | Small status in the next round |
| 13 | `poison` | Poison status in the next round |
| 14 | `toad` | Frog status in the next round |
| 15 | `time_x30_damage` | HP loss of `play time in hours * 30` |
| 16 | `down_5_levels` | Level down by 5 |
| 17 | `down_10_levels` | Level down by 10 |
| 18 | `half_hp` | Halves maximum HP |
| 19 | `half_mp` | Halves maximum MP |
| 20 | `half_hp_mp` | Halves maximum HP and MP |
| 21 | `zero_mp` | Sets MP to 0 |
| 22 | `no_handicap` | No handicap |
| 23 | `hp_restored` | Restores half of maximum HP in the next round |

Icons without a name are written as numbers.

`item_seal`, `armor`, `weapon`, and `half_accuracy` stack when the same handicap lands again. Level and
HP that drop to 0 or below become 1. Statuses respect the character's
immunities.

## Invariants

- The table has exactly 384 lines in set and candidate order. Duplicate sets
  are allowed and stay; the clock can select any set.
- Each line has seven choices.
- Icons 24 to 127 apply no handicap and show the colors and text that follow
  the defined icons; icons 128 to 255 read memory before the tables.

## Diagnostics

| Message | Severity | Cause |
| --- | --- | --- |
| ``a line needs a set, a candidate, and 7 `<points>:<icon>` choices with a handicap name or an icon from 0 to 255`` | Error | Malformed line |
| `set S candidate C is out of order; the next line is set S' candidate C'` | Error | Lines out of order |
| `round R has N points; the limit is 16777215` | Error | Points too large |
| `round R uses icon I; the game reads icons from 128 as negative indexes before its tables` | Error | Icon 128 to 255 |
| `round R uses icon I, which applies no handicap and shows the label and colors after the defined icons` | Warning | Icon 24 to 127 |
| `the table has N lines instead of 384: 128 sets of 3 candidates` | Error | Wrong line count |

## Rebuild

`co.bin` also holds a TIM image that the PC game does not use; the compiler
writes it empty. The table rebuilds identical.

## Sources

- `test2/src/asset/battle_square.rs`
