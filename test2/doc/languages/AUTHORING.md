# Authoring with the assembly languages

These languages let an author express game operations and inspect their
dependencies. An agent interprets a request, discovers relevant data, and makes
source changes. The compiler validates the changes; it does not infer story,
animation meaning, or gameplay policy from prose.

## Choose the language by behavior owner

| Intended change | Source to inspect |
| --- | --- |
| Field event, interaction, dialog timing, party presentation, movement | Field scripts plus field, model, and text configuration |
| World event, vehicles, destinations, environmental state | World scripts plus world configuration |
| Enemy action choice, reactions, stat and state changes | Battle AI plus enemy, attack, and formation configuration |
| Battle motion, impact and result timing, model placement, readiness | Actor streams plus model clips and enemy action bindings |
| Battle camera placement or following | Camera bank programs plus the camera numbers of attacks and actions |
| Model render callback | Render streams plus model configuration |
| Menu tutorial input and captions | Tutorial file plus its caption text |
| Text content or substitution and layout controls | Text files of the right domain |

A behavior often needs several owners. Adding an enemy attack needs mechanics,
AI, action binding, choreography, and existing effect/camera dependencies. Adding
a field actor needs a model binding and script assignment; an entity's name alone
does not create that binding.

## Determine feasibility before editing

1. Read the project's target profile and the capability description for the
   requested behavior.
2. Resolve actual assets, entries, callers, native identities, and dependencies.
3. Inspect the owning instruction/reference pages for waits, units, state lifetime,
   and stock-PC restrictions.
4. Use a scene/model viewer where positions, poses, or visual meaning cannot be
   derived from text.
5. Identify missing facts and author choices. Ask about choices that determine
   behavior rather than filling them in from an example or guessed convention.
6. Propose the source and native allocation changes. Check stock-PC capacities,
   persistent reservations, and research blockers.

Examples of missing choices include when a condition is checked, whether it is
strictly greater or greater-or-equal, what interrupts/re-entry should do, how
often a reward/phase can occur, resource-exhaustion behavior, target policy, and
what visual action to use when there is no compatible existing clip. Capability
help points to these topics; it does not prescribe the user's answer.

## Write source

Use named assets, declared variables/points, text blocks, and reserved saved
variables. Field syntax is in the field manual; every field command is in the
field reference. Use
semantic operations whose documented behavior matches the request. Keep
requests, waits, latched state, and presentation completion visible in source.

World and battle AI scripts use expressions. In world scripts, values of the
selected entity depend on the selection when the statement runs. In battle
AI, an actor vector is not a scalar, results wrap to the larger operand
width, and comparisons are unsigned. A random draw or modulo keeps its
native probability and draw count. Do not infer semantics from generated
names.

Do not manually maintain offsets, entry pointers, packet lengths, or compressed
text references. The assembler/linker owns those values. Persistent flags need
allocation evidence; a byte that appears unused in a field is not automatically
free across the game.

## Check and inspect

Proposed command scopes are `test2 check`, `test2 describe`, `test2 query`, and
`test2 compile`, with focused viewers for fields/models/battles/worlds. The exact
CLI arguments remain tool-interface work; the language contracts do not depend
on a monolithic viewer executable.

Use diagnostics to inspect native encodings, branch bases, stack shape, model
bindings, action dependencies, and output capacities. Preview selected fixtures
and review emitted native operations. Compare source and rebuilt semantic data.
Run relevant behavior in the original English PC target before claiming
compatibility. Lifestream preview differences remain visible in the report.

## Read the relevant references

- [Common rules](COMMON.md) for files, names, scopes, saved memory, and shared syntax.
- [Lowering](LOWERING.md) for compiler-owned conversion and canonical encoding.
- [Field](FIELD.md), [world](WORLD.md), and [battle AI](BATTLE_AI.md), with
  their references [FIELD_REFERENCE.md](FIELD_REFERENCE.md),
  [WORLD_REFERENCE.md](WORLD_REFERENCE.md), and
  [BATTLE_AI_REFERENCE.md](BATTLE_AI_REFERENCE.md), for gameplay scripts.
- [Actor and render streams](ACTOR.md) with the [operation
  reference](ACTOR_REFERENCE.md), [camera banks](CAMERA.md), and
  [tutorials](TUTORIAL.md) for presentation and input.
- [Text](TEXT.md) for glyphs, tokens, formatting, substitutions, and terminators.
- [Editor/diagnostics](EDITOR.md) when interpreting errors or planning editor support.

Unknown regions and unclassified native defaults are coverage blockers. An agent
can propose a supported alternative or request the required research; it cannot
make an unknown opcode meaningful by assigning it a descriptive source name.
