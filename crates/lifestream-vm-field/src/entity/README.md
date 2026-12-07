# Purpose

- Group field-entity index, pose, and internal execution-state types under one module tree.

# Responsibilities

- Define stable entity identities, script metadata, and the script view of positions and facings.
- Own per-entity execution contexts, runtime properties, and completion state.
- Support priority preemption and read-only diagnostics without exposing mutable storage.

# Key Files

- [`mod.rs`](./mod.rs) - Entity module wiring plus the root re-export of [`EntityIndex`](./index.rs) and the [`EntityPosition`](./position.rs) and [`EntityPoses`](./position.rs) types.
- [`index.rs`](./index.rs) - `EntityIndex`, raw-index validation, and entity-name attachment.
- [`position.rs`](./position.rs) - `EntityPosition`, the script view of an entity position, and `EntityPoses`, the store of placements and facings that hosts keep for entities they cannot place elsewhere.
- [`definition.rs`](./definition.rs) - `EntityDefinition` including immutable entity names.
- [`context.rs`](./context.rs) - `ScriptExecutionContext`.
- [`runtime.rs`](./runtime.rs) - `EntityRuntime` state plus crate-visible context lookup for debug snapshot creation.
- [`slot.rs`](./slot.rs) - Internal `EntitySlot` execution facade and read-only entity state accessors.

# Integration Links

- Parent source index: [`../README.md`](../README.md)
- VM owner: [`../vm.rs`](../vm.rs)
- Wait processing: [`../wait_condition.rs`](../wait_condition.rs)
- Runtime entity storage: [`../runtime/entity_table.rs`](../runtime/entity_table.rs)
