## Purpose

- Owns the field-dependent shallow-water behavior used by `KAWAI/08` and `KAWAI/09`.
- Keeps setup, field gates, projection thresholds, sprite placement, and tint color generation under the quirk catalog.
- Draws the `sibuki1..4` texture sequence on camera-facing quads attached to eligible field-model joints.
- Generates underwater source colors or final active colors into rendered mesh lighting state before field-model lighting runs.

## Responsibilities

- Own shallow-water splash sprites and model tinting.
- Apply field-specific water-region and animation gates.
- Coordinate effect resources, updates, resets, and field cleanup.

## Key Files

- [`mod.rs`](./mod.rs): Plugin wiring, VM message application, reset handling, render-frame quad updates, and tint color generation.
- [`assets.rs`](./assets.rs): `sibuki1..4` TEX loading and transparent material creation.
- [`state.rs`](./state.rs): Field mode selection, projection formulas, splash component state, tint color path selection, and emitter marker component.

## Integration Links

- Parent quirk catalog: [`../README.md`](../README.md)
- Field model system: [`../../model/README.md`](../../model/README.md)
- Field camera system: [`../../camera/README.md`](../../camera/README.md)
