# Purpose

- Render the pages and modal windows of the field shop menu.
- Keep page-specific presentation separate from shop state and transactions.

# Responsibilities

- Render shop pages, quantity dialogs, details, and equipment comparisons.
- Own page hierarchies and typed handles for retained content.
- Update transaction and selection-dependent regions using shared UI widgets.

# Key Files

- [`screen.rs`](./screen.rs) and [`page_common.rs`](./page_common.rs) - Screen ownership, common headers, Root, and Sell-category rendering.
- [`entities.rs`](./entities.rs) - Typed page, content, cursor, surface, and modal ownership.
- [`buy.rs`](./buy.rs), [`buy_content.rs`](./buy_content.rs), [`equipment.rs`](./equipment.rs), and [`comparison.rs`](./comparison.rs) - Buy construction and content.
- [`item_sell.rs`](./item_sell.rs) and [`item_content.rs`](./item_content.rs) - Item Sell construction and content.
- [`materia_sell.rs`](./materia_sell.rs), [`materia_content.rs`](./materia_content.rs), and [`materia_detail.rs`](./materia_detail.rs) - Materia Sell construction and content.
- [`offer.rs`](./offer.rs) and [`widgets.rs`](./widgets.rs) - Offer, icon, encoded-glyph, and cursor primitives.
- [`update.rs`](./update.rs), [`update_buy.rs`](./update_buy.rs), [`update_item_sell.rs`](./update_item_sell.rs), and [`update_materia_sell.rs`](./update_materia_sell.rs) - Page update dispatch and page-specific mutations.

# Integration Links

- Shop renderer module root: [`mod.rs`](./mod.rs)
- Shop module documentation: [`../README.md`](../README.md)
- Shared UI module: [`../../../ui/README.md`](../../../../lifestream-ui/src/README.md)
