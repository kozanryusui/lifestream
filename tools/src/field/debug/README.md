# Purpose

- Field metadata, lighting statistics, and PNG export for the parent inspection command.

# Responsibilities

- Inspect field metadata, navigation geometry, backgrounds, and lighting.
- Export diagnostic images and statistics without mutating game data.

# Key Files

- [lighting_stats.rs](./lighting_stats.rs): lighting stats.
- [background.rs](./background.rs): background.
- [background_atlas.rs](./background_atlas.rs): background atlas.
- [lighting.rs](./lighting.rs): lighting.
- [background_canvas.rs](./background_canvas.rs): background canvas.
- [navigation.rs](./navigation.rs): navigation.
- [lighting_math.rs](./lighting_math.rs): lighting math.
- [lighting_mesh.rs](./lighting_mesh.rs): lighting mesh.
- [background_blit.rs](./background_blit.rs): background blit.
- [info.rs](./info.rs): info.

# Integration Links

- [Command](./mod.rs).
- [Tools crate guide](../../../README.md).
