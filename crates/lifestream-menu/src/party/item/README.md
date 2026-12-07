# Purpose

- Implement Item use, inventory arrangement, and key-item inspection.

# Responsibilities

- Own Use, Arrange, Key Items, and target-selection interaction.
- Present inventory and party state with scrolling and action feedback.
- Delegate item use and sorting to game transactions.
- Report refresh and closure outcomes to the party host.

# Key Files

- [actions.rs](./actions.rs): screen actions producing [typed outcomes](../outcome.rs).
- [refresh.rs](./refresh.rs): region invalidation and incremental presentation updates.
- [state.rs](./state.rs), [input.rs](./input.rs), and [navigation.rs](./navigation.rs): selectors and input lifecycle.
- [confirm.rs](./confirm.rs): game transaction requests, feedback selection, and depletion handling.
- [game/party/inventory.rs](../../../../lifestream-app/src/game/party/inventory.rs): first-pivot partition sorting and item comparison keys.
- [render.rs](./render.rs), [panels.rs](./panels.rs), and [handles.rs](./handles.rs): windows, party summaries, and entity ownership.
- [list.rs](./list.rs) and [quantity.rs](./quantity.rs): clipped inventory and key-item drawing.
- [animation.rs](./animation.rs) and [feedback.rs](./feedback.rs): cursors and Limit feedback.

# Integration Links

- [Party session](../README.md)
- [Character resolution](../../../../lifestream-state/src/character_state/README.md)
- [Catalog](../../../../lifestream-state/src/catalog/README.md)
- [Memory](../../../../lifestream-state/src/README.md)

# Validation

- Target hands remain above portraits on entry, row movement, party cycling, and refresh after item use.
- Navigation, rejected use, and Limit feedback preserve character snapshots.
- Sorting and manual swaps refresh inventory without rebuilding party summaries.
- Successful recovery, Source use, and Limit learning refresh summaries and inventory quantities before drawing.
- Depletion returns to the inventory selector; Save Crystal requests a host-owned return through Main and field resumption.
