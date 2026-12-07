# Purpose

- Own checked changes to saved character records.

# Responsibilities

- Resolve character identities and expose snapshots for engine catalog resolution.
- Apply equipment, recovery, progression, name, Limit and availability operations with checked writeback.
- Preserve materia and clamp committed derived vitals during character changes.
- Capture and restore demonstration loadouts through host-owned snapshots.

# Key Files

- [record.rs](./record.rs): Character lookup, snapshots, availability, locking, and bounded renaming.
- [equipment.rs](./equipment.rs): Equipment inventory transactions and derived-vital application.
- [equipment_types.rs](./equipment_types.rs): Equipment identities, capacities, and derived vitals.
- [cloud_loadout.rs](./cloud_loadout.rs): Cloud demonstration loadout capture and restoration.
- [name_entry.rs](./name_entry.rs): Name defaults and late-join character preparation.
- [limit.rs](./limit.rs): Learned Limit selection and gauge clearing.
- [recovery.rs](./recovery.rs): Snapshot-checked recovery, item effects, and cost commits.
- [progress.rs](./progress.rs): Batch character and born-materia commits guarded by saved snapshots.
- [item_effect.rs](./item_effect.rs): Source bonuses, status changes, and Limit-learning effects.

# Integration Links

- [Memory source overview](../README.md)
- [Inventory transactions](../inventory/README.md)
- [Party membership](../party/README.md)
