# Purpose

- Rebuild and validate `flevel.lgp` output for field music mutation.

# Responsibilities

- Preserve payload bytes for every untouched archive member.
- Verify member paths and the requested AKAO song identifier before installation.
- Remove temporary output when writing or validation fails.

# Key Files

- [`archive.rs`](./archive.rs) owns temporary archive creation and verification.

# Integration Links

- Field music operations: [`../tool`](../tool/mod.rs)
- Command support overview: [`../README.md`](../README.md)
