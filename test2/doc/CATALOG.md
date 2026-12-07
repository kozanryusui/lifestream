# Editable catalog specification

Status: proposed contract. This specification owns source layout, identity,
configuration, and composition. See [the plan](PLAN.md) for sequencing and
[format coverage](FORMAT_COVERAGE.md) for native feasibility.

## Source formats

| Content | Authoritative editable representation |
| --- | --- |
| Project, definitions, bindings, native allocation, annotations | TOML |
| VM programs | Dedicated assembly files |
| Dialog and formatted labels | Dedicated UTF-8 text markup |
| Meshes, walkmeshes, terrain, animation poses | Versioned text tables with named records |
| Textures and background image pages | PNG with documented index/color semantics |
| Supported music and sound media | Documented standard media plus TOML identity metadata |
| Supported movies | Documented media plus separate camera/timing definitions |
| Reports and capability descriptions | Markdown for reading, TOML for structured output |
| External 3D exchange | glTF/GLB plus explicit conversion metadata |

JSON is not a project authoring format. Standard exchange formats and a future
LSP may use JSON internally because their protocols require it. Images and
documented media are understood assets, not containers for unexplained native
bytes. Proprietary byte arrays, Base64 content, and arbitrary `.bin` attachments
are not permitted in a supported decompilation.

