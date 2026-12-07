# Purpose

- Parse FF7 field script bytecode into typed opcode structures.
- Execute field scripts through a typestate `FieldVM` that stays independent from the engine crate.

# Responsibilities

- Parse and execute field scripts independently of the engine.
- Require successful initialization before exposing a running VM.
- Exchange typed actions, host input, and completion signals with consumers.
- Apply script memory operations through FF7Memory.
- Expose opcode and script inspection types to the [`tools`](../../tools/README.md) crate.

# Key Files

- [`Cargo.toml`](./Cargo.toml) - Crate manifest and dependencies.
- [`src/lib.rs`](./src/lib.rs) - Narrow root-level public re-exports.
- [`src/vm.rs`](./src/vm.rs) - Typestate VM lifecycle with `Loaded::init`, `Idle::prepare`, and `Ready::tick`.
- [`src/script/README.md`](./src/script/README.md) - Script module map.
- [`src/script/arena.rs`](./src/script/arena.rs) - Shared parsed opcode arena.
- [`src/entity/README.md`](./src/entity/README.md) - Entity module map.
- [`src/runtime/README.md`](./src/runtime/README.md) - Runtime state module map.
- [`src/entity/slot.rs`](./src/entity/slot.rs) - Internal per-entity definition/runtime facade.
- [`src/host.rs`](./src/host.rs) - Public host-facing held-key builder, typed `Idle` API selectors, window corner values, and typed window text parameter accessors.
- [`src/engine_state.rs`](src/host_state.rs) - Internal engine-input and signal storage used by the VM runtime, including host-fed window colors.
- [`src/current_context.rs`](./src/current_context.rs) - One-opcode execution context, explicit step outcomes, current-entity helper APIs, and `angle_toward()` for computing a [`FieldRotation`](src/command/common.rs) from the current entity toward a target entity.
- [`src/handler_macros.rs`](./src/handler_macros.rs) - Grouped `handlers!` and `warn_state!` declarative macros.
- [`src/action/README.md`](src/command/README.md) - Action model module map.
- [`src/action/operation.rs`](src/command/operation.rs) - Entity operation-control actions emitted when higher-priority scripts preempt local waits.
- [`src/wait_condition.rs`](./src/wait_condition.rs) - Wait grouping and processing.
- [`src/dispatchers/README.md`](./src/dispatchers/README.md) - Opcode handler organization.

# Integration Links

- Parent VM index: [`../README.md`](../README.md)
- Local handler macros: [`./src/handler_macros.rs`](./src/handler_macros.rs)
- Shared memory crate: [`../memory/README.md`](../lifestream-state/README.md)
- Game data formats and types: [`../../formats/README.md`](../lifestream-formats/README.md)
- Format source data: [`../../formats/src/fld/script.rs`](../lifestream-formats/src/fld/script.rs)
