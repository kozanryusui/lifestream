# Purpose

- Encode parsed savemap domains into stable autosave values.

# Responsibilities

- Serialize savemap snapshots using their canonical byte representation.
- Validate snapshot blocks before autosave restoration.

# Key Files

- [`savemap_serde.rs`](savemap_serde.rs) - Canonical savemap autosave codec.

# Integration Links

- Savemap snapshot projection: [`../savemap_snapshot`](mod.rs)
- [Persistence overview](../README.md)
- [Memory source overview](../../README.md)
- Parsed materia values: [`../../../../formats/src/game/README.md`](../../../../lifestream-formats/src/game/README.md)
