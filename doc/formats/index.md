# FF7 File Format Documentation

This directory contains documentation for each Final Fantasy 7 file format implemented in the Lifestream project. Each document describes the binary or text layout of a format in enough detail to write a parser from scratch.

## Documented Formats

| Format | Type | Extension | Description |
|--------|------|-----------|-------------|
| [LGP](lgp.md) | Binary archive | `.lgp` | Archive container that bundles game assets |
| [FLD](fld.md) | Binary (LZSS-compressed) | none | Field map file with background, walkmesh, scripts, camera, models, encounters |
| [HRC](hrc.md) | Text (line-based) | `.hrc` | Skeleton/joint hierarchy for field models |
| [RSD](rsd.md) | Text (key=value) | `.rsd` | Resource descriptor linking a model to its mesh and textures |
| [A](a.md) | Binary | `.a` | Animation keyframes for field model skeletons |
| [P](p.md) | Binary | `.p`, `.pNN` | Polygon mesh geometry and materials |
| [TEX](tex.md) | Binary | `.tex` | Texture image with optional palette |

## Shared Conventions

All conventions below apply to every binary format unless stated otherwise.

### Byte Order

All multi-byte integers and floats are stored in **little-endian** byte order.

### Null-Terminated Strings

Strings in binary formats are stored as fixed-width byte arrays, padded with `0x00` bytes. The meaningful content ends at the first `0x00` byte.

### Common Primitive Types

| Notation | Size (bytes) | Description |
|----------|--------------|-------------|
| `u8` | 1 | Unsigned 8-bit integer |
| `i8` | 1 | Signed 8-bit integer |
| `u16 LE` | 2 | Unsigned 16-bit integer, little-endian |
| `i16 LE` | 2 | Signed 16-bit integer, little-endian |
| `u32 LE` | 4 | Unsigned 32-bit integer, little-endian |
| `i32 LE` | 4 | Signed 32-bit integer, little-endian |
| `f32 LE` | 4 | IEEE 754 single-precision float, little-endian |
| `char[N]` | N | Fixed-width byte array, null-padded |

### Common Compound Types

These byte sequences appear in multiple formats. They are always laid out exactly as shown.

#### Color (BGRA, 4 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 1 | `u8` | Blue | Blue channel (0-255) |
| 0x01 | 1 | `u8` | Green | Green channel (0-255) |
| 0x02 | 1 | `u8` | Red | Red channel (0-255) |
| 0x03 | 1 | `u8` | Alpha | Alpha channel (0-255, 255 = opaque) |

Used in: [P](p.md), [TEX](tex.md), [FLD](fld.md) palette section.

#### Color (RGB555, 2 bytes)

A 16-bit color packed into a `u16 LE`. Used by the [FLD](fld.md) palette section.

```
Bit layout:  [15] [14..10] [9..5] [4..0]
              unused  blue   green   red
```

Each channel stores 5 bits (0-31). To convert to 8-bit, expand with: `value8 = (value5 << 3) | (value5 >> 2)`.

A raw value of `0x0000` is treated as fully transparent (alpha = 0). All other values have alpha = 255.

#### Vector3 i16 (6 bytes)

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 2 | `i16 LE` | X |
| 0x02 | 2 | `i16 LE` | Y |
| 0x04 | 2 | `i16 LE` | Z |

Used in: [FLD](fld.md) camera, walkmesh, map, model sections.

#### Vector3 i16 Aligned (8 bytes)

Same as Vector3 i16 but with 2 bytes of padding after Z.

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 2 | `i16 LE` | X |
| 0x02 | 2 | `i16 LE` | Y |
| 0x04 | 2 | `i16 LE` | Z |
| 0x06 | 2 | -- | Padding (unused) |

Used in: [FLD](fld.md) walkmesh triangles.

#### Vector3 i32 (12 bytes)

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 4 | `i32 LE` | X |
| 0x04 | 4 | `i32 LE` | Y |
| 0x08 | 4 | `i32 LE` | Z |

Used in: [FLD](fld.md) camera positions, map arrows.

#### Vector3 f32 (12 bytes)

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 4 | `f32 LE` | X |
| 0x04 | 4 | `f32 LE` | Y |
| 0x08 | 4 | `f32 LE` | Z |

Used in: [P](p.md) vertices/normals, [A](a.md) translations.

#### Rotation f32 (12 bytes)

Three Euler angles stored as `f32 LE` values in degrees:

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 4 | `f32 LE` | Angle A |
| 0x04 | 4 | `f32 LE` | Angle B |
| 0x08 | 4 | `f32 LE` | Angle C |

