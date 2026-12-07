# Purpose

- Own bitmap text layout, spawning, streaming, and visual effects for the UI module.
- Lay out dialog text into stream actions consumed by update systems.
- Spawn menu text as transform roots with glyph children so callers can place and scope text entities.
- Update text and fixed-advance glyph strips while preserving their root entities.
- Expose text spawning primitives consumed by shared UI surfaces and specialized systems.
- Apply rainbow and flash glyph effects for dialog control codes.

# Responsibilities

- Lay out and render encoded text for static labels and field dialogs.
- Own dialog revelation, paging, choice input, and text effects.
- Use shared font resources and caller-provided clipping styles.
- Synchronize text playback with window readiness and saved text speed.

# Key Files

- [`mod.rs`](./mod.rs) - Defines the text subsystem modules and re-exports menu text helpers.
- [`layout`](./layout/mod.rs) - Converts printable and dialog text into positioned glyph data.
- [`spawn.rs`](./spawn.rs) - Spawns non-dialog bitmap text roots with glyph children.
- [`mutable.rs`](./mutable.rs) - Stores mutable text values on stable roots and refreshes changed glyph descendants.
- [`stream`](./stream/mod.rs) - Reveals dialog text over time and handles wait, scroll, clear, ASK states, and ASK cursor placement through permission-gated semantic update-frame input.
- [`effects.rs`](./effects.rs) - Updates rainbow color cycling and flash glyph visibility.

# Integration Links

- Parent UI module: [`../README.md`](../README.md)
- Font resources: [`../resources/font/README.md`](../resources/font/README.md)
- Dialog windows: [`../dialog/README.md`](../dialog/README.md)
- Window subsystem: [`../window/README.md`](../window/README.md)
- UI canvases: [`../canvas.rs`](../canvas.rs)
- UI toolkit types: [`../README.md`](../README.md)
- Main-screen labels: [`lifestream/src/main_screen/mod.rs`](../../../lifestream-menu/src/title/mod.rs)
