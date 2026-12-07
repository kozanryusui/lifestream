# A Animation Format

**Extension:** `.a`
**Type:** Binary
**Byte order:** Little-endian

## Overview

A (Animation) files contain skeletal animation data for field models. Each file stores a sequence of keyframes. Every frame provides a root joint translation and rotation, plus one rotation per articulated joint in the skeleton.

Animation files are stored inside [LGP](lgp.md) archives alongside model data. They are referenced by name from the [FLD model section](fld.md#section-2-model), which lists animation filenames (without extension) for each model. The joint count in the animation must match the skeleton defined in the corresponding [HRC](hrc.md) file.

Field model animations play at **30 frames per second**.

## File Structure

```
+------------------------------+
| Header (36 bytes)            |
+------------------------------+
| Frame 0 (24 + 12*J bytes)   |
+------------------------------+
| Frame 1                      |
+------------------------------+
| ...                          |
+------------------------------+
| Frame N-1                    |
+------------------------------+
```

Where `J` is the joint count and `N` is the frame count.

## Header (36 bytes)

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | `u32 LE` | Version | File format version (observed value: varies) |
| 0x04 | 4 | `u32 LE` | Frame Count | Number of animation frames |
| 0x08 | 4 | `u32 LE` | Joint Count | Number of articulated joints per frame (excluding the implicit root) |
| 0x0C | 3 | `u8[3]` | Rotation Order | Three axis indices defining Euler rotation application order |
| 0x0F | 1 | `u8` | Padding | Unused |
| 0x10 | 20 | `u8[20]` | Reserved | Unknown/reserved (5 x `u32 LE`, unused) |

### Rotation Order

The three bytes at offset 0x0C define the order in which Euler angle axes are applied. Each byte is an axis index:

| Value | Axis |
|-------|------|
| 0 | X |
| 1 | Y |
| 2 | Z |

For example, `[0, 1, 2]` means apply X rotation first, then Y, then Z. This order applies to all rotations in every frame of this file.

## Frame (24 + 12 * Joint Count bytes)

Each frame is laid out as:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 12 | Rotation f32 | Root Joint Rotation | Euler angles (degrees) for the root joint |
| 0x0C | 12 | Vector3 f32 | Root Joint Translation | XYZ position offset for the root joint |
| 0x18 | 12 * J | Rotation f32[J] | Joint Rotations | Euler angles (degrees) for each articulated joint |

See [Index - Common Compound Types](index.md#common-compound-types) for Rotation f32 and Vector3 f32 definitions.

### Root Joint

The root joint represents the entire model's position and orientation in field space. Its rotation and translation are applied before any joint-local transforms.

### Joint Rotations

One Rotation f32 per articulated joint, in the same order as the joints appear in the [HRC](hrc.md) file. The rotation order from the file header determines how the three Euler angles are composed into a final orientation.

## Quirks and Notes

- **Rotation order is per-file:** Different animation files for the same model may use different rotation orders. Always read the order from the header.
- **Coordinate system conversion:** The original game's coordinate system differs from modern engines. The Lifestream engine inverts Y and Z coordinates and applies a 90-degree rotation on X and Z axes to convert from the FF7 coordinate system to Bevy's coordinate system.
- **Euler-to-quaternion conversion:** When converting Euler angles to quaternions, the rotation order must be respected. The angles are in degrees, not radians.
- **Joint count mismatch:** The animation's joint count should match the skeleton's joint count. If they differ, the extra rotations are unused or the missing ones default to identity.

## Cross-References

- [FLD](fld.md#section-2-model) -- model section lists animation filenames
- [HRC](hrc.md) -- skeleton defining the joints these rotations apply to
- [Index - Common Compound Types](index.md#common-compound-types) -- Rotation f32, Vector3 f32 definitions

## Source Code

- Parser: [crates/lifestream-formats/src/a.rs](../../crates/lifestream-formats/src/a.rs)
- Engine usage: [crates/lifestream-field/src/field/model/animation.rs](../../crates/lifestream-field/src/model/animation.rs)
