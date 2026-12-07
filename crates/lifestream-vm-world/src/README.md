# Purpose

Execute world event programs independently of rendering and the engine's frame rate.

# Responsibilities

- Compile world wordcode and validate reachable instructions and expression depth.
- Own logical entities, event arbitration, interrupted contexts, and temporary memory.
- Advance script execution by logical ticks with explicit wait ownership.
- Apply typed host operations while leaving physical state and completion with the host.
- Expose programs and sessions that the `world-vm` commands of the [tools](../../../tools/README.md) crate inspect and step.

# Key Files

- [lib.rs](lib.rs): Public session and program entry points.
- [vm.rs](vm.rs): Session lifetime, logical-tick contract, and terminal faults.
- [program/mod.rs](program/mod.rs): Compilation, event lookup, and immutable listings.
- [host/mod.rs](host/mod.rs): Synchronous operations and asynchronous feedback.

# Integration Links

- [VM workspace](../../README.md)
- [Persistent memory](../../lifestream-state/src/README.md)
- [World engine](../../lifestream-worldmap/src/README.md)
