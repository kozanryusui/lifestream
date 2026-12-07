# Purpose

- Render field helper overlays that mark the player, exit lines, and map-arrow records.
- Keep helper runtime state close to field systems while consuming artwork from shared GUI resources.
- Preserve the player-controlled helper display latch across field reloads.

# Responsibilities

- Render player and exit markers from field data in screen coordinates.
- Combine player preferences, script permissions, and movie visibility.
- Own helper entities for the loaded field.

# Key Files

- [`mod.rs`](./mod.rs) - Helper state resources, VM messages, plugin wiring, input toggle, and field-local helper visibility state.
- [`player_marker.rs`](./player_marker.rs) - Player hand helper spawning, projection, edge handling, and render-frame updates.
- [`map_markers.rs`](./map_markers.rs) - Exit-line and map-arrow helper spawning, arrow mesh resources, projection, animation, and render-frame updates.

# Integration Links

- Parent field module: [`../README.md`](../README.md)
- GUI resource metadata: [`../../ui/resources/README.md`](../../../lifestream-ui/src/resources/README.md)
- Camera projection: [`../camera/README.md`](../camera/README.md)
- Field script host: [`../vm/README.md`](../vm/README.md)
