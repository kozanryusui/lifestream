# Purpose

- Build and expose the indexed UI atlas, palette materials, and sprite geometry.

# Responsibilities

- Assemble indexed UI textures and validate required palettes.
- Expose sprite geometry and materials with palette selection and optional clipping.

# Key Files

- [`mod.rs`](./mod.rs): atlas resource API.
- [`loader.rs`](./loader.rs) and [`stitch.rs`](./stitch.rs): source assembly.
- [`palette.rs`](./palette.rs): palette images.
- [`sprite.rs`](./sprite.rs), [`material.rs`](./material.rs), and [`material.wesl`](./material.wesl): indexed sprite geometry, palette resolution, and optional clipping.

# Integration Links

- Parent subsystem documentation: [README](../README.md)
