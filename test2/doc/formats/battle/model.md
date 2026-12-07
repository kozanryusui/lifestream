# Battle model: `models/battle/<model>/`

A battle model: an enemy, a party member, or a model that effects load
(summons, the Knights of the Round). The folder holds its identity and
battle settings, its joint tree, meshes, weapons, textures, and motions.
The [actor streams](../../languages/ACTOR.md) in `actor.basm` play the
motions.

## Location

| Catalog path | Content | Native member (package `xx` of `battle/battle.lgp`) |
| --- | --- | --- |
| `model.toml` | Identity and `[battle]` settings | `xxab` header (settings), package name (identity) |
| `skeleton.toml` | Joint forest and base motion count | `xxaa` descriptor |
| `parts/p<nn>.mesh` | [Mesh](../common/mesh.md) of joint `nn` | `xxam` on |
| `weapons/w<nn>.mesh` | Weapon mesh `nn`, 0 to 15 | `xxck` on |
| `textures/t<nn>.toml`, `.png` | [Texture](../common/texture.md) `nn` | `xxac` on |
| `clips/anim_<n>.motion` | [Motion](motion.md) slot `n` | `xxda` motion bank |
| `actor.basm` | Action and render streams | `xxab` |

Effect models and the Knights come from `battle/magic.lgp` (members
`<name>.d`, `.b`, `.tnn`, `.pnn`, `.a00`).

## `model.toml`

```toml
kind = "enemy"
id = 33

[battle]
extent = 1000
disappearance = 17
attachment_points = [3, 0, 0, 0, 0, 0, 28, 10, 3, 3, 4, 48, 46, 44, 42, 0]
pointer_y = -1550
unused_y = -1880
status_y = -3130

[battle.shadow]
scale = [1.26953125, 1.26953125]
offset = 0

[battle.camera]
factors = [2.5, 1.5, 2.5]
height = 0
anchors = [
    { eye = [-8904, -4103, 7317], focus = [0, -817, 0] },
    { eye = [903, -1159, 9182], focus = [0, -705, 0] },
]
```

### Identity

| `kind` | `id` | Models |
| --- | --- | --- |
| `"enemy"` | 0 to 459 | Enemy models (stock: 0 to 369; packages 370 to 459 are stages); the enemy record with the same ID uses this model |
| `"party"` | 460 to 480 | Party members, Frog, and Vincent's forms |
| `"effect"` | One of the 23 effect model names, such as `"bahamdat"` | Models that effects load by name |
| `"knight"` | 1 to 13 | Knights of the Round models; they have no actor streams |

The compiler derives the file names from `kind` and `id`. The folder name
has no effect.

### `[battle]`

Enemy and party models have this section; effect models and Knights do not.
Units are battle units (native model axes, Y down: negative Y is up).

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `extent` | -32768 to 32767 | Required | Distance that attackers keep when they run up to the model, and the size that effects use for it. |
| `disappearance` | 0 to 63 | Required | How the enemy disappears when it is defeated; the modes are those of the actor command `appearance`. |
| `attachment_points` | 16 integers, 0 to 127 | Required | The model joint of each point number: `point=N` in actor streams and camera programs uses entry N (hit sparks, weapon trails, camera targets). |
| `pointer_y` | -32768 to 32767 | Required | Height of the turning pointer above a party member whose command window is open, or above an enemy that Manipulate controls. The pointer follows the model along X and Z only. Enemies also show the Sleep and Silence icons and the Death Sentence and Numb countdowns at `pointer_y - 900`. |
| `unused_y` | -32768 to 32767 | Required | No effect. |
| `status_y` | -32768 to 32767 | Required | Height of the Sleep and Silence icons and the Death Sentence and Numb countdowns of a party member. Enemies do not use it. |
| `class` | 0 to 65535 | 0 | An enemy with a class other than 0 keeps its facing when hit. A party model with class 0 draws weapon 15 (Ultima Weapon) with a color that changes with HP. A party model with class 33, 101, or 158 also gets the drawing exceptions of the enemy with that ID; no stock model does this. Other values have no effect. |
| `keeps_facing` | Boolean | `false` | `true`: the model keeps its facing when an action hits it; otherwise it turns toward the attacker. |
| `draws_weapon` | Boolean | `false` | `true`: the model draws a weapon (the equipped weapon of a party member, weapon 0 of an enemy). |
| `shadow.scale` | `[x, z]`, multiples of 1/4096 | Required | Shadow width along X and Z; 1.0 is the base size. |
| `shadow.offset` | -32768 to 32767 | Required unless `at_origin` | Shadow shift along Z. |
| `shadow.at_origin` | Boolean | `false` | `true`: the shadow stays at the center of the battle instead of under the model. |
| `camera.factors` | `[x, y, z]`, multiples of 1/256 | Required | How much camera offsets grow with the model's size along each axis. |
| `camera.height` | -32768 to 32767 | Required | Height added to the camera focus. |
| `camera.anchors` | Two `{ eye, focus }`, each `[x, y, z]` in -32768 to 32767 | Required | Camera positions relative to the model, for `move(to=anchor(S))` in camera programs. |

