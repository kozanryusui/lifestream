# Purpose

- Implement the Materia submenu inside a party-menu session.

# Responsibilities

- Own Materia browsing, Check, Arrange, Trash, and Exchange interaction.
- Present character equipment, installed materia, abilities, and stock.
- Delegate loadout mutations and derived-vital updates to game operations.
- Coordinate screen state, input, and transitions with the party host.

# Key Files

- [`mod.rs`](./mod.rs): system registration and module exports.
- [`state.rs`](./state.rs): focus modes, typed fixed choices, and selector state.
- [`layout.rs`](./layout.rs): window and content geometry.
- [`abilities.rs`](./abilities.rs): learned ability projection for Check.
- [`game/party/materia`](../../../../lifestream-app/src/game/party/materia/mod.rs): catalog-aware mutations that commit affected character vitals.
- [`navigation.rs`](./navigation.rs): stock and party selector movement.
- [`input/`](./input/README.md): focus-specific input dispatch.
- [`render/`](./render/README.md): screen construction and content rendering.

# Integration Links

- Party menu: [`../README.md`](../README.md)
- Shared menu widgets: [`../../widgets/README.md`](../../widgets/README.md)
- Runtime catalog: [`../../../resource/README.md`](../../../../lifestream-state/src/catalog/README.md)
- Memory transactions: [`../../../../../state/src/materia/README.md`](../../../../lifestream-state/src/inventory/materia/README.md)
