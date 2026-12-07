# Field and world animation: `<stem>.anim`

An animation is a clip of joint rotations and root motion for a field or
world model. Each frame poses the [skeleton](skeleton.md). Battle models use
[motions](../battle/motion.md) instead.

## Location

| Catalog path | Native file |
| --- | --- |
| `animations/field/<stem>.anim` | `<stem>.a` in `field/char.lgp` |
| `animations/world/<model>/<stem>.anim` | World model animation |

Field `models.toml` files and world models refer to animations by `<stem>`.

## Example

```text
anim 1
joints 21
frame 0
root 0.0 0.0 0.0 0.0 13.535284 0.077069275
joint 0 270.0 0.0 0.0
joint 1 351.5625 0.0 0.0
```

## Structure

`anim 1`, then `joints n`, an optional `rotation_order`, and the frames.
Each frame is `frame n`, a `root` line, and a `joint` line for each joint
from 0 to `joints - 1`.

## Records

| Record | Range | Effect |
| --- | --- | --- |
| `joints n` | 0 to `0xFFFFFFFF` | Number of joint channels in each frame. Channel n rotates the n-th joint of the skeleton. 0 gives a clip with root motion only. |
| `rotation_order a b c` | Each 0 to 255; axis IDs 0 X, 1 Y, 2 Z; default `1 0 2` | Order in which the three angles of a rotation apply. Every stock clip uses Y, then X, then Z. The compiler accepts other bytes, but only a permutation of 0, 1, 2 names three axes. |
| `frame n` | Frame number, from 0 in order | Starts a frame. The clip has as many frames as `frame` records; scripts set which frames play and how fast. |
| `root rx ry rz tx ty tz` | Floats | Rotation of the whole model in degrees, and its offset in model units (before the model scale). |
| `joint n rx ry rz` | Floats | Rotation of joint n relative to its parent, in degrees. |

Numbers use the shortest decimal form of the 32-bit float. A NaN is written
`nan:<hex bits>` (for example `nan:ffffffff`); one stock clip, `fghe`, has
them.

## Invariants

- The first line is `anim 1`.
- Frames are numbered from 0 without gaps, and each frame has exactly
  `joints` joint lines in order.
- The skeleton that plays the clip should have as many joints as the clip
  has channels. Stock data has clips with more and fewer channels than their
  skeletons; see [skeleton invariants](skeleton.md#invariants).
- The effect of a NaN value in the game is not known. Do not write NaN in
  new clips.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the file needs the header `anim 1` `` | Missing or other header |
| `` `joints N` needs a count `` | Count is not an integer |
| `` `rotation_order` needs three axis IDs `` | Not three integers of 0 to 255 |
| `frame N needs the number M` | Frames out of order or with a gap |
| `frame N has J joints instead of K` | A frame with too few or too many joint lines |
| `the last frame has J joints instead of K` | The same for the last frame |
| `` `root` needs six numbers inside a frame `` | Wrong value count, or `root` before the first `frame` |
| `` `joint n` needs the next joint number and three numbers inside a frame `` | Joint out of order, wrong value count, or outside a frame |
| ``unknown record `X` `` | Any other record |

## Rebuild

The two frame memory addresses that the exporter saved in the header compile
to 0; the game replaces them at load. Everything else rebuilds identical.

## Sources

- `test2/src/asset/model/animation.rs`
