# Purpose

Compile and execute battle AI programs through a synchronous combat host.

# Responsibilities

- Compile reachable instructions and preserve source groups, aliases and byte counters.
- Execute width-bearing scalar and actor-vector values within stack and work bounds.
- Retain actor scratch and party substitutions for the battle session.
- Resolve memory alignment and synchronous combat, action, text and persistent-bank operations.
- Expose programs and sessions that the `battle-vm` commands of the tools crate list and trace.

# Key Files

- [lib.rs](lib.rs) exposes programs and session execution.
- [program/mod.rs](program/mod.rs) owns group selection and reachable control flow.
- [runtime.rs](runtime.rs) runs invocations; [value.rs](value.rs) preserves operand semantics.
- [host.rs](host.rs) defines synchronous combat access and latched outputs.

# Integration Links

- [VM workspace](../../README.md)
- [Battle formats](../../lifestream-formats/src/battle/README.md)
- [Inspection commands](../../../tools/README.md)

Run `cargo run -p tools -- battle-vm inspect`
to compile all scene collections and kernel party scripts. Add `--collection 231 --listing`
for typed listings; `--party-only` selects kernel scripts.

Run `cargo run -p tools -- battle-vm run --collection 67 --group 0 --kind 3`
to inspect Mystery Ninja's persistent-byte write. Select `--arena party` or
`--arena formation` for those owners. `--kind` accepts raw kind numbers in execution
order; `--repeat` retains session state across passes. `--seed` controls the console
random stream. `--global ADDRESS WIDTH VALUE` applies a global fixture override
before each invocation after actor-mask refresh. `--status ACTOR ADDRESS WIDTH VALUE`
initializes actor fixture state. Both accept decimal or `0x` hexadecimal operands.
The console starts with neutral affinities, HP 1000, MP 100 and level 10. It prints
accepted side effects and does not resolve queued attacks or advance ATB.
