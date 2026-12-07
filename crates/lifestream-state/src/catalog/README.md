# Purpose

- Own runtime catalog resources built before interactive scenes begin.
- Join kernel gameplay records, kernel text, and executable-owned prices into item definitions.
- Add the extended equipment of `data/equipment.toml`, which the game data does not have.

# Responsibilities

- Build typed gameplay definitions from kernel data and embedded executable tables.
- Resolve equipment, materia, abilities, prices, and menu-use rules for game consumers.
- Retain encoded names and descriptions for UI presentation.
- Validate catalog joins during required-resource loading.

# Key Files

- [`mod.rs`](./mod.rs) - `ItemCatalog` and its checked lookup APIs.
- [`ability.rs`](./ability.rs) - Materia-granted ability names, descriptions, MP costs, and target-selection properties.
- [`limit.rs`](./limit.rs) - Character-specific Limit attack names and descriptions.
- [`loader.rs`](./loader.rs) - Runtime catalog construction from supplied kernels and embedded prices.
- [`text/mod.rs`](./text.rs) - Encoded kernel sections for runtime message substitutions.
- [`growth/mod.rs`](./growth.rs) - Selected character curves and growth bonus buckets.
- [`item.rs`](./item.rs) - Normal-item identities and definitions.
- [`equipment.rs`](./equipment.rs) - Equipment identities, comparison values,
  effects, growth, materia layouts and linked groups, and eligibility projections.
- [`extended_equipment.rs`](./extended_equipment.rs) - Extended equipment from
  [`data/equipment.toml`](../../data/equipment.toml).
- [`materia.rs`](./materia.rs) - Materia elements, categories, definitions, and sale pricing.
- [`materia_effects.rs`](./materia_effects.rs) - Materia level, character-stat, and support-effect projections.
- [`item_prices.json`](./item_prices.json) - Embedded normal-item and materia buy prices.

# Integration Links

- Source overview: [`../README.md`](../README.md)
- Shop module: [`../menu/shop/README.md`](../../../lifestream-menu/src/shop/README.md)
- Kernel parser: [`../../../formats/src/kernel/README.md`](../../../lifestream-formats/src/kernel/README.md)
