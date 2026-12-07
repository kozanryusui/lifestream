# Purpose

Prepare and render model geometry for field, world and battle scenes.

# Responsibilities

- Convert polygon geometry and source colors; generate face normals when absent.
- Prepare skeletons and bind animation targets to model instances.
- Build animation curves with scene-selected endpoint behavior.
- Own visible materials, texture conversion, and shader registration.
- Apply scene-provided lighting and effect uniforms.

# Key Files

- [geometry.rs](geometry.rs) expands polygon groups and constructs meshes.
- [part.rs](part.rs) converts RSD resources into rigid mesh parts.
- [skeleton.rs](skeleton.rs) validates and spawns bone hierarchies.
- [animation.rs](animation.rs) converts poses and binds instance targets.
- [material.rs](material.rs) exposes material state and texture selection.
- [pipeline.rs](pipeline.rs) specializes rigid and skinned meshes.
- [model_material.wesl](model_material.wesl) renders colors, textures, and lighting.
- [texture.rs](texture.rs) converts TEX images and polygon blend settings and keeps indexed palettes for runtime recoloring.

# Integration Links

- [Engine guide](../README.md)
- [Field model owner](../../../lifestream-field/src/model/README.md)
- [World scene owner](../../../lifestream-worldmap/src/README.md)
- [Battle presentation owner](../../../lifestream-battle/src/README.md)
