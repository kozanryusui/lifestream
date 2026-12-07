# Native format coverage and PC constraints

Status: proposed audit and support gates. The existing parsers establish useful
read coverage; this inventory does not claim that every byte is classified or
that every new native identity can be loaded by the stock executable.

## Release profiles

A profile identifies a PC data/executable layout through version metadata and
fingerprints of relevant resources. It defines language encoding, filenames,
archive member rules, resource catalogs, and native capacities. The confirmed
first profile is `pc_original_en`, targeting the original English PC release
represented by `./ff7`. P0 records the installation's resource fingerprints.

Data from another release cannot be accepted merely because its first parser
succeeds. Unknown fingerprints produce a profile-selection diagnostic. A future
rerelease profile can reuse proven layouts but needs its own registration/media
and execution evidence. No profile patches executable behavior in this plan.

## Coverage records

Each format/dialect/profile record has separate statuses for read, understood
source export, edit, create, native write, reparse, PC execution, and preview.
Use `available`, `blocked_research`, `unsupported_pc`, or `planned`, with evidence
and scope. Inventory counts do not imply that unknown bytes are harmless.

The coverage report records input resources, format roles, dependencies, output
owners, native capacities, unclassified regions, and required research. Every
resource in a declared export/build scope must be accounted for.

## Format families

| Family and existing source | Editable content | Required reconstruction and research |
| --- | --- | --- |
| LGP, `crates/lifestream-formats/src/lgp/` | Named members and directory disambiguation via catalog ownership | Reuse checked writer; validate native lookup/collisions, TOC, shortcuts, conflicts, alignment, footer, member naming |
| Field container, `crates/lifestream-formats/src/fld/` | All nine sections, entity entries, dialog, music slots | Complete section/header writer, offsets and lengths, LZSS; classify header and runtime words currently discarded or tolerated |
| Field script arena, `lifestream-vm-field` | Typed instructions, entries, aliases, labels, bank operands | Encoding and branch relocation; subcommands, initialization/tails, malformed original entries with evidence-based policy |
| Field background/palettes | Layers, indexed pages, tiles, depths/blends, visibility states, scrolling | Native palette/transparency reconstruction, page selectors, tile metadata and runtime scratch rules |
| HRC/RSD/P | Skeletons, attachment resources, mesh groups, materials and textures | Checked text writers and polygon writer; classify header words, material/runtime fields, native group constraints |
| Field/world `.a` | Native root/joint pose sequences and rotation order | Header/version/reserved-word classification; complete native float writer and compatible ordered skeleton |
| TEX/TIM/TMD | Indexed/direct textures and applicable geometry | Native masks/palette/index semantics, transparent entries, headers, counts, groups and limits; no RGBA-only shortcut for indexed assets |
| Battle split/direct models, `crates/lifestream-formats/src/battle/` | Descriptors, joint forests, meshes, attachments, materials | Role-specific members, native package identity conversion, resource counts; direct and split variants are distinct profiles |
| Battle motions | Clip banks, native poses, weapon/root streams | Packed motion encoder, bit widths, frame/header rules, tolerances and required stream counts |
| Battle actor metadata/programs | Main stream entries, camera/model metadata, actor and render-substream instructions | Aliases, zero pointers, exceptional unused layouts, marker scans, cursor limits, roles and resource references |
| Battle camera banks/words | Poses, eye/focus lanes, instructions | Bank table construction, relocation, dialect distinctions, embedded word program constraints |
| Scene archive, `crates/lifestream-formats/src/scene.rs` | Collections, enemy stats/actions, formations, attacks, cameras, AI | Record writer, gzip chunk packing, reserved values, fixed arenas, matching kernel chunk lookup update |
| Battle AI, `lifestream-vm-battle` | Party/enemy/formation programs, kinds, aliases, inline text | Width-bearing encoding, bit addresses, arena-relative tables and script-relative branches |
| Kernel gameplay, `crates/lifestream-formats/src/kernel/kernel1/` | Commands, attacks, characters/growth, equipment, materia, initial state | Complete section construction including text packets not used by the runtime parser; fixed table limits and understood reserved values |
| Kernel text, `crates/lifestream-formats/src/kernel/kernel2/` | Names/descriptions and formatted messages | Native text token encoding/compression, offsets, counts, companion kernel consistency |
| World MAP/BOT and supporting tables | Terrain, attributes, encounters, destinations, texture timing, messages | Block/packet packing, addressable bounds, native identities and map-family rules |
| World EV, `crates/lifestream-formats/src/world/events/`, `lifestream-vm-world` | Directory keys, programs, event identities | Wordcode encoder, tagged references, entry directory construction and relocations |
| Menu/UI/window/font resources | Images, border/cursor layouts, glyph widths, labels | Native palette/layout/glyph rules, text encoding dependency and executable assumptions |
| Tutorials, `crates/lifestream-formats/src/tut.rs` | Slot entries, buttons, waits, captions and positioning | Native tables, aliases, update-clock units, field-embedded tutorial/reference variants |
| Music index and field selections | Song catalog names/IDs and field-local slot selection | Native indexing/header construction; musical command editing stays outside scope |
| Audio atlas and supported sound files | Sound identity, decoded waveform and supported playback metadata | Atlas offsets, MS-ADPCM/WAV encoding where needed, native limits; retained sample media must be in documented form |
| Movie files and `.cam` | Supported media and synchronized camera packets | Per-profile accepted codec/container, frame/timing relation, native resource/movie registration |
| Credits | Lines, styles, image resources, scroll/timing definitions | Archive resources, text/texture encoding and style constraints |
| Minigame families | Models, textures, course/world tables, supported programs/configuration | A separate schema/registry per game; executable-owned logic limits creation |
| `CO.BIN` | Battle Square handicap table (`asset::battle_square`) | The TIM member that the PC game does not use compiles empty |
| `disc_us.lgp` | Disc change and game over textures (`asset::disc`) | Fixed regions and palette row 0 of each texture |
| `xarch/*.fgt`, `fonts/*.otf` | None: Steam achievement icons (PNG images) and the launcher font | The game does not read them; they stay out of the catalog |
| Saves | Fixture inputs and optional validation snapshots | Existing save codec/checksum use; saves are not assets to repack into game archives |

