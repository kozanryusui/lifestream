# Purpose

- Model saved configuration and editable player choices.

# Responsibilities

- Own saved configuration and new-game defaults while preserving reserved data.
- Expose typed player-editable settings without permitting unrelated state changes.

# Key Files

- [storage.rs](./storage.rs): Configuration binary codec, editable settings, defaults, and character masks.
- [options.rs](./options.rs): ATB, camera, controller, cursor, and magic-order choices.

# Integration Links

- [Memory source overview](../README.md)
- [Persistence codecs](../persistence/README.md)
- [Party policy](../party/README.md)
