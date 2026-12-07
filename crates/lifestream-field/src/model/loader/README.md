# Purpose

Prepare required model assets before field acceptance and spawn validated render buffers.

# Responsibilities

- Validate required model dependencies before scene mutation.
- Convert source geometry, materials, skeletons, and animations into runtime assets.
- Keep validated model buffers with the destination `Field` until content loading consumes them.
- Spawn model hierarchies with runtime components and documented optional-asset fallbacks.

# Key Files

- [source.rs](./source.rs) loads source files and resolves optional textures.
- [prepare.rs](./prepare.rs) validates and converts every destination model before acceptance.
- [geometry.rs](./geometry.rs) converts polygon data into the buffers in [payload.rs](./payload.rs).
- [texture.rs](./texture.rs) resolves texture slots and UVs using [model texture conversion](../../../../lifestream-render/src/model/texture.rs).
- [hierarchy.rs](./hierarchy.rs) constructs the transform chain and source-ordered skeleton.
- [spawn.rs](./spawn.rs) installs skinned meshes, materials, and runtime components.
- [components.rs](./components.rs) defines runtime component contracts.

# Integration Links

- [Loader entry point](mod.rs)
- [Parent model system](../README.md)
