# Purpose

- Host owned runtime components used by `FieldVM` during execution.
- Keep mutable VM state grouped by responsibility instead of one large struct.

# Responsibilities

- Own mutable field-local entities, bindings, palettes, dialogs, timers, and control state.
- Resolve playable selection and party choreography independently of menu ordering.
- Resolve dialog substitutions before emitting host requests.
- Keep persistent game state in FF7Memory.

# Key Files

- [`mod.rs`](./mod.rs) - `FieldRuntime` aggregation and accessors.
- [`entity_table.rs`](./entity_table.rs) - Entity-slot storage plus dummy-slot handling.
- [`palette_state.rs`](./palette_state.rs) - Quantized field and active palettes plus host-facing active palette caches.
- [`background_state.rs`](./background_state.rs) - Background-state byte storage.
- [`character_bindings.rs`](./character_bindings.rs) - `CharacterId -> EntityIndex` mapping with bind and lookup operations.
- [`dialog_state.rs`](./dialog_state.rs) - Loaded field dialogs and dialog-window open flags.
- [`random_state.rs`](./random_state.rs) - Internal deterministic RNG state.
- [`window_text_parameters.rs`](./window_text_parameters.rs) - Per-window `MPARA` and `MPRA2` slot storage.
- [`CountdownTimer`](../../../lifestream-state/src/script/countdown.rs) - Countdown timer bytes in bank 1 that the VM advances at 30 Hz.
- [`text_resolve.rs`](./text_resolve.rs) - Dialog text placeholder resolution (character names, party names, variables).
- [`party_choreography.rs`](./party_choreography.rs) - VM-owned party choreography state for multi-step party opcodes.

# Integration Links

- Parent source index: [`../README.md`](../README.md)
- VM owner: [`../vm.rs`](../vm.rs)
- Entity runtime facade: [`../entity/slot.rs`](../entity/slot.rs)
- Entity module map: [`../entity/README.md`](../entity/README.md)
