# Purpose

- Define the commands that field scripts send to the host and their typed payload values.

# Responsibilities

- Define typed requests for host-owned field effects, grouped by domain.
- Carry resolved identities, coordinates, timing, and parameters across the host boundary.
- Leave script execution, memory mutations, and wait ownership inside the VM.

# Key Files

- [`mod.rs`](./mod.rs) - Domain module declarations and command enum re-exports.
- [`background.rs`](./background.rs) - Background-state, active-palette, and background-layer commands.
- [`sound.rs`](./sound.rs) - Music and sound playback commands plus [`SoundChannel`](./sound.rs), [`SoundPan`](./sound.rs), and [`SoundTempo`](./sound.rs).
- [`ui.rs`](./ui.rs) - Dialog, window, and menu commands.
- [`movement.rs`](./movement.rs) - Movement, turning, collision, controllable-entity, and movement pause/resume commands.
- [`operation.rs`](./operation.rs) - Entity operation-control commands emitted when higher-priority scripts preempt local waits.
- [`map.rs`](./map.rs) - Map transition, optional map-entry spawn, automatic-exit control, minigame return destination, and map-display commands.
- [`animation.rs`](./animation.rs) - Animation playback and animation-state commands.
- [`entity_command.rs`](./entity_command.rs) - Entity presentation, talk-radius, and entity-owned line-trigger commands.
- [`common.rs`](./common.rs) - Shared timing and rotation value types.
- [`camera.rs`](./camera.rs) - Camera target, movement, shake, and camera commands.
- [`entity.rs`](./entity.rs) - Animation, speed-source, movement, turn, ladder payload types, and [`InterpolationCurve`](./entity.rs) with `progress()` for linear and cosine easing. Party-member references are resolved to concrete entity indices inside the VM before command emission.
- [`party.rs`](./party.rs) - Party-composition and party-stat commands that still require host-side handling.
- [`kawai.rs`](./kawai.rs) - KAWAI-domain commands, including EYETX, half-transparency, AMBNT, LTMAT/LTMATP, LIGHT, shallow-water splash, SBOBJ, SHINE, and RESET commands.
- [`quirk.rs`](./quirk.rs) - Compatibility-quirk commands emitted when VM memory changes hardcoded field-runtime state.
- [`../entity/position.rs`](../entity/position.rs) - Shared `FieldPosition` payload used by field-world command variants.

# Integration Links

- Parent source index: [`../README.md`](../README.md)
- Dispatcher consumers: [`../dispatchers/README.md`](../dispatchers/README.md)
- Host trait: [`../host.rs`](../host.rs)
