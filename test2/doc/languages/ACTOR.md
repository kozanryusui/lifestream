# Writing battle actor streams

This manual defines the `actor 1` language for the action streams and
render streams of battle models in the original English PC release in
`./ff7`.

Actor streams present battle actions: they play motions, move and turn
actors, start the action effect and the result display, play sounds, and
mark the actor ready. Render streams scroll the textures of a model. AI
chooses the action; actor streams only present it. Playing an attack motion
does not apply damage.

Read [COMMON.md](COMMON.md) first. Use the
[operation reference](ACTOR_REFERENCE.md) to look up operations.

## Contents

1. [A first stream](#a-first-stream)
2. [How actor streams run](#how-actor-streams-run)
3. [Files and streams](#files-and-streams)
4. [Units](#units)
5. [Loops and conditions](#loops-and-conditions)
6. [Stock example: Palmer's stream 4](#stock-example-palmers-stream-4)
7. [Render streams](#render-streams)
8. [Diagnostics](#diagnostics)
9. [Grammar](#grammar)
10. [Rebuilding stock files](#rebuilding-stock-files)

## A first stream

`models/battle/guard_hound/actor.basm`:

```text
.language actor 1

entry stream2 {
    effect.load()
    move.to_target(distance=600, frames=8)
    motion(clip=bite)
    effect.start()
    results.show(delay=4, interval=1)
    motion(clip=return)
    move.home(delay=0, frames=8)
    effect.wait()
    finish
}
```

How this runs:

- An enemy action selects stream 2. The stream starts when the action is
  presented.
- `effect.load` starts loading the action effect. `move.to_target` starts a
  movement over 8 frames and continues at once.
- `motion(clip=bite)` plays the clip and ends the turn. The next statement
  runs in a later frame.
- `effect.start` starts the effect; it waits while the effect loads.
- `results.show` shows the hurt reaction and damage numbers on the target
  4 frames later.
- `finish` marks the actor ready and returns to the idle stream.

## How actor streams run

### Frames and turns

Battle presentation runs at 30 frames per second. In each frame, every
actor takes a **turn**: it runs statements until one of these happens:

| Event | Result |
| --- | --- |
| A motion statement (`motion`, `motion.preset`, `motion.loop_staggered`, `motion.pause_camera`) | Plays the clip and ends the turn. |
| A wait that is not done (`wait`, `effect.wait`, `effect.start` while the effect loads) | Ends the turn. The statement runs again in the next turn. |
| `finish` | Marks the actor ready and switches to the idle stream. |
| `hold` | Marks the actor ready and keeps the current pose. |
| `model.replace` | Replaces the model and ends the turn. |

All other statements continue in the same turn. Movements, turns, sounds,
and visuals start work that runs over the next frames, and the stream
continues at once. So timing comes from motions and waits, not from the
number of statements.

### Ready state

The battle waits until the acting actor is ready before the next action
starts. `finish`, `hold`, `effect.wait`, and `model.spin_out` mark the
actor ready. A stream that never reaches one of them keeps the battle
waiting.

### Effects

An action effect is loaded, started, and waited for:

| Statement | Meaning |
| --- | --- |
| `effect.load()` | Starts loading the effect of the current action. |
| `while effect.loading { }` | Plays its body again until the effect has loaded. |
| `effect.start()` | Starts the effect; waits while it loads. |
| `effect.start_after(delay=N)` | Starts the effect `N` frames later and continues at once. |
| `effect.wait()` | Waits until the effect has ended, then marks the actor ready. |

## Files and streams

```text
models/battle/guard_hound/
  model.toml          # skeleton, parts, clips, attachment points
  actor.basm          # action and render streams
```

The folder name is the name of the model; the decompiler uses the enemy
name, the party member name, or the file name of an effect model.
`model.toml` holds the model's identity (`kind`, `id`) and, for enemy and
party models, the `[battle]` settings: approach distance, disappearance,
attachment points, pointer and status heights, shadow, and camera anchors.
[Battle model](../formats/battle/model.md) documents every key. The
attachment points are the targets of `point=N` in actor streams and camera
programs.

An actor file contains action stream blocks (`entry`) and render stream
blocks (`render`, see [render streams](#render-streams)):

```text
entry idle {
    ...
}

entry stream2, stream3 {
    ...
}

render scroll[0] {
    ...
}
```

| Model kind | Streams | Names |
| --- | --- | --- |
| Enemy | 32 | `idle` (stream 0), `stream1` to `stream31` |
| Party character | 74 | `idle`, `stream1` to `stream73` |
| Summon or other model | 8 | `idle`, `stream1` to `stream7` |
| Unused enemy models `obab` to `ofab` | 24 | `idle`, `stream1` to `stream23` |

Enemy actions in `enemy.toml` name the stream they play. A descriptive name
replaces the generated one: `entry bite_attack[2] { }` names stream 2.

Rules:

- **A stream without a block plays clip 0.** It plays clip 0 a few times
  and has no end, so an action should not select it.
- `.null` and `.empty` list streams that the stock files mark as missing in
  two other ways: `.null stream64, stream65`. They are only needed to
  rebuild stock files.
- `.zero <position> names` places streams without a block in the run of
  zero bytes after the last block, at a byte position that is a multiple
  of 4: `.zero 0 stream69, render0`. Several names can share a position.
  `.zeros <length>` makes the run longer than the last position needs.
  Streams that no declaration names get 4 zero bytes each after the run.
  The positions matter, because the game has no stream length and reads
  past the end of a stream into the bytes after it.
- `.bytes` lists stream bytes that no stream reaches, which the compiler
  writes before the first block: `.bytes 0xA9 0xC9 0x00`. Model `hbab` has
  228 such bytes and no stream.
- `end` in an entry block writes byte `0xFF`, which acts as `finish`. Nine
  stock models use it. In a render block, `end` ends the render stream.
- Several names can share a block.
- **Blocks keep their file order.** The compiler writes them in the order
  of the file, and the decompiler keeps the stock order.
- **A block ends at its last statement.** If that statement does not end
  the stream (`finish`, `hold`, `restart`, a `loop`, or
  `motion.loop_staggered`), the stream continues with the next block in
  the file. Write `fallthrough` as the last statement to state this.
- A stream can be at most 256 bytes long, including the blocks it falls
  into (`L010`).

## Units

| Quantity | Unit |
| --- | --- |
| Position | Battle units; X and Z on the ground, Y vertical and negative upward |
| Facing | 4096 steps per turn (`steps=`) |
| Time | Frames, 30 per second (`frames=`, `delay=`); `action_name.show` counts 15 per second |
| Color | `rgb5(r, g, b)` for `palette.color`; `rgb_packed(a, b, c)` for `trail` |
| Clip | A clip name from `model.toml` |

## Loops and conditions

| Statement | Behavior |
| --- | --- |
| `loop { ... }` | Plays the body again and again. |
| `while effect.loading { ... }` | Plays the body again until the action effect has loaded, then continues. |
| `motion.loop_staggered(clip=X)` | Plays `X` in a loop. The first pass starts a few frames in. |
| `restart` | Starts the idle stream from its start, once the counter of the last `wait.set` is 0. |
| `unless small { ... }` | Skips the block while the actor has the Mini status. |
| `party_only { ... }` | Skips the block for enemies. |
| `wait(frames=N)` | Waits `N` frames. |

Rules for loops:

- A stream can contain one loop (`loop`, `while effect.loading`, or
  `motion.loop_staggered`).
- A loop body must contain a motion or a wait. Otherwise it runs again in
  the same turn and never ends it.
- The game finds the start of a loop by searching the stream from its start
  for the loop marker, byte `0xC9`. An argument with the value 201 (`0xC9`)
  before the loop is found first, and the loop would start at the wrong
  place. The compiler reports this (`L014`); change the value or move the
  statement after the loop.
- A loop in a block that another stream falls into also belongs to that
  stream, so the same rules apply there.

Most stock idle streams are:

```text
entry idle {
    motion.loop_staggered(clip=anim_0)
}
```

The first pass starts the clip a few frames in, so that enemies of the same
model do not move in step.

## Stock example: Palmer's stream 4

Model `giab` (Palmer), stream 4:

```text
entry stream4 {
    effect.load()
    motion.pause_camera(clip=anim_0)
    camera.resume()
    face.target()
    motion(clip=anim_2)
    while effect.loading {
        motion(clip=anim_3)
    }
    motion(clip=anim_4)
    effect.start()
    motion(clip=anim_5)
    face.arrangement()
    finish
}
```

- Palmer starts loading the effect and plays motion 0 while the camera
  pauses.
- Motion 2 plays, then motion 3 repeats until the effect has loaded.
- Motion 4 plays, the effect starts, and motion 5 plays.
- `face.arrangement` turns Palmer back to formation facing, and `finish`
  ends the action.
- Unnamed clips get generated names (`anim_3`). Rename them in
  `model.toml`.

## Render streams

Render streams scroll the textures of a model. An action stream starts one
with `render.start(render=name)`. A model has up to 8 render streams, named
`render0` to `render7` or `name[N]`. A render stream runs in every frame
until it ends or another `render.start` of the same actor replaces it.

Render stream 0 of model `itab`:

```text
render render0 {
    texture.offset(u=0x00, v=0, frames=1)
    texture.offset(u=0x28, v=0, frames=1)
    texture.offset(u=0x50, v=0, frames=1)
    texture.offset(u=0x78, v=0, frames=1)
    texture.offset(u=0xA0, v=0, frames=1)
    texture.offset(u=0xC8, v=0, frames=1)
    restart
}
```

| Statement | Behavior |
| --- | --- |
| `texture.offset(u=, v=, frames=)` | Moves the textures of the model by `u / 256` and `v / 256` of the texture size (positive U right, V down), then waits `frames` more frames. `u=0, v=0` removes the offset. |
| `tick` | Waits one frame. |
| `restart` | Continues at the start of the stream in the same frame. |
| `end` | Ends the stream. The offset stays. |

The example moves the texture to the right in six steps, two frames per
step, and starts again.

Rules:

- Render blocks use only the four statements above.
- A render stream can be at most 128 bytes long.
- Render blocks and action blocks share the file order.

## Diagnostics

```text
error[L014]: loop marker found too early
  --> models/battle/guard_hound/actor.basm:10:5
   |
 9 |     sound.play(delay=0, sound=201)
   |                               ^^^ the value 201 is the loop marker
10 |     loop {
   |     ^^^^ the loop would start after `sound.play`
```

```text
error[L010]: stream longer than 256 bytes
  --> models/battle/guard_hound/actor.basm:2:1
```

```text
warning[L019]: statement after the end of the stream
  --> models/battle/guard_hound/actor.basm:14:5
   = note: the statement never runs
```

## Grammar

```ebnf
file          = header, NL, ( ( entry | pointers )?, comment?, NL )* ;
pointers      = ( ".null" | ".empty" | ".zero", integer ), entry_name, ( ",", entry_name )*
              | ".zeros", integer
              | ".bytes", integer+ ;
header        = ".language", "actor", "1" ;
entry         = ( "entry" | "render" ), entry_name, ( ",", entry_name )*, "{", NL, body, "}" ;
entry_name    = name, ( "[", integer, "]" )? ;
body          = ( statement?, comment?, NL )* ;
statement     = command
              | "unless", "small", "{" | "party_only", "{" | "}"
              | "loop", "{" | "while", "effect.loading", "{"
              | "finish" | "hold" | "nop" | "restart" | "tick" | "end"
              | "fallthrough" ;
command       = dotted_name, "(", ( argument, ( ",", argument )* )?, ")" ;
argument      = name, "=", value ;
```

## Rebuilding stock files

Decompiling the stock files and compiling them again gives the same bytes,
with one difference: the compiler starts each block at a multiple of 4
bytes and fills the gap before it with zeros, where stock gaps sometimes
hold other bytes. No stream reaches these bytes, and the game does not read
them. A last block that
falls through runs into the zero run of the `.zero` streams, as in Tifa's
model `ruab`; the compiler warns (`L019`).

Statements after the end of a stream are kept with the comment
`# unreachable`. A `finish` or `restart` inside `unless small { }` or
`party_only { }` does not end the stream, because the skipped path
continues after the block.
