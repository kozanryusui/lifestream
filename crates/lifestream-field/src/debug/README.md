# Purpose

- Own field debug visualization systems that read gameplay state and draw Bevy gizmos.
- Own the VM entity debug menu used to inspect regular field VM entities during gameplay.
- Own the field-model entity debug menu used to inspect assigned Bevy model runtime state during gameplay.
- Own the game-moment debug window that reads field memory bank 1 address `0x00`.
- Keep runtime overlays separate from map loading, movement, and trigger detection logic.
- Provide a common debug-display toggle for related field geometry overlays.

# Responsibilities

- Display field entities, model state, geometry, and movement diagnostics.
- Route developer controls, move the rendered camera window, and capture gameplay input while interactive panels are open.
- Clean up field-specific inspection state when maps change.

# Key Files

- [`mod.rs`](./mod.rs): Field debug plugin assembly, menu input capture, and camera window offset input. The `dev-tools` feature builds the module; the app adds the plugin only with `--debug`.
- [`entity_menu.rs`](./entity_menu.rs): VM entity debug menu state, input handling, and UI-window rendering through shared UI window surfaces.
- [`model/`](./model/README.md): Field-model debug panel plugin, selection state, runtime snapshots, compact formatting, and UI rendering.
- [`game_moment.rs`](./game_moment.rs): Game-moment debug window state, input handling, and UI-window rendering through shared UI window surfaces.
- [`input.rs`](./input.rs): Semantic debug input mapping for field debug visibility toggles and tile-ID layer cycling.
- [`probe.rs`](./probe.rs): Movement solver probe overlay systems that draw latched center, forward, left, and right probe records.
- [`tile_ids.rs`](./tile_ids.rs): Background tile ID overlay layer-selection state and camera-window-projected tile label drawing through shared UI canvases.
- [`walkmesh.rs`](./walkmesh.rs): Walkmesh debug-display state, toggle message, blocked-border markers, and navigation overlay systems.
- [`triggers.rs`](./triggers.rs): Entity-owned line-trigger overlay systems.

# Integration Links

- Parent field module: [`../README.md`](../README.md)
- Walkmesh resource: [`../map/walkmesh.rs`](../map/walkmesh.rs)
- Trigger runtime: [`../triggers/README.md`](../triggers/README.md)
- Movement debug display state: [`../movement/diagnostics.rs`](../movement/diagnostics.rs)
- UI window subsystem: [`../../ui/window/README.md`](../../../lifestream-ui/src/window/README.md)
- UI canvases: [`../../ui/canvas.rs`](../../../lifestream-ui/src/canvas.rs)
- UI toolkit types: [`../../ui/README.md`](../../../lifestream-ui/src/README.md)
