# Battle AI reference

This reference lists the memory names, commands, and native instructions
of the `battle_ai 1` language. The [battle AI manual](BATTLE_AI.md) explains
the execution model, values, expressions, and control flow.

## Memory

### Battle fields

Battle fields are scalars in `battle[...]`. The game writes the context
masks before each actor invocation; formation invocations keep the previous
values.

| Name | Type | Address | Meaning |
| --- | --- | --- | --- |
| `command` | `u8` | `0x2000` | Command of the current action |
| `command_argument` | `u8` | `0x2008` | Argument of the current action |
| `transfer_byte` | `u8` | `0x2010` | Byte that `saved.read` and `saved.write` copy |
| `formation_layout` | `u8` | `0x2020` | Formation layout, 0 to 8 |
| `vincent_form` | `u8` | `0x2038` | Vincent's current transformation, 0 to 3; the transformation writes it. Vincent's party AI selects attacks `112 + 2 × vincent_form` and the next ID. |
| `empty_mask` | `u16` mask | `0x2040` | Always 0: no code writes it. Stock scripts use it as the empty actor mask, for example `self.script_mask = empty_mask`. |
| `active` | `u16` mask | `0x2050` | Actors present in the battle |
| `self` | `u16` mask | `0x2060` | The executing actor; scripts can change it before `action.queue` |
| `targets` | `u16` mask | `0x2070` | Target mask; starts as the active opponents; `action.queue` uses it |
| `allies` | `u16` mask | `0x2080` | Active actors of the executing actor's side |
| `dead_opponents` | `u16` mask | `0x2090` | Dead or unavailable opponents |
| `opponents` | `u16` mask | `0x20A0` | Active opponents |
| `dead_allies` | `u16` mask | `0x20B0` | Dead or unavailable allies |
| `party_side` | `u16` mask | `0x20C0` | Active party-side actors |
| `enemy_side` | `u16` mask | `0x20D0` | Active enemy-side actors |
| `targetable` | `u16` mask | `0x20E0` | Actors that can be targeted |
| `battle_flags` | `u16` | `0x2110` | Battle state flags; bit `0x08` is set by stock kind-15 scripts |
| `attack_elements` | `u16` | `0x2120` | Element mask of the current attack |
| `battle_id` | `u16` | `0x2140` | Current battle; formation scripts select their group by `battle_id & 3` |
| `attack_id` | `u16` | `0x2150` | Current attack |
| `setup_flags` | `u16` | `0x2160` | Setup flags; final-battle scripts set bits `0x04` to `0x20` |
| `action_flags` | `u16` | `0x2170` | Flags of the current action; bit `0x04` selects kind 4 or 5 |
| `stage_parameter` | `u16` | `0x2180` | Parameter for setup flags `0x04` and `0x08` |
| `text_parameter` | `u16` | `0x21A0` | First parameter of `text.show`; parameter N is at `0x21A0 + 16 × N` |
| `gil` | `u32` | `0x21C0` | Party gil |

Masks and other context values are written by the game. Writing them
changes live battle state.

The game clears all battle memory when a battle starts. Battle bytes without
a name here have no meaning to the game; stock scripts use some of them as
battle-wide scratch values, for example `battle[3]` and `battle[0x32]`.
Declare them in `definitions.aiasm`. Battle memory is shared by every AI
owner of the battle.

### Status fields

Status fields are per-actor vectors in `status[...]`. Read them through a
mask: `self.hp`, `opponents.level`, `all.enemy_id`.

