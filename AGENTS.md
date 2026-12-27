# Lifestream Project Description
The primary goal of the Lifestream project is to reimplement the game Final Fantasy 7 in Rust using the Bevy game engine.
The secondary goal is to document the game's data formats and game's internal workings.

While it is desirable for Lifestream to be a faithful recreation of the original game, it is not required to reimplement every quirk or bug of the original game. It is not intended to be an exact 1:1 copy in every aspect, so behavior that would require precise reconstruction of the game's internal mechanics will not necessarily be implemented. Examples of potential differences include:
- Reactor 5 skip or similar skips that require precise movement.
- Wrongwarping (Yuffiewarp, debug room, etc.).
- Stepcounter for encounters.
- Other behaviors that depend on randomness.
- Memory corruption bugs (Cloudsurfing, disc 1 skip, materia smuggling, etc.).
- Softlocks (Ultima + MP absorb + HP absorb on Emerald Weapon, etc.).

Lifestream should be compatible with mods as long as they do not require modification of the original game's executable. Support for such mods may be added later via additional configuration files that are specific to Lifestream and expose an interface to change the game mechanics the mod requires.

When `AGENTS.local.md` exists at the repository root, read it too. It holds local rules of a checkout and is not part of the repository.

# Coding Rules
- Always use Rust as the programming language.
- Always follow the `rustfmt` rules.
- Always apply `cargo fmt` after code changes.
- Do not use `timeout` when using any cargo commands. Building this project takes too long and will always run into timeouts.
- Do not use `unwrap()`, `expect()`, `panic!`, `todo!` or `unimplemented!`. Handle `Result` and `Option` explicitly. If a function can panic, check its panic conditions before calling it.
- Slice indexing and `debug_assert!` are allowed where the surrounding code establishes the bound, such as a constant index into a fixed-size array or an index from `enumerate` or `position` on the same collection. Use `get` for indices that come from game data, scripts, saves or user input.
- A fallback on an error path (`unwrap_or`, `unwrap_or_default`, `let _ =`) is either part of the documented contract or logs the error. Do not discard errors silently.
- Use `lifestream-fixed` for Q12 and angle arithmetic: `Q12` products (`q.mul(x)`), ratios (`Q12::ratio`), integer parts (`q.floor()`), float conversions (`to_f32`, `from_f32_trunc`), `Q12Vec3` for unit vectors (`scale`, `dot`), `Angle` conversions and the `Trig` variant of the routine you reproduce. Do not write inline `>> 12`, `<< 12` or `* 0x1000 /` arithmetic on Q12 values, `/ 4096.0` conversions or local sine helpers. Add a method or variant to `lifestream-fixed` when an original routine computes differently.
- Whenever possible new APIs must be typesafe. Avoid option or return error types by creating new types or dedicated functions if reasonable.
- Do not write small one-off helper functions if they are only used once or are one-liners.
- After making code changes always verify that your code comments and documentation conform to the documentation rules.

# Documentation Requirements

`///` doc comments document the contract: what the item is, why it exists, and what callers must know. `//` inline comments document non-obvious implementation decisions inside function bodies. The rules below govern `///` doc comments and `//!` module headers. Inline-comment rules live in the separate `# Comments` section.

