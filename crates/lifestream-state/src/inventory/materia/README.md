# Purpose

- Implement materia storage, checked locations, and memory transactions.

# Responsibilities

- Own party and stolen materia stock through validated locations.
- Transfer materia among stock, equipment rows, and character loadouts while preserving progression.
- Enforce mutation restrictions and equipment capacity.
- Latch menu category unlocks when eligible materia enters stock.

# Key Files

- [`mod.rs`](mod.rs): module boundary, public exports, constants, and mutation restriction query.
- [`types.rs`](types.rs): checked stock, socket, equipment, and character locations.
- [`storage.rs`](storage.rs): savemap materia-table access and mutation.
- [`stock.rs`](stock.rs): stock facade, insertion, replacement, sorting, and discard policy.
- [`equipment.rs`](equipment.rs): installed-materia access and stock transfers.
- [`transfer.rs`](transfer.rs): cross-character slot, row, and loadout transfers.

# Integration Links

- [Inventory overview](../README.md)
- [Memory source overview](../../README.md)
- [Equipment transactions](../../character/equipment.rs)
- Materia UI consumer: [`../../../../../lifestream-menu/src/menu/party/materia/README.md`](../../../../lifestream-menu/src/party/materia/README.md)
