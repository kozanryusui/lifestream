# Part descriptor: `<part>.toml` and `.rsd`

A part descriptor joins a [mesh](mesh.md) with the textures that its groups
use. Field and world model parts and the effect models have one.

## Location

| Catalog path | Native file |
| --- | --- |
| `models/field/<model>/parts/<part>.toml`, `parts/field/<stem>.toml` | `.rsd` member of `field/char.lgp` |
| `models/world/<model>/parts/<part>.toml` | World model `.rsd` |
| `effects/**/<stem>.rsd` | `.rsd` member of `magic.lgp`, kept as native text |

## Example

```toml
schema_version = 1
native = "hlff"
mesh = "hlga"
textures = ["hlgd", "@aaba"]
```

## Parameters

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `native` | String | Required | Name of the descriptor in the archive. The skeleton refers to the part through this name. |
| `mesh` | String | Required | Name of the mesh in the archive. The mesh itself is `<part>.mesh` next to this file. |
| `textures` | List of strings | Required | The texture slots, in order. A mesh group with `texture = n` draws slot n. A name is a texture in the model's `textures/` folder; `@<stem>` is a texture in the shared folder (`textures/field/`). An empty list suits meshes without textured groups. |

### Text layout keys

No effect in the game; they keep stock files byte for byte.

| Key | Default | Content |
| --- | --- | --- |
| `creator_comment` | None | Comment line after the version line; it starts with `#` |
| `texture_comment` | None | Comment line before the texture count; it starts with `#` |
| `file.final_newline` | `true` | The last line has a line ending |

## Invariants

- Each texture name exists in the model's `textures/` folder or, with `@`,
  in the shared folder.
- The mesh's textured groups use slots that the list has.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `textures` needs a list of texture names `` | Missing or not a list |
| `` `<key>` needs a line that starts with `#` `` | A comment key without `#` |

## Effect `.rsd` files

The `.rsd` files of `effects/` keep the native text:

```text
@RSD940102
PLY=STOME_1.PLY
MAT=STOME_1.MAT
GRP=STOME_1.GRP
NTEX=1
TEX[0]=STONE.TIM
```

`PLY=` names the mesh: the game replaces the last extension with `.p`.
`MAT=` and `GRP=` repeat the mesh name. `NTEX=` is the texture count, and
each `TEX[n]=` names slot n: the game replaces the last extension with
`.tex`. Lines that start with `#` are comments. The compiler
warns when a name has no member in the compiled archive.

## Rebuild

The compiler writes `@RSD940102`, the `PLY=`, `MAT=`, and `GRP=` lines with
the uppercase mesh name, `NTEX=`, and a `TEX[n]=` line per slot with CR LF
line ends. Stock files rebuild identical.

## Sources

- `test2/src/asset/model/part.rs`, `test2/src/asset/battle_effect.rs`
