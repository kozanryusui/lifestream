# Purpose

- Provide presentation and list widgets shared by game menu screens.

# Responsibilities

- Draw character summaries from resolved state using shared UI resources.
- Move list selections and play the row transition with each screen's movement rules.
- Leave interaction, screen layout, and content lifetime with callers.

# Key Files

- [`character_summary.rs`](./character_summary.rs) - Name, level, HP/MP, status, and underbar rendering.
- [`scroll_list.rs`](./scroll_list.rs) - `ScrollList`, `ListShape` movement rules and the `RowScroll` transition.
- [`mod.rs`](./mod.rs) - Widget module boundary and exports.

# Integration Links

- Parent menu module: [`../README.md`](../README.md)
- UI framework: [`../../ui/README.md`](../../../lifestream-ui/src/README.md)
