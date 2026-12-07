# Purpose

- Play field tutorials through ordinary party-menu screens.

# Responsibilities

- Validate field-selected tutorial programs and translate their controls and captions.
- Drive ordinary menu handlers with timed scripted input, retaining pulses until screens are ready.
- Own caption acknowledgement and tutorial overlays.
- Retain input ownership until party cleanup reports completion to the waiting field operation.

# Key Files

- [launch.rs](./launch.rs): Resource selection, validation, and party entry.
- [state.rs](./state.rs): Instructions, timing, and caption ownership.
- [playback.rs](./playback.rs): Tick advancement and semantic input delivery.
- [render.rs](./render.rs): Caption animation and label geometry.
- [presentation.rs](./presentation.rs): Drawing ownership, typed caption shapes, and cleanup.
- [mod.rs](./mod.rs): Requests and schedule ordering.

# Integration Links

- [Menu ownership](../README.md)
- [Menu input](../input.rs)
- [Resource parser](../../../lifestream-formats/src/tut.rs)
