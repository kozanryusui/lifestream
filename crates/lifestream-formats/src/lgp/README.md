# Purpose

- Implements reading, mutation, and canonical writing for Final Fantasy 7 LGP archives.

# Responsibilities

- Parse archive structure and expose member data.
- Support member replacement while retaining unchanged source data.
- Rebuild archive indexes when writing modified archives.

# Key Files

- [`mod.rs`](mod.rs) defines `LGP`, archive parsing, member access, and mutation.
- [`writer.rs`](writer.rs) emits canonical archives.
- [`layout.rs`](layout.rs) calculates output offsets and archive tables.
- [`hash.rs`](hash.rs) implements shortcut-table filename hashing.

# Integration Links

- [`../lib.rs`](../lib.rs) exports `LGP` from the `lifestream-formats` crate.
- [`../README.md`](../README.md) describes the formats source tree.
