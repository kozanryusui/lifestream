# Purpose

- Own the dialog slots of field and world scripts and advance their windows on the fixed tick.

# Responsibilities

- Hold slot configuration, the authoritative slot phase and pending requests in `DialogHost`.
- Spawn, reuse, move, restyle, grow and shrink dialog windows once per fixed tick.
- Queue closures with the choice selection for the scene adapter.
- Interpolate the window size between fixed ticks in `Update`.

# Key Files

- mod.rs: window components, slot configuration and text rules; host.rs: `DialogHost` and its fixed and interpolation systems.

# Integration Links

- Parent subsystem documentation: [README](../README.md)
- Field adapter: [lifestream-field ui](../../../lifestream-field/src/ui/mod.rs)
- World adapter: [lifestream-worldmap ui](../../../lifestream-worldmap/src/ui.rs)
