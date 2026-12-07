# crates/lifestream-formats/src

Source directory for the formats crate. Each module implements a parser for one FF7 file format.

## Module map

### Entry point

- **`lib.rs`** — crate root. Defines the `Parsable` trait, registers all modules, and re-exports public types, including canonical `StatusEffect` identities, typed character-record status storage, and `CharacterRow`. Start here to understand what the crate exposes.

### Individual format parsers

| Module | Type | Format | Encoding |
|--------|------|--------|----------|
| `a.rs` | `A` | `.a` animation clips | Binary (binrw, little-endian) |
| `cam.rs` | `MovieCamera` | `.cam` movie camera packet streams | Binary (binrw) |
| `hrc.rs` | `HRC` | `.hrc` skeleton files | Plain text (nom parser) |
| `p.rs` | `P` | `.p` polygon geometry with material texture flags, blend indices, and texture indices | Binary (binrw) |
| `rsd.rs` | `RSD` | `.rsd` resource descriptors | Plain text (nom parser) |
| `tex.rs` | `TEX` | `.tex` textures | Binary (binrw) |
| `lgp/` | `LGP` | `.lgp` archives | Binary (binrw) + canonical authoring |
| `scene.rs` | `Scene` | `scene.bin` battle data, including public enemy ids, formations, enemy action tables, and attack records | Binary (binrw) + gzip blocks |
| `maplist.rs` | `MapList` | `maplist` field name table | Binary (binrw) |
| `flevel_siz.rs` | `FieldSizes` | `flevel.siz` field allocation sizes | Binary (binrw) |
| `audio/tracklist.rs` | `TrackList` | `music.idx` music name table | Plain text |
| `audio/sound_atlas.rs` | `SoundAtlas` | `audio.fmt` sound effect atlas | Binary (manual LE parsing) |
| `tut.rs` | `TUT` | Indexed `.tut` menu instruction streams with bounded operands and captions | Binary (binrw) |
| `save.rs` | `PcSave` | Fifteen-slot PC `.ff7` save container with raw slots, byte-preserving equality, empty-container construction, and CRC validation; the game state crate owns slot loading and writing | Binary (binrw) |
| `co.rs` | `CO` | `CO.BIN` container | Gzip-compressed (stub) |

### Multi-file format families

| Directory | Description |
|-----------|-------------|
| [`battle/`](battle/README.md) | Split battle model descriptors, joint forests, stage presentation records, and the decoded actor programs and camera words. Their interpreters run in the Bevy battle crate, so `lifestream-formats` decodes them for Bevy-free tools; VM crates decode their own instruction sets |
| `audio/` | Audio-related formats: music track name table and sound effect atlas (MS-ADPCM WAV construction) |
| `common/` | Shared helpers: compression and LZSS encoding, geometry primitives, color/pixel types, FF7 text encoding |
| `fld/` | Field file parser and byte-preserving AKAO song-ID editor for the LZSS-compressed 9-section container |
| `game/` | Character, Limit level and attack-slot identities, packed item inventory, savemap block layout, save preview values, savemap table sizes, element, status, statistic, equipment-effect, and materia-domain values |
| `media/` | Property readers and validators of the Ogg Vorbis and WAVE music tracks and the Matroska movies |
| `kernel/` | Kernel archive parsers with required fixed-size KERNEL.BIN gameplay tables and KERNEL2.BIN text tables |
| `ui/` | UI data parsers — `window.bin` border/cursor atlases and glyph width table |
| [`world/`](world/README.md) | World terrain, event containers, texture timing, field destinations, encounters, angles, and messages |
| `bin/` | Standalone format-analysis tools (for example tile property value-domain extraction) |

## Parser implementation patterns

- **Binary formats** use the `binrw` crate for declarative byte-level layouts. Pick the layout type as follows:
  - Use a private `*Reader` struct (`a.rs`, `p.rs`, `tex.rs`, `lgp/`, `fld/mod.rs`) when the public type differs from the file layout: values need conversion, several records combine, or headers carry counts and runtime fields that the public type drops. `from_reader()` builds the public type from the reader.
  - Derive `BinRead` directly on the public type when the file layout already is the public model, for example kernel records and field sections.
  - Mark layout fields that nobody reads (counts, lengths, padding values, unknown words) with `#[br(temp)]` under `#[binread]`. The field stays in the layout declaration, but the parsed type does not store it. Do not silence unread fields with `allow` attributes.
- **Text formats** use `nom` grammar where implemented. [HRC validation](./hrc/README.md) checks complete records, declared counts, unique joint names, and acyclic parents before exposing a skeleton.
- **Compressed formats** decompress first (via `common::compression`), then parse the decompressed buffer.
- All parsers implement `Parsable` and are re-exported from `lib.rs`.
- `Parsable` accepts readers through `from_reader`, byte slices through `from_bytes`, and filesystem paths through `from_path`.

## Dependency on common/

Most parsers depend on shared types from `common/`:
- `geometry::{VectorF32, VectorI16, RotationF32, ...}` — embedded in binary structs
- `image::{Color, PixelFormat, PixelData, RgbaImage}` — used by TEX, FLD backgrounds, and palette-aware pixel decoding
- `text::{Text<Field>, Text<Battle>}` — used by FLD scripts, KERNEL2.BIN, and scene.bin
- `compression::{decompress_gzip, decompress_lzss}` and `lzss::compress_lzss` — used by FLD, kernel, scene, CO, and field authoring
