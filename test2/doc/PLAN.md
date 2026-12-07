# test2 authoring plan

Status: proposed specification. These documents define the work before
implementation. They do not claim that the commands, schemas, or languages
already exist. User decisions in this plan are requirements; named interfaces
and file extensions are proposals for review.

`test2` will decompile PC game data into an editable catalog and compile the
catalog into rebuilt PC resources and archives. Its companion tools will let
humans and agents discover content, inspect appearance and behavior, and
understand what changes the target game supports.

## Requirements

- Use TOML for configuration and definitions, text for scripts and dense numeric
  content, and documented media formats for images, audio, and external exchange.
- Use visible directories for sources, working state, generated files, and output.
- Explain serialized regions before enabling their round trip. Opaque binary
  payloads are not an authoring format or an implementation shortcut.
- Target the stock PC release first. Rebuild its resources and repack archives.
  Preserve the executable and respect its registration rules and capacities.
- Represent field music through song selections. A music command-stream editor
  is outside this plan.
- Design languages and semantic analysis for a future language server.
- Use a Rust crate with a compiler/decompiler binary and focused companion
  binaries where rendering or interactive inspection needs a different interface.
- Describe capabilities, dependencies, limitations, and required user choices.
  An agent must be able to determine feasibility before making edits.
- Permit new definitions wherever the PC data interface supports them. Report
  cases that need slot reuse or executable changes explicitly.
- Keep new effect behavior out of scope. Reference existing effects and validate
  their required resources and action bindings.

## Specification map

| Read when | Specification |
| --- | --- |
| Designing source files, references, or catalog composition | [Catalog](CATALOG.md) |
| Reviewing concrete source formats | [Catalog formats](formats/README.md) |
| Designing or authoring programs and dialog | [Languages](LANGUAGES.md) |
| Designing discovery, viewing, or capability descriptions | [Tools](TOOLS.md) |
| Adding format support or checking PC feasibility | [Format coverage](FORMAT_COVERAGE.md) |
| Building, comparing, or validating a mod | [Build and validation](BUILD_AND_VALIDATION.md) |
| Resolving terms such as enemy definition and formation | [Domain language](../../CONTEXT.md) |

## Existing ownership

Read the [workspace overview](../../README.md) and
[format source guide](../../crates/lifestream-formats/src/README.md) before changing code.

| Owner | Planned responsibility |
| --- | --- |
| `lifestream-formats` | Checked native decoding and writing; format-level invariants |
| `lifestream-vfs` | Read installation/archive resources; PC output uses rebuilt archives |
| VM crates | Instruction identities, operand semantics, encoding, control-flow validation |
| `test2` library | Source parsing, catalog resolution, linking, capability queries, diagnostics |
| `test2` binary | Decompile, compile, check, format, describe, query, compare |
| Companion binaries in `test2` | Field, model, battle, and world inspection |
| Bevy scene/render crates | Production asset conversion and inspection presentation |
| Existing `tools` | Data analysis and established validation workflows |

The main seam is the resolved catalog. Compilation and viewing consume the same
resolved definitions and diagnostics. Neither a viewer nor a language server
gets its own interpretation of references, types, or target limits.

Native layout belongs in `lifestream-formats`; user source syntax belongs in `test2`.
Instruction encoding belongs beside the existing instruction semantics. These
changes require approval of this cross-crate plan before implementation.

## Planned crate structure

Companion viewer binaries come with the inspection packages.

Keep source analysis usable without Bevy. Put rendering dependencies and
companion binaries behind explicit features or required-feature declarations.
Reuse production conversion and rendering where possible. Their output is a
preview of PC content, not proof of original-PC behavior.

## Work packages

Language specification precedes implementation. The
[language specification index](LANGUAGES.md) contains the grammar, family
references, authoring guide, diagnostic contract, and preservation ledger.
Review those source interfaces before implementing the crate or native writers.

Field authoring has a self-contained [manual](languages/FIELD.md). Its types,
symbolic conditions, variable/point declarations, configuration examples, and
command behavior stay together; there are no separate field opcode/subcommand
authoring pages. Compiler internals remain separate from the author's manual.

Source signatures describe game behavior independently of decoder variants.
The [lowering contract](languages/LOWERING.md) owns split values, selectors,
packing, canonical aliases, and inverse conversion. Do not turn decoder coverage
counts into public operation inventories. Every enabled signature needs both
semantic documentation and a backend mapping; unused entries remain research.

Each package produces reviewed specifications before implementation. A package
may finish for a supported family while another family remains unavailable.
The compiler must name that scope; it must not claim a whole-installation
rebuild by copying unsupported proprietary resources.

