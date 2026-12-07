# New game state: `kernel/initial_state.toml`

The state that a new game starts with: the characters, the party, money,
the timers, and the starting items and materia. Field scripts change much
of it before the player takes control.

## Location

| Catalog path | Native file |
| --- | --- |
| `kernel/initial_state.toml` | Section 3 of `lang-en/kernel/KERNEL.BIN` |

## Example

```toml
[[character]]
id = 0
name = "cloud"
character = "cloud"
level = 6
stats = [20, 16, 19, 17, 6, 14]
bonuses = [0, 0, 0, 0, 0, 0]
limit_level = 1
limit_gauge = 110
display_name = "Ex-SOLDIER"
equipment = [0, 0, 255] # Buster Sword, Bronze Bangle
front_row = true
level_gauge = 56
learned_limits = [[1, 1]]
kills = 0
limit_uses = [0, 0, 0]
hp = [314, 314]
mp = [54, 54]
hp_max = 65535
mp_max = 65535
exp = 610
weapon_materia = [52, 50, 4294967295, ...] # Lightning, Ice
armor_materia = [4294967295, ...]
exp_to_next = 35
status_death = false
status_near_death = false
status_sleep = false
status_poison = false
status_sadness = false
status_fury = false
status_confusion = false
status_silence = false
unknown_learned_limit_12 = false
unknown_learned_limit_13 = false
unknown_learned_limit_14 = false
unknown_learned_limit_15 = false

[state]
party = ["barret", "tifa", "cloud"]
gil = 240
play_time = 0xffffffff
countdown = 0xffffffff
play_fraction = 0xffffffff
countdown_fraction = 0xffffffff

[[inventory]]
slot = 0
item = 0 # Potion
quantity = 3
```

## `[[character]]`

Nine records for the save slots 0 to 8. Slots 6 and 7 hold Young Cloud
and Sephiroth at the start (`character` `"young_cloud"` and `"sephiroth"`).

| Key | Range | Effect |
| --- | --- | --- |
| `id` | 0 to 8, its position | Save slot of the record. |
| `name` | Identifier | No effect in the game. |
| `character` | Character name (`"cloud"`, `"barret"`, `"tifa"`, `"aerith"`, `"red_xiii"`, `"yuffie"`, `"cait_sith"`, `"vincent"`, `"cid"`, `"young_cloud"`, `"sephiroth"`), `"empty"`, or an integer 11 to 254 | Who the record is: model, Limits, and character rules. |
| `level` | 1 to 99 | Starting level. |
| `stats` | Six bytes | Base Strength, Vitality, Magic, Spirit, Dexterity, Luck. |
| `bonuses` | Six bytes | Permanent extra points of the same stats (from Sources). |
| `limit_level` | 1 to 4 | Selected Limit level. |
| `limit_gauge` | 0 to 255 | Starting Limit gauge; 255 is full. |
| `display_name` | Up to 12 bytes of field text | Name shown in the game. |
| `equipment` | Weapon 0 to 127, armor 0 to 31, accessory 0 to 31 or 255 | Starting equipment, by record number of each family (not inventory IDs). |
| `front_row` | Boolean | `true`: front row; `false`: back row. |
| `level_gauge` | 0 to 61 | Next-level bar in the menu until the next level-up recalculates it. |
| `learned_limits` | List of `[level, position]`, level 1 to 4, position 1 to 3 | Learned Limits, matching `limits` in [character growth](characters.md). `[1, 1]` is the first Limit of level 1. |
| `kills` | 0 to 65535 | Kill count for Limit unlocks and kill-based damage. |
| `limit_uses` | Three of 0 to 65535 | Uses of the first Limit of levels 1, 2, 3. |
| `hp`, `mp` | `[current, base]`, each 0 to 65535 | Current value and base maximum before equipment. HP 0 starts dead. |
| `hp_max`, `mp_max` | 0 to 65535 | Cached maxima until the game recalculates them. |
| `exp` | 0 to 999999999 | Experience points. |
| `exp_to_next` | 0 to 4294967295 | Cached EXP to the next level for the menu. |
| `status_death`, `status_near_death`, `status_sleep`, `status_poison`, `status_sadness`, `status_fury`, `status_confusion`, `status_silence` | Boolean each | Saved statuses. Battles keep only `sadness` and `fury`; HP 0 gives Death. |
| `unknown_learned_limit_12` to `unknown_learned_limit_15` | Boolean each | Bits 12 to 15 of the learned Limits; no known effect. |
| `weapon_materia`, `armor_materia` | Eight words each | Equipped materia per socket: bits 0 to 7 the materia ID, bits 8 to 31 its AP (Enemy Skill: learned skills). `0xFFFFFFFF`: empty. AP `0xFFFFFF` marks it mastered. |

## `[state]`

| Key | Range | Effect |
| --- | --- | --- |
| `party` | Three character names, `"empty"` for an empty slot | Starting party, in order. |
| `gil` | 0 to 4294967295 | Starting money. |
| `play_time` | Seconds | Play time. The stock `0xFFFFFFFF` becomes 0 at the first second. |
| `countdown` | Seconds | Countdown timer value; scripts start and stop the countdown. |
| `play_fraction`, `countdown_fraction` | Words | Fractions of the next second of each timer. |

## Inventory and materia

| Table | Keys | Effect |
| --- | --- | --- |
| `[[inventory]]` | `slot` (0 to 319), `item` (0 to 511; inventory IDs 0 to 319), `quantity` (0 to 127; the game's normal range is 1 to 99) | Starting items, by inventory position. Missing slots are empty. IDs from 320 on have no known effect. |
| `[[materia]]` | `slot` (0 to 199), `materia` (0 to 255; materia IDs 0 to 95), `ap` (0 to `0xFFFFFF`) | Starting unequipped materia. For Enemy Skill (ID 44), `ap` holds the learned skills. |
| `[[stolen_materia]]` | `slot` (0 to 47), `materia`, `ap` | Materia that Yuffie holds from her theft, which the game gives back later. |

Inventory IDs: items 0 to 127, weapons 128 to 255, armor 256 to 287,
accessories 288 to 319.

## Invariants

- Exactly nine `[[character]]` records.
- Consistent values: `hp[0]` at most the maximum, `exp` at least the EXP of
  the level, Limits learned that `limits` assigns.

## Diagnostics

| Message | Cause |
| --- | --- |
| `the name needs at most 12 bytes of field text` | `display_name` too long |
| ``"`learned_limits` needs `[level, position]` pairs, level 1 to 4 and position 1 to 3"`` | Bad Limit pair |
| ``"`party` needs three character names"`` | Wrong party length |
| Other messages | As for the [inventory records](inventory.md#diagnostics) |

## Rebuild

The compiler writes the unused word of each character as 0 and the stock
row bits. Records rebuild identical.

## Sources

- `test2/src/asset/kernel/records.rs`
