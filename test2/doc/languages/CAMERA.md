# Writing battle camera programs

This manual defines the `camera 1` language for the battle camera banks
`camdat0.bin` to `camdat2.bin` of the original English PC release in
`./ff7`.

Camera programs move the battle camera during actions. Attacks select a
camera by number. The camera presets of the executable, the cameras of
effects, and the default camera of a formation are not part of this
language; actor streams select presets by
[identifier](COMMON.md#executable-identifiers).

Read [COMMON.md](COMMON.md) first.

## Contents

1. [A first camera](#a-first-camera)
2. [How cameras run](#how-cameras-run)
3. [Files, programs, and cameras](#files-programs-and-cameras)
4. [Points](#points)
5. [Operations](#operations)
6. [Stock example: camera 30](#stock-example-camera-30)
7. [Diagnostics](#diagnostics)
8. [Grammar](#grammar)
9. [Rebuilding stock files](#rebuilding-stock-files)

## A first camera

`battle/cameras/bank0.casm`:

```text
.language camera 1

eye close_up {
    move(to=acting(point=0, offset=(0, -800, 1500)), frames=20)
    wait(frames=20)
    hold
}

focus on_actor {
    track(to=acting(point=0, offset=(0, -400, 0)), frames=20)
    hold
}

camera 12 {
    variant(eye=close_up, focus=on_actor)
    variant(eye=close_up, focus=on_actor)
    variant(eye=close_up, focus=on_actor)
}
```

How this runs:

- An action with camera 12 starts. The game picks one of the three
  variants.
- The eye program moves the eye in front of the acting actor over 20
  frames, waits 20 frames, and holds.
- The focus program follows a point on the acting actor while it moves.
- `hold` keeps the lane at its position until the camera changes.

## How cameras run

The camera is at the **eye** and looks at the **focus**; both are points in
battle space. A camera has three **variants**, each with an eye program and
a focus program. When an action selects a camera, all six programs start,
and the game shows one variant, picked from the frame counter, so the
choice looks random. The programs run once per frame, 30 frames per
second.

In each frame, a program runs statements until one of these happens:

| Event | Result |
| --- | --- |
| `wait` that is not done | Ends the frame; `wait` runs again in the next frame. |
| `hold` | Ends the frame and keeps the point where it is. The program stays on `hold`. |
| `set` to an actor point | Moves the point and ends the frame. |
| `stop` | Ends the frame; the next frame continues after it. |
| Other statements | Continue in the same frame. |

`move` and `track` start a movement and continue at once. Write a `wait`
after them to let the movement finish. The fixed camera setting of the
Config menu can replace what the game shows; the programs still run.

Some statements change how later statements of the same program work:
`easing`, `facing_rotation`, `formation.pose`, and the `select`
statements. Their order matters.

## Files, programs, and cameras

```text
battle/cameras/
  bank0.casm      # normal, pre-emptive, and forced front row battles
  bank1.casm      # back attacks
  bank2.casm      # side and pincer attacks
```

A bank file contains programs and cameras:

| Block | Meaning |
| --- | --- |
| `eye name { ... }` | An eye program. |
| `focus name { ... }` | A focus program. |
| `camera N { variant(eye=a, focus=b) ... }` | Camera number `N` with exactly three variants. |
| `camera result { ... }` | The camera that shows the results of an action. |

Rules:

- Several cameras and variants can use the same program.
- Programs keep their file order; the decompiler keeps the stock order.
  Camera blocks can be in any order.
- Camera numbers are consecutive from 0.
- The decompiler names programs after their first use: `eye_42_1` is the
  eye program of camera 42, variant 1.
- A program that does not end with `hold` or `restart` continues into the
  next program in the file; write `fallthrough` as its last statement. This
  includes a program that ends with `stop`.
- Each program starts at a multiple of four bytes. A program that falls
  through into the next one must end at such a boundary; otherwise the
  filler bytes in between run as `stop`, and the compiler warns (`L019`).
- The programs that only `camera result` uses come after all programs of
  the numbered cameras.

## Points

`move`, `track`, and `set` take a point:

| Point | Meaning |
| --- | --- |
| `position(x, y, z)` | A position in battle space |
| `acting(point=P, offset=(x, y, z))` | Model point `P` of the acting actor, plus an offset |
| `selected(point=P, offset=(x, y, z))` | The same for the selected actor |
| `actor(A, point=P, offset=(x, y, z))` | The same for actor slot `A` |
| `result(N, point=P, offset=(x, y, z))` | The same for the actor of the `N`th result of the action |
| `anchor(S)` | Camera anchor `S` (0 or 1) of the selected actor's model |
| `pose` | The formation camera pose that `formation.pose` selected |
| `published` | Where the eye or focus is now |

- Coordinates are battle units: X and Z on the ground, Y vertical and
  negative upward.
- `point=base` means the actor's position instead of a model point.
- Eye offsets grow with the actor's size and turn with its facing while
  `facing_rotation` is on.
- The selected actor is chosen with `select.target_center()`, the center
  of all targets, or `select.actor3(enabled=true)`, the summon slot.

Not every statement takes every point:

| Point | `move` | `track` | `set` |
| --- | --- | --- | --- |
| `position` | yes | | yes |
| `acting`, `selected`, `actor` | yes | yes | yes |
| `result` | yes | | |
| `anchor` | yes | | |
| `pose` | yes | | yes |
| `published` | | | yes |

## Operations

| Operation | Arguments | Programs | Behavior |
| --- | --- | --- | --- |
| `move` | `to` (point), `frames` | both | Moves the point to `to` in `frames` frames. The target is taken when the move starts. |
| `track` | `to` (point), `frames` (-128 to 127) | both | Follows `to` for `frames` frames, so the point keeps up with a moving actor. `frames=0` or less follows until the camera changes. |
| `set` | `to` (point) | both | Puts the point at `to` at once. |
| `orbit` | `around` (`acting` or `selected`), `shift` (-128 to 127), `angle` (-32768 to 32767), `height` (-32768 to 32767) | eye | Puts the eye on a circle around the actor, at `angle` (4096 per turn) and `height` above the focus. The distance comes from the actor's size; each step of `shift` doubles it, and a negative `shift` halves it. |
| `spiral` | `angle_step`, `radius`, `angle`, `radius_step`, `height_step` (each -32768 to 32767), `frames` (1 to 32767) | eye | Circles the eye around the focus for `frames` frames. It starts at `angle` and `radius`, and in each frame adds `angle_step`, `radius_step`, and `height_step`. |
| `easing` | `mode` (`cosine` or `linear`) | both | Selects how later moves run: `cosine` starts and stops smoothly and is the default, `linear` moves at a constant speed. |
| `facing_rotation` | `enabled` | eye | Makes later eye offsets turn with the actor's facing. |
| `formation.pose` | `pose` (0 to 3) | both | Selects the formation camera pose for the point `pose`. |
| `select.target_center` | | both | Makes the center of all targets the selected actor. |
| `select.actor3` | `enabled` | both | With `true`, makes the summon slot the selected actor. |
| `wait` | `frames` (-128 to 127, optional) | both | Waits `frames` frames. Without `frames`, waits for the counter of the last `wait.set`. |
| `wait.set` | `frames` (-128 to 127) | both | Sets the wait counter for a later `wait()`. |
| `hold` | | both | Keeps the point where it is until the camera changes. |
| `stop` | | both | Ends the frame. |
| `restart` | | both | Starts the program again, once the wait counter is 0. |
| `sound.play` | `sound` (0 to 65535) | eye | Plays a sound. |
| `screen.flash` | | eye | Flashes the screen and plays a flash sound. |
| `visual.state` | `index` (-128 to 127), `value` (-128 to 127) | eye | Sets visual control `index` that effects read, like the actor operation. |

Frame counts:

| Form | Frames |
| --- | --- |
| `move` to `acting`, `selected`, `actor`, or `result` | 1 to 255 |
| `move` to `position`, `pose`, or `anchor` | 1 to 127 |
| `track` | -128 to 127 |
| `spiral` | 1 to 32767 |

A negative `wait.set` value waits so long that it lasts until the camera
changes. Stock camera 141 uses one.

## Stock example: camera 30

The focus program of camera 30, variant 0, in bank 0:

```text
focus focus_30_0 {
    track(to=acting(point=0, offset=(0, 0, 0)), frames=7)
    wait(frames=7)
    wait(frames=34)
    move(to=selected(point=0, offset=(0, 0, 0)), frames=12)
    wait(frames=12)
    hold
}
```

The focus follows model point 0 of the acting actor for 7 frames, stays
there for 34 more frames, then moves to the selected actor in 12 frames and
holds. Each movement has a matching wait, because `track` and `move` do not
wait themselves.

## Diagnostics

```text
error[L004]: operation not available in a focus program
  --> battle/cameras/bank0.casm:40:5
   |
40 |     orbit(around=acting, shift=2, angle=0, height=200)
   |     ^^^^^ orbit is an eye operation
```

```text
error[L021]: duration not representable
  --> battle/cameras/bank0.casm:12:46
   |
12 |     move(to=position(0, -1000, 3000), frames=300)
   |                                       ^^^^^^^^^^ a move to a position takes 1 to 127 frames
```

## Grammar

```ebnf
file          = header, NL, ( ( program | camera )?, comment?, NL )* ;
header        = ".language", "camera", "1" ;
program       = ( "eye" | "focus" ), name, "{", NL, body, "}" ;
body          = ( statement?, comment?, NL )* ;
statement     = command | "hold" | "stop" | "restart" | "fallthrough" ;
camera        = "camera", ( integer | "result" ), "{", NL,
                ( "variant", "(", "eye", "=", name, ",", "focus", "=", name, ")", NL ){3},
                "}" ;
command       = dotted_name, "(", ( argument, ( ",", argument )* )?, ")" ;
argument      = name, "=", value ;
value         = integer | name | point | tuple ;
point         = name, ( "(", ( value | name, "=", value ),
                ( ",", ( value | name, "=", value ) )*, ")" )? ;
```

## Rebuilding stock files

Decompiling the three stock banks and compiling them again gives banks in
which every camera runs the same statements. The banks are shorter: they
contain bytes after a `hold` that no camera reaches (172, 120, and 68
bytes). The decompiler leaves these bytes out. Bank 1 uses a byte there
that the game has no operation for.

A `fallthrough` can continue into a program of the other kind. The eye
program then runs the focus statements as eye statements, and statements
that only focus programs have act as `stop`. Stock: the eye program of
camera 22, variant 1, in banks 1 and 2 pauses this way for ten frames. The
compiler warns when a fallthrough runs statements differently (`L004`).