| Package | Work and output | Completion criterion |
| --- | --- | --- |
| P0: release and coverage | Fingerprint `./ff7`; inventory native resources, instruction families, writers, discarded fields, executable-owned catalogs, and PC limits | Every inventory entry has an owner, support status, evidence link, and blocking unknowns |
| P1: research and schema freeze | Classify unknown regions; specify each field and instruction needed by the first supported family; publish native registration constraints | No unexplained bytes in that family's exported source; every source field maps to native behavior or declared authoring metadata |
| P2: project and source foundation | Project TOML, catalog identities, release profile, allocation lock, source spans, diagnostics, formatter, dependency graph | The compiler resolves a catalog without writing output; invalid inputs have bounded diagnostics at source locations |
| P3: native writers | Implement checked format writers and deterministic compression/archive framing for the selected families | Forced rebuild reparses and matches documented semantic content, without relying on native payload pass-through |
| P4: languages | Semantic field/world/AI/choreography/render/camera/tutorial source and text, with separate backend bindings | Every enabled signature has documented behavior and inverse lowering; entry aliases, value semantics, relocation, and control flow round-trip |
| P5: discovery and descriptions | `describe`, catalog search, reference queries, capacity reports, state-access analysis | A capability describes prerequisites, dependencies, limits, verification, and unresolved choices; all references point to definitions |
| P6: visual inspection | Focused viewers, pose sheets, scene overlays, coordinate queries, animation-use queries | Artifacts identify the exact catalog, fixture, camera, pose, source references, and preview limitations |
| P7: editable field family | All nine field sections, local models/animations, dialog, music selection, field registration, archive closure | An edited field and its dependency closure rebuild; entry and interaction behavior is checked on the PC target |
| P8: editable battle family | Models, motions, actor programs, AI, attacks, formations, arenas, cameras, scene packing, kernel lookup updates | A changed encounter rebuilds with matching action bindings and executes on the PC target |
| P9: creation and interchange | Constrained glTF exchange, new clips/textures/backgrounds/walkmeshes, supported native identity allocation | New content fits a verified PC registration path, and conversion error/limits are reported before output |
| P10: remaining data families | Gameplay/kernel, world, UI/tutorials, movies, supported audio files, credits, minigames | Each family meets the same source, writer, capability, and PC-validation gates |
| P11: whole catalog and packaging | Rebuild all supported PC archives/resources, publish source and build reports, compose mod edits | A declared complete catalog has no opaque proprietary payloads or unclassified executable requirements |
| P12: editor integration | LSP over the existing source/semantic model, optional higher-level authoring | Editor and CLI diagnostics agree; generated lower-level source has an explicit owner |

Dependencies: P0 precedes family research; P1 precedes enabling a family; P2
precedes its tools; P3 and P4 precede family build verification. P5 and P6 can
advance against resolved source before a whole-game compiler is available.
P9 depends on verified native registration, not merely successful serialization.

The first implementation slice should be chosen after P0/P1. A field is a useful
candidate, but the existing narrow field music editor is not a sufficient basis
for a general field writer. All required archive members must either have a
supported reconstruction path or remain outside the slice's compatibility claim.

## Research gate

For each discarded or unclassified region:

1. Record its native extent, observed values, references, and possible role.
2. Check existing code and reversing evidence before starting new inspection.
3. Trace consumers and construction rules where observed values do not establish
   behavior. Use controlled data changes where needed.
4. Classify it as semantic data, derived layout, proven padding, runtime scratch,
   unused content with a reconstruction rule, or an unresolved blocker.
5. Specify a named source representation or a documented compiler derivation.
6. Rebuild and verify the classification against real data and the PC consumer.

A numeric array named `unknown`
does not satisfy the gate. A region proven irrelevant to loading still needs a
reconstruction rule. Unsupported input gets a diagnostic and a research entry.

Known starting points include animation header words discarded in `a.rs`,
polygon and texture headers, field runtime tile words, scene reserved bytes,
kernel text packets ignored by the runtime parser, audio-reference payload
construction, and exceptional actor stream layouts. These are audit candidates;
their meaning must not be inferred solely from parser field names.

## Target decisions and remaining choices

| Decision | Proposed choice | Why it matters |
| --- | --- | --- |
| First PC profile | Confirmed: original English PC release represented by `./ff7`, profile `pc_original_en` | Filenames, media, encoding, and executable limits vary |
| TOML version | TOML 1.0 syntax | Predictable editor/parser interoperability |
| TOML dependency | Evaluate a maintained parser/editor such as `toml_edit`; obtain dependency approval before adding it | Preserve comments and source spans; avoid inventing partial TOML |
| Catalog editing | A visible base catalog plus named edit layers; explicit allocation lock | Reviewable changes and stable native identities |
| Geometry/pose source | Documented text tables, with explicit standard-format import/export | Avoid opaque numeric buffers and giant configuration arrays |
| New native identities | Enable only proven registration paths; make slot replacement an explicit operation | New names alone do not extend stock executable tables |
| PC execution validation | Original release under an agreed native or Wine setup; manual validation remains available | Lifestream inspection cannot certify original-PC behavior |
| Future Lifestream support | Add deterministic VFS replacement later | Keep the first compiler independent of a new runtime mod format |

Approval of this design does not implicitly install crates or modify an
executable. No estimate assumes that all unclassified regions are easy to
resolve. P0 publishes the research backlog before scheduling implementation.

## Documentation acceptance

Every supported asset field and instruction has units, valid values, behavior,
dependencies, defaults, target restrictions, source examples, and diagnostics.
Every capability distinguishes stock-PC support from preview support. An agent
can discover the operations needed for a request and identify missing facts
without relying on the example prompts or guessed opcode behavior.

These specifications intentionally do not decide the stories, stat policies,
animation choices, or dialog of a user's mod. They define the information and
operations that let the author make those decisions.
