# Catalog file formats

This folder documents every file format of a test2 catalog: what each value
does in the game, which values are valid, and which rules tie files
together. Use it to edit a catalog without reading the compiler.

test2 is experimental, and these formats are subject to change.

Script files (`.fasm`, `.aiasm`, `.wmasm`, `.basm`, `.casm`, `.tasm`,
`.fftext`, `.def`) have their own manuals in [`../languages/`](../languages/).

## Index

| Catalog path | Page |
| --- | --- |
| **Shared** | |
| `**/<stem>.toml` with `<stem>.png` | [Texture](common/texture.md) |
| `**/<part>.mesh`, `effects/**/<stem>.mesh` | [Mesh](common/mesh.md) |
| `models/{field,world}/<model>/parts/<part>.toml`, `effects/**/<stem>.rsd` | [Part descriptor](common/rsd.md) |
| `models/{field,world}/<model>/skeleton.toml`, `effects/**/<stem>.hrc` | [Field and world skeleton](common/skeleton.md) |
| `animations/{field,world}/**/<stem>.anim` | [Field and world animation](common/animation.md) |
| **Fields** | |
| `fields/maplist.toml` | [Field list](field/maplist.md) |
| `fields/<field>/field.toml` | [Field root](field/field.md) |
| `fields/<field>/models.toml` | [Field models](field/models.md) |
| `fields/<field>/camera.toml` | [Field camera](field/camera.md) |
| `fields/<field>/walkmesh.walk` | [Walkmesh](field/walkmesh.md) |
| `fields/<field>/navigation.toml` | [Navigation: exits, triggers, arrows, bounds](field/navigation.md) |
| `fields/<field>/encounters.toml` | [Field encounters](field/encounters.md) |
| `fields/<field>/background/` | [Field background](field/background.md) |
| `models/field/<model>/model.toml` | [Field model](field/model.md) |
| `fields/<field>/entities/*.fasm`, `definitions.fasm`, `en.fftext`, `tutorial.tasm` | [Field language](../languages/FIELD.md), [text](../languages/TEXT.md), [tutorial](../languages/TUTORIAL.md) |
| **Battle** | |
| `battle/enemies/<enemy>/enemy.toml` | [Enemy](battle/enemy.md) |
| `battle/formations/formation<N>/formation.toml` | [Formation](battle/formation.md) |
| `battle/collections/collection<N>.toml` | [Scene collection](battle/collection.md) |
| `battle/attacks.toml` | [Attacks](battle/attacks.md) |
| `battle/battle_square.txt` | [Battle Square handicaps](battle/battle_square.md) |
| `models/battle/<model>/` (`model.toml`, `skeleton.toml`, `parts/`, `weapons/`, `textures/`) | [Battle model](battle/model.md) |
| `models/battle/<model>/clips/*.motion`, `limits/<stem>/clips/` | [Battle motion](battle/motion.md) |
| `models/stage/stage_<nn>/` | [Battle stage](battle/stage.md) |
| `battle/**/*.aiasm`, `battle/cameras/*.casm`, `models/battle/<model>/actor.basm` | [Battle AI](../languages/BATTLE_AI.md), [camera](../languages/CAMERA.md), [actor](../languages/ACTOR.md) |
| **Battle effects** | |
| `effects/**/<stem>.sprites` | [Sprite table](battle-effects/sprites.md) |
| `effects/**/<stem>.lmesh`, `battle_files/*.lmesh` | [Effect mesh](battle-effects/lmesh.md) |
| `effects/**/<stem>.displacement`, `battle_files/*.displacement` | [Displacement](battle-effects/displacement.md) |
| `effects/**/<stem>.geo`, `.script` | [Effect text files](battle-effects/text.md) |
| `battle_files/<stem>/` | [Direct packages](battle-effects/direct.md) |
| **Kernel** | |
| `kernel/items.toml`, `weapons.toml`, `armor.toml`, `accessories.toml` | [Inventory records](kernel/inventory.md) |
| `kernel/materia.toml` | [Materia](kernel/materia.md) |
| `kernel/commands.toml` | [Commands](kernel/commands.md) |
| `kernel/characters.toml` | [Character growth](kernel/characters.md) |
| `kernel/initial_state.toml` | [New game state](kernel/initial_state.md) |
| `kernel/texts/*.fftext` | [Kernel texts](kernel/texts.md) |
| **World map** | |
| `world/<map>/terrain/` (`terrain.toml`, `mesh_<mm>.terrain`) | [Terrain](world/terrain.md) |
| `world/texture_animation/` | [Texture animation](world/texture_animation.md) |
| `world/destinations.toml` | [World exits](world/destinations.md) |
| `world/encounters.toml` | [World encounters](world/encounters.md) |
| `models/world/<model>/model.toml`, `textures/world/` | [World model and textures](world/model.md) |
| `world/**/*.wmasm`, `world/en.fftext` | [World language](../languages/WORLD.md) |
| **Media** | |
| `music/tracks.toml`, `music/*.ogg`, `music/*.wav` | [Music](media/music.md) |
| `movies/*.avi`, `movies/*.camera` | [Movies and movie cameras](media/movies.md) |
| `sound/*.wav` | [Sound effects](media/sounds.md) |
| **Screens** | |
| `menu/` | [Menu textures](menu/menu.md) |
| `credits/` (`people.txt`, textures) | [Credits](credits/credits.md) |
| `disc/` | [Disc change and game over screens](disc/disc.md) |
| `tutorials/` | [Tutorial language](../languages/TUTORIAL.md) |
| `definitions.def` | [Shared declarations](../languages/COMMON.md) |

