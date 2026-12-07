# Purpose

- Provide the game state that the VMs and the engine crates share.
- Encapsulate field bank addressing rules and literal-bank behavior.

# Responsibilities

- Own persistent game data and temporary script memory.
- Expose typed character, party, inventory, configuration, and clock operations.
- Enforce mutation invariants without owning engine presentation or catalog calculations.
- Encode and restore native saves and autosave snapshots.

# Key Files

- [`Cargo.toml`](./Cargo.toml) - Crate manifest.
- [`src/lib.rs`](./src/lib.rs) - Crate modules and public re-exports.
- [`src/core.rs`](./src/core.rs) - [`FF7Memory`](./src/core.rs) storage and construction.
- [`src/clock.rs`](src/script/clock.rs) - Persistent game-clock operations.
- [`src/bank.rs`](src/script/bank.rs) - Script-bank identities and width-aware reads and writes.
- [`src/runtime.rs`](src/script/runtime.rs) - Disc, field reset, previous-map, and battle state.
- [`src/snapshot.rs`](src/persistence/snapshot.rs) - Top-level autosave projection.
- [`src/savemap_snapshot`](src/persistence/savemap_snapshot/mod.rs) - Savemap autosave projection.
- [`src/config.rs`](src/configuration/storage.rs) and [`src/config_serde.rs`](src/persistence/config_serde.rs) - Typed runtime configuration data model, binary codec, and autosave adapter.
- [`src/character.rs`](src/character/record.rs) - Character-record lookup and PHS policy.
- [`src/party.rs`](src/party/slots.rs) - Active-party access and mutations.
- [`src/menu.rs`](src/menu/policy.rs) and [`src/menu_display.rs`](src/menu/display.rs) - Party-menu policy and display values.
- [`src/name_entry.rs`](src/character/name_entry.rs) - Name defaults and late-join record preparation.
- [`src/item.rs`](src/inventory/item.rs) and [`src/item_storage.rs`](src/inventory/item_storage.rs) - Item facade methods and savemap table mutations.
- [`src/materia/`](src/inventory/materia/README.md) - Materia storage, checked locations, stock policy, and equipped-materia transactions.
- [`src/restriction.rs`](src/menu/restriction.rs) - Shared flashback restriction policy for party actions.
- [`src/equipment_types.rs`](src/character/equipment_types.rs) - Typed Equip identities, policy results, and materia capacities.
- [`src/equipment.rs`](src/character/equipment.rs) - Savemap equipment and inventory transactions.

# Integration Links

- Root guide: [`../README.md`](../../README.md)
- Field VM consumer: [`../vm/field/README.md`](../lifestream-vm-field/README.md)
- Lifestream save module: [`../lifestream/src/save/README.md`](../../lifestream/src/save/README.md)
