# Sprite table: `<name>.s.sprites`

A sprite table holds the flat images of a battle effect: sparks, smoke,
flashes. Each group is a set of sprites that an effect draws together;
effects select a group by its index.

## Location

| Catalog path | Native file |
| --- | --- |
| `effects/**/<name>.s.sprites` | `.s` member of `battle/magic.lgp` |

The table draws from the textures of its effect folder.

## Example

```text
sprites 1
group
s -32 -32 192 192 46 0x7848 64 63 64 63 unknown_8 separate_uv_size
group
s -32 -32 0 0 46 0x7848 64 64 64 64 unknown_8
```

## Records

| Record | Range | Effect |
| --- | --- | --- |
| `version 0xnn` | `0x10` or `0x20` (default `0x20`) | Table version. Both read the same. |
| `header_word n` | 0 to 65535 (default 0) | No effect. |
| `group [word]` | Word 0 to 65535 (default 0) | Starts a group. The word has no effect. |
| `s x y u v page palette width uv_width height uv_height [flag...]` | See below | A sprite of the current group. |

| Sprite field | Range | Effect |
| --- | --- | --- |
| `x`, `y` | -32768 to 32767 | Position of the sprite's top left corner relative to the effect's anchor, in steps of 8 effect units; positive Y is down. |
| `u`, `v` | -32768 to 32767 | Top left corner of the image in the texture, in pixels. |
| `page` | -32768 to 32767 | Texture page key: which texture of the effect the sprite uses. Stock keys are 44 to 174. |
| `palette` | -32768 to 32767 | Packed palette position. The palette row is `(palette >> 6) - palette origin row of the texture`, at least 0. |
| `width`, `height` | 0 to 255 | Size of the sprite in steps of 8 effect units; the texture area is `width - 1` by `height - 1` pixels. |
| `uv_width`, `uv_height` | 0 to 255 | Texture area size used with flag `separate_uv_size`. |
| `flag...` | Flag names, in any order | The set flag bits (see below). A flag that is not listed is clear. |

| Flag | Bit | Effect when listed |
| --- | --- | --- |
| `mirror_x` | 0 | Mirrors the image horizontally. |
| `mirror_y` | 1 | Mirrors the image vertically. |
| `unknown_2` to `unknown_8` | 2 to 8 | Unknown. They occur in stock data. |
| `separate_uv_size` | 9 | Uses `uv_width` and `uv_height` for the texture area (Ramuh's effects). |
| `unknown_10` to `unknown_31` | 10 to 31 | Unknown. Stock data does not use them. |

## Invariants

- At most four different `page` keys per table; the game reports an error
  on a fifth.
- The first line is `sprites 1`; `s` lines belong to the preceding `group`.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `...` is not a valid sprite record `` | Unknown record, wrong field count, a value out of range, or an unknown flag name |

## Rebuild

Identical. The counts derive from the records.

## Unknowns

- The effect of flags `unknown_2` to `unknown_8`.

## Sources

- `test2/src/asset/battle_effect/sprites.rs`
