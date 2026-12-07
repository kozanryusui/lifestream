# Asset source schemas

The data formats of the catalog are documented in [`formats/`](formats/README.md),
one page per format: every key, its range, its effect in the game, its
invariants, and the compiler messages. This file keeps the rules that all
asset schemas share and maps the former sections of this file to their
pages.

## Common rules

- Every TOML source starts with `schema_version = 1`; text formats start
  with a header line such as `mesh 1`.
- Unknown keys are errors.
- Values keep their native units; a viewer's Bevy conversion is not a
  source default.
- Sources refer to records of other files by native ID, with a `# name`
  comment that the decompiler writes and the compiler ignores (see
  [comments on IDs](languages/COMMON.md#comments-on-ids)).
- Keys that only keep the text layout or leftover bytes of a stock file
  have defaults, are written only when a stock file needs them, and have no
  effect in the game.
- Native details that are not yet classified are gated by
  [format coverage](FORMAT_COVERAGE.md); they are resolved before the
  affected asset is accepted, not represented by unknown fields or byte
  payloads.

## Schema publication gate

Before implementing an asset writer, publish its full accepted key and
variant set, units, native mappings, defaults, limits, and examples in
`formats/`. Every accepted key needs a description, and every serialized
region a source field or a documented derivation.

## Former sections

| Section | Page |
| --- | --- |
| Field root, field entities and models | [field/field.md](formats/field/field.md) |
| Field asset files: `models.toml`, `camera.toml`, `walkmesh.walk`, `navigation.toml`, `encounters.toml`, `background/` | [field/](formats/field/) |
| Field model files: `skeleton.toml`, `<part>.toml`, `<part>.mesh`, textures, `<stem>.anim` | [common/](formats/common/), [field/model.md](formats/field/model.md) |
| Battle model files, `<n>.motion` | [battle/model.md](formats/battle/model.md), [battle/motion.md](formats/battle/motion.md), [battle/stage.md](formats/battle/stage.md) |
| Battle effect files | [battle-effects/](formats/battle-effects/) |
| World map files | [world/](formats/world/) |
| Music and movie files | [media/music.md](formats/media/music.md), [media/movies.md](formats/media/movies.md) |
| Sound effect files | [media/sounds.md](formats/media/sounds.md) |
| Menu resource files | [menu/menu.md](formats/menu/menu.md) |
| Credits files | [credits/credits.md](formats/credits/credits.md) |
| Battle Square handicap file | [battle/battle_square.md](formats/battle/battle_square.md) |
| Disc change and game over files | [disc/disc.md](formats/disc/disc.md) |
| Battle data files: `enemy.toml`, `formation.toml`, `attacks.toml`, collections | [battle/](formats/battle/) |
| Kernel records and texts | [kernel/](formats/kernel/) |
