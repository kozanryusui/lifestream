# Script and text language specifications

Version: 1. Status: specified for review; no assembler, decompiler, or language
server implementation has started. The first target is `pc_original_en`, the
original English PC release represented by `./ff7`.

This index replaces the earlier language sketch. The linked documents define
source grammar, semantic operations, typed operands, entries, relocation,
execution contracts, text tokens, diagnostics, and editor behavior. Native
research blockers are listed explicitly rather than represented by binary data.

## Reading order

| Need | Specification |
| --- | --- |
| Start writing a script or analyze a mod request | [Authoring guide](languages/AUTHORING.md) |
| Write field scripts, learn the execution model, or implement their grammar | [Field language manual](languages/FIELD.md) |
| Look up a field command or a native field instruction | [Field command reference](languages/FIELD_REFERENCE.md) |
| Learn the rules all languages share: files, names, scopes, saved memory | [Common rules](languages/COMMON.md) |
| Implement domain conversion/encoding | [Compiler/decompiler contract](languages/LOWERING.md) |
| Write world events | [World manual](languages/WORLD.md), [world reference](languages/WORLD_REFERENCE.md) |
| Write enemy, formation, or party AI | [Battle AI manual](languages/BATTLE_AI.md), [battle AI reference](languages/BATTLE_AI_REFERENCE.md) |
| Write battle action streams or render streams | [Actor manual](languages/ACTOR.md), [actor reference](languages/ACTOR_REFERENCE.md) |
| Write battle camera programs | [Camera manual](languages/CAMERA.md) |
| Write menu tutorials | [Tutorial manual](languages/TUTORIAL.md) |
| Write dialogue, battle messages, or captions | [Text manual](languages/TEXT.md) |
| Implement diagnostics or a future language server | [Editor contract](languages/EDITOR.md) |

## Language decisions

- **One set of rules for all languages.** [COMMON.md](languages/COMMON.md)
  defines files, names, scopes, saved memory, statuses, and the shared block
  and expression syntax. Each manual adds its execution model and commands.
- **The owner folder is the compilation unit.** Entries are named blocks in
  source; there are no imports, exports, or TOML code bindings. Entries the
  format lets the compiler recreate are left out, and a fixed layout rule
  recreates the stock tables. Each rule was checked against all stock data.
- **No language for the executable.** Programs and tables inside the
  executable cannot change in a PC data build. Scripts refer to them by
  generated identifiers.
- **One saved-memory address space.** `bank1[0]` to `bank5[255]` name saved
  bytes in every language. Declarations are reservations, and the compiler
  checks overlaps across the project.
- **Field: one statement, one instruction**, because the 8-instruction budget
  per entity and frame makes the count part of the timing. Structured
  `if`/`else`/`loop` blocks spell the native jumps.
- **World and battle AI: expressions.** Their stack code is mechanical in all
  stock data: world statements start with `reset`, AI literals use their
  smallest width. The compiler recreates it exactly from expressions.
- **Actor and camera: one statement per instruction**, because motions and
  waits decide timing. Marker scans are checked on the final bytes. Actor
  streams and camera programs are shared and placed in file order.
- **Text** uses named UTF-8 blocks, typed tokens, strict glyph encoding, and
  compiler-owned terminators and compression.
- CLI and editor analysis share lossless source spans, semantic resolution,
  diagnostics, and reference metadata. A protocol adapter is later work.

## Coverage and preservation ledger

References list the operations of the languages, not every decoder entry.
Encodings that stock data does not use are `absent`. Enabling an operation
requires its behavior and its inverse lowering. Research-gated input cannot
become source-complete through opaque attachments. Proven equivalent
encodings compile canonically; semantic differences are preserved.

All research entries are resolved. A new open question gets the next number
and the status `provisional (Rxx)` or `blocked (Rxx)` on the affected
operations.

