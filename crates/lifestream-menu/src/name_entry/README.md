# Purpose

- Implement the character name-entry menu opened by field `MENU` requests.
- Keep the modal edit state scoped to the menu transition while the field is paused.

# Responsibilities

- Own character-name editing, grid navigation, and command selection.
- Render and update the name-entry screen through shared UI resources.
- Commit accepted names to memory and return closure to the menu lifecycle.

# Key Files

- [`mod.rs`](./mod.rs) - Module boundary and exports used by the menu transition owner.
- [`state.rs`](./state.rs) - Edit-buffer, selection, default-name, and committed-name logic.
- [`layout.rs`](./layout.rs) - Low-resolution layout constants and grid bytes.
- [`render.rs`](./render.rs) - Window, text, portrait, underline, grid, command, and cursor spawning through shared UI window surfaces.
- [`input.rs`](./input.rs) - Variable-frame input handling and name commit.

# Integration Links

- Parent menu module: [`../README.md`](../README.md)
- Shared UI resources: [`../../ui/README.md`](../../../lifestream-ui/src/README.md)
- Shared UI windows and surfaces: [`../../ui/window/README.md`](../../../lifestream-ui/src/window/README.md)
- UI toolkit types: [`../../ui/README.md`](../../../lifestream-ui/src/README.md)
- Field VM action bridge: [`../../field/vm/action/ui.rs`](../../../lifestream-field/src/vm/host/ui.rs)
- Shared memory helpers: [`../../../../state/src/README.md`](../../../lifestream-state/src/README.md)