The mapping of A/B/C to X/Y/Z axes depends on the rotation order defined in the [A](a.md) file header.

#### Coordinate f32 (8 bytes)

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 4 | `f32 LE` | X |
| 0x04 | 4 | `f32 LE` | Y |

Used in: [P](p.md) UV coordinates.

#### Triangle i16 (24 bytes)

Three Vector3 i16 Aligned vertices forming a triangle.

| Offset | Size | Type | Field |
|--------|------|------|-------|
| 0x00 | 8 | Vector3 i16 Aligned | Vertex 0 |
| 0x08 | 8 | Vector3 i16 Aligned | Vertex 1 |
| 0x10 | 8 | Vector3 i16 Aligned | Vertex 2 |

Used in: [FLD](fld.md) walkmesh sectors.

### Pixel Formats

Several formats store pixel data in one of the following encodings. The pixel format is identified by a `u16 LE` enum value.

| Value | Name | Bits/Pixel | Description |
|-------|------|------------|-------------|
| 0 | PalettedHalfWidth | 4 | Two palette indices per byte (low nibble first, high nibble second) |
| 1 | Paletted | 8 | One palette index per byte |
| 2 | BGR555 | 16 | 16-bit color, 5 bits per channel, see Color RGB555 above |
| 3 | BGR888 | 24 | 3 bytes per pixel in B, G, R order |
| 4 | BGRA8888 | 32 | 4 bytes per pixel in B, G, R, A order (same layout as Color BGRA) |

The byte count for a pixel buffer of `N` pixels is:

| Format | Bytes |
|--------|-------|
| PalettedHalfWidth | N / 2 |
| Paletted | N |
| BGR555 | N * 2 |
| BGR888 | N * 3 |
| BGRA8888 | N * 4 |

### LZSS Compression

The [FLD](fld.md) format stores its data LZSS-compressed. The compressed stream starts with a 4-byte header (ignored by the decompressor) followed by the compressed payload.

**Decompression algorithm:**

1. Initialize a 4096-byte ring buffer filled with zeros. Set the write position to `0xFEE`.
2. Read one **control byte** from the input.
3. For each bit in the control byte (bit 0 first, bit 7 last):
   - If the bit is **1** (literal): read one byte, write it to the output and the ring buffer.
   - If the bit is **0** (reference): read two bytes `A` and `B`.
     - Offset into ring buffer: `A | ((B & 0xF0) << 4)`
     - Length to copy: `(B & 0x0F) + 3`
     - Copy `length` bytes from the ring buffer at the computed offset to both the output and the ring buffer. The ring buffer read position advances and wraps at 4096.
4. Repeat from step 2 until input is exhausted.

### FF7 Text Encoding

FF7 uses a custom single-byte character encoding for text strings. Bytes `0x00`-`0xD3` map to printable characters (see table below). Bytes above `0xD3` are control codes.

**Character table (bytes 0x00 - 0x5E):**

| Byte | Char | Byte | Char | Byte | Char | Byte | Char |
|------|------|------|------|------|------|------|------|
| 0x00 | (space) | 0x10 | 0 | 0x20 | @ | 0x30 | P |
| 0x01 | ! | 0x11 | 1 | 0x21 | A | 0x31 | Q |
| 0x02 | " | 0x12 | 2 | 0x22 | B | 0x32 | R |
| 0x03 | # | 0x13 | 3 | 0x23 | C | 0x33 | S |
| 0x04 | $ | 0x14 | 4 | 0x24 | D | 0x34 | T |
| 0x05 | % | 0x15 | 5 | 0x25 | E | 0x35 | U |
| 0x06 | & | 0x16 | 6 | 0x26 | F | 0x36 | V |
| 0x07 | ' | 0x17 | 7 | 0x27 | G | 0x37 | W |
| 0x08 | ( | 0x18 | 8 | 0x28 | H | 0x38 | X |
| 0x09 | ) | 0x19 | 9 | 0x29 | I | 0x39 | Y |
| 0x0A | * | 0x1A | : | 0x2A | J | 0x3A | Z |
| 0x0B | + | 0x1B | ; | 0x2B | K | 0x3B | [ |
| 0x0C | , | 0x1C | < | 0x2C | L | 0x3C | \ |
| 0x0D | - | 0x1D | = | 0x2D | M | 0x3D | ] |
| 0x0E | . | 0x1E | > | 0x2E | N | 0x3E | ^ |
| 0x0F | / | 0x1F | ? | 0x2F | O | 0x3F | _ |

