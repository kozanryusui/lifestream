# Purpose

- Implement the high-resolution Equip submenu inside a paused party-menu session.

# Responsibilities

- Own character, equipment-category, and candidate selection.
- Present equipment details, comparisons, and available replacements.
- Delegate equipment changes to game transactions and refresh affected views.
- Coordinate input, scrolling, and transitions with the party host.

# Key Files

- [`mod.rs`](./mod.rs): module boundary and system registration.
- [`state.rs`](./state.rs): category, focus, and stable candidate identities.
- [`layout.rs`](./layout.rs): native high-resolution geometry.
- [`candidates.rs`](./candidates.rs): stable inventory filtering and comparison composition.
- [`candidate_input.rs`](./candidate_input.rs): candidate navigation, confirmation, cancellation, transactions, and sounds.
- [`category.rs`](./category.rs): category-focus action precedence, party switching, candidate entry, and transition requests.
- [`navigation.rs`](./navigation.rs): candidate paging, row-slide initiation, and party-switch outcomes.
- [`outcome.rs`](./outcome.rs): typed focus, refresh, and transition results returned by input handlers.
- [`game/party/equipment.rs`](../../../../lifestream-app/src/game/party/equipment.rs): catalog-aware equipment transactions and derived-vital commits.
- [`lifecycle.rs`](./lifecycle.rs): candidate row-animation completion and scroll-origin commits.
- [`render/`](./render/README.md): screen ownership and panel composition.
- [`input.rs`](./input.rs): uncapped focus dispatch, transition execution, outcome application, and view invalidation.

# Integration Links

- Parent party menu: [`../README.md`](../README.md)
- Runtime catalog: [`../../../resource/README.md`](../../../../lifestream-state/src/catalog/README.md)
- Shared widgets: [`../../widgets/README.md`](../../widgets/README.md)
