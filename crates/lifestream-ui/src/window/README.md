# Purpose

- Provide generic chrome-bearing windows and drawable content surfaces for the UI framework.

# Responsibilities

- Own window chrome, content surfaces, and semantic depth placement.
- Apply window geometry, mode, visibility, and lifecycle requests.
- Expose drawing surfaces and animation entry points to UI features.

# Key Files

- [`mod.rs`](./mod.rs): Module boundary and caller-facing re-exports.
- [`state.rs`](./state.rs): Window root state, initial phase, and chrome marker components.
- [`layout.rs`](./layout.rs): Window identity, render layers, depth bands, child Z ordering, clamping, and coordinate conversion.
- [`entity.rs`](./entity.rs): Window hierarchy and chrome construction.
- [`operations.rs`](./operations.rs): Runtime close, move, mode, interaction, and force-open operations.
- [`depth.rs`](./depth.rs): Window root depth changes that re-sort transparent chrome and content.
- [`surface.rs`](./surface.rs): Window-local drawing target.
- [`toolkit.rs`](./toolkit.rs): `LifestreamUi` screen and window construction methods.

# Integration Links

- Parent UI module: [`../README.md`](../README.md)
- UI animation subsystem: [`../animation/README.md`](../animation/README.md)
- Gradient subsystem: [`../gradient/README.md`](../gradient/README.md)
- Border resources: [`../resources/README.md`](../resources/README.md)
- Field dialog adapter: [`../dialog/README.md`](../dialog/README.md)
