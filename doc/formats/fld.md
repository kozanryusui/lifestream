# FLD Field File Format

**Extension:** none (files have no extension; identified by name from the map list)
**Type:** Binary, LZSS-compressed, multi-section
**Byte order:** Little-endian

## Overview

FLD files contain all the data for a single field map (a playable area other than the world map). Each file bundles background graphics, walkmesh geometry, camera definitions, model references, encounter tables, script logic, and other metadata into a single LZSS-compressed binary.

Field files are stored inside the `flevel.lgp` archive. The file name matches an entry in the game's map list. See [LGP](lgp.md) for the archive container format.

## Compression

The entire FLD file is LZSS-compressed. The compression scheme is described in [Index - LZSS Compression](index.md#lzss-compression). After decompression, the resulting byte stream contains the section table described below.

## Top-Level Structure

After decompression, the file starts with a section directory:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Magic | Always `0x0000` |
| 0x02 | 4 | `u32 LE` | Section Count | Number of sections (typically 9) |
| 0x06 | 4 * N | `u32 LE[N]` | Section Offsets | Absolute byte offsets to each section |

Each offset points to a section entry:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Length | Byte length of this section's data |
| 0x04 | Length | `u8[Length]` | Data | Section-specific binary data |

### Section Index

| Index | Name | Description |
|-------|------|-------------|
| 0 | [Script](#section-0-script) | Entity definitions, dialog text, sound/music references |
| 1 | [Camera](#section-1-camera) | Camera orientation and position data |
| 2 | [Model](#section-2-model) | Field model metadata and animation references |
| 3 | [Palette](#section-3-palette) | Color palettes for background textures |
| 4 | [Walkmesh](#section-4-walkmesh) | Navigation mesh triangles and connectivity |
| 5 | Tiles | (Section exists but is not used by the parser) |
| 6 | [Encounter](#section-6-encounter) | Random battle encounter configuration |
| 7 | [Map](#section-7-map) | Field metadata, exits, triggers, arrows |
| 8 | [Background](#section-8-background) | Background layer tiles and texture data |

---

## Section 0: Script

The script section contains entity definitions, dialog text, and sound/music (AKAO) entries. All offsets within this section are relative to the start of the section data.

### Script Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Magic | Always `0x0502` |
| 0x02 | 1 | `u8` | Entity Count | Number of scripted entities |
| 0x03 | 1 | `u8` | Model Count | Number of models referenced by scripts |
| 0x04 | 2 | `u16 LE` | Dialog Offset | Offset to the dialog section (relative to section start) |
| 0x06 | 2 | `u16 LE` | AKAO Count | Number of AKAO (sound/music) entries |
| 0x08 | 2 | `u16 LE` | Scale | Coordinate scale factor |
| 0x0A | 6 | `u8[6]` | Padding | Unused |
| 0x10 | 8 | `char[8]` | Creator | Null-padded creator tag |
| 0x18 | 8 | `char[8]` | Name | Null-padded field name identifier |

### Entity Names

Immediately after the header, `Entity Count` entity name entries follow:

| Size | Type | Field | Description |
|------|------|-------|-------------|
| 8 | `char[8]` | Entity Name | Null-padded entity name |

### AKAO Offsets

Next, `AKAO Count` offsets:

| Size | Type | Field | Description |
|------|------|-------|-------------|
| 4 | `u32 LE` | AKAO Offset | Offset to an AKAO entry (relative to section start) |

### Entity Script Offsets

For each entity, an array of 32 script offsets:

| Size | Type | Field | Description |
|------|------|-------|-------------|
| 64 | `u16 LE[32]` | Script Offsets | Offsets to each of the entity's 32 script slots |

Script offsets point into the raw script bytecode region that follows. The length of each script is determined by subtracting consecutive sorted offsets. Script bytecode is opaque binary data interpreted by the field VM.

### Dialog Sub-Section

At the Dialog Offset, the dialog data begins:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Dialog Count | Number of dialog strings |
| 0x02 | 2 * N | `u16 LE[N]` | Dialog Offsets | Offsets to each dialog string (relative to the Dialog Count field) |

Each dialog string is a sequence of FF7-encoded text bytes terminated by `0xFF`. See [Index - FF7 Text Encoding](index.md#ff7-text-encoding) for the character table and control codes.

### AKAO Entries

Each AKAO entry begins with a 4-byte magic identifying its type:

| Magic | Type | Description |
|-------|------|-------------|
| `AKAO` (0x4F414B41) | Sound/Music | Standard AKAO data |
| `KAO\0` | Sound/Music | Truncated variant |
| `AKA\0` | Sound/Music | Truncated variant |
| `0x0A000A12` | Tutorial | Tutorial script reference |

AKAO data block (after the magic):

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | ID | AKAO entry identifier |
| 0x02 | 2 | `u16 LE` | Length | Byte length of the data payload |
| 0x04 | 2 | `u16 LE` | Reverb Type | Reverb effect type |
| 0x06 | 1 | `u8` | Created Year | Creation timestamp: year |
| 0x07 | 1 | `u8` | Created Month | Creation timestamp: month |
| 0x08 | 1 | `u8` | Created Day | Creation timestamp: day |
| 0x09 | 1 | `u8` | Created Hour | Creation timestamp: hour |
| 0x0A | 1 | `u8` | Created Minute | Creation timestamp: minute |
| 0x0B | 1 | `u8` | Created Second | Creation timestamp: second |
| 0x0C | Length | `u8[Length]` | Data | AKAO payload |

**Quirk:** Some files have AKAO entries that are up to 4 bytes shorter than the claimed length. Parsers should handle truncated reads gracefully.

### Script Section Quirks

- **Malformed dialog offsets:** The field "nivgate" has a Dialog Offset pointing beyond the section boundary. The field "las4_42" has a Dialog Offset pointing to the AKAO section instead of actual dialog data, with an implausible dialog count (>1000).
- **Broken dialogs:** The field "life" claims to have one dialog, but the offset points into AKAO data. Parsing runs into EOF without finding a `0xFF` terminator.
- Parsers should treat these cases as zero dialogs rather than failing.

---

## Section 1: Camera

The camera section contains one or more camera definitions. There is no explicit count field -- cameras are read sequentially until the section data is exhausted.

### Camera Entry (38 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 6 | Vector3 i16 | Axis X | Camera X axis direction vector |
| 0x06 | 6 | Vector3 i16 | Axis Y | Camera Y axis direction vector |
| 0x0C | 6 | Vector3 i16 | Axis Z | Camera Z axis direction vector |
| 0x12 | 2 | `u8[2]` | Padding | Unused padding after Axis Z |
| 0x14 | 12 | Vector3 i32 | Position | Camera position in field coordinates |
| 0x20 | 4 | `u32 LE` | Magic | Always `0x00000000` |
| 0x24 | 2 | `u16 LE` | Focal Length | Camera focal length |

Total: 38 bytes per camera. The number of cameras is `section_length / 38`.

See [Index - Common Compound Types](index.md#common-compound-types) for Vector3 definitions.

---

## Section 2: Model

The model section defines the field models (player characters, NPCs) and their associated animation files.

### Model Section Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Magic | Always `0x0000` |
| 0x02 | 2 | `u16 LE` | Model Count | Number of model entries |
| 0x04 | 2 | `u16 LE` | Model Scale | Global coordinate scale applied to all models |

### Model Entry (variable length)

Repeated `Model Count` times:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Name Length | Byte length of the model name |
| 0x02 | Name Length | `char[N]` | Name | Model name identifier |
| +0 | 2 | `u16 LE` | Model Type | 0 = Player, 1 = NPC |
| +2 | 8 | `char[8]` | HRC Name | Null-padded [HRC](hrc.md) skeleton file name (without extension) |
| +10 | 4 | `char[4]` | Scale | Null-padded ASCII decimal string for per-model scale |
| +14 | 2 | `u16 LE` | Animation Count | Number of animation references |
| +16 | 30 | ModelLight[3] | Lights | Three light definitions (see below) |
| +46 | 3 | ModelColor | Global Color | RGB tint applied to the model (see below) |
| +49 | variable | AnimationName[N] | Animations | Animation name entries (see below) |

#### ModelLight (10 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 3 | ModelColor | Color | Light RGB color |
| 0x03 | 6 | Vector3 i16 | Position | Light position in model space |
| 0x09 | 1 | -- | -- | (implicit alignment byte from sequential reads) |

Note: Due to sequential binary reads without explicit padding, the exact byte alignment depends on the parser reading these fields contiguously.

#### ModelColor (3 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 1 | `u8` | R | Red channel (0-255) |
| 0x01 | 1 | `u8` | G | Green channel (0-255) |
| 0x02 | 1 | `u8` | B | Blue channel (0-255) |

**Quirk:** When rendering, the Lifestream engine multiplies all model color channel values by 2 for brightness correction.

#### AnimationName (variable length)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Name Length | Byte length of the animation name |
| 0x02 | Name Length | `char[N]` | Name | Animation file name (without extension, references an [A](a.md) file) |
| +0 | 2 | `u16 LE` | Unknown | Unknown field |

---

## Section 3: Palette

The palette section provides color lookup tables for background textures that use paletted pixel formats.

### Palette Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Length | Total byte length of palette data |
| 0x04 | 2 | `u16 LE` | Palette X | X coordinate (use unknown) |
| 0x06 | 2 | `u16 LE` | Palette Y | Y coordinate (use unknownl) |
| 0x08 | 2 | `u16 LE` | Colors Per Palette | Number of colors in each palette |
| 0x0A | 2 | `u16 LE` | Palette Count | Number of palettes |

### Palette Data

Immediately after the header, `Colors Per Palette * Palette Count` color entries follow. Each color is a `u16 LE` in **RGB555** format (see [Index - Color RGB555](index.md#color-rgb555-2-bytes)).

The colors are stored in palette order: all colors for palette 0 first, then palette 1, and so on.

### Palette Transparency

Palette transparency is controlled by per-palette flags stored in the [Background section](#section-8-background). When a palette has transparency enabled:

1. The original first color (index 0) is saved.
2. Any colors in the palette with value `0x0000` (black, fully transparent) are replaced with the saved original first color.
3. The first color slot is set to `0x0000` (fully transparent).

This ensures that palette index 0 is always transparent when the flag is set.

---

## Section 4: Walkmesh

The walkmesh defines the navigable floor geometry as a set of triangular sectors with connectivity information.

### Walkmesh Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Sector Count | Number of triangular sectors |

### Sector Triangles

`Sector Count` triangles follow, each a Triangle i16 (24 bytes). See [Index - Triangle i16](index.md#triangle-i16-24-bytes).

### Sector Connections

After all triangles, `Sector Count` connection arrays follow. Each connection array is 6 bytes:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Edge 0 Neighbor | Sector index of neighbor across edge 0, or `0xFFFF` if none |
| 0x02 | 2 | `u16 LE` | Edge 1 Neighbor | Sector index of neighbor across edge 1, or `0xFFFF` if none |
| 0x04 | 2 | `u16 LE` | Edge 2 Neighbor | Sector index of neighbor across edge 2, or `0xFFFF` if none |

---

## Section 6: Encounter

The encounter section defines two encounter tables for random battles on this field. Field scripts select table 0 or 1 with `BTLTB`.

### Encounter Tables

Two 24-byte encounter tables are stored back-to-back. Each table:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 1 | `u8` | Enabled | Bit `0x01` enables random battles with this table |
| 0x01 | 1 | `u8` | Encounter Rate | Danger divisor; higher values make battles rarer |
| 0x02 | 12 | `u8[12]` | Normal Encounters | 6 normal encounter entries (2 bytes each) |
| 0x0E | 8 | `u8[8]` | Special Encounters | 4 special encounter entries (2 bytes each) |
| 0x16 | 2 | `u8[2]` | Padding | Unused |

### Encounter Entry Encoding (2 bytes)

Each encounter entry is a packed `u16 LE` with a (first) low byte and a (second) high byte:

| Bits | Field | Description |
|------|-------|-------------|
| 0-9 | Encounter ID | Index into the scene/battle table (10 bits, mask `0x03FF`) |
| 10-15 | Probability | Relative probability weight (6 bits, upper bits of high byte) |

Extraction:
- `encounter_id = (low_byte | (high_byte << 8)) & 0x03FF`
- `probability = high_byte >> 2`

Probabilities are chances out of 64. Normal entries 1 to 5 use their own
probability; entry 6 is chosen when the roll exceeds the sum of entries 1 to 5,
so its probability field has no effect. Special entries with probability 0 never
occur.

### Special Encounter Types

The 4 special encounter slots have fixed types:

| Slot | Type | Description |
|------|------|-------------|
| 0 | Back Attack | Enemies attack from behind |
| 1 | Back Attack | Enemies attack from behind |
| 2 | Side Attack | Enemies attack from the side |
| 3 | Pincer Attack | Enemies attack from both sides |

---

## Section 7: Map

The map section contains field metadata, exits, triggers, and directional arrows.

### Map Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 9 | `char[9]` | Name | Null-padded field name |
| 0x09 | 1 | `u8` | Control Direction | Movement control orientation flags |
| 0x0A | 2 | `i16 LE` | Camera Focus Height | Default camera focus height |
| 0x0C | 8 | CameraRange | Camera Range | Camera movement boundary (see below) |
| 0x14 | 1 | `u8` | Camera Diagonal Restriction | Restricts normal follow-camera centers to a diagonal (`0`=none, `1`=top-left to bottom-right, `2`=bottom-left to top-right) |
| 0x15 | 1 | `u8` | Layer 2 (unused) | Unused |
| 0x16 | 1 | `u8` | Layer 3 (unused) | Unused |
| 0x17 | 1 | `u8` | Layer 4 (unused) | Unused |
| 0x18 | 2 | `u16 LE` | Layer 3 Width | Layer 3 width (informational) |
| 0x1A | 2 | `u16 LE` | Layer 3 Height | Layer 3 height (informational) |
| 0x1C | 2 | `u16 LE` | Layer 4 Width | Layer 4 width (informational) |
| 0x1E | 2 | `u16 LE` | Layer 4 Height | Layer 4 height (informational) |
| 0x20 | 2 | `u16 LE` | Layer 3 X Unknown | Unknown |
| 0x22 | 2 | `u16 LE` | Layer 3 Y Unknown | Unknown |
| 0x24 | 2 | `u16 LE` | Layer 4 X Unknown | Unknown |
| 0x26 | 2 | `u16 LE` | Layer 4 Y Unknown | Unknown |
| 0x28 | 2 | `u16 LE` | Layer 3 X Multiplier | Unknown |
| 0x2A | 2 | `u16 LE` | Layer 3 Y Multiplier | Unknown |
| 0x2C | 2 | `u16 LE` | Layer 4 X Multiplier | Unknown |
| 0x2E | 2 | `u16 LE` | Layer 4 Y Multiplier | Unknown |
| 0x30 | 8 | `u8[8]` | Padding | Unused |

#### CameraRange (8 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `i16 LE` | Left | Left camera boundary |
| 0x02 | 2 | `i16 LE` | Top | Top camera boundary |
| 0x04 | 2 | `i16 LE` | Right | Right camera boundary |
| 0x06 | 2 | `i16 LE` | Bottom | Bottom camera boundary |

### Exits (12 entries, fixed)

After the header, exactly 12 exit entries follow. Unused entries have `Destination Field ID = 0x7FFF`.

#### Exit Entry (24 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 6 | Vector3 i16 | Trigger Line Start | Start point of the exit trigger line |
| 0x06 | 6 | Vector3 i16 | Trigger Line End | End point of the exit trigger line |
| 0x0C | 2 | `i16 LE` | Destination X | Spawn X coordinate in the target field |
| 0x0E | 2 | `i16 LE` | Destination Y | Spawn Y coordinate in the target field |
| 0x10 | 2 | `u16 LE` | Destination Walkmesh ID | Walkmesh triangle id used to project the spawn height |
| 0x12 | 2 | `u16 LE` | Destination Field ID | Index of the target field in the map list |
| 0x14 | 1 | `u8` | Destination Orientation | Player facing direction at the target |
| 0x15 | 3 | `u8[3]` | Padding | Unused |

### Triggers (12 entries, fixed)

After exits, exactly 12 trigger entries follow. Unused entries have `Register Index = 0xFF`.

#### Trigger Entry (16 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 6 | Vector3 i16 | Trigger Line Start | Start point of the trigger line |
| 0x06 | 6 | Vector3 i16 | Trigger Line End | End point of the trigger line |
| 0x0C | 1 | `u8` | Register Index | Script register index for trigger state |
| 0x0D | 1 | `u8` | Register Bit | Bit within the register |
| 0x0E | 1 | `u8` | Behavior | Trigger behavior mode (see enum below) |
| 0x0F | 1 | `u8` | Sound ID | Sound effect to play |

#### Trigger Behavior Enum

| Value | Name | Description |
|-------|------|-------------|
| 0 | SetOnActivate | Set the background-state bit while the player activates the line |
| 1 | ClearOnActivate | Clear the background-state bit while the player activates the line |
| 2 | SetOnActivateClearAway | Set the bit while active and clear it while away |
| 3 | ClearOnActivateSetAway | Clear the bit while active and set it while away |
| 4 | SetOnActivateClearAwayOnNegativeSide | Set the bit while active and clear it while away on the non-positive side of the line |
| 5 | ClearOnActivateSetAwayOnNegativeSide | Clear the bit while active and set it while away on the non-positive side of the line |

### Show Arrow Flags

After triggers, 12 bytes of arrow visibility flags (one per arrow slot):

| Size | Type | Description |
|------|------|-------------|
| 12 | `u8[12]` | Per-arrow visibility flag (non-zero = show) |

**Quirk:** Some fields are missing this array entirely. Parsers should handle a short read gracefully.

### Arrows (12 entries, fixed)

After the show-arrow flags, exactly 12 arrow entries follow. Unused arrows have `Arrow Type = 0` (Disabled).

#### Arrow Entry (16 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 12 | Vector3 i32 | Position | Arrow position in field coordinates |
| 0x0C | 4 | `u32 LE` | Arrow Type | 0 = Disabled, 1 = Red, 2 = Green |

**Quirk:** Some fields are missing the arrow array entirely. Parsers should handle a short read gracefully.

---

## Section 8: Background

The background section contains the pre-rendered background image data as tiled layers with associated textures.

### Background Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Magic | Always `0x0000` |
| 0x02 | 2 | `u16 LE` | Pixel Format | Default pixel format (see [Index - Pixel Formats](index.md#pixel-formats)) |
| 0x04 | 1 | `u8` | Enabled | Non-zero if background is active |

### Palette Transparency Flags

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x05 | 7 | `char[7]` | Magic | Always `PALETTE` (ASCII) |
| 0x0C | 20 | `u8[20]` | Transparency Flags | Per-palette transparency enable (0 = disabled, 1 = enabled) |

These flags control the palette transparency swap described in [Section 3: Palette](#section-3-palette).

### Background Layer (Layer 0)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| +0 | 4 | `char[4]` | Magic | Always `\0\0\0\0BACK` (4 null bytes followed by `BACK`) |
| +8 | 2 | `u16 LE` | Width | Layer width in pixels |
| +10 | 2 | `u16 LE` | Height | Layer height in pixels |
| +12 | 2 | `u16 LE` | Tile Count | Number of tiles in this layer |
| +14 | 2 | `u16 LE` | Enabled | Non-zero if enabled |
| +16 | 4 | `u32 LE` | Magic | Always `0x00000000` |
| +20 | 52 * N | Tile[N] | Tiles | Background tiles (see Tile structure below) |

**Quirk:** The Width and Height fields in layer metadata are not always accurate. Actual layer dimensions should be computed from the tile positions.

### Layer 1 (optional)

After the background layer, a flag byte indicates whether Layer 1 exists:

| Size | Type | Description |
|------|------|-------------|
| 1 | `u8` | Non-zero if Layer 1 is present |

If present:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Width | Layer width |
| 0x02 | 2 | `u16 LE` | Height | Layer height |
| 0x04 | 2 | `u16 LE` | Tile Count | Number of tiles |
| 0x06 | 2 | `u16 LE` | Paletted Index Min | Min tile index for paletted rendering |
| 0x08 | 2 | `u16 LE` | Paletted Index Max | Max tile index for paletted rendering |
| 0x0A | 2 | `u16 LE` | Paletted Transparent Index Min | Min tile index for transparent paletted rendering |
| 0x0C | 2 | `u16 LE` | Paletted Transparent Index Max | Max tile index for transparent paletted rendering |
| 0x0E | 2 | `u16 LE` | Direct Index Min | Min tile index for direct-color rendering |
| 0x10 | 2 | `u16 LE` | Direct Index Max | Max tile index for direct-color rendering |
| 0x12 | 2 | `u16 LE` | Direct Transparent Index Min | Min tile index for transparent direct-color rendering |
| 0x14 | 2 | `u16 LE` | Direct Transparent Index Max | Max tile index for transparent direct-color rendering |
| 0x16 | 4 | `u32 LE` | Magic | Always `0x00000000` |
| 0x1A | 52 * N | Tile[N] | Tiles | Layer 1 tiles |

### Layer 2 (optional)

Flag byte, then if present:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Width | Layer width |
| 0x02 | 2 | `u16 LE` | Height | Layer height |
| 0x04 | 2 | `u16 LE` | Tile Count | Number of tiles |
| 0x06 | 14 | `u8[14]` | Padding | Always zeros |
| 0x14 | 52 * N | Tile[N] | Tiles | Layer 2 tiles |

### Layer 3 (optional)

Flag byte, then if present:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Width | Layer width |
| 0x02 | 2 | `u16 LE` | Height | Layer height |
| 0x04 | 2 | `u16 LE` | Tile Count | Number of tiles |
| 0x06 | 2 | `u16 LE` | Padding | Always `0x0000` |
| 0x08 | 2 | `u16 LE` | Paletted Blending Index Min | Min tile index for paletted blending |
| 0x0A | 2 | `u16 LE` | Paletted Blending Index Max | Max tile index for paletted blending |
| 0x0C | 2 | `u16 LE` | Direct Blending Index Min | Min tile index for direct-color blending |
| 0x0E | 2 | `u16 LE` | Direct Blending Index Max | Max tile index for direct-color blending |
| 0x10 | 4 | `u32 LE` | Magic | Always `0x00000000` |
| 0x14 | 52 * N | Tile[N] | Tiles | Layer 3 tiles |

### Tile Structure (52 bytes)

Each tile describes a texture source coordinate, layer position, palette, visibility rule, and renderer metadata. Tile dimensions are layer-derived in the inspected PC renderer paths: layers 0 and 1 use `0x10` by `0x10`, and layers 2 and 3 use `0x20` by `0x20`.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `i16 LE` | Position X | Tile destination X on the layer |
| 0x02 | 2 | `i16 LE` | Position Y | Tile destination Y on the layer |
| 0x04 | 2 | `i16 LE` | Unknown 1 | Reserved |
| 0x06 | 2 | `i16 LE` | Unknown 2 | Reserved |
| 0x08 | 2 | `u16 LE` | Source X | Source texture X coordinate |
| 0x0A | 2 | `u16 LE` | Source Y | Source texture Y coordinate |
| 0x0C | 2 | `u16 LE` | Source X 2 | Secondary source X coordinate |
| 0x0E | 2 | `u16 LE` | Source Y 2 | Secondary source Y coordinate |
| 0x10 | 2 | `u16 LE` | Unused Width | Runtime word at `+0x2c`; preserved but not used as texture-window width |
| 0x12 | 2 | `u16 LE` | Unused Height | Runtime word at `+0x2e`; preserved but not used as texture-window height |
| 0x14 | 2 | `u16 LE` | Palette Index | Index into the palette table |
| 0x16 | 2 | `u16 LE` | Z Order | Depth sorting order |
| 0x18 | 1 | `u8` | Visibility Register Index | Script register index controlling visibility |
| 0x19 | 1 | `u8` | Visibility Bitmask | Bitmask within the register |
| 0x1A | 2 | `u16 LE` | Blend Enabled | Non-zero if blending is active |
| 0x1C | 2 | `u16 LE` | Blend Mode | Blend mode enum (see below) |
| 0x1E | 2 | `u16 LE` | Texture Index | Primary texture index |
| 0x20 | 2 | `u16 LE` | Texture Index 2 | Secondary texture index |
| 0x22 | 2 | `u16 LE` | Pixel Format | Pixel format for this tile's texture |
| 0x24 | 4 | `u32 LE` | ID 2 | Unknown identifier |
| 0x28 | 12 | `u8[12]` | Unknown 3 | Reserved |

#### Tile Blend Mode Enum

| Value | Name | Description |
|-------|------|-------------|
| 0 | Blend | Standard alpha blending |
| 1 | Add | Additive blending |
| 2 | Subtract | Subtractive blending |
| 3 | AddQuarter | Quarter-strength additive blending |
| 0xFFFF | None | No blending |

Values 34, 60, and 349 have been observed but their meaning is unknown.

**Quirk:** In the Lifestream engine, additive blend mode tiles are converted to alpha blending for rendering.

### Texture Entries

After all layers:

| Size | Type | Field | Description |
|------|------|-------|-------------|
| 7 | `char[7]` | Magic | Always `TEXTURE` (ASCII) |

Followed by exactly 42 texture entries:

#### Texture Entry

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Enabled | Non-zero if this texture slot contains data |

If enabled:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Big | Non-zero if texture is large |
| 0x02 | 2 | `u16 LE` | Pixel Format | Pixel format of the texture data |
| 0x04 | variable | `u8[N]` | Pixel Data | Raw pixel data for a 256x256 texture |

The pixel data size depends on the pixel format: for a 256x256 texture, that is 65536 pixels. See [Index - Pixel Formats](index.md#pixel-formats) for the byte size per format.

After all 42 texture entries:

| Size | Type | Description |
|------|------|-------------|
| 3 | `char[3]` | End magic: always `END` (ASCII) |

---

## Quirks and Notes

- **LZSS compression:** The 4-byte prefix before the LZSS stream is typically the uncompressed size but is ignored by the decompressor.
- **Layer dimensions:** The Width/Height fields in layer headers are informational and may not match the actual bounding box of the tiles. Calculate dimensions from tile positions for accuracy.
- **Palette transparency:** See [Section 3: Palette](#section-3-palette) for the color swap behavior.
- **Coordinate system:** The original game uses a coordinate system where Y increases downward. The Lifestream engine inverts Y and Z to match Bevy's coordinate system.

## Cross-References

- [Index - Shared Conventions](index.md) -- byte order, common types, pixel formats, LZSS, text encoding
- [LGP](lgp.md) -- FLD files are stored in `flevel.lgp`
- [HRC](hrc.md) -- skeleton files referenced by the model section
- [A](a.md) -- animation files referenced by the model section
- [RSD](rsd.md) -- resource descriptors referenced by HRC joints
- [P](p.md) -- mesh geometry referenced by RSD files
- [TEX](tex.md) -- textures referenced by RSD files

## Source Code

- Parser: [crates/lifestream-formats/src/fld/mod.rs](../../crates/lifestream-formats/src/fld/mod.rs)
- Background: [crates/lifestream-formats/src/fld/background.rs](../../crates/lifestream-formats/src/fld/background.rs)
- Camera: [crates/lifestream-formats/src/fld/camera.rs](../../crates/lifestream-formats/src/fld/camera.rs)
- Encounter: [crates/lifestream-formats/src/fld/encounter.rs](../../crates/lifestream-formats/src/fld/encounter.rs)
- Map: [crates/lifestream-formats/src/fld/map.rs](../../crates/lifestream-formats/src/fld/map.rs)
- Model: [crates/lifestream-formats/src/fld/model.rs](../../crates/lifestream-formats/src/fld/model.rs)
- Palette: [crates/lifestream-formats/src/fld/palette.rs](../../crates/lifestream-formats/src/fld/palette.rs)
- Script: [crates/lifestream-formats/src/fld/script.rs](../../crates/lifestream-formats/src/fld/script.rs)
- Walkmesh: [crates/lifestream-formats/src/fld/walkmesh.rs](../../crates/lifestream-formats/src/fld/walkmesh.rs)
- Engine usage (background): [crates/lifestream-field/src/field/background/](../../crates/lifestream-field/src/background)
- Engine usage (camera): [crates/lifestream-field/src/field/camera/](../../crates/lifestream-field/src/camera)
- Engine usage (model): [crates/lifestream-field/src/field/model/](../../crates/lifestream-field/src/model)
