# Tool and capability specification

Status: proposed interfaces. This specification describes the information and
operations that let an author determine feasibility and required edits. It does
not encode the decisions of the example cutscene or enemy requests.

## Binaries

| Binary | Responsibility | Dependencies |
| --- | --- | --- |
| `test2` | Project decompilation/compilation, checking, formatting, capabilities, catalog queries, semantic comparison | Source/semantic library, `lifestream-formats`, VFS, VM instruction definitions |
| `test2-field-view` | Field composition, runtime bindings, walkmesh, camera, background states, scripts/interaction preview | Bevy field and render owners |
| `test2-model-view` | Field/battle/world model appearance, skeleton, parts, motion ranges, texture/palette inspection | Bevy render and applicable model owners |
| `test2-battle-view` | Formation placement, action bindings, AI output, actor/camera playback, combat preview | Bevy battle and render owners |
| `test2-world-view` | Terrain, navigation, destinations, encounters, event-state inspection | Bevy world and render owners |
| Future `test2-lsp` | Editor protocol adapter over the common source/semantic library | LSP transport plus source analysis |

Add another focused binary only when its interaction and dependencies warrant
it. Standard image, audio, and movie tools can consume explicit exports. No need
to build a media workstation into `test2`.

Compiler and companion binaries share source parsing, catalog resolution,
capability metadata, fixtures, and diagnostics. Native inspector code is reused
where it answers the question. Viewers must not define another schema or silently
read installed base resources in place of edited catalog content.

## Command contracts

Command names below define operation scope; exact argument spelling is frozen
with implementation. Every operation has `--help`, a version, and supported
profile information.

