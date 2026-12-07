# Purpose

- Own field animation runtime systems that are separate from raw model asset loading.
- Keep animation initialization and later VM-driven animation logic out of the field model loading pipeline.

# Responsibilities

- Own field-model animation playback and arbitrate scripted and locomotion requests.
- Apply visibility and display-offset changes to model presentation.
- Report animation and offset completion to the field VM in fixed-frame order.

# Key Files

- [`mod.rs`](./mod.rs): `FieldAnimationPlugin` and animation-system wiring.
- [`init.rs`](./init.rs): Default looping animation setup for loaded field models.
- [`offset.rs`](./offset.rs): Display offset (OFST/OFSTW) interpolation. Applies world-space visual displacement to the display offset joint with instant, linear, cosine, and fixed completion handling.
- [`play.rs`](./play.rs): Runtime clip replacement helpers, VM play-command application, movement presentation arbitration, animation speed changes, and local model-request handling.
- [`state.rs`](./state.rs): Runtime animation-state component, authoritative active animation id, remembered loop playback state, and startup component insertion.
- [`update.rs`](./update.rs): Fixed state-update one-shot completion handling, VM completion writes, delayed movement loop restoration, saved-loop restoration helper, and hold state transitions.
- [`visibility.rs`](./visibility.rs): Entity visibility toggling (VISI opcode). Sets `Visibility::Inherited` or `Visibility::Hidden` on the addressed field entity.

# Integration Links

- Parent field systems: [`../README.md`](../README.md)
- Field model loading and clip creation: [`../model/README.md`](../model/README.md)
- Field script animation command stream: [`../vm/script.rs`](../vm/script.rs)
- Parent field module overview: [`../../README.md`](../README.md)
- Crate-level overview: [`../../../README.md`](../../../../README.md)
