## Purpose

- Loads and processes field character models
- Handles model animations and state transitions
- Positions models correctly in the field environment
- Uploads per-model field lighting state for GPU vertex lighting
- Drives automatic and script-controlled eye blinking through material texture swaps
- Controls player character and NPC appearances

## Responsibilities

- Prepare model assets and construct scene-owned skeletons, meshes, materials, and animation bindings.
- Apply field placement, scale, skinning, and visibility to prepared models.
- Render field lighting, texture changes, and script-controlled model effects.
- Expose model handles and presentation state to field animation and movement systems.

## Joint Hierarchy

Each field model is built with the following transform chain:

| Skin index | Component | Role |
|------------|-----------|------|
| 0 | `FieldModel`, `FieldModelJoints`, `FieldModelMeshEntities` | Logical position and scale. Identity rotation. |
| 1 | `FieldDisplayOffsetJoint` | World-space visual displacement. |
| - | `Visibility` | Field-specific model render gate and render-only native field Z offset of `-10`. |
| 2 | `FieldModelRotationJoint` | Entity facing direction. |
| 3 | *(none)* | Fixed rotation correction (90 deg X + 90 deg Z) and converted per-model scale. |
| 4 | `FieldModelAnimationRootJoint` | Root joint for animation playback. |
| 5+ | `FieldModelJoint` | Skeleton joints loaded from the model file. |

The display and render offsets sit above the rotation joint so their translations remain in world space regardless of entity facing. Movement, collision, camera follow, and walkmesh helpers read the root transform while rendered meshes receive both offsets. The render-offset transform is not a skin joint, so HRC joint indices remain unchanged. GPU lighting receives the active field camera view basis and each propagated joint basis so the same model orientation that reaches rendering also affects directional lighting.

## Key Files

- `mod.rs`: Field-model plugin, state, runtime system registration, KAWAI message registration, and public component re-exports.
- `loader.rs`: HRC/RSD/P/TEX model loading pipeline, root field-model components, phased joint hierarchy construction, render-object collection, and Bevy entity/material setup before field VM entity assignment adds movement state.
- [material.rs](material.rs): Field-facing names for the [engine model material](../../../lifestream-render/src/model/README.md), which owns shader registration, color conversion, blending, and overlay depth bias.
- [animation.rs](animation.rs): Field clip selection, graph registration, and animation bindings using the [model conversion module](../../../lifestream-render/src/model/README.md).
- [inspect](inspect/mod.rs): Frozen-pose captures through production model loading and lighting.
- `color_effect.rs`: Runtime state, VM message application, fixed-update stepping for script-driven color offsets and interpolation, and KAWAI completion writes.
- `transparency.rs`: Depth-only occluder material registration and runtime message application for script-driven model half-transparency.
- `field_model_depth_occluder.wesl`: Fragment shader for depth-only field-model occluders. It samples source texture alpha for cutout coverage and writes no color while the material pipeline still writes depth.
- `lighting.rs`: GPU field-model lighting state upload, ambient floor handling, script-driven custom-lighting matrix state, shallow-water source-color overrides, and material uniform updates.
- `eyes.rs`: HRC-based eye texture identity classification, closed-eye texture selection, root eye state, BLINK/EYETX message handling, and automatic blink updates.
- `shine.rs`: Runtime state, VM message application, render-object preset selection, and shader parameter export for `KAWAI/0D` SHINE.
- `cast.rs`: Selects the figure and clips that stand in for Cloud when another character leads the party.
- `recast.rs`: Changes the loaded figures when the party leader changes.
- `subobject.rs`: KAWAI sub-object index storage, `KAWAI/0A` visibility mask application, and `KAWAI/FF` model-effect reset handling.

## Integration Links

- Parent field systems: [`../README.md`](../README.md)
- Model rendering: [`../../model/README.md`](../../../lifestream-render/src/model/README.md)
- Field animation runtime: [`../animation/README.md`](../animation/README.md)
- Field quirk catalog: [`../quirks/README.md`](../quirks/README.md)
- Water splash quirk: [`../quirks/water_splash/README.md`](../quirks/water_splash/README.md)
- Camera system: [`../camera/README.md`](../camera/README.md)
- Background system: [`../background/README.md`](../background/README.md)
- Field module overview: [`../../README.md`](../README.md)
- Crate-level overview: [`../../../README.md`](../../../../README.md)
- Workspace root overview: [`../../../../README.md`](../../../../README.md)
