# Formation: `battle/formations/formation<M>/formation.toml`

A formation is one battle setup: the arena, the enemies and where they
stand, the party's layout, the cameras, and the escape rules. Encounter
tables and scripts start battles by formation number. The folder also holds
the formation's AI (`ai.aiasm`, see the [battle AI language](../../languages/BATTLE_AI.md)).

## Location

| Catalog path | Native file |
| --- | --- |
| `battle/formations/formation<M>/formation.toml` | Setup, camera set, and enemy slots of formation `M` (in collection `M / 4`) in `lang-en/battle/scene.bin` |

## Example

```toml
schema_version = 1
stage = 2 # models/stage/stage_02
escape_counter = 1
arena_next = [113, 114, 492, 494] # Gagighandi x3, ...
unknown_flag_0 = true
skip_stream_preparation = false
escapable = true
victory_poses = true
preemptive_allowed = true
unknown_flag_5 = true
# ... unknown_flag_6 to unknown_flag_14
unknown_flag_15 = true
layout = "normal"
opening_camera = 15
cameras = [
    { eye = [488, -2311, 11168], focus = [0, -561, 1196] },
    { eye = [1697, -2440, 9732], focus = [0, -208, 1196] },
    { eye = [10000, -5000, 6000], focus = [0, 400, 300] },
    { eye = [-1, -1, -1], focus = [-1, -1, -1] },
]

[[slot]]
slot = 0
enemy = 114 # Joker
position = [-900, -300, -1500]
row = 1
cover = []
visible = true
second_side = true
linked_animations = true
targetable = true
ai_turns = true
```

## Parameters

| Key | Range | Default | Effect |
| --- | --- | --- | --- |
| `stage` | 0 to 65534 | Absent: unused formation | The [battle stage](stage.md). The Battle Square replaces it with stage 37. |
| `next_formation` | 0 to 65534 | Absent: none | After a victory, the battle continues with this formation (a battle chain). |
| `escape_counter` | 0 to 65535 | Required | How long the party must hold the escape buttons: the number of successful escape intervals. 0 does not give an instant escape. Some layouts and the Battle Square use 1. |
| `arena_next` | Up to four formation IDs | Empty | The formations that can follow this one in the Battle Square; the game picks one of the listed IDs. |
| [Flag](#flags) keys | Boolean each | Required | Battle options (see below). |
| `layout` | Layout name | Absent: unused | Party placement and battle start (see below). |
| `opening_camera` | 0 to 255 | Required | The opening camera sequence: one of 103 camera presets of the executable (0 to 102), not a camera program of `battle/cameras/`. |
| `cameras` | Four `{ eye, focus }`, each `[x, y, z]` in -32768 to 32767 | Required | Camera poses of the formation, in battle units. Pose 0 is the default view; poses 1 and 2 are alternate views that camera presets move to; pose 3 is unused (stock `-1`). |

### Flags

| Key | Bit | Effect when `true` |
| --- | --- | --- |
| `unknown_flag_0` | `0x0001` | Unknown |
| `skip_stream_preparation` | `0x0002` | Enemy actor streams do not get extra steps at the start; the visible effect is unknown. |
| `escapable` | `0x0004` | The party can escape. |
| `victory_poses` | `0x0008` | A victory plays the victory poses and the victory presentation. |
| `preemptive_allowed` | `0x0010` | Pre-Emptive can turn layout `normal` into a preemptive battle. |
| `unknown_flag_5` to `unknown_flag_15` | `0x0020` to `0x8000` | Unknown |

Stock formations mostly set `escapable`, `victory_poses`,
`preemptive_allowed`, and every unknown flag.

### `layout`

| Name | Number | Battle start | Camera bank |
| --- | --- | --- | --- |
| `normal` | 0 | Normal | 0 |
| `preemptive` | 1 | The party is nearly ready, enemies delayed | 0 |
| `back_attack` | 2 | Party turned around, empty gauges | 1 |
| `side_attack` | 3 | The party surrounds the enemies (party at Z ±2500) | 2 |
| `pincer` | 4 | Enemies surround the party; escape waits until one side is clear | 2 |
| `side_attack_wide` | 5 | Side attack, party at Z ±3500 | 2 |
| `side_attack_wider` | 6 | Side attack, party at Z ±4500 | 2 |
| `side_attack_swapped` | 7 | Side attack, party sides swapped, Z ±2500 | 2 |
| `front_row` | 8 | Normal, every party member in the front row | 0 |

Values 9 to 255 have no name and are written as integers; their effect is
unknown.

The camera bank selects `bank0.casm` to `bank2.casm` for the action
cameras of the battle ([camera language](../../languages/CAMERA.md)).

### Enemy slots

Up to six `[[slot]]` records:

| Key | Range | Effect |
| --- | --- | --- |
| `slot` | 0 to 5 | Enemy position number. |
| `enemy` | Enemy ID 0 to 65534 | The [enemy](enemy.md); it must be an enemy of the collection. |
| `position` | `[x, y, z]`, each -32768 to 32767 | Where the enemy stands, in battle units (Y negative is up). |
| `row` | 0 to 255 | Depth row; stock values 1, 2, 3, 4, 16. The lowest row among targetable enemies is the front row; others are back rows, which take less physical damage. |
| `cover` | List of group numbers 0 to 15 | Cover groups: short-range attacks cannot reach an enemy while a targetable enemy in a lower row shares a group with it. `[]` is never covered. |
| `visible`, `second_side`, `linked_animations`, `targetable`, `ai_turns` | Boolean each | `visible`: visible at start; `second_side`: on the second side of a pincer; `linked_animations`: can receive linked animations of a multipart enemy; `targetable`: targetable at start; `ai_turns`: runs its AI turns. |

## Invariants

- Each slot enemy is an enemy of the collection `M / 4`.
- Formations 1020 to 1023 (collection 255) cannot load.
- Action camera programs exist in the bank that the layout selects; the
  banks have different counts (0 to 393, 0 to 374, 0 to 373).

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `arena_next` holds up to four formations `` | Too many |
| `` `cameras` needs four poses `` | Other pose count |
| `` `<key>` needs three integers from -32768 to 32767 `` | Bad camera or position vector |
| `` `cover` needs a list of group numbers from 0 to 15 `` | Bad cover list |
| A [named value or bit field](../README.md#conventions) error | An unknown layout name, or a missing or misspelled flag key |
| A range error | A value outside its range |

## Rebuild

The compiler writes the unused words and the empty slots with their stock
fill. Records rebuild identical.

## Unknowns

- The `unknown_flag_<n>` bits, and the visible effect of
  `skip_stream_preparation`.
- The situations that use camera poses 1 to 3.

## Sources

- `test2/src/asset/battle/formation.rs`
