# Purpose

- Define default keyboard and gamepad mappings for semantic input.

# Responsibilities

- Define gameplay and debug bindings and analog input thresholds.
- Apply and customize physical bindings, including conflict resolution.
- Leave sampling, repeats, and fixed-frame input latching to the parent module.

# Key Files

- [`bindings.rs`](./bindings.rs): default configuration table.

# Integration Links

- Input runtime: [`../player_input`](mod.rs)
- Source overview: [`../README.md`](../README.md)
- Menu consumers: [`../menu/README.md`](../../../lifestream-menu/src/README.md)
