# Purpose

- Implement per-opcode dispatcher modules for field script execution.
- Keep opcode behavior grouped by runtime domain.

# Responsibilities

- Execute opcode families using the current script context.
- Resolve operands and validate semantic values before applying effects.
- Update VM runtime and memory or emit typed host commands as ownership requires.
- Preserve script scheduling, waits, and completion semantics.

# Key Files

- [`mod.rs`](./mod.rs) - Dispatcher-module wiring for per-domain opcode handlers.
- [`../dispatch.rs`](../dispatch.rs) - One-opcode stepping plus generated dispatch.
- [`../current_context.rs`](../current_context.rs) - Step-local handler context and explicit step outcomes.
- [`../wait_condition.rs`](../wait_condition.rs) - Wait grouping and processing.
- [`control_flow.rs`](./control_flow.rs) - Script flow, request, and condition handlers.
- [`akao.rs`](./akao.rs) - AKAO parameter resolution placeholders.
- [`movement.rs`](./movement.rs) - Movement, turning, positioning, collision, and talk-radius opcode handlers. MOVA and PMOVA emit entity-target commands so the host tracks the target position dynamically each frame. DIRA, PDIRA, TURA, and PTURA resolve entity positions to [`FieldRotation`](../command/common.rs) angles inside the VM using `angle_toward()`, so emitted direction and turn commands carry a pre-resolved rotation and the host does not perform entity-position lookups. Placement and direction opcodes take effect in the host at once, and position and facing reads go through the host, so later opcodes of the same tick see them. PDIRA resolves `CharacterId` to an entity index via `CharacterBindings::lookup` with fallback to party slot 0, and PTURA resolves `PartySlot` to an entity index via `party_entity_from_slot`.
- [`fade.rs`](./fade.rs) - Screen fade start and completion-wait handlers.
- [`line.rs`](./line.rs) - Line-trigger geometry and enable-state handlers.
- [`map.rs`](./map.rs) - Map-transition, map-presentation, and current-disc handlers.
- [`movie.rs`](./movie.rs) - FMV movie selection, playback, and frame-read handlers.
- [`animation.rs`](./animation.rs) - Animation playback, presentation, and interaction-state handlers. `DFANM` emits loop selection without completing active one-shot waits. `ANIMW` only yields while animation completion is not latched. Full-clip and clipped one-shots distinguish return-to-loop `ANIME`/`CANIM` behavior from hold-last-frame `ANIM!`/`CANM!` behavior.
- [`camera.rs`](./camera.rs) - Camera scroll, shake, view-height offset, and `MVCAM` latch handlers. `SCRCC` emits normal playable-character follow, while `SCRLC` captures the current playable entity before emitting camera commands so later party-control changes do not retarget completed entity-follow scrolls.
- [`palette.rs`](./palette.rs) - Palette transfer and transform handlers that preserve original 5-bit outcomes while updating host-facing RGB palettes, including raw-zero transparency through multiplicative transforms.
- [`background.rs`](./background.rs) - Background scroll and background-state-byte handlers.
- [`party.rs`](./party.rs) - Party-membership handlers that refresh party-slot entity bindings and player control after active-party changes, plus party-choreography handlers including `SPLIT` and `JOIN` follower movement, idle handoff, and completion waits.
- [`inventory.rs`](./inventory.rs) - Item, materia, and gil handlers that mutate [`FF7Memory`](../../../lifestream-state/src/lib.rs) directly.

# Integration Links

- Parent source index: [`../README.md`](../README.md)
- VM typestate and helpers: [`../vm.rs`](../vm.rs)
- Entity model: [`../entity/README.md`](../entity/README.md)
- Script model: [`../script/README.md`](../script/README.md)
- Command model: [`../command/README.md`](../command/README.md)
- Runtime state: [`../runtime/README.md`](../runtime/README.md)
- Handler macros: [`../handler_macros.rs`](../handler_macros.rs)