| Operation | Inputs | Output and contract |
| --- | --- | --- |
| `test2 decompile` | Installation/data root, release profile, declared scope, destination, symbols files (`--symbols`) | Editable catalog plus coverage report; source installation stays untouched; [symbols](languages/COMMON.md#symbols) replace generated names |
| `test2 symbols extract` | Edited catalog, output file | Symbols file with the descriptive names of memory, entries, and texts; labels are left out |
| `test2 compile` | Project and explicit target/output | Rebuilt resources/archives plus link/validation reports; publication requires valid output |
| `test2 check` | Project, optional scope | Source, reference, target, and capacity diagnostics without modifying source |
| `test2 format` | Source files, check/write mode | Stable comment-preserving formatting; no behavior changes |
| `test2 describe` | Capability, schema key, instruction, asset, or profile | Human-readable explanation or TOML records, with links to reference documentation |
| `test2 query` | Typed search/reference predicate, filters, bounds | Bounded definitions, uses, dependencies, state access, or capacities with stable identities |
| `test2 compare` | Two catalogs/builds and scope | Semantic differences, source mapping, changed allocation and dependency closure |
| `test2 allocate` | Typed native identity/state reservation request | Proposed allocation diff; writes only when explicitly requested |
| `test2 create` | Supported asset kind/template, identity, required inputs | Editable definitions and references; invalid/incomplete native registration is reported |
| `test2 import` / `export` | Asset plus documented interchange profile | Conversion result with units, coordinate transforms, bounds, and error report |
| Viewer capture/playback | Resolved project/assets plus fixture and camera/pose selection | Visual artifact, structured context, trace and preview-support report |

Commands default to readable text. Structured output uses TOML or TSV for flat
tables. Artifacts can combine PNGs, numbered frames, Markdown, and TOML. No
default JSON authoring or result format is required. Protocol adapters may use
their own mandated wire format.

Exit statuses distinguish success, invalid source, unsupported target/input,
failed verification, and environmental failure. Final numeric assignments are
frozen with the CLI. Diagnostics go to stderr; requested records go to stdout.
Interactive prompts are optional; automation receives actionable missing-input
diagnostics instead of blocking terminal questions.

Repeated queries support explicit limits, continuation, kind filters, and
selected output fields. Queries must not flood an agent with an entire installation
to answer a question about an asset. Every result includes its source location
and identity where applicable.

## Capability description contract

A capability is an operation supported by a specific target and tool version.
It is not a promise that any natural-language story can be implemented.

| Required field | Information for a human or agent |
| --- | --- |
| `id`, `title`, `summary` | Stable identity and precise effect of the operation |
| `scope` | Asset kinds, PC profiles, source versions, and tool versions |
| `status` | Available, blocked by research, unavailable on stock PC, or planned |
| `inputs` | Required definitions, user choices, types, units, and valid values |
| `prerequisites` | State, registration, runtime support, and resource conditions |
| `changes` | Source objects and native resources the operation can affect |
| `dependencies` | Assets, IDs, table capacities, scripts, effects, and catalogs |
| `state_effects` | Persistent/transient writes, lifetimes, waits, and ownership |
| `limits` | Native capacity, encoding, cursor, coordinate, and compatibility limits |
| `verification` | Static checks, suitable previews, and required PC checks |
| `questions` | Decisions that cannot be derived from the catalog or request |
| `related` | Other capabilities and precise reference pages |
| `evidence` | Format/runtime evidence and confidence; separate from author annotations |

Descriptions must cover configuration fields as well as scripts. For example,
changing a model's animation list changes local slot bindings; adding an attack
also needs enemy action and actor/camera compatibility; changing a field exit
needs a valid destination and spawn triangle. These are linked relationships,
not prose that assumes the author already knows the native file structure.

The same schema/instruction metadata generates CLI descriptions, reference
tables, and future editor hover/completion. Narrative guides explain workflows
and tradeoffs; they do not maintain duplicate opcode or key definitions.

No capability is marked available until its writer, target constraints, source
schema, dependencies, and validation are supported. Serialization alone is not
PC gameplay support. Preview-only operations are labeled accordingly.

## Agent workflow

Tools enable the following process without implementing an autonomous planner:

1. Extract requested asset changes and behavior from the prompt.
2. Query target capabilities and descriptions for those changes.
3. Resolve actual assets, script owners, bindings, state, and use sites.
4. Inspect spatial/visual content where textual metadata cannot answer the request.
5. Identify required edits, native allocation, and dependency closure.
6. Separate facts derivable from data from choices that need user input.
7. Ask about blocking choices, propose supported alternatives where needed, and
   continue independent inspection.
8. Produce source changes, build reports, and suitable preview/PC verification.

The agent must not invent a native capability because a prompt asks for it.
Descriptions help it recognize unsupported effects, slot limits, missing clips,
uncertain animation meaning, unverified registrations, and executable-owned data.
The tool reports these facts rather than choosing story or gameplay policy.

Required questions are attached to capabilities as decision topics, not canned
answers to specific prompts. Topics include event timing, interruption/re-entry,
persistent lifetime, slot replacement, target selection, resource exhaustion,
and desired visual behavior when no matching asset exists.

## Catalog and program queries

Required query categories:

- Definitions by identity, display-name alias, kind, native identity, and tag.
- Forward dependencies, reverse uses, transitive closure, and native output owners.
- Script entry ownership, aliases, callers/requests, reachable control flow.
- State reads/writes by width and lifetime, including indirect-access uncertainty.
- Model/character bindings inferred from execution, with fixture and confidence.
- Animation compatibility, duration/range, root motion, source uses, and annotations.
- Attack-to-action-to-model/motion/camera/effect relationships.
- Formation-to-field/world encounter links and collection packing capacity.
- Configuration effect descriptions and currently effective layer values.

The index is derived from supported source. Dynamic assignments and script state
cannot always be resolved statically. Return possible bindings and the reason
for uncertainty; runtime fixture results must not be generalized to every state.

## Field viewer

The field viewer loads catalog definitions through production scene conversion.
It supports static section inspection and stateful script playback separately.
The capture context identifies which mode produced an artifact.

Required views include background layers/states, palette/page selectors, camera
projection and bounds, walkmesh IDs/adjacency, exits/triggers/helpers, model
bindings, interaction/collision radii, and entity/script status.

Coordinate picking accepts a captured screen point and returns candidate native
field points/triangles with projection/depth data. A background feature without
a walkmesh intersection is not a reachable destination. Path queries describe
geometric adjacency and runtime obstructions separately. A scene image's top-left
direction does not define a world-space vector.

Annotations associate named scene features with coordinates, triangles, camera
state, optional regions, and a description written by a human or an agent. They are
editable TOML and are not native game behavior. Picking/editing updates annotations
through a visible source diff.

Playback can expose frame stepping, semantic input, selected memory/party state,
active script counters, emitted operations, and ownership waits. It must identify
unsupported preview behavior. Field initialization and existing script branches
run before a fixture is claimed to represent an entered field.

## Model and animation viewer

Required views include lit appearance, material/vertex-color contribution,
palette/indexed textures, skeleton/part identities, attachment points, animation
frames/ranges, root motion, and contact sheets. Controls accept native source
units as well as named clips and poses.

Animation search uses compatible skeletons and original use sites. Descriptive
tags have author/confidence fields. A clip tagged `kneel` does not prove that it
fits any character or that its final pose can loop smoothly.

Retarget/import previews compare source and compiled motion. Reports include
joint mapping, frame sampling, rotation/coordinate conversion, quantization
error, unsupported channels, and playback discontinuities. Joint-count equality
alone does not establish compatibility.

## Battle and world viewers

Battle inspection joins mechanics and presentation rather than showing only a
model animation. It exposes formation slots, local enemy/attack definitions,
action mappings, actor/camera programs, effect/resource requirements, AI masks,
cost/target choices, result delivery, and completion. Seeded preview draws are
reported with the preview runtime; exact PC random behavior is a separate claim.

World inspection shows terrain blocks, triangle attributes, model/event bindings,
vehicles/entry state, destination fields, and encounters. Static terrain views
do not establish event-state behavior. Fixtures declare map family and logical
state before running programs.

## Fixture and artifact contract

Fixtures use TOML with a version, target profile, selected catalog scope, memory
assignments, party/inventory, placement, random seed where supported, and timed
semantic input. Configuration uses explicit memory widths and coordinate/tick
domains. Assertions name observable behavior rather than undocumented internals.

Every visual artifact includes a neighboring context report containing catalog
revision/fingerprint, fixture, native allocations, camera/viewport, animation
range/time, runtime/tool version, applied overlays, source references, and known
preview gaps. Captures go in a visible requested directory.

## Documentation publication

Reference pages are grouped by asset/schema/language. Workflow guides link only
the relevant reference pages and commands. A capability index lets an agent
start with a change category rather than a native filename.

Each reference distinguishes authoring metadata, PC behavior, and preview
behavior; includes a minimal valid source; documents dependencies; and explains
errors with corrective actions. Source schemas and language registries are
versioned with the tool. Full reference publication is a support gate, not a
post-implementation cleanup task.
