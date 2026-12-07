# Purpose

- Hold field opcode parsing definitions and shared operand types.

# Responsibilities

- Decode field bytecode into typed instructions and validated operands.
- Describe instruction control flow, jump targets, and yielding behavior.
- Supply opcode metadata for dispatch and inspection tools.

# Key Files

- [`mod.rs`](./mod.rs) - `FieldOpcode`, deterministic jump targets, and yield classification.
- [`table.rs`](./table.rs) - Byte layout, native mnemonic and size of every opcode, shared with `test2`.
- [`akao.rs`](./akao.rs) - AKAO operation enum and parsing.
- [`cmusc.rs`](./cmusc.rs) - CMusc sound command enum and parsing.
- [`types.rs`](./types.rs) - Shared operand helper types.
- [`kawai.rs`](./kawai.rs) - KAWAI sub-operation enum, EYETX, AMBNT, LTMAT/LTMATP, LIGHT, shallow-water splash, SBOBJ, SHINE, and reset command types, and variable-length payload parser.

# Integration Links

- Parent src index: [`../README.md`](../README.md)
- Script parser consumer: [`../script/single.rs`](../script/single.rs)
- Shared memory banks: [`../../../memory/src/lib.rs`](../../../lifestream-state/src/lib.rs)
