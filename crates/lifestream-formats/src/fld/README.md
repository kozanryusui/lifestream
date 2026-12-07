# crates/lifestream-formats/src/fld

Parser for FF7 field files — the primary container format for explorable locations.

## Overview

A field file (e.g. `md1stin` for the Sector 1 reactor opening) is an LZSS-compressed binary blob. Once decompressed, it contains a section table followed by 9 independently-parseable data sections.

The module has two layers:

- `FieldFile` in `container.rs` is the lossless layer. Each section type reads and writes every byte, and writing a `FieldFile` reproduces the decompressed stock file exactly. Compilers and editors use it.
- `FLD` in `mod.rs` is the consumer view for the engine. It converts a `FieldFile`: it filters unused table slots, decodes palette colors, and applies palette transparency.

## Section layout

| Index | Name | Module | Public types | Description |
|-------|------|--------|-------------|-------------|
| 0 | Script | `script.rs` | `Entity`, `AkaoEntry`, `Akao` | Named entities with 32 script entry offsets into a shared script bytecode arena, plus dialog text and parsed AKAO sound entries |
| 1 | Camera | `camera.rs` | `Camera`, `CameraSection` | Camera records with 3-axis orientation, field-space origin, logical screen offsets from the centered projection, and focal length |
| 2 | Model | `model.rs` | `ModelColor`, `ModelData`, `ModelSection` | Field model list with HRC references, raw decimal-text per-model Q4.12 scale values, an unused global scale value, directional lights, ambient color floor, and animation names |
| 3 | Palette | `palette.rs` | `PaletteSection` | Raw RGB555 palette rows for paletted background textures; the consumer conversion exposes raw `0x8000` entries as visible near-black |
| 4 | Walkmesh | `walkmesh.rs` | `Sector`, `WalkmeshSection` | Navigation mesh triangles with per-edge neighbor connectivity |
| 5 | Legacy tiles | `tiles.rs` | `LegacyTiles`, `LegacyTileSection`, `TileRun` | Compact tile tables that the PC game loads but does not draw; kept for lossless writing |
| 6 | Encounter | `encounter.rs` | `EncounterSection`, `EncounterTable` | Random battle encounter tables with probability weights |
| 7 | Map | `map.rs` | `MapSection`, `Exit`, `Trigger`, `Arrow`, `ArrowPosition`, `CameraRange`, `CameraDiagonalRestriction`, `TriggerBehavior`, `BackgroundTriggerSound` | Field name, raw exit slots, exit-arrow visibility bytes, background trigger lines, raw map-arrow slots, filtered exits and arrows, camera bounds, diagonal camera-window restriction, and control direction |
| 8 | Background | `background.rs` | `Layer`, `Tile`, `Texture`, `TileBlendMode` | Up to 4 background layers, 42 texture pages (256x256), alternate texture-page selectors, tile blend/conversion selectors, unused runtime words, serialized raw depth fields, and normalized source-coordinate fields. |

## Post-parse processing

Malformed LZSS streams fail before section parsing or editable-field mutation.
`FieldFile` rejects data its writer cannot reproduce, such as nonzero padding
or a section that does not consume its payload.
Script-arena lengths use checked subtraction. Entity entrypoints outside the
arena remain absent; valid offset zero remains distinct from invalid input.

When `FLD::from_file` converts a `FieldFile`, it applies palette transparency: when a palette's transparency flag is enabled, the first color entry becomes fully transparent (`Color::default()`) and all previously-zero pixels adopt the original first color. Field palette parsing keeps raw `0x8000` as visible near-black `(1, 1, 1, 255)` instead of exact black.

## Key types re-exported from `fld/`

- [`EditableField`](./edit.rs) preserves decompressed section bytes while locating, verifying, and changing existing AKAO song identifiers.

The parent `mod.rs` re-exports these field types:

- `FLD` — the top-level field
- `AkaoEntry`, `Akao` — script-section AKAO headers and payload blobs
- dialog text entries from the script section are also exposed through `FLD.dialogs` for VM-owned UI state such as map-name selection
- script dialog tables decode raw count `0x0000` as 256 entries when the first text offset is `0x0202`, because `0x0202 = 2 + 256 * 2`
- `MODEL_FPS` — animation frame rate constant (30.0)
- `Layer`, `Tile`, `Texture`, `TileBlendMode` — background rendering
- `Camera`, `CameraSection` — raw field camera records. The PC field runtime loads record 0 and keeps viewport motion in the map section.
- `CameraDiagonalRestriction` — section-7 byte `+0x14`, which restricts normal follow-camera window centers to a map diagonal when nonzero.
- `ModelColor`, `ModelData`, `ModelSection` — model metadata and RGB lighting colors
- `FLD.raw_exits`, `FLD.exit_arrow_visibility`, and `FLD.raw_arrows` preserve the serialized 12-slot helper tables used by field overlay rendering. Map-arrow positions use signed 16-bit native field coordinates with padding after each component, while `FLD.exits` and `FLD.arrows` remain filtered convenience lists.

## Background texture decoding

- `background::Texture` stores encoded pixel bytes as `PixelData` plus `PixelFormat`.
- Indexed textures are decoded with an explicit palette via `Texture::apply_palette(...)`.
- Direct-color textures are decoded through `PixelData::decode_rgba(...)` with dimension checks.
- Conversion failures return typed errors from `common::image::PixelDataError`.
- `Tile::unused_width` and `Tile::unused_height` preserve serialized words that the PC field renderer does not use as texture-window dimensions; `Texture::big` selects the drawn quad size.

## Editable music references

- `EditableField` exposes AKAO music references as zero-based `music.idx` song IDs.
- AKAO headers store these references one greater than the corresponding `music.idx` ID.
- Mutation verifies the stored header value before changing the field bytes.
