# Materia: `kernel/materia.toml`

The 96 materia records: what each materia gives, how it levels up, and how
it changes stats. Names and descriptions are in [kernel texts](texts.md).

## Location

| Catalog path | Native file |
| --- | --- |
| `kernel/materia.toml` | Section 8 of `lang-en/kernel/KERNEL.BIN` |

## Example

```toml
[[materia]]
id = 0
name = "mp_plus"
ap_thresholds = [100, 200, 300, 500]
stat_preset = 0
element = "hidden"
kind = "stat_plus"
parameters = ["mp", 10, 20, 30, 40, 50]
status_death = false
status_near_death = false
# ... a key for each status bit up to status_berserk
status_berserk = false
```

## Parameters

| Key | Range | Effect |
| --- | --- | --- |
| `id` | 0 to 95, its position | Materia ID; scripts and saves use it. Some materia behave by ID (see below). |
| `name` | Identifier | No effect in the game. |
| `ap_thresholds` | Four of 0 to 65535 | AP needed for levels 2, 3, 4, 5, in hundreds: 100 means 10,000 AP. 65535: no such level. Keep them rising. |
| `stat_preset` | 0 to 16, 255 | Stat changes while equipped (see below); 255 none. |
| `status_<status>` | Boolean each, a key per [status](../battle/attacks.md#status-bits) bit 0 to 23 (`status_death` to `status_berserk`) | `true`: a linked Added Effect uses the status. Equipping alone adds nothing. |
| `element` | [Element](../battle/attacks.md#element-bits) name, or `"none"` | Element that a linked Elemental uses. The menu names only `fire` to `holy`. Stock materia without an element use `"hidden"` or `"none"`. |
| `kind` | Kind name | What the materia does (see below). |
| `parameters` | Six values `p0` to `p5` | Settings of the kind (see below). `p0` is a name for the kinds that give it one; the others are bytes 0 to 255. |

### `stat_preset`

Changes to Strength, Vitality, Magic, Spirit, Dexterity, Luck (points) and
maximum HP, maximum MP (percent):

| Preset | Changes | Preset | Changes |
| --- | --- | --- | --- |
| 0 | None | 9 | Dex -2 |
| 1 | Str -2, Vit -1, Mag +2, Spr +1, HP -5%, MP +5% | 10 | Dex +2 |
| 2 | Str -4, Vit -2, Mag +4, Spr +2, HP -10%, MP +10% | 11 | Str -1, Mag +1, HP -2%, MP +2% |
| 3 | Dex +2, Lck -2 | 12 | Mag +1, HP -2%, MP +2% |
| 4 | Str -1, Vit -1, Mag +1, Spr +1 | 13 | Mag +1, Spr +1, HP -5%, MP +5% |
| 5 | Str +1, Vit +1, Mag -1, Spr -1 | 14 | Mag +2, Spr +2, HP -10%, MP +10% |
| 6 | Vit +1 | 15 | Mag +4, Spr +4, HP -10%, MP +15% |
| 7 | Lck +1 | 16 | Mag +8, Spr +8, HP -10%, MP +20% |
| 8 | Lck -1 | 17 to 20 | None |

Presets 21 and up are unknown.

### `kind` and `parameters`

| `kind` | Number | Materia | Parameters |
| --- | --- | --- | --- |
| `independent` | `0x00` | `p0 = "underwater"` (no time limit underwater), `p0 = "hp_mp_swap"` (HP<->MP) | Others unused |
| `master_command` | `0x08` | Master Command | Unused |
| `master_magic` | `0x0A` | Master Magic | Unused |
| `master_summon` | `0x0C` | Master Summon | Unused |
| `attack_command` | `0x12` | Command that replaces Attack (Slash-All, 2x-Cut) | `p0` to `p4`: command ID per level |
| `command` | `0x16` | Command (Steal, Sense, Throw, Morph, ...) | `p0` to `p4`: command ID per level; the latest learned applies |
| `magic` | `0x19` | Magic | `p0` to `p4`: spell (attack ID) learned at levels 1 to 5; 255 none |
| `stat_plus` | `0x20` | Stat plus | `p0` stat (`"mp"`, `"hp"`, `"dexterity"`, `"magic"`, `"luck"`), `p1` to `p5` percent per level. ID 13 is Counter Attack (`p1` to `p5`: chance per level); `p0 = "cover"` is Cover (chance per level) |
| `pre_emptive` | `0x21` | Pre-Emptive | `p0 = 3`, `p1` to `p5`: rate per level. ID 10 also suppresses back attacks when mastered |
| `support`, `support_alt` | `0x25`, `0x35` | Support (see below) | `p0` support name, `p1` to `p5` per level |
| `long_range` | `0x30` | Long Range (by ID 11) | Unused |
| `w_command` | `0x33` | `p0 = "w_magic"`, `"w_summon"`, or `"w_item"` | Others unused |
| `mega_all` | `0x34` | Mega All | Unused |
| `summon` | `0x3B` | Summon | `p0`: summon attack ID (`0x38` to `0x47`); uses per battle grow with the level |
| `exp_plus` | `0x40` | EXP Plus | `p0 = 10`, `p1` to `p5`: EXP factor in sixteenths (24 = ×1.5, 32 = ×2) |
| `reward_plus` | `0x41` | `p0 = "gil"` Gil Plus (factor in sixteenths), `p0 = "encounters"` Enemy Away (ID 7) or Enemy Lure (ID 8), `p0 = "chocobo_lure"` Chocobo Lure | `p1` to `p5`: amount per level |
| `enemy_skill` | `0x57` | Enemy Skill: the learned skills are the materia's AP bits | Unused |
| `none` | `0xFF` | Empty record | Unused |

Other kinds are integers, with unknown effect. A `p0` value without a name
is an integer.

Supports (`p0` of kinds `support` and `support_alt`):

| `p0` | Number | Support | `p1` to `p5` |
| --- | --- | --- | --- |
| `all` | `0x51` | All | Not used; uses grow with the level |
| `command_counter` | `0x54` | Command Counter | Chance percent per level |
| `magic_counter` | `0x55` | Magic Counter | Chance percent per level |
| `sneak_attack` | `0x56` | Sneak Attack | Chance percent per level |
| `final_attack` | `0x57` | Final Attack | Uses per level |
| `mp_turbo` | `0x58` | MP Turbo | Not used; 10% damage per level |
| `mp_absorb` | `0x59` | MP Absorb | Not used; 1/100 of the damage as MP |
| `hp_absorb` | `0x5A` | HP Absorb | Not used; 1/10 of the damage as HP |
| `added_cut` | `0x5C` | Added Cut | Not used |
| `steal_as_well` | `0x5D` | Steal As Well | Not used |
| `elemental` | `0x5E` | Elemental | Not used; on a weapon adds the partner's element, on armor halves, nullifies, or absorbs it by level |
| `added_effect` | `0x5F` | Added Effect | Not used; on a weapon adds the partner's statuses, on armor protects from them |
| `quadra_magic` | `0x63` | Quadra Magic | Not used; uses grow with the level |
| `none` | `0xFF` | None | Not used |

"Not used" bytes keep their stock values but do not change the game.

## Invariants

- Exactly 96 records, `id` equal to the position.
- Some effects depend on the materia ID, not on `kind` (Counter Attack,
  Long Range, Enemy Away, Enemy Lure, Pre-Emptive); moving those records to
  another ID loses the effect.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `parameters` needs 6 values `` | Wrong count |
| `` `parameters` needs bytes from 0 to 255 `` | A parameter other than a named `p0` is no byte |
| Other messages | As for the [inventory records](inventory.md#diagnostics) |

## Rebuild

Identical.

## Unknowns

- Kinds, supports, and stat presets not listed; elements 16 to 254.

## Sources

- `test2/src/asset/kernel/inventory.rs`
