# Purpose

- Support the `field_music` command without expanding its command-line entry point.

# Responsibilities

- Resolve field and music selections against installed game data.
- Edit field music references and coordinate verified archive publication.

# Key Files

- [`tool`](./tool/mod.rs) implements listing and mutation operations.
- [`tool/`](./tool/) validates generated archives before installation.

# Integration Links

- Command entry point: [`mod.rs`](./mod.rs)
- Tools crate guide: [`../../../README.md`](../../../README.md)
