# Purpose

- Parse skeleton text and validate its parent hierarchy.
# Responsibilities

- Read and write skeleton text without loss, keeping comments, length spellings, and line endings.
- Validate declared counts, unique joints, and parent hierarchies while accepting shipped empty skeletons.

# Key Files

- [file.rs](./file.rs) owns the lossless text layer and its nom grammar.
- [parse.rs](./parse.rs) builds the consumer view and owns the hierarchy checks.
# Integration Links

- [Skeleton types](mod.rs)
- [Parent format index](../README.md)
