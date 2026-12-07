# Purpose

- Own field map systems that are driven by FLD map and navigation data.
- Keep map transitions and walkmesh geometry close to the field-load pipeline.

# Responsibilities

- Resolve field identities and prepare validated transition destinations.
- Coordinate field pause, fade, teardown, and destination activation.
- Apply saved or requested placement while respecting destination initialization.
- Own walkmesh geometry and runtime collision permissions.

# Key Files

- [`mod.rs`](./mod.rs): Field map plugins, map-list resource, name/id resolution, and module boundary for map-jump and walkmesh systems.
- [`jump.rs`](./jump.rs): Map-jump message handling, fade-controlled and immediate transition selection, frozen-scene transition state, cleanup start, and destination spawn placement policy.
- [`walkmesh.rs`](./walkmesh.rs): Walkmesh resource loading, runtime collision toggles, triangle connectivity, and projection helpers.

# Integration Links

- Parent field module: [`../README.md`](../README.md)
- Field debug visualization: [`../debug/README.md`](../debug/README.md)
- Movement systems: [`../movement/README.md`](../movement/README.md)
- Trigger systems: [`../triggers/README.md`](../triggers/README.md)
- Field script host map commands: [`../vm/host/map.rs`](../vm/host/map.rs)
- Autosave module: [`../../save/README.md`](../../../../lifestream/src/save/README.md)
- Movement solver: [`../movement/solver/README.md`](../movement/solver/README.md)
