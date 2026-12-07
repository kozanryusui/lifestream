# Mesh: `<part>.mesh`

A mesh is the geometry of a model part: vertices, triangles, colors, and
texture coordinates. Field, world, and battle models and the effect models
use it.

## Location

| Catalog path | Native file |
| --- | --- |
| `models/field/<model>/parts/<part>.mesh`, `parts/field/<stem>.mesh` | `.p` members of `field/char.lgp` |
| `models/world/<model>/parts/<part>.mesh`, `parts/world/` | World model `.p` members |
| `models/battle/<model>/parts/p<nn>.mesh`, `weapons/w<nn>.mesh` | Battle model parts (`<pkg>am` on) and weapons (`<pkg>ck` on) |
| `effects/**/<stem>.mesh` | `.p` members of `magic.lgp` |

Field and world parts pair the mesh with a [part descriptor](rsd.md)
(`<part>.toml`), which lists the textures. Battle meshes use the textures
of their package.

## Example

```text
mesh 1
v 1.25 -3.5 0.0 0xff808080 12
n 0.0 1.0 0.0
uv 0.5 0.25
e 0 1
group vertex_color 0 12 0 10 0 0 opaque
f 0 1 2 0 1 2 0 1 2 0xff808080
```

## Structure

The first line is `mesh 1`. Then come optional header records, then the
data records in any order. Records of one kind keep their order: the n-th
`v` line is vertex n, the n-th `group` line is group n. Numbers are decimal;
floats use the shortest form that reads back to the same 32-bit value.
Colors are `0xAARRGGBB`.

Coordinates are in model units, in the native axes of the game: X to the
side, Y down, Z forward. The model's scale (field `models.toml`, battle
scale) applies on top.

## Records

### Header records

| Record | Range | Default | Effect |
| --- | --- | --- | --- |
| `vertex_type n` | 0 to `0xFFFFFFFF` | 1 | Vertex layout. 1 is colored vertices, which every stock mesh uses. 0 (vertices without color) and 2 (pretransformed colored vertices) exist in the engine but are not tested. Keep 1. |
| `bounds none` | | Present | The file has no bounding box. By default the compiler writes the box of all vertices. Eight stock field meshes have none. No visible effect is known. |
| `source_vertices none` | | Present | The vertices have no source vertex IDs. |
| `retention n` | 0 to `0xFFFFFFFF` | 0 | Nonzero keeps an extra CPU copy of the vertices. No visible effect. |
| `triangle_trailing n` | 0 to `0xFFFFFFFF` | 0 | Value of a word that every triangle stores. The exporter left memory contents there; no effect is known. |

### Data records

| Record | Fields | Effect |
| --- | --- | --- |
| `v x y z color [source]` | Position (floats), color, source vertex ID (integer) | A vertex. `color` is its base color for color kinds `vertex_color` and `texture_vertex_color`; alpha has no known effect. `source` is the vertex ID in the original modeling tool; no effect. It is required unless `source_vertices none` is set, and not allowed then. |
| `n x y z` | Floats | A normal vector. Field model lighting uses the normals that the triangles select. Normals need not have length 1, but stock normals do. |
| `uv u v` | Floats | A texture coordinate: 0 is the left or top edge of the texture, 1 the right or bottom edge. Values above 1 occur in stock data. |
| `e a b` | Two source vertex indexes, 0 to 65535 | An edge between two vertices. No effect on the picture is known; the triangles refer to edges. |
| `group kind vstart vcount pstart pcount uvstart texture blend [w0 w1 w2]` | Integers | A group: triangles that share a color kind, a texture, and a blend mode. See below. |
| `f v0 v1 v2 n0 n1 n2 e0 e1 e2 color` | Integers, then a color | A triangle. `v0`..`v2` are vertex indexes local to the group (`vstart` is added). `n0`..`n2` are normal indexes into the whole normal list. `e0`..`e2` are edge indexes local to the group. `color` fills the triangle for color kinds `flat_color` and `texture_flat_color`. |

### Group fields

| Field | Range | Effect |
| --- | --- | --- |
| `kind` | Color kind name | How the group's triangles get their color. See the table below. |
| `vstart`, `vcount` | Vertex index and count | Vertices that the group's triangles can use. |
| `pstart`, `pcount` | Triangle index and count | Triangles of the group: the `f` lines from `pstart` on. |
| `uvstart` | Texture coordinate index | First `uv` line of the group. Vertex `vstart + i` uses texture coordinate `uvstart + i`. |
| `texture` | 0 to `0xFFFFFFFF` | Texture slot: an index into the `textures` list of the part descriptor, or into the package textures for battle meshes. Only the `texture` kinds use it. |
| `blend` | Blend name | Transparency of the group. See the table below. |
| `w0 w1 w2` | Words | Texture words of the original tool that battle meshes store (1, a texture page, a palette position). No effect. Written only when one is not 0. |

| `kind` | Number | Color of a triangle | Shading |
| --- | --- | --- | --- |
| `flat_color` | 0 | The triangle color (`f ... color`) | Flat |
| `vertex_color` | 1 | The vertex colors, blended across the triangle | Smooth |
| `texture` | 2 | The texture | Flat |
| `texture_flat_color` | 3 | The texture, tinted with the triangle color | Flat |
| `texture_vertex_color` | 4 | The texture, tinted with the vertex colors | Smooth |

| `blend` | Number | Effect |
| --- | --- | --- |
| `half` | 0 | Half transparent: the group and the background mix 50/50 |
| `add_half` | 1 | Additive: the group adds its color to the background, at half strength |
| `add_quarter` | 3 | Additive at quarter strength |
| `opaque` | 4 | Opaque (no blending) |

## Invariants

- The first line is `mesh 1`.
- Each group's vertex range and triangle range lie inside the vertex and
  triangle lists.
- A triangle's vertex indexes are less than its group's `vcount`.
- `kind` and `blend` are names from the tables. Blend mode 2 has no stock
  example, and the compiler rejects it.
- Normal, edge, and texture coordinate indexes must exist in their lists;
  the game reads past the end otherwise. The compiler does not check them.
- Textured groups need a `texture` slot that the part has.

The compiler derives the counts, the bounding box, the edge start of each
group, the texture flag, and the render state of each group from `kind`,
`texture`, and `blend`.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the file needs the header `mesh 1` `` | Missing or other header |
| `` `...` is not a valid mesh record `` | Unknown record, wrong field count, a number out of range, a `kind` or `blend` without a rule, or a vertex whose source ID presence differs from `source_vertices` |
| `group N covers vertices or triangles that the mesh does not have` | Group range past the end of a list |
| `a triangle of group N uses a vertex outside the group` | Vertex index not less than `vcount` |

## Rebuild

The memory addresses that the exporter saved in the header compile to 0; the
game replaces them at load. Everything else rebuilds identical.

## Unknowns

- An effect of edges, of vertex alpha, and of the bounding box.
- Whether `uv` values above 1 repeat the texture or clamp.

## Sources

- `test2/src/asset/model/mesh.rs`
