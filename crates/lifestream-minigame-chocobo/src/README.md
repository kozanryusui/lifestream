# Purpose

Run the chocobo race minigame: the Gold Saucer races that the player
watches and bets on or rides, and the Corel Prison escape race.

# Responsibilities

- Simulate the race at 30 Hz: runners, strategies, stamina, camera rig and
  presets, course objects, tickets, results and sounds.
- Load the course, models, animations and textures of `chocobo.lgp`.
- Present the race, the HUD and the ticket and result screens with Bevy
  cameras, meshes, billboards, screen quads, text and audio messages.
- Write the rank, the prize and the gil to game memory and return to the field.

# Key Files

- [lib.rs](lib.rs) registers the scene lifecycle and the fixed-frame sets.
- [sim/mod.rs](sim/mod.rs) owns the race state and the frame order.
- [sim/runner.rs](sim/runner.rs) moves the runners.
- [scene.rs](scene.rs) starts the race, writes the results and requests the return field.
- [view/mod.rs](view/mod.rs) presents the race.
- [view/screen.rs](view/screen.rs) draws the screen quads of the HUD and the ticket and result screens.
- [data.rs](data.rs) holds the executable tables that `tools gen chocobo-tables` writes.

# Integration Links

- [Workspace overview](../../../README.md)
- [Field minigame hand-off](../../lifestream-field/src/map/minigame.rs)
- [Course parser](../../lifestream-formats/src/minigame/chocobo.rs)
