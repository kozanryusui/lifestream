# Purpose

- Parse executable-owned game data used by development extraction tools.

# Responsibilities

- Extract shop definitions and prices from the supported game executable.
- Validate the executable layout and export runtime catalog JSON.

# Key Files

- [`executable.rs`](./executable.rs) - Executable shop-data parser and typed extraction records.
- [`output.rs`](./output.rs) - Fixed-table validation and runtime-oriented output mapping.
- [`schema.rs`](./schema.rs) - Serialized shop and price resource schema.

# Integration Links

- Tools crate guide: [`../../../README.md`](../../../README.md)
- Command entry point: [`mod.rs`](./mod.rs)
