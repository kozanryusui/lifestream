# Purpose

- Group parsed script arena data and typed script identifiers under one module tree.

# Responsibilities

- Parse field scripts into an immutable opcode arena.
- Validate entrypoints and preserve malformed or absent script boundaries.
- Define typed script slots and priorities for execution and inspection.

# Key Files

- [`mod.rs`](./mod.rs) - Script module wiring and public re-exports.
- [`arena.rs`](./arena.rs) - `ParsedArena` and jump/entrypoint validation.
- [`single.rs`](./single.rs) - `Script` parser for diagnostic tools.
- [`index.rs`](./index.rs) - `ScriptIndex`.
- [`priority.rs`](./priority.rs) - `ScriptPriority` and priority constants.

# Integration Links

- Parent source index: [`../README.md`](../README.md)
- VM owner: [`../vm.rs`](../vm.rs)
- Entity execution state: [`../entity/README.md`](../entity/README.md)
- Opcode model: [`../opcode/mod.rs`](../opcode/mod.rs)
