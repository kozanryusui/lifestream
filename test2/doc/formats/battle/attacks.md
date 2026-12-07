# Attacks: `battle/attacks.toml`

The attack records of the game: spells, summons, enemy skills, and enemy
attacks. Each record sets how an action hits, how much it does, which
statuses and elements it carries, and how it looks and sounds. Items and
weapons use the same fields ([inventory records](../kernel/inventory.md)).

## Location

| Catalog path | Native files |
| --- | --- |
| `battle/attacks.toml` | Section 1 of `lang-en/kernel/KERNEL.BIN` (attacks 0 to 127) and the attack records of the scene collections in `lang-en/battle/scene.bin` |

A scene collection loads the attacks of its [attack slots](collection.md).
Attacks 0 to 127 are the kernel's magic (0 to 55), summons (56 to 71), and
enemy skills (72 to 95), shared by all battles. Character Limits are not
in this file; the executable holds them.

## Example

```toml
[[attack]]
id = 0
name = "cure"
scene_name = "Cure"
accuracy = 255
impact_effect = 255
hurt_action = 0
mp_cost = 5
impact_sound = 0xffff
camera_single = 0x0000 # battle/cameras camera 0
camera_multiple = 0x0028 # battle/cameras camera 40
effect = 0
calculation = { category = "magic", formula = "healing" }
power = 5
condition = "hp"
status_operation = { operation = "none" }
additional_effect = "none"
additional_argument = 255

[attack.targeting]
cursor = true
start_on_enemies = false
start_on_group = true
toggle_group = true
fixed_side = false
short_range = false
all_rows = false
random = false

[attack.statuses]
death = true
near_death = true
# ... a key for each status bit
imprisoned = true

[attack.elements]
fire = false
# ... a key for each element bit
restorative = true
# ...
hidden = false

[attack.flags]
mp = false
unknown_1 = false
# ... a key for each action flag
reflectable = true
# ...
unknown_15 = false
```

The four bit fields are sub-tables after the other keys of the record. Each
sub-table needs a key for every bit.

## Parameters

