# Battle motion: `clips/anim_<n>.motion`

A motion is a clip of poses for a [battle model](model.md): the root
position and the rotation of every joint, frame by frame. Actor streams
play motions by slot number (`motion(clip=anim_12)`).

## Location

| Catalog path | Native file |
| --- | --- |
| `models/battle/<model>/clips/anim_<n>.motion` | Record `n` of the motion bank `xxda` (or `<name>.a00`) |
| `limits/<stem>/clips/anim_<n>.motion` | Record `n` of the Limit motion bank `<stem>.a00` in `battle/magic.lgp` |

Slots from `base_motions` (in `skeleton.toml`) on are the additional slots.
Party models play clips 44 to 51 from the Limit bank of the character.

## Example

```text
motion 1
joints 49
precision 0
frame 0
root 29 -1154 78
joint 0 -7 -3 2
joint 1 864 50 0
```

## Records

| Record | Range | Effect |
| --- | --- | --- |
| `joints n` | 1 to 49 | Joints with a rotation in each frame, the root included: `joint 0` is the root rotation, `joint 1` the first skeleton joint. It should equal the skeleton's joint count plus 1. |
| `precision n` | 0 to 12 | Every angle is a multiple of `1 << n`. Lower precision makes smaller files; the angles must fit it. |
| `frame n` | From 0 in order | Starts a frame. The clip plays its frames in order. |
| `root x y z` | Integers | Position of the model root for the frame, in model units. The game applies Y with the opposite sign; the file keeps the stored sign. |
| `joint n x y z` | Integers | Rotation of joint `n` around X, Y, and Z, with 4096 (`0x1000`) per full turn. Values are the game's running 16-bit sums and can exceed one turn. |
| `placeholder 0xnnnn` | 0 to 65535 | The clip has no poses of its own (four bytes in the bank). Playing it shows the pose that the bits after the previous clip give (see `tail`). |

### Encoding records

These records keep the stock bit stream so that banks rebuild byte for
byte. They do not change the poses; new clips can leave them out.

| Record | Default | Content |
| --- | --- | --- |
| `byte_limit n` | The bytes that the frames use, rounded up | Stop threshold of the stream, in bytes |
| `payload_length n` | `5 + byte_limit` rounded up to a multiple of 4 | Payload size in bytes |
| `mode7 frame joint axis` | None | The delta of that rotation uses the long form although a shorter one holds it |
| `tail bit...` | None | Stream bit positions after the last frame that are 1. A following placeholder clip reads them as its pose, so they change that clip. |

## Invariants

- The first line is `motion 1`.
- Frames are numbered from 0 in order, and each frame has a `root` line and
  `joints` joint lines in order.
- Every angle is a multiple of `1 << precision`.
- At most 49 joints including the root, at most 200 frames per clip, and a
  stream of at most 12,570 bytes.
- The last frame can read bytes after its record; the compiler reports a
  clip whose poses change because those bytes changed.
- The bank holds `base_motions` plus the additional clips; slots start at 0
  without gaps.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the file needs the header `motion 1` `` | Missing or other header |
| `` `...` is not a valid motion record `` | Unknown record or a value out of range |
| A message about a frame whose poses change | The final frame reads bytes that differ from the stock bytes |

## Rebuild

The compiler writes the frame count into the first payload word and zeros
after the last frame (apart from the `tail` bits). Stock banks with other
leftover bytes rebuild normalized; no record reads those bytes.

## Unknowns

- The frame rate of battle motions.

## Sources

- `test2/src/asset/battle_model/clip.rs`
