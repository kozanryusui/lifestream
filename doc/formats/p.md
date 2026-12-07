# P Model Geometry Format

**Extension:** `.p` or `.pNN` (where NN is a two-digit number)
**Type:** Binary
**Byte order:** Little-endian

## Overview

P (Polygon) files contain 3D mesh geometry for field models. Each file stores vertices, normals, UV coordinates, colors, polygons (triangles), materials, and mesh groupings. A P file represents one piece of a model attached to a skeleton joint.

P files are stored inside [LGP](lgp.md) archives. They are referenced by [RSD](rsd.md) resource descriptors, which are in turn referenced by [HRC](hrc.md) skeleton joints.

The loading chain for model geometry is:

```
HRC joint --> RSD --> P (this format) + TEX (textures)
```

## File Structure

```
+-------------------------------+
| Header (128 bytes)            |
+-------------------------------+
| Vertices (12 * V)            |
+-------------------------------+
| Normals (12 * Nn)            |
+-------------------------------+
| Unknowns (12 * U)            |
+-------------------------------+
| UV Coordinates (8 * C)       |
+-------------------------------+
| Vertex Colors (4 * Vc)       |
+-------------------------------+
| Polygon Colors (4 * P)       |
+-------------------------------+
| Edges (4 * E)                |
+-------------------------------+
| Polygons (24 * P)            |
+-------------------------------+
| Materials (100 * Mt)         |
+-------------------------------+
| Meshes (56 * Ms)             |
+-------------------------------+
| Bounding Boxes (28 * Bb)     |
+-------------------------------+
| Normal Indices (4 * V)       |
+-------------------------------+
```

## Header (128 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Version | File format version (1 = FF7) |
| 0x04 | 4 | `u32 LE` | Magic | Always `0x00000001` |
| 0x08 | 4 | `u32 LE` | Vertex Type | Vertex type flag (0 or 1, meaning unknown) |
| 0x0C | 4 | `u32 LE` | Vertex Count | Number of vertices |
| 0x10 | 4 | `u32 LE` | Normal Count | Number of normals |
| 0x14 | 4 | `u32 LE` | Unknown Count | Number of unknown 12-byte entries |
| 0x18 | 4 | `u32 LE` | UV Coordinate Count | Number of UV coordinate pairs |
| 0x1C | 4 | `u32 LE` | Vertex Color Count | Number of per-vertex colors |
| 0x20 | 4 | `u32 LE` | Edge Count | Number of edges |
| 0x24 | 4 | `u32 LE` | Polygon Count | Number of triangular polygons |
| 0x28 | 8 | `u8[8]` | Unknown | Two unused `u32` fields |
| 0x30 | 4 | `u32 LE` | Material Count | Number of materials |
| 0x34 | 4 | `u32 LE` | Mesh Count | Number of mesh groups |
| 0x38 | 4 | `u32 LE` | Bounding Box Count | Number of bounding boxes |
| 0x3C | 4 | `u32 LE` | Normal Index Table Flag | Non-zero if a normal index table is present at the end |
| 0x40 | 64 | `u8[64]` | Reserved | 16 unused `u32` fields |

## Data Arrays

All data arrays follow the header in the order listed below. Each array's element count is given by the corresponding header field.

### Vertices (12 bytes each)

