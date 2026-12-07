## Purpose

- Collects hardcoded field compatibility behavior in one field subsystem.
- Keeps exceptions visible to normal code by requiring explicit `quirks::...` call paths.
- Stores original-game constants that are not represented in FLD data or field VM opcodes.

## Responsibilities

- Isolate field-specific behavior absent from ordinary asset and script interpretation.
- Supply explicit predicates and parameters to field systems.
- Own runtime effects that exist only for particular fields.
- Link each exception to documented original-game behavior.

## Key Files

- [`mod.rs`](./mod.rs): Quirk module catalog and call-site ownership rules.
- [`background.rs`](./background.rs): Background tile processing, including layer 1 renderer-depth patches, offscreen-placement hiding, vertical presentation adjustments, and the repeated snow and wind layers of the Great Glacier, Gaea's Cliff and Whirlwind Maze fields.
- [`camera.rs`](./camera.rs): Field `"qc"` clear color selection and the 4:3 letterbox of fields `"corel3"`, `"sky"`, `"crater_1"`, `"fship_2"`, `"fship_23"`, `"fship_24"`, `"fship_25"`, `"fship_3"`, `"onna_5"`, `"whitebg3"` and `"zcoal_1"`.
- [`farm.rs`](./farm.rs): Field `"farm"` chocobo ambient-floor lighting override for model indices 3, 4, 5, and 7.
- [`fade.rs`](./fade.rs): Field `"elminn_2"` and `"ithos"` type `0x01`
  white fade cancellation plus field `"tin_1"` type `0x02` near-white
  fade cancellation.
- [`line.rs`](./line.rs): Stationary LINE suppression during VM movement lock for `"ropest"`, `"sango3"`, `"las3_3"`, `"jetin1"`, and `"sbwy4_6"`.
- [`mtcrl_3.rs`](./mtcrl_3.rs): Field `"mtcrl_3"` `KAWAI/0A` hidden-before-mask sub-object visibility behavior.
- [`movement.rs`](./movement.rs): Field `"blin68_2"` model-slot `1` and field `"rktsid"` non-player movement collision-bypass predicates.
- [`model_scale.rs`](./model_scale.rs): Raw model-scale fallback for fields `"rootmap"` and `"bugin1b"` when scale exceeds `0x1000`.
- [`model_visibility.rs`](./model_visibility.rs): Field-model render gates, including `"trnad_3"` model slots 1 and 2 and `"clsin2_1"` active-party model filtering.
- [`ujunon1.rs`](./ujunon1.rs): Unlit drawing of the `"ujunon1"` lower elevator door, model slot 14.
- [`music.rs`](./music.rs): Field `"md1stin"` opening BGM trigger at movie frame `0x6e0`.
- [`rain_lines.rs`](./rain_lines.rs): Field `"midgal"` rain-line runtime driven by script-visible rain-state writes.
- [`render_offsets.rs`](./render_offsets.rs): Per-field and per-model render-only Y/Z placement offsets.
- [`water_splash/README.md`](./water_splash/README.md): Field-dependent shallow-water sprite runtime, tint generation, and projection formulas.

## Integration Links

- Parent field system: [`../README.md`](../README.md)
- Field model lighting: [`../model/README.md`](../model/README.md)
- Field movement: [`../movement/README.md`](../movement/README.md)
- Field camera projection: [`../camera/README.md`](../camera/README.md)
- Water splash quirk: [`./water_splash/README.md`](./water_splash/README.md)
