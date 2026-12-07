# Purpose

- Implement the field shop menu as a submodule of the game-menu transition owner.

# Responsibilities

- Own the active shop definition with the stock and check offers of `ShopExtensions`, page selection, and quantity interaction.
- Present offers, inventory, materia details, and equipment comparisons.
- Delegate purchases and sales to game transactions.
- Coordinate feedback and screen resources with the menu lifecycle.

# Key Files

- [`mod.rs`](./mod.rs) - Shop plugin integration and module exports.
- [`data.rs`](./data.rs) - Direct embedded JSON loading and `ShopData`.
- [`state.rs`](./state.rs) - Screen and selector state.
- [game/party/shop.rs](../../../lifestream-app/src/game/party/shop.rs) - Validated inventory and gil mutations.
- [`render/mod.rs`](./render/mod.rs) - Shop rendering module boundary and shared imports.
- [`render/`](./render/README.md) - Buy, item-sale, materia-sale, page-update, and widget rendering modules.
- [`input.rs`](./input.rs) - Bevy input dispatch and interaction feedback.
- [`interaction.rs`](./interaction.rs) - Cancellation, navigation, and interaction outcomes.
- [`confirmation.rs`](./confirmation.rs) - Confirmation transitions and transaction dispatch.
- [`navigation.rs`](./navigation.rs) - Selector, scroll, and quantity movement.
- [`update.rs`](./update.rs) - Ordered visible UI update dispatch.
- [`layout.rs`](./layout.rs) - Selector strides and row-dependent high-resolution modal geometry.
- [`shop_data.json`](./shop_data.json) - Embedded shop definitions with title indices. Shop text lives in [`lifestream-localization`](../../../lifestream-localization/src/README.md).

# Integration Links

- Parent menu: [`../README.md`](../README.md)
- UI window subsystem: [`../../ui/window/README.md`](../../../lifestream-ui/src/window/README.md)
- Item catalog: [`../../resource/README.md`](../../../lifestream-state/src/catalog/README.md)
