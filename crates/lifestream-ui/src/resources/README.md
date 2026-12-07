# Purpose

- Load common UI sprite resources from VFS menu and field assets.
- Retain source textures used by unified glyph atlas construction.
- Keep each resource family in a focused Rust module.

# Responsibilities

- Load and validate common UI textures, fonts, portraits, and glyph metadata.
- Publish engine-owned resource sets for drawing and widgets.
- Hide atlas coordinates and palette selection behind semantic resource identities.

# Key Files

- [`mod.rs`](./mod.rs) - [`GuiResources`](./mod.rs), resource loading entry point, and resource re-exports.
- [`art_set.rs`](./art_set.rs) - [`UiArtSet`](./art_set.rs) draw contexts and the measured stretch that draws `_h` art over `_l` extents.
- [`borders/`](./borders/README.md) - [`WindowBinResource`](./borders/README.md), border atlas loading, and dialog border spawning.
- [`cursor.rs`](./cursor.rs) - [`CursorResource`](./cursor.rs) metadata for ASK and menu hand cursor sprites.
- [`field_helpers.rs`](./field_helpers.rs) - [`FieldHelperResource`](./field_helpers.rs) metadata for field player markers, exit arrows, and map arrows.
- [`font.rs`](./font/mod.rs) - [`GlyphMetrics`](./font/mod.rs), glyph metric loading from `window.bin`, font atlas UV helpers, and fixed-width number glyph resources.
- [`font_color.rs`](./font_color.rs) - [`FontColor`](./font_color.rs) mapping from text color choices to TEX palette indices.
- [`clock/`](../clock/README.md) - [`ClockResource`](../clock/README.md) metadata for `MM:SS` clock window glyphs.
- [`portrait.rs`](./portrait.rs) - [`PortraitResource`](./portrait.rs), [`UiPortraitSize`](./portrait.rs), and required character portrait loading from VFS menu assets.
- [`materia/`](./materia/README.md) - Category-colored materia orb and Check status resources.
- [`palette_sprite.rs`](./palette_sprite.rs) - Battle-window page mapping and indexed palette-sprite construction for resource loaders.
- [`sprite.rs`](./sprite.rs) - RGBA sub-rectangle extraction, sprite material creation, and textured quad construction.
- Menu-only art lives in [`crates/lifestream-menu/src/art`](../../../lifestream-menu/src/art/mod.rs); battle-only art in [`crates/lifestream-battle/src/art`](../../../lifestream-battle/src/art/mod.rs).
- [`shop_icons/`](./shop_icons/README.md) - Shop item, star, and materia-stat sprite resources.

# Integration Links

- Parent UI module: [`../README.md`](../README.md)
- Dialog window types: [`../dialog/README.md`](../dialog/README.md)
- Window subsystem: [`../window/README.md`](../window/README.md)
- Text streaming cursor use: [`../text/stream/README.md`](../text/stream/README.md)
