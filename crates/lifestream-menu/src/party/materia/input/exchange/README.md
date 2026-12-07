# Purpose

- Handle Materia Exchange selectors and transactions.

# Responsibilities

- Navigate character loadouts and stock destinations.
- Retain the selected exchange source until confirmation or cancellation.
- Request validated game-owned exchanges and report their presentation outcomes.

# Key Files

- [`mod.rs`](./mod.rs): Exchange dispatch and character helpers.
- [`equipment.rs`](./equipment.rs): character equipment positions and source selection.
- [`stock.rs`](./stock.rs): stock destinations.
- [`row.rs`](./row.rs): weapon-row, armor-row, and loadout operations.

# Integration Links

- Materia input: [`../README.md`](../README.md)
- Materia screen: [`../../README.md`](../../README.md)
- Memory Exchange API: [`../../../../../../../state/src/materia/README.md`](../../../../../../lifestream-state/src/inventory/materia/README.md)
