# Purpose

- Provide target-independent LifestreamUi drawing methods.

# Responsibilities

- Draw text, numbers, portraits, sprites, and cursors through typed UI targets.
- Convert authored placement into renderer geometry.
- Provide clipping and resource handles for caller-owned screen content.

# Key Files

- [clip.rs](./clip.rs): viewport clipping with interpolated texture coordinates and display-space colors.
- mod.rs: draw target; primitives.rs: low-level meshes; clipped_text.rs, text.rs, mutable.rs, shapes.rs, sprites.rs, and cursor.rs: semantic drawing APIs.

# Integration Links

- Parent subsystem documentation: [README](../README.md)
