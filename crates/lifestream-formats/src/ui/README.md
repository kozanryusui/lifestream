## Purpose

- Parse UI data files for FF7 dialog and menu rendering.

## Responsibilities

- Decode window atlases and their indexed image palettes.
- Expose typed border pieces, cursor regions, and glyph metrics for UI rendering.

## Key Files

- [`mod.rs`](./mod.rs) - Module root, re-exports `WindowBin`, `BorderPiece`, `GlyphMetrics`, `TimAtlas`, `AtlasRect`, `parse_tim_4bpp`.
- [`window.rs`](./window.rs) - `window.bin` parser: section decompression, TIM decoding, `WindowBin`, `TimAtlas`, `BorderPiece`, `AtlasRect`, `GlyphMetrics`.

## Integration Links

- Formats crate root: [`../lib.rs`](../lib.rs)
- Shared image types: [`../common/image.rs`](../common/image.rs)
- Gzip decompression: [`../common/compression.rs`](../common/compression.rs)
