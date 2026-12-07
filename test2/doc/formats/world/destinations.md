# World exits: `world/destinations.toml`

Where the party appears in a field when it enters a town or place from the
world map. World scripts name a destination pair and an entrance
(`field.enter(destination=D, entrance=E)`); this table gives the field and
the position.

## Location

| Catalog path | Native file |
| --- | --- |
| `world/destinations.toml` | `wm/field.tbl` |

## Example

```toml
schema_version = 1

[[pair]] # destination 0x0100
first = { field = 170, x = 711, y = -2420, triangle = 16, facing = 132 } # mds5_5
second = { field = 0, x = 0, y = 0, triangle = 0, facing = 0 }
```

## Structure

Exactly 64 `[[pair]]` records. Pair `n` (from 0) answers destination
`n + 1`: its `first` placement is entrance 0 and its `second` entrance 1.
The comment shows the native destination code `(n + 1) << 8`.

## Parameters

| Key | Type and range | Effect |
| --- | --- | --- |
| `field` | 0 to 65535 | Field ID from the [field list](../field/maplist.md); the comment names it. |
| `x`, `y` | -32768 to 32767 | Position of the player in the field, in field units. |
| `triangle` | 0 to 65535 | Walkmesh triangle of the position; the height comes from it. |
| `facing` | 0 to 255 | Direction the player faces, 256 steps per full turn. |

An all-zero placement is an unused entrance. As with field exits, a field
whose start scripts disable player control keeps its own placement.

## Invariants

- Exactly 64 pairs.
- `triangle` should exist in the field's walkmesh, with the position on it.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the table needs 64 `[[pair]]` records`` | Other pair count |
| ``a record needs `X` `` | Missing key in a placement |
| ``unknown key `X` `` | Misspelled key |

## Rebuild

Identical. Each native record repeats the facing byte three times; the
compiler writes the copies.

## Sources

- `test2/src/asset/world_map/tables.rs`
