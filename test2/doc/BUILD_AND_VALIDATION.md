# PC build and validation specification

Status: proposed compiler contract. This specification owns native allocation,
linking, output publication, and evidence of compatibility.

## Build pipeline

1. Validate the project and release profile. Load selected catalog/layers and
   source revisions. Reject unsupported schemas and unresolved coverage blockers.
2. Parse lossless source and collect typed definitions, entries, references, and
   diagnostics. Resolve symbols and layer operations without writing output.
3. Validate semantic constraints and dependency closure. Classify dynamic
   uncertainty separately from definite errors.
4. Resolve locked native identities and explicit requested allocations. Check
   reserved slots, stock registration paths, namespace/case collisions, and
   persistent-memory reservations.
5. Assemble programs with relocation and branch relaxation. Validate final
   instruction boundaries, entry tables, stack/mask contracts, marker scans,
   and cursor/arena capacities.
6. Construct native resources through checked writers. Compute derived counts,
   offsets, text tables, palettes, motion compression, and section framing.
7. Pack compressed scene records and update the matching kernel scene lookup.
   Rebuild other dependent companion tables and archives.
8. Reparse all generated resources and resolve every native reference. Compare
   expected semantic content and exact values required by the format contract.
9. Publish the staged output only after required checks pass. Write the build
   manifest, source maps, allocation diff, capacity report, and validation report.

The original installation is read-only input. Output is a separate data tree
with native relative filenames, rebuilt archives, and loose resources. Installing
or launching the result is an explicit user action/command. A compile operation
cannot modify the executable or silently deploy over the original files.

All files in the requested build scope and their companion dependencies are
reconstructed. The scope report names the archives and loose resources rebuilt.
A whole-profile build repacks all its archives; rebuilding a selected family is
not labeled a whole-profile build. Native payload copy-through is not a substitute
for support of an unclassified proprietary format.

## Linking rules

Asset references resolve to typed identities first and to native IDs/names
second. Imported allocations stay stable. New identities are allocated only
through a supported profile rule and written to a proposed lock diff. Normal
compilation never renumbers unrelated definitions or occupies an unverified slot.

Collections keep explicit imported grouping. Reorganizing scene collections is
an explicit link operation because it changes formation identities and encounter
references. Shared enemy/attack definitions can be materialized into multiple
native slots without merging their distinct identity or behavioral context.

The scene packer checks compressed record size, block directory width and
alignment, block count, lookup capacity, and all consumers' bounds. It rebuilds
the kernel lookup from its documented algorithm and verifies that each formation
resolves to the intended collection. Checking scene decompression alone is
insufficient.

Archive writing checks member-length/name limits, native case normalization,
directory disambiguation, conflicts, resource conversion names, and dependency
closure. Do not rely on the development VFS's basename lookup or archive ordering
where the stock loader has a different rule.

## Determinism and fidelity

Identical supported source, profile, tool version, and allocation lock produce
identical output. Native order is explicit when significant; unordered source
records use a documented stable order. Compression parameters and timestamp
fields are fixed. Absolute host paths and run timestamps do not affect payloads.

Canonical rebuild preserves documented semantic content, not historical archive
layout or compressor decisions. Known derived scratch/padding values may differ
under their verified reconstruction rule. Reports identify intentional
canonicalization. Writer verification always forces reconstruction; a copied
unchanged payload cannot make a writer pass.

Deleting `work/` must not change output or remove information needed to rebuild.
A complete catalog build requires no original proprietary payload files. External
source media referenced by the manifest remain explicit project inputs.

## Diagnostics

Each diagnostic contains severity, stable code, stage, profile, primary source
range, message, related ranges/identities, native limit or consumer when relevant,
and a corrective action. Proposed groups include `source`, `reference`, `type`,
`capacity`, `registration`, `coverage`, `encoding`, `execution`, and `environment`.

An unresolved research region is a coverage error with its research reference.
An unsupported new ID is a registration error with available alternatives.
An out-of-range pose/coordinate reports its unit and quantization/range bounds.
An uncertain dynamic reference is labeled uncertain, not missing by assumption.

A valid parser result is not permission to omit warnings that affect PC
execution. Preview gaps and manual verification gaps remain visible in reports.

## Validation levels

| Level | Required evidence |
| --- | --- |
| Source | Grammar/schema validity, kind/width/unit checks, entry/reference resolution |
| Link | Native allocation, registration, capacity, dependency and archive closure |
| Native reconstruction | Forced write, parse-back, semantic/value comparison, deterministic rebuild |
| VM | Reachable control flow, stack behavior, state access, actions, waits and bounded execution |
| Bevy preview | Appearance, placement, motion, windows, choreography, result delivery where implemented |
| PC target | Loading and edited behavior in the selected release; transition/save/re-entry where relevant |

The first four levels can operate without rendering. Bevy previews provide
spatial and presentation evidence and reuse current engine behavior. They must
not certify behaviors that Lifestream intentionally approximates or has not
implemented. Original-PC compatibility requires the last level.

## PC verification fixtures

Fixtures specify profile, generated data revision, save/state setup, entry route,
inputs, observation points, and expected behavior. Field fixtures should exercise
the actual entry route rather than relying only on a direct viewer spawn. Battle
fixtures should reach the selected formation and verify both mechanics and
actor/camera completion.

Automated PC capture/execution is optional pending agreement on the native or
Wine environment. Manual execution remains a valid evidence path with recorded
setup and observations. Where exact timing/random behavior cannot be automated,
state that limit and provide reproducible instructions rather than claiming a
passing engine preview is equivalent.

Verification covers eligible/ineligible conditions, waits and released control,
repeated invocation, state lifetime, dependency changes, and resource exhaustion
when those behaviors are changed. These categories guide fixture selection;
they are not mandatory canned scenarios for every asset edit.

## Repository validation during implementation

After Rust changes, run native-shell `cargo fmt` and targeted compilation/checks,
then existing `cargo run -p tools -- smoke`. Add battle or scene options when
the change touches those owners. Run the narrow VFS/VM checks appropriate to
changed parsers and instruction arenas. Do not use `timeout` around Cargo.

Validation commands and results belong in the implementation record. New tests
are added only when requested under repository policy. Until then, implement
verification commands/fixtures and use existing checks without adding a test
suite implicitly. Review rustdoc and inline comments after each code change.

## Build report

The report contains source/profile/tool fingerprints, selected scope/layers,
rebuilt outputs, allocation changes, capacities, source-to-native maps, dependency
closure, semantic differences, canonicalization, coverage gaps, validation levels
performed, PC evidence, and remaining required observations.

`test2 compile` writes `build.md` and `build.toml` with a part of this
content: the tool version, the catalog and output folders, the compiled
languages, each native file with its size, the highest use of each native
capacity, the diagnostics by code, the files with errors, the archives with
the members that came unchanged from the stock archive, and the validation
levels performed. Allocation changes, dependency closure, and PC evidence
follow with later asset families; the inventory (`test2 inventory`) replaces
fingerprints.

Archive members that no source produces yet, such as the field model
textures of `field/flevel.lgp`, come from the archive of `--data` and are
listed as stock members.

Human output is Markdown; structured output is TOML, with TSV for large flat
tables. Reports contain no hidden assets needed for reconstruction. A future
Lifestream VFS package can be derived from the same resolved catalog and native
mapping, but its format and deterministic override rules are a later plan.
