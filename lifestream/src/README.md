# Purpose

Build the game executable: register the scene crates, apply scene requests and
connect the scenes where one hands over to another.

# Responsibilities

- Parse the command line and register the engine, scene, menu and save plugins.
- Apply scene requests to the scene phases.
- Hand battles, the world map, menus and game over between their scene owners.
- Discover, load and write native saves and transition autosaves.
- Drive development runs from input scripts, screenshots and exit ticks with
  the `dev-tools` feature.

# Key Files

- [main.rs](main.rs): command line, window setup and plugin registration.
- [lib.rs](lib.rs): module wiring.
- [director.rs](director.rs): applies `SceneRequest` to the scene phases.
- [integration/](integration/mod.rs): adapters between battle, world, menu and
  game over scenes.
- [save/](save/README.md): native save and autosave activation and writing.
- [dev_tools.rs](dev_tools.rs): development options and tool plugins
  (`dev-tools` feature).
- [automation.rs](automation.rs): scripted input, screenshots and exit for
  scene runs.
- [control.rs](control.rs): TCP control channel from `--control` for input,
  waits, screenshots and state queries in a running game.
- [field_patch.rs](field_patch.rs): development field patches from
  `--field-patch`.

# Integration Links

- [Workspace overview](../../README.md)
- [Core contracts and resources](../../crates/lifestream-app/src/README.md)
- [Field](../../crates/lifestream-field/src/README.md),
  [world](../../crates/lifestream-worldmap/src/README.md),
  [battle](../../crates/lifestream-battle/src/README.md) and
  [menus](../../crates/lifestream-menu/src/README.md)
- [Game state](../../crates/lifestream-state/src/README.md)
- [Rendering](../../crates/lifestream-render/src/README.md)
