# Purpose

- Route Materia controls to the interaction mode that owns input.

# Responsibilities

- Dispatch semantic input to the active Materia interaction mode.
- Own selection changes and action feedback while delegating mutations to game operations.
- Report refresh and transition outcomes to the screen host.

# Key Files

- [`mod.rs`](./mod.rs): input system and outcome application.
- [`normal.rs`](./normal.rs): socket, header, and stock controls.
- [`check.rs`](./check.rs): command-family and ability-list controls.
- [`arrange.rs`](./arrange.rs): stock sorting, removal, Exchange entry, and Trash confirmation.
- [`outcome.rs`](./outcome.rs): dispatcher outcomes.
- [`exchange/`](./exchange/README.md): Exchange controls.

# Integration Links

- Materia screen: [`../README.md`](../README.md)
- Rendering: [`../render/README.md`](../render/README.md)
- Player input: [`../../../../player_input`](../../../../../lifestream-app/src/player_input/mod.rs)
