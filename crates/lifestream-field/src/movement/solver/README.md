# Purpose

- Keep field movement resolution isolated from Bevy system entry points.
- Resolve field movement with the center, forward, `+0x20`, and `-0x20` movement probes used by the field runtime.

# Responsibilities

- Resolve requested movement against walkmesh borders and solid entities without mutating caller state.
- Apply steering and sliding rules for player and scripted movement.
- Return accepted placement, collisions, and diagnostic probe data.

# Key Files

- [`mod.rs`](./mod.rs): Solver entry points, retry loop, collision-bypass movement path, and final movement outcome selection.
- [`context.rs`](./context.rs): [`MovementSolverContext`] selection, retry limits, and player-specific entity collision behavior.
- [`probe.rs`](./probe.rs): Probe construction, walkmesh boundary checks, locked-triangle rejection, and radius-probe entity overlap collection.
- [`steering.rs`](./steering.rs): Raw field-angle retry steering and failed-retry block metadata selection.
- [`slide.rs`](./slide.rs): Wall-slide candidate selection, shallow-corner compatibility checks, and wall-parallel validation.
- [`result.rs`](./result.rs): [`MovementAttemptResult`] constructors, resolved movement values, movement-probe records, movement-resolution variants, and internal block classification.
- [`projection.rs`](./projection.rs): Walkmesh lookup, direction projection, facing-direction flattening, triangle normals, and plane snapping.
- [`entity.rs`](./entity.rs): Entity collision sources and radius-probe overlap checks.

# Integration Links

- [`../README.md`](../README.md): Parent movement-system overview and runtime responsibilities.
- [`../model.rs`](../model.rs): Fixed player/input movement entry point that calls `resolve_movement_attempt(...)` and commits accepted walkmesh ownership.
- [`../controller/mod.rs`](../controller/mod.rs): Fixed-frame scripted movement entry point that calls `resolve_movement_attempt(...)` or `resolve_movement_without_collision(...)` and commits accepted walkmesh ownership without completing the controller.
- [`../diagnostics.rs`](../diagnostics.rs): Latched movement debug records for solver probes and blocked borders.
- [`../wall.rs`](../wall.rs): Walkmesh lock messages.
- [`../../map/walkmesh.rs`](../../map/walkmesh.rs): [`FieldWalkmesh`] resource storage and triangle lock state.
- [`../../debug/walkmesh.rs`](../../debug/walkmesh.rs): Walkmesh, blocked-border, and model collision-radius debug drawing.
- [`../../body.rs`](../../body.rs): [`FieldBody`] position and walkmesh triangle of each field model.