## Conventions

- **Versions.** Every TOML file starts with `schema_version = 1`. Text formats
  start with a header line such as `mesh 1`.
- **Unknown keys are errors.** A misspelled key is reported, not ignored.
- **Ranges** are inclusive: `0 to 255`. A word is 32 bits (`0` to
  `0xFFFFFFFF`), a halfword 16 bits.
- **Colors** are `0xAARRGGBB` unless a page says otherwise.
- **Units.** Each parameter states its unit. "Model units" are the
  coordinates of the native files; each page states the frame rate that its
  frame counts use.
- **IDs.** Values that select a record of another file are native IDs. The
  decompiler adds a `# name` comment; the compiler ignores comments, so a
  comment can be stale after an edit. See
  [comments on IDs](../languages/COMMON.md#comments-on-ids).
- **Named values.** Values whose meaning the game fixes (elements,
  statuses, flags, selector codes) are names. A selector is a string
  (`layout = "back_attack"`). An unnamed selector value is its integer, and
  an unknown name gives ``"`key` needs <names>, or an integer from 0 to N"``.
  IDs of records that mods can add (items, attacks, enemies) stay numbers.
- **Bit fields.** Every bit of a bit field has its own boolean key, and
  the compiler requires all of them, so no bit is left out by accident.
  The key is the bit name with a prefix per field (`element_fire = true`,
  `element_ice = false`), or the plain bit name in a sub-table of the
  field (`[attack.elements]` followed by `fire = true`). A bit without a
  known name is `unknown_<n>`, where `n` is the bit number. A key is
  always `true` when the named behavior applies: for a field that the game
  stores active low, `true` stands for a clear native bit. A missing key
  gives ``"`key` needs `true` or `false`"``, and a misspelled key gives
  ``"unknown key `key`"``. Line-based text tables (sprites, effect meshes,
  world terrain) instead list the names of the set bits after the fixed
  fields of a record; a name that is not listed is a clear bit.
- **Layout keys.** Some keys only keep the text layout or leftover bytes of a
  stock file so that it rebuilds byte for byte. The pages mark them as having
  no effect. New content can leave them out.
- **Diagnostics.** The compiler reports errors (the file does not compile)
  and warnings (the file compiles, but the result is suspect). Each page
  lists its messages.

## Page layout

Each page has these sections; a section without content is left out.

1. **Purpose**: what the file does in the game (the opening paragraph).
2. **Location**: catalog path and native file.
3. **Example**: a short stock excerpt.
4. **Structure**: the syntax and record order.
5. **Parameters**: type, range, default, and effect of every key or field.
6. **Invariants**: rules that the type cannot express, including rules that
   tie files together.
7. **Diagnostics**: the compiler messages and their causes.
8. **Rebuild**: what a stock rebuild changes, and why the game ignores it.
9. **Unknowns**: parameters whose effect is not known.
10. **Sources**: the code behind the page.

An effect says what changes in the game when the value changes, not how the
executable processes it.
