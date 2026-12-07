# Purpose

- Own the field VM instance used by the `lifestream` field runtime.
- Advance the VM once per authoritative 30 Hz field frame.

# Responsibilities

- Initialize and run the destination VM against game-owned memory.
- Gate field activation on successful initialization.
- Execute the host calls of field scripts: same-tick work in a module per domain, the other commands as `FieldScript<T>` streams; replay the calls that init scripts recorded.
- Record entity completions and VM signals in `FieldSimulation` for the VM to pull at tick start.

# Key Files

- **[mod.rs](./mod.rs)**: `FieldVmPlugin`, VM resource, initialization, init call replay, the fixed 30 Hz tick system and read-only entity debug snapshots.
- **[host/mod.rs](./host/mod.rs)**: `FieldHostParams`, the field host that answers script reads and applies same-tick script commands per domain module.
- **[script.rs](./script.rs)**: `FieldScript<T>`, the command streams from the host to the consumers that need no host work.
- **[trace.rs](./trace.rs)**: script position trace for `--vm-trace`.
- **[../simulation.rs](../simulation.rs)**: `FieldSimulation`, the script-visible field state.

# Integration Links

- **[../README.md](../README.md)**: Parent field module documentation.
- **[../mod.rs](mod.rs)**: Field plugin setup and fixed-field-frame ordering.
- **[../../README.md](../README.md)**: Source tree overview for the `lifestream` crate.
- **[../../../../vm/field/README.md](../../../lifestream-vm-field/README.md)**: Standalone field VM crate.
- **[../../../../state/README.md](../../../lifestream-state/README.md)**: Shared FF7 memory crate.
