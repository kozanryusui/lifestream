# Writing menu tutorials

This manual defines the `tutorial 1` language for the menu tutorials of
the original English PC release in `./ff7`.

A tutorial drives the ordinary party menu: it presses buttons, pauses,
and shows captions. The normal menu screens react to the pressed buttons,
so a tutorial can change equipment, materia, and items like a player.
Field scripts start a tutorial with `tutorial.start`; see the
[field reference](FIELD_REFERENCE.md).

Read [COMMON.md](COMMON.md) first.

## A first tutorial

`tutorials/mds7pb.tasm`:

```text
.language tutorial 1

entry materia_intro[1] {
    position(x=10, y=10)
    caption(text=intro_1)
    wait(updates=30)
    button(value=down)
    button(value=confirm)
    end
}
```

How this runs:

- The field script runs `tutorial.start` with entry 1. The field waits
  until the menu closes.
- `position` places the next captions. `caption` shows a text from the
  tutorial's text file. The next instruction runs when the player has
  closed the caption, at the earliest 82 updates later.
- `wait(updates=30)` runs the next instruction 31 updates later.
- `button(value=down)` sends one Down press to the menu. The menu moves its
  cursor as if the player pressed the button. The next press follows 21
  updates later.
- `end` stops the tutorial's button presses. It does not close the menu; the tutorial
  must press the buttons that close it.

## How tutorials run

The tutorial and the menu run at 60 updates per second while the field is
suspended. The tutorial keeps a delay counter:

- In an update where the delay is not 0, the tutorial decreases it by 1 and
  runs nothing.
- In an update where the delay is 0, the tutorial runs one instruction. The
  instruction sets the delay to the value in the
  [instruction table](#instructions).
- So an instruction with delay `d` is followed by the next instruction
  `d + 1` updates later. The delay is 20 when the tutorial starts.

Other rules:

- Button presses are menu controls, not keys. The menu handles them in the
  update in which they arrive.
- A caption waits until the player closes it; the tutorial's own button
  presses do not close it.
- A tutorial has no branches, requests, or variables. It cannot react to
  the menu state. The field script must prepare the party, inventory, and
  materia that the tutorial expects, and restore them afterward.

## Files and entries

| File | Game file | Used by |
| --- | --- | --- |
| `tutorials/mds7_w.tasm` | `field/mds7_w.tut` | Field `mds7_w2`; the entry is the `tutorial.start` number |
| `tutorials/mds7pb.tasm` | `field/mds7pb.tut` | Field `mds7pb_1`; the game always plays entry 1 |
| `tutorials/junpb.tasm` | `field/junpb.tut` | Field `junpb_2`; the entry is the `tutorial.start` number |

Captions are in `tutorials/en.fftext`, domain `tutorial`.

A tutorial file contains up to nine entry blocks. Entries are numbered from
1, as `tutorial.start` numbers them. `tutorial1` to `tutorial9` are the
generated names; `name[N]` gives entry `N` a descriptive name. Each entry
must end with `end`.

## Instructions

| Instruction | Arguments | Delay | Behavior |
| --- | --- | --- | --- |
| `wait` | `updates` (0 to 65535) | `updates` | Does nothing for `updates` updates. |
| `button` | `value` | 20 | Presses a menu button once. |
| `caption` | `text` | 80, then until closed | Shows a caption and waits until the player closes it. |
| `position` | `x`, `y` (menu pixels, each 0 to 65535) | 60 | Sets where the next captions appear. |
| `end` | | | Stops pressing buttons. It does not close the menu. |
| `nop` | | 0 | Does nothing. |

`button` values: `up`, `down`, `left`, `right`, `menu`, `cancel`,
`switch`, `confirm`, `page_next`, `page_previous`, `target`, and `camera`.

- A caption text uses the `tutorial` text domain: characters only, one
  line, no tokens, at most 255 bytes.

## Grammar

```ebnf
file          = header, NL, ( entry?, comment?, NL )* ;
header        = ".language", "tutorial", "1" ;
entry         = "entry", name, ( "[", integer, "]" )?, "{", NL,
                ( ( command | "end" | "nop" )?, comment?, NL )*, "}" ;
command       = dotted_name, "(", ( argument, ( ",", argument )* )?, ")" ;
argument      = name, "=", ( integer | name ) ;
```

## Rebuilding stock files

Decompiling the three stock tutorial files and compiling them again gives
the same files, with one difference: entry 1 of `mds7pb.tut` starts inside
the table at the start of the file, so it begins with 16 `nop`. The
compiler places those `nop` after the table; the entry runs the same.
