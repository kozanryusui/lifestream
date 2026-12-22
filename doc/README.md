# Purpose

- Describe the features of Lifestream for players.
- Collect the format references that support the Rust workspace.

# Responsibilities

- Describe the player-facing features and the randomizer.
- Keep durable references outside crate-local rustdoc.
- Describe data formats and runtime behavior at a level useful for implementation.
- Route readers to crate-local README files for code ownership and integration details.

# Key Files

- [features.md](features.md) - Features that the original PC release does not have.
- [randomizer.md](randomizer.md) - Randomizer options, play and Archipelago setup.
- [stream-api.md](stream-api.md) - Interface for stream overlays and other programs that read or change a running game.
- [formats/README.md](formats/README.md) - Format documentation index for parsers in the `lifestream-formats` crate.
- [test2/doc/PLAN.md](../test2/doc/PLAN.md) - PC mod authoring specification (experimental).

# Integration Links

- [../README.md](../README.md) - Workspace overview.
- [../formats/src/README.md](../crates/lifestream-formats/src/README.md) - Parser crate source layout.
- [../lifestream-field/src/field/README.md](../crates/lifestream-field/src/README.md) - Field runtime implementation.
