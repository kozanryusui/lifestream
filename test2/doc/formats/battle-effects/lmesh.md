# Effect mesh: `<name>.lmesh`

An effect mesh is a low-level mesh of triangles and quads in the
PlayStation layout. The battle uses it for the character shadow (`kage`),
the target marker (`mark`), Bahamut ZERO's sky (`sky_a`, `sky_c`), and the
parts of the [direct packages](direct.md).

## Location

| Catalog path | Native file | Loaded by the game |
| --- | --- | --- |
| `battle_files/kage.dat.lmesh`, `mark.dat.lmesh` | `battle/kage.dat`, `battle/mark.dat` | Yes: shadow and target marker |
| `battle_files/sky_a.lmd.lmesh`, `sky_c.lmd.lmesh` | `battle/sky_a.lmd`, `sky_c.lmd` | Yes: Bahamut ZERO's sky |
| `battle_files/<stem>/parts/p<nn>.lmesh` | Meshes inside `ENEMY012.DAT`, `ENEMY331.DAT`, `STAGE57.DAT` | Yes |
| `effects/**/<name>.lmd.lmesh` | `.lmd` members of `battle/magic.lgp` | No: the game loads the loose `battle/` copies instead; these members have no effect |

## Example

```text
lmesh 1
texture_page 13 2 4
v 120 -40 0
tq 0 1 2 3 0 0 63 0 0 63 63 63 0x7808 128 0
t 4 5 6 0x80808030 0x80808000 0x80808000
```

## Records

| Record | Effect |
| --- | --- |
| `texture_page x y depth [flag...]` | Texture page of the textured faces: the frame buffer area and the color depth that they read (see below). Absent: `texture_page 0 0 4`. |
| `storage text_words` | The native file is a text array of words instead of binary. No effect on the mesh. Four archive members use it. |
| `v x y z` | A vertex, in model units (-32768 to 32767), native axes with Y down. |
| `tt v0 v1 v2 u0 v0 u1 v1 u2 v2 clut intensity mode` | Textured triangle. |
| `tq v0 v1 v2 v3 u0 v0 u1 v1 u2 v2 u3 v3 clut intensity mode` | Textured quad. |
| `t v0 v1 v2 c0 c1 c2` | Colored triangle with a color per corner. |
| `q v0 v1 v2 v3 c0 c1 c2 c3` | Colored quad. |

| Texture page field | Range | Effect |
| --- | --- | --- |
| `x` | 0 to 15 | Left edge of the page, in units of 64 frame buffer words (bits 0 to 3 of the group flags). |
| `y` | 0 to 3 | Top edge of the page, in units of 256 lines (bits 4 and 5). Stock meshes use 0 and 2. |
| `depth` | `4`, `8`, `16`, `reserved` | Bits per pixel of the texture (bits 7 and 8): 4 and 8 read a palette, 16 reads direct colors. `reserved` is depth mode 3, which has no known depth. |
| `flag...` | `unknown_6`, `unknown_9` to `unknown_15` | The other set bits of the group flags. A flag that is not listed is clear. No stock mesh sets them, and their effect is unknown. |

| Face field | Range | Effect |
| --- | --- | --- |
| `v0`..`v3` | Vertex indexes, 0 to 8191 | Corners of the face. |
| `u`, `v` pairs | 0 to 255 | Texture position of each corner, in texture page pixels. |
| `clut` | 0 to 65535 | Palette position: bits 0 to 5 are X in units of 16 colors, bits 6 to 14 the palette row. |
| `intensity` | 0 to 255 | Brightness of the texture on the face. |
| `mode` | 0 to 255 | Texture mode. Stock faces use 0; the quads of `erupt_2` use 2. The difference is not known. |
| `c0`..`c3` | `0xRRGGBBCC` | Corner color and a control byte. Bit 1 (`0x02`) of the first corner's control makes the face semi-transparent; the other control bits have no known effect. Stock controls are `0x30` (triangles) and `0x38` (quads) with bit 1 set in `kage`. |

Records of a kind keep their order; the file writes the kinds in the order
`tt`, `tq`, `t`, `q`.

## Invariants

- At most 65535 textured triangles.
- Each face uses vertexes that exist.
- Textured faces of one mesh can use at most 100 different page and palette
  pairs.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `...` is not a valid LMD mesh record `` | Unknown record, wrong field count, a value out of range, or an unknown flag name |

## Rebuild

Identical. Counts and face offsets derive from the records.

## Unknowns

- The effect of `mode` values and of the control bits other than bit 1.
- The effect of the `texture_page` flags `unknown_6` and `unknown_9` to
  `unknown_15`.

## Sources

- `test2/src/asset/battle_effect/lmesh.rs`
