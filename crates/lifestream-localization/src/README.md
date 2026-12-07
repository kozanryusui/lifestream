# Purpose

- Hold the player-visible text that the game data files do not contain, for each language.

# Responsibilities

- Define the executable text by screen in typed structs that `tools gen ui-text` fills from the game executable.
- Hold the handwritten text of Lifestream features that the original game does not have.
- Provide the text of the selected language through the `Localization` resource.

# Key Files

- [lib.rs](./lib.rs): `Localization` resource.
- [game/mod.rs](./game/mod.rs): Executable text types; `game/en.rs` is generated.
- [lifestream/mod.rs](./lifestream/mod.rs): Lifestream text types and the handwritten languages.

# Integration Links

- [Project](../../../README.md).
- [Text generator](../../../tools/src/generate/ui_text/mod.rs).
