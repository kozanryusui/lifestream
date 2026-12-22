# Purpose

The `tools` binary groups the inspection, generation and test commands of the
project. Run it with `cargo run -p tools -- [--data-path <root>] <group> <command>`;
`--help` on every level lists the commands and options. The data path defaults
to `./ff7`.

# Responsibilities

- Inspect game data through the `lifestream-formats` parsers and the VFS without starting the engine.
- Inspect and step the field, world and battle VMs through their public APIs.
- Generate typed Rust tables and JSON resources from the game executable.
- Run the smoke test over the game and the battle inspector.

# Key Files

| Group | Module | Commands |
|---|---|---|
| `vfs` | [`src/vfs`](./src/vfs/mod.rs) | `unpack`, `check` |
| `tex` | [`src/tex`](./src/tex/mod.rs) | `info`, `border`, `font` |
| `field` | [`src/field`](./src/field/mod.rs) | `debug`, `tile-overlap`, `music`, `akao-scan`, `text-scan` |
| `field-vm` | [`src/field_vm`](./src/field_vm/mod.rs) | `dump`, `check`, `script`, `offset`, `search`, `usage`, `operands`, `run` |
| `world-vm` | [`src/world_vm`](./src/world_vm/mod.rs) | `inspect`, `run` |
| `battle` | [`src/battle`](./src/battle/mod.rs) | `attacks`, `enemy`, `actor-opcodes`, `motion`, `text` |
| `battle-vm` | [`src/battle_vm`](./src/battle_vm/mod.rs) | `inspect`, `run` |
| `randomizer` | [`src/randomizer`](./src/randomizer/mod.rs) | `scan`, `timeline`, `graph`, `compare`, `patch`, `build`, `apworld`, `generate`, `reach`, `terrain`, `world` |
| `save` | [`src/save`](./src/save/mod.rs) | `info`, `edit` |
| `sound` | [`src/sound`](./src/sound/mod.rs) | `extract` |
| `minigame` | [`src/minigame.rs`](./src/minigame.rs) | `bike` |
| `credits` | [`src/credits.rs`](./src/credits.rs) | |
| `gen` | [`src/generate`](./src/generate/mod.rs) | `effect-tables`, `shop-data`, `ui-text` |
| `api` | [`src/api.rs`](./src/api.rs) | `export` |
| `smoke` | [`src/smoke.rs`](./src/smoke.rs) | |

- [`src/main.rs`](./src/main.rs) - Command line and logger setup.
- [`src/data.rs`](./src/data.rs) - Global `--data-path` option and VFS loader.

# Integration Links

- [Workspace README](../README.md)
- [Format parsers](../crates/lifestream-formats/README.md)
- [VFS](../crates/lifestream-vfs/README.md)
- [Field VM](../crates/lifestream-vm-field/README.md), [world VM](../crates/lifestream-vm-world/src/README.md), [battle VM](../crates/lifestream-vm-battle/src/README.md)
- Command catalog for agents: [`AGENTS.md`](../AGENTS.md) "Utility Data Tools"
