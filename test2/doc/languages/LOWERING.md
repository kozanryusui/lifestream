# Compiler and decompiler contract

Version: 1. Translation targets the original English PC release. Authors use
the [common rules](COMMON.md) and the language manuals. Binary layouts
remain in format code.

## Semantic model and encoding model

The frontend resolves operation signatures, typed values, assets, state bindings,
labels, ownership, and units. Its public syntax tree is independent of runtime
decoder enums. The backend selects classified encodings from the semantic program
and target profile. Runtime types can be reused internally where they preserve
the needed distinctions.

An operation can map to several opcodes; equivalent opcodes can map to the same
operation. An operand can map to several binary fields. Backend bindings own
those conversions, relocation, scheduling constraints, and representability.

## Packed values

For `gil.remove(amount=100000)`, the backend emits GOLDD with literal selectors:

```text
amount = 100000 = 0x000186A0
first word  = amount & 0xFFFF = 34464
second word = amount >> 16   = 1
```

The decompiler reconstructs `first_word | (second_word << 16)` and emits the
semantic amount. GOLDU uses the same rule; CHGLD writes a composite destination.
WNUMB takes a reconstructed two-word number. Materia AP is reconstructed from
three bytes into a u24 value. Overflow fails before splitting.

Dynamic components can be independently banked. The decompiler names the variable
and states its storage in the field's `definitions.fasm`, or in the catalog
definitions when several programs use it:

```text
.var reward_amount: u32 at (bank1[20], temp[4])
gil.remove(amount=reward_amount)
```

The declaration orders least-significant then most-significant word locations.
Components can also be constants. Validate coverage, overlap, access, lifetime,
and each consumer's selectors. The operation uses the amount once without implying
general wide arithmetic or unsupported memory reads.

Version 1 field assignment supports byte/word variables, not composite stores.
Any future multi-instruction store must specify evaluation and scheduling.
The compiler rejects an unsupported wide assignment rather than adding work.

## Encoding responsibilities

| Source meaning | Backend responsibility |
| --- | --- |
| Entry/priority | Resolve entry and pack priority/slot |
| Memory reference | Select access mode and pack bank selectors |
| Boolean | Apply operation-specific switch polarity |
| Asset identity | Resolve native registration/ID/slot |
| Position/color | Pack coordinates/channels in native order |
| Palette range | Convert count/inclusive conventions and preserve wrap behavior |
| Animation frames/rate/completion/wait | Select variant and invert endpoint/rate transformations |
| Label | Calculate family relocation and relax equivalent widths |
| Audio control | Select command packet/channel; construct ignored fields |
| Actor restart/scan | Emit contextual markers and validate final byte scans |
| Text | Resolve glyphs/tokens; generate terminators/lengths/compression |

Conversion is exact unless an operand explicitly declares a quantization policy.
Errors show requested and available values. For field ranged animation, restore
variants scale both encoded endpoints; hold variants treat the first differently
from the last. Lowering performs the inverse transformation with entity base rate
and clip factors. Unknown/dynamic inputs can make inversion unprovable: report
the missing fact, never guess a divisor or silently alter the displayed frames.

## Canonical output

Decompiling stock data and compiling it again gives the same bytes, with the
normalizations below. The exact rebuild is a check that the languages
capture everything; a normalization is allowed only where the manual of the
language proves that the difference has no effect. The build report lists
every normalized byte or instruction.

| Kind | Rule | Rebuild check | Examples |
| --- | --- | --- | --- |
| Alias | Two encodings run the same code; the compiler writes one of them. | Compares bytes after mapping the alias. | Actor `0x9A`/`0xFB`, camera stop bytes, audio `0x24`/`0x20`, text `E9`/`E8` |
| Unread byte | The game never reads the byte; the compiler writes a fixed value or leaves it out. | Ignores the byte. | `KAWAI` ambient byte, actor and AI padding, `fade.clear` frame count, camera and actor stream bytes that nothing reaches |
| Layout | The encoding has another length or position, with the same instructions and timing. | Compares the decoded instructions or streams. | `AKAO2` as `AKAO`, `KAWAI 08` as `09`, `mds7pb.tut` entry 1 |

Scheduling, signedness, widths, state access, random draws, and observable
effects are behavior, never normalization. Field normalization also keeps the
instruction count: each entity runs at most 8 instructions per frame, so the
count is part of the timing. Each field source statement lowers to exactly
one instruction.

