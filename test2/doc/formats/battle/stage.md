# Battle stage: `models/stage/stage_<nn>/`

A battle arena: the meshes and textures of the battle background, and how
the game draws and animates them. A [formation](formation.md) selects the
stage with its `stage` number.

## Location

| Catalog path | Native member (package 370 + `nn` of `battle/battle.lgp`) |
| --- | --- |
| `models/stage/stage_<nn>/model.toml` | `ab` (draw style) and the package number |
| `models/stage/stage_<nn>/parts/p<mm>.mesh` | `am` on: [meshes](../common/mesh.md) |
| `models/stage/stage_<nn>/textures/t<mm>.toml`, `.png` | `ac` on: [textures](../common/texture.md) |

The game has no stage names; `nn` is the stage number (0 to 89).

## Example

```toml
kind = "stage"
id = 0

[stage]
style = "partitioned"
partition = 5
```

## Parameters

| Key | Type and range | Effect |
| --- | --- | --- |
| `kind` | `"stage"` | Marks a stage. |
| `id` | 0 to 89 | Stage number; formations use it, and it selects the files `STAGE<id>.DAT`. |
| `stage.style` | See below | Which meshes the game draws in which pass, and which of them it animates. |
| `stage.partition` | 0 to 255 | For `partitioned` and `alternate_partitioned`: the first mesh of the late pass (one-based mesh number). |

Meshes are numbered from 1 in the table below: mesh 1 is `p00.mesh`.

| `style` | Number | Meshes and animation |
| --- | --- | --- |
| `scrolling_layers` | 0 | Early pass: meshes 1, 5, 6, 7, 11. Late pass: 4, 3, 2, then 8, 9, 10 under eight scrolling transforms (each moves 1000 units per frame and wraps within its 10000-unit band). Stage 71. |
| `partitioned` | 1 | Early pass: mesh 1 and meshes 5 to `partition - 1`. Late pass: meshes 2 to 4 and `partition` to the last mesh. No animation. 83 stock stages. |
| `scrolling_pairs` | 2 | Late pass: 1 and 7, 2 and 8, then 3 to 5, 9, 10 under two moving transforms, then 6. Stage 18. |
| `rotating_layers` | 3 | Meshes 1 to 7 in layers; three of them turn at different speeds. Stage 78. |
| `planetary` | 4 | Early pass: 1, 5. Late pass: 2 to 4 and 8 with separate turning transforms. Stage 57. |
| `alternate_partitioned` | 5 | Same as `partitioned`. Stages 1, 68, 69. |

The early pass draws behind the late pass. Mesh 1 draws without depth
testing in most stages, so it is the farthest background. The game lifts
every stage mesh by 10 units along Y when it draws it.

## Invariants

- Meshes and textures are numbered from 0 without gaps.
- At most 29 meshes in stock data, and the game reads at most what the
  style draws.
- `partition` should lie between 5 and the mesh count for the partitioned
  styles.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``a stage needs a `[stage]` table`` | Missing `[stage]` |
| `` `style` is one of scrolling_layers, partitioned, ... `` | Unknown style name |
| ``a stage needs `kind = "stage"` `` | Other `kind` |

## Rebuild

Identical, apart from the memory addresses that the exporter saved in meshes
and textures, which compile to 0.

## Sources

- `test2/src/asset/battle_model.rs`
