# Character growth: `kernel/characters.toml`

How the nine main characters grow: their stat curves, Limit Breaks, Limit
unlock rules, and the shared growth tables.

## Location

| Catalog path | Native file |
| --- | --- |
| `kernel/characters.toml` | Section 2 of `lang-en/kernel/KERNEL.BIN` (without the party AI, which is in `battle/party-ai/`) |

## Example

```toml
[[character]]
id = 0
name = "cloud"
curves = [1, 6, 3, 4, 26, 34, 37, 46, 55]
join_level = 0
limits = [128, 129, 255, 130, 131, 255, 132, 133, 255, 134, 255, 255]
kill_thresholds = [120, 320]
use_thresholds = [8, 65535, 7, 65535, 6, 65535]
gauge_divisors = [140, 324, 435, 506]

[tables]
stat_bonuses = [0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3]
hp_bonuses = [40, 50, 50, 60, 70, 80, 90, 100, 110, 120, 130, 150]
mp_bonuses = [20, 30, 30, 50, 70, 80, 90, 100, 110, 120, 140, 160]
curves = [[130, 12, 160, 9, ...], ...]
random_table = [...]
magic_order = [0, 1, 2, 8, ...]
```

## `[[character]]`

Nine records for characters 0 to 8 (Cloud, Barret, Tifa, Aerith, Red XIII,
Yuffie, Cait Sith, Vincent, Cid).

| Key | Range | Effect |
| --- | --- | --- |
| `curves` | Nine curve indexes 0 to 63 | Growth curve of Strength, Vitality, Magic, Spirit, Dexterity, Luck, HP, MP, and EXP, in that order, from `[tables].curves`. |
| `join_level` | -128 to 127 | Level when the character joins: an odd value uses the fixed join level; an even value adds `value / 2` to the average level of the other characters. |
| `limits` | Twelve Limit IDs, 255 none | The Limit Breaks of levels 1 to 4, three positions each. IDs `0x80` to `0xB7` select the executable's Limit records; their names are skill names `0x80` on in `kernel/texts/skill_names.fftext`. |
| `kill_thresholds` | Two of 0 to 65535 | Kills that unlock the first Limit of levels 2 and 3; 65535 never. |
| `use_thresholds` | Six of 0 to 65535 | Uses of a level's first Limit that unlock its second and third Limit, for levels 1, 2, 3; 65535 never. |
| `gauge_divisors` | Four of 1 to 4294967295 | How slowly the Limit gauge fills at Limit levels 1 to 4: an enemy hit adds `damage * 300 / max HP * scale / divisor` (scale 256; 512 with Fury, 128 with Sadness). 0 is not allowed. |

## `[tables]`

| Key | Content | Effect |
| --- | --- | --- |
| `stat_bonuses` | 12 bytes | Stat points that a level up can add, by random bucket. |
| `hp_bonuses` | 12 percents | Scale of the HP gain of a level up, by bucket. |
| `mp_bonuses` | 12 percents | Scale of the MP gain of a level up, by bucket. |
| `curves` | 64 curves of 16 bytes | Eight `(a, b)` pairs, one per level range (1 to 10, 11 to 20, ..., 51 to 60, 61 to 80, 81 to 99); `b` is a signed byte (stored 0 to 255). See below. |
| `random_table` | 256 bytes | The game's random numbers: battle rolls and growth buckets read this table in order. A different order changes the random sequence; repeated values bias it. |
| `magic_order` | 54 bytes | Position of each spell in the Magic menu: bits 5 to 7 the group, bits 0 to 4 the place (0 to 23) in it. It does not change which spells exist. |

For a level `L` before the level up, with the pair `(a, b)` of `L`'s range:

| Curve | Target |
| --- | --- |
| Stats | `a * (L + 1) / 100 + b`. The gain comes from bucket `clamp(target - current + 1 + random(0..7), 0, 11)` of `stat_bonuses`. Stats stop at 100 from growth. |
| HP | `a * L + 40 * b`; the gain is the difference to the next level, scaled by the bucket's `hp_bonuses` percent; HP stops at 9999. |
| MP | `a * L / 10 + 2 * b`, with `mp_bonuses`; MP stops at 999. |
| EXP | EXP needed for the next level: the sum of `a * k * k / 10` for `k` = 1 to `L` (`b` unused). |

## Invariants

- Exactly nine `[[character]]` records with `id` 0 to 8.
- `gauge_divisors` are not 0.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the file needs nine `[[character]]` records`` | Wrong count |
| Other messages | As for the [inventory records](inventory.md#diagnostics) |

## Rebuild

Identical.

## Sources

- `test2/src/asset/kernel.rs`
