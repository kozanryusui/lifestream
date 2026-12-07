## Purpose

- Render field backgrounds from tile data in Bevy.
- Keep background placement aligned with field camera scaling and the fixed field camera transform.
- Resolve background palette changes on the GPU for paletted tiles.

## Responsibilities

- Build field background layers from textures, palettes, and tile geometry.
- Render depth, blending, parallax, and script-controlled presentation.
- Combine script, movie, and debug visibility without losing their independent state.
- Own background resources and entities for the loaded field.

## Key Files

- `mod.rs`: Registers background systems and orders fixed-frame movie visibility after movie completion cleanup.
- `base.rs`: Creates the base background mesh, owns the base image asset, applies movie/debug visibility, and recomposes the stamped regions of tiles whose visibility changed.
- `compose.rs`: Applies layer 0 tile-count quirks, computes layer 0 bounds, composes tagged hybrid pixels, and restores and restamps changed regions of the base image with the visible layer 1 cutout pixels.
- `material.rs`: Registers the custom background material, defines typed material and tile-data parameters, converts field-space rectangles, texture-space rectangles, color selectors, and submitted transformed renderer depth into shader tile-data rows, and provides the material-refresh helper used after image-data writes.
- `field_background_material.wesl`: Reconstructs field-space tile corners from tile-data rows, writes reverse-Z depth from submitted transformed renderer depth, loads source-rectangle texels, resolves paletted texture pixels through the active palette texture, and emits direct RGB pixels from tagged hybrid textures.
- `palette.rs`: Creates the active palette texture and uploads changed palette rows for background materials.
- `parallax.rs`: Runtime parallax scrolling state and tile-data texture updates for layers 2 and 3.
- `visibility.rs`: Applies field background-state and movie-composition messages to tile visibility and combines the computed result with debug and movie hide overrides.
- `tile.rs`: Uploads overlay texture pages once, applies layer 0 and layer 1 offscreen-placement skips, creates non-rendered layer 0 tile metadata entities, creates per-tile entities for overlay layers, stores depth metadata for debug overlays, stores stamp-only CPU source data on layer 1 cutout tiles, uses an overlay mesh across render groups, shares material assets by texture page and render alpha mode, and writes the field-space, source-rectangle, color, and submitted-depth tile-data rows that drive the background shader. Source rectangles are loaded with `textureLoad` to avoid sampling adjacent tile data in the page. Places overlay meshes by inverting transformed renderer depth into Bevy camera-depth units after sprite-id conversion or layer 1 renderer-depth processing.
- `texture.rs`: Converts raw field texture data into page-sized indexed and RGBA formats, owns the load-scoped decoded texture resource, preserves direct-color alpha from `PixelData::decode_rgba`, and extracts source windows for CPU base-image composition and stamping.
- `vertical_adjustment.rs`: Updates layer 0/1 shader field rectangles for `corel3` scripted-scroll and `gaia_31` top-of-field presentation adjustments.

## Integration Links

- Parent field systems: [`../README.md`](../README.md)
- Field module overview: [`../../README.md`](../README.md)
- Crate-level overview: [`../../../README.md`](../../../../README.md)
- Workspace root overview: [`../../../../README.md`](../../../../README.md)
- Related code: [`base.rs`](./base.rs), [`tile.rs`](./tile.rs), [`texture.rs`](./texture.rs), [`material.rs`](./material.rs), [`palette.rs`](./palette.rs)
- Field VM integration: [`../vm/README.md`](../vm/README.md)
