# World texture animation: `world/texture_animation/`

The animated terrain textures of the world map: water, waterfalls, and
similar surfaces cycle through frames. This file gives each animation its
frame count and speed.

## Location

| Catalog path | Native file |
| --- | --- |
| `world/texture_animation/animation.toml`, `<frame>.png` | `wm/wm.ta` |

The frames that the PC game shows are the textures in `textures/world/`
(such as `wa1` to `wa8`). The PNGs of this folder are the older
PlayStation frames; the PC game does not show them.

## Example

```toml
schema_version = 1

event_directory = [
    [0, 0], [0, 26], [1, 1], ...
]

[[sequence]] # surface texture 264, wa1.tex to wa8.tex
divisor = 25
vram = [400, 256]
frames = ["wa1", "wa2", "wa3", "wa4", "wa5", "wa6", "wa7", "wa8"]
```

## Parameters

`[[sequence]]` tables, one per animation, in the fixed order of the game's
animation list (22 in stock data). The comment names the terrain texture.

| Key | Type and range | Effect |
| --- | --- | --- |
| `divisor` | 0 to 255 | Time per frame, in ticks of the world map timer. A larger value slows the animation. |
| `frames` | 1 to 255 PNG stems | The number of entries is the frame count of the animation: the game cycles through that many frames of the texture. The PNGs themselves (32 by 32 pixels, 4-bit gray indexes) have no effect on PC. |
| `vram` | `[x, y]` | PlayStation frame buffer target. No effect on PC. |

`event_directory` (list of `[key, word]`, each 0 to 65535) is a copy of the
first records of `wm0.ev` that the file ends with. No effect.

## Invariants

- The sequence order matches the game's animation list; changing the order
  gives animations the wrong frame counts and speeds.
- The frame count should match the number of TEX frames of the texture.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `frames` needs 1 to 255 PNG stems `` | Empty or too long |
| `` `event_directory` needs `[key, word]` records of integers from 0 to 65535 `` | Bad directory |

## Rebuild

Identical.

## Unknowns

- The rate of the world map timer that `divisor` counts.

## Sources

- `test2/src/asset/world_map/animation.rs`