- Every `.rs` file opens with a `//!` module header. The first sentence states the module's purpose. Follow with short paragraphs covering the module boundary: who owns the state, what drives it, what it emits, which parts stay internal. Use markdown section headers (`# Crate layout`, `# Usage in lifestream`, `# Coordinate space`) for recurring topics. Prefer bullet lists or tables for grouped behavior, opcode families, or variant families over repeating the same framing per item.
- Module declarations (`mod x;`) carry no `///` comment. The `//!` header documents the module; an outer comment would join it, and rustdoc then resolves the header's links in the parent module.
- Doc every item visible outside its module with `///`: `pub`, `pub(crate)` and `pub(super)` structs, enums, fields, variants, functions and constants.
- Module-private items get a `///` comment only when their name and type do not state the contract, for example to give a unit, an invariant or the reason for a value. Do not write comments that restate the name, such as `/// Combat level.` on `level: u8`. Inspector-only code follows the same rule.
- Use rustdoc cross-reference syntax ([`Item`]) for every named type, function, opcode, constant, or message a doc comment mentions.
- Every doc comment starts with a single declarative summary sentence in present tense stating what the item is or does. Subsequent sentences explain why it exists, when it runs, what it reads or writes, and which invariants the caller must preserve. If the summary fully covers the item, stop there. Do not add filler.
- `///` doc comments must stay focused on caller-visible semantics. Document behavior, invariants, ownership, scheduling, units, valid inputs and outputs, and compatibility notes. Do not use item-level rustdoc to explain internal refactors, deduplication, code sharing, dependency boundaries, or architecture cleanup that does not change the contract.
- Do not include byte offsets, memory addresses, field ordering, storage locations, or source-layout details in item documentation unless callers need that information to use the API correctly. Do not qualify values with phrases such as "in savemap order" or "stored at" when the distinction has no behavioral effect. Put reference layouts in format or reverse-engineering documentation instead.
- Do not add sentences that only explain implementation structure, such as "mirrors", "reuses", "duplicates", "keeps X independent from Y", or "shares the same enum", unless that fact changes caller-visible behavior.
- Do not use contrasting language like "X is A and not B" if that "not B" part is not essential to the functionality.
- For re-exported or reused types, document the local contract only. If the summary sentence already covers the item, stop there instead of adding a sentence about where the type comes from.
- Put architecture or module-boundary rationale in `//!` module docs or `README.md` files when it is useful context but not part of the item's contract.
- In documentation, every adjective, determiner, and adverb must add concrete meaning. Do not use filler words such as `one`, `single`, `reusable`, `shared`, `simple`, `just`, `directly`, or `now` unless they distinguish behavior the caller must know. Do not use `mounted` when it only means UI entities exist, or `parsed` when the surrounding type already establishes parser output. Don't use `retained`, `authored`, or any such words that make no sense in context and only pad the word count.
- **Critical**: NEVER write summary sentences such as `Returns one X`, `Stores one X`, `Builds one X`, or `Creates one X` unless the count is part of the contract. Prefer `Returns a X`, `Stores the X`, `Builds a X`, or `Creates the X`.
- Prefer the shortest phrasing that preserves the contract. If removing a word does not change meaning, remove it.
- Every struct field, enum variant field, and constant visible outside its module gets a `///` doc comment that states its unit and coordinate space (field units, logical field pixels, Q19.12 fixed-point, frames, seconds, etc.), its source or owner, and any invariant the type cannot enforce.
- Every enum variant visible outside its module gets a `///` one-liner summarizing its purpose. When variants map to FF7 type IDs, include the mapping (e.g., "Type 1: alpha-blended color overlay clears").
- For Bevy `Message`, `Component`, `Resource`, `Action`, `Plugin`, `SystemSet`, and similar pipeline types: document who produces it, who consumes it, which fields latch versus which are transient, and how long the value stays authoritative. For Plugins, document what they register at startup. For SystemSets, document ordering constraints and what runs between them.
- For Bevy systems and VM step functions, document when the function runs in the schedule, what state it mutates, what state it leaves for later systems, and why that timing matters when it is not obvious from the signature.
- When a family of opcodes, variants, states, or behaviors shares a file, prefer a markdown table or short bullet list over repeating the same framing sentence in every item doc.
- Document uncertainty plainly. If behavior is unknown, unused in FF7, or intentionally different from game behavior, say so directly and state what is known.
- State invariants the type system cannot enforce: ordering requirements (e.g., "must be called once per engine frame after the tick loop"), lifetime quirks (e.g., "stays present to block player input until the VM tick removes it"), latch semantics, and tick-grace timing.
- When reproducing FF7 behavior, cite the original constant in raw form (e.g., `0x1000`) or name the opcode/field/entity/script that exercises the edge case (e.g., `field "farm", entity 6, script 0`). Show derivations inline when a magic number is computed from raw game values.
- Always call out coordinate-space and unit conversions explicitly: FF7 native vs. Bevy axes, world vs. logical viewport, raw fp8 vs. field units per second.
- Never use "FF7" or similar as an attribute such as "logical pixels", "FF7 local" or similar.
- Always update doc comments when the underlying structure or function signature changes.
- For compatibility quirks, import only the top-level `quirks` module at the call site and call through explicit paths such as `quirks::farm::uses_chocobo_ambient_floor(field_name, model_index)` so the exception remains visible in normal code flow.

