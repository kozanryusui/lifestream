# World models and textures

The 3D models of the world map (the party leaders, chocobos, vehicles,
WEAPONs, places such as the Gold Saucer) and the world map textures
(terrain, animated water, sky, map, radar).

## Location

| Catalog path | Content | Native file in `wm/world_us.lgp` |
| --- | --- | --- |
| `models/world/<model>/model.toml` | The skeleton's archive name | |
| `models/world/<model>/skeleton.toml` | [Skeleton](../common/skeleton.md) | `.hrc` |
| `models/world/<model>/parts/<part>.toml`, `.mesh` | [Part descriptor](../common/rsd.md) and [mesh](../common/mesh.md) | `.rsd`, `.p` |
| `animations/world/<model>/<stem>.anim` | [Animations](../common/animation.md) | `.a` |
| `textures/world/<stem>.toml`, `.png` | [Textures](../common/texture.md) | `.tex` |

`<model>` is the name in the game's world model list (`cloud`, `tifa`,
`cid`, `choko`, `buggy`, `highwind`, `ruby`, ...).

## `model.toml`

```toml
schema_version = 1
native = "cqc"
```

| Key | Effect |
| --- | --- |
| `native` | Archive name of the skeleton without `.hrc`. The game's world model list names the skeleton, so `native` must stay the stock name of that model. |

The executable holds the rest of each world model's setup: its skeleton
name, its size, and its animation list. The model size is
`max(scale / 512, 1) * 15.2` with the stock scale of the model (512 for
the party leaders). A world model plays its animations by position in the
game's list for that model, so the clip files keep their stock names.

## Textures

`textures/world/` holds every texture of the world map:

| Textures | Use |
| --- | --- |
| Terrain textures | Each map has a fixed texture list (282 for the surface map, 8 underwater, 4 for the glacier); terrain triangles select an entry by number. The comments of the terrain files name the textures. |
| Animation frames (`wa1` to `wa8`, `fall1` to `fall8`, ...) | The frames of the [texture animations](texture_animation.md) |
| `midlmap`, `midlmap2`, `radar`, `map`, `shadow`, `dfx`, `midg`, `wm_kumo`, `meteo`, `snow4`, `snow5` | Map overlays, the radar, shadows, effects, clouds, Meteor, and snow |

Terrain textures draw without blending: alpha 0 makes a pixel cut out, not
transparent.

## Invariants

- Keep the stock skeleton, clip, and texture names; the executable requests
  them by name.
- A clip needs as many joint channels as the skeleton has joints.

## Rebuild

The memory addresses that the exporter saved in meshes, textures, and
animations compile to 0; the game replaces them at load. Everything else
rebuilds identical.

## Sources

- `test2/src/asset/world_map.rs`, `test2/src/asset/model.rs`
