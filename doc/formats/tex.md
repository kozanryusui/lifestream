# TEX Texture Format

**Extension:** `.tex`
**Type:** Binary
**Byte order:** Little-endian

## Overview

TEX files store texture images used by field models. Each file contains a header describing the image dimensions and pixel format, optional palette data, and the raw pixel buffer. TEX files support multiple pixel formats including paletted (indexed color) and direct-color modes.

TEX files are stored inside [LGP](lgp.md) archives. They are referenced by [RSD](rsd.md) resource descriptors, which list texture filenames for each model part.

The loading chain for textures is:

```
HRC joint --> RSD --> TEX (this format)
```

## File Structure

```
+--------------------------------------+
| Header (236 bytes for FF7)           |
+--------------------------------------+
| Palette Table (optional, variable)   |
+--------------------------------------+
| Pixel Data (variable)                |
+--------------------------------------+
| Color Key Table (optional, variable) |
+--------------------------------------+
```

## Header (236 bytes, FF7 version)

The header contains image metadata, pixel format descriptors, and palette configuration. Many fields describe the pixel layout in detail for the runtime renderer.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Version | File format version (1 = FF7, 2 = FF8) |
| 0x04 | 4 | `u32 LE` | Unknown 1 | Unused |
| 0x08 | 4 | `u32 LE` | Color Key Flag | Non-zero if color keying is enabled |
| 0x0C | 4 | `u32 LE` | Unknown 2 | Unused |
| 0x10 | 4 | `u32 LE` | Unknown 3 | Unused |
| 0x14 | 4 | `u32 LE` | Bits Per Color Min | Minimum bits per color channel |
| 0x18 | 4 | `u32 LE` | Bits Per Color Max | Maximum bits per color channel |
| 0x1C | 4 | `u32 LE` | Alpha Bits Min | Minimum alpha channel bits |
| 0x20 | 4 | `u32 LE` | Alpha Bits Max | Maximum alpha channel bits |
| 0x24 | 4 | `u32 LE` | Bits Per Pixel Min | Minimum bits per pixel |
| 0x28 | 4 | `u32 LE` | Bits Per Pixel Max | Maximum bits per pixel |
| 0x2C | 4 | `u32 LE` | Unknown 4 | Unused |
| 0x30 | 4 | `u32 LE` | Palette Count | Number of palettes (0 if no palette) |
| 0x34 | 4 | `u32 LE` | Colors Per Palette | Number of colors in each palette |
| 0x38 | 4 | `u32 LE` | Bit Depth | Color bit depth |
| 0x3C | 4 | `u32 LE` | Width | Image width in pixels |
| 0x40 | 4 | `u32 LE` | Height | Image height in pixels |
| 0x44 | 4 | `u32 LE` | Pitch | Row pitch in bytes (bytes per row) |
| 0x48 | 4 | `u32 LE` | Unknown 5 | Unused |
| 0x4C | 4 | `u32 LE` | Has Palette | Non-zero if a palette table follows the header |
| 0x50 | 4 | `u32 LE` | Index Bits | Number of bits used for palette index |
| 0x54 | 4 | `u32 LE` | Index 8-bit | Non-zero if palette indices are 8-bit |
| 0x58 | 4 | `u32 LE` | Palette Size | Total palette size in bytes |
| 0x5C | 4 | `u32 LE` | Colors Per Palette 2 | Duplicate of Colors Per Palette |
| 0x60 | 4 | `u32 LE` | Runtime Data 1 | Runtime-only field (written as 0 in files) |
| 0x64 | 4 | `u32 LE` | Bits Per Pixel | Actual bits per pixel |
| 0x68 | 2 | `u16 LE` | Pixel Format | Pixel format enum (see [Index - Pixel Formats](index.md#pixel-formats)) |
| 0x6A | 2 | `u16 LE` | Magic | Always `0x0000` |

### Pixel Format Descriptor Block (offset 0x6C)

These fields describe the bit layout and shifts for each color channel. They mirror the DirectDraw surface descriptor format.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x6C | 4 | `u32 LE` | Bits Red 1 | Red channel bit count (set 1) |
| 0x70 | 4 | `u32 LE` | Bits Green 1 | Green channel bit count (set 1) |
| 0x74 | 4 | `u32 LE` | Bits Blue 1 | Blue channel bit count (set 1) |
| 0x78 | 4 | `u32 LE` | Bits Alpha 1 | Alpha channel bit count (set 1) |
| 0x7C | 4 | `u32 LE` | Bitmask Red | Red channel bitmask |
| 0x80 | 4 | `u32 LE` | Bitmask Green | Green channel bitmask |
| 0x84 | 4 | `u32 LE` | Bitmask Blue | Blue channel bitmask |
| 0x88 | 4 | `u32 LE` | Bitmask Alpha | Alpha channel bitmask |
| 0x8C | 4 | `u32 LE` | Shift Red | Red channel bit shift |
| 0x90 | 4 | `u32 LE` | Shift Green | Green channel bit shift |
| 0x94 | 4 | `u32 LE` | Shift Blue | Blue channel bit shift |
| 0x98 | 4 | `u32 LE` | Shift Alpha | Alpha channel bit shift |
| 0x9C | 4 | `u32 LE` | Bits Red 2 | Red channel bit count (set 2) |
| 0xA0 | 4 | `u32 LE` | Bits Green 2 | Green channel bit count (set 2) |
| 0xA4 | 4 | `u32 LE` | Bits Blue 2 | Blue channel bit count (set 2) |
| 0xA8 | 4 | `u32 LE` | Bits Alpha 2 | Alpha channel bit count (set 2) |
| 0xAC | 4 | `u32 LE` | Max Red | Maximum red channel value |
| 0xB0 | 4 | `u32 LE` | Max Green | Maximum green channel value |
| 0xB4 | 4 | `u32 LE` | Max Blue | Maximum blue channel value |
| 0xB8 | 4 | `u32 LE` | Max Alpha | Maximum alpha channel value |

### Remaining Header Fields (offset 0xBC)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0xBC | 4 | `u32 LE` | Color Keys Flag | Non-zero if a color key table follows the pixel data |
| 0xC0 | 4 | `u32 LE` | Runtime Data 2 | Runtime-only field |
| 0xC4 | 4 | `u32 LE` | Alpha Reference | Alpha test reference value |
| 0xC8 | 4 | `u32 LE` | Runtime Data 3 | Runtime-only field |
| 0xCC | 4 | `u32 LE` | Unknown 6 | Unused |
| 0xD0 | 4 | `u32 LE` | Palette Index | Default palette index to use |
| 0xD4 | 4 | `u32 LE` | Runtime Data 4 | Runtime-only field |
| 0xD8 | 4 | `u32 LE` | Runtime Data 5 | Runtime-only field |
| 0xDC | 16 | `u8[16]` | Reserved | Four unused `u32` fields |

**FF8 version only (Version = 2):** An additional 4 bytes of padding follow at offset 0xEC before the palette table.

## Palette Table

Present only when `Has Palette` is non-zero. Contains `Palette Count * Colors Per Palette` color entries.

Each color is a Color (BGRA, 4 bytes). See [Index - Color BGRA](index.md#color-bgra-4-bytes).

The palettes are stored sequentially: all colors for palette 0 first, then palette 1, and so on.

## Pixel Data

The pixel data immediately follows the palette table (or the header, if no palette). The size in bytes depends on the pixel format and image dimensions:

| Pixel Format | Byte Size |
|-------------|-----------|
| PalettedHalfWidth (0) | Width * Height / 2 |
| Paletted (1) | Width * Height |
| BGR555 (2) | Width * Height * 2 |
| BGR888 (3) | Width * Height * 3 |
| BGRA8888 (4) | Width * Height * 4 |

See [Index - Pixel Formats](index.md#pixel-formats) for format details.

### Paletted Pixel Data

When the pixel format is Paletted (1) or PalettedHalfWidth (0), each byte (or nibble) is an index into the palette table. The palette must be applied to produce displayable colors.

For PalettedHalfWidth, each byte contains two 4-bit indices: the low nibble is the first pixel, the high nibble is the second pixel.

## Color Key Table

Present only when `Color Keys Flag` is non-zero. Contains `Palette Count` bytes, one per palette. The meaning of each byte is a per-palette color key enable flag.

## Quirks and Notes

- **Palette selection:** When a palette is present, the Lifestream parser applies the first palette (palette index 0) at load time. This may not be correct for all textures, as palette selection could be runtime-dependent.
- **FF8 compatibility:** The parser supports FF8 textures (version 2) which have an extra 4 bytes of padding after the header. FF7 textures always use version 1.
- **Runtime data fields:** Several header fields (Runtime Data 1-5) are placeholders for GPU runtime state and contain zeros in on-disk files.
- **Pixel format descriptor:** The bitmask/shift/bits fields (0x6C-0xB8) describe the channel layout for direct-color formats. For paletted formats these fields describe the palette entry format.

## Cross-References

- [RSD](rsd.md) -- references TEX files by name in `TEX[N]` entries
- [P](p.md) -- mesh geometry that textures are applied to
- [FLD](fld.md#section-8-background) -- background section also contains textures (embedded, not TEX files)
- [Index - Pixel Formats](index.md#pixel-formats) -- pixel format enum values and byte sizes
- [Index - Color BGRA](index.md#color-bgra-4-bytes) -- palette entry format

## Source Code

- Parser: [crates/lifestream-formats/src/tex.rs](../../crates/lifestream-formats/src/tex.rs)
- Engine usage: [crates/lifestream-field/src/field/model/mod.rs](../../crates/lifestream-field/src/model/mod.rs)
