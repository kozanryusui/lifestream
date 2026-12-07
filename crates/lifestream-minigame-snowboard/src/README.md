# Purpose

Run the snowboard minigame: the Icicle Inn descent and the Gold Saucer
snowboard game.

# Responsibilities

- Simulate the run at 60 Hz: course tracking, rider physics and states,
  animation scripts, camera, course objects, records, ghost, HUD state and
  sounds.
- Hold the course, rider, object and HUD tables of the executable as typed
  Rust data that `tools gen snowboard-tables` writes.
- Load the TMD models and textures of `snowboard-us.lgp`.
- Present the run with a Bevy camera, rebuilt world meshes, sky and HUD quads
  and audio messages.
- Switch the fixed clock to 60 Hz while the scene runs, write the records or
  the exit route to game memory and return to the field.

# Key Files

- [lib.rs](lib.rs) registers the scene lifecycle and the fixed-tick sets.
- [sim/mod.rs](sim/mod.rs) owns the run state and the tick order.
- [sim/phase.rs](sim/phase.rs) runs the intro, race, finish, result and menu phases.
- [sim/objects/mod.rs](sim/objects/mod.rs) spawns and runs the course objects.
- [scene.rs](scene.rs) starts the run, writes the results and requests the return field.
- [view/mod.rs](view/mod.rs) presents the run.

# Integration Links

- [Workspace overview](../../../README.md)
- [TMD parser](../../lifestream-formats/src/tmd.rs)
- [Table generator](../../../tools/src/generate/snowboard_tables.rs)
