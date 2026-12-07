# Common language rules

Version 1. Status: draft specification; no compiler exists yet.

This document defines the rules that all script and text languages share:
files, names, scopes, saved memory, lexical rules, the shared syntax of
blocks and expressions, statuses, and diagnostics. Each language manual
defines its execution model, commands, and grammar on top of these rules.
The target is `pc_original_en`, the original English PC release in `./ff7`.

## Contents

1. [Languages](#languages)
2. [Design rules](#design-rules)
3. [Compilation units](#compilation-units)
4. [Names and scopes](#names-and-scopes)
5. [Saved memory](#saved-memory)
6. [Lexical rules](#lexical-rules)
7. [Shared syntax](#shared-syntax)
8. [Expressions](#expressions)
9. [Statuses](#statuses)
10. [Diagnostics and formatting](#diagnostics-and-formatting)

## Languages

| Language | Extension | Program | Owner folder | Manual |
| --- | --- | --- | --- | --- |
| `field` | `.fasm` | Field scripts | `fields/<field>/` | [FIELD.md](FIELD.md) |
| `world` | `.wmasm` | World map events | `world/<map>/` | [WORLD.md](WORLD.md) |
| `battle_ai` | `.aiasm` | Enemy, formation, and party AI | `battle/enemies/<enemy>/`, `battle/formations/<formation>/`, `battle/party-ai/` | [BATTLE_AI.md](BATTLE_AI.md) |
| `actor` | `.basm` | Battle model action and render streams | `models/battle/<model>/` | [ACTOR.md](ACTOR.md) |
| `camera` | `.casm` | Battle camera banks | `battle/cameras/` | [CAMERA.md](CAMERA.md) |
| `tutorial` | `.tasm` | Menu tutorials | `tutorials/` | [TUTORIAL.md](TUTORIAL.md) |
| `text` | `.fftext` | Dialogue and battle text | The owner folder of the text | [TEXT.md](TEXT.md) |
| `definitions` | `.def` | Saved memory that several programs use | `catalog/`, `edits/<layer>/` | [Catalog declarations](#catalog-declarations) |

Programs that are part of the executable have no language. Their data
cannot change in a PC data build. When a script refers to such a program or
table, for example a battle camera preset or an effect family, it uses a
built-in identifier. See [executable identifiers](#executable-identifiers).

## Design rules

These rules apply to every language. They exist because authors and agents
must predict what the game does from the source alone.

1. **Source states behavior.** Commands and statements describe what the
   game does. Opcodes, operand bytes, selectors, and offsets are compiler
   output.
2. **Timing is visible.** Each language manual states what costs time:
   waits, yields, instruction budgets, or nothing. A command that waits says
   so in the reference.
3. **Names replace numbers.** Assets, entries, memory, models, and
   executable resources use names. Where no descriptive name exists yet, the
   decompiler writes a generated name such as `slot7` or `preset_82`.
4. **Units are explicit.** Each numeric argument has one unit. The compiler
   rejects values it cannot represent exactly. It never rounds.
5. **Unknown means unavailable.** An operand whose meaning is unknown has no
   source spelling. A command with incomplete behavior has the status
   `provisional` or `blocked`.
6. **Decompilation is exact.** Decompiling stock data and compiling it again
   gives the same bytes, apart from normalizations that a manual proves to
   have no effect. [LOWERING.md](LOWERING.md#canonical-output) defines the
   kinds; the build report lists every normalization.
7. **Leave out what the compiler recreates.** Entries that only end,
   statement prefixes such as the world `reset`, and the literal widths of
   battle AI follow fixed rules. The source cannot state them.

## Compilation units

The owner folder is the compilation unit. All sources of an owner compile
together, and an owner cannot refer to code of another owner.

| Element | Rule |
| --- | --- |
| Configuration | The owner's TOML file (`field.toml`, `world.toml`, `enemy.toml`, `model.toml`, ...) holds settings and asset bindings. It does not bind code. |
| Definitions | An optional `definitions` file in the language (`definitions.fasm`, `definitions.wmasm`, ...) declares names for all scripts of the owner. |
| Code | Script files contain named entry blocks. The entry name selects the slot, event, or kind. |
| Text | Text files belong to the owner that displays them. |

There is no `.import`, `.export`, `.use`, or `.alias`. The compiler builds
entry tables, pointers, offsets, and lengths.

## Names and scopes

Scripts use names without imports. Each name comes from one of these
scopes:

| Scope | Source | Visible in |
| --- | --- | --- |
| Language | The language manual: commands, built-in values such as characters, buttons, banks, and choices | All scripts of the language |
| Executable | Built-in identifier tables for executable resources | All scripts of the language that use them |
| Catalog | `catalog/definitions.def` and the `definitions.def` of each [layer](../CATALOG.md#composition-and-allocation): saved variables and flags | All scripts of all languages |
| Catalog assets | The catalog manifest: items, attacks, songs, sounds, fields, formations, and other assets | Arguments of that asset kind |
| Owner | The owner configuration, its text files, and its `definitions` file | All scripts of the owner |
| File | Labels | That file |

A name can be declared once. An owner declaration with the name of a
catalog variable or flag is an error. Reserved words of a language cannot be
declared as names. Argument names are not affected by reserved words.

A catalog asset argument takes the native ID of the asset: `item=0`.

### Comments on IDs

The decompilers append a comment to each line that holds an ID of something
with a name: `action.queue(attack=287) # Rear Gun`. An `if` or `while` line
has the comment after the brace: `if allies.enemy_id == 33 { # Air Buster`.
Several names on a line are joined with `, `. An ID whose catalog file has
the ID as its name gets the file instead: `sound.play(sound=360) #
sound/360.wav`. IDs without a name get no comment. The compilers ignore
comments, so a comment can be stale after an edit until the next
decompile.

### Executable identifiers

Executable resources have generated identifier tables. Each table lists the
identifier, its number in the game, and the known behavior. The decompiler uses
a descriptive name where research has one and `<kind>_<number>` otherwise.

| Table | Used by | Examples |
| --- | --- | --- |
| World models | World scripts | `cloud`, `highwind`, `submarine`, `model31` |
| World system values | World scripts | `player_model`, `random_byte`, `choice` |
| World effects | World scripts | `effect_3` |
| Battle camera presets | Actor streams | `preset_82` |
| Battle visual tables | Actor streams | `visual_31` |
| Battle model families of `GALL.DAT` | Actor streams | `gall_4` |

Renaming an executable identifier is a documentation change. It does not
change the number in the game.

### Symbols

A symbols file gives generated names descriptive names, so that they
survive a new decompile. `test2 decompile --symbols <file>` writes the
descriptive names in place of the generated ones; the option can be given
several times. The stock symbols files are in `test2/symbols/`. Names do
not change the compiled bytes.

```toml
schema_version = 1

[saved]
bank1_0w = "game_moment"

[owner."fields/md1stin"]
temp_4u = "door_timer"
dialog_1 = "station_sign"
"cl.slot3" = "appear"
"cl.L2" = "skip_intro"

[owner."world/surface"]
event10 = "board_chocobo"
```

A key is a generated name as the decompiler writes it without symbols.

| Table | Key | Renames |
| --- | --- | --- |
| `[saved]` | Saved memory and flags: `bank1_24w`, `bank5_32_bit0` | The name in every script of the catalog |
| `[owner."<path>"]` | Owner memory, texts, entries: `local_4w`, `temp_4u`, `dialog_6`, `text0`, `kind15`, `stream2`, `event10` | The name in every file below the owner folder; `<path>` is relative to the catalog |
| `[owner."<path>"]` | `<file>.slot3` | The field entry of the entity file `<file>.fasm` and every `<file>.slot3` of the owner |
| `[owner."<path>"]` | `<file>.L2` | The label in the file `<file>` |

A renamed entry keeps its number: `entry appear[3] { }`. A renamed world
event gets the declaration `.event board_chocobo = 10` in the program's
`definitions.wmasm`. `party[1].slot3` stays unchanged, because it names a
slot of whichever entity is the party member.

The decompiler stops with an error, and does not apply the symbols, when:

- A new name is no identifier, is a reserved word, or has the form of a
  generated name.
- Two symbols of a scope get the same name. Saved names and the plain
  owner names form one scope; entries and labels form a scope per file.
- A new name is already an identifier of its scope: the catalog for saved
  names, the owner files for owner names, the file for labels.

A symbol that matches no name, and an owner without a folder, give a
warning. Field clips (`anim_3`) and executable identifiers have no symbols.

## Saved memory

Saved memory has one address space for all languages: `bank1[0]` to
`bank5[255]`, the five 256-byte banks of the save data. Field scripts,
world scripts, and battle AI read and write the same bytes; the compiler
converts the addresses for each language.

A 16-bit variable is stored low byte first and must not start at byte 255
of a bank (`L021`).

A memory declaration is also the reservation of that memory:

- Saved memory that more than one program uses is declared in the catalog
  definitions. The decompiler puts it there: a byte or word that a program
  uses as a whole value moves with all its flags; a flag of a byte that all
  programs use bit by bit moves alone.
- Saved memory that only one owner uses is declared in that owner's
  `definitions` file.
- Temporary memory (field `temp`, world `temp`, battle AI scratch) is
  declared in the owner's `definitions` file. Its lifetime is in the
  language manual.

The compiler checks every pair of declarations and gives warning `L023` for
two declarations that share a bit. Saved memory is checked across the
catalog and all owners of the project, because all programs share it.
Temporary memory is checked within the owner. A declaration marked `alias`
and a flag declared on a variable are part of the other declaration; they do
not overlap it.

The check covers script declarations only. Saved memory that the game reads
outside scripts, such as menu settings, must have a catalog declaration to
be protected.

### Catalog declarations

`catalog/definitions.def` and the `definitions.def` of each layer use the
`definitions 1` language. It holds `.var` and `.flag` declarations of saved
memory in the declaration syntax of the code languages:

```text
.language definitions 1

## Story progress counter.
.var game_moment: u16 at bank1[0]

## The villager gave the Potion. Reserved by this mod.
.flag villager_gift at bank3[200] bit 0
```

- Locations are saved memory only: `bank1[0]` to `bank5[255]`. Types are
  `u8`, `u16`, and `i16`.
- A flag can name a catalog variable instead of a byte:
  `.flag lift_moving at lift_state bit 2`. The flag is then part of that
  variable.
- `alias` works as in the code languages.
- `##` lines directly before a declaration are its description. Editors show
  the description on hover. Owner `definitions` files use the same rule.

```ebnf
definitions   = header, NL, ( declaration?, comment?, NL )* ;
header        = ".language", "definitions", "1" ;
declaration   = ".var", name, ":", int_type, "at", location, ( "alias", name )?
              | ".flag", name, "at", ( location | name ), "bit", integer ;
location      = bank, "[", integer, "]" ;
bank          = "bank1" | "bank2" | "bank3" | "bank4" | "bank5" ;
int_type      = "u8" | "u16" | "i16" ;
```

## Lexical rules

- Files use UTF-8. LF and CRLF are both line ends.
- The first line is the header: `.language <language> 1`. Text files add the
  domain: `.language text field 1`.
- A comment starts with `#` and ends at the end of the line. A comment that
  starts with `##` documents the next declaration. Text blocks have their
  own rules; see [TEXT.md](TEXT.md).
- Names start with a letter or `_` and continue with letters, digits, and
  `_`. Names are case-sensitive.
- Integers are decimal (`1250`), hexadecimal (`0x04`), or negative (`-200`).
  `_` separates digits: `100_000`. It cannot start or end the digits.
- Decimals (`0.5`) have digits on both sides of the point. They are valid
  only for arguments that accept them.
- Strings use double quotes, with the escapes `\"`, `\\`, and `\u{...}`.
- `true` and `false` are switch values. Words such as `clockwise` are
  choices that a command lists.
- A line continues after `,` and inside open `(`. A `{` ends a line; a `}`
  starts one.

## Shared syntax

All code languages use the same block, command, and declaration syntax.
The field manual, the world manual, and the battle AI manual add
conditions and expressions.

```text
.language world 1

entry init {
    if game_moment >= 1000 {
        environment.meteor(enabled=true)
    }
}
```

| Element | Form | Notes |
| --- | --- | --- |
| Entry | `entry name { ... }` | A named starting point. `entry a, b { ... }` gives one block several names. `name[N]` gives native number `N` a descriptive name; otherwise the generated name (`slot3`, `stream2`, `kind8`) is used. World event numbers are shared by all owners of a map, so the world declares their names once with `.event name = N`. |
| Command | `group.command(arg=value, arg=value)` | Arguments are named. Order has no effect. Unknown and duplicate arguments are errors. The parentheses are required, also without arguments: `text.wait()`. |
| Keyword statement | `return`, `end`, `nop`, `break`, `fallthrough`, `hold` | Statements that end or redirect execution are keywords without parentheses. Each manual lists its keywords; requests are written `call(target, priority=2)`. |
| Label | `@name:` on its own line | Visible in its file. |
| Condition | `if C { } else if C { } else { }` | Languages with conditions. |
| Loop | `loop { }`, `while C { }`, `break` | Languages with backward jumps. `while` needs conditional jumps; the language manual lists it. |
| Jump | `goto @L`, `goto @L unless C` | Languages with jumps. |
| Fall through | `fallthrough` | Last statement of an entry. Continues with the next code in the layout order of the language. Field, battle AI, actor, and camera have it; world entries are self-contained. |
| Tuple | `(1, 2, 3)` | At least two values. |
| Record | `(x=-200, y=400)` | Named values. |
| Color | `rgb8(r, g, b)`, `rgb5(r, g, b)`, `rgb_packed(a, b, c)` | 8-bit or 5-bit channels; `rgb_packed` keeps the three bytes of the actor `trail` color. A bare tuple is not a color. |

Declarations in a `definitions` file:

| Declaration | Meaning |
| --- | --- |
| `.var counter: u8 at temp[0]` | Names and reserves memory. Does not initialize it. |
| `.flag gate_open at bank1[42] bit 3` | Names and reserves a bit. |
| `.flag gate_open at door_bits bit 3` | Names a bit of the `u8` variable `door_bits`. |
| `.var low: u8 at bank1[0] alias game_moment` | Names memory that is part of another declaration. |
| `.const pause = 30` | Names a value. `.const limit: u16 = 50000` gives it a type. |

Each language lists its banks, types, and additional declarations.

## Expressions

World and battle AI scripts use expressions. The syntax and precedence are
shared; the value rules are in each manual.

| Precedence | Operators | Associativity |
| --- | --- | --- |
| 1 (highest) | Function call `f(a, b)`, member `a.b`, parentheses | |
| 2 | Unary `-`, `not`, `~` | Right |
| 3 | `*`, `/`, `%` | Left |
| 4 | `+`, `-` | Left |
| 5 | `<<`, `>>` | Left |
| 6 | `<`, `>`, `<=`, `>=` | Left |
| 7 | `==`, `!=` | Left |
| 8 | `&` | Left |
| 9 | `\|` | Left |
| 10 | `and` | Left |
| 11 (lowest) | `or` | Left |

Rules:

- **The left operand is evaluated first**, then the right one.
- **`and` and `or` evaluate both sides.** A random draw on the right side
  always happens.
- An operator that a language does not have is an error in that language.
- Expressions have no side effects except random draws. Commands and
  assignments are statements.

## Statuses

Each command in a reference has one of these statuses:

| Status | Meaning |
| --- | --- |
| `enabled` | Encoding and behavior are specified. |
| `provisional (Rxx)` | Encoding is specified; part of the behavior is not. Compiles with warning `L022`. The decompiler emits it. |
| `blocked (Rxx)` | Part of the encoding is not classified. No source form exists. Decompiling stock data that uses it fails with a research error. |
| `absent` | No stock data uses it. Not part of the language. |

Research entries `Rxx` are in the
[ledger](../LANGUAGES.md#coverage-and-preservation-ledger).

## Diagnostics and formatting

Diagnostic codes are defined in [EDITOR.md](EDITOR.md) and used by every
language. Errors prevent output; warnings mark valid code whose behavior is
risky or uncertain. The source tree stays available after parse errors.

The formatter indents blocks by four spaces, puts labels at column zero,
orders named arguments as the reference lists them, and breaks long lines
after commas. It keeps comments and does not change behavior. Text block
bodies stay unchanged apart from line-end normalization.