# API and Dependency Guidelines
- Avoid introducing new crate dependencies. If you think a new crate is required, pause and ask the user for confirmation. Including crates from within the project is allowed by default. Changing feature flags on already referenced crates is fine as well.
- Derive `Copy` for ids, fieldless enums and small plain-data types without heap data (up to about 16 bytes). Pass larger types by reference and make their copies explicit with `.clone()`.
- Only generate tests when asked to.
- Never create getter or setter functions for trivial access to a struct's field. Give the field the required minimal visibility instead.
- Always import/use at the top of a module. Import from crate-internal modules first, then from external crates. Do not use fully qualified imports inline in code, always add the necessary import at the top instead.

# Fundamental Principles
- Write clean, simple, readable code.
- Avoid unnecessary abstractions.
- Implement features in the simplest possible way.
- Keep files small and focused.
- Focus on core functionality before optimization.
- Use clear, consistent naming.
- Use clear and easy-to-understand language. Write in short sentences.
- Do not use embellishing language such as "advanced", "enhanced", "comprehensive", "full", or "complete".
- Do not use emojis in documentation or code.

# Agentic actions
- NEVER add `Co-Authored-By` trailers, AI attribution lines, "Generated with" notes, or any similar attribution to commit messages, pull requests, or any other files.
- Lay out the plan, the target architecture and the necessary code changes first, and ask whether they agree with the plan before you proceed.
- Make code edits with the Edit tool by default. Scripted edits are allowed for mechanical changes repeated across many places (renames, import fixes, repeated doc phrases) and for identical changes at several sites, including logic, if you review the resulting diff before committing.
- Prefer solutions of low complexity that require minimal changes to the existing codebase.
- After changing the code always check for errors. Always analyse and fix new errors. Iterate until there are no more errors left and the code compiles.
- After adding or changing code, verify that your comments and documentation conform to the documentation rules.
- There is no need to preserve backwards compatibility or fallbacks to old code. All code in this repository is limited to this project without any downstream users.
- To fix errors, make minimal necessary changes to resolve the issue.
- If fixing the error requires large architectural changes, ask the user before proceeding.

# Releases and branches
- Every released version has a tag `<version>` and a branch `release/<version>`.
- New features go into minor releases (0.x.0) only. A patch release (0.x.y) starts from the branch of the release before it and takes only cherry-picked fixes.
- Saves and Archipelago games may break between minor releases, but never between patch releases. A patch release does not change `randomizer/data`.

# Comments
- Include explanatory comments in your code. ALWAYS write well-documented code.
- When writing comments, use clear and easy-to-understand language and write in short sentences.
- Use the present tense and declarative phrasing ("Returns X", "Stores Y", "Resolves Z"). No embellishment, no emojis, no change history.
- When a magic number is derived from raw game values, show the derivation inline (e.g., `raw_scale = scale * 512, so: scale * 512 * 2 * (30 / 256) = scale * 120`).
- Code comments do not name functions, labels or addresses from the disassembly and do not mention the analysis tools.
- Always call out coordinate-space and unit conversions explicitly: FF7 native vs. Bevy axes, world vs. logical viewport, raw fp8 vs. field units per second, and similar.
- Do not use "FF7" as an attribute such as "FF7 sound channel".
- Inline comments should explain why this line happens here, why this order matters, or which later system or FF7 rule depends on it. If the answer is obvious from the surrounding code, omit the comment.
- Do not write comments for trivialities that are clear from the code.
- Do not mention opcodes or VM details in the engine comments. Similarly, don't mention engine implementation details in the VM comments.
- Describe behavior and constraints without discussing their reverse-engineering provenance or contrasting them with another implementation.
- Use ASD-STE100.

