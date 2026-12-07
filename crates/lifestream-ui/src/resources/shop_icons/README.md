# Purpose

- Expose typed shop icon families from the indexed UI atlas.

# Responsibilities

- Map item-family icons, materia level stars, and materia-stat signs into the indexed UI atlas.
- Resolve item icon families and materia star palettes through typed domain identifiers.
- Keep battle-window page coordinates and palette choices inside resource loading.

# Key Files

- [`mod.rs`](./mod.rs) - Typed Shop icon sets and lookup.
- [`loader.rs`](./loader.rs) - Atlas source mapping and palette binding.

# Integration Links

- Parent resources module: [`../README.md`](../README.md)
- Equipment menu sprites: [`crates/lifestream-menu/src/art/equipment.rs`](../../../../lifestream-menu/src/art/equipment.rs)
- Shared materia orbs: [`../materia/README.md`](../materia/README.md)
