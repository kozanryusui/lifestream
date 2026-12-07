# Field navigation: `navigation.toml`

How the player moves through a field: the control direction, the camera
scroll range, the parallax layers, the exits to other fields, the lines that
change background tiles, and the helper arrows.

## Location

| Catalog path | Native file |
| --- | --- |
| `fields/<field>/navigation.toml` | Section 7 of the field file in `field/flevel.lgp` |

## Example

```toml
schema_version = 1
control_direction = 124
focus_height = 0
camera_bounds = [-256, -256, 256, 256]
exit_helper_visible = [true, true, true, true, true, true, true, true, true, true, true, true]

[layer2]
width = 1024
height = 1024
scroll = [0, 0]
multiplier = [0, 0]

[layer3]
width = 1024
height = 1024
scroll = [0, 0]
multiplier = [0, 0]

[[exit]]
slot = 0
line_start = [3661, 29256, 353]
line_end = [3669, 29368, 353]
destination = "md1_1"
position = [1049, 400]
triangle = 90
facing = 58

[[trigger]]
slot = 0
line_start = [-120, 300, 0]
line_end = [40, 300, 0]
register = 1
bit = 0
behavior = "set_on_activate_clear_away"
sound = 0x7a # sound/122.wav
```

## Parameters

### Map settings

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `map_name` | Up to 9 ASCII characters | The folder name | Internal map name. No effect is known. |
| `control_direction` | 0 to 255 | Required | Which way "up" on the pad walks, as an angle in 256 steps per full turn. Set it so that "up" moves the player up the screen for this camera. |
| `focus_height` | -32768 to 32767 | Required | Camera focus height, in field units. No effect is known. |
| `camera_bounds` | `[left, top, right, bottom]`, each -32768 to 32767 | Required | Scroll range of the camera window, in background pixels around the field center. The camera follows the player but stops so that the 320 by 240 window stays inside these bounds. `[-160, -120, 160, 120]` gives a field that does not scroll. |
| `diagonal_restriction` | `"top_left_to_bottom_right"`, `"bottom_left_to_top_right"` | None | The camera also stays on the diagonal of the scroll range, for backgrounds that only extend along a diagonal. Only `mds5_2`, `mds5_3`, and `ship_1` use it. |
| `unused_parallax` | Three integers 0 to 255 | `[0, 0, 0]` | No effect. Keeps stock leftover bytes. |

### Parallax layers

`[layer2]` and `[layer3]` are required. They only take effect when the
[background](background.md) has that layer.

| Key | Type and range | Effect |
| --- | --- | --- |
| `width`, `height` | 0 to 65535 | Size of the repeating area, in pixels. Tiles of the layer repeat with this period. |
| `scroll` | `[x, y]`, each -32768 to 32767 | Start offset of the layer, in 1/16 tile steps (16 per 16-pixel tile). |
| `multiplier` | `[x, y]`, each 0 to 65535 | How fast the layer moves with the camera: 256 moves it with the camera, 128 at half speed (a far background), 0 keeps it still. |

### Exits

Up to 12 `[[exit]]` records. Each is a line that sends the player to
another field when the player walks across it. A screen fade to black of 34
frames (at 30 frames per second) runs before the next field loads.

| Key | Type and range | Effect |
| --- | --- | --- |
| `slot` | 0 to 11 | Position in the exit table; `exit_helper_visible` uses it. |
| `line_start`, `line_end` | `[x, y, z]`, each -32768 to 32767 | The exit line, in field units. The player leaves when it walks across the line within its collision radius. |
| `destination` | Field name from [`maplist.toml`](maplist.md), or a field ID | The field that the exit loads. |
| `position` | `[x, y]`, each -32768 to 32767 | Where the player appears in the destination field, in field units. The height comes from `triangle`. |
| `triangle` | 0 to 65535 | Walkmesh triangle of the destination where the player appears. |
| `facing` | 0 to 255 | Direction the player faces on arrival, 256 steps per full turn. |

The destination's start scripts can override the arrival: a script that
disables player control during start-up keeps its own placement. Scripts
stop all exits with `exit.enabled(value=false)`.

`exit_helper_visible` (12 booleans, required) shows the helper arrow at the
middle of each exit line while the player has field helpers switched on.
Index n belongs to exit slot n.

### Background triggers

Up to 12 `[[trigger]]` records. Each is a line that sets or clears a
background state bit, which shows or hides background tiles (doors, lights,
water). Background tiles select their state in the tile list; see
[background](background.md).

| Key | Type and range | Effect |
| --- | --- | --- |
| `slot` | 0 to 11 | Trigger number. |
| `line_start`, `line_end` | `[x, y, z]`, each -32768 to 32767 | The trigger line, in field units. The trigger activates while the player is within its collision radius of the line and faces it. |
| `register` | 0 to 63 | Background state that the trigger changes. |
| `bit` | 0 to 255 | Bit of the state, 0 to 7. Values above 7 change no tiles. |
| `behavior` | See below | What the trigger writes. |
| `sound` | `0x36`, `0x7a`, or `0x12a` | Sound effect that plays when the bit changes. None by default. |

| `behavior` | While activated | After the player moves away |
| --- | --- | --- |
| `set_on_activate` | Sets the bit | Nothing |
| `clear_on_activate` | Clears the bit | Nothing |
| `set_on_activate_clear_away` | Sets the bit | Clears it |
| `clear_on_activate_set_away` | Clears the bit | Sets it |
| `set_on_activate_clear_away_negative` | Sets the bit | Clears it, but only while the player is on the negative side of the line (from `line_start` toward `line_end`, the side with a cross product of 0 or less) |
| `clear_on_activate_set_away_negative` | Clears the bit | Sets it, with the same side rule |

### Map arrows

Up to 12 `[[arrow]]` records: helper arrows at fixed points, shown while
field helpers are on.

| Key | Type and range | Effect |
| --- | --- | --- |
| `slot` | 0 to 11 | Position in the arrow table. |
| `position` | `[x, y, z]`, each -32768 to 32767 | Where the arrow points, in field units. |
| `kind` | `"red"`, `"green"` | Arrow color. Exit helper arrows are red. |

`arrow_tables` (boolean, default `true`): `false` leaves out
`exit_helper_visible` and the arrow table. Only `nivl_2` has no tables; it
then has no exit or map arrows.

## Invariants

- A slot number appears at most once per table.
- `register` is 0 to 63.
- With `arrow_tables = false`, the file has no `[[arrow]]` records and no
  shown exit helpers.
- `destination` names a field of the field list; `triangle` should exist in
  the destination's walkmesh, and `position` should lie on that triangle.

## Diagnostics

| Message | Cause |
| --- | --- |
| `slot N has two records` | Two records with the same slot |
| `the map name needs at most 9 ASCII characters` | `map_name` too long or not ASCII |
| ``` `navigation.toml` needs a `[layerN]` table ``` | Missing `[layer2]` or `[layer3]` |
| ``no field `X` in the maplist`` | Unknown destination name |
| `` `sound = 0x..` is not 0x36, 0x7a, or 0x12a `` | Other trigger sound |
| `` `exit_helper_visible` needs 12 booleans `` | Wrong count or type |
| `a section without arrow tables has no arrows or exit helpers` | `arrow_tables = false` with arrows or shown helpers |

## Rebuild

Unused slots compile to their stock empty form. Each exit stores its facing
byte three more times, which the compiler writes. Stock files rebuild
identical.

## Unknowns

- The effect of `map_name` and `focus_height`.

## Sources

- `test2/src/asset/field/navigation.rs`, `crates/lifestream-field/src/triggers/`
