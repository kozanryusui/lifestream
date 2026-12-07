# Purpose

Run the bike minigame: the Midgar highway chase before the Motorball battle
and the G-Bike arcade game in the Gold Saucer.

# Responsibilities

- Simulate the course at 30 Hz: road slices, scenery lanes, Cloud, the truck,
  the enemies, the boss bike, collisions, camera, HUD state and sounds.
- Load the course tables, models, animations and textures of `high-us.lgp`.
- Present the simulation with Bevy cameras, meshes, sprites and audio messages.
- Write the results to game memory and return to the field that started the run.

# Key Files

- [lib.rs](lib.rs) registers the scene lifecycle and the fixed-frame sets.
- [sim/mod.rs](sim/mod.rs) owns the course state and the frame order.
- [scene.rs](scene.rs) starts the run, writes the results and requests the return field.
- [view/mod.rs](view/mod.rs) presents the simulation.
- [assets.rs](assets.rs) and [tables.rs](tables.rs) load the archive members.

# Integration Links

- [Workspace overview](../../../README.md)
- [Field minigame hand-off](../../lifestream-field/src/map/minigame.rs)
- [Course table parser](../../lifestream-formats/src/minigame/bike.rs)