# `lifestream-formats` crate rules
- Always use the binrw crate for parsing binary data.
- Always use the nom crate for parsing text.

# Bevy rules
- Always use the Bevy game engine for game graphics, game input, physics, geometry, and other game engine related functionality.
- When using the `lifestream-formats` crate to parse data and the data needs to be typecast later anyway, typecast the data immediately on first use and only once. Implementation details of the `lifestream-formats` crate must not bleed into other code.
- Always consider the @Bevy documentation.

# Validation Rules
- After implementing changes, run the agreed validation steps. Report commands executed and summarize results.
- After making your changes always verify that your code comments and documentation conform to the documentation rules.
- If tests are infeasible, state the reason, note assumptions, and suggest follow-up validation for the user.
- Document any manual reasoning or invariants relied upon in code comments so future contributors understand the context.

# Documentation in README.md files

READMEs explain a directory's role and help readers find the relevant code.

1. Read the root `README.md` first, then existing READMEs relevant to the task.
2. Create a README only when a directory needs an ownership or navigation guide;
   visiting or editing a directory alone does not require one. Keep new READMEs
   at the project root or within crate `src` trees, excluding `/models` and `/config`.
3. Use plain Markdown without YAML frontmatter or YAML section wrappers. For
   directory guides, use headings for Purpose, Responsibilities, Key Files, and
   Integration Links. Preserve useful existing formats in project overviews and
   reference guides.
4. Keep Responsibilities to **at most five unnested bullets**.
   Use fewer when sufficient. Merge, replace, or remove existing bullets when the
   scope changes; do not append a bullet for each feature or fix.
5. Put API contracts and implementation details in rustdoc.
6. Update a README when its documented purpose, ownership, entry points, or links
   become inaccurate. Routine source edits do not require README additions.
   Describe current behavior, not the history of a change.
7. Keep Key Files and Integration Links selective. Link the main entry points,
   parent guide, and relevant neighboring owners rather than cataloging every file.

# Testing
While developing parsers or changing their functionality it can be helpful to try them on the real data.
You can use the VFS to load the path ./ff7 which gives you access to a vanilla FF7 installation. You can add commands to the `tools` crate for accessing the files via the VFS for verification or use existing tools to check that a change did not break anything. Note that paths in the VFS are prefixed with "ff7/data/". You can also find a completely extracted version in "./debug/vfs_extract/ff7/data" if you want to access files directly.

# Tools
Use the `tools` crate before writing new inspection code. Prefer the narrowest command that answers the question. Run commands with `cargo run -p tools -- <group> <command> <args>`; `--help` on any group or command lists its options. `--data-path` (default `./ff7`) selects the game data for every command that reads it.

Field script dumps generated by `field-vm dump` live in `./debug/scripts/` as `<field_name>.txt`. Use those files for script analysis when a fresh dump is not required.

## Archive, VFS and textures
- `vfs unpack`: Extracts the whole game VFS into the current directory tree. Use it when a task needs filesystem access to files that live inside archives. Example: `cargo run -p tools -- vfs unpack`.
- `vfs check`: Parses selected formats through the VFS and fails when a parser fails. Use it after parser changes and before assuming a data set can reproduce parser or engine behavior. Select formats with flags such as `--fields`, `--kernel`, `--scene`, `--world`, `--tex` or `--battle-motions`. Example: `cargo run -p tools -- vfs check --fields`.
- The separate `lgp` program extracts and creates LGP archives. `extract` writes the members of an archive into a new folder named after the archive; `create` builds an archive from a folder, and a folder from `extract` gives the same member paths and contents. Example: `cargo run -p lgp -- extract ./ff7/field/flevel.lgp`, then `cargo run -p lgp -- create flevel.lgp flevel`.
- `tex info`: Decodes a TEX file with a selected palette and writes a PNG. Example: `cargo run -p tools -- tex info ./debug/vfs_extract/ff7/data/menu/usfont_h.tex --output debug.png`.
- `tex font`: Exports the menu font textures as PNG files and prints their format. Use it when changing font parsing or text rendering.
- `tex border`: Prints palette-index layouts of the `btl_win` border textures. Use it when changing window border rendering.

