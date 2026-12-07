# Battle actor operation reference

This reference lists every operation of the `actor 1` language. The
[actor manual](ACTOR.md) explains turns, ready state, effects, and loops.

## Notation

| Column | Content |
| --- | --- |
| Operation | The source name. |
| Arguments | Named arguments. All arguments are constants. |
| Timing | `yields`: ends the turn. `waits`: repeats in later turns until done. `schedules`: starts work that runs over the next frames, and continues. `continues`: acts at once and continues. |
| Behavior | What the operation does. |
| Native | The instruction byte. |

Distances are native battle units, and times are visual frames (30 per
second) unless a row says otherwise. A numeric argument is a byte, 0 to
255, unless the row gives its range. Camera presets (`preset_N`), visual
tables (`visual_N`), and models of `GALL.DAT` (`gall_N`) are
[executable identifiers](COMMON.md#executable-identifiers).

## Motion and stream control

| Operation | Arguments | Timing | Behavior | Native |
| --- | --- | --- | --- | --- |
| `motion` | `clip` | yields | Plays `clip` from its start. | `0x00` to `0x8D` |
| `motion.preset` | `clip` | yields | Plays `clip`, starting a preset number of frames in. The number is not known; stock files use it once. | `0xA7` |
| `motion.loop_staggered` | `clip` | yields | Plays `clip` in a loop. The first pass starts a few frames in, so that enemies of the same model do not move in step. | `0xA9` |
| `motion.pause_camera` | `clip` | yields | Plays `clip` and pauses the camera programs until `camera.resume`. | `0xB6` |
| `finish` | | yields | Marks the actor ready and switches to its idle stream. | `0xEE` |
| `hold` | | yields | Marks the actor ready and keeps the current pose. | `0xF1` |
| `restart` | | continues | When the wait counter is 0, starts the idle stream from its start, without marking the actor ready. | `0xFE` |
| `loop { }` | | continues | Plays the body again and again. | `0xC9` ... `0xC1` |
| `while effect.loading { }` | | continues | Plays the body again until the action effect has loaded. | `0xC9` ... `0xCA` |
| `unless small { }` | | continues | Skips the body while the actor has the Mini status. | `0xB3` ... `0xB2` |
| `party_only { }` | | continues | Skips the body for enemies. | `0xCE` ... `0xCD` |
| `wait` | `frames` (optional, or `stored`) | waits | Waits `frames` frames. Without `frames`, waits for the counter of the last `wait.set`. | `0xF4`, `0xF3` |
| `wait.set` | `frames` (or `stored`) | continues | Sets the wait counter for a later `wait()`. | `0xF4` or `0xC5` |
| `wait.store` | `frames` | continues | Stores a duration for `frames=stored`. | `0xC6` |
| `stream.start` | `actor_offset` (-32768 to 32767), `stream` | continues | Starts stream `stream` on another enemy, `actor_offset` slots away from this one. | `0xC7` |
| `model.replace` | `model` (`gall_N`) | yields | Replaces the actor's model and starts the new model's idle stream. | `0xA2` |
| `nop` | | continues | Does nothing. | `0xF2` |

- A loop needs a motion or a wait in its body. A stream can contain only one
  loop; see [loops](ACTOR.md#loops-and-conditions).
- `stream.start` only reaches enemies, and the stream number refers to the
  model of that enemy.
- `unless small` sees status changes of the current action only after the
  results are shown.

## Effects, results, and messages

| Operation | Arguments | Timing | Behavior | Native |
| --- | --- | --- | --- | --- |
| `effect.load` | | continues | Starts loading the effect of the current action. | `0xE8` |
| `effect.start` | | waits | Starts the action effect; waits while it loads. | `0xEC` |
| `effect.start_alternate` | | waits | Starts the alternate effect of the command; waits while it loads. | `0xEB` |
| `effect.start_after` | `delay` | schedules | Starts the action effect `delay` frames later, once it has loaded. | `0xD6` |
| `effect.wait` | | waits | Waits until the effect has ended, then marks the actor ready. | `0x9E` |
| `effect.replace` | `effect` | continues | Makes the action play Magic effect `effect` instead of its own. | `0xDA` |
| `effect.lock` | | continues | Stops the battle timers until an effect releases them. | `0x92` |
| `results.show` | `delay`, `interval` | schedules | After `delay` frames, shows the results on the targets one after another, `interval` frames apart: hurt reaction, hit sound, and damage numbers. | `0xA1` |
| `results.numbers` | `delay` | schedules | After `delay` frames, shows the damage numbers and updates HP and MP, without a hurt reaction. | `0xC2` |
| `target.hurt` | `delay`, `numbers` (optional, default `false`) | schedules | After `delay` frames, plays the hurt reaction and hit sound of the targets. With `numbers=true`, also shows the damage numbers. | `0xBE`; `0xF7` with `numbers=true` |
| `action_name.show` | `delay` (optional, 15 per second) | schedules | Shows the name of the action at the top of the screen. | `0x98`; `0xEA` without `delay` |

- An enemy that the action defeats starts its death fade during
  `target.hurt`.
- `effect.wait` run by another actor also waits until the acting actor is
  ready.
- `effect.lock` also stops camera blending and menu input. Diamond Weapon,
  Rufus, Dyne, Palmer, and Ultimate Weapon use it in a stream that no
  action selects.

## Position and movement

| Operation | Arguments | Timing | Behavior | Native |
| --- | --- | --- | --- | --- |
| `place` | `x` (-32768 to 32767), `y` (-32768 to 32767), `z` (-32768 to 32767) | continues | Puts the actor at a position. | `0xFD` |
| `place.front` | `distance` (-32768 to 32767), `y` (-32768 to 32767) | continues | Puts the actor in front of the target, `distance` from the target's edge, at height `y`. | `0xFB` |
| `place.facing` | `distance` (-32768 to 32767), `y` (-32768 to 32767) | continues | Like `place.front`, along the direction in which the target faces. | `0xBD` |
| `place.home` | | continues | Puts the actor back at its home position. | `0xFA` |
| `home.set` | | continues | Makes the actor's current position on the ground its home position. | `0xE3` |
| `target.place` | `distance` (-32768 to 32767), `y` (-32768 to 32767) | continues | Puts the target in front of the acting actor, at `distance` and height `y`. | `0xAB` |
| `target.place_home` | | continues | Puts the target back at its home position. | `0xA6` |
| `target.attach` | `point` | continues | Fastens the target to model point `point` of the acting actor, so that it moves with it. | `0xA0` |
| `target.attach_local` | `point` | continues | Like `target.attach`; how the two differ is not known. | `0xAF` |
| `target.detach` | | continues | Releases the target and puts it back at its home position and facing. | `0xAE` |
| `step.forward`, `step.back` | | continues | Moves the actor 258 units forward or back. | `0xB1`, `0xB0` |
| `step.forward_long`, `step.back_long` | | continues | Moves the actor 516 units forward or back. | `0xED`, `0xE4` |
| `move.to_target` | `distance` (-32768 to 32767), `frames`, `unused` (optional) | schedules | Moves the actor to `distance` from the target's edge in `frames` frames. Enemies also move to the target's height. | `0xD1` |
| `move.to_target_delayed` | `delay`, `distance` (-32768 to 32767), `frames`, `unused` (optional) | schedules | Like `move.to_target`, after `delay` frames. | `0x99` |
| `move.to_target_sized` | `distance` (-32768 to 32767), `frames` | schedules | Like `move.to_target`, with a distance that depends on the actor's size. | `0xE9` |
| `move.to_target_center` | `frames` | schedules | Moves the actor toward the center of all targets in `frames` frames. | `0xCC` |
| `move.arc` | `distance` (-32768 to 32767), `peak` (-32768 to 32767), `landing` (-32768 to 32767), `descent_frames`, `climb_frames` | schedules | Leaps toward the target: climbs to height `peak` in `climb_frames` frames, then comes down to height `landing` in `descent_frames` frames. | `0xCF` |
| `move.rise` | `distance` (-32768 to 32767), `rise_step` (-32768 to 32767), `landing` (-32768 to 32767), `rise_frames`, `return_frames` | schedules | Rises by `rise_step` per frame for `rise_frames` frames, then moves toward the target and down to height `landing` in `return_frames` frames. | `0xD5` |
| `move.hop` | `distance` (-32768 to 32767), `mode` (0 to 7) | schedules | Hops toward the target: a small hop of 5 frames for modes 0 to 3, a large hop of 8 frames for modes 4 to 7. | `0xD0` |
| `move.offset` | `x` (-32768 to 32767), `z` (-32768 to 32767), `frames` | schedules | Moves the actor by `x` and `z` in each of `frames` frames. | `0xC8` |
| `move.escape` | `distance` (-32768 to 32767), `frames` | schedules | Moves the actor `distance` per frame for `frames` frames, along the line between the two sides. The battle layout decides the direction. | `0xC4` |
| `move.vertical` | `distance` (-32768 to 32767), `frames` | schedules | Moves the actor up or down by `distance` in `frames` frames. | `0xD4` |
| `move.home` | `delay`, `frames` | schedules | Moves the actor back home in `frames` frames, after `delay` frames. | `0xA8` |

- `distance` is scaled by the actor's size.
- `unused` has no effect. The decompiler writes it only when it is not 0,
  so that the rebuilt file keeps the stock bytes.
- `move.home` can stop a few units short of the home position.
- `frames` must not be 0 for `move.vertical`, `move.home`, `move.arc`, and
  `move.rise` (`L021`).

## Facing

The actor has a **home facing**, the direction it faces in the formation,
and the facing that is shown.

| Operation | Arguments | Timing | Behavior | Native |
| --- | --- | --- | --- | --- |
| `turn` | `from` (0 to 65535), `to` (0 to 65535, steps), `frames` | schedules | Turns the actor by `to - from` in `frames` frames, from its current facing. | `0x94` |
| `face.target` | | continues | Turns the actor toward the target. | `0xFC` |
| `face.target_center` | | continues | Turns the actor toward the center of all targets. | `0xDF` |
| `face.arrangement` | | continues | Turns the actor to its facing for the battle layout; see below. | `0xE5` |
| `face.formation` | | continues | Sets the home facing for back attacks and pincer attacks and turns the actor to it. | `0xB4` |
| `face.offset` | `steps` (-32768 to 32767) | continues | Has the same result as `face.formation`; the offset is overwritten. | `0xBA` |
| `face.home` | | continues | Turns the actor to its home facing. | `0xF9` |
| `face.home_party` | | continues | Like `face.home`, but party members face backward in a back attack. | `0x95` |

`face.arrangement` turns the actor back into formation facing at the end of
an action:

| Battle layout | Facing |
| --- | --- |
| Pre-emptive attack | Enemies face backward. |
| Back attack | Party members face backward. |
| Side attack | Enemies face their opponent in the action: the acting enemy faces the target, the others face the acting actor. |
| Pincer attack | Party members other than the acting actor and the target face their opponent in the action. |
| Other layouts | The actor turns to its home facing. |

## Sound

| Operation | Arguments | Timing | Behavior | Native |
| --- | --- | --- | --- | --- |
| `sound.play` | `delay`, `sound` (0 to 65535) | schedules | Plays `sound` after `delay` frames, panned to the actor's position on the screen. | `0xD8` |
| `sound.volume` | `value` (0 to 127) | continues | Sets the volume of sound effects. | `0xA3` |
| `sound.volume.restore` | | continues | Sets the volume of sound effects back to full. | `0x9C` |

## Camera

| Operation | Arguments | Timing | Behavior | Native |
| --- | --- | --- | --- | --- |
| `camera.resume` | | continues | Lets the camera programs run again after `motion.pause_camera`. | `0xAA` |
| `camera.preset` | `preset` (`preset_N`) | continues | Switches the action camera to a camera preset. | `0xB9` |
| `camera.anchor` | `anchor` (0 or 1) | continues | Selects which camera anchor of the model the camera uses. | `0xBC` |

## Appearance and visuals

| Operation | Arguments | Timing | Behavior | Native |
| --- | --- | --- | --- | --- |
| `model.appear`, `model.disappear` | | continues | Starts the appearance or disappearance of the model. | `0xE1`, `0xE2` |
| `model.mesh` | `visible` (`true` or `false`) | continues | Shows or hides the model. | `0xE7` |
| `model.hide` | | continues | Hides the model and removes the actor from the display. | `0xB8` |
| `model.spin_out` | | schedules | Marks the actor ready and spins it out of sight. | `0xC3` |
| `model.select_form` | `form` (0 to 3, or 10) | continues | Selects Vincent's form for the next `model.replace`: 0 to 3, or 10 for his own model. | `0xAC` |
| `appearance` | `mode`, `cue` | schedules | Plays an appearance animation of the model; see below. A `cue` other than 0 plays a sound. | `0x97` |
| `death.fade` | | schedules | If the action defeated the actor, fades it out with its death sound. | `0xF6` |
| `aura.expand`, `aura.rise`, `aura.contract`, `aura.orbit` | | schedules | Plays a cast aura with its sound around the acting actor: for Magic, Limits, Enemy Skills, and Summons. | `0xE6`, `0xE0`, `0xA4`, `0xA5` |
| `limit.tifa_strike` | `strike` | schedules | Plays the visual of a strike of Tifa's Limit: `beat_rush`, `somersault`, `waterkick`, `meteodrive`, `dolphin_blow`, `meteor_strike`, or `final_heaven`. | `0x9D` |
| `gunfire.weapon` | `start`, `duration` | schedules | Fires the actor's weapon: muzzle flashes, ground glow, and shell casings. | `0x96` |
| `gunfire.point` | `point`, `offset` (-32768 to 32767), `start`, `duration` | schedules | Like `gunfire.weapon`, from model point `point`, `offset` units ahead. | `0xAD` |
| `gunfire.weapon_offset` | `offset` (-32768 to 32767), `start`, `duration` | schedules | Like `gunfire.weapon`, with the flash `offset` units ahead. | `0xDB` |
| `gunfire.socket_a`, `gunfire.socket_b` | `start`, `duration` | schedules | Like `gunfire.weapon`, from a gun socket of the model. | `0xDD`, `0xDE` |
| `gunfire.socket_offset` | `socket`, `value` (-32768 to 32767) | continues | Sets how far ahead of gun socket `socket` the flash appears, scaled by the actor's size. | `0xDC` |
| `trail` | `point`, `projection` (0 to 65535), `color`, `decay`, `points` | schedules | Draws a fading colored trail behind model point `point` for `points` frames. | `0xCB` |
| `sprite.flash` | `x` (-32768 to 32767), `y` (-32768 to 32767), `z` (-32768 to 32767), `delay`, `scale_x` (-32768 to 32767), `scale_y` (-32768 to 32767) | schedules | Shows a flash sprite near the actor for 8 frames. | `0xB5` |
| `ground.flash` | | schedules | Shows four flashes on the ground under the actor. | `0xF0` |
| `visual.table` | `delay`, `table` (`visual_N`) | schedules | Plays a visual from the visual tables at the actor after `delay` frames. | `0xD7` |
| `visual.state` | `index`, `value` | continues | Sets visual control `index` that effects read. While control 0 is not 0, the battle timers stop. | `0xBF` |
| `screen.flash` | `delay` | schedules | Flashes the screen white for one frame after `delay` frames. | `0x91` |
| `screen.fade_white` | | schedules | Fades the screen to white. | `0x93` |
| `palette.color` | `index`, `color` (`rgb5`) | continues | Changes a palette color of the enemy in the first enemy slot. | `0x90` |
| `target_labels.hide`, `target_labels.show` | | continues | Hides or shows the target name labels. | `0x8E`, `0x8F` |
| `render.start` | `render` | schedules | Starts a [render stream](ACTOR.md#render-streams) of the model. | `0xF8` |

`appearance` modes:

| Mode | Animation |
| --- | --- |
| 0 | Spins and darkens. |
| 1, 10 | Spins, darkens, grows, and moves up or down. |
| 2 | Spins and darkens while it gets wider and flatter. |
| 3 | Spins, darkens, and grows. |
| 7 | Darkens, flattens, and turns. |
| Other | Resets the size of the model only. |

- `trail` takes `color` as `rgb_packed(a, b, c)`. The decompiler adds the
  resulting color as a comment.
- `palette.color` is used only by the Eye in the Emerald Weapon battles,
  whose orb flashes yellow or cyan.

## Native instruction index

| Byte | Operation | Byte | Operation |
| --- | --- | --- | --- |
| `0x00` to `0x8D` | `motion` | `0xC9` | start of `loop` and `while` |
| `0x8E`, `0x8F` | `target_labels.hide`, `.show` | `0xCA` | end of `while effect.loading` |
| `0x90` | `palette.color` | `0xCB` | `trail` |
| `0x91` | `screen.flash` | `0xCC` | `move.to_target_center` |
| `0x92` | `effect.lock` | `0xCD` | end of `party_only` |
| `0x93` | `screen.fade_white` | `0xCE` | `party_only` |
| `0x94` | `turn` | `0xCF` | `move.arc` |
| `0x95` | `face.home_party` | `0xD0` | `move.hop` |
| `0x96` | `gunfire.weapon` | `0xD1` | `move.to_target` |
| `0x97` | `appearance` | `0xD2`, `0xD3` | absent |
| `0x98` | `action_name.show` with `delay` | `0xD4` | `move.vertical` |
| `0x99` | `move.to_target_delayed` | `0xD5` | `move.rise` |
| `0x9A` | `place.front` | `0xD6` | `effect.start_after` |
| `0x9B` | absent | `0xD7` | `visual.table` |
| `0x9C` | `sound.volume.restore` | `0xD8` | `sound.play` |
| `0x9D` | `limit.tifa_strike` | `0xD9` | absent |
| `0x9E` | `effect.wait` | `0xDA` | `effect.replace` |
| `0x9F` | absent | `0xDB` | `gunfire.weapon_offset` |
| `0xA0` | `target.attach` | `0xDC` | `gunfire.socket_offset` |
| `0xA1` | `results.show` | `0xDD`, `0xDE` | `gunfire.socket_a`, `_b` |
| `0xA2` | `model.replace` | `0xDF` | `face.target_center` |
| `0xA3` | `sound.volume` | `0xE0` | `aura.rise` |
| `0xA4`, `0xA5` | `aura.contract`, `aura.orbit` | `0xE1`, `0xE2` | `model.appear`, `.disappear` |
| `0xA6` | `target.place_home` | `0xE3` | `home.set` |
| `0xA7` | `motion.preset` | `0xE4` | `step.back_long` |
| `0xA8` | `move.home` | `0xE5` | `face.arrangement` |
| `0xA9` | start of `motion.loop_staggered` | `0xE6` | `aura.expand` |
| `0xAA` | `camera.resume` | `0xE7` | `model.mesh` |
| `0xAB` | `target.place` | `0xE8` | `effect.load` |
| `0xAC` | `model.select_form` | `0xE9` | `move.to_target_sized` |
| `0xAD` | `gunfire.point` | `0xEA` | `action_name.show` without `delay` |
| `0xAE` | `target.detach` | `0xEB` | `effect.start_alternate` |
| `0xAF` | `target.attach_local` | `0xEC` | `effect.start` |
| `0xB0`, `0xB1` | `step.back`, `step.forward` | `0xED` | `step.forward_long` |
| `0xB2` | end of `unless small` | `0xEE` | `finish` |
| `0xB3` | `unless small` | `0xEF` | absent |
| `0xB4` | `face.formation` | `0xF0` | `ground.flash` |
| `0xB5` | `sprite.flash` | `0xF1` | `hold` |
| `0xB6` | `motion.pause_camera` | `0xF2` | `nop` |
| `0xB7` | absent | `0xF3` | `wait` |
| `0xB8` | `model.hide` | `0xF4` | `wait.set` |
| `0xB9` | `camera.preset` | `0xF5` | absent |
| `0xBA` | `face.offset` | `0xF6` | `death.fade` |
| `0xBB` | absent | `0xF7` | `target.hurt` with `numbers=true` |
| `0xBC` | `camera.anchor` | `0xF8` | `render.start` |
| `0xBD` | `place.facing` | `0xF9` | `face.home` |
| `0xBE` | `target.hurt` | `0xFA` | `place.home` |
| `0xBF` | `visual.state` | `0xFB` | `place.front` |
| `0xC0` | part of `restart` | `0xFC` | `face.target` |
| `0xC1` | end of `loop` and `motion.loop_staggered` | `0xFD` | `place` |
| `0xC2` | `results.numbers` | `0xFE` | `restart` |
| `0xC3` | `model.spin_out` | `0xFF` | `finish` |
| `0xC4` | `move.escape` | | |
| `0xC5`, `0xC6` | `wait.set(frames=stored)`, `wait.store` | | |
| `0xC7` | `stream.start` | | |
| `0xC8` | `move.offset` | | |

Bytes marked absent have no source form. Stock streams do not use them.