Each vertex is a Vector3 f32. See [Index - Vector3 f32](index.md#vector3-f32-12-bytes).

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 4 | `f32 LE` | X |
| 0x04 | 4 | `f32 LE` | Y |
| 0x08 | 4 | `f32 LE` | Z |

### Normals (12 bytes each)

Same layout as vertices (Vector3 f32). Count: Normal Count.

### Unknowns (12 bytes each)

Opaque 12-byte entries. Count: Unknown Count. Purpose is unknown; the data is not used by the engine.

### UV Coordinates (8 bytes each)

Each entry is a Coordinate f32. See [Index - Coordinate f32](index.md#coordinate-f32-8-bytes). Count: UV Coordinate Count.

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 4 | `f32 LE` | U |
| 0x04 | 4 | `f32 LE` | V |

### Vertex Colors (4 bytes each)

Each entry is a Color (BGRA). See [Index - Color BGRA](index.md#color-bgra-4-bytes). Count: Vertex Color Count.

### Polygon Colors (4 bytes each)

Same layout as Vertex Colors. Count: Polygon Count. One color per polygon.

### Edges (4 bytes each)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Vertex Start | Index of the edge's start vertex |
| 0x02 | 2 | `u16 LE` | Vertex End | Index of the edge's end vertex |

Count: Edge Count.

### Polygons (24 bytes each)

Each polygon is a triangle defined by indices into the vertex, normal, and edge arrays.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Magic | Always `0x0000` |
| 0x02 | 2 | `u16 LE` | Vertex Index 0 | Index into vertex array |
| 0x04 | 2 | `u16 LE` | Vertex Index 1 | Index into vertex array |
| 0x06 | 2 | `u16 LE` | Vertex Index 2 | Index into vertex array |
| 0x08 | 2 | `u16 LE` | Normal Index 0 | Index into normal array |
| 0x0A | 2 | `u16 LE` | Normal Index 1 | Index into normal array |
| 0x0C | 2 | `u16 LE` | Normal Index 2 | Index into normal array |
| 0x0E | 2 | `u16 LE` | Edge Index 0 | Index into edge array |
| 0x10 | 2 | `u16 LE` | Edge Index 1 | Index into edge array |
| 0x12 | 2 | `u16 LE` | Edge Index 2 | Index into edge array |
| 0x14 | 4 | `u8[4]` | Padding | Two unused `u16` fields |

Count: Polygon Count.

### Materials (100 bytes each)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 16 | `u8[16]` | Unknown 1 | Four unused `u32` fields |
| 0x10 | 4 | `u32 LE` | Texture ID | Texture identifier |
| 0x14 | 4 | `u32 LE` | Texture Group | Texture group identifier |
| 0x18 | 12 | `u8[12]` | Unknown 2 | Three unused `u32` fields |
| 0x24 | 4 | `u32 LE` | Shading Mode | Shading mode flag |
| 0x28 | 4 | `u32 LE` | Lightstate Ambient | Ambient light state value |
| 0x2C | 4 | `u8[4]` | Unknown 3 | One unused `u32` field |
| 0x30 | 4 | `u32 LE` | Lightstate Material Ptr | Material light state pointer (runtime) |
| 0x34 | 4 | `u32 LE` | Blend Source | Source blend factor |
| 0x38 | 4 | `u32 LE` | Blend Destination | Destination blend factor |
| 0x3C | 4 | `u8[4]` | Unknown 4 | One unused `u32` field |
| 0x40 | 4 | `u32 LE` | Alpha Reference | Alpha test reference value |
| 0x44 | 4 | `u32 LE` | Blend Mode | Material blend mode (see enum below) |
| 0x48 | 4 | `u32 LE` | Z-Sort | Z-sort priority value |
| 0x4C | 16 | `u8[16]` | Unknown 5 | Four unused `u32` fields |
| 0x5C | 4 | `u32 LE` | Vertex Alpha | Vertex alpha value |
| 0x60 | 4 | `u8[4]` | Padding | One unused `u32` field |

Count: Material Count.

#### Material Blend Mode Enum

| Value | Name | Description |
|-------|------|-------------|
| 0 | Unknown0 | Opaque/unknown (treated as opaque) |
| 1 | Unknown1 | Opaque/unknown (treated as opaque) |
| 3 | Add | Additive blending |
| 4 | Blend | Standard alpha blending |

### Meshes (56 bytes each)

A mesh defines a draw range into the shared vertex and polygon arrays, grouping a subset of geometry for rendering with a specific material/texture.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Primitive Type | Rendering primitive type |
| 0x04 | 4 | `u32 LE` | Polygon Start Index | First polygon index in this mesh |
| 0x08 | 4 | `u32 LE` | Polygon Count | Number of polygons in this mesh |
| 0x0C | 4 | `u32 LE` | Vertex Start Index | First vertex index in this mesh |
| 0x10 | 4 | `u32 LE` | Vertex Count | Number of vertices in this mesh |
| 0x14 | 4 | `u32 LE` | Edge Start Index | First edge index in this mesh |
| 0x18 | 4 | `u32 LE` | Edge Count | Number of edges in this mesh |
| 0x1C | 16 | `u8[16]` | Unknown | Four unused `u32` fields |
| 0x2C | 4 | `u32 LE` | UV Start Index | First UV coordinate index in this mesh |
| 0x30 | 4 | `u32 LE` | Use Texture | Non-zero if this mesh uses a texture |
| 0x34 | 4 | `u32 LE` | Texture Index | Index into the material texture list |

Count: Mesh Count.

### Bounding Boxes (28 bytes each)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Field | Bounding box field identifier |
| 0x04 | 12 | Vector3 f32 | Max | Maximum corner of the bounding box |
| 0x10 | 12 | Vector3 f32 | Min | Minimum corner of the bounding box |

Count: Bounding Box Count.

### Normal Indices (4 bytes each)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Normal Index | Index into the normal array for this vertex |

Count: Vertex Count. One entry per vertex, mapping vertices to normals via an indirection table.

## Quirks and Notes

- **File extension variants:** The extension is `.p` for the primary mesh, but additional meshes for the same model can use `.pNN` where NN is a two-digit number (e.g. `.p00`, `.p01`).
- **Missing normals:** Some polygons reference normal indices that are out of bounds. The normal index validation is intentionally skipped in the Lifestream parser because some models have polygons without precalculated normals.
- **Coordinate system:** The Lifestream engine inverts Y and Z coordinates when importing vertices and normals to convert from the FF7 coordinate system to Bevy's.
- **Color multiplication:** Model colors (from the FLD model section) are multiplied by 2 for brightness correction when rendering.

## Cross-References

- [RSD](rsd.md) -- references P files via the `PLY` field
- [TEX](tex.md) -- textures applied to meshes
- [HRC](hrc.md) -- skeleton joints that P files attach to (via RSD)
- [FLD](fld.md#section-2-model) -- field model section defines model metadata
- [Index - Common Compound Types](index.md#common-compound-types) -- Vector3 f32, Coordinate f32, Color BGRA

## Source Code

- Parser: [crates/lifestream-formats/src/p.rs](../../crates/lifestream-formats/src/p.rs)
- Engine usage: [crates/lifestream-field/src/field/model/mod.rs](../../crates/lifestream-field/src/model/mod.rs)
