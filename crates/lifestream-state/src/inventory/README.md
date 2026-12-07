# Purpose

- Manage item and materia stock through checked transactions.

# Responsibilities

- Own item, materia, and key-item storage through validated operations.
- Preserve slot identity and progression during inventory rearrangement and transfers.
- Enforce capacity and consumption rules while retaining script-specific mutation semantics.

# Key Files

- [item.rs](./item.rs): Item identities, iteration, and inventory operations.
- [item_storage.rs](./item_storage.rs): Internal item-table mutation.
- [item_menu.rs](./item_menu.rs): Inventory ordering, key-item ownership, and menu context.

# Integration Links

- [Memory source overview](../README.md)
- [Materia transactions](./materia/README.md)
- [Equipment and recovery](../character/README.md)
