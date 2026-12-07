# Field camera: `camera.toml`

The fixed 3D camera of a field. It projects the models and the walkmesh onto
the pre-rendered background, so it must match the camera that rendered the
background. The visible scrolling is a 2D window that moves inside this
fixed view; [navigation](navigation.md) sets its bounds.

## Location

| Catalog path | Native file |
| --- | --- |
| `fields/<field>/camera.toml` | Section 1 of the field file in `field/flevel.lgp` |

## Example

```toml
schema_version = 1

[[camera]]
axis_x = [4066, -495, 0]
axis_y = [-53, -430, -4074]
axis_z = [491, 4043, -433]
position = [-365, 3279, -27031]
screen_offset = [0, 0]
focal_length = 386
```

## Parameters

| Key | Type and range | Effect |
| --- | --- | --- |
| `camera[].axis_x`, `axis_y`, `axis_z` | `[x, y, z]`, each -32768 to 32767 | Orientation of the camera: the screen right, screen down, and view direction vectors in field axes, in units of 1/4096 (4096 = 1.0). They should be at right angles and of length 4096. |
| `camera[].position` | `[x, y, z]`, each -2147483648 to 2147483647 | Camera position, in field units, as a view-space offset: a point `p` lands at `axis · p + position` before projection. |
| `camera[].screen_offset` | `[x, y]`, each -32768 to 32767 | Shifts the view, in screen pixels. Every stock field uses `[0, 0]`. |
| `camera[].focal_length` | -32768 to 32767 | Zoom. A larger value narrows the view and enlarges the models: the vertical view angle is `2 * atan(224 / (2 * focal_length))`. |

A field point `p` appears on screen at:

```text
v = (axis_x · p, axis_y · p, axis_z · p) / 4096 + position
screen_x = 160 + focal_length * v.x / v.z
screen_y = 120 + focal_length * v.y / v.z
```

(screen coordinates of the 320 by 240 logical screen, before scrolling).

## Invariants

- At least one `[[camera]]` record. The game uses only the first; one stock
  field (`blin64`) has a second, identical record.
- Changing the camera without a matching background makes models float off
  the floor or slide against the picture.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``` `camera.toml` needs at least one `[[camera]]` record ``` | No record |

## Rebuild

Each native record stores an unused word, which the compiler writes as a copy
of `axis_z[2]`, as every stock record has it. Stock files rebuild identical.

## Sources

- `test2/src/asset/field/camera.rs`
