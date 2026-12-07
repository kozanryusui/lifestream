# HRC Skeleton Format

**Extension:** `.hrc`
**Type:** Text (line-based)
**Encoding:** ASCII

## Overview

HRC (Hierarchy) files define the skeleton structure of a field model. Each file describes a tree of joints with parent-child relationships, bone lengths, and references to [RSD](rsd.md) resource descriptors that attach mesh and texture data to each joint.

HRC files are stored inside [LGP](lgp.md) archives (typically `char.lgp` or field-specific archives). They are referenced by name from the [FLD model section](fld.md#section-2-model), which specifies the HRC filename (without extension) for each field model.

The loading chain for a complete field model is:

```
FLD model section --> HRC (skeleton) --> RSD (resource) --> P (mesh) + TEX (texture)
```

## File Structure

An HRC file is plain ASCII text. Lines are separated by newlines. The file contains:

1. A header line starting with `:SKELETON`
2. A sequence of joint definitions (4 lines each)

Blank lines and lines starting with `#` are ignored (comments).

### Header Line

```
:SKELETON <name>
```

The text after `:SKELETON ` is the model name (informational only, not used for file lookups).

### Joint Definitions

Each joint is defined by exactly 4 consecutive non-empty, non-comment lines:

| Line | Content | Description |
|------|---------|-------------|
| 1 | Joint name | Unique identifier for this joint (e.g. `hip`, `chest`, `head`) |
| 2 | Parent name | Name of the parent joint, or `root` for top-level joints |
| 3 | Bone length | Floating-point number: distance from this joint to its child along the Z axis |
| 4 | RSD count + names | Number of [RSD](rsd.md) files, followed by their names (space-separated, without extension) |

The 4-line cycle repeats for every joint in the skeleton.

### RSD Line Format

The fourth line of each joint has the format:

```
<count> <rsd_name_1> <rsd_name_2> ...
```

Where `<count>` is the number of RSD references. If `<count>` is 0, no RSD names follow. Each RSD name is the base filename (without the `.rsd` extension).

## Example

```
:SKELETON Cloud
hip
root
5.0
1 aaba
chest
hip
10.0
2 aabb aabc
head
chest
8.0
0
```

This defines three joints:
- `hip`: parent is root, bone length 5.0, one RSD file (`aaba.rsd`)
- `chest`: parent is `hip`, bone length 10.0, two RSD files (`aabb.rsd`, `aabc.rsd`)
- `head`: parent is `chest`, bone length 8.0, no attached meshes

## Implicit Root Joint

The file does not contain an explicit root joint. Consumers must create an implicit root joint at position (0, 0, 0) with no parent. All joints with parent name `root` are children of this implicit joint.

## Joint Hierarchy Resolution

After parsing, the parent names must be resolved to indices. For each joint:
- If the parent name is `root`, the parent is the implicit root joint.
- Otherwise, find the joint with the matching name and use its index as the parent.

The parser builds a name-to-index map and resolves all parent references in a second pass.

## Quirks and Notes

- **Root joint is implicit:** The root joint does not appear in the file. It must be created by the parser/consumer as a joint at the origin.
- **Bone length direction:** Child joints are offset from their parent along the Z axis by the parent's bone length.
- **Name matching:** Joint name lookups are case-sensitive in the parsed data.
- **File extensions:** The HRC file references RSD files without the `.rsd` extension. The consumer must append it.

## Cross-References

- [FLD](fld.md#section-2-model) -- model section references HRC files by name
- [RSD](rsd.md) -- resource descriptors referenced by HRC joints
- [A](a.md) -- animation files provide per-joint rotations matching the HRC skeleton
- [P](p.md) -- mesh geometry loaded via RSD references
- [TEX](tex.md) -- textures loaded via RSD references

## Source Code

- Parser: [crates/lifestream-formats/src/hrc.rs](../../crates/lifestream-formats/src/hrc/mod.rs)
- Engine usage: [crates/lifestream-field/src/field/model/mod.rs](../../crates/lifestream-field/src/model/mod.rs)
