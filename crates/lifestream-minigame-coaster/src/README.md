# Purpose

Run the Speed Square minigame: the Gold Saucer shooting ride on a rail
track.

# Responsibilities

- Simulate the ride at 60 Hz: track camera, speed, visible world, actors,
  hits, score, HUD state and sounds.
- Load the ride data and textures of `coaster.lgp`.
- Present the ride with a Bevy camera, rebuilt world meshes, HUD quads and
  audio messages.
- Switch the fixed clock to 60 Hz while the scene runs, write the score to game
  memory and return to the field.

# Key Files

- [lib.rs](lib.rs) registers the scene lifecycle and the fixed-tick sets.
- [sim/mod.rs](sim/mod.rs) owns the ride state and the tick order.
- [sim/actors.rs](sim/actors.rs) runs the actor types and the hit tests.
- [scene.rs](scene.rs) starts the ride, writes the score and requests the return field.
- [view/mod.rs](view/mod.rs) presents the ride.

# Integration Links

- [Workspace overview](../../../README.md)
- [Ride data parser](../../lifestream-formats/src/minigame/coaster.rs)
