# Writing world scripts

This manual defines the `world 1` language for the world map event scripts
of the original English PC release in `./ff7`.

World scripts place and move world models, start vehicle interactions,
show messages, change the camera and environment, and start battles and
field changes. They read and write saved memory and a small temporary
memory. They cannot add executable effects or new world mechanics.

Read [COMMON.md](COMMON.md) first for files, names, saved memory, and the
shared syntax. Use the [command reference](WORLD_REFERENCE.md) to look up
commands.

| Document | Content |
| --- | --- |
| This manual | Execution model, files and entries, expressions, memory, control flow, examples, grammar |
| [WORLD_REFERENCE.md](WORLD_REFERENCE.md) | Every command, system value, and function: arguments, timing, subject, behavior |
| [TEXT.md](TEXT.md) | `.fftext` message syntax |

## Contents

1. [A first script](#a-first-script)
2. [How world scripts run](#how-world-scripts-run)
3. [Files and entries](#files-and-entries)
4. [Memory and values](#memory-and-values)
5. [Expressions](#expressions)
6. [Statements and control flow](#statements-and-control-flow)
7. [Requests](#requests)
8. [Stock example: the Midgar Zolom countdown](#stock-example-the-midgar-zolom-countdown)
9. [Recipes](#recipes)
10. [Diagnostics](#diagnostics)
11. [Grammar](#grammar)
12. [Rebuilding stock files](#rebuilding-stock-files)

## A first script

`world/surface/events/models/highwind.wmasm`:

```text
.language world 1

entry contact_button {
    if highwind_unlocked {
        vehicle.board()
    } else {
        window.layout(x=40, y=160, width=240, height=40)
        message.show(text=highwind_locked)
        message.wait()
    }
}
```

How this runs:

- The player touches the Highwind while holding Confirm. The game requests
  event 4, `contact_button`, on the Highwind.
- `highwind_unlocked` is a saved flag declared in the catalog. The `if`
  reads it.
- `vehicle.board` starts boarding. Otherwise the script opens window 0,
  shows a message from the world text file, and waits until the window is
  idle.
- The closing brace of the entry is a `return`. The event ends, and the
  Highwind continues with its `idle` event.

## How world scripts run

### Frames and turns

The world map runs at 30 frames per second. In each frame the event
machine runs the system context first, then each world model in the active
model list. A model created during the frame is put at the front of the
list. The list is followed live, so creating or removing a model can change
which models run in that frame.

During its turn, an entity runs instructions until a command **yields**.
There is no instruction budget:

| Event | Result |
| --- | --- |
| A waiting command cannot complete | The turn ends. The command runs again in the next frame. |
| A request | The request is made and the turn ends. |
| `return` of the outermost event | The event ends, the scheduler requests `idle` (or `exit` during exit), and the turn ends. |
| `return` of an interrupting event | The interrupted event continues at once, in the same turn. |
| Jumps, conditions, assignments, other commands | Execution continues. |

**A loop must contain a command that yields.** A backward jump does not
end the turn. A `loop` or `while` whose body never waits or requests hangs
the game. The compiler rejects a loop without a yielding command on every
path (`L019`).

### Executing and selected entity

Each turn has two entities:

- The **executing entity** owns the event, its position in the code, and
  its countdown.
- The **selected entity** receives most commands. `model.select` and
  `model.spawn` change it. At the start of each turn it is the executing
  entity.

The reference states the subject of each command: `selected`, `executing`,
or `global`. Waits on messages and requests rewind the selected entity's
code, so the selected entity must be the executing entity when they run,
unless the code means to rewind the selected entity. The compiler warns
(`L019`) when such a wait can run while another model may be selected.
Stock scripts have 17 such waits, for example in the `contact_button` event
of `chocobo`, which waits for `player_model` after a request to it.

### Events and priorities

Each entity runs at most one event at a time, plus up to three interrupted
events below it. An event number has a fixed priority:

| Event | Priority |
| --- | --- |
| 0, 1, 2 | 0 |
| 3 | 1 |
| 4 | 2 |
| 5 and higher | 3 |
| Mesh events | 3 |

A request starts its event when the entity is idle, when the new priority
is higher, or when both priorities are 3. Otherwise the request is
discarded. An accepted request interrupts the running event, which
continues after the new event returns. Requests to an entity whose requests
are disabled (`model.requests(enabled=false)`) are discarded; system
requests are never disabled.

A request for an event that the entity does not define restores the
interrupted event at once. An event that only returns is different: it
ends the turn and requests `idle`. So the language keeps every defined
event, also when it only returns.

### Triggers

| Trigger | Event |
| --- | --- |
| World map loads | System `init` |
| World map exits | System `exit`; during exit each linked model receives `exit` on its outermost return |
| A system or model event returns | `idle` of that entity |
| A model is created by `model.spawn` | `init` of that model |
| The player touches a model | `contact` (event 3), or `contact_button` (event 4) while the player holds Confirm. A new press is not needed. Needs player control and no exit. |
| The player enters a triangle with special value 3 to 7 | Mesh event `special - 3` of that mesh. Moving into another mesh with the same special value does not trigger again. |


## Files and entries

### World folder

```text
world/
  en.fftext                    # messages of all world programs
  surface/                     # wm0
    world.toml                 # settings, mesh table
    definitions.wmasm          # temporary memory, constants, event names
    events/
      system.wmasm             # system events
      models/
        cloud.wmasm            # events of world model "cloud"
        highwind.wmasm
      meshes.wmasm             # mesh events
```

The three world programs are `surface` (`wm0.ev`), `underwater`
(`wm2.ev`), and `glacier` (`wm3.ev`). Each folder compiles into one event
file. The programs share the messages: `world/en.fftext` compiles into
`wm/mes`, and its text names are visible in all three programs.

### Entries

An entity file contains entry blocks. The file selects the owner, the entry
name selects the event:

```text
entry init {
    ...
}

entry contact, contact_button {
    ...
}
```

| Event name | Number | Meaning |
| --- | --- | --- |
| `init` | 0 | System: the map loads. Model: the model is created. |
| `exit` | 1 | The map exits. |
| `idle` | 2 | Runs after the outermost event of the entity returns. |
| `contact` | 3 | The player touches a model. |
| `contact_button` | 4 | The player touches a model while holding Confirm. |
| A name from `.event` | 5 to 255 | A requested event. |
| `event5` to `event255` | The number | A requested event without a descriptive name. |

Event names are valid in every file of the world folder:
`.event board = 10` in `definitions.wmasm` names event 10 for all owners.

Mesh events are in `meshes.wmasm`. Their header names the mesh and the
event:

```text
mesh x=24, z=13, event=4 {
    ...
}
```

`x` is 0 to 35 and `z` is 0 to 27. `event` is 0 to 15; triangle special
values 3 to 7 start events 0 to 4.

Rules:

- **The closing brace of an entry is a `return`** if execution can reach
  it.
- **An undefined event is absent.** The game restores the interrupted
  event at once. Write `entry event7 { }` to define an event that only
  returns.
- Several names can share a block: `entry contact, contact_button { }`.
  A block can also name events of other owners:
  `entry event15, cloud.event15 { }` in `system.wmasm`. Stock data shares
  code only in this way.
- An entry is self-contained: labels are visible in their entry only, and
  code cannot continue into another entry. Stock code never does.

## Memory and values

### Memory

| Bank | Size | Lifetime |
| --- | --- | --- |
| `bank1` to `bank5` | 256 bytes each | Saved with the game; shared with field scripts |
| `temp` | 64 bytes | Cleared when the world map loads; shared by all models of the world program |

Declare memory in `definitions.wmasm` or in the catalog; see
[saved memory](COMMON.md#saved-memory).

| Type | Values | Notes |
| --- | --- | --- |
| Flag | 0, 1 | |
| `u8` | 0 to 255 | |
| `i16` | -32768 to 32767 | The address must be even. |

World scripts read 16-bit memory as signed. A catalog `u16` variable such as
`game_moment` reads as `i16` in world scripts; values above 32767 read as
negative.

### Values

All values are signed 32-bit integers. Arithmetic wraps at 32 bits.
Comparisons and `>>` are signed. Booleans are 0 and 1, and any nonzero value
is true. Integer literals are -65535 to 65535.

### System values

System values are built-in names such as `player_model`, `choice`, and
`random_byte`. The [reference](WORLD_REFERENCE.md#system-values) lists
them. Rules:

- Values of the selected model, such as `local_x` or `facing`, read the
  model that is selected when the statement runs.
- `random_byte` gives a new random number each time it is read.
- System values cannot be assigned.

## Expressions

Expressions follow the [shared rules](COMMON.md#expressions). World scripts
have all operators of that table except `%` and `~`.

| Source | Result |
| --- | --- |
| `-a` | Negation |
| `not a` | 1 if `a` is 0, else 0 |
| `a * b`, `a + b`, `a - b` | Arithmetic |
| `a << b`, `a >> b` | Shifts |
| `a < b`, `a > b`, `a <= b`, `a >= b` | Comparison |
| `a == b`, `a != b` | Equality |
| `a & b`, `a \| b` | Bitwise and, or |
| `a and b`, `a or b` | Logical and, or; both sides are evaluated |
| `zone_distance(z)` | Distance from the selected model to zone `z`, in units of 32 |
| `model_distance(m)` | Distance from the selected model to model `m`, in units of 16 |
| `point_distance(p)` | Distance on the ground to point slot `p` (0 to 2), in units of 16 |
| `zone_heading(z)` | Direction toward zone `z`, in steps |

A distance is the X difference plus the Z difference, not a straight line,
and it wraps around the edges of the map.

## Statements and control flow

| Statement | Notes |
| --- | --- |
| `x = expr` | `x` is a declared variable or flag. Assigning a flag stores `expr != 0`. |
| `command(arg=expr, ...)` | See the [reference](WORLD_REFERENCE.md). |
| `if expr { } else if expr { } else { }` | |
| `loop { }`, `break` | The body must wait or request. |
| `while expr { }` | The body must wait or request. |
| `goto @L`, `goto @L unless expr` | Jumps in either direction inside the entry. |
| `request target.event` | See [requests](#requests). |
| `return` | Ends the event. |
| `nop` | Does nothing. |

## Requests

```text
request highwind.board           # model target
request selected.event12         # global event on the selected entity
request (player_model).event10   # target from an expression
request.wait()                   # wait until the target's priority is 0
```

| Target | Effect |
| --- | --- |
| A model name | Requests the event of that model. |
| `selected` | Requests the system event on the selected model. |
| `(expr)` | A model number below 64 requests the event of that model; other values act like `selected`. |

A request ends the turn. `request.wait()` waits until the last requested
target has finished its event; the target can then continue in its `idle`
event. Events 252, 253, and 255 cannot be requested.

## Stock example: the Midgar Zolom countdown

System event `idle` of `surface`:

```text
entry idle {
    if zolom_countdown {
        zolom_countdown = zolom_countdown - 1
        if zolom_countdown == 0 {
            zolom.enable()
        }
    }
}
```

`zolom_countdown` is a saved byte that field scripts also use, so it is
declared in the catalog:

```text
.var zolom_countdown: u8 at bank4[129]
```

While the countdown is not 0, each run of the `idle` event counts it
down; when it reaches 0, the Midgar Zolom can appear.

## Recipes

### Wait a number of frames

```text
model.advance(frames=30)
```

`model.advance` steps the executing entity's scripted motion and waits
until the steps are done. With speed 0, the entity does not move.
`frames=0` waits 256 frames.

### Show a message and wait for a choice

```text
window.layout(x=20, y=140, width=280, height=60)
message.choice(text=ask_rest, first=1, last=2)
message.choice_wait()
if choice == 1 {
    ...
}
```

### Spawn a model and run its event

```text
model.spawn(model=buggy)
request buggy.event10
request.wait()
model.select(model=cloud)
```

`model.spawn` selects the model, so select the executing model again
before the script continues with its own commands.

## Diagnostics

```text
error[L019]: loop without a yielding command
  --> events/system.wmasm:40:5
   |
40 |     loop {
   |     ^^^^ no path through the body waits or requests; the game would hang
```

```text
warning[L019]: wait while another model may be selected
  --> events/models/cloud.wmasm:22:5
   |
20 |     model.spawn(model=buggy)
   |     ----------------------- selects buggy
22 |     message.wait()
   |     ^^^^^^^^^^^^^^ the wait rewinds buggy's code, not cloud's
   = help: select cloud again with `model.select(model=cloud)`
```

```text
error[L012]: system value is not assignable
  --> events/models/cloud.wmasm:12:5
   |
12 |     player_model = 3
   |     ^^^^^^^^^^^^ system values are read-only
```

## Grammar

The grammar extends the [shared syntax](COMMON.md#shared-syntax).

```ebnf
definitions   = header, NL, ( declaration?, comment?, NL )* ;
event_file    = header, NL, ( ( entry | mesh_entry )?, comment?, NL )* ;
header        = ".language", "world", "1" ;

entry         = "entry", entry_name, ( ",", entry_name )*, "{", NL, body, "}" ;
entry_name    = ( name, "." )?, name ;
mesh_entry    = "mesh", "x", "=", integer, ",", "z", "=", integer, ",",
                "event", "=", integer, "{", NL, body, "}" ;
body          = ( ( label, ":" | statement )?, comment?, NL )* ;

declaration   = ".var", name, ":", ( "u8" | "i16" ), "at", location, ( "alias", name )?
              | ".flag", name, "at", ( location | name ), "bit", integer
              | ".const", name, "=", integer
              | ".event", name, "=", integer ;
location      = ( "temp" | "bank1" | "bank2" | "bank3" | "bank4" | "bank5" ), "[", integer, "]" ;

statement     = name, "=", expr
              | command
              | "if", expr, "{" | "}", "else", ( "if", expr )?, "{" | "}"
              | "loop", "{" | "while", expr, "{" | "break"
              | "goto", label, ( "unless", expr )?
              | "request", target, ".", name
              | "return" | "nop" ;
target        = name | "selected" | "(", expr, ")" ;
command       = dotted_name, "(", ( argument, ( ",", argument )* )?, ")" ;
argument      = name, "=", expr ;

expr          = expr, binary_op, expr | unary_op, expr | primary ;
primary       = integer | name | name, "(", expr, ")" | "(", expr, ")" ;
binary_op     = "or" | "and" | "|" | "&" | "==" | "!=" | "<" | ">" | "<=" | ">="
              | "<<" | ">>" | "+" | "-" | "*" ;
unary_op      = "-" | "not" ;
label         = "@", name ;
```

Precedence and associativity are in [COMMON.md](COMMON.md#expressions).
`entry`, `mesh`, `if`, `else`, `loop`, `while`, `break`, `goto`, `unless`,
`request`, `selected`, `return`, `nop`, `and`, `or`, `not`,
and the bank names are reserved words.

## Rebuilding stock files

Decompiling the three stock world programs and compiling them again gives
the same events, and `world/en.fftext` compiles to the same `mes`. The
compiler places the code of the entries in file order: `system.wmasm`, the
model files by model number, then `meshes.wmasm`. The stock files have
another order; the order has no effect in the game. Three stock spots are
written differently but run the same:

- Three `message.choice` statements of system event 14 of `surface`
  prepare their values before the `message.close` that comes first. The
  source writes the two statements in their normal order.
- Before `player.return` in system event 11 of `surface`, two values are
  calculated and never used. The decompiler writes them as a
  `# unused values:` comment.
- The `idle` event of `cloud` in `glacier` reads `facing` before `nop` and
  never uses it; it is a `# unused values:` comment too.

Values that are pushed and never read have no effect: a push reads its
memory or system value only when an instruction uses it.

`test2 compile --language world` writes the members `mes`, `wm0.ev`,
`wm2.ev`, and `wm3.ev` of `wm/world_us.lgp`. Decompile battle AI and world scripts
together (`--language battle-ai --language world`) so that saved memory
that both use goes to the catalog.
