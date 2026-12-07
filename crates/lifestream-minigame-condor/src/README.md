# Purpose

Run the Fort Condor minigame: the preparation and the battles that field
`convil_2` starts.

# Responsibilities

- Simulate the battle at 60 Hz: unit purchase and placement, enemy waves,
  unit behaviours on the walkmesh, melee and ranged combat, explosions, events,
  UI modes, HUD state and sounds.
- Hold the sprite, model frame and marker tables of the executable as typed
  Rust data that `tools gen condor-tables` writes.
- Load the tables, textures, help image and unit models of `condor.lgp`.
- Present the battle with a map backdrop, unit models, HUD quads and audio
  messages.
- Write the results and the gil to game memory and return to the field.

# Key Files

- [lib.rs](lib.rs) registers the scene lifecycle and the fixed-tick sets.
- [sim/mod.rs](sim/mod.rs) owns the battle state, the frame codes and the reset.
- [sim/control.rs](sim/control.rs) runs the input, the cursor, the commands and the UI modes.
- [sim/behaviour.rs](sim/behaviour.rs) updates the units; [sim/classes.rs](sim/classes.rs), [sim/movement.rs](sim/movement.rs) and [sim/melee.rs](sim/melee.rs) hold the behaviours.
- [sim/hud.rs](sim/hud.rs) builds the HUD draws.
- [scene.rs](scene.rs) starts the battle, writes the results and requests the return field.
- [view/mod.rs](view/mod.rs) presents the battle.

# Integration Links

- [Workspace overview](../../../README.md)
- [Table generator](../../../tools/src/generate/condor_tables.rs)
