# Purpose

Run the submarine minigame: the Junon story chase and the Gold Saucer
submarine missions.

# Responsibilities

- Simulate the mission at 30 Hz: map and mines, player submarine and camera,
  enemy paths and lock-on, torpedoes, sonar pulse, timer, result, HUD state
  and sound mix.
- Hold the mission, model, tuning and HUD tables of the executable as typed
  Rust data that `tools gen submarine-tables` writes.
- Load the HUD sheets of `sub.lgp`.
- Present the mission with a Bevy camera, rebuilt world meshes, HUD quads and
  audio messages.
- Write the mission result to game memory and return to the field.

# Key Files

- [lib.rs](lib.rs) registers the scene lifecycle and the fixed-tick sets.
- [sim/mod.rs](sim/mod.rs) owns the run state, the tick order and the result.
- [sim/enemy.rs](sim/enemy.rs) moves the enemies and runs the lock-on.
- [sim/torpedo.rs](sim/torpedo.rs) moves the torpedoes.
- [scene.rs](scene.rs) starts the mission, writes the result and requests the return field.
- [view/mod.rs](view/mod.rs) presents the mission.

# Integration Links

- [Workspace overview](../../../README.md)
- [Table generator](../../../tools/src/generate/submarine_tables.rs)
