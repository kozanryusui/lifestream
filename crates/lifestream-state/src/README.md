# Purpose

- Own the game memory, the kernel catalogs and the character rules, and expose
  checked operations to VM and engine callers.

# Responsibilities

- Construct kernel-initialized memory and own its persistent and transient state.
- Expose checked domain operations while keeping raw mutable storage internal.
- Preserve saved data exactly and prepare it explicitly for gameplay activation.
- Build the item, materia, ability, growth and text catalogs from kernel data.
- Resolve character state from memory and the catalogs without committing changes.

# Key Files

- [core.rs](./core.rs): Memory ownership, kernel construction, and read-only storage views.
- [battle/mod.rs](./battle.rs): Party state, item stock, outcome counting and result publication.
- [character/](./character/README.md): Own checked changes to saved character records.
- [party/](./party/README.md): Manage menu party, field party, and reserve selection.
- [rules/](./rules/README.md): Apply catalog-aware roster, inventory, equipment, materia, recovery, growth and shop transactions.
- [inventory/](./inventory/README.md): Manage item and materia stock through checked transactions.
- [configuration/](./configuration/README.md): Model saved configuration and editable player choices.
- [persistence/](./persistence/README.md): Encode and restore native saves, save extensions and autosave snapshots.
- [new_game_plus.rs](./new_game_plus.rs): New Game+ qualification and carry-over into fresh memory.
- [script/](./script/README.md): Own script bank access, persistent clocks, and field-host runtime values.
- [world](./world/mod.rs): Checked world script addressing and resource-selection inputs.
- [menu/](./menu/README.md): Resolve memory-backed menu policy and presentation values.
- [catalog/](./catalog/README.md): Build the kernel-backed gameplay catalogs.
- [character_state/](./character_state/README.md): Resolve character statistics, abilities, growth and materia effects.

# Integration Links

- [Game state crate overview](../README.md)
- [Data formats](../../lifestream-formats/README.md)
- [Field VM](../../lifestream-vm-field/README.md)
- [Bevy catalog resources](../../lifestream-app/src/resource.rs)
- [Engine save handling](../../../lifestream/src/save/README.md)
