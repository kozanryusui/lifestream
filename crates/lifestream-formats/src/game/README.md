# Purpose

- Define game-domain values owned by the `lifestream-formats` crate.
- Preserve typed identities and effects after binary parsing.

# Responsibilities

- Define canonical identities and values for characters, inventory, equipment, materia, and combat rules.
- Validate and serialize domain values at binary format boundaries.

# Key Files

- [`mod.rs`](./mod.rs) - Module declarations and public exports.
- [`ability.rs`](./ability.rs) - Battle command identities, including Item, and materia ability families.
- [`element.rs`](./element.rs) - Element domain values.
- [`equipment.rs`](./equipment.rs) - Equipment stat, attack, defense, immunity, and special-effect collections.
- [`id.rs`](./id.rs) - Character and table identities.
- [`item.rs`](./item.rs) - Packed party-item positions and validated stacks.
- [`limit.rs`](./limit.rs) - Four Limit levels and three attack positions per level.
- [`materia.rs`](./materia.rs) - Materia categories, instances, packed encoding, and Enemy Skill flags.
- [`savemap.rs`](./savemap.rs) - Savemap block layout, save preview values and canonical table sizes.
- [`stat.rs`](./stat.rs) - Character statistics and typed changes.
- [`status.rs`](./status.rs) - Battle and field status-effect identities.

# Integration Links

- Formats source overview: [`../README.md`](../README.md)
- Formats crate overview: [`../../README.md`](../../README.md)
