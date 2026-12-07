# Writing field scripts

This manual defines the `field 1` source language for field scripts of the
original English PC release in `./ff7`.

Field scripts move characters, show dialogue, change the party and inventory,
open menus, change backgrounds, and start battles, movies, and field changes.
They read and write game variables. They cannot add executable effects or new
game mechanics.

Readers are mod authors and agents that write or review scripts. Agents should
read this manual once and then use the
[command reference](FIELD_REFERENCE.md) to look up commands.

| Document | Content |
| --- | --- |
| This manual | Execution model, syntax, types, control flow, configuration, examples, grammar |
| [FIELD_REFERENCE.md](FIELD_REFERENCE.md) | Every command: arguments, timing, behavior, status; opcode index |
| [TEXT.md](TEXT.md) | `.fftext` dialogue syntax and token list |
| [formats/field/](../formats/field/) | Field configuration files, including the entity list in `field.toml` |
| [LANGUAGES.md](../LANGUAGES.md#coverage-and-preservation-ledger) | Research entries `R01`... that block or limit commands |

## Contents

1. [A first script](#a-first-script)
2. [Design rules](#design-rules)
3. [How field scripts run](#how-field-scripts-run)
4. [Files and entities](#files-and-entities)
5. [Syntax](#syntax)
6. [Names and declarations](#names-and-declarations)
7. [Memory, types, and lifetimes](#memory-types-and-lifetimes)
8. [Units](#units)
9. [Conditions](#conditions)
10. [Control flow](#control-flow)
11. [Changing variables](#changing-variables)
12. [Dialogue text](#dialogue-text)
13. [Tutorial: an NPC who gives an item once](#tutorial-an-npc-who-gives-an-item-once)
14. [Stock example: a guard in md1stin](#stock-example-a-guard-in-md1stin)
15. [Recipes](#recipes)
16. [Diagnostics](#diagnostics)
17. [Grammar](#grammar)
18. [Rebuilding stock files](#rebuilding-stock-files)

## A first script

A field with one entity uses three files in the field folder.

`field.toml` lists the entities:

```toml
[[entity]]
name = "controller"
```

`definitions.fasm` declares the names that all scripts of the field use:

```text
.language field 1

.var counter: u8 at temp[0]
```

`entities/controller.fasm` holds the code of the entity:

```text
.language field 1

entry init {
    counter = 0
}

entry main {
    loop {
        counter++ wrap
        wait(frames=30)
        if counter >= 3 {
            break
        }
    }
    loop {
    }
}
```

How this runs:

- The field loads. `init` runs to its closing brace before the first frame.
  It sets `counter`, a byte of temporary memory, to zero. The closing brace
  of an entry is a `return`.
- From the first frame on, `main` runs. Each loop iteration adds one, waits
  30 frames (one second at 30 frames per second), and tests the counter.
- The closing brace of `loop` jumps back to the loop start. A backward jump
  ends the entity's turn for the current frame.
- At three, `break` leaves the loop. The second loop is empty. It yields
  every frame and keeps the entity idle.
- The file defines no `talk`, `contact`, or other entry. Each undefined entry
  is a `return`.

The `.var` declaration names memory. It does not initialize it.

## Design rules

These rules apply to every part of the language. They exist because authors
and agents must predict timing and behavior from the source alone.

1. **A statement is one instruction.** Every command, assignment,
   condition, request, `goto`, `break`, `return`, and `nop` compiles to
   exactly one instruction. `} else {`, the closing brace of `loop`, and a
   reachable closing brace of an entry also compile to one instruction each.
   Declarations, labels, comments, `fallthrough`, and other braces compile
   to nothing. The compiler adds no other instruction. See
   [instruction cost](#instruction-cost) for why the count matters.
2. **Timing is visible.** Each command either continues or waits. The
   reference states which. Backward jumps yield; nothing else yields
   silently.
3. **Names replace numbers inside a field.** Entities, entries, models,
   clips, texts, and music slots use names. The compiler resolves the
   numbers. Catalog asset IDs (items, materia, sounds, movies, fields,
   formations, shops, tutorials) stay numbers; the decompiler names them in a
   comment.
4. **Units are explicit.** Each numeric argument has one unit. The argument
   name or the reference states it. The compiler rejects values it cannot
   represent exactly. It never rounds.
5. **Unknown means unavailable.** An operand whose meaning is unknown has no
   source spelling. A command with incomplete behavior is marked
   `provisional` or `blocked` in the reference.
6. **Decompilation is exact.** Decompiling a stock field and compiling it
   again gives the same field; see
   [rebuilding stock files](#rebuilding-stock-files).
7. **Leave out what only returns.** Undefined entries and entry ends are
   `return`s. Source shows code, not padding.

## How field scripts run

### Frames

The field runs at 30 frames per second. In each frame the game does this, in
this order:

1. Samples the buttons.
2. Starts talk, contact, and line scripts whose triggers were detected in the
   previous frame.
3. Runs the script of each entity, in entity index order. See
   [Turns](#turns).
4. Updates the camera and starts requested battles, menus, movies, and
   minigames.
5. Moves actors, steps turns, offsets, jumps, ladders, and animations.
6. Detects talk, contact, and line triggers for the next frame.
7. Steps the fade, updates model effects, and draws the frame.

So a `move` started in frame N takes its first step in the same frame. A
script that waits for movement, turns, or animations continues one frame after
the motion completes.

### Turns

In each frame, every entity gets a **turn**. During its turn the entity runs
instructions of its active invocation until one of these happens:

| Event | Result |
| --- | --- |
| A waiting command cannot complete yet | The turn ends. The same command runs again in the next turn. |
| A backward jump (`loop` closing brace, `loop @label`) | The turn ends. Execution continues at the jump target in the next turn. |
| `return` | The invocation ends. See [Priorities](#priorities). |
| The entity has run 8 instructions in this turn | The turn ends. The next instruction runs in the next turn. |

Forward jumps, conditions, and commands that continue do not end the turn.

### Instruction cost

The 8-instruction limit makes the instruction count part of the timing. A
sequence of 20 instructions without waits needs three frames. Adding an
`if` or a `nop` can move later instructions into the next frame. This is why
rule 1 exists: you can count the statements in a block to know how many frames
it needs.

| Source | Instructions |
| --- | --- |
| Command, assignment, request, `return`, `nop`, `goto`, `break` | 1 |
| `if C {` or `goto @L unless C` | 1 |
| `} else {` and `} else if C {` | 1 (the forward jump over the else part), plus 1 for `if C` |
| `loop {` | 0 |
| `while C {` | 1 (the conditional jump) |
| `}` that closes a `loop` or `while` | 1 (the backward jump) |
| `}` that closes an `if` without `else` | 0 |
| `}` that closes an entry | 1 (`return`) if execution can reach it, else 0 |
| An undefined entry | 1 (`return`) when it runs |
| `fallthrough`, declarations, labels, comments | 0 |

Init code is exempt. See [Init and main](#init-and-main).

### Waits

A waiting command keeps the current invocation at that command until its
condition is true. Other entities and the game continue. A wait does not
freeze the field. Another script can change shared variables, close a
window, or replace an animation while you wait.

`wait(frames=N)` started in frame F continues in frame F+N and runs further
instructions in that frame. `wait(frames=0)` continues in frame F+1.

The wait countdown of `wait` belongs to the entity, not to the invocation. If
a higher-priority invocation of the same entity also uses `wait`, the
countdown is shared.

### Priorities

Each entity has 8 priority levels, 0 to 7. Lower numbers are higher
priority. Each level holds at most one invocation. In each turn, the entity
runs the invocation with the highest priority. Lower invocations stay
suspended at their current instruction.

| Priority | Normal use |
| --- | --- |
| 0 | Urgent requests that must preempt everything |
| 1 | Talk, contact, and line trigger scripts (set by the game) |
| 2 to 6 | Script requests |
| 7 | The main script |

When the active invocation executes `return`, it ends. The next lower
suspended invocation continues where it stopped. A `return` in main code
does not end it: main stays at that `return` and does not start again. See
[Init and main](#init-and-main).

**Requests.** A request asks an entity to run one of its entries at a
chosen priority. The entry runs as an invocation of the recipient, with the
recipient's turn, instruction budget, and wait countdown. It is not a
subroutine of the caller. The recipient accepts the request only if no
invocation exists at that priority. Three statements select what the caller
does:

| Statement | Caller behavior |
| --- | --- |
| `request(aerith.kneel, priority=2)` | Tries once and continues. If the recipient refuses, the request is lost. |
| `start(aerith.kneel, priority=2)` | Tries every turn until the recipient accepts. Then continues. |
| `call(aerith.kneel, priority=2)` | Tries every turn until the recipient accepts. Then waits until that invocation returns. |

The target is `<entity>.<entry>`. Any entity of the field can request any
entry of any entity, including its own, except `init` and `main`.
`party[0].kneel` to `party[2].kneel` target the entity that controls that
party slot when the request runs. An empty party slot gives no request. See
[party targets](#entries).

The game has no deadlock detection. Two entities that wait for each other
wait forever. A request to an entry that starts with `return`, such as an
undefined entry, is not admitted as a running invocation, so it cannot serve
as a synchronization point.

**Triggers.** The game starts talk, contact, and line scripts at priority 1.
A trigger starts only if the entity runs at a lower priority (2 to 7) at that
time. A trigger whose entry starts with `return` is skipped. If several
triggers of an entity fire in the same frame, the first of the remaining
triggers in this order wins and the others are lost: talk, contact, cross,
enter, leave, near.

| Entry | Slot | Fires when | Needs |
| --- | --- | --- | --- |
| `talk` | 1 | Confirm is pressed near the entity while the player faces it | Player control enabled, interaction enabled |
| `contact` | 2 | Model entities: the player-controlled actor collides with the entity. Line entities: the player is near the line and faces it. | Models: collision enabled; fires during scripted player movement too |
| `cross` | 3 | The player crosses the entity's line | `line.set`, player control enabled |
| `near` | 4 | Every frame while the player is near the line | `line.set`, player control enabled |
| `enter` | 5 | The player comes near the line | `line.set`, player control enabled |
| `leave` | 6 | The player moves away from the line | `line.set`, player control enabled |

Talk and contact fire for entities that execute `model.bind` or `line.set`.
The line entries fire only for entities that execute `line.set`. Only one
model talk trigger fires per frame: the entity the player faces most
directly.

### Init and main

Entry slot 0 of every entity holds two pieces of code:

- **Init code** is the `init` entry. It runs to its closing brace during
  field load, before the first frame, in entity index order. The
  8-instruction limit does not apply.
- **Main code** is the `main` entry. It starts at the instruction after the
  `return` of `init` and runs at priority 7 from the first frame on.

```text
entry init {
    model.bind(model=guard)
    place(x=-200, y=400, z=0, triangle=3)
}

entry main {
    loop {
    }
}
```

Rules:

- `init` contains no `return` statement. Its closing brace is the init
  `return`, and `main` starts after it.
- When main reaches its closing brace, it stays there. Main code does not
  start again; a main that must run on each frame needs a `loop`. Entries
  that other scripts request still run, and main returns to its closing
  brace after them.
- An undefined `init` is only a `return`. An undefined `main` is only a
  `return`: the entity runs only requested and triggered entries.
- If `init` cannot reach its closing brace, for example because it ends in
  a `loop` without `break`, the entity has no main code. Defining `main`
  is then an error.
- `entry main, talk { ... }` makes main and talk start the same code. Twelve
  stock entities share their main code with the entry in slot 1.
- Do not use waits or blocking commands in init code. Their behavior during
  field load is not part of this contract.

The game runs init code until it reaches a `return`, and main starts after
that `return`. The position is the `return` that init executes, not the
first `return` in the code. One stock entity depends on this: `mds5_dk`
entity 3 (Aerith) returns early when `bank2[160]` bit 2 is set, and
otherwise jumps over that `return` to the rest of its init code. The
decompiler writes that jump as a `goto` into `main`. Both paths reach a
`return` in main at once, so the entity behaves the same on both paths.

### Same-frame effects

Placement and facing commands change the actor immediately. Later
instructions in the same frame, of the same or another entity, read the new
values. Commands that start motion (move, turn, jump, animation) change state
during step 5 of the frame.

### Shared state

These resources are shared by all entities. Scripts that run at the same time
must agree on their use:

- Temporary memory (`temp`) and saved memory (`bank1` to `bank5`).
- The four dialogue windows and their parameters.
- The fade, the camera, music, and sound channels.
- The player-control, menu, encounter, and exit switches.
- The walkmesh triangle locks and background states.

A dialogue window advances only while the `dialog.show` or `dialog.choice`
that owns it is running. If a higher-priority invocation preempts the owner,
the window pauses.

## Files and entities

### Field folder

All sources of a field are in the folder named after the field:

```text
fields/md1stin/
  field.toml           # field settings and the entity list
  definitions.fasm     # names that all scripts of the field use
  entities/
    dir.fasm           # code of entity "dir"
    cl.fasm
    gu0.fasm
  en.fftext            # dialogue texts
  models.toml          # models and clips
  tutorial.tasm        # tutorials of the music slots, if any
  tutorial.fftext      # captions of these tutorials
  ...                  # camera, walkmesh, background, encounters
```

| File | Content |
| --- | --- |
| `field.toml` | Field settings and the `[[entity]]` list. See [field root](../formats/field/field.md#entities). |
| `definitions.fasm` | Field-wide declarations: memory, constants, points, windows. Optional. |
| `entities/<entity>.fasm` | The entries of one entity. Optional: an entity without a file has only undefined entries. |
| `en.fftext` | Named dialogue texts. See [TEXT.md](TEXT.md). |
| `tutorial.tasm`, `tutorial.fftext` | Tutorials that music slots of `field.toml` hold, in the [tutorial language](TUTORIAL.md). Only four stock fields have them. |
| Other field configuration | Models, clips, backgrounds, palettes, music, encounters. See [field formats](../formats/README.md#index). |

The field is the compilation unit. All entity files of a field compile into
one script area. A field cannot refer to the code or declarations of another
field.

### Entities

An **entity** is a field object that runs scripts. It can control a model, a
trigger line, or only scene logic. `field.toml` lists the entities in
execution order. The position in the list is the entity number:

```toml
[[entity]]
name = "dir"

[[entity]]
name = "cl"
```

The entity `name` selects the file `entities/<name>.fasm` and is the name
that scripts use. Names follow the [name rules](#syntax). Two names of a
field cannot differ only in letter case, so that the files stay distinct on
every file system.

### Entries

An **entry** is a named starting point of an entity's code. Each entity has
32 entry slots, 0 to 31. An entity file contains entry blocks:

```text
.language field 1

entry init {
    model.bind(model=aerith_model)
}

entry talk {
    dialog.show(window=speech, text=greeting)
}

entry kneel {
    animation.play(clip=aerith_model.kneel)
}
```

| Entry name | Slot | Meaning |
| --- | --- | --- |
| `init`, `main` | 0 | Init code and the main code that follows it. See [Init and main](#init-and-main). |
| `talk`, `contact` | 1, 2 | Trigger entries. |
| `cross`, `near`, `enter`, `leave` | 3, 4, 5, 6 | Trigger entries of line entities. |
| `slot1` to `slot31` | The number | An entry without a descriptive name. The decompiler writes these where no trigger can start the slot. |
| Another name | Chosen by the compiler | The lowest free slot from 7 that is above the slot of the previous entry in the file. |
| Another name with a slot: `kneel[9]` | The number | A named entry in a fixed slot. |

Rules:

- Entries appear in slot order. `init` comes first, then `main`.
- **An undefined entry is a `return`.** Leave out every entry that only
  returns.
- **The closing brace of an entry is a `return`** if execution can reach
  it. A last statement `return` has the same effect and the formatter
  removes it.
- Several names can share a block: `entry talk, contact { ... }`. All their
  slots start the same code.
- `entry slot3 { }` is an empty entry. It behaves like an undefined entry.
  The decompiler writes it where the stock layout has a separate `return`
  for that slot.
- `goto` and `goto ... unless` can jump to a label in a later entry of the
  same file. A file cannot jump into another file.

**Fall through.** `fallthrough` as the last statement of an entry continues
with the next code in slot order, without a `return`:

```text
entry talk {
    dialog.show(window=speech, text=greeting)
    fallthrough
}

entry contact {
    sound.play(sound=bump)
}
```

Talk shows the text and then plays the sound. If the next slot is
undefined, the next code is its `return`. If the entry is the last code of
the entity, execution continues with the code of the next entity in the
list. `fallthrough` compiles to nothing.

**Party targets.** `call(party[1].kneel, priority=2)` runs `kneel` on the
entity that controls party slot 1 at that time. The compiler resolves
`kneel` to a slot. Every entity that executes `character.bind` and defines
`kneel` must give it the same slot. Entities without the entry run a
`return`.

### Entry layout

The compiler places the code of an entity in slot order and calculates the
32 slot addresses. This layout reproduces the slot tables of all 10,523
stock entities:

1. Slot 0 holds the init code, then the main code.
2. Each defined entry is placed at the lowest of its slots. Its other slots
   point to the same code.
3. Each undefined slot gets a `return` instruction. Undefined slots that
   follow each other share it.
4. Undefined slots above the highest defined slot get no code if nothing
   can start them. They point to the start of the last code of the entity.
   A slot can be started if a trigger can fire for it (see the
   [trigger table](#priorities)) or if a request in the field names it.

The layout does not change behavior: each slot starts the same code in
every layout. For the 10,523 stock entities, the decompiler writes 3,701
empty entries. It also writes 143 extra names on empty entries and 718
extra names on entries with code.

Two stock cases need configuration instead of an entry:

- `junin2` entity 16 has no code. All its slots point to the code of the
  next entity. Its list record states `code_of = "test"`.
- In `snw_w` entity 12, slots that nothing can start point to the end of
  the script area. The compiler points them to the last code instead and
  the build report lists this normalization.

## Syntax

- Files use UTF-8. The first line is `.language field 1`.
- A comment starts with `#` and ends at the end of the line.
- `definitions.fasm` holds declarations only. An entity file holds entry
  blocks only.
- Each line holds one statement, one declaration, one label, or one entry
  header. A label ends with `:` and stands on its own line.
- Indentation is not significant. The formatter indents blocks by four
  spaces.
- Names are case-sensitive. They start with a letter or `_` and continue with
  letters, digits, and `_`.
- Labels start with `@`: `@done`. A label is visible in its entity file
  only. Two entity files can use the same label names.
- A command is a name with named arguments in parentheses, separated by
  commas: `move(x=-200, y=400)`. A command without arguments keeps the
  parentheses: `animation.wait()`. Argument order has no effect. Unknown and
  duplicate arguments are errors. Omitted arguments take the default given in
  the reference; arguments without a default are required.
- Requests take the target as their first argument:
  `call(aerith.kneel, priority=2)`.
- A line can continue after a comma or inside open parentheses or braces.
- Integers are decimal (`1250`), hexadecimal (`0x04`), or negative (`-200`).
  Underscores separate digits: `100_000`.
- Decimal fractions (`0.5`) are valid only for arguments that accept them.
- `true` and `false` are switch values. Words such as `clockwise` are
  choices that the command lists.
- Catalog asset IDs are integers: `sound.play(sound=360)`. The decompiler
  appends the asset name: `inventory.add(item=0, count=1) # Potion`.
- Tuples group values: `(255, 128, 0)`. Records group named values:
  `(x=-200, y=400)`.

## Names and declarations

### Scopes

Scripts use names without imports. Each name comes from one of these
scopes:

| Scope | Source | Names | Visible in |
| --- | --- | --- | --- |
| Language | This manual | Characters, buttons, banks, choices such as `clockwise` | All scripts |
| Catalog | `catalog/definitions.def` and the `definitions.def` of each [layer](../CATALOG.md#composition-and-allocation) | Saved variables and flags, such as `game_moment` | All fields |
| Catalog assets | IDs, not names | Items, materia, sounds, movies, fields, shops, tutorials, formations | Arguments of that kind |
| Field | `field.toml`, `models.toml`, `en.fftext`, `definitions.fasm` | Entities, music slots, models, clips, texts, field declarations | All entity files of the field |
| Entity file | The file | Labels | That file |

A name can be declared once. A field declaration with the name of a catalog
variable or flag is an error, also when it names the same memory.

A catalog asset argument takes the native ID of the asset:
`inventory.add(item=0)` adds a Potion. The decompiler appends the name of each
ID as a comment (see [comments on IDs](COMMON.md#comments-on-ids)); the
compiler ignores comments, so a comment can be stale after an edit.

### Field declarations

`definitions.fasm` contains these declarations:

| Declaration | Meaning |
| --- | --- |
| `.var counter: u8 at temp[0]` | Names and reserves memory. Does not initialize it. |
| `.flag gate_open at bank1[42] bit 3` | Names and reserves a bit of a byte. |
| `.flag gate_open at door_bits bit 3` | Names a bit of the `u8` variable `door_bits`. |
| `.var moment_low: u8 at bank1[0] alias game_moment` | Names memory that is part of another declaration. |
| `.const pause = 30` | Names a value. `.const limit: u16 = 50000` gives it a type. |
| `.point flowerbed = (x=-200, y=400, z=0, triangle=3)` | Names a position. `facing=90` is optional. |
| `.window speech = 0` | Names dialogue window 0..3. Does not open it. |

### Catalog declarations

Saved memory that several fields or the world map use is declared in the
catalog file `catalog/definitions.def`:

```text
.language definitions 1

## Story progress counter.
.var game_moment: u16 at bank1[0]

## The villager gave the Potion. Reserved by this mod.
.flag villager_gift at bank3[200] bit 0
```

A flag can name a catalog variable instead of a byte. The flag is then part
of that variable. The decompiler declares saved memory in the catalog when
more than one program uses it. It declares memory that only one field uses
in that field's `definitions.fasm`. See
[catalog declarations](COMMON.md#catalog-declarations).

### Overlapping memory

Two declarations overlap when they share a bit. The compiler checks every
pair of declarations and gives warning `L023` for an overlap:

- `temp` declarations are checked within the field.
- Declarations of saved banks are checked across the catalog and all
  fields of the project, because all fields share saved memory.
- A declaration with `alias` and a flag declared on a variable are part of
  the other declaration. They do not overlap it.

The check covers script declarations only. Saved memory that the game reads
outside scripts, such as menu settings, must have a catalog declaration to
be protected. Declare it before you reuse a byte that stock scripts do not
seem to use.

## Memory, types, and lifetimes

### Banks

| Bank | Size | Lifetime | Use |
| --- | --- | --- | --- |
| `temp` | 256 bytes | Cleared when a field loads | Scratch values of the current field |
| `bank1` to `bank5` | 256 bytes each | Saved with the game | Story progress, flags, persistent counters |

`temp[2]` is byte offset 2. A two-byte variable at `temp[2]` occupies
offsets 2 and 3. Word variables can start at any offset from 0 to 254.

A memory declaration is also the reservation of that memory. See
[Overlapping memory](#overlapping-memory).

`temp` is shared by all entities of the field. Saved banks are shared by all
fields and by the world map. A byte that one field does not use can be in
use by another field.

### Types

| Type | Values | Size |
| --- | --- | --- |
| `u8` | 0 to 255 | 1 byte |
| `u16` | 0 to 65535 | 2 bytes |
| `i16` | -32768 to 32767 | 2 bytes |
| `u24` | 0 to 16777215 | 3 byte components; materia AP only |
| `u32` | 0 to 4294967295 | 2 word components; gil and window numbers only |
| `character` | `Cloud`, `Barret`, `Tifa`, `Aerith`, `RedXIII`, `Yuffie`, `CaitSith`, `Vincent`, `Cid`, `YoungCloud`, `Sephiroth`, or `empty` | 1 byte |

Flags are bits of a `u8`. Other special character identities need their
catalog definition.

### Wide values

`u24` and `u32` exist because a few commands accept values that the game
stores in several parts. Their declaration lists the parts from least to most
significant:

```text
.var reward: u32 at (temp[8], temp[10])
.var earned_ap: u24 at (temp[12], temp[13], temp[14])

gil.add(amount=reward)
materia.add(materia=Fire, ap=earned_ap)
```

A part can be a constant: `.var reward: u32 at (temp[8], 0)`. Parts can be in
different banks. A wide variable does not reserve its memory: declare each
part as a variable of its own as well, as the decompiler does. Wide variables are valid only in the commands that the
reference marks with `u32` or `u24`. They have no arithmetic or assignment.
A wide destination such as `gil.read(into=balance)` needs memory for every
part.

### Arguments that read variables

Most arguments are fixed when the script compiles. The reference marks
arguments that also accept a variable with `*`, for example `x: i16*`. Use a
variable only there. A variable whose value fits the range is still not
accepted for a fixed argument, because the game reads that argument as a
fixed value.

## Units

| Quantity | Source unit | Notes |
| --- | --- | --- |
| Field position | Field units, `i16` | X and Y lie on the ground plane; Z is height. The field camera decides how they project to the screen. |
| Walkmesh triangle | Triangle number, `u16` | Must exist in the field. The field viewer shows triangle numbers. |
| Screen position | Logical field pixels, X right, Y down | Windows, background scroll, camera scroll. Independent of the desktop window size. Never use a screen position as a field position. |
| Angle | Degrees (`angle=`) or 256-step turn units (`steps=`) | Degrees must be a multiple of 360/256 = 1.40625. `angle=90` equals `steps=64`. |
| Script time | Field frames, 30 per second (`frames=`) | |
| Audio time | Audio ticks, 60 per second (`audio_ticks=`) | Music and sound fades. |
| Movement speed | `per_256_frames=`: field units moved in 256 frames at field scale 512 | The game multiplies by field scale / 512. `units_per_second=` converts with the field's scale and must be exact. |
| Animation speed | `slowdown=` 1 to 255 | 1 plays at the clip's normal rate, 2 at half the rate. |
| Window color | `rgb8(r, g, b)`, channels 0 to 255 | |
| Palette color offset | `rgb5(r, g, b)`, channels -128 to 127 in 5-bit levels | 0 to 31 is black to full intensity. |

The decompiler prints degrees and units per second only when the stored value
converts exactly to a whole number. Otherwise it prints steps or the speed
unit. For example, facing 64 prints `angle=90`, and facing 136 prints
`steps=136`.

`rgb8` and `rgb5` prevent mixing up the two color scales. A bare tuple is not
accepted as a color.

## Conditions

A condition is one comparison, one bit test, or one special test:

| Form | True when |
| --- | --- |
| `a == b`, `a != b` | Equal, not equal |
| `a < b`, `a > b`, `a <= b`, `a >= b` | Ordered comparison |
| `a & b` | The bitwise AND is not zero |
| `a ^ b` | The bitwise XOR is not zero |
| `a \| b` | The bitwise OR is not zero |
| `flag`, `not flag` | The flag bit is set, not set |
| `bits[3]`, `not bits[3]` | Bit 3 of the `u8` variable `bits` is set, not set |
| `party contains Aerith` | Aerith is in the field party |
| `roster contains Yuffie` | Yuffie is available for party selection |
| `key confirm held` | The button is down in this frame |
| `key confirm pressed`, `key confirm released` | The button changed in this frame |
| `key (confirm, cancel) pressed` | Any listed button matches |

Rules:

- Each side is a literal, a constant, or a variable. At least one side has a
  type: a variable or a typed constant. `i16` compares signed; `u8` and `u16`
  compare unsigned. Mixing signed and unsigned operands is an error.
- `not` applies only to flags and bit tests. To negate a comparison, write the
  opposite operator: `counter < 3` instead of `not counter >= 3`.
- A condition contains no arithmetic and no `and`/`or`. Compute values in
  earlier statements and nest conditions for several requirements.
- Buttons are `up`, `down`, `left`, `right`, `confirm`, `cancel`, `menu`,
  `switch`, `target`, `page_next`, `page_previous`, `camera`, and
  `alternate` (see below). `any` matches every button, including the
  unnamed bit `0x0400`.
- Many stock button tests also name `alternate`:
  `key (confirm, alternate) pressed`. On PC it gives the same result as the
  test without it. New scripts do not need it.

## Control flow

```text
if game_moment >= 1250 {
    dialog.show(window=speech, text=after_plate)
} else if met_aerith {
    dialog.show(window=speech, text=again)
} else {
    dialog.show(window=speech, text=first_time)
}

loop {
    if key confirm pressed {
        break
    }
    wait(frames=1)
}

while counter < 3 {
    counter++ wrap
    wait(frames=1)
}

goto @done unless counter >= 3
counter = 0
@done:
    return
```

| Statement | Behavior |
| --- | --- |
| `if C { A }` | Runs A when C is true. |
| `if C { A } else { B }` | Runs A or B. |
| `} else if C {` | Chains tests. |
| `loop { A }` | Repeats A. Each iteration ends the turn. |
| `while C { A }` | Runs A while C is true. Tests C before each iteration. Each iteration ends the turn. |
| `break` | Continues after the innermost `loop` or `while`. |
| `goto @L` | Continues at a later label. |
| `goto @L unless C` | Continues at a later label when C is false. |
| `loop @L` | Continues at an earlier label and ends the turn. |
| `return` | Ends the invocation. |
| `fallthrough` | Last statement of an entry. Continues with the next code in slot order. See [Entries](#entries). |
| `request`, `start`, `call` | Requests an entry. See [Priorities](#priorities). |
| `nop` | Does nothing. Costs one instruction. |

`goto` and `goto ... unless` jump forward only. `loop @L` jumps backward
only. The direction is part of the timing, so the keyword states it.

An `if` with `else` costs two instructions: the test, and the jump over the
`else` part at `} else {`.

**Block length.** A test of a button, party member, or roster can skip at
most 255 bytes of code. The compiler reports a longer block; it does not
split it.

Labels can be placed inside and after blocks, and code can fall through into
a label. A label before the closing brace of an entry marks its `return`.
`goto` can jump into a later entry of the same file. The decompiler uses
structured forms when the jumps nest and labels otherwise.

## Changing variables

| Statement | Notes |
| --- | --- |
| `x = v` | Width comes from `x`. |
| `x += v wrap`, `x -= v wrap` | Wraps around the type range. |
| `x += v clamp`, `x -= v clamp` | `u8` only. Stops at 255 or 0. |
| `x += v clamp_high` | `i16` only. Stops at 32767; still wraps below -32768. |
| `x++ wrap`, `x-- wrap` | Adds or subtracts 1. |
| `x++ clamp`, `x-- clamp` | `u8` only. |
| `x++ clamp_high` | `i16` only. |
| `x *= v` | `u8` stops at 255; `i16` stops at 32767 and wraps below -32768. |
| `x /= v`, `x %= v` | Division by zero leaves `x` unchanged. Signed division rounds toward negative infinity: -7 / 3 = -3, remainder 2. A constant zero divisor is a warning. |
| `x &= v`, `x \|= v` | |
| `x ^= v` | `u8` only. |
| `set f`, `clear f` | `f` is a flag or `bits[3]`. |

Word arithmetic uses `i16` declarations. A value above 32767 cannot be
treated as unsigned in arithmetic. Stock scripts never use the word forms
of `^=`, `-= clamp_high`, `-- clamp_high`, or a bit toggle, so the
language has no source form for them.

`+= 1` and `++` are different instructions. The decompiler keeps the form
it finds.

Other value operations, such as random numbers and combining bytes into a
word, are commands. See the reference.

## Dialogue text

Dialogue lives in the field's `.fftext` file:

```text
.language text field 1

text greeting {
{name:aerith}
I want to check on my flowers.
}

text question {
Do you want flowers?
{tab.wide}Yes
{tab.wide}No
}
```

Each block defines a text name that scripts of this field can use:
`dialog.show(window=speech, text=greeting)`. The newline after `{` and the
newline before `}` delimit the body. Other newlines in the body are line
breaks. Spaces in the body are visible. [TEXT.md](TEXT.md) lists all tokens,
such as `{page}`, `{color:red}`, `{party:0}`, and `{variable:decimal}`.

## Tutorial: an NPC who gives an item once

Goal: a villager gives the player a Potion on the first talk. Later talks
show another line. Player movement and the menu are locked while the
villager talks.

**1. Reserve a flag.** The mod's `definitions.def` declares bit 0 of saved
byte `bank3[200]` as the flag `villager_gift`. See
[catalog declarations](#catalog-declarations). Build the project once: if
another script declares this bit, the compiler reports `L023`.

**2. Write the texts** in `en.fftext`:

```text
.language text field 1

text gift_text {
{name:villager}
Take this. You look like you need it.
}

text received_text {
Received "Potion"!
}

text again_text {
{name:villager}
Take care out there.
}
```

**3. Add the entity** to the list in `field.toml`:

```toml
[[entity]]
name = "villager"
```

**4. Name the window** in `definitions.fasm`:

```text
.language field 1

.window speech = 0
```

**5. Write the script** in `entities/villager.fasm`:

```text
.language field 1

entry init {
    model.bind(model=villager_model)
    place(x=-200, y=400, z=0, triangle=3)
    face(angle=180)
    animation.loop(clip=villager_model.idle)
}

entry talk {
    player.enabled(value=false)
    menu.enabled(value=false)
    turn(entity=cloud, frames=10, direction=closest)
    if not villager_gift {
        dialog.show(window=speech, text=gift_text)
        set villager_gift
        inventory.add(item=potion, count=1)
        dialog.show(window=speech, text=received_text)
    } else {
        dialog.show(window=speech, text=again_text)
    }
    player.enabled(value=true)
    menu.enabled(value=true)
}
```

The field's `models.toml` must name a `villager_model` model with an `idle`
clip, and the entity list must contain an entity `cloud`. `main` and
`contact` are undefined, so they only return.

Decisions this script makes, which an agent must ask about when a request
does not state them:

- The flag is set before the item is given. If the player could interrupt
  between the two, the order would decide whether the item can be lost or
  duplicated. Here nothing can interrupt, because talk runs at priority 1
  and the script does not wait between the two commands.
- The menu and movement stay locked until the last window closes.
- The villager turns toward `cloud`. If the leader can be another character,
  use `turn(party_slot=0, ...)` instead.

## Stock example: a guard in md1stin

This is entity 9 (`gu0`) of `md1stin`, the first field of the game, in
`entities/gu0.fasm`. Each statement is one instruction.

```text
entry init {
    model.bind(model=gu0_model)
    place(x=3596, y=27777, z=310, triangle=20)
    face(angle=90)
    if game_moment >= 1 {
        place(x=3767, y=27722, z=310, triangle=20)
        face(steps=136)
        animation.loop(clip=gu0_model.anim_3)
    }
}

entry main {
    loop {
    }
}

entry talk {
    player.enabled(value=false)
    menu.enabled(value=false)
    if not bank5_32_bit0 {
        sound.play(sound=360, pan=center) # sound/360.wav
        window.layout(window=0, x=83, y=10, width=138, height=25)
        dialog.show(window=0, text=dialog_6)
        set bank5_32_bit0
        inventory.add(item=0, count=1) # Potion
    } else if not bank5_32_bit1 {
        sound.play(sound=360, pan=center) # sound/360.wav
        window.layout(window=0, x=83, y=10, width=138, height=25)
        dialog.show(window=0, text=dialog_6)
        set bank5_32_bit1
        inventory.add(item=0, count=1) # Potion
    }
    player.enabled(value=true)
    menu.enabled(value=true)
    fallthrough
}

entry slot3 {
    collision.enabled(value=false)
    turn(angle=135, easing=cosine, frames=10, direction=closest)
    wait(frames=32)
    animation.play(clip=gu0_model.anim_4)
    move.speed(per_256_frames=2048)
    wait(frames=8)
    move(x=3704, y=28044)
    face(steps=136)
    animation.play(clip=gu0_model.anim_5, completion=hold)
    call(gu1.slot4, priority=6)
    interaction.enabled(value=false)
    collision.enabled(value=false)
    model.visible(value=false)
}
```

Other fields use other bits of `bank5[32]`, always bit by bit. Bits 0 and 1
belong to this field only, so the decompiler declares them in
`md1stin/definitions.fasm`:

```text
.flag bank5_32_bit0 at bank5[32] bit 0
.flag bank5_32_bit1 at bank5[32] bit 1
```

What the example shows:

- `main` is an empty `loop`: a backward jump to itself. It yields every
  frame.
- Talk ends with `fallthrough` because the stock code has no `return` of its
  own. It continues into the `return` of the undefined contact entry. Contact
  is left out because the layout rule recreates its `return` at `03BC`.
- `} else if` is the forward jump at `0395` plus the condition at `0397`.
  Both false paths of the conditions jump to `03B8`.
- The entity `dir` requests slot 3, so slot 3 can be started and is written
  as `slot3`. Slots 4 to 31 point to the same code. Nothing can start them,
  so the layout rule recreates them and the source does not name them.
- Facing 136 is 191.25 degrees, so the decompiler prints `steps=`. Facing
  96 is 135 degrees and prints `angle=135`.
- Unnamed clips, texts, entries, and memory get generated names (`anim_3`,
  `dialog_6`, `slot3`, `bank5_32_bit0`). Texts, entries, and memory can be
  renamed in their declaring file, or in a
  [symbols file](COMMON.md#symbols) that keeps the names for the next
  decompile. Clips have no name declaration and keep the generated names.

## Recipes

### Lock the player during a scene

```text
player.enabled(value=false)
menu.enabled(value=false)
# ... scene ...
player.enabled(value=true)
menu.enabled(value=true)
```

`player.enabled` stops movement input only. It does not stop menus,
dialogue, or other scripts. Talk and line triggers do not fire while player
control is disabled; contact triggers still fire.

### Run a scene on another entity and wait for it

```text
call(aerith.kneel, priority=2)
```

The caller continues after the `kneel` entry of `aerith` returns. If the recipient never
returns, the caller waits forever.

### Wait for a flag that another entity sets

```text
loop {
    if door_open {
        break
    }
}
```

The `loop` closing brace yields, so the poll costs one turn per frame.

### Open a door

```text
sound.play(sound=door_creak)
background.hide(state=door, bit=0)
background.show(state=door, bit=1)
triangle.lock(triangle=12, value=false)
```

Background states change pictures only. Unlock the walkmesh triangle
separately if the door blocks the path.

### Leave the field with a fade

```text
player.enabled(value=false)
fade(color=rgb8(0, 0, 0), mode=cover, step=16, progress=0)
fade.wait()
field.enter(field=md1_1, x=-200, y=400, triangle=3, facing=90)
```

`field.enter` waits for the transition and unloads this field's entities. No
statement after it runs.

### Give a reward once

See the [tutorial](#tutorial-an-npc-who-gives-an-item-once).

## Diagnostics

Diagnostic codes are defined in [EDITOR.md](EDITOR.md). Examples of messages
the compiler gives:

```text
error[L005]: value out of range
  --> entities/villager.fasm:24:42
   |
24 |        inventory.add(item=potion, count=300)
   |                                         ^^^ count is u8, 0..255
```

```text
error[L010]: block too long for a button condition
  --> entities/gate.fasm:10:5
   |
10 |     if key confirm pressed {
   |     ^^^^^^^^^^^^^^^^^^^^^^ the block is 312 bytes; this condition can skip 255 bytes
   = help: move the block body to a label after the loop and use `goto`
```

```text
error[L021]: angle not representable
  --> entities/villager.fasm:12:10
   |
12 |     face(angle=100)
   |          ^^^^^^^^^ angles are multiples of 1.40625 degrees
   = help: nearest values are(angle=99.84375 (steps=71) and angle=101.25 (steps=72))
```

```text
error[L008]: `return` in init
  --> entities/guard.fasm:5:5
   |
 5 |     return
   |     ^^^^^^ main code starts after the first return of slot 0
   = help: end init with its closing brace
```

```text
warning[L023]: overlapping memory declarations
  --> definitions.fasm:5:1
   |
 5 | .var door_state: u8 at bank3[200]
   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ shares bit 0 with `villager_gift`
   = note: `villager_gift` is declared in edits/story/definitions.def:4
   = help: choose another byte, or declare the flag on `door_state` if both mean the same memory
```

## Grammar

`?` is optional, `*` is zero or more, `+` is one or more. Quoted text is
literal. `NL` is LF or CRLF. Horizontal space between tokens is optional
except between words.

```ebnf
definitions   = header, NL, ( declaration?, comment?, NL )* ;
entity_file   = header, NL, ( entry?, comment?, NL )* ;
header        = ".language", "field", "1" ;
comment       = "#", { any character except newline } ;

entry         = "entry", entry_name, ( ",", entry_name )*, "{", comment?, NL,
                body_line*, "}" ;
entry_name    = name, ( "[", integer, "]" )? ;
body_line     = ( label_line | statement )?, comment?, NL ;
label_line    = label, ":" ;
label         = "@", name ;

declaration   = ".var", name, ":", var_type, "at", storage, ( "alias", name )?
              | ".flag", name, "at", ( location | name ), "bit", integer
              | ".const", name, ( ":", int_type )?, "=", literal
              | ".point", name, "=", record
              | ".window", name, "=", integer ;
storage       = location | "(", part, ( ",", part )+, ")" ;
part          = location | integer ;
location      = bank, "[", integer, "]" ;
bank          = "temp" | "bank1" | "bank2" | "bank3" | "bank4" | "bank5" ;
int_type      = "u8" | "u16" | "i16" ;
var_type      = int_type | "u24" | "u32" | "character" ;

statement     = command | assignment | control | request ;
request       = ( "request" | "start" | "call" ), "(", target, ",", "priority", "=", integer, ")" ;
target        = ( name | "party", "[", integer, "]" ), ".", name ;
command       = dotted_name, "(", ( argument, ( ",", argument )* )?, ")" ;
argument      = name, "=", value ;
assignment    = name, assign_op, operand, overflow?
              | name, ( "++" | "--" ), overflow
              | ( "set" | "clear" ), bit_ref ;
assign_op     = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" ;
overflow      = "wrap" | "clamp" | "clamp_high" ;
control       = "if", condition, "{"
              | "}", "else", "{"
              | "}", "else", "if", condition, "{"
              | "loop", "{"
              | "while", condition, "{"
              | "}"
              | "break"
              | "goto", label, ( "unless", condition )?
              | "loop", label
              | "return"
              | "fallthrough"
              | "nop" ;

condition     = operand, compare_op, operand
              | "not"?, bit_ref
              | ( "party" | "roster" ), "contains", name
              | "key", buttons, ( "held" | "pressed" | "released" ) ;
compare_op    = "==" | "!=" | "<" | ">" | "<=" | ">=" | "&" | "^" | "|" ;
bit_ref       = name | name, "[", integer, "]" ;
buttons       = name | "(", name, ( ",", name )+, ")" ;

operand       = integer | name ;
value         = literal | dotted_name | tuple | record | color ;
literal       = integer | decimal | string | "true" | "false" ;
tuple         = "(", value, ( ",", value )+, ")" ;
record        = "(", name, "=", value, ( ",", name, "=", value )*, ")" ;
color         = ( "rgb8" | "rgb5" ), "(", integer, ",", integer, ",", integer, ")" ;
dotted_name   = name, ( ".", name )* ;
name          = ( letter | "_" ), { letter | digit | "_" } ;
```

Lexical rules:

- `integer` is decimal or `0x` hexadecimal, with an optional `-`. `_` can
  separate digits but cannot start or end the digits.
- `decimal` has digits on both sides of the point. It is valid only for
  arguments that accept fractions.
- `string` uses `"`, with the escapes `\"`, `\\`, and `\u{...}`.
- A line continues after `,` and inside open `(` brackets. A `{` ends a line;
  a `}` starts one.
- Braces of entries, `if`, `else`, `loop`, and `while` must balance in each entity
  file. Labels can appear inside blocks.
- `entry`, `nop`, `return`, `fallthrough`, `break`, `loop`, `while`, `if`, `else`,
  `goto`, `unless`, `not`, `set`, `clear`, `request`, `start`,
  `call`, `party`, `roster`, `key`, `contains`, `wrap`, `clamp`,
  `clamp_high`, `alias`, and the bank names are reserved words. They cannot
  be declared as names. Argument names, such as `start=` of `line.set`, are
  not affected.
- `slot1` to `slot31` and the trigger names are entry names with a fixed
  slot. They cannot be declared as other names.

The field grammar extends the [shared syntax](COMMON.md#shared-syntax) with
conditions and the field statements. It uses the lexical rules of
[COMMON.md](COMMON.md#lexical-rules).

## Rebuilding stock files

- The compiler emits exactly the statements of the source, plus the
  `return` of each reachable entry end and of undefined slots, as the
  [entry layout](#entry-layout) defines. It inserts no waits, jumps,
  cleanup, or scratch variables.
- Decompiling a stock field and compiling it again gives the same field. A
  few byte-level differences have no effect in the game; the build report
  lists them, and [LOWERING.md](LOWERING.md#field-encodings) describes
  them.
- The [statuses](COMMON.md#statuses) of the reference say which commands
  are fully known.

An agent uses this manual and the reference to decide what a request needs.
It inspects the field, the model clips, existing scripts, and saved-memory
reservations. It reports missing facts and asks the user about policy
choices, such as whether an event can repeat, what interrupts it, or which
animation to use when no suitable clip exists. The compiler does not make
these decisions.
