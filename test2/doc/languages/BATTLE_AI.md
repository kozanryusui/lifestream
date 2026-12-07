# Writing battle AI scripts

This manual defines the `battle_ai 1` language for enemy, formation, and
party AI of the original English PC release in `./ff7`.

Battle AI scripts choose actions and targets, react to hits and deaths,
change battle state, and show battle text. Action presentation (motions,
effects, camera) belongs to the [actor streams](ACTOR.md). AI cannot add
new commands or effects.

Read [COMMON.md](COMMON.md) first for files, names, saved memory, and the
shared syntax. Use the [command reference](BATTLE_AI_REFERENCE.md) to look
up memory names, functions, and commands.

## Contents

1. [A first script](#a-first-script)
2. [How battle AI runs](#how-battle-ai-runs)
3. [Files and entries](#files-and-entries)
4. [Values](#values)
5. [Memory](#memory)
6. [Expressions](#expressions)
7. [Statements and control flow](#statements-and-control-flow)
8. [Stock example: a party reaction script](#stock-example-a-party-reaction-script)
9. [Recipes](#recipes)
10. [Diagnostics](#diagnostics)
11. [Grammar](#grammar)
12. [Rebuilding stock files](#rebuilding-stock-files)

## A first script

`battle/enemies/guard_hound/ai.aiasm`:

```text
.language battle_ai 1

entry turn {
    if random() % 3 == 0 {
        targets = pick_one(opponents)
        action.queue(attack=tentacle)
    } else {
        targets = lowest(opponents.hp)
        action.queue(attack=bite)
    }
}
```

How this runs:

- When the enemy's turn comes, the game runs `turn` from the start to its
  end. No time passes while it runs.
- `random() % 3 == 0` is true about one time in three; then the enemy
  targets a random opponent.
  Otherwise it targets the opponents with the lowest HP.
- `targets` is the battle's target mask. `action.queue` queues the attack
  for the actor `self` against `targets`. Without `command`, it uses the
  enemy attack command.
- The closing brace of the entry ends the script.

## How battle AI runs

### Invocations

The game runs an AI entry as one **invocation**. It runs from the start of
the entry to its end without pausing. There is no wait, and the instruction
count has no effect on timing. Each invocation starts with an empty stack;
values do not survive the end of the entry. Memory survives.

Before an actor's invocation, the game writes the context masks: `self`,
`targets`, `allies`, `opponents`, and others. A script can change them.
Formation scripts run without this refresh; their masks keep the values of
the preceding script.

An action queued with `action.queue` runs later, through the battle queue.
The script does not wait for it.

### When entries run

| Entry | Kind | Runs |
| --- | --- | --- |
| `setup` | 0 | Once at battle start for each present actor; formation: at setup |
| `turn` | 1 | When the actor's turn comes and the game selects an AI action |
| `reaction` | 2 | On each target of a successful action from another actor, after the result |
| `death` | 3 | When the actor dies, including by HP loss from a status timer |
| `reaction_flag_clear` | 4 | On each target of an action that hit, when action flag `0x04` is clear |
| `reaction_flag_set` | 5 | The same, when action flag `0x04` is set |
| `battle_end` | 6 | On every actor when the battle ends |
| `before_action` | 7 | On all ten actors before a new action entry clears its damage context |
| `kind8` to `kind15` | 8 to 15 | When the queue reaches an `action.queue_entry` for the kind. Stock enemies use kind 15. |
| Another name with a kind: `counter[15]` | The number, 0 to 15 | The entry of that kind. `action.queue_entry(entry=counter)` names it. |

Formation scripts run at the boundaries where the game dispatches queued
formation kinds 0 to 7, in ascending kind order. Party scripts select
their group through the party alias table; see `party.alias`.

## Files and entries

| Owner | File |
| --- | --- |
| Enemy definition | `battle/enemies/<enemy>/ai.aiasm` |
| Formation | `battle/formations/formation<N>/ai.aiasm` |
| Party character | `battle/party-ai/<character>.aiasm` |

Each owner has an optional `definitions.aiasm` next to its scripts and a
text file `en.fftext` for `text.show`. Battle AI text uses the
`battle` domain; see [TEXT.md](TEXT.md). The party characters share one
`definitions.aiasm` and one `en.fftext`.

- The party files are named `cloud`, `barret`, `tifa`, `aerith`,
  `red_xiii`, `yuffie`, `cait_sith`, `vincent`, `cid`, `young_cloud`,
  `sephiroth`, and `chocobo`, in the order of the party AI groups.
- `battle/collections/collection<N>.toml` lists the enemy folders of scene
  collection `N` in slot order: `enemies = ["gi_spector", "soul_fire",
  "gi_nattak"]`. Formations `4N` to `4N+3` belong to collection `N`. An
  enemy folder without `ai.aiasm` is an enemy without AI.
- Open item: the formation membership follows from the formation number.
  The collection file is to list its formations explicitly, so that
  formations can move between collections.
- Enemy definitions that several collections contain with the same enemy
  ID and the same source share a folder.

An AI file contains entry blocks. The entry name selects the kind:

```text
entry setup {
    phase = 0
}

entry turn, kind15 {
    ...
}
```

Rules:

- **The closing brace of an entry is `end`**, unless the entry ends with
  `fallthrough`; then execution continues with the next entry of the file.
- **An undefined entry is absent.** The game runs nothing for that kind.
  `entry kind8 { }` defines an entry that only ends.
- Several kinds can share a block. Each kind gets its own copy of the
  code.
- Labels are visible in their entry only.

## Values

Every value has a **width** and a **class**.

| Width | Values |
| --- | --- |
| `bit` | 0, 1 |
| `u8` | 0 to 255 |
| `u16` | 0 to 65535 |
| `u24` | 0 to 16777215 |

Memory is declared as `bit`, `u8`, `u16`, or `u32`. A `u32` field, such as
`hp` or `gil`, is read and written as `u24`: values above 16777215 lose
their highest bits.

| Class | Meaning |
| --- | --- |
| Scalar | One value. In lane-wise operations it applies to every actor. |
| Actor vector | One value per actor, plus the mask of the actors it covers. Status fields such as `opponents.hp` are vectors. |

An **actor mask** is a `u16` scalar with one bit per actor 0 to 9. Actors
0 to 2 are party slots; actor 3 is the formation; actors 4 to 9 are enemy
slots.

Rules:

- **Results wrap to the larger operand width.** Two `u8` operands give a
  `u8` result: `200 + 100` is 44. Use a `u16` variable or field for a wider
  result. The compiler warns (`L021`) when arithmetic on constants
  overflows.
- **Literals take the smallest width that holds them.** `3` is `u8`, `300`
  is `u16`, `70000` is `u24`. The compiler does not accept wider literals,
  so the widths of stock code are recreated exactly.
- **Comparisons are unsigned.** A comparison of two scalars gives a `bit`.
  A comparison with a vector gives an actor mask; see
  [comparisons with vectors](#comparisons-with-vectors).
- **`bit` values compare with `true` and `false`.** `self.stop == false` is
  the same comparison as `self.stop == 0`, and `self.stop = true` stores 1.
- **A plain vector used as a single value gives its first covered actor's
  value**, or 0 when it covers no actor. This applies to `if`, `while`,
  `switch`, and assignments.

### Comparisons with vectors

A comparison whose operand is a vector, such as `opponents.imprisoned`,
**does not give true or false**. It compares every covered actor and gives
the actor mask of the actors for which the comparison holds. What that mask
means depends on where it is used:

| Use | Example | Meaning |
| --- | --- | --- |
| Assignment | `targets = opponents.imprisoned == false` | `targets` becomes the mask of the opponents that are not imprisoned |
| Condition | `if opponents.imprisoned == false {` | True when **at least one** opponent is not imprisoned (the mask is not empty) |
| `and`, `or`, `not` | `if self.death == false and count(allies) > 1 {` | Each operand is true when at least one covered actor is nonzero |
| Function argument | `pick_one(opponents.imprisoned == false)` | Works on the mask |
| Count | `count(opponents.hp > 0) >= 2` | At least two opponents have HP above 0 |

A **plain vector without a comparison** is different: as a single value it
reads only the first covered actor. `if opponents.hp {` is true when the
*first* opponent has HP above 0, not when any opponent has. Compare
explicitly (`if opponents.hp > 0 {`) when the question is about any actor. The
exception is an operand of `and`, `or`, or `not`: there a plain vector is
true when any covered actor is nonzero, so `not targets.death` is true only
when no target is dead.

**Two vectors combine lane by lane.** Arithmetic and comparisons work on
one lane per actor. A scalar has the same value in every lane. When both
operands are vectors, the operation covers only the actors that both masks
cover, and each actor is compared with its own value. So
`self.ordinal == active.ordinal` compares the executing actor's ordinal
with itself and always gives `self`. To compare every actor with one
actor's value, turn that value into a scalar with `first()`:

| Expression | Compares | Result |
| --- | --- | --- |
| `self.ordinal == active.ordinal` | `self` with `self` | `self` |
| `first(self.ordinal) == active.ordinal` | Every active actor with the ordinal of `self` | The active actors whose ordinal equals that of `self` |

When the mask covers one actor, such as `self` or a variable that holds one
actor (`local_8w = actor(2)`), "at least one" and "the first" are the same
actor, so `if local_8w.actor_scratch_mask != empty_mask {` reads as a plain test of
that actor.

A stock sequence from the Left Arm, read with these rules:

```text
if opponents.imprisoned == false {           # any opponent is not imprisoned
    targets = opponents.imprisoned == false  # targets = those opponents
    targets = pick_one(targets)              # one of them, at random
    self.actor_scratch_mask = targets         # remember that actor
```

- Division and modulo by zero have no defined result. A constant zero
  divisor is an error; a computed zero divisor is a warning (`L020`).

## Memory

### Memory areas

| Area | Owner | Lifetime |
| --- | --- | --- |
| `local[0..127]` | Each actor | Cleared at enemy setup; kept between invocations |
| `battle[0..1023]` | The battle | Cleared when the battle starts; the game also writes it |
| `status[0..103]` | Each actor's battle state | The battle |
| `bank1` to `bank5` | Saved data | Saved with the game; reached through `saved.read` and `saved.write` only |

Addresses are byte offsets. A `local` variable is per actor: the same name
reads the executing actor's copy.

### Names

Built-in names cover the known battle and status fields. The
[reference](BATTLE_AI_REFERENCE.md#memory) lists them:

- Battle fields: `self`, `targets`, `allies`, `opponents`, `targetable`,
  `active`, `attack_id`, `attack_elements`, `action_flags`, `battle_id`,
  `gil`, and others.
- Status fields: `hp`, `max_hp`, `mp`, `max_mp`, `level`, `status`,
  `enemy_id`, and others. Status fields are always read through a mask:
  `self.hp`, `opponents.hp`, `all.hp`.
- Status flags: `poison`, `silence`, `berserk`, and the other bits of the
  status word: `self.poison`.
- Action flags: `target_enabled`, `ai_turns`, `untouchable`, and the other
  bits of `flags`: `self.untouchable = 1`.

Declare other memory in `definitions.aiasm`:

| Declaration | Meaning |
| --- | --- |
| `.var phase: u8 at local[8]` | Per-actor memory |
| `.var gift_given: u8 at bank1[84]` | A saved byte for `saved.read` and `saved.write`; see [saved memory](COMMON.md#saved-memory) |
| `.flag enraged at local[9] bit 0` | Per-actor flag |
| `.var round: u16 at battle[0x18]` | Battle memory |
| `.status charge: u32 at status[0x38]` | A status field, read as `self.charge` |
| `.status grabbed: bit at status[0x34] bit 0` | A status bit |
| `.const limit = 100` | A value |

The decompiler writes generated names, such as `local_8` or `status_16`,
for memory without a name.

### Assignments

`x = expr` stores a value. The width of `x` selects the store width.

- A `bit` stores `expr != 0`. A `u8` keeps the low byte; a `u16` the low
  two bytes.
- A vector value stores its first covered actor's value.
- `mask.field = expr` stores a status field for every actor in `mask`.
  `mask` must be a declared or built-in `u16` memory name, because the game
  reads the mask from memory when it stores: `self.grabbed = 1`,
  `holder.grabbed = 0`.

## Expressions

Expressions follow the [shared rules](COMMON.md#expressions). Battle AI has
all operators of that table except `<<` and `>>`.

| Source | Result |
| --- | --- |
| `a + b`, `a - b`, `a * b`, `a / b`, `a % b` | Lane-wise, wraps to the larger width |
| `a & b`, `a \| b`, `~a` | Lane-wise |
| `a == b` to `a < b` | `bit` for scalars; with a vector, the mask of the actors for which it holds |
| `a and b`, `a or b`, `not a` | `bit` |
| `mask.field` | The field of the actors in `mask` |
| `all.field` | The field of all ten actors |

Functions:

| Function | Result |
| --- | --- |
| `random()` | A random number from 0 to 65535 |
| `pick_one(mask)` | A mask with one random actor of `mask`; 0 for an empty mask |
| `count(mask)` | The number of actors in `mask` |
| `first(vector)` | The value of the first actor of the vector |
| `highest(vector)`, `lowest(vector)` | The mask of the actors tied for the highest or lowest value |
| `mp_cost(attack)` | The MP cost of an attack |
| `actor(index)` | The mask of actor slot `index` (0 to 31) |

`random() % N` is not exactly even: small results are a little more likely.

## Statements and control flow

| Statement | Notes |
| --- | --- |
| `x = expr` | See [assignments](#assignments). |
| `mask.field = expr` | Stores the field of every actor in `mask`. |
| `if expr { } else if expr { } else { }` | |
| `switch expr { case N { } ... default { } }` | Compares the value with each case in order. |
| `loop { }`, `break`, `goto @L` | The loop must end; there is no wait. |
| `while expr { }` | Tests before each pass. The loop must end. |
| Commands | See the [reference](BATTLE_AI_REFERENCE.md#commands). |
| `end` | Ends the invocation. |

A `switch` can have statements before its first `case`; they run once
after the value is computed. A case without `default` that matches nothing
continues after the switch.

`fallthrough` as the last statement of a `case` or `default` body
continues with the body of the next block without testing it. In the last
body it has no effect; stock files use it there so that they rebuild
exactly.

## Stock example: a party reaction script

Party AI group 0, entry `reaction_flag_clear`, shortened:

```text
entry reaction_flag_clear {
    local_0 = 255
    switch self.covered_ordinal {
        case 19 {
            local_0 = 80
        }
        case 18 {
            local_0 = 81
        }
        case 21 {
            local_0 = 82
        }
        case 17 {
            local_0 = 83
            fallthrough
        }
    }
    if local_0 != 255 {
        saved.read(index=local_0)
        battle_3 = transfer_byte
        transfer_byte = transfer_byte + 3
        if transfer_byte > 200 {
            transfer_byte = 200
        }
        saved.write(index=local_0)
        ...
    }
}
```

What the example shows:

- `self.covered_ordinal` is the ordinal of the party member that this
  character covered: 17 to 21 are Barret, Tifa, Aerith, Red XIII, and
  Yuffie.
- Each covered character picks a saved byte, `bank1[80]` to `bank1[83]`.
  `saved.read` copies it into `transfer_byte`, the script adds 3 up to 200,
  and `saved.write` copies it back.
- The byte number is computed, so the decompiler cannot name the saved
  byte.

## Recipes

### Use a random target and remember it

```text
targets = pick_one(opponents)
last_target = targets
action.queue(attack=claw)
```

### Find the other parts of a multi-part enemy

`ordinal` is the number of earlier formation slots that hold an enemy with
the same enemy ID: "the n-th enemy of my ID". The game computes it at battle
start; the formation does not store it. It is not a group number. The parts
of a multi-part enemy have different enemy IDs, so in a formation with one
set each part is the first of its ID and has ordinal 0. Collection 189 has
a formation with two sets of Guard System (243), Quick Machine Gun (244),
and Rocket Launcher (245):

| Set | Guard System | Quick Machine Gun | Rocket Launcher |
| --- | --- | --- | --- |
| First | ordinal 0 | ordinal 0 | ordinal 0 |
| Second | ordinal 1 | ordinal 1 | ordinal 1 |

Parts with the same ordinal belong to the same set, as long as the
formation lists the parts set by set. A part finds the partners of its own
set by its ordinal and then picks a part by enemy ID:

```text
local_0w = first(self.ordinal) == active.ordinal  # actors with my ordinal
local_0w = local_0w.enemy_id == 243               # among them: the Guard System
```

- `first(self.ordinal)` reads this actor's ordinal into a scalar; see
  [comparisons with vectors](#comparisons-with-vectors) for why the scalar
  is necessary.
- Comparing it with the vector `active.ordinal` gives the mask of every
  active actor with the same ordinal: this part, its partners, and any other
  enemy of the formation with the same count.
- `local_0w.enemy_id == 243` keeps the actors of that mask with the wanted
  enemy ID.

The ordinal step matters only in a formation with more than one set. In a
formation where each enemy ID occurs once, every enemy has ordinal 0, and
`active.enemy_id == 243` gives the same result. Stock scripts use the idiom
in both cases: Carry Armor, Hojo, and Helletic Hojo occur once in every
formation and use it anyway. Party members have ordinal 16 plus the
character, so they never match an enemy ordinal. The idiom appears 42 times
in stock AI.

### Change a status field for several actors

```text
.var marked: u16 at local[0]

marked = opponents & (all.hp < 500)
marked.grabbed = 1
```

## Diagnostics

```text
error[L021]: literal does not fit the target
  --> battle/enemies/guard_hound/ai.aiasm:7:20
   |
 7 |     phase = 300
   |             ^^^ phase is u8; the stored value would be 44
```

```text
error[L004]: store mask must be a memory name
  --> battle/enemies/carry_armor/ai.aiasm:12:5
   |
12 |     (opponents & allies).grabbed = 1
   |     ^^^^^^^^^^^^^^^^^^^^ the game reads the store mask from memory; assign it to a variable first
```

```text
warning[L020]: divisor can be zero
  --> battle/enemies/guard_hound/ai.aiasm:9:20
   |
 9 |     share = total / count(opponents)
   |                     ^^^^^^^^^^^^^^^^ a division by zero has no defined result
```

## Grammar

```ebnf
file          = header, NL, ( entry?, comment?, NL )* ;
definitions   = header, NL, ( declaration?, comment?, NL )* ;
header        = ".language", "battle_ai", "1" ;

entry         = "entry", entry_name, ( ",", entry_name )*, "{", NL, body, "}" ;
entry_name    = name, ( "[", integer, "]" )? ;
body          = ( ( label, ":" | statement )?, comment?, NL )* ;

declaration   = ".var", name, ":", width, "at", location, ( "alias", name )?
              | ".flag", name, "at", ( location | name ), "bit", integer
              | ".status", name, ":", width, "at", "status", "[", integer, "]",
                ( "bit", integer )?
              | ".const", name, "=", integer ;
location      = ( "local" | "battle" | bank ), "[", integer, "]" ;
bank          = "bank1" | "bank2" | "bank3" | "bank4" | "bank5" ;
width         = "bit" | "u8" | "u16" | "u32" ;

statement     = target, "=", expr
              | command
              | "if", expr, "{" | "}", "else", ( "if", expr )?, "{" | "}"
              | "switch", expr, "{" | "case", integer, "{" | "default", "{"
              | "loop", "{" | "while", expr, "{" | "break" | "goto", label, ( "unless", expr )?
              | "end" | "fallthrough" ;
target        = name | name, ".", name ;
command       = dotted_name, "(", ( argument, ( ",", argument )* )?, ")" ;
argument      = name, "=", expr ;

expr          = expr, binary_op, expr | unary_op, expr | primary ;
primary       = integer | "true" | "false" | name | primary, ".", name
              | name, "(", ( expr, ( ",", expr )* )?, ")" | "(", expr, ")" ;
binary_op     = "or" | "and" | "|" | "&" | "==" | "!=" | "<" | ">" | "<=" | ">="
              | "+" | "-" | "*" | "/" | "%" ;
unary_op      = "not" | "~" ;
label         = "@", name ;
```

`entry`, `if`, `else`, `switch`, `case`, `default`, `loop`, `while`, `break`,
`goto`, `unless`, `end`, `fallthrough`, `and`, `or`, `not`, `all`, `true`,
`false`, and the area names are reserved words.

## Rebuilding stock files

- The compiler emits the statements of the source and nothing else. It adds
  no random draws, no temporary values, and no reordering. The block
  layouts are in [LOWERING.md](LOWERING.md#battle-ai-encodings).
- Decompiling the stock party, formation, and enemy AI and compiling it
  again gives the same bytes for all 513 AI arenas: the party arena of
  `kernel.bin` and the formation and enemy arena of each of the 256 scene
  collections. No arena needs a normalization.
- `test2 compile --language battle-ai` writes each arena to `battle/ai/`:
  `party.bin`, `collection<N>.formation.bin`, and
  `collection<N>.enemy.bin`. Packing them into `kernel.bin` and `scene.bin`
  follows with the scene asset family.
