# Purpose

- Implement the field-vm crate modules and binaries.

# Responsibilities

- Own script initialization, scheduling, dispatch, and wait resolution.
- Separate immutable script definitions from mutable field runtime state.
- Expose typed host input, commands, completion, and diagnostic snapshots.
- Resolve memory operations and field-specific compatibility behavior within the VM.

# Key Files

- [`lib.rs`](./lib.rs) - Narrow crate entry exports and feature-gated internal-tool re-exports.
- [`vm.rs`](./vm.rs) - VM lifecycle with a reduced public transition surface, current field-id ownership, validated active palette access, and the public [`Palette`](./vm.rs) wrapper type backed by derived active palette caches.
- [`debug.rs`](./debug.rs) - Owned entity debug snapshots for regular VM entities, busy script priorities, MOVE-family wait targets, and JUMP wait targets.
- [`script/README.md`](./script/README.md) - Script module map.
- [`script/arena.rs`](./script/arena.rs) - Shared parsed arena and entrypoint builder.
- [`entity/README.md`](./entity/README.md) - Entity module map.
- [`runtime/README.md`](./runtime/README.md) - Runtime state modules.
- [`entity/slot.rs`](./entity/slot.rs) - Internal per-entity definition/runtime facade.
- [`host.rs`](./host.rs) - Public host-facing input builders, typed selectors, window corner values, and typed window text parameter accessors.
- [`host_state.rs`](./host_state.rs) - Internal host-input and signal storage, including host-fed window colors.
- [`current_context.rs`](./current_context.rs) - One-opcode execution context, explicit step outcomes, current-entity helper APIs, and `angle_toward()` for computing a [`FieldRotation`](./command/common.rs) from the current entity toward a target entity.
- [`quirks/README.md`](./quirks/README.md) - Compatibility-quirk memory triggers for hardcoded field-runtime behavior.
- [`handler_macros.rs`](./handler_macros.rs) - Declarative dispatcher macros.
- [`command/README.md`](./command/README.md) - Host command enums and their payload types, grouped by domain.
- [`tick.rs`](./tick.rs) - Per-frame scheduler loop, init-script runner, local operation preemption transition checks, and wait diagnostics.
- [`wait_condition.rs`](./wait_condition.rs) - Wait processing.
- [`ratio.rs`](./ratio.rs) - Internal script-authored ratio parsing shared by opcode dispatchers.
- [`script/single.rs`](./script/single.rs) - Standalone script parser for diagnostic tools.
- [`trigger.rs`](./trigger.rs) - Host-to-VM trigger request types, arbitration logic, and pending trigger queue entry.
- [`dispatch.rs`](./dispatch.rs) - Opcode stepping and dispatch.
- [`dispatchers/README.md`](./dispatchers/README.md) - Dispatcher module map.

# Integration Links

- Crate overview: [`../README.md`](../README.md)
- Shared memory crate: [`../../memory/README.md`](../../lifestream-state/README.md)
- Dispatcher modules: [`dispatchers/README.md`](./dispatchers/README.md)
- Entity modules: [`entity/README.md`](./entity/README.md)
- Script modules: [`script/README.md`](./script/README.md)
- Command model: [`command/README.md`](./command/README.md)
- Runtime modules: [`runtime/README.md`](./runtime/README.md)