TOML follows [version 1.0](https://toml.io/en/v1.0.0). Definitions use explicit
tables and arrays of tables for repeated named records. Source readers preserve
comments and spans. Rewriting a changed value must not discard unrelated
comments. A formatter preserves comments and explicit native ordering, and
sorts only collections declared unordered by their schemas.

## Project layout

```text
project/
  project.toml
  allocations.toml
  catalog/
    catalog.toml
    definitions.def
    fields/maplist.toml          # field names by field ID
    fields/<field>/
      field.toml
      definitions.fasm
      entities/<entity>.fasm
      camera.toml
      walkmesh.walk
      navigation.toml
      encounters.toml
      models.toml
      background/
        background.toml
        tiles.tiles
        palettes.toml
        legacy.tiles
        pages/*.png
      en.fftext
    models/field/<model>/
      model.toml
      skeleton.toml
      parts/<part>.toml, <part>.mesh
      textures/<stem>.toml, <stem>.png
    models/battle/<model>/
      model.toml               # kind, id, and [battle] settings
      actor.basm               # action and render streams
      skeleton.toml            # joint forest and base motion slots
      parts/p<nn>.mesh         # mesh of joint nn
      weapons/w<nn>.mesh
      textures/t<nn>.toml, t<nn>.png
      clips/anim_<n>.motion    # motion slot n
    models/battle/knight_<nn>/     # Knights of the Round models of magic.lgp
    limits/<stem>/clips/anim_<n>.motion   # Limit motion banks of magic.lgp
    effects/<folder>/              # magic.lgp effect members: .rsd text, .mesh, .toml/.png, .sprites, .lmesh
    battle_files/                  # loose battle files and direct packages
    models/stage/stage_<nn>/
      model.toml               # kind, id, and [stage] draw style
      parts/p<nn>.mesh
      textures/t<nn>.toml, t<nn>.png
    models/world/<model>/          # world models, named after the world model registry
      model.toml
      skeleton.toml
      parts/<part>.toml, <part>.mesh
      textures/<stem>.toml, <stem>.png
    parts/field/<stem>.toml, <stem>.mesh       # parts of several field models
    textures/field/<stem>.toml, <stem>.png     # textures of several field models or none
    textures/flevel/<stem>.toml, <stem>.png    # textures of field/flevel.lgp
    animations/field/<stem>.anim
    animations/world/<model>/<stem>.anim
    textures/world/<stem>.toml, <stem>.png     # terrain, frame, sky, overlay, and map textures
    animations/<skeleton>/<clip>/
      animation.toml
      poses.anim
    battle/
      collections/collection<N>.toml
      enemies/<enemy>/
        enemy.toml
        definitions.aiasm
        ai.aiasm
        en.fftext
      attacks.toml             # attacks of scene.bin and kernel section 1
      battle_square.txt        # co.bin Battle Square handicap table
      formations/formation<M>/
        formation.toml
        ai.aiasm
      arenas/<arena>/arena.toml
      cameras/bank0.casm       # camdat0.bin
      cameras/bank1.casm
      cameras/bank2.casm
      party-ai/<character>.aiasm
    world/
      en.fftext                # messages of all world programs
      <map-family>/
        world.toml
        definitions.wmasm
        events/system.wmasm
        events/models/<model>.wmasm
        events/meshes.wmasm
        terrain/terrain.toml   # BOT packets
        terrain/block_<nn>/mesh_<mm>.terrain
      texture_animation/animation.toml, <frame>.png   # wm.ta
      encounters.toml          # enc_w.bin
      destinations.toml        # field.tbl
    music/
      tracks.toml              # music.idx
      <name>.ogg, <name>.wav   # music_ogg/ and music/ tracks, unchanged
    movies/
      <name>.avi               # movies, unchanged
      en/<name>.avi            # lang-en/movies
      <name>.camera            # moviecam.lgp cameras
    sound/
      <id>.wav                 # audio.fmt slots and audio.dat data, Microsoft ADPCM
    menu/
      <stem>.toml, <stem>.png  # menu_us.lgp textures
      glyph_widths.txt         # WINDOW.BIN glyph width table
    kernel/
      commands.toml
      characters.toml
      initial_state.toml
      items.toml
      weapons.toml
      armor.toml
      accessories.toml
      materia.toml
      texts/<table>.fftext     # kernel2.bin text tables
    movies/
    tutorials/
      <resource>.tasm          # mds7_w, mds7pb, junpb
      en.fftext
    minigames/
    credits/
      <stem>.toml, <stem>.png  # cr_us.lgp textures
      people.txt               # people.bin ending credits lines
    disc/
      <stem>.toml, <stem>.png  # disc_us.lgp disc change and game over textures
  edits/<layer>/
    layer.toml
    assets/
    definitions.def
    annotations.toml
  authoring/
  scenarios/
  work/
    index/
    intermediate/
    previews/
  build/
    pc/
    reports/
```

The importer can omit directories with no supported content. The suite creates
no hidden directory. `work/` is disposable and never contains the only copy of
editable source. `build/` is replaceable output. External working files belong
in `authoring/`; an import operation updates authoritative catalog source.

The base `catalog/` remains editable. Named `edits/` layers are optional and use
the same asset schemas. They separate mods from a reference catalog without
requiring that every user work in layers.

## Project manifest

The proposed minimal project header is valid TOML:

```toml
schema_version = 1
name = "my_mod"
catalog = "catalog/catalog.toml"
allocation_file = "allocations.toml"
layers = ["edits/story/layer.toml"]

[target]
profile = "pc_original_en"

[paths]
work = "work"
output = "build/pc"
reports = "build/reports"
```

| Key | Contract |
| --- | --- |
| `schema_version` | Required positive schema revision; unsupported revisions fail |
| `name` | Required project name used in reports; does not select native IDs |
| `catalog` | Required project-relative path to the base manifest |
| `allocation_file` | Required project-relative native identity and state reservation lock |
| `layers` | Ordered, explicitly selected layer manifests; defaults to empty |
| `target.profile` | Required release profile; must match the imported catalog |
| `paths.work` | Generated working output; defaults to `work` |
| `paths.output` | Staged PC data output; defaults to `build/pc` |
| `paths.reports` | Build reports; defaults to `build/reports` |

Unknown keys are errors. A key absent from a schema cannot silently become a
configuration option. Paths resolve relative to the owning file; asset identities
resolve through the catalog. Imports cannot escape the project or a declared
read-only external root. Output paths cannot overlap source or input data.

## Identity and catalog manifest

Asset identity syntax is `namespace:kind/path`. Examples are
`base:field/eals_1` and `story:enemy/white_soldier`. Namespace and kind are
lowercase ASCII identifiers. Path segments use lowercase ASCII letters, digits,
underscores, and hyphens. Empty segments and `.`/`..` are invalid.

A catalog entry contains `id`, `kind`, `source`, and optional searchable
`display_name` and `tags`. The importer also records the release profile and
native provenance. Source paths are relative to the manifest. The manifest is
the asset index; generated indexes in `work/` may be removed.

Native provenance names the archive or loose resource, member path, numeric
identity, collection/slot when applicable, and source fingerprint. It stores
metadata, not original payloads. The decompiler must account for every input
resource within its declared scope. Unsupported resources appear as failed
coverage entries rather than valid asset definitions.

Every reference has a required kind. An armor cannot satisfy an item-family
reference that requires a consumable. Source names and labels are case-sensitive;
native filenames are validated after target-specific normalization. Display
names and localization aliases are searchable, but are not reference identities.

Enemy IDs can recur with differing definitions across scene collections. Preserve
those definitions independently. Equivalent resources may be shared only after
checking semantic equivalence. The same rule applies to attack IDs with differing
local records and to script entry aliases.

## Definitions and derived values

Each cataloged asset root declares `schema_version` and `id`. Section files
inherit the owning asset identity and declare their applicable schema version.
Their schemas distinguish:

- Semantic values that the author can edit.
- Native encoding choices whose distinction affects content or exact conversion.
- Authoring metadata such as descriptive tags and locations.
- Derived layout values that the compiler calculates.

Offsets, section lengths, checksums, compression tables, and generated pointer
addresses are derived. They must not be manually maintained in configuration.
Native IDs are locked allocation decisions. A source field that stores a raw
native value must explain why that value cannot be expressed semantically.

Finite decimal text must reconstruct finite native floats with sufficient
precision for unchanged imports. Imported NaN/Inf values, unusual encodings, and
signed zero require a documented semantic rule before enabling the format.
Do not silently normalize values the target uses.

## Field configuration contract

`field.toml` owns field identity and the container settings; the section
files have fixed paths in the field folder. It also owns the field music
selection table. It does not invent execution behavior such as
automatically playing a song on entry; scripts select a named music slot.

| Source | Content and units | Dependencies and effects |
| --- | --- | --- |
| `field.toml` | Field identity, named music slots, script header settings, container settings, entity list in native order | Song catalog; music slots compile to native references; list order is the native entity index |
| `camera.toml` | Camera basis, focal/projection values, native field position, logical screen offsets | Walkmesh and background must project consistently; bounds belong to navigation |
| `walkmesh.walk` | Native integer field vertices, triangles, edge adjacency | Movement, placement, exits, triggers; references to triangles must remain valid |
| `navigation.toml` | Exit lines/destinations, trigger lines, helper arrows, camera ranges and restriction | Destination fields/triangles, background states, sound IDs; changes affect navigation and camera follow |
| `models.toml` | Named local model slots, classification, scale, lights, ambient color, named clip slots and speed factors | Models, skeletons, clips; local slots are distinct from script entity IDs |
| `background/background.toml` | Layer definitions, page references, dimensions, scrolling and supported state settings | Tile table, palettes, pages; preserve foreground/model depth relationships |
| `background/tiles.tiles` | Destination/source pixel rectangles, page/palette selectors, depth, blend, parameter/state gates | Background configuration and script visibility state; flattening loses behavior |
| `background/palettes.toml` | Native colors and understood transparency policy | Indexed image pages; palette order and duplicate colors can matter |
| `background/legacy.tiles` | Legacy compact tile tables that the PC game loads but does not draw | None; kept so that a field rebuilds exactly |
| `encounters.toml` | Enabled tables, rates, formation references, weights | Formations and native encounter behavior; changing relative weights is not automatically an exact probability |
| `en.fftext` | Named text entries, substitutions, formatting and timing tokens | Dialog encoding and windows selected in script |
| `definitions.fasm` | Field-wide memory, constant, point, and window declarations | Visible to all entity files of the field; memory declarations are reservations |
| `entities/<entity>.fasm` | Entry blocks of one entity | Entity list, text, gameplay IDs, memory symbols, target fields; actual model/character assignment follows script execution |

Model scale is the raw Q4.12 integer that the native decimal text holds, 0 to
9999; the game divides it by `0x1000`. Units cannot be inferred from Bevy's
current transform chain.

Music entries use named slots and music IDs, the line numbers of `music.idx`.
The writer stores the music ID plus 1. It reconstructs understood
reference headers from the profile. Non-music payloads in the same native region
must receive their own typed representation, such as tutorial source. This
does not authorize editing musical command sequences.

[The field format pages](formats/field/) document the keys and text table
columns of these files.

## Models and animation

`model.toml` selects skeleton, named mesh parts, materials, textures, attachment
points, and applicable actor programs. Field and battle model kinds stay explicit.
`skeleton.toml` records ordered joint identities, parent references, native rest
transforms/lengths, and resource attachment rules. Acyclic hierarchy and compatible
motion binding are required.

`materials.toml` describes vertex-color contribution, texture/palette selection,
transparency, blend, culling, and lighting behavior that the PC target supports.
Palette-indexed sources preserve indexes and duplicate-color identity. RGBA
previews are derived; their loss of index identity is not an import rule.

`animation.toml` records skeleton compatibility, frame rate, rotation order,
pose source, and supported native encoding. Clip looping, partial ranges, and
held poses are playback choices, not guessed from an imported clip's filename.
Annotations can describe an apparent action with confidence and source uses.

Text mesh/pose schemas define headers, record IDs, column names, and units.
`.mesh` contains vertices, normals, UVs, colors, faces, and material groups.
`.anim` contains indexed pose records and joint transforms. `.walk` adds triangle
adjacency. `.tiles` records background tile attributes. Dense tables must remain
readable as lines and support selection by record ID, without arbitrary packed
numeric payloads. Each schema is frozen with its family's research package.

External glTF import is explicit. It checks joint identity, rigid
attachment, supported material behavior, coordinate transform, sampling, and
quantization. The converted text catalog is authoritative. Arbitrary
weighted deformation, procedural materials, and unconstrained bone
translation cannot be accepted without a native representation. [glTF
2.0](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html) is exchange
syntax, not the native model contract.

## Battle configuration

| Definition | Owned content and dependencies |
| --- | --- |
| Collection | Native collection identity and membership of enemy definitions, four formations, local attacks, camera records, formation AI |
| Enemy | Statistics, resistance/status rules, rewards, drops/steals, model identity, action bindings, AI and native flags |
| Attack | Calculation, power, costs, element/status rules, targeting, additional behavior, existing effect selection and name |
| Action binding | Attack identity, actor stream, camera selector; requires model motion and effect/resource compatibility |
| Formation | Arena, enemy slots/placement in native battle coordinates, visibility/targetability, layout, escape/chain rules, setup cameras |
| Arena | Geometry, materials, textures, supported arena presentation metadata |
| Camera | Initial poses and separate typed camera programs |

Slot arrays use named records with explicit native slots when imported. The
compiler preserves imports' slot identities unless an allocation operation
changes them. Capacity is checked at collection level. Export must retain
differences between local and kernel attacks and between model identity and
enemy definition identity.

Native actor choreography belongs to the model; AI belongs to the enemy,
formation, or party owner. Both are referenced in configuration and assembled
separately. Existing effect selection includes the command family and required
resources; an effect number alone is not a sufficient binding.

## Composition and allocation

A layer declares a namespace and explicit asset operations: add, replace, remove,
or derive. Replacement names the expected asset revision. Multiple replacements
of the same revision conflict unless a layer explicitly depends on the preceding
replacement. Layer order alone is not permission to discard another change.

Derivation is an authoring convenience, resolved before compile/view operations.
Use typed overrides with explicit replacement of ordered collections. Avoid a
general patch language with ambiguous array merging. Cyclic derivations fail.
`describe --effective` shows the final definition and the source of each override.

`allocations.toml` records locked native resource names, IDs, slots, and script
kinds. Imported IDs are kept. New allocation
requires a proven free/replacement slot and a target registration rule. Code
generation cannot silently increase executable-owned capacities.

Saved memory that several programs use is declared in `catalog/definitions.def`
and in the `definitions.def` of layers, in the `definitions 1` language of
[COMMON.md](languages/COMMON.md#catalog-declarations). Each declaration states
name, storage, and width or bit; a `##` comment gives its description. These names are visible to every field script
without import. Field-local memory is declared in the field's
`definitions.fasm`. A memory declaration is the reservation of that memory: the
compiler warns about overlapping declarations across the catalog and all fields
(`L023`). Static reads and writes help detect conflicts but cannot prove unused
storage where indirect access exists. Temporary field and battle symbols have
separate lifetimes.

## Migration and source ownership

Schema and language versions are explicit. Migration writes a reviewable diff and
never edits an installation. Binary outputs do not become inputs for normal
catalog compilation. A complete supported source build must work after deleting
`work/` and without reading original proprietary payloads.

Imports, renames, and native reallocations update semantic references through
the common resolver. They preserve comments and refuse ambiguous edits. A future
editor can use the same source locations for definition, reference, and rename
operations. Derived values and generated assembly are identified as such.
