# Purpose

Parses PC world resources into owned data in native coordinate and timing units.

# Responsibilities

- Validate resource structure and references within each resource.
- Decode packed gameplay fields and preserve unclassified metadata.
- Provide terrain geometry, event directories, text, and auxiliary tables.
- Leave resource linking and world simulation to callers.

# Key Files

| Entry | Resource and output |
| --- | --- |
| [`mod.rs`](mod.rs) | Public parser exports |
| [`terrain/mod.rs`](terrain/mod.rs) | MAP blocks and BOT four-block packets |
| [`events/mod.rs`](events/mod.rs) | EV directory with undecoded wordcode |
| [`texture_animation.rs`](texture_animation.rs) | Terrain texture timing from `wm.ta` |
| [`animation_frames.rs`](animation_frames.rs) | Lossless `wm.ta` layer: timing, legacy frame images, copied event directory |
| [`terrain_textures/mod.rs`](terrain_textures/mod.rs) | Terrain texture names and UV origins that only the executable holds |
| [`field_destination.rs`](field_destination.rs) | Paired placements from `field.tbl` |
| [`encounter/mod.rs`](encounter/mod.rs) | Formation groups from `enc_w.bin` |
| [`angle.rs`](angle.rs) | Native angle samples from `atn.tbl` |
| [`messages.rs`](messages.rs) | Indexed world messages from `mes` |
| [`model_registry.rs`](model_registry.rs) | World model names, skeletons, scales, and clip lists that only the executable holds |
| [`snapshot.rs`](snapshot.rs) | World snapshot block in persistent bank 3 |

# Integration Links

- [Formats source guide](../README.md)
- [Compatibility scanner](../../../../tools/src/vfs/check/mod.rs)

Every resource implements `Parsable`. Numeric identities stay numeric unless a
type enforces a useful constraint. Event keys and triangle specials have enums;
animation counts and divisors use nonzero values. Resource parsing does not
interpret EV instructions, resolve external catalogs, or alter terrain UVs.
