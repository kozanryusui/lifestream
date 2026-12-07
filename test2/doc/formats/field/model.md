# Field model: `models/field/<model>/`

A field model: a skeleton with its parts and textures. Fields show it
through [`models.toml`](models.md), whose `hrc` names the skeleton.

## Location

| Catalog path | Content | Native file |
| --- | --- | --- |
| `models/field/<model>/model.toml` | The skeleton's archive name | |
| `models/field/<model>/skeleton.toml` | [Skeleton](../common/skeleton.md) | `<native>.hrc` in `field/char.lgp` |
| `models/field/<model>/parts/<part>.toml`, `.mesh` | [Part descriptor](../common/rsd.md) and [mesh](../common/mesh.md) | `.rsd` and `.p` members |
| `models/field/<model>/textures/<stem>.toml`, `.png` | [Textures](../common/texture.md) that only this model uses | `.tex` members |
| `parts/field/<stem>.toml`, `.mesh` | Parts that several models share | |
| `textures/field/<stem>.toml`, `.png` | Textures that several models share, or that no part uses | |
| `textures/flevel/<stem>.toml`, `.png` | Textures of `field/flevel.lgp`: facial textures, helper atlases, splash frames | `.tex` members of `field/flevel.lgp` |
| `animations/field/<stem>.anim` | [Animations](../common/animation.md) | `.a` members |

## Example

```toml
schema_version = 1
native = "hlfc"
```

## Parameters

| Key | Type | Effect |
| --- | --- | --- |
| `native` | String | Archive name of the skeleton without `.hrc`. A field model in `models.toml` whose `hrc` is `<native>.HRC` (any letter case) uses this model. |

## Naming

The decompiler names the folder after the most common model label of the
fields that use the skeleton, without the field name prefix and `.char`.
Colliding names get `__<native>`. A part is named after its joint, with
`_<n>` when the joint has several parts. Textures and animations keep their
archive names. Folder names have no effect in the game; `native` and the
archive names do.

## Invariants

- Each `native` is unique.
- Every part, texture, and animation that a skeleton, part, or
  `models.toml` names exists in the catalog.

## Rebuild

The memory addresses that the exporter saved in meshes, textures, and
animations compile to 0; the game replaces them at load. Everything else
rebuilds identical.

## Sources

- `test2/src/asset/model.rs`
