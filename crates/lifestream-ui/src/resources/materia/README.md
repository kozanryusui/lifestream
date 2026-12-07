# Purpose

- Expose category-colored materia orbs and Materia status decorations through semantic UI resources.

# Responsibilities

- Load category-colored materia sprites and related menu glyphs.
- Resolve semantic glyph requests without exposing atlas coordinates to screens.

# Key Files

- [`mod.rs`](./mod.rs) - Materia orb and Check status resources, category lookup, and atlas loading.

# Integration Links

- Parent resources module: [`../README.md`](../README.md)
- Equipment UI widget: [`crates/lifestream-menu/src/art/draw.rs`](../../../../lifestream-menu/src/art/draw.rs)
- Indexed UI atlas: [`../../atlas/README.md`](../../atlas/README.md)
