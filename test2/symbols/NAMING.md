# Symbol naming conventions

The symbols files in this folder give the generated names of a stock
decompile descriptive names. [COMMON.md](../doc/languages/COMMON.md#symbols)
describes the file format. This page states how the names are formed, so
that the same kind of item has the same kind of name in every owner.

## General rules

- A name states what the scripts do with the item. Items that match a
  pattern get the pattern name after review. For other items, the
  referencing scripts are read to find the purpose. If they show nothing
  useful to the reader, the item keeps its generated name.
- Lowercase words joined by `_`. Character names: `cloud`, `barret`,
  `tifa`, `aerith`, `red_xiii`, `yuffie`, `cait_sith`, `vincent`, `cid`.
  Item, materia, and field names come from the decompiler comments and
  folder names in the same form (`phoenix_down`, `mega_all`, `md1stin`).
- State is subject first: `aerith_affinity`, `yuffie_joined`. Entries and
  labels are verb first: `give_ether`, `open_shop`, `enter_world`.
- Saved names are visible in the whole catalog, so they carry the place or
  subject: `md1stin_guard_potion_1_taken`. Owner names leave out the owner:
  `remembered_target`, not `bandit_remembered_target`.
- A name that repeats in its scope gets the entity or a running number:
  `md1stin_guard_potion_1_taken`, `md1stin_guard_potion_2_taken`. Two
  entries of an entity with the same effect become `hide_model` and
  `hide_model_2`.
- A name must not be a word that the owner's scripts already use, also as
  a command part: `show`, `choice`, or `gil` collide with `dialog.show`,
  `dialog.choice`, and `gil.add`. The decompiler rejects such names.
- Two views of the same bytes (`bank2_74w` as `i16`, `bank2_74u` as `u16`)
  get distinct names. The first declaration gets the plain name, the
  `alias` declaration adds its type: `gp` and `gp_u16`.
- Names stay below about 48 characters. Shorten the context, never the
  subject.

## Suffixes

| Suffix | True or value means | Example |
| --- | --- | --- |
| `_taken` | A field pickup or chest was collected | `farm_chocobo_lure_taken` |
| `_received` | An NPC gave a reward | `ealin_2_potion_phoenix_down_received` |
| `_owned` | The party has the key item | `keycard_60_owned` |
| `_joined` | The character joined the party | `vincent_joined` |
| `_seen` | A scene or message was shown | |
| `_done` | An action finished | |
| `_used` | A battle action was used | `fire_fang_used` |
| `_enabled` | A feature that scripts switch on and off | |
| `_count` | Number of events | `battle_square_win_count` |
| `_remaining` | A budget that counts down | |
| `_score` | A minigame score | `bike_last_score` |
| `_step` | Index in an action or script sequence | `action_step` |
| `_state` | An enumerated condition | |
| `_mask` | A bit set or actor mask | `arms_holding_characters_mask` |

`_phase` is used only when the code shows a transition between battle
phases (for example at an HP threshold).

## Patterns

Each pattern has a detection rule that an analysis script applies to every
match. A match is reviewed before it gets a name: a call can sit in a
conditional branch, and a flag write must belong to the same branch as the
reward.

### Saved memory

| Pattern | Detection | Name | Matches |
| --- | --- | --- | --- |
| Story progress | `bank1_0w`, the opening and story checks | `game_moment` | 1 |
| Pickup flag | An entry block with one or two `inventory.add` or `materia.add` calls and one `set` of a flag; the entity tests the flag and hides its model, or skips the reward when the flag is set | `<field>_<item>_taken`; NPC awards `<field>_<item>_received` | 195 flags |
| Key item | A flag of `bank1[64]` to `bank1[70]`, set where the item is given; identity from the community savemap, confirmed by the giving scene | `<item>_owned` | 48 flags |
| Date affinity | `bank1_3` to `bank1_6`: set to 50, 30, 10, 0 at the start, compared at the Gold Saucer date | `<character>_affinity` | 4 |
| Character joined | Set where the character becomes available and is named | `<character>_joined` | 2 |
| Minigame and arena values | Scores, leaderboards, Battle Square points and wins, GP, chocobo pens | `<game>_<value>`: `gp`, `battle_square_points`, `speed_square_best_score`, `penned_chocobo_1_rating` | 24 |
| Party backup | Party tuple read before and restored after a scene | `<place>_saved_party_<n>` | 3 |
| Field state | Saved memory that one field uses | `<field>_<effect>_state` or `_done` | 206 owner declarations |

`bank1_80` to `bank1_83` are the battle affinities
(`<character>_battle_affinity`): the party AI changes them through computed
saved indices, and the date scene copies and halves them. `bank1_2` (written by the
Mystery Ninja AI) keeps its generated name until its consumer is known.

### Field entries

| Pattern | Detection | Name | Matches |
| --- | --- | --- | --- |
| Item or materia grant | `inventory.add` or `materia.add` in the entry | `give_<item>`; `pickup_<item>` when it sets the pickup flag | 44 |
| Gil grant | `gil.add` | `give_<amount>_gil` | 3 |
| Shop | `menu.open(screen=shop)` | `open_shop` | 22 |
| Save menu | `menu.open(screen=save)` | `open_save_menu` | 2 |
| Inn | Choice, payment, fade, `characters.restore` in the same accepted branch | `rest_at_inn` | 3 |
| Restore | `characters.restore` without payment | `restore_characters` | 26 |
| Field exit | `field.enter` to one destination | `enter_<field>` | 574 |
| World exit | `world.enter` | `enter_world` | 23 |
| Minigame | `minigame.start` | `start_<game>` | 6 |
| Party change | `party.add`, `party.remove`, `roster.available` with one character | `add_<character>`, `remove_<character>`, `make_<character>_available` | 68 |
| Choice | `dialog.choice` | `choose_<effect>` from the branch effects | 230 |
| Ladder | `ladder(...)`, all calls in one direction | `climb_up`, `climb_down` | 561 |
| Jump | `jump(...)` to a named place | `jump_to_<target>` | 1040 |
| Visibility | Only `model.visible`, `collision.enabled`, `interaction.enabled`, `line.enabled` | `show_model`, `hide_model`, `enable_collision`, `disable_collision`, combined: `hide_and_disable` | 1392 |
| Animation | Only `animation.*` and `wait` | `play_<clip>`, `loop_<clip>` for a clip with a name; `wait_for_animation` for a wait only | 1440 |
| Movement | Only motion, facing, placement, animation, and wait calls | `move_to_<target>`, `face_<target>` for a named entity or place | 3837 |
| Background | `background.show`, `hide`, `clear` | `show_<state>`, `hide_<state>` with the background state name | 722 |
| Walkmesh lock | `triangle.lock` only, for a known door or passage | `block_<passage>`, `unblock_<passage>` | 237 |

Entries without effect (`entry slot3 { }`) keep their generated names. A
name that only repeats numbers of the body (coordinates, triangles,
angles, clip numbers: `move_to_x_138_y_neg_67`, `jump_to_triangle_49`,
`play_anim_5`) is not used; the entry keeps its generated name.
Names such as `move_sequence_slot5` or `show_dialogue_slot4` add nothing to
`slot5` and are not used: an entry without a specific effect name keeps
its generated name. Entries that `dir` requests in a cutscene are named by
their own effect, as above.

Several slots of one block (`entry slot3, slot4 { }`) are named once: the
first slot gets the name, the other slots keep their generated names.

Not detected automatically: chests (versus loose pickups), doors, and
elevators. They get names only after the entry and its callers are read.

### Field temp memory

| Pattern | Detection | Name | Matches |
| --- | --- | --- | --- |
| Choice result | `dialog.choice(into=V)` | `choice_result` | 307 |
| Random value | `random.byte(into=V)` | `random_value` | 337 |
| Position | `position.read(x=, y=, z=, triangle=)` | `<subject>_x`, `_y`, `_z`, `_triangle`; `player_` only for the controlled character | 491 |
| Triangle | `triangle.read(into=V)` | `<subject>_triangle` | 95 |
| Facing | `facing.read(into=V)` | `<subject>_facing` | 64 |
| Previous field | `field.previous(into=V)` | `previous_field` | 100 |
| Movie frame | `movie.frame(into=V)` | `movie_frame` | 41 |
| Battle result | `battle.result(into=V)` | `battle_result` | 6 |
| Gil | `gil.read(into=V)` | `gil_balance` | 32 |
| Music | `music.playing(into=V)` | `music_playing` | 26 |
| Item count | `inventory.count(item=I, into=V)` | `<item>_count` | 19 |
| Loop counter | Incremented in a loop and tested in its condition | `<subject>_count`, or `loop_count` | 199 |
| Palette fade | Passed as `r`, `g`, and `b` of `palette.multiply(source=paletteN)`; one channel only | `palette<N>_brightness`; `palette<N>_red`, `_green`, `_blue` | 280 |

A temp with several unrelated producers keeps its generated name. A temp
read under two types gets the type suffix on the alias view, as for saved
memory.

### Battle AI

| Pattern | Detection | Name | Matches |
| --- | --- | --- | --- |
| Action selector | `switch local_N` that picks the next action | `action_step` | 154 |
| Remembered target | Set from `pick_one(...)` or `self.last_attacker` and used as `targets` | `remembered_target`; `last_attacker` if every write is the last attacker | 39 |
| Turn counter | `+1` at the start of `turn` without reset | `turn_count` | 16 |
| Once-only guard | `if not V`, then the action, then `V = true` | `<attack>_used` | 61 |
| Countdown | `-1` with a reset elsewhere | `<event>_remaining` | 50 |
| Disable entry | `kind15` that sets `self.target_enabled = false` and `self.ai_turns = false` | `disable_self` | 11 |

`kind15` is not a counterattack entry; `reaction` is. The battle memory
`battle_N` is named per owner from its use there.

### World

The 14 temps and 29 of the 37 events have names from their code (Emerald
Weapon steering in the underwater program, vehicle boarding and dismount,
Ultima Weapon, Highwind scenes). Events whose number serves different
scenes per model (`event28` runs the Diamond and Ruby Weapon scenes) and
the `init` aliases keep their generated names.

### Labels

Labels are join points of forward jumps. No pattern shows a purpose such
as skipping a cutscene, so labels keep their generated names unless the
entry is read and the label has a clear role (`finish_interaction`).

## Coverage

Names in the stock symbols files (2026-10-19):

| Kind | Items | Named | File |
| --- | --- | --- | --- |
| Saved memory | 1822 | 892 | `field.toml` `[saved]` |
| Field entries (`slotN` keys) | 21877 | 3969 | `field.toml` |
| Field temp memory | 4597 | 2443 | `field.toml` |
| Field labels | 717 | 430 | `field_labels.toml` |
| Battle AI memory | 953 | 854 | `battle.toml` |
| Battle AI entries | 12 | 11 | `battle.toml` |
| World temps | 14 | 14 | `world.toml` |
| World events | 37 | 29 | `world.toml` |

Decompile with every file:

```sh
test2 decompile --output <folder> --language battle-ai --language world --language field \
    --symbols test2/symbols/field.toml --symbols test2/symbols/field_labels.toml \
    --symbols test2/symbols/battle.toml --symbols test2/symbols/world.toml
```
