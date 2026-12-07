# Purpose

- Provide generic animation components and update systems for UI entities.

# Responsibilities

- Animate UI transforms, window geometry, colors, and visibility.
- Report track completion to the owning feature.
- Leave transition decisions and animation lifetime with callers.

# Key Files

- [`mod.rs`](./mod.rs): Module exports used by the UI framework and menu renderers.
- [`window.rs`](./window.rs): Window open/close phases, interpolation, and completion handling.
- [`reveal.rs`](./reveal.rs): Centered frame resizing and content clipping for opening and closing windows.
- [`tween.rs`](./tween.rs): Real-time translation, solid-color alpha, and visibility animation components.
- [`rect.rs`](./rect.rs): Real-time window position and size interpolation.
- [`rect_geometry.rs`](./rect_geometry.rs): Pure rectangle and nine-slice border geometry calculations.
- [`frame.rs`](./frame.rs): Fixed-frame visibility and material-color blink components.

# Integration Links

- Parent UI module: [`../README.md`](../README.md)
- Generic window rendering: [`../window/README.md`](../window/README.md)
- Party menu animation owner: [`../../menu/party/README.md`](../../../lifestream-menu/src/party/README.md)
