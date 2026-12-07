# RSD Resource Descriptor Format

**Extension:** `.rsd`
**Type:** Text (key=value)
**Encoding:** ASCII

## Overview

RSD (Resource Descriptor) files link a skeleton joint to its mesh geometry and textures. Each RSD file references a [P](p.md) polygon file for the mesh, a material file, a group file, and zero or more [TEX](tex.md) texture files.

RSD files are stored inside [LGP](lgp.md) archives alongside the model data they reference. They are loaded through the [HRC](hrc.md) skeleton file, which lists RSD filenames for each joint.

The loading chain for a complete field model is:

```
FLD model section --> HRC (skeleton) --> RSD (resource) --> P (mesh) + TEX (texture)
```

## File Structure

An RSD file is plain ASCII text with one assignment per line. Each line has the format:

```
<value>=<key>
```

Note: the value comes **before** the equals sign and the key comes **after** it. This is the reverse of typical key=value conventions.

### Required Fields

| Key | Description |
|-----|-------------|
| `PLY` | Name of the [P](p.md) polygon file (without extension) |
| `MAT` | Name of the material file (without extension) |
| `GRP` | Name of the group file (without extension) |
| `NTEX` | Number of textures (ASCII decimal integer) |

### Texture Entries

For each texture, an indexed entry:

```
<texture_name>=TEX[<index>]
```

Where `<index>` is a zero-based integer and `<texture_name>` is the [TEX](tex.md) filename (without extension). The texture name is stored in lowercase.

## Example

```
PLY=aaba
MAT=aaba
GRP=aaba
NTEX=3
TEX[0]=cloud01
TEX[1]=cloud02
TEX[2]=cloud03
```

This descriptor references:
- Polygon mesh: `aaba.p`
- Material: `aaba.mat`
- Group: `aaba.grp`
- Three textures: `cloud01.tex`, `cloud02.tex`, `cloud03.tex`

## Quirks and Notes

- **File extension in values:** The PLY, MAT, GRP, and TEXT values do not include their file extension (e.g. `aaba.p`), so the consumer must append them when building the actual file path.

## Cross-References

- [HRC](hrc.md) -- skeleton files list RSD references for each joint
- [P](p.md) -- polygon mesh file referenced by the `PLY` field
- [TEX](tex.md) -- texture files referenced by `TEX[N]` entries
- [FLD](fld.md#section-2-model) -- field model section references HRC files that lead to RSDs

## Source Code

- Parser: [crates/lifestream-formats/src/rsd.rs](../../crates/lifestream-formats/src/rsd.rs)
- Engine usage: [crates/lifestream-field/src/field/model/mod.rs](../../crates/lifestream-field/src/model/mod.rs)