The audit must also examine shipped resources not recognized by current parsers.
Use the VFS inventory rather than assuming the parser module list is the complete
installation. Shared format names can have role-specific layouts and consumers.

## Executable-owned content

Existing effects, effect dispatch, some resource conversions, shops/prices, and
other tables can be executable-owned even when the runtime exposes generated
data. Classify ownership before making a source definition editable on the PC
target. Runtime JSON resources are not a stock-PC interface.

The catalog may expose understood executable-owned data as read-only reference
definitions needed for linking and discovery. Changing such a definition reports
`unsupported_pc` unless the stock game has a proven external data override.
Executable patch generation and new effect behavior are excluded.

Changing a known effect's resource requires its existing native names and
descriptor expectations to remain satisfied. Enabling arbitrary new effect
IDs or changing callback behavior is not an asset-only operation.

## Creation feasibility

| Requested creation | PC feasibility gate |
| --- | --- |
| New field model/clip | Valid member naming and reference path, compatible skeleton, native counts/encoding, field local binding capacity |
| New field | Valid maplist/native map identity plus every executable lookup/limit exercised by transitions, saves and field/world entry |
| New enemy definition | Scene collection capacity, model package identity mapping, action/AI support, valid allocation or explicit replacement |
| New battle encounter | Formation identity mapping, collection grouping, arena registration, encounter references, scene/kernel lookup consistency |
| New attack | Valid local/kernel namespace and capacity, command family, existing effect and compatible choreography |
| New equipment/item/materia | Existing native table capacity and encoding, inventory/menu/script identity rules; explicit replacement if no free supported slot |
| New arena | Native stage identity/resource conversion and presentation requirements; a new catalog name alone is insufficient |
| New world terrain/event | Addressable map/directory space, fixed native map-family structures and trigger/event semantics |
| New song/sound/movie | Profile-specific media and identity registration, native selection width/catalog limits |
| New minigame content | Data-driven portions of that game's loader and fixed course/resource tables |

None of these rows certifies spare capacity. P0/P1 establishes the specific
profile limits and reservations. Where addition is impossible, capability output
must distinguish replacing a slot from modifying the executable.

Native IDs are often wider than their actual accepted ranges. An unused numeric
value is not evidence of a valid resource slot. Unused shipped resources can
also contain invalid layouts and are not automatically usable templates.

## Confirmed current layout constraints to carry into the audit

- A field entity has 32 script entry slots; valid offset zero is distinct from an
  absent/invalid entry. Field source must preserve shared entries.
- A scene collection has three enemy records, four formation configurations,
  six actor slots per formation, and 32 local attack records.
- Formation AI root tables plus data occupy 512 bytes; enemy AI root tables plus
  data occupy 4096 bytes in the currently parsed collection layout.
- Scene chunks use `0x2000` bytes with up to 16 compressed records and a word
  offset directory. Repacking changes the corresponding kernel lookup.
- The kernel character section exposes a 64-byte
  `scene_bin_chunk_first_block_indices` table. Its exact stock lookup algorithm,
  sentinel/empty behavior, and addressable scene count must be validated before
  implementing a repacker.
- Kernel item families currently parse 128 consumables, 128 weapons, 32 armor,
  32 accessories, and 96 materia records.
- Actor stream role layouts differ. The local legacy enemy package conversion
  covers `0x172` identities; this observed conversion range is not permission
  to allocate every ID in that range.
- Field music reference writing currently converts zero-based song IDs to native
  one-based values bounded to a byte. Non-song entries also occur in that region.

These facts come from current source contracts, including
[scene records](../../crates/lifestream-formats/src/scene.rs),
[kernel characters](../../crates/lifestream-formats/src/kernel/kernel1/character.rs),
[kernel guide](../../crates/lifestream-formats/src/kernel/README.md),
and [field music editing](../../crates/lifestream-formats/src/fld/edit.rs).
They are not a substitute for checking the actual PC consumers.

## Research record requirements

For each unknown region, record the resource role, extent, observed values,
read/write consumers, hypotheses, discriminating experiment, conclusion,
reconstruction rule, and remaining confidence limits. Native offsets belong
in format evidence, not routine authoring-key documentation.

A family becomes source-exportable only when all its serialized content is
semantic or has a proven reconstruction rule. Proven padding/scratch can be
generated canonically. Behavior-sensitive values need typed source fields.
Unexplained arrays stay on the research backlog, not in decompiled source.

Malformed original resources require a case-specific decision. Distinguish
unreachable or unused malformed content from reachable content whose meaning
the current reader discards. Repairs require documented evidence and PC
validation. Parser tolerance does not authorize silently changing the asset.

## Coverage acceptance

The published coverage table identifies unsupported families and exact reasons.
A complete rebuild claims only a fully classified profile and declared resource
set. Family milestones can export a subset and reports, but neither compiler
nor decompiler may present omitted proprietary content as a successful complete
catalog. Standard media can retain a supported original encoding when that
encoding is documented and editable through the relevant external tools.
