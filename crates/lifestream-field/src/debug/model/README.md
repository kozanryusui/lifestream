# Purpose

- Own the `F5` debug panel for field entities with assigned models.
- Keep model-runtime inspection separate from the VM and script-oriented `F6` entity panel.

# Responsibilities

- Inspect assigned models without changing their runtime state.
- Own model selection, pinned panels, and input capture.
- Release panels and selection state when the field changes.

# Key Files

- [`mod.rs`](./mod.rs): Plugin wiring, input handling, map-jump cleanup, and frame rendering.
- [`state.rs`](./state.rs): Selection, open state, and pinned model slots.
- [`snapshot.rs`](./snapshot.rs): Read-only ECS snapshot collection.
- [`format.rs`](./format.rs): Compact model-runtime value formatting.
- [`ui.rs`](./ui.rs): Right-side list and left-side information-window rendering.

# Integration Links

- Parent debug module: [`../README.md`](../README.md)
- Field model runtime: [`../../model/README.md`](../../model/README.md)
- Field animation runtime: [`../../animation/README.md`](../../animation/README.md)