## Field data
- `field debug`: Prints field parser information and exports field assets: `--list`, `--info`, `--walkmesh`, `--encounters`, `--model-lighting`, `--export-layers` and `--export-tiles`. Example: `cargo run -p tools -- field debug md1stin --info`.
- `field tile-overlap`: Prints layer 1 tiles that share a screen position side by side. Use it when debugging z order, blending, alternate texture pages or visibility. Example: `cargo run -p tools -- field tile-overlap --field md1stin`.
- `field music`: Lists or changes field AKAO song identifiers in `flevel.lgp`.
- `field text-scan`: Scans field dialogs and kernel text for extended character codes `0xFA` through `0xFD`. Use it when changing text decoding or special character handling.

## Field VM
Use these commands when the task concerns field bytecode parsing, opcode coverage, script ownership or VM action output.

- `field-vm dump`: Dumps dialogs, entity metadata, model associations, script entry offsets and disassembled scripts for a field name or numeric `maplist` ID. Example: `cargo run -p tools -- field-vm dump --field md1stin`.
- `field-vm check`: Parses every field script arena and validates entrypoints and static jump targets (`--skip-jump-validation` skips the jumps). Use it after opcode parser or arena boundary changes. Example: `cargo run -p tools -- field-vm check --max-failures 5`.
- `field-vm script`: Prints the raw bytes and decoded opcodes of an entity script slot. Example: `cargo run -p tools -- field-vm script --field md1stin --entity 0 --script 0`.
- `field-vm offset`: Prints the script slice, owning entity and script slots and the opcode that contain an absolute byte offset. Use it when parser errors or searches report an offset. Example: `cargo run -p tools -- field-vm offset --field md1stin --offset 1234`.
- `field-vm search`: Lists every use of an opcode variant with field, entity, script slot, offset and operands. Use it to find examples before implementing or changing an opcode. Example: `cargo run -p tools -- field-vm search --opcode Menu`.
- `field-vm usage`: Prints a markdown table of opcode use counts across all fields. Example: `cargo run -p tools -- field-vm usage --omit-zero-rows`.
- `field-vm operands`: Prints a markdown report of observed operand values for an opcode, selected with `--opcode <Variant>` or `--opcode-hex <byte>`. Example: `cargo run -p tools -- field-vm operands --opcode Move`.
- `field-vm trace-diff`: Compares two field script traces that the game writes with `--vm-trace <path>` (or `smoke --scenes --vm-trace-dir <dir>`) and prints per entity whether the script positions match, shift in time or diverge. Use it to check that a field VM change keeps script behaviour. Example: `cargo run -p tools -- field-vm trace-diff debug/traces/baseline/t05_field_to_field.trace debug/traces/new/t05_field_to_field.trace`.
- `field-vm run`: Runs an interactive field VM harness without the Bevy engine: load fields, run init scripts, tick frames and print actions. Example: `cargo run -p tools -- field-vm run --field md1stin`.

## World VM
- `world-vm inspect`: Compiles the world programs and prints summaries or listings. Example: `cargo run -p tools -- world-vm inspect --all --listing`.
- `world-vm run`: Steps world scripts interactively against a console host.