## `skeleton.toml`

```toml
schema_version = 1
base_motions = 55
joints = [
    { parent = -1, length = -1099.0 },
    { parent = 0, length = -887.0 },
]
```

| Key | Type and range | Effect |
| --- | --- | --- |
| `base_motions` | 0 or more | Number of motion slots in the model's own bank. Clips from this slot on are the additional slots, such as the weapon motions of party models. |
| `joints` | List of `{ parent, length }` | The joints in order. `parent` is -1 for a root or the index of an earlier joint; a model can have several roots. `length` (float, model units) places the joint's children along its local Z axis: a child sits at the parent's length. Stock lengths are negative or zero. Joint `nn` carries `parts/p<nn>.mesh` when that file exists. |

## Parts, weapons, and textures

- `parts/p<nn>.mesh`: the mesh of joint `nn`. A joint without a file has no
  geometry. A mesh's group `texture` selects texture `t<nn>` of the package.
- `weapons/w<nn>.mesh`: weapon meshes 0 to 15. The equipped weapon selects
  the mesh for party members; enemies use weapon 0.
- `textures/t<nn>`: textures 0 to 9 for `battle.lgp` packages (0 to 99 for
  `magic.lgp`).

## Invariants

- Each parent is -1 or an earlier joint.
- At most 49 motion joints including the root, so at most 48 joints.
- Numbered files start at 0 without gaps; parts follow the joints and may
  be missing.
- The motion count is `base_motions` plus the additional clips. Party clips
  44 to 51 come from the Limit bank of the character
  ([motion](motion.md)).
- The compiler warns when `actor.basm` plays a clip that the package does
  not have.
- Effect models have no `[battle]` section. Their header has 24 bytes that
  the game never reads; the compiler writes the stock values for each effect
  model name. The game loads effect models by name, so `id` must be one of
  the 23 names, and compiling fails when one of them has no folder.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``` `joints` needs a list of `{ parent, length }` ``` | Other shape |
| ``an enemy model needs `id` from 0 to 459``, ``a party model needs `id` from 460 to 480``, ``an effect model needs `id` set to one of ...`` | `kind` and `id` do not match |
| `` `<key>` needs an integer from MIN to MAX `` | A `[battle]` value out of range |
| `` `<key>` needs `true` or `false` `` | A switch of another type |
| `` `<key>` needs N integers from MIN to MAX `` | A list of the wrong length or range |

## Rebuild

The descriptor's joint address and the memory addresses that the exporter
saved in meshes and textures compile to 0; the game replaces them at load.
Everything else rebuilds identical.

## Sources

- `test2/src/asset/battle_model.rs`, `test2/src/asset/battle_model/skeleton.rs`, `test2/src/lang/actor/settings.rs`
