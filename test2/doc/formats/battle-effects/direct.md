# Direct packages: `battle_files/<stem>/`

A direct package is a single battle file that bundles meshes, motions, and
a texture. Three effects load one: `ENEMY012.DAT` and `ENEMY331.DAT` give
effect geometry, and `STAGE57.DAT` is the arena of Supernova.

## Location

| Catalog folder | Native file |
| --- | --- |
| `battle_files/enemy012/`, `battle_files/enemy331/` | `battle/enemy012.dat`, `battle/enemy331.dat` |
| `battle_files/stage57/` | `battle/STAGE57.DAT` |

| File | Content |
| --- | --- |
| `model.toml` | Kind, native name, settings |
| `actor.basm` | Actor streams (enemies; see the [actor language](../../languages/ACTOR.md)) |
| `skeleton.toml` | Enemy joints |
| `parts/p<nn>.lmesh` | [Effect mesh](lmesh.md) of enemy joint `nn`, or stage mesh `nn` |
| `clips/anim_<n>.motion` | [Motions](../battle/motion.md) (enemies) |
| `texture.tim.toml`, `texture.tim.png` | The TIM texture |

What the game reads: the enemy effects read only the joint meshes of their
package; the actor streams, motions, and texture of the direct enemies have
no known effect. Supernova reads `STAGE57.DAT` with its own code; which
sections it uses is not fully documented.

## `model.toml`

```toml
kind = "direct_stage"
native = "STAGE57.DAT"

[stage]
style = "planetary"
partition = 8
```

| Key | Type | Effect |
| --- | --- | --- |
| `kind` | `"direct_enemy"` or `"direct_stage"` | Package kind. |
| `native` | String | File name in `battle/`, with its letter case. The game requests the file by this name. |
| `[battle]` | Table | Enemy settings, as in the [battle model](../battle/model.md#battle). Direct enemies only. |
| `[stage]` | `style`, `partition` | Stage draw settings, as in the [battle stage](../battle/stage.md). Direct stages only. |
| `mesh_modes` | List of stage mesh numbers | Meshes that the game builds with render request mode 1. Default none; no stock mesh uses it. |

## `skeleton.toml` (enemies)

```toml
schema_version = 1
joints = [
    { parent = -1, length = -538 },
    { parent = 0, length = -1332 },
]
```

`joints`: the joints in order, `parent` -1 for a root or an earlier joint,
`length` a 16-bit integer in model units with the same meaning as in the
[battle model skeleton](../battle/model.md#skeletontoml).

## `texture.tim.toml` and `texture.tim.png`

```toml
schema_version = 1
depth = 4
palette_origin = [0, 480]
palette_width = 16
palette = [0x0000, 0x7fff, 0x7c00, ...]
image_origin = [320, 0]
empty_image_rows = 1
```

| Key | Type and range | Effect |
| --- | --- | --- |
| `depth` | 4 or 8 | Bits per pixel: 16 or 256 colors per palette row. |
| `palette_origin` | `[x, y]` | Position of the palette in the PlayStation frame buffer (X in 16-bit words). Meshes select palette rows by this position through their `clut` values. |
| `palette_width` | Colors per row | Length of a palette row. |
| `palette` | 16-bit words | Colors: bits 0 to 4 red, 5 to 9 green, 10 to 14 blue, bit 15 semi-transparency. `0x0000` is transparent. |
| `image_origin` | `[x, y]` | Position of the image in the frame buffer (X in 16-bit words). Mesh texture coordinates address the image through it. |
| `empty_image_rows` | Integer | The image has this many rows and no pixels; there is then no PNG. |

The PNG is 8-bit grayscale; the gray value is the palette index.

## Invariants

- Each parent is -1 or an earlier joint; lengths fit 16 bits.
- Each part `p<nn>` belongs to an existing joint (enemies).
- The palette has whole rows of `palette_width` colors.
- The image width is a multiple of 4 pixels (depth 4) or 2 pixels
  (depth 8).

## Diagnostics

| Message | Cause |
| --- | --- |
| ``a direct stage needs a `[stage]` table`` | Missing `[stage]` |
| `part N has no joint` | A part without a joint |
| ``joint N needs `{ parent, length }`: parent -1 or an earlier joint, and a 16-bit length`` | Bad joint |
| ``` `joints` needs a list of `{ parent, length }` ``` | Other shape |
| ``the palette needs whole rows of `palette_width` colors`` | Palette length |
| `the image width needs a multiple of N pixels` | Image width |
| `the TIM image needs 8-bit grayscale indexes` | Other PNG type |
| ``a TIM needs a PNG, or `empty_image_rows` without a PNG`` | Missing image |

## Rebuild

The motions get the normalizations of the [battle motions](../battle/motion.md#rebuild).
Everything else rebuilds identical.

## Sources

- `test2/src/asset/battle_effect/direct.rs`, `test2/src/asset/battle_effect/tim.rs`
