# World command reference

This reference lists every command, system value, and function of the
`world 1` language. The [world manual](WORLD.md) explains the execution
model, entries, expressions, and control flow.

## Notation

| Column | Content |
| --- | --- |
| Command | The dotted command name. |
| Arguments | Named arguments. Every argument is an expression unless the row says otherwise. |
| Timing | `continues`: the next statement runs in the same turn. `waits: X`: the turn ends until X. |
| Subject | `selected`: the selected model. `executing`: the model that runs the event. `global`: the world. |
| Behavior | What the command does. |
| Native | The command word. |

Units used below:

| Unit | Meaning |
| --- | --- |
| Steps | 256 steps per turn. |
| Mesh | Mesh cell, X 0 to 35, Z 0 to 27. |
| Local | Position inside a mesh cell, 0 to 8191. |
| Frames | World frames, 30 per second. |
| Pixels | Window coordinates on the game screen, independent of the size of the desktop window. |

Arguments are expressions (signed 32-bit values; see
[values](WORLD.md)). The tables give the unit and, where known, the valid
values of an argument. The result of a value outside the range that stock
scripts use is not documented for most commands.

Commands that take a model, sound, formation, or field take a name from
the [world models](#world-models) table or the catalog, or an expression
for a computed number.

## Models and movement

| Command | Arguments | Timing | Subject | Behavior | Native |
| --- | --- | --- | --- | --- | --- |
| `model.spawn` | `model` | continues | selected | Selects the model. If it does not exist yet, creates it and runs its `init` event. | `0x300` |
| `model.select` | `model` | continues | selected | Selects the model for the following commands. Keeps the old selection if the model does not exist. | `0x330` |
| `model.remove` | | continues | selected | Removes the model from the world. | `0x31A` |
| `model.identity` | `model` | continues | selected | Changes which model the selected model shows, without setting it up again. | `0x346` |
| `model.position` | `mesh` (`(x, z)`, mesh), `local` (`(x, z)`, local) | continues | selected | Puts the model in a mesh cell, at a position inside it. | `0x308`, `0x309` |
| `model.mesh` | `x`, `z` (mesh) | continues | selected | Moves the model to another mesh cell; the position inside the cell stays. | `0x308` |
| `model.local` | `x`, `z` (local) | continues | selected | Moves the model inside its mesh cell. | `0x309` |
| `model.copy_position` | `model` | continues | selected | Puts the model at the position of `model`. | `0x347` |
| `model.restore_position` | | continues | selected | Puts the model back at its previous position. | `0x30D` |
| `model.altitude` | `value` | continues | selected | Sets the model's height. | `0x34F` |
| `model.rise_step` | `value` (-128 to 127) | continues | selected | Makes the model rise by `value` in each step of `model.advance`. | `0x33A` |
| `model.sink_step` | `value` (-128 to 127) | continues | selected | Makes the model sink by `value` in each step of `model.advance`. | `0x30A` |
| `model.vertical_offset` | `value` | continues | selected | Draws the model `value` units higher or lower, without moving it. | `0x30B` |
| `model.speed` | `value` (0 to 255) | continues | selected | Sets how far the model moves in each step of `model.advance`. | `0x303` |
| `model.speed_x16` | `value` (0 to 255) | continues | selected | Like `model.speed`, with 16 times the speed. | `0x336` |
| `model.facing` | `steps` | continues | selected | Turns the model and makes it move in that direction. | `0x304` |
| `model.direction` | `steps` | continues | selected | Makes the model move in a direction, without turning it. | `0x328` |
| `model.face_zone` | `zone` | continues | selected | Turns the model toward a zone at once, and makes it move that way. | `0x321` |
| `model.face_model` | `model`, `offset_steps` | continues | selected | Turns the model toward `model`, plus `offset_steps`. | `0x333` |
| `model.face_point` | `slot` (0 to 2) | continues | selected | Turns the model toward a point that `point.save` saved, and makes it move that way. | `0x345` |
| `model.animation` | `clip`, `loop` (`true` or `false`) | continues | selected | Plays an animation from its start. `loop=false` holds the last frame. | `0x30E` |
| `model.show`, `model.hide` | | continues | selected | Shows or hides the model. A hidden model is not saved with the game. | `0x338`, `0x339` |
| `model.requests` | `enabled` | continues | selected | Allows or blocks requests to the model. | `0x354` |
| `point.save` | `slot` (0 to 2) | continues | selected | Saves the model's position on the ground in a point slot. | `0x344` |
| `model.advance` | `frames` (0 to 255) | waits: `frames` steps | executing | Moves the model by its speed in its direction, one step per frame, and applies `rise_step` and `sink_step`. With speed 0 it only waits. `frames=0` takes 256 steps. | `0x305`, `0x306` |
| `countdown` | `frames` (0 to 255) | continues | executing | Sets the step count of `countdown.run`. | `0x305` |
| `countdown.run` | | waits: the steps are done | executing | Runs the steps that `countdown` set, like `model.advance`. | `0x306` |

- `model.advance(frames=N)` is the same as `countdown(frames=N)` followed
  by `countdown.run()`.

## Player and vehicles

| Command | Arguments | Timing | Subject | Behavior | Native |
| --- | --- | --- | --- | --- | --- |
| `player.set` | | continues | selected | Makes the selected model the one that the player controls. | `0x302` |
| `player.control` | `enabled` | continues | global | Allows or blocks player input. | `0x307` |
| `player.return` | | continues | global | Puts the player back at the position saved when a vehicle was last placed. | `0x353` |
| `vehicle.board` | | continues | selected | The player gets on the selected vehicle. | `0x30C` |
| `vehicle.dismount` | | continues | global | The player gets off the vehicle or lands. | `0x331` |
| `vehicle.replace` | `model` | continues | selected | Puts the selected model on `model` as its rider. Creates `model` if needed, without running its `init` event. | `0x343` |
| `vehicle.restore_rider` | | continues | selected | Makes the rider of the selected vehicle the player again. | `0x335` |
| `tiny_bronco.flight` | `enabled` | continues | global | Sets whether the Tiny Bronco can fly. | `0x337` |
| `submarine.color` | `color` | continues | global | Selects the colors of the submarine. | `0x34C` |

## Zones and environment

A zone is a place where the light and the sky change color. There are 16
zones. `zone.select` selects the zone that the other zone commands change.

| Command | Arguments | Timing | Subject | Behavior | Native |
| --- | --- | --- | --- | --- | --- |
| `zone.select` | `zone` (0 to 15), `type` (-1 keeps the type) | continues | global | Selects a zone and sets its type. | `0x310` |
| `zone.mesh` | `x`, `z` (mesh) | continues | global | Sets the mesh cell of the zone. | `0x311` |
| `zone.local` | `x`, `z` (local) | continues | global | Sets the position of the zone inside its mesh cell. | `0x312` |
| `zone.light` | `red`, `green`, `blue` (0 to 255) | continues | global | Sets the light color of the zone. | `0x313` |
| `zone.radius` | `width`, `inner` | continues | global | Sets the size of the zone in units of 1024: the full color inside `inner`, fading out over `width`. | `0x314` |
| `zone.sky_top`, `zone.sky_bottom` | `red`, `green`, `blue` | continues | global | Sets the two colors of the sky gradient in the zone. | `0x315`, `0x316` |
| `terrain.stage` | `stage` (0 to 4) | continues | global | Selects which story changes of the terrain are shown; each stage replaces more map blocks. | `0x349` |
| `meteor.visible` | `enabled` | continues | global | Shows Meteor in the sky. | `0x350` |
| `zolom.enable` | | continues | global | Lets the Midgar Zolom appear in the marsh. | `0x320` |
| `effect.spawn` | `effect` | continues | selected | Plays a world effect at the model. | `0x34A` |
| `effect.repeat` | `slot`, `effect`, `interval` (frames) | continues | selected | Plays a world effect at the model every `interval` frames, in a slot. | `0x34D` |
| `effect.stop` | `slot` | continues | global | Stops the effect of a slot. | `0x34E` |

`effect` takes a name from the executable
[world effect](COMMON.md#executable-identifiers) table, for example
`effect_3`.

## Camera and screen

| Command | Arguments | Timing | Subject | Behavior | Native |
| --- | --- | --- | --- | --- | --- |
| `camera.mode` | `view` (0 to 3), `minimap` (0 to 3), constant; or `value` | continues | global | Sets the camera view and the minimap display. | `0x319` |
| `camera.manual` | `mode` (0 to 2) | continues | global | Selects how the script controls the camera; see below. | `0x31C` |
| `camera.yaw` | `steps` | continues | global | Turns the camera smoothly to a direction. | `0x31E` |
| `camera.yaw_snap` | `steps` | continues | global | Turns the camera to a direction at once. | `0x32F` |
| `camera.yaw_speed` | `value` (4096 per turn) | continues | global | Turns the camera by `value` in each frame. | `0x31F` |
| `camera.tilt_speed` | `value` | continues | global | Tilts the camera by `value` in each frame, in manual mode 1. | `0x329` |
| `camera.distance_speed` | `value` | continues | global | Moves the camera closer or farther by `value` in each frame, in manual mode 1. | `0x32A` |
| `camera.shake` | `enabled` | continues | global | Shakes the screen. | `0x352` |
| `fade.out` | `rate` | continues | global | Fades the screen out at `rate`. | `0x33B` |
| `fade.in` | `rate` | continues | global | Fades the screen in at `rate`. | `0x348` |

Camera views: 0 and 1 follow the player from behind at a far and a near
distance, 2 rotates freely, and 3 is the flight camera. `camera.mode(value=)`
takes the value of `camera_modes` to restore an earlier state.

Manual camera modes:

| Mode | Camera |
| --- | --- |
| 0 | Follows the player and turns by `camera.yaw_speed`. |
| 1 | Also changes its tilt and distance by their speeds. Distance stays between 1000 and 15000. |
| 2 | Stops following the player's height. |

## Messages

All message commands use the world's message window.

| Command | Arguments | Timing | Subject | Behavior | Native |
| --- | --- | --- | --- | --- | --- |
| `window.layout` | `x`, `y`, `width`, `height` (pixels) | continues | global | Sets the position and size of the window. | `0x324` |
| `window.style` | `style`, `confirm` | continues | global | Sets the window style: `normal`, `borderless`, or `transparent`. `confirm=false` stops the player from closing the window. | `0x32C` |
| `message.show` | `text` | continues | global | Opens the window with a text. | `0x325` |
| `message.choice` | `text`, `first`, `last` | continues | global | Opens the window with a text whose lines `first` to `last` are choices. The result goes to `choice`. | `0x326` |
| `message.choice_wait` | | waits: a choice is made | selected | Waits until the player has chosen. | `0x327` |
| `message.wait` | | waits: the window is done | selected | Waits until the player has closed the window. | `0x32E` |
| `message.close` | | waits: the window is closed | selected | Closes the window. | `0x32D` |

- `choice` is -1 while the window is open, then the number of the chosen
  line.
- The waits end at once when the world map exits.

## Battles, fields, music, sound

| Command | Arguments | Timing | Subject | Behavior | Native |
| --- | --- | --- | --- | --- | --- |
| `battle.start` | `formation` | continues | global | Starts a battle. | `0x317` |
| `battle.countdown` | `seconds` | continues | global | Starts a countdown that the next battle shows and continues. Stock: the Emerald Weapon battle. | `0x355` |
| `encounters` | `enabled` | continues | global | Allows or stops random encounters. | `0x32B` |
| `field.enter` | `destination`, `entrance` | continues | global | Leaves the world map to a field, at an entrance. | `0x318` |
| `world.exit` | `destination` | continues | global | Leaves the world map to a destination. | `0x33D` |
| `world.special_exit` | | continues | global | Leaves the world map through a special transition, whose destination the game sets. | `0x33C` |
| `music.state` | `state` (0 to 8) | continues | global | Changes the music: 0 stops it and lets the world music play again, 1 plays the area theme, 2 to 8 play another theme. | `0x33E` |
| `music.volume` | `value` (0 to 127) | continues | global | Sets the music volume. | `0x351` |
| `sound.play` | `sound` | continues | global | Plays a sound. | `0x31D` |

## Chocobo

| Command | Arguments | Timing | Subject | Behavior | Native |
| --- | --- | --- | --- | --- | --- |
| `chocobo.color` | `color` | continues | global | Selects the color of the chocobo. | `0x34B` |
| `chocobo.release` | | continues | selected | Lets the chocobo run away after the player gets off; the game removes it when it has gone. | `0x332` |

## Requests

| Statement | Timing | Behavior | Native |
| --- | --- | --- | --- |
| `request target.event` | waits: one frame | Asks `target` to run an event; see [requests](WORLD.md#requests). | `0x204` + event |
| `request.wait()` | waits: the target is idle | Waits until the last requested target has finished its event. | `0x334` |

## System values

| Name | Index | Value | Subject |
| --- | --- | --- | --- |
| `mesh_x`, `mesh_z` | 0, 1 | Mesh cell | selected |
| `local_x`, `local_z` | 2, 3 | Local position, 0 to 8191 | selected |
| `facing` | 4 | Facing in steps | selected |
| `arrival_context` | 5 | Module the world was entered from: 0 field, 1 battle, 2 other | global |
| `arrival_destination` | 6 | Destination value of the entry | global |
| `camera_modes` | 7 | Camera mode in bits 0 and 1, minimap mode in bits 2 and 3 | global |
| `player_model` | 8 | Model number of the player | global |
| `chocobo_rating` | 9 | Chocobo encounter rating of the current area | global |
| `encounter_flag` | 10 | 1 or 0; which encounter state it shows is not known | global |
| `chocobo_state` | 11 | Chocobo sequence state | global |
| `choice` | 12 | Message choice result; -1 while the window is open | global |
| `triangle_special` | 13 | Special value of the current triangle, 0 to 7 | selected |
| `leader` | 14 | Leader model: 0 if Cloud is in the party, else 1 if Tifa, else 2 if Cid, else 0 | global |
| `selected_model` | 15 | Model number of the selected model | selected |
| `random_byte` | 16 | A random number from 0 to 255; each read gives a new one | global |
| `added_first`, `added_second` | 17, 18 | Characters that joined the party: the character number plus 32, or 0 | global |
| `removed_first`, `removed_second` | 19, 20 | Characters that left the party: the character number plus 32, or 0 | global |

Other indexes read 0 and have no source form.

## World models

| Name | Number | Name | Number |
| --- | --- | --- | --- |
| `cloud` | 0 | `gold_saucer` | 14 |
| `tifa` | 1 | `rocket` | 15 |
| `cid` | 2 | `rocket_base` | 16 |
| `highwind` | 3 | `gelnika` | 17 |
| `chocobo` | 4 | `underwater_reactor` | 18 |
| `tiny_bronco` | 5 | `ridden_chocobo` | 19 |
| `buggy` | 6 | `midgar_cannon` | 20 |
| `junon_cannon` | 7 | `snow_pole_a` to `snow_pole_c` | 21 to 23 |
| `warship` | 8 | `barrier` | 24 |
| `tail` | 9 | `rock` | 25 |
| `diamond_weapon` | 10 | `coral_key` | 26 |
| `ultima_weapon` | 11 | `underwater_object` | 27 |
| `fort_condor` | 12 | `submarine_variant` | 28 |
| `submarine` | 13 | `ruby_weapon`, `emerald_weapon` | 29, 30 |
| `model31` to `model40` | 31 to 40 | `chocobo_variant_a`, `chocobo_variant_b` | 41, 42 |

## Command index

| Word | Source | Word | Source |
| --- | --- | --- | --- |
| `0x300` | `model.spawn` | `0x32C` | `window.style` |
| `0x301` | absent | `0x32D` | `message.close` |
| `0x302` | `player.set` | `0x32E` | `message.wait` |
| `0x303` | `model.speed` | `0x32F` | `camera.yaw_snap` |
| `0x304` | `model.facing` | `0x330` | `model.select` |
| `0x305` | `countdown` | `0x331` | `vehicle.dismount` |
| `0x306` | `countdown.run` | `0x332` | `chocobo.release` |
| `0x307` | `player.control` | `0x333` | `model.face_model` |
| `0x308` | `model.mesh` | `0x334` | `request.wait` |
| `0x309` | `model.local` | `0x335` | `vehicle.restore_rider` |
| `0x30A` | `model.sink_step` | `0x336` | `model.speed_x16` |
| `0x30B` | `model.vertical_offset` | `0x337` | `tiny_bronco.flight` |
| `0x30C` | `vehicle.board` | `0x338` | `model.show` |
| `0x30D` | `model.restore_position` | `0x339` | `model.hide` |
| `0x30E` | `model.animation` | `0x33A` | `model.rise_step` |
| `0x30F` | absent | `0x33B` | `fade.out` |
| `0x310` | `zone.select` | `0x33C` | `world.special_exit` |
| `0x311` | `zone.mesh` | `0x33D` | `world.exit` |
| `0x312` | `zone.local` | `0x33E` | `music.state` |
| `0x313` | `zone.light` | `0x33F` | absent |
| `0x314` | `zone.radius` | `0x340` | absent |
| `0x315` | `zone.sky_top` | `0x341` | absent |
| `0x316` | `zone.sky_bottom` | `0x342` | absent |
| `0x317` | `battle.start` | `0x343` | `vehicle.replace` |
| `0x318` | `field.enter` | `0x344` | `point.save` |
| `0x319` | `camera.mode` | `0x345` | `model.face_point` |
| `0x31A` | `model.remove` | `0x346` | `model.identity` |
| `0x31B` | `nop` | `0x347` | `model.copy_position` |
| `0x31C` | `camera.manual` | `0x348` | `fade.in` |
| `0x31D` | `sound.play` | `0x349` | `terrain.stage` |
| `0x31E` | `camera.yaw` | `0x34A` | `effect.spawn` |
| `0x31F` | `camera.yaw_speed` | `0x34B` | `chocobo.color` |
| `0x320` | `zolom.enable` | `0x34C` | `submarine.color` |
| `0x321` | `model.face_zone` | `0x34D` | `effect.repeat` |
| `0x322`, `0x323` | absent | `0x34E` | `effect.stop` |
| `0x324` | `window.layout` | `0x34F` | `model.altitude` |
| `0x325` | `message.show` | `0x350` | `meteor.visible` |
| `0x326` | `message.choice` | `0x351` | `music.volume` |
| `0x327` | `message.choice_wait` | `0x352` | `camera.shake` |
| `0x328` | `model.direction` | `0x353` | `player.return` |
| `0x329` | `camera.tilt_speed` | `0x354` | `model.requests` |
| `0x32A` | `camera.distance_speed` | `0x355` | `battle.countdown` |
| `0x32B` | `encounters` | | |

Other words: `0x100` to `0x1FF` are `reset` and pushes, `0x000` to `0x0FF`
are operators, `0x200` to `0x2FF` are jumps, `return`, and requests. The
compiler selects them; the source has no spelling for them.
