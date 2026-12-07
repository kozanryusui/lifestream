# Enemy: `battle/enemies/<enemy>/enemy.toml`

An enemy's statistics, rewards, resistances, actions, and items. The folder
also holds the enemy's AI (`ai.aiasm`, `definitions.aiasm`) and its battle
text (`en.fftext`); see the [battle AI language](../../languages/BATTLE_AI.md).

## Location

| Catalog path | Native file |
| --- | --- |
| `battle/enemies/<enemy>/enemy.toml` | Enemy record of each scene collection that lists the enemy, in `lang-en/battle/scene.bin` |

The folder name is the enemy's name; [collections](collection.md) list
enemies by folder.

## Example

```toml
schema_version = 1
id = 33
name = "Air Buster "
level = 15
speed = 75
luck = 2
evade = 3
strength = 24
defense = 40
magic = 12
magic_defense = 160
resistances = [{ element = "lightning", rate = "double" }, { element = "fire", rate = "half" }, { element = "earth", rate = "nullify" }, { element = "gravity", rate = "nullify" }]
manipulate = []
silenced_main_script = true
mp = 0
ap = 16
hp = 1200
exp = 180
gil = 150
back_damage = 40
immune_death = true
immune_near_death = false
immune_sleep = true
immune_poison = true
immune_sadness = true
immune_fury = true
immune_confusion = true
immune_silence = true
immune_haste = false
immune_slow = false
immune_stop = false
immune_frog = true
immune_small = true
immune_numb = true
immune_petrify = true
immune_regen = false
immune_barrier = false
immune_magic_barrier = false
immune_reflect = false
immune_dual = false
immune_shield = false
immune_death_sentence = true
immune_manipulate = true
immune_berserk = true
immune_peerless = false
immune_paralysis = true
immune_darkness = true
immune_dual_drain = false
immune_death_force = false
immune_resist = false
immune_lucky_girl = false
immune_imprisoned = false

[[action]]
slot = 0
stream = 7
attack = 304 # Rear Gun

[[item]]
slot = 0
rate = { kind = "drop", chance = 63 }
item = 258 # Titan Bangle
```

## Parameters

| Key | Range | Effect |
| --- | --- | --- |
| `id` | 0 to 369 | Enemy ID. The battle loads [battle model](model.md) `id`; formations and AI scripts refer to the enemy by it. |
| `name` | Battle text, up to 32 bytes | Name of the enemy shown in battle. |
| `level` | 0 to 255 | Level: used by damage, hit and critical chances, Steal and Manipulate chances, and level-based attacks. |
| `speed` | 0 to 255 | How fast the enemy's time gauge fills, and its Dexterity for hit and evade. 0 can stop it from acting. |
| `luck` | 0 to 255 | Lucky hits, lucky evades, and critical chance. |
| `evade` | 0 to 255 | Physical evasion (not magic evade). |
| `strength` | 0 to 255 | Physical attack. |
| `defense` | 0 to 255 | Physical defense; counts double. |
| `magic` | 0 to 255 | Magical attack and healing. |
| `magic_defense` | 0 to 255 | Magical defense; counts double. |
| `resistances` | Up to eight `{ element, rate }`, `{ status, rate }`, or `{ selector, rate }` | Responses to elements and statuses (see below). |
| `manipulate` | Up to three attack IDs | The attacks the player can choose while controlling the enemy with Manipulate. They must be attacks of the collection. |
| `silenced_main_script` | Boolean | `true`: the enemy's main AI script still runs while it is silenced. `false`: Silence stops it. |
| `mp` | 0 to 65535 | Starting and maximum MP. |
| `ap` | 0 to 65535 | AP reward. |
| `hp` | 0 to 4294967295 | Starting and maximum HP. Sense cannot read 30000 or more. |
| `exp` | 0 to 4294967295 | Experience reward. |
| `gil` | 0 to 4294967295 | Gil reward. |
| `morph` | Inventory ID 0 to 65534 | Item gained when Morph defeats the enemy. Absent: none. |
| `back_damage` | 0 to 255 | Damage multiplier, in eighths, for physical hits from behind: 16 doubles it. |
| `immune_<status>` | Boolean, one key per [status bit](attacks.md#status-bits) | `true`: the enemy is immune to the status. `false`: the enemy can get it. |

### Resistances

Each resistance names its target with one key:

| Key | Applies to |
| --- | --- |
| `element` | An [element](attacks.md#element-bits) name |
| `status` | A [status](attacks.md#status-bits) name |
| `selector` | A raw selector 0 to 254 without a name: 16 to 31 are extra element bits that attacks cannot carry (no known use); 64 and up have no known use |

| `rate` | Response |
| --- | --- |
| `death` | Death |
| `always_hit` | Always hit (no damage change) |
| `double` | Double damage |
| `normal` | Normal |
| `half` | Half damage, rounded up |
| `nullify` | No effect |
| `absorb` | Damage heals, statuses add and remove the other way |
| `full_cure` | Full HP and MP |

Rates 8 to 254 have no name and are written as integers.

Several matching responses combine.

### Actions

Up to 16 `[[action]]` records: the attacks the enemy can use and how it
performs them. AI scripts choose the attacks (`action.queue`).

| Key | Range | Effect |
| --- | --- | --- |
| `slot` | 0 to 15 | Action slot. When two slots have the same attack, the first wins. |
| `stream` | 0 to 254 | Actor stream that the model plays for the attack ([actor language](../../languages/ACTOR.md)). |
| `attack` | Attack ID 0 to 65534 | The attack. |
| `camera` | Camera ID 0 to 65534 | Camera program for the attack, replacing the attack's own cameras. Absent: the attack's cameras. |

### Items

Up to four `[[item]]` records, tried in slot order; the first success wins.

| Key | Range | Effect |
| --- | --- | --- |
| `slot` | 0 to 3 | Order of the attempts. |
| `rate` | `{ kind, chance }` | `kind = "drop"`: dropped after battle; `"steal"`: the item can be stolen; 1 and 3 (no name): neither. `chance` (`r`, 0 to 63): a drop succeeds with `(r + 1) / 64`; a steal succeeds when a roll of 0 to 63 is at most `r * s / 256`, with `s = (attacker level + 40 - enemy level) * 512 / 100`. |
| `item` | Inventory ID 0 to 65535 | The item (inventory ID: items 0 to 127, weapons 128 to 255, armor 256 to 287, accessories 288 to 319). |

## Invariants

- The enemy's AI, actions, and the collection's attack slots should agree:
  an action's attack should be in each collection that lists the enemy.
- `manipulate` attacks must be attacks of the collection.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``an enemy needs `manipulate` `` | Missing `manipulate` |
| `` `manipulate` holds up to three attacks `` | Too many |
| `` `resistances` needs up to eight pairs `` | Too many |
| ``a resistance needs `{ element = name, rate = name }`, `{ status = name, rate = name }`, or `{ selector = n, rate = name }` `` | A resistance is no inline table |
| ``a resistance needs one known `element`, `status`, or `selector` `` | Unknown name, or no target key, or more than one |
| ``"`rate` needs `{ kind = name, chance = 0..63 }`"`` | Bad item rate |
| A [named value](../README.md#conventions) error | An unknown rate, kind, or status name |
| A range error | A value outside its range |

## Rebuild

The compiler writes the unused words with their stock fill. Records rebuild
identical.

## Sources

- `test2/src/asset/battle/enemy.rs`