| Name | Type | Offset | Meaning |
| --- | --- | --- | --- |
| `status` | `u32` | `0x00` | Status word; see [status flags](#status-flags) |
| `flags` | `u32` | `0x04` | Actor action flags; see [action flags](#action-flags) |
| `character` | `u8` | `0x08` | Enemy definition group, or party character |
| `level` | `u8` | `0x09` | Level |
| `element_response` | `u8` | `0x0B` | Last result of `element.response` |
| `ordinal` | `u8` | `0x0C` | Number of preceding enemies with the same ID; party: character + 0x10 |
| `strength`, `magic`, `evasion` | `u8` | `0x0D`, `0x0E`, `0x0F` | Physical attack, magic attack, and evasion |
| `idle_pose` | `u8` | `0x10` | Requested idle pose |
| `hurt_action` | `u8` | `0x11` | Default hurt action |
| `back_damage` | `u8` | `0x12` | Back-attack damage multiplier in eighths |
| `size` | `u8` | `0x13` | Model size; 0x10 at battle start. A change queues a size event after the invocation. |
| `dexterity`, `luck` | `u8` | `0x14`, `0x15` | Stats |
| `covered_ordinal` | `u8` | `0x17` | `ordinal` of the actor that this party member last covered; 0xFF before each target result |
| `last_targets` | `u16` | `0x18` | Last targets |
| `last_attacker` | `u16` | `0x1A` | Primary attacker mask |
| `attacker_flag_clear`, `attacker_flag_set` | `u16` | `0x1C`, `0x1E` | Attacker masks for kinds 4 and 5 |
| `defense`, `magic_defense` | `u16` | `0x20`, `0x22` | Defense values |
| `enemy_id` | `u16` | `0x24` | Enemy ID; 0xFFFF for an empty slot |
| `absorb_elements` | `u16` | `0x26` | Extra absorbed elements |
| `mp`, `max_mp` | `u16` | `0x28`, `0x2A` | MP |
| `hp`, `max_hp` | `u32` | `0x2C`, `0x30` | HP |
| `actor_scratch_flag` | `u32` | `0x34` | Per-actor scratch value; the game does not use it |
| `actor_scratch_a`, `actor_scratch_b`, `actor_scratch_c` | `u32` | `0x38`, `0x3C`, `0x40` | Per-actor scratch values |
| `previous_status` | `u32` | `0x44` | Status before the last transition |
| `row` | `u8` | `0x4E` | Formation row |
| `model_point` | `u8` | `0x4F` | Model point override; applies only before combat starts |
| `hit_reaction` | `u8` | `0x56` | Initial hit or miss reaction |
| `reward_gil`, `reward_exp` | `u32` | `0x58`, `0x5C` | Rewards |
| `actor_scratch_mask` | `u16` | `0x60` | Per-actor scratch actor mask |

The game zeroes the `actor_scratch_*` fields at battle start and never reads
them; each enemy family uses them for its own state. Unlike `local` memory,
which only the actor's own scripts reach, they are status fields: any script
can read and write them through a mask, as `local_4w.actor_scratch_mask`.
Carry Armor reads the mask of the party member that each arm holds this way.

Other offsets get generated names (`status_16`) until research names them.

### Status flags

Status flags are the bits of `status`: `self.poison`, `opponents.sleep`.

| Bit | Name | Bit | Name |
| --- | --- | --- | --- |
| 0 | `death` | 16 | `barrier` |
| 1 | `near_death` | 17 | `magic_barrier` |
| 2 | `sleep` | 18 | `reflect` |
| 3 | `poison` | 19 | `dual` |
| 4 | `sadness` | 20 | `shield` |
| 5 | `fury` | 21 | `death_sentence` |
| 6 | `confusion` | 22 | `manipulate` |
| 7 | `silence` | 23 | `berserk` |
| 8 | `haste` | 24 | `peerless` |
| 9 | `slow` | 25 | `paralysis` |
| 10 | `stop` | 26 | `darkness` |
| 11 | `frog` | 27 | `dual_drain` |
| 12 | `small` | 28 | `death_force` |
| 13 | `numb` | 29 | `resist` |
| 14 | `petrify` | 30 | `lucky_girl` |
| 15 | `regen` | 31 | `imprisoned` |

### Action flags

Action flags are the bits of `flags`: `self.target_enabled`,
`targets.untouchable`. Enemy flags start with the formation flags of the
slot; setup entries can change them before the battle starts.

| Bit | Name | Meaning |
| --- | --- | --- |
| `0x0001` | `visible` | The model is visible at battle start. Read after the setup entries only. |
| `0x0002` | `second_side` | The actor is in the second outer side group of a pincer or side layout. |
| `0x0004` | `stream_target` | Other actors' streams can start in this model. Read after the setup entries only. |
| `0x0008` | `target_enabled` | The actor can be targeted; the game builds `targetable` from it. |
| `0x0010` | `ai_turns` | The turn entry runs when the ATB gauge fills. Enemies without it take no turns; party members with it get no command prompt. |
| `0x0020` | `defending` | Physical damage is halved. |
| `0x0040` | `back_row` | Back row: short-range damage is halved. |
| `0x0080` | `facing` | Logical facing that decides back attacks. |
| `0x0100` | `nullify_flag_clear` | Actions whose `action_flags` bit `0x04` is clear do no damage. |
| `0x0200` | `nullify_flag_set` | Actions whose `action_flags` bit `0x04` is set do no damage. |
| `0x0400` | `free_actions` | The actor's actions skip the status checks and the MP cost. |
| `0x0800` | `covered` | An enemy in front of this enemy covers it. The game recalculates it. |
| `0x1000` | `death_immune` | Death cannot be added, and death queues no death action. |
| `0x2000` | `death_handled` | The `death` entry has run; revival clears it. |
| `0x4000` | `untouchable` | Every action against the actor fails. |

The game recalculates `second_side`, `facing`, `covered`, and the enemy
`back_row` at several points; a write lasts only until then.

## Commands

Arguments are expressions. The rows give the meaning of each argument; IDs
must name records that exist (attacks of the collection, texts of the owner,
saved bytes). Results of other values are not documented.

| Command | Arguments | Behavior | Native |
| --- | --- | --- | --- |
| `action.queue` | `command` (default `enemy_attack`), `attack` | Queues an action of `self` against `targets`, as if `self` had chosen a battle command. It does not wait for the action. | `0x92` |
| `action.queue_entry` | `entry` (`kind8` to `kind15` or its name) | Queues an action that runs AI entry `entry` of `self` when its turn comes. | `0x92` |
| `text.show` | `text` (constant) | Shows a battle message from the owner's text file. | `0x93` |
| `text.wait` | | Queues an action that waits until the battle message has closed. | `0x92` |
| `saved.read` | `from` (saved `u8` name) or `index` | Copies a saved byte into `transfer_byte`. | `0x95` |
| `saved.write` | `to` (saved `u8` name) or `index` | Copies `transfer_byte` into a saved byte. | `0x95` |
| `actors.copy` | `to` (mask), `from` (mask) | Copies HP, MP, and statuses from the actors in `from` to the actors in `to`. With several actors in `from`, the last one wins. | `0x94` |
| `element.response` | `actors` (mask), `elements` (element mask) | Stores how each actor responds to `elements` in its `element_response`, and puts the actors with a response other than normal into `targets`. | `0x96` |
| `party.alias` | `group` | Makes the game use another party AI group for this character from now on; `0xFF` removes it. Only in party AI. | `0x75` |
| `debug.print` | `text` (constant string), `values` (tuple) | Does nothing in the game. Stock scripts contain debug output such as `debug.print(text="HP = %d", values=(self.hp))`. | `0xA0` |

- `elements` of `element.response` names the elements as an `|` chain of
  `element.<name>` members: `elements=element.fire | element.earth`. The
  names are those of the [element bits](../formats/battle/attacks.md#element-bits).
  An expression that is no constant, and a constant 0 or with bits above
  15, stay integers or expressions.
- `attack` of `action.queue` is the ability of the command: an attack name,
  a spell, or an expression. See [battle commands](#battle-commands).
- `text.show` uses the next `text_parameter` values for the parts of the
  text marked `next`. Put `text.wait()` after it when the next queued action
  should wait for the message.
- `action.queue_entry` is the only way to run kinds 8 to 15. Stock: the
  escape of Mystery Ninja.
- `saved.read` and `saved.write` with `index` take a computed byte number:
  0 is `bank1[0]` and 1279 is `bank5[255]`. Larger numbers reach other
  memory: the compiler rejects constants and warns about computed values
  (`L020`).
- `debug.print` takes at most 17 values, and `text` cannot contain the
  character `\0`. The compiler pushes the values in source order; the game
  pops and discards them.

## Battle commands

`action.queue` takes the battle command IDs of the player's command menu.
The command decides how the game resolves the action and what `attack`
means. Commands `0x00` to `0x1F` are the kernel commands; `0x20` to `0x25`
exist only for queued actions.

| ID | Name | `attack` | Stock AI uses |
| --- | --- | --- | --- |
| `0x01` | `attack` | Unused; the weapon decides | 2 (Sephiroth) |
| `0x02` | `magic` | Spell | 1 (Sephiroth's guest AI) |
| `0x03` | `summon` | Summon | |
| `0x04` | `item` | Item | |
| `0x05` | `steal` | | |
| `0x06` | `sense` | | |
| `0x07` | `coin` | | |
| `0x08` | `throw` | Item | |
| `0x09` | `morph` | | |
| `0x0A` | `deathblow` | | |
| `0x0B` | `manipulate` | | |
| `0x0C` | `mime` | | |
| `0x0D` | `enemy_skill` | Enemy skill | |
| `0x11` | `mug` | | |
| `0x12` | `change` | | |
| `0x13` | `defend` | | |
| `0x14` | `limit` | Limit attack | 1 (Vincent's forms) |
| `0x15` to `0x17` | `w_magic`, `w_summon`, `w_item` | As `magic`, `summon`, `item` | |
| `0x18` to `0x1B` | `slash_all`, `double_cut`, `flash`, `quadra_cut` | | |
| `0x20` | `enemy_attack` | Attack ID; the game maps magic, summon, and enemy-skill IDs to their command | 2,110 |
| `0x22` | | Entry kind; use `action.queue_entry` | 21 |
| `0x24` | | Always 0; use `text.wait` | 27 |
| `0x25` | `death_action` | Unused | |

- The other IDs do nothing or have no known effect. A computed command must
  give an ID of this table.

## Native instruction index

| Byte | Source | Status |
| --- | --- | --- |
| `0x00` to `0x03` | Memory reads, by width | enabled |
| `0x04` to `0x0F` | | absent |
| `0x10` to `0x13` | Store destinations and store masks | enabled |
| `0x14` to `0x1F` | | absent |
| `0x30` to `0x37` | `+`, `-`, `*`, `/`, `%`, `&`, `\|`, `~` | enabled |
| `0x38` to `0x3F` | | absent |
| `0x40` to `0x45` | `==`, `!=`, `>=`, `<=`, `>`, `<` | enabled |
| `0x46` to `0x4F` | | absent |
| `0x50` to `0x52` | `and`, `or`, `not` | enabled |
| `0x60` to `0x62` | Literals, by width | enabled |
| `0x70` | `if`, `goto ... unless` | enabled |
| `0x71` | `switch` case | enabled |
| `0x72` | `else`, `loop`, `break`, `goto` | enabled |
| `0x73` | `end` | enabled |
| `0x74` | | absent; stock code uses `0x91` |
| `0x75` | `party.alias` | enabled |
| `0x80` | `mask.field`, store masks | enabled |
| `0x81` | `random()` | enabled |
| `0x82` | `pick_one()` | enabled |
| `0x83` | `count()`, `first()` | enabled |
| `0x84`, `0x85` | `highest()`, `lowest()` | enabled |
| `0x86` | `mp_cost()` | enabled |
| `0x87` | `actor()` | enabled |
| `0x90` | Assignments | enabled |
| `0x91` | End of `switch` | enabled |
| `0x92` | `action.queue` | enabled |
| `0x93` | `text.show` | enabled |
| `0x94` | `actors.copy` | enabled |
| `0x95` | `saved.read`, `saved.write` | enabled |
| `0x96` | `element.response` | enabled |
| `0xA0` | `debug.print` | enabled |
| `0xA1` | | absent |
| Others | | absent |