## Battle data and battle VM
- `battle attacks`: Lists scene attack records with names, effect ids, calculations, additional effects and targeting. Use `--attack <id>` or `--additional <hex>` to find the records that use a mechanic before implementing it. Example: `cargo run -p tools -- battle attacks --additional 1b`.
- `battle enemy`: Inspects the battle model package of an enemy or of the enemies of a formation, with `--animations`, `--attack-data` or `--kernel-skill <name>`. Example: `cargo run -p tools -- battle enemy --formation 924 --animations`.
- `battle actor-opcodes`: Prints a markdown table of actor `.B` stream opcodes with variant, site count and the enemies that use them. Use it to find which enemies exercise an actor opcode or which opcodes the runtime does not handle yet.
- `battle motion`: Lists motion-bank headers and decodes the poses of a selected slot.
- `battle text`: Prints decoded kernel2 battle text entries with their control and substitution codes. Use it when a battle message needs its placeholder layout. Example: `cargo run -p tools -- battle text --first 47 --count 3`.
- `battle-vm inspect`: Compiles party and scene AI arenas and prints summaries, `--listing` or `--text`. Example: `cargo run -p tools -- battle-vm inspect --party-only --listing`.
- `battle-vm run`: Runs battle AI scripts against a deterministic console host and prints side effects.

## Minigames
- `minigame bike`: Prints the bike course tables and parses every model, animation and texture member of `high-us.lgp`; `--verbose` lists segments, events and lanes. Use it after bike parser changes. Example: `cargo run -p tools -- minigame bike --verbose`.

## Credits
- `credits`: Prints the ending credits lines of `cd/cr_us.lgp` with style, CLUT row and advance, the scroll length, and parses every texture of the archive. Use it after credits parser changes. Example: `cargo run -p tools -- credits`.

## Saves and sound
- `save info`: Prints party, progression, placement, inventory and configuration statistics of PC save slots. Example: `cargo run -p tools -- save info saves/save00.ff7`.
- `save edit`: Sets HP and MP of every character in a PC save slot in place.
- `sound extract`: Extracts the sound effects of `audio.fmt` and `audio.dat` into WAV files. Example: `cargo run -p tools -- sound extract --output debug/sounds`.

## Generation
- `gen effect-tables`: Writes a typed Rust table for effect data that only the executable holds: an LMD mesh, a sprite table, fixed-stride `i16` vectors or camera scripts. Effect definitions declare that data in a `data` module next to the definition instead of embedding the original bytes. Example: `cargo run -p tools -- gen effect-tables --name POSES --doc "Lists the poses." --exe <ff7_en.exe> --address 885e98 --length 70960 vectors --stride 8 --lists 10`.
- `gen shop-data`: Extracts shop definitions and prices from the executable into the runtime JSON resources.
- `gen ui-text`: Writes the menu, shop and battle text that the executable holds as the typed `GameText` static of `lifestream-localization`. Fails when a text slot does not encode back to its bytes.

## Stream API
- `api export`: Writes `api/asyncapi.json` and `api/schema.json` from the message types in `lifestream-api-protocol`. Run it after every change of these types; `--check` only compares. Example: `cargo run -p tools -- api export`.

## Smoke test
- `smoke`: Builds the game and runs a field start and the world map test save for 5 seconds each. Fails on panics, `ERROR` logs, faults and failing exit statuses; screenshots go to `debug/smoke`. Run it after every change. Add `--battles` after changes to battles or scene changes: it wins a battle from a field and from the world map, runs the battle inspector victory, defeat, escape and run scenarios and sweeps every 16th formation (`--sweep-step 0` skips the sweep, `--skip-game` runs only the inspector). Add `--scenes` after changes to scene transitions: it plays the input scripts in `tools/scenes/`, whose `#` headers set the game arguments, run length, expected log lines and screenshot ticks. Example: `cargo run -p tools -- smoke --scenes`. Add `--scenes-dir tools/scenes/labels --language <code> --skip-game` with `--data-path debug/all_languages` to capture the translated screens in that language for a label fit review; scripts whose autosaves are absent are skipped. `tools/scenes/labels_end` holds the end screens the same way; these runs last up to 16 minutes.
