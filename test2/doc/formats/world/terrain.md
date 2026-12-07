# World terrain: `world/<map>/terrain/`

The ground of the world map: a grid of terrain meshes, with a texture and
gameplay attributes per triangle. The attributes decide where the party
can walk or drive, where random battles start, and which scripts mesh
events trigger.

## Location

| Catalog path | Native file |
| --- | --- |
| `world/<map>/terrain/block_<nn>/mesh_<mm>.terrain` | Mesh `mm` of block `nn` of `wm/WM<n>.MAP` |
| `world/<map>/terrain/terrain.toml` | `wm/WM<n>.BOT` |

| `<map>` | Files | Grid |
| --- | --- | --- |
| `surface` | `WM0.MAP`, `WM0.BOT` | 9 by 7 blocks, plus replacement blocks 63 to 68 |
| `underwater` | `WM2.MAP`, `WM2.BOT` | 3 by 4 blocks |
| `glacier` | `WM3.MAP`, `WM3.BOT` | 2 by 2 blocks |

A block holds 4 by 4 meshes; mesh `mm` is column `mm % 4`, row `mm / 4` of
its block. A mesh covers 8192 by 8192 world units, a block 32768. The
surface map wraps around at its edges.

Story events replace blocks of the surface map from a terrain stage on
(scripts set the stage with `terrain.stage`):

| Stage | Block | Replaced by |
| --- | --- | --- |
| 1 | 50 | 63 |
| 2 | 41, 42 | 64, 65 |
| 3 | 60 | 66 |
| 4 | 47, 48 | 67, 68 |

## `mesh_<mm>.terrain`

```text
terrain 1
vertex 0 -4096 -310 0 normal 0 -4096 0
triangle 0 1 2 uv 0 0 32 0 0 32 texture 17 type sea area 2 # jun_gro.tex
```

| Record | Effect |
| --- | --- |
| `vertex i x y z normal nx ny nz` | Vertex `i` (from 0 in order): position in world units relative to the mesh corner (X and Z on the ground, Y the height, negative up), and the normal for shading in units of 1/4096. |
| `triangle a b c <keys>` | A triangle of three vertex indexes, with the keys below. |

| Triangle key | Range | Default | Effect |
| --- | --- | --- | --- |
| `uv u0 v0 u1 v1 u2 v2` | 0 to 255 | Required | Texture coordinates of the corners, in texels. The game moves each coordinate one texel toward the triangle's center to avoid seams. |
| `texture n` | 0 to 511 | Required | Terrain texture from the registry of the map ([world textures](model.md#textures)); the comment names it. |
| `type name` | Type name, or 21, 23, 31 | Required | Terrain type: where characters, chocobos, and vehicles can move, ground effects (footprints, dust, forest sprites), and the encounter table slot. See below. |
| `special name` | `encounters`, `no_encounters`, `no_encounters_2`, `event0` to `event4` | `encounters` | `encounters`: random battles can start. `no_encounters`, `no_encounters_2`: no random battles. `event0` to `event4`: no random battles, and stepping on the triangle starts mesh event 0 to 4, which world scripts handle. |
| `area n` | 0 to 31 | 0 | Encounter region; selects the [encounter tables](encounters.md). Values above 15 count as 15. |
| `chocobo` | Flag | Absent | Chocobo encounters can start here (chocobo tracks). |
| `flag14` | Flag | Absent | Attribute bit 14; its effect is unknown. |

| `type` | Number | `type` | Number |
| --- | --- | --- | --- |
| `grass` | 0 | `hillside` | 16 |
| `forest` | 1 | `beach` | 17 |
| `mountain` | 2 | `submarine_pen` | 18 |
| `sea` | 3 | `canyon` | 19 |
| `river_crossing` | 4 | `mountain_pass` | 20 |
| `river` | 5 | 21 (unknown) | 21 |
| `water` | 6 | `waterfall` | 22 |
| `swamp` | 7 | 23 (unused) | 23 |
| `desert` | 8 | `gold_saucer_desert` | 24 |
| `wasteland` | 9 | `jungle` | 25 |
| `snow` | 10 | `sea2` (second kind of sea) | 26 |
| `riverside` | 11 | `northern_cave` | 27 |
| `cliff` | 12 | `gold_saucer_desert_border` | 28 |
| `corel_bridge` | 13 | `bridgehead` | 29 |
| `wutai_bridge` | 14 | `back_entrance` | 30 |
| `underwater_tunnel` | 15 | 31 (unused) | 31 |

Types without a name are written as numbers. The party can walk on
`grass`, `forest`, `swamp`, `desert`, `wasteland`, `snow`, `riverside`,
`corel_bridge`, `wutai_bridge`, `hillside`, `beach`, `canyon`,
`mountain_pass`, `jungle`, `gold_saucer_desert_border`, `bridgehead`, and
`back_entrance`. Chocobos, the buggy, the Tiny Bronco, the Highwind,
and the submarine each have their own sets; green, blue, black, and gold
chocobos reach more types, such as mountains and rivers. On forest and jungle
the party stands 192 units lower, on river crossings and swamps 64 units
lower.

## `terrain.toml`

```toml
schema_version = 1
packets = [
    [0, 1, 9, 10], # packet 0
    [1, 2, 10, 11], # packet 1
]
```

| Key | Effect |
| --- | --- |
| `packets` | The start packets: for each 2 by 2 group of blocks, the four block numbers (top left, top right, bottom left, bottom right) that the game loads first when the world map starts there. Each number is a block of the map. |

## Invariants

- A mesh has 1 or more triangles and at most 122 vertices, and its decoded
  size is at most `0x1200` bytes.
- The compressed meshes of a block fit `0xB800` bytes.
- Block folders are `block_00` to `block_nn` in order, each with its 16
  meshes.
- Each `texture` exists in the registry of the map.
- Neighbor meshes should meet at their edges, so the ground has no gaps.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `...` is not a terrain record `` / `not a valid vertex record` / `not a valid triangle record` | Malformed line |
| `the triangle references a vertex that the mesh does not define` | Vertex index out of range |
| `triangle N uses a texture ID that the registry of this map does not define; the IDs are 0 to M` | Unknown texture |
| `a mesh needs 1 or more triangles, at most 122 vertices, and at most 0x1200 decoded bytes; ...` | Mesh too large or empty |
| `the compressed meshes need N bytes; a block holds 0xb800` | Block too large |
| `the block folders need the names block_00 to block_nn in order; expected X` | Folder naming |
| `` `packets` needs lists of four block numbers `` | Bad `terrain.toml` |

## Rebuild

Identical. Offsets, sizes, alignment, and padding derive.

## Unknowns

- The effect of `flag14` and of terrain type 21.

## Sources

- `crates/lifestream-formats/src/world/terrain/attributes.rs`, `crates/lifestream-worldmap/src/terrain/access/`
- `test2/src/asset/world_map.rs`, `test2/src/asset/world_map/terrain.rs`
