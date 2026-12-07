## Purpose

- Applies FF7 field entity commands to spawned Bevy entities.
- Stores the FF7 VM entity token on the matching field model entity.
- Stores the field-local model index, movement collision, and movement speed state directly on the assigned field entity.
- Stores the FF7 player character binding on the field entity that represents that party member.
- Stores the FF7 talk radius on the field entity that owns the interaction state.

## Responsibilities

- Bind field script identities and playable characters to model entities.
- Own entity interaction properties and apply script-driven updates.
- Detect talk interactions and request the corresponding field scripts.

## Key Files

- [`mod.rs`](./mod.rs): Field entity plugin, local message registration, staged apply systems, and `FieldEntity` component.
- [`assignment.rs`](./assignment.rs): `SetEntityModel` local message and field-entity assignment system that inserts per-field movement, collision, and talk-radius defaults from `EntityModelDefaults`.
- [`facing.rs`](./facing.rs): `SetEntityRotatableState` local message and facing-lock apply system that mirrors the FF7 `+0x37` facing-lock byte.
- [`interaction.rs`](./interaction.rs): Talk interaction detection system. Checks field input status, semantic `Ok` input, proximity, facing angle, and emits talk trigger messages.
- [`interactive.rs`](./interactive.rs): `SetModelInteractive` local message and model-talk interactability system.
- [`player.rs`](./player.rs): `PlayerCharacter` component, `SetEntityPC` local message, and player-binding system.
- [`talk.rs`](./talk.rs): `TalkRadius` component, `SetTalkRadius` local message, and talk-radius system.

## Integration Links

- Parent field module: [`../README.md`](../README.md)
- Field VM overview: [`../vm/README.md`](../vm/README.md)
- Field script entity command stream: [`../vm/script.rs`](../vm/script.rs)
- Field model system: [`../model/README.md`](../model/README.md)
- Parent source overview: [`../../README.md`](../README.md)
