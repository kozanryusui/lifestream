# Field models: `models.toml`

The 3D models that a field can show: their skeleton, size, lighting, and
animations. Field scripts bind entities to these models by name.

## Location

| Catalog path | Native file |
| --- | --- |
| `fields/<field>/models.toml` | Section 2 of the field file in `field/flevel.lgp` |

## Example

```toml
schema_version = 1

[[model]]
name = "main_n_cloud"
label = "md1stinmain_n_cloud.char"
hrc = "AAAA.HRC"
category = "player"
scale = 512
ambient = [87, 84, 85]

[[model.light]]
color = [147, 144, 145]
position = [-83, -2098, 3533]

[[model.light]]
color = [108, 103, 103]
position = [1536, -2443, -2910]

[[model.light]]
color = [77, 77, 77]
position = [-2954, -1463, -2457]

[[model.animation]]
name = "ACFE.aki"
speed_factor = 1
```

## Structure

`[[model]]` tables in model order, each with three `[[model.light]]` tables
and its `[[model.animation]]` tables. The model order is the model number
that scripts use.

## Parameters

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `global_scale` | 0 to 65535 | 512 | No effect; the game uses the per-model `scale`. |
| `model[].name` | Script name | Required | Name of the model in the field scripts (`model.bind(model=main_n_cloud)`). |
| `model[].label` | Up to 255 bytes of UTF-8 | Required | Label of the original tool. No effect in the game. |
| `model[].hrc` | Up to 8 ASCII characters | Required | Skeleton file in `field/char.lgp`, such as `AAAA.HRC`. Letter case has no effect on the lookup. The skeleton is the [field model](model.md) whose `native` stem matches. |
| `model[].category` | `player` or `npc` | Required | Model class. No effect is known. |
| `model[].scale` | 0 to 9999 | Required | Model size, `scale / 4096 * 30.4309` model-to-field units. It scales the bone lengths and the root motion of the animations, so a larger value gives a larger model that also moves farther per step. Most stock models use 512. Values above 4096 are replaced by a per-map value (see Invariants). |
| `model[].ambient` | `[r, g, b]`, each 0 to 255 | Required | Ambient light. It brightens every side of the model by `value / 255` and is the darkest that a lit side can get. |
| `model[].light[].color` | `[r, g, b]`, each 0 to 255 | Required | Color and strength of a directional light. 255 is full strength. |
| `model[].light[].position` | `[x, y, z]`, each -32768 to 32767 | Required | Direction from which the light shines, in units of 1/4096, in model axes (Y down). The lights turn with the model, so its lit side stays the same when it turns. |
| `model[].animation[].name` | String | Required | Animation that the model can play. The game loads `<text before the first dot>.a` from `field/char.lgp` ([animation](../common/animation.md)). Scripts select animations by their position in this list (`anim_0`, `anim_1`, ...). |
| `model[].animation[].speed_factor` | 0 to 65535 | Required | Stored speed of the animation. The game keeps only the low byte. No effect is known. |

A lit vertex gets `vertex color * (ambient / 255 + sum of the light colors that face it)`,
clamped to 255.

## Invariants

- At most 18 models, and at most 63 animations per model.
- Exactly three `[[model.light]]` tables per model.
- Model names are unique; scripts refer to them.
- `scale` above 4096: the game replaces the value with an entry of a
  per-map table. Only `rootmap` (5120) keeps its value; in `bugin1b` the
  stored 5120 becomes 4096. Do not use values above 4096.
- A script plays animation `anim_n` only when the model has an n-th
  animation.

## Diagnostics

| Message | Cause |
| --- | --- |
| `the game supports at most 18 models` | More than 18 `[[model]]` tables |
| `` `label` has more than 255 bytes `` | Label too long |
| `` `hrc` needs a name of at most 8 ASCII characters `` | Skeleton name too long or not ASCII |
| ``a model needs three `[[model.light]]` records`` | Other light count |
| `a model has at most 63 animations` | More than 63 `[[model.animation]]` tables |

## Rebuild

Identical.

## Unknowns

- The effect of `category` and `speed_factor`.

## Sources

- `test2/src/asset/field/models.rs`