| ID | Resolution |
| --- | --- |
| R01 | `SIN`/`COS` use 4096 angle steps per turn and store 16 bits; `SETX`, `GETX`, `SEARCHX` are `absent`; button bit `0x0200` is `alternate` ([field reference](languages/FIELD_REFERENCE.md)). |
| R02 | All `KAWAI` sub-operations are classified, with normalizations for unread bytes ([field reference](languages/FIELD_REFERENCE.md#model-appearance-and-lighting)). |
| R03 | Unused bank nibbles are 0; `SOLID 0x22` normalizes to 1; unused arithmetic forms and `RTPAL2` are `absent` ([field manual](languages/LOWERING.md#field-encodings)). |
| R03 (`TURN`) | The supposed control byte is the high byte of a 16-bit target that is not wrapped to one turn; stock uses spin up to four turns. |
| R03 (audio) | The sound command dispatcher defines the audio commands, aliases, and the `AKAO2` normalization ([field reference](languages/FIELD_REFERENCE.md#music-and-sound)). |
| R04 | Bank offsets are byte offsets in one block; a 16-bit access at byte 255 is an error ([common rules](languages/COMMON.md#saved-memory)). |
| R05 | Stock AI code uses only the instructions and descriptor forms in the [AI reference](languages/BATTLE_AI_REFERENCE.md). The others are `absent`. |
| R06 | AI inline text is never compressed and restricts window color payloads ([text manual](languages/TEXT.md#terminators-and-compression)). |
| R07 | The provisional actor operations are named by effect; the six that stock streams do not use are `absent` ([actor reference](languages/ACTOR_REFERENCE.md)). |
| R07 (`0xA9`) | The skipped byte is always `0xC9` and acts as the loop marker; every stock use is followed by the clip byte and `0xC1`. The source form is `motion.loop_staggered` ([actor reference](languages/ACTOR_REFERENCE.md#motion-and-stream-control)). |
| R07 (`0xB3`) | The flag is `small` in the presentation copy of the actor statuses. |
| R07 (`0xD1`, `0x99`) | The second word goes to the movement task, which does not read it. It is the optional argument `unused`. |
| R08 | Render streams set a texture offset and are at most 128 bytes ([actor manual](languages/ACTOR.md#render-streams)). |
| R09 | Every byte without an operation in its lane is `stop`; `set to=position` continues ([camera manual](languages/CAMERA.md#operations)). |
| R10 | `E8` and `E9` are `{page}`; ligatures and tabs stay tokens; extended pages and unknown `FE` controls are `absent` ([text manual](languages/TEXT.md)). |
| R11 | World, tutorial, and kernel text domains are defined ([text manual](languages/TEXT.md#files-and-domains)). |
| R12 | Stock world code uses none of the unused tags, operators, and commands. They are `absent`, including the route commands `0x33F` to `0x342`. |
| R13 | Camera height, shake, all stock fade types, and `NFADE` are specified; `SCRLO` is `absent` ([field reference](languages/FIELD_REFERENCE.md#camera-and-screen)). |
| R14 | `MENU` helpers, `CHMST`, fills, `DMTRA`, `MINIGAME`, and world arrivals have source forms; `PNAME` is `absent` ([field reference](languages/FIELD_REFERENCE.md#menus-tutorials-and-game-settings)). |
| R15 | Main starts after the `RET` that init executes ([field manual](languages/FIELD.md#init-and-main)). |
| R16 | `contact_button` fires while Confirm is held; `0x32C` is `window.style`; `0x332` is `chocobo.release` ([world reference](languages/WORLD_REFERENCE.md)). |

The exact rebuild of stock files is a check that the languages capture
everything. Differences that are proven to have no effect are normalizations;
[LOWERING.md](languages/LOWERING.md#canonical-output) defines them, and the
manual of each language lists its own.

This ledger records
authoring/decode gaps found while reading current code; it does not assert newly
proven original-game behavior. No new effect language or musical command-stream
authoring is added.

## Documentation and implementation acceptance

Every enabled instruction/token registry entry must state:

- Semantic signature and an independently documented backend mapping.
- Types, ranges, units, and reference kinds.
- Control flow, stack behavior, waits/latches, owner, and lifetime.
- Required configuration/assets and native capacity/registration rules.
- PC behavior, uncertainty, and preview differences.
- Minimal valid source and diagnostics.

The specifications define a future Rust registry that produces CLI help,
reference output, and editor help. Proposed families derive from current evidence;
they are not an implemented registry or proof of every PC contract.

Before implementation, review these language decisions and resolve the affected
research entries. Begin with lossless source/semantic analysis and field source
forms, then add family assemblers with their documented encoding/validation.
Catalog/configuration implementation follows the language interfaces rather
than postponing source design until after writers exist.

Related specifications are [catalog formats](formats/README.md),
[tool capabilities](TOOLS.md), [format coverage](FORMAT_COVERAGE.md), and
[PC build validation](BUILD_AND_VALIDATION.md).
