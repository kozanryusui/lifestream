# Purpose

Hold the game state and the gameplay catalogs as Bevy resources and own the
application contracts.

# Responsibilities

- Load kernel resources and insert the gameplay catalogs as Bevy resources.
- Own memory transactions and the 30 Hz simulation clock.
- Sample semantic input and retain edges between simulation ticks.
- Persist application preferences and own the scene state, stack and suspension.
- Expose VFS resources, scene requests and native save-file contracts to gameplay plugins.

# Key Files

- [lib.rs](lib.rs) exposes the crate's modules.
- [game](game/README.md) owns memory, scene requests and transactions.
- [resource.rs](resource.rs) wraps the gameplay catalogs as Bevy resources.
- [player_input](player_input/mod.rs) samples and latches input.

# Integration Links

- [Workspace overview](../../../README.md)
- [Application](../../../lifestream/src/README.md)
- [Game state, catalogs and character state](../../lifestream-state/src/README.md)
