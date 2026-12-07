# formats

Self-contained parser crate for Final Fantasy 7 file formats.

## Purpose

This crate provides game-domain values and data structures that mirror on-disk file layouts.

## Supported formats

### Field model pipeline

These formats form a chain used to load 3D character models in field scenes:

| Format | File ext | Module | Description |
|--------|----------|--------|-------------|
| **HRC** | `.hrc` | `hrc.rs` | Plain-text skeleton/joint hierarchy with RSD references |
| **RSD** | `.rsd` | `rsd.rs` | Plain-text resource descriptor linking geometry + textures |
| **P** | `.p`, `.pNN` | `p.rs` | Binary polygon mesh (vertices, normals, UVs, materials) |
| **TEX** | `.tex` | `tex.rs` | Binary texture with palette support (multiple pixel formats) |
| **A** | `.a` | `a.rs` | Binary animation clip (per-frame root + joint Euler rotations) |

### Field data

| Format | File | Module | Description |
|--------|------|--------|-------------|
| **FLD** | (compressed) | `fld/` | LZSS-compressed field container with 9 sections (background, camera records, model, palette, walkmesh, tiles, encounters, map, scripts) |
| **CAM** | `.cam` | `cam.rs` | Flat movie camera packet stream with one `0x28`-byte camera record per movie frame |

### World data

The [world parsers](src/world/README.md) read MAP terrain, BOT initial packets,
EV event directories, `wm.ta` texture timing, `field.tbl` placements,
`enc_w.bin` encounters, `atn.tbl` angles, and `mes` messages. World models and
textures use the existing HRC, RSD, P, A, and TEX parsers.

### Archives and global data

| Format | File | Module | Description |
|--------|------|--------|-------------|
| **LGP** | `*.lgp` | `lgp/` | Large Game Package archive parsing and canonical archive creation |
| **Scene** | `scene.bin` | `scene.rs` | Battle scene archive (enemies, formations, attacks) |
| **Kernel** | `KERNEL.BIN` + `KERNEL2.BIN` | `kernel/` | Core gameplay data tables and text |
| **MapList** | `maplist` | `maplist.rs` | Numeric field ID to field name mapping |
| **TUT** | `.tut` | `tut.rs` | Tutorial text entries |
| **CO** | `CO.BIN` | `co.rs` | Gzip-compressed container (stub) |

## Architecture

All parsers implement the `Parsable` trait, which provides:
- `from_reader(&mut R)` — parse from any `Read + Seek` source
- `from_bytes(&[u8])` — parse from a byte slice
- `from_path(P)` — parse from a file path with buffered I/O

### Field model reference chain

1. `FLD` is loaded for a field — its model section lists model names and HRC files
2. Each model's `HRC` skeleton is loaded — joints reference RSD files
3. Each joint's `RSD` descriptor is loaded — names a `.p` file and textures
4. The `P` geometry file is loaded — vertices, normals, polygons, materials
5. `TEX` texture files are loaded — pixel data for textured meshes
6. `A` animation files are loaded — per-frame rotations for skeletal animation

### Field background pipeline

1. `FLD` background section provides up to 4 tile layers + 42 texture pages
2. Palette section provides RGB555 color tables for paletted textures
3. Each tile references a texture region, palette, alternate-page selector, blend/conversion selector, and visibility flags
4. Tile flags and script registers control background visibility

## Key files

- `src/lib.rs` — module registry, public exports, and `Parsable` trait
- `src/common/` — shared compression, geometry, image, and text helpers
- `src/fld/` — field format parser (9 sections)
- `src/kernel/` — KERNEL.BIN and KERNEL2.BIN parsers
- `src/bin/` — standalone format-analysis binaries (for example tile property value-domain reporting)

## Domain values

- `src/game/` contains identities, packed item inventory values, the savemap block layout and table sizes, elements, statistics, and materia-domain values produced by parsers.