| Byte | Char | Byte | Char |
|------|------|------|------|
| 0x40 | ` | 0x50 | p |
| 0x41 | a | 0x51 | q |
| 0x42 | b | 0x52 | r |
| 0x43 | c | 0x53 | s |
| 0x44 | d | 0x54 | t |
| 0x45 | e | 0x55 | u |
| 0x46 | f | 0x56 | v |
| 0x47 | g | 0x57 | w |
| 0x48 | h | 0x58 | x |
| 0x49 | i | 0x59 | y |
| 0x4A | j | 0x5A | z |
| 0x4B | k | 0x5B | { |
| 0x4C | l | 0x5C | (empty) |
| 0x4D | m | 0x5D | } |
| 0x4E | n | 0x5E | ~ |
| 0x4F | o | | |

Bytes `0x5F`-`0xD3` map to extended/accented characters (e.g. `0x60` = A-umlaut, `0x61` = A-acute, etc.). See the source at [crates/lifestream-formats/src/common/text.rs](../../crates/lifestream-formats/src/common/text/mod.rs) for the full mapping.

**Field text control codes (bytes 0xE0+):**

| Byte(s) | Name | Description |
|---------|------|-------------|
| `0xE0` | TabWide | Wide horizontal tab |
| `0xE1` | Tab | Narrow horizontal tab |
| `0xE7` | EndOfLine | Line break |
| `0xE8` | ClearWindow | Clear the text window |
| `0xE9` | ClearWindow | Clear the text window (alternate) |
| `0xEA` | NameCharacter(0) | Insert character 0's name (Cloud) |
| `0xEB` | NameCharacter(1) | Insert character 1's name (Barret) |
| `0xEC` | NameCharacter(2) | Insert character 2's name (Tifa) |
| `0xED` | NameCharacter(3) | Insert character 3's name (Aerith) |
| `0xEE` | NameCharacter(4) | Insert character 4's name (Red XIII) |
| `0xEF` | NameCharacter(5) | Insert character 5's name (Yuffie) |
| `0xF0` | NameCharacter(6) | Insert character 6's name (Cait Sith) |
| `0xF1` | NameCharacter(7) | Insert character 7's name (Vincent) |
| `0xF2` | NameCharacter(8) | Insert character 8's name (Cid) |
| `0xF3` | PartyCharacterName(0) | Insert party slot 0's character name |
| `0xF4` | PartyCharacterName(1) | Insert party slot 1's character name |
| `0xF5` | PartyCharacterName(2) | Insert party slot 2's character name |
| `0xFE 0xD2` | TextColor(Grey) | Set text color to grey |
| `0xFE 0xD3` | TextColor(Blue) | Set text color to blue |
| `0xFE 0xD4` | TextColor(Red) | Set text color to red |
| `0xFE 0xD5` | TextColor(Purple) | Set text color to purple |
| `0xFE 0xD6` | TextColor(Green) | Set text color to green |
| `0xFE 0xD7` | TextColor(Cyan) | Set text color to cyan |
| `0xFE 0xD8` | TextColor(Yellow) | Set text color to yellow |
| `0xFE 0xD9` | TextColor(White) | Set text color to white |
| `0xFE 0xDA` | TextColor(Flash) | Set text to flashing |
| `0xFE 0xDB` | TextColor(Rainbow) | Set text to rainbow |
| `0xFE 0xDC <t>` | WaitForOk(t) | Wait for OK button, timeout after `t` frames |
| `0xFE 0xDD <t>` | Wait(t) | Pause for `t` frames |
| `0xFF` | Terminator | End of text string |

**Battle text control codes (differences from field):**

| Byte(s) | Name | Description |
|---------|------|-------------|
| `0xEA` | NameCharacterBattle | Insert the acting character's name |
| `0xEB` | NameItem | Insert the used item's name |
| `0xEC` | Number | Insert a number |
| `0xED` | NameTarget | Insert the target's name |
| `0xEE` | NameUsedSkill | Insert the used skill's name |
| `0xEF` | NameTargetLetter | Insert the target's letter designation |
| `0xF0` | NameWeakElement | Insert the element the target is weak to |
| `0xF8 <p>` | WindowColor(p) | Set window color (0x02 = red) |
| `0xF9 <p>` | Compression(p) | Back-reference for text compression |

In battle text, all control codes in the range `0xE0`-`0xF7` are followed by two padding bytes (`0xFF 0xFF`) that must be skipped.

## Source Code

- Parser implementations: [crates/lifestream-formats/src/](../../crates/lifestream-formats/src/)
- Shared utilities: [crates/lifestream-formats/src/common/](../../crates/lifestream-formats/src/common/)
- Game engine usage: [crates/lifestream-field/src/field/](../../crates/lifestream-field/src)