Source has no arguments for padding, unused selectors, alias bytes, or
short/long encodings. Where the game reads a value but its effect is not
proven absent, and stock data stores different values, the reference keeps
it as an optional argument named `unused` (default 0). No raw-byte fallback,
opaque attachment, or hidden preservation directory exists.

## Expressions and layout

| Language | Fixed lowering rule | Evidence |
| --- | --- | --- |
| World | `reset` before each statement with an expression, none before commands without arguments; operands in source order; one push form per system value | 2,360 stock statements, no exception |
| Battle AI | Operands in source order; each literal in its smallest width; `switch` keeps its value until the closing `0x91` | 24,094 stock literals, all in their smallest width |
| Field | One statement, one instruction; slot layout rule | All 10,523 stock entities |
| Actor, camera | Blocks in file order; actor streams and camera programs 4-byte aligned | All stock stream and program starts |

The decompiler accepts only stack code that these rules produce. Other code
is a decompile error with the native position (`L011`).

Decompiler recognition combines typed packed operands and resolves identities.
It does not reconstruct stories or collapse arbitrary instruction sequences.
Distinct classified effects receive meaningful operations/options. Unclassified
effects require research before their inputs are supported.

## Behavioral expansion and inspection

Selection/conversion cannot add temporary reads, random draws, waits, trampolines,
cleanup, or reordering. Declared expansions, including the world fade forms,
must publish expansion, evaluation order, side effects, scheduling, and
source-map rules.

Actor markers are encoding structure for explicitly requested scan/restart
behavior. The linker checks operand-byte collisions and rejects scans that reach
a different target. It does not insert a generic jump into that VM.

Every enabled operation needs separate semantic and backend contracts, canonical
alias policy, inverse decoding, and representability rules. When implementation
is approved, validate both directions against stock data and edited fixtures.
Compare semantic control flow/state access, not merely successful parsing.

Visible build maps relate source to entries, bytes/words, relocations, and traces.
Explanation output shows chosen opcodes and packing. LSP hover starts with effect,
units, waits, and dependencies; encoding detail is secondary.

## Battle AI encodings

Each entry is a script. Blocks use these layouts; `C` is a condition, `V` a
switch value, and the labels are script offsets:

| Source | Native layout |
| --- | --- |
| `if C { A }` | `C, 70 → E, A, E:` |
| `if C { A } else { B }` | `C, 70 → L, A, 72 → E, L: B, E:` |
| `while C { A }` | `T: C, 70 → X, A, 72 → T, X:` |
| `loop { A }` | `T: A, 72 → T, X:`; `break` is `72 → X` |
| `switch V { ... }` | `V`, the statements before the first case, then per case: `72 → body` (not for the first case), `N, 71 → next test`, the body, and `72 → close` unless the body ends with `fallthrough`; `default` has `72 → body` and its body; `close: 91` |
| `goto @L`, `goto @L unless C` | `72 → L`, `C, 70 → L` |
| Closing brace of an entry | `73`, unless the entry ends with `fallthrough` |

The `72` after `A` of an `if` with `else` is written also when `A` ends
with a jump. An arena holds the root table, then per group its 16 kind
offsets and its scripts in source order. A group table starts at an even
offset; a `0xff` byte pads the end of an odd group, and `0xff` fills the
rest of the arena.

## World encodings

| Source | Native words |
| --- | --- |
| Statement with an expression (assignment, command with arguments, request, condition) | `0x100` (reset), the operands in source order, then the operation |
| Command without arguments | The command word only |
| Literal `N`, 0 to 65535 | `0x110, N`; `-N` adds `0x15` |
| Saved flag, `u8`, `i16` | `0x114`, `0x118`, `0x11c`; the payload is the byte index (× 8 + bit for a flag) |
| `temp` flag, `u8`, `i16` | `0x115`, `0x119`, `0x11d` |
| System value | `0x11b`; `local_x` and `local_z` use `0x11f`, `chocobo_state` uses `0x117` |
| `if C { A }`, `else` | `0x100, C, 0x201 → E, A, E:`; with `else`: `0x200 → E` after `A` |
| `while C { A }` | `T: 0x100, C, 0x201 → X, A, 0x200 → T, X:` |
| `loop { A }` | `T: A, 0x200 → T, X:`; `break` is `0x200 → X` |
| `request target.event` | `0x100`, the target (`0xffff` for `selected`), `0x200 + ((event + 4) & 0xff)` |
| `return`, closing brace | `0x203` |

