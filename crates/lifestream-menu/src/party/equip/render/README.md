# Purpose

- Mount and rebuild Equip window content from authoritative memory and catalog data.

# Responsibilities

- Render equipment summaries, comparisons, and candidate lists using shared widgets.
- Own Equip screen entities, clipped materials, and retained content handles.
- Update affected regions while preserving cursor, window, and scroll ordering.

# Key Files

- [`mod.rs`](./mod.rs): screen construction, retained handles, and refresh boundary.
- [`header.rs`](./header.rs): character portrait, summary, categories, and equipped names.
- [`panels.rs`](./panels.rs): description, materia, growth, and comparison panels.
- [`comparison.rs`](./comparison.rs): seven current and proposed statistic rows.
- [`cursor.rs`](./cursor.rs): category and candidate cursor synchronization.
- [`refresh.rs`](./refresh.rs): view invalidation, candidate-list composition, replaceable roots, row translation, and cursor synchronization.

# Integration Links

- Equip owner: [`../README.md`](../README.md)
- Materia slot and comparison drawing: [`../../../art/draw.rs`](../../../art/draw.rs)