| Key | Range | Effect |
| --- | --- | --- |
| `id` | 0 to 65534 | Attack ID. Enemy actions, AI scripts, and collections refer to it. |
| `name` | Identifier | Name of the record in the catalog. No effect in the game. |
| `scene_name` | Battle text | Name shown at the top of the screen when the attack is used, for attacks of scene collections. Kernel attacks take their names from `kernel/texts/`. |
| `accuracy` | 0 to 255 | Hit chance base (see [hit chance](#hit-chance)). 255 skips the magic hit roll. For category `level_divisor`, the divisor of the target level. |
| `impact_effect` | 0 to 71, 255 | Small hit flash on the target. 255 keeps the default. It does not select the main effect. |
| `hurt_action` | 0 to 255 | Recoil animation of a party member that the attack hits (see [hurt actions](#hurt-actions)). Enemies use their own reaction. |
| `mp_cost` | 0 to 65535 | MP that the attacker spends before the action. Without enough MP the action does not happen. The player's spell list shows 8 bits of it. |
| `impact_sound` | Sound ID, `0xFFFF` | Sound on impact; `0xFFFF` is silent. |
| `camera_single`, `camera_multiple` | Camera ID, `0xFFFF` | Camera program for one target and for several targets ([battle cameras](../../languages/CAMERA.md)). Enemy action cameras replace both. `0xFFFF` keeps the current camera. |
| `effect` | 0 to 255 | Main animation of the action. The same number means different effects for magic, summons, items, Limits, and enemy attacks. 255: none. |
| `calculation` | `{ category, formula }` | Hit roll and damage formula (see [calculation](#calculation)). |
| `power` | 0 to 255 | Strength of the formula. 0 gives no number and skips the formula's additional effects; statuses can still apply. |
| `condition` | `"hp"`, `"mp"`, `"statuses"`, `"none"` | What the target window shows while the player picks a target. It is no condition on use. |
| `status_operation` | `{ operation, chance }` | Add, remove, or toggle `statuses`, with a chance (see [status operation](#status-operation)). |
| `additional_effect` | Name | Extra behavior (see [additional effects](#additional-effects)); `"none"` for none. |
| `additional_argument` | 0 to 255 | Argument of the additional effect. |
| `[attack.targeting]` | A key per [targeting](#targeting) bit | Who the action can target and how the cursor works. All `false` targets the attacker. |
| `[attack.statuses]` | A key per [status](#status-bits) bit | Statuses that `status_operation` changes. |
| `[attack.elements]` | A key per [element](#element-bits) bit | Elements of the action. All `false` and all `true` both mean none for attacks and items. |
| `[attack.flags]` | A key per [action flag](#action-flags) | The action modifiers that the attack enables. All `false` enables none. |

### Targeting

| Key | Bit | Effect when `true` |
| --- | --- | --- |
| `cursor` | `0x01` | The player moves the cursor. With `toggle_group`, the player can switch between one target and a group. |
| `start_on_enemies` | `0x02` | The cursor starts on the enemies (otherwise on the party). |
| `start_on_group` | `0x04` | The cursor starts on a whole group. |
| `toggle_group` | `0x08` | The player can switch between one target and the group (with All materia or the right count of uses). |
| `fixed_side` | `0x10` | The cursor stays on the starting side. Short-range limits do not apply. |
| `short_range` | `0x20` | Cannot reach enemies covered by a nearer row; physical damage is halved when the attacker or target is in the back row. |
| `all_rows` | `0x40` | Targets every living targetable actor on both sides. |
| `random` | `0x80` | Repeated hits pick random targets within the group, without the group damage penalty. |

### Calculation

`category` sets the hit roll and `formula` the amount. Categories
`physical_extended` and `magic_extended` use the extended formulas, and
`weapon` the weapon modifiers, so `formula` names depend on the category.
A value without a name is written as its number (category 0 to 15, formula
0 to 15). "Stat lane"
says which attack and defense stats count: physical, or the lane that the
`physical` action flag selects (`true`: physical, else magical).

| `category` | Number | Hit roll | Stat lane |
| --- | --- | --- | --- |
| `unblockable_physical` | 0 | None (always hits) | Physical |
| `physical` | 1 | Physical hit and critical | Physical |
| `magic` | 2 | Magic hit | `physical` flag |
| `unblockable_physical_3` | 3 | None | Physical |
| `unblockable`, `unblockable_5` | 4, 5 | None | `physical` flag |
| `physical_extended` | 6 | Physical hit and critical; extended formulas | Physical |
| `magic_extended` | 7 | Magic hit; extended formulas | `physical` flag |
| `level_divisor` | 8 | Hits only when the target's level divides by `accuracy` | `physical` flag |
| `manipulate` | 9 | Manipulate attempt | `physical` flag |
| `weapon` | `0xA` | Physical hit and critical; physical formula with a weapon modifier | Physical |
| `physical_no_critical` | `0xB` | Physical hit without a rolled critical | Physical |
| (numbers) | `0xC` to `0xF` | None; no known valid use | `physical` flag |

With `L` the attacker's level, `A` the attack (or magic) stat, `D` the
target's defense (0 with the `ignore_defense` flag; enemy defense counts
double), and `P` the power:

| `formula` | Number | Amount |
| --- | --- | --- |
| `none` | 0 | None |
| `physical` | 1 | Physical: `(L*A/32 * (L+A)/32 + A) * (512-D) * P / 8192`; 16 is the weapon power |
| `magical` | 2 | Magical: `6 * (A+L) * (512-D) * P / 8192` |
| `current_percent` | 3 | `P/32` of the target's current HP (or MP) |
| `max_percent` | 4 | `P/32` of the target's maximum HP (or MP) |
| `healing` | 5 | Healing: `6 * (A+L) + 22 * P` |
| `fixed` | 6 | `20 * P` |
| `defense_fixed` | 7 | `P * (512-D) / 32` |
| `death` | 8 | Death, or full healing when the target absorbs the element |
| `throw` | 9 | Throw: physical with `A = 2 * (thrown weapon power + Strength)` |
| `split` | 10 | Power split among the targets, rounded up (Coin) |

Extended formulas (categories `physical_extended`, `magic_extended`):

| `formula` | Number | Amount |
| --- | --- | --- |
| `attacker_hp` | 0 | The attacker's current HP |
| `attacker_hp_missing` | 1 | The attacker's maximum HP minus current HP |
| `dice` | 8 | Dice: `clamp(L/10, 2, 6)` dice; `100 * sum * largest count of equal faces` |
| `escapes` | 9 | The number of escapes saved in the game |
| `target_hp_minus_one` | 10 | The target's current HP minus 1 |
| `play_time` | 11 | `100 * hours + minutes` of play time |
| `kills` | 12 | The party target's kills times 10 |
| `materia_count` | 13 | The party target's equipped materia count times 1111 |

Weapon modifiers (category `weapon`, physical formula): `status_count`,
`low_hp`, `dead_allies`, `enemy_level`, `hp_power`, `mp_power`,
`materia_ap_power`, `kills_power`, `limit_power` (0 to 8), the effects of
the [additional effects](#additional-effects) of the same names.

Unnamed formula numbers have no formula; their outcome is unknown.

Formulas from `0x08` on need a nonzero power but do not scale with it.
Damage then applies criticals, Berserk, rows, Defend, back attacks, Frog,
Sadness, groups (2/3), Barrier or Magic Barrier, Small, and a random
variance of 3841 to 4096 out of 4096, and stops at 9999 HP or 999 MP.

### Hit chance

- Physical: `accuracy + Dexterity / 4 + attacker evade - target evade`
  (Fury lowers it by 30%), at least 1; hits when a roll of 1 to 100 is
  below it. Luck and back attacks can override the roll.
- Magic: misses against magic evade, or when
  `accuracy + L - target level / 2` is at most a roll of 1 to 100.

### Status operation

| `operation` | Effect |
| --- | --- |
| `add` | Adds `statuses` |
| `remove` | Removes `statuses` |
| `toggle` | Toggles `statuses` |
| `none` | No status change; `chance` defaults to 63 |

`chance` (`q`, 0 to 63) sets the chance: `4 * q` against a roll of 1 to 100
(after bonuses and group penalties); `q = 63` always succeeds. Immunities
still apply.

### Status bits

The same names serve enemy immunities (`immune_<status>`), accessory
protections (`protect_<status>`), and the item and materia statuses
(`status_<status>`). Weapon and armor `status` hold one name (or `"none"`).

| Bit | Name | Status | Bit | Name | Status |
| --- | --- | --- | --- | --- | --- |
| 0 | `death` | Death | 16 | `barrier` | Barrier: halves physical damage |
| 1 | `near_death` | Near death (no known effect when set by data) | 17 | `magic_barrier` | Magic Barrier: halves magical damage |
| 2 | `sleep` | Sleep | 18 | `reflect` | Reflect |
| 3 | `poison` | Poison: loses maximum HP / 32 over time | 19 | `dual` | Dual (no known effect) |
| 4 | `sadness` | Sadness: takes 30% less damage; slower Limit | 20 | `shield` | Shield |
| 5 | `fury` | Fury: lower accuracy; faster Limit | 21 | `death_sentence` | Death Sentence |
| 6 | `confusion` | Confusion | 22 | `manipulate` | Manipulate |
| 7 | `silence` | Silence: no magic, summons, enemy skills | 23 | `berserk` | Berserk: automatic attacks, 3/2 damage |
| 8 | `haste` | Haste: double speed | 24 | `peerless` | Peerless: no damage |
| 9 | `slow` | Slow: half speed | 25 | `paralysis` | Paralysis |
| 10 | `stop` | Stop | 26 | `darkness` | Darkness: halves physical accuracy |
| 11 | `frog` | Frog: 1/4 physical damage, few commands | 27 | `dual_drain` | Dual Drain: loses HP over time |
| 12 | `small` | Small: minimal physical damage | 28 | `death_force` | Death Force: protects from death |
| 13 | `numb` | Slow-numb: turns into Petrify | 29 | `resist` | Resist: protects from statuses |
| 14 | `petrify` | Petrify | 30 | `lucky_girl` | Lucky Girl: every hit is critical |
| 15 | `regen` | Regen | 31 | `imprisoned` | Imprisoned (see below) |

With `imprisoned` set, only Imprisoned applies, with the mode in bits 0
and 1 (`death`, `near_death`): with neither set it holds the target,
`death` holds it and drains HP, `near_death` keeps its actions and timers,
and both hold it in the captive pose. So every status set with an active status operation means
the captive pose, not every status.

### Element bits

| Bit | Name | Bit | Name |
| --- | --- | --- | --- |
| 0 | `fire` | 8 | `holy` |
| 1 | `ice` | 9 | `restorative`: the action heals |
| 2 | `lightning` | 10 | `cut` |
| 3 | `earth` | 11 | `hit` |
| 4 | `poison` | 12 | `punch` |
| 5 | `gravity` | 13 | `shoot` |
| 6 | `water` | 14 | `shout` |
| 7 | `wind` | 15 | `hidden` |

### Action flags

A `true` key enables the modifier (natively, the bit is clear):

| Key | Bit | Effect when `true` |
| --- | --- | --- |
| `mp` | 0 | Affects MP instead of HP |
| `physical` | 2 | Physical stat lane (otherwise magical); Darkness applies |
| `drain` | 4 | The attacker gains what the target loses |
| `drain_hp_mp` | 5 | With drain: drains HP and MP |
| `ignore_affinity` | 7 | Ignores elemental responses and status immunities |
| `dead_only` | 8 | Only dead targets (revival) |
| `reflectable` | 9 | Reflect can bounce the action |
| `ignore_defense` | 10 | Ignores defense |
| `keep_dead_target` | 11 | Keeps a dead target instead of retargeting |
| `critical` | 13 | Always critical |
| `unknown_1`, `unknown_3`, `unknown_6`, `unknown_12`, `unknown_14`, `unknown_15` | 1, 3, 6, 12, 14, 15 | Unknown |

### Additional effects

`arg` is `additional_argument`.

| Name | ID | Effect |
| --- | --- | --- |
| `hit_count` | `0x00` | Hits `arg` times; non-summons pick a target per hit |
| `odin` | `0x01` | Odin: instant defeat, Gunge Lance if nobody falls |
| `fat_chocobo` | `0x02` | Choco/Mog becomes Fat Chocobo with chance `arg`/256 |
| `transform` | `0x03` | Vincent turns into Galian Beast, Death Gigas, Hellmasker, or Chaos (`arg` 0 to 3) |
| `back_damage_by_facing` | `0x04` | No critical; back-attack damage when the target's facing equals `arg` (0 or 1) |
| `escape` | `0x05` | Escape, if the formation allows it |
| `steal_gil` | `0x06` | Steals up to level × 20 gil from a party member |
| `steal_item` | `0x07` | Steals an item from the party |
| `toy_box` | `0x08` | Toy Box: one of seven visuals with power `(variant + 4) * 8` |
| `same_level` | `0x09` | Damage × 8 when attacker and target levels match |
| `status_count` | `0x0A` | Damage × (1 + a count of certain statuses; Near death counts at HP of 1/4 or less) |
| `low_hp` | `0x0B` | Damage × 2 at low HP; × 4 more with Death Sentence |
| `dead_allies` | `0x0C` | Damage × (1 + dead party members) |
| `enemy_level` | `0x0D` | Power = average level of the selected enemies |
| `revive_party` | `0x0E` | Revives the dead party members at full HP |
| `slots` | `0x0F` | Cait Sith's Slots result |
| `combine_party` | `0x10` | Combines the party into the attacker |
| `remove_party` | `0x11` | Removes party targets from battle (as with eating) |
| `remove_escaped` | `0x12` | Removes targets without rewards; counts as escaped |
| `tifa_reels` | `0x13` | Tifa's reels add Limit strikes |
| `fill_limits` | `0x14` | Fills the other party members' Limit gauges |
| `attack_defense_percent` | `0x15` | Target attack and defense change by `arg - 100` percent |
| `evade_percent` | `0x16` | Attacker evasion changes by `arg - 100` percent |
| `attack_percent` | `0x17` | Attacker attack changes by `arg - 100` percent |
| `follow_up_survivors` | `0x18` | Continues with attack `arg` against surviving targets |
| `swap_row` | `0x19` | Swaps a party member's row (layouts `normal`, `preemptive`, `back_attack`) |
| `follow_up_others` | `0x1A` | Continues with attack `arg` against the other actors of the side |
| `remove_enemy_escaped` | `0x1B` | Removes an enemy as escaped |
| `defense_percent` | `0x1C` | Target defenses change by `arg - 100` percent |
| `target_dead` | `0x1D` | Can target dead or captured actors |
| `hp_power` | `0x1E` | Power grows with the attacker's HP |
| `mp_power` | `0x1F` | Power grows with the attacker's MP |
| `materia_ap_power` | `0x20` | Power grows with the AP of the weapon's materia |
| `kills_power` | `0x21` | Power grows with the kill count |
| `limit_power` | `0x22` | Power grows with the Limit gauge and level |
| `remove_enemy` | `0x23` | Removes enemies without rewards |

`"none"` (`0xFF`) is no additional effect. IDs `0x24` to `0xFE` have no
name and no known effect; they are integers.

### Hurt actions

| Value | Party recoil |
| --- | --- |
| 0 to 4 | Five different recoil animations |
| 5 to 7 | The default recoil |
| 8 to 255 | Unknown |

## Invariants

- Each `id` appears once; the kernel needs attacks 0 to 127.
- Every attack that a collection, enemy, or AI script uses exists.

## Diagnostics

| Message | Cause |
| --- | --- |
| `attack N has two records` | Duplicate ID |
| A range error | A value outside its byte or word |
| `` `<key>` needs a `[<key>]` table `` | A bit field sub-table is missing |
| A [named value or bit field](../README.md#conventions) error | An unknown name in a named key, or a missing or misspelled bit key |

## Rebuild

The compiler writes the unused byte after `hurt_action` as `0xFF`. Records
rebuild identical.

## Sources

- `test2/src/asset/battle/attack.rs`
