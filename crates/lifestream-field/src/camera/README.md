## Purpose

- Keep the active field camera pose fixed in 3D space while moving the visible logical camera window inside that pose.
- Preserve alignment between perspective-rendered 3D geometry and orthographic background tiles.
- Support later scripted transitions between fixed field camera poses.

## Responsibilities

- Convert field camera records into Bevy views and projections.
- Own the logical camera window, follow targets, scrolling, shake, bounds, and the field mask outside the background.
- Provide projection and depth conversions for field rendering and overlays.
- Coordinate movie camera overrides and report scripted movement completion.

## Key Files

- `mod.rs`: Field frame rule (uniform field frame scale `min(width / 320, height / 224)`, render view at frame rows `0..224` filling the window height at 10:7 or wider, more visible field columns in wider windows), camera plugin wiring, logical viewport constants, field depth-range constants, fixed command-application ordering, and free-running update ordering.
- `field.rs`: Fixed field camera pose loading, row-matrix view conversion, fallible movie-packet pose conversion, fixed 3D camera creation, load-time render-layer gating, movie pose replacement support, camera-window and render-viewport point projection, background tile renderer-depth computation, renderer-depth inversion, and camera-depth plane conversion.
- `position.rs`: Clamp rule for the visible field frame window, logical camera window state, original-view and movie-camera centers, developer debug offset input, fixed camera-command application, animated scroll interpolation, fixed scroll-completion finalization, captured entity follow, playable follow, and projection-offset updates.
- `projection.rs`: Custom finite reverse-Z perspective projection that applies the logical camera-window offset and maps the visible rectangle of the window to clip space.
- `clip.rs`: Four black bands on the field UI plane that cover the window outside the field rectangle.
- `shake.rs`: `CameraShakeController` component, per-axis cosine-pulse shake state machine, and the message bridge from the VM SHAKE opcode.
- `view_height.rs`: `FieldCameraViewHeight` resource, scalar instant/linear/cosine view-height offset state, and the message bridge from the VM VWOFT opcode.

## Integration Links

- Parent field systems: [`../README.md`](../README.md)
- Background system: [`../background/README.md`](../background/README.md)
- Field module overview: [`../../README.md`](../README.md)
- Crate-level overview: [`../../../README.md`](../../../../README.md)
- Workspace root overview: [`../../../../README.md`](../../../../README.md)
