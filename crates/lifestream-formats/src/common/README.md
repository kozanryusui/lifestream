# crates/lifestream-formats/src/common

Shared helpers and data types used by multiple format parsers throughout the crate.

## Modules

### compression.rs

`compression.rs` decodes gzip and field LZSS streams. [`lzss.rs`](./lzss.rs)
encodes field bytes into the same control-byte and ring-reference format.

Decompression functions for the two schemes used by FF7:

- **`decompress_gzip(data, size_hint)`** — standard gzip via `flate2`. Used by KERNEL.BIN sections, CO.BIN, and `scene.bin` battle entries.
- **`decompress_lzss(data)`** returns a checked result using a 4096-byte ring buffer with initial write position `0xFEE`. FLD and KERNEL2 parsing propagate malformed-stream errors. The four-byte prefix must match the payload length. Partial final groups accept arbitrary unused control bits; empty groups and incomplete references fail.

### geometry.rs

`#[derive(BinRead)]` geometry primitives stored in the game's native coordinate system:

| Type | Size | Primary users |
|------|------|---------------|
| `Coordinate` | 8 B (2 x f32) | UV coordinates in `.p` model files |
| `VectorF32` | 12 B (3 x f32) | Vertex positions/normals in `.p`, translations in `.a` |
| `RotationF32` | 12 B (3 x f32) | Euler angle rotations in `.a` animation frames |
| `VectorI16` | 6 B (3 x i16) | Camera axes, trigger lines, enemy positions in scenes |
| `VectorI16Aligned` | 8 B (3 x i16 + 2 pad) | Walkmesh triangle vertices |
| `VectorI32` | 12 B (3 x i32) | Field camera positions and movie camera positions |
| `TriangleI16` | 24 B (3 x VectorI16Aligned) | Walkmesh navigation triangles |

### image.rs

Color and pixel data types for texture handling:

- **`Color`** — BGRA channel order (matches on-disk byte order). Includes `from_bgr555()` and `from_rgb555()` for converting packed 16-bit colors.
- **`PixelFormat`** — enum: `PalettedHalfWidth` (4-bit), `Paletted` (8-bit), `BGR555`, `BGR888`, `BGRA8888`.
- **`RgbaImage`** — validated decoded image container (`width`, `height`, RGBA8 bytes).
- **`PixelData`** — tagged union wrapping encoded bytes + format. Key methods:
  - `validate_length(width, height)` — checks byte count against format and dimensions
  - `expand_indices(width, height)` — expands 4-bit/8-bit indexed data to one index per pixel
  - `decode_rgba(width, height, palette)` — decodes encoded formats to `RgbaImage`
- **`PixelDataError`** — typed conversion/validation errors (missing palette, invalid buffer length, overflow, invalid palette index)

### text.rs

FF7's custom character encoding and control code parser:

- **`Text<Field>`** — field dialog text with character name placeholders, color codes, and timing controls
- **`Text<Battle>`** — battle UI text with skill/item/target substitution and inline compression (`0xF9`)
- **`Character`** — enum of all text characters and control codes
- **`CHARACTERS`** — 256-entry lookup table mapping FF7 byte values to UTF-8 strings
- **`Text::from_str_lossy()`** — converts Rust strings into printable text entries and replaces unsupported characters with `?` (`0x1F`)

Battle-text expansion validates marker operands and checked reference ranges before copying section bytes. Its reference distance is `(parameter & 0x3F) + 1`. Kernel text sections decode the expanded bytes.

Text is terminated by `0xFF`. The `to_utf8()` method renders control codes as `{ControlName}` tokens.
