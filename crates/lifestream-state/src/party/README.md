# Purpose

- Manage menu party, field party, and reserve selection.

# Responsibilities

- Own menu and field party orders with explicit membership reconciliation.
- Validate party changes against availability, locks, and membership constraints.
- Preserve valid field slots while repairing duplicates during reconciliation.

# Key Files

- [slots.rs](./slots.rs): Active-party access, replacement, swaps, row changes, and menu-party reset.
- [field.rs](./field.rs): Persistent field slots, replacement sentinels, and membership reconciliation.
- [selection.rs](./selection.rs): Checked party/reserve exchanges and roster identities.

# Integration Links

- [Memory source overview](../README.md)
- [Character records](../character/README.md)
- [Script banks](../script/README.md)