Jump targets are absolute code word addresses. The event file holds the
sorted directory and 13,824 code words: `0x203` at word 0, the entry
blocks, `0x203` after the last block, and zero words.

## Saved memory addressing

| Bank | Field selectors (8-bit, 16-bit) | World byte offsets | Battle AI byte index |
| --- | --- | --- | --- |
| `bank1` | 1, 2 | 0x000 to 0x0FF | 0x000 to 0x0FF |
| `bank2` | 3, 4 | 0x100 to 0x1FF | 0x100 to 0x1FF |
| `bank3` | B, C | 0x200 to 0x2FF | 0x200 to 0x2FF |
| `bank4` | D, E | 0x300 to 0x3FF | 0x300 to 0x3FF |
| `bank5` | F, 7 | 0x400 to 0x4FF | 0x400 to 0x4FF |

Field selectors 5 and 6 are the temporary bank; selectors 8 to A read 0 and
are `absent`. A 16-bit variable at byte 255 of a bank reads the first byte
of the next bank, or a byte outside saved memory after `bank5` and the
temporary bank.

## Field encodings

The field reference describes commands for script authors. This section
lists how the compiler encodes them where one command has several native
forms, and where stock data differs from the canonical output.

### Form selection

| Command | Native form |
| --- | --- |
| `interaction.radius` | `TALKR` up to 255, `TLKR2` above. |
| `party.set` | `PRTYE` with literal members, `SPTYE` with any variable. |
| `move` | `animation`/`facing`: `automatic`/`follow` is `MOVE`, `keep`/`follow` is `FMOVE`, `keep`/`keep` is `CMOVE`. Entity targets are `MOVA`, party targets `PMOVA`. |
| `animation.play` | Full clip `ANIME`, `ANIM!`; range `CANIM`, `CANM!`; `!` for `completion=hold`; `1` or `2` for waiting or starting. |
| `gil.add`, `gil.remove` | The amount is split into the two operand words. |
| `party.restore` | `HMPMAX1`; `HMPMAX2` and `HMPMAX3` run the same handler and decompile to the same statement. |
| `camera.height` | Only the low byte of `frames` is kept. With `linear` or `cosine`, the game truncates each value to 0..255. |
| `fade` | Mode to type: `reveal` 1, `cover` 2, `reveal_add` 5, `cover_add` 6, `reveal_inverse` 7, `cover_inverse` 8, `reveal_inverse_add` 9, `cover_inverse_add` 10. `fade.black` is type 4. |
| `fade.clear`, `fade.tint` | `NFADE` type 0; `subtract` 11, `multiply` 12. Stock `fade.clear` with a frame count (3 uses) normalizes to 0; no code reads the count. |
| `palette.cycle` | `RTPAL`. The subrange form `RTPAL2` is `absent`. |
| `music.balance`, `music.balance.fade` | Audio commands `0xC8`, `0xC9`; the PC sound dispatcher has no case for them. |
| Sound commands | `0x14`, `0x19`, and `0x24` to `0x27` run the same code as `0x10`, `0x18`, and `0x20` to `0x23`; the compiler uses the lower code. `audio.nop` is `0xDA`. Command `0xF1` (stop all sound effects) has no source form; stock scripts do not use it. |
| `battle.mode` | The switches pack into `BTLMD`, or `BTMD2` when they need it. |
| `line.set` | `LINE` with literal endpoints, `SLINE` with any variable. |
| `world.enter` | `MAPJUMP` to map 1 to 64, with the field position operands 0, as in all 43 stock uses. |
| `minigame.start` | `game` is native type 0 to 6 in the order of the reference. |
| `text.speed` | The game stores the setting inverted. |
| `materia.fill` | Also sets bits 0 and 1 of the savemap byte `0x0BEF`. |
| `lighting.matrix.store` | Three bytes before the matrix are written as `0x40`, as in all stock uses. |
| `collision.enabled` | Stock `SOLID 0x22` (`elmin4_2` entity 2) compiles to 1; the game only tests for 0. |
| Sound commands with a literal first parameter | `AKAO2` with a value of 0 to 255 compiles to the shorter `AKAO`; same call (132 stock uses). |
| Entry slots | The slot table of `snw_w` entity 12 differs from the canonical [entry layout](FIELD.md#entry-layout). |

### Model visuals (`KAWAI`)

| Statement | Sub-operation | Construction |
| --- | --- | --- |
| `eyes.set`, `eyes.reset`, `eyes.manual` | `00` | Two selectors (1 open, 2 closed, 0 manual), then a third byte, then 0. `eyes.reset` is `1, 1, 0`; `eyes.set` with both eyes open writes the third byte as 1, so it differs from reset; other forms write 0. |
| `model.translucent` | `01` | The value byte. |
| `lighting.ambient` | `02` | Three `i16` offsets, then a byte that the game does not read, written as 1. |
| `lighting.tween`, `lighting.step` | `06` | State 0 or 1, a slot byte the game overwrites (written as 0), the values, then an unread byte written as 1. |
| `lighting.matrix.store`, `lighting.matrix.step` | `07` | State 0 or 1, slot byte 0, the matrix. |
| `water.splash`, `water.splash.step` | `09` | State 0 or 1, slot byte 0, threshold, tint, control. |
| `model.objects` | `0A` | Count, then index/visibility pairs. |
| `shine.initialize`, `shine.step`, `shine.reset` | `0D` | `0, 0`, `1`, `2, 0`. |
| `model.visuals.reset` | `FF` | No payload. |
| `model.visuals.stop` | `04` | One byte 0. While a shine runs, the game reads the first payload byte of any other sub-operation as a shine command; 0 keeps the shine stepping, as in all stock uses. |

Stock data normalizes in these places; each difference is in bytes the game
does not read:

- `lighting.ambient` (5 uses) and `lighting.tween` (32 uses) with the unread
  byte 0.
- Eye commands with selectors 3 or 4 (`eyes.manual`, 2 uses) and with the
  third byte 1 or 2 for closed eyes (4 uses).
- Water sub-operation `08`, which runs the same code as `09` but carries 16
  more unread bytes (10 uses).
- Sub-operations `04`, `0B`, and `0C` with payloads (33 uses): the PC game
  reads none of their bytes; all become `model.visuals.stop`.
- `lighting.matrix` (sub-operation `03`) and `05` are `absent`: stock
  scripts do not use them.

### Field rebuild normalizations

The field rebuild ([`test2 rebuild --language field`](../../README.md))
reports each of these differences for the script section of a field. All
stock fields rebuild with them.

| Kind | Difference | Evidence |
| --- | --- | --- |
| Unread byte | A music block keeps only its song byte at offset 4: the compiler writes a 16-byte `AKAO` header with that byte and no sequence data. Four blocks without the `AKAO` signature (`junair2`, `junone7`, `sininb1`, `sininb2`) keep their byte at offset 4. | Executable analysis |
| Layout | Bytes between the last text and the first music block are left out: 0 to 3 zero bytes in most fields, other unreferenced bytes in `bwhlin`, `zz4`, `hill2`, `junonr2`, `mds7st3`, and `niv_ti3`. | No offset of the section points into them. |
| Layout | A text offset that repeats the previous offset becomes a copy of the text. | Both offsets select the same bytes. |
| Unread byte | A last text without a terminator before the music blocks ends there (text 164 of `blue_1`, `blue_2`, `junair2`, `junone7`, `loslake2`, `sininb1`, `sininb2`; text 91 of `las4_0`; text 49 of `mds7pb_2`). The rebuild fails if a script shows the text. | Executable analysis |
| Layout | Text 0 of `life` and `life2` starts in the music block; its bytes become a text with a terminator. | `MPNAM 0` reads these bytes as the map name. |
| Layout | A dialog table without room for its count (`las4_42`, `nivgate3`, `nivl_4`) becomes an empty table. | No script of these fields shows a text. |
| Layout | Jumps use the shortest form. | Executable analysis |
| Alias | A byte operand with a 16-bit selector gets the 8-bit selector of its bank. | Executable analysis |
| Unread byte | The operands of a disabled `SHAKE` axis, the `NFADE` frame count of `fade.clear`, the parameter of `MENU 0x15`, the parameters that an audio command does not read, and the parameters of `CMUSC 0x14` are written as 0. | Executable analysis |
| Alias | `AKAO` command `0x20` with one sound compiles to `SOUND`; `CMUSC 0x14` to `MUSVT`; `AKAO` command `0xE4` to `0xDA`; `BTMD2` without the victory pose switch to `BTLMD`. | The pairs make the same call or write the same state. |
| Unread byte | The model visual variants listed above. | Executable analysis |
