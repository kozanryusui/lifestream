# Inventory records: items, weapons, armor, accessories

The records of everything the party can own: consumable items, weapons,
armor, and accessories. Names and descriptions are in
[kernel texts](texts.md); prices are in the executable.

## Location

| Catalog path | Native file | Records |
| --- | --- | --- |
| `kernel/items.toml` | Section 4 of `lang-en/kernel/KERNEL.BIN` | 128 `[[item]]` |
| `kernel/weapons.toml` | Section 5 | 128 `[[weapon]]` |
| `kernel/armor.toml` | Section 6 | 32 `[[armor]]` |
| `kernel/accessories.toml` | Section 7 | 32 `[[accessory]]` |

Inventory IDs number all four families together: items 0 to 127, weapons
128 to 255, armor 256 to 287, accessories 288 to 319. Scripts, enemy drops,
and shops use these IDs.

Every record has `id` (its position, which must match) and `name` (an
identifier for the catalog, without effect in the game).

Bit fields have a boolean key per bit, with a prefix per field (see
[bit fields](../README.md#conventions)). The decompiler writes them after
the other keys of a record:

| Prefix | Field | Bits | `true` means |
| --- | --- | --- | --- |
| `allow_` | [Permissions](#permissions) | 16 | The use is allowed (natively, the bit is clear) |
| `target_` | [Targeting](../battle/attacks.md#targeting) | 8 | As in the attack records |
| `status_` | Item [statuses](../battle/attacks.md#status-bits) | 32 | The status is in the mask |
| `protect_` | Accessory [statuses](../battle/attacks.md#status-bits) | 32 | The accessory protects from the status |
| `element_` | [Elements](../battle/attacks.md#element-bits) | 16 | The element is in the mask |
| `action_` | [Action flags](../battle/attacks.md#action-flags) | 16 | The modifier is enabled (natively, the bit is clear) |
| `equip_` | [Characters](#characters) | 16 | The character can equip the record |

## Items

```toml
[[item]]
id = 0
name = "potion"
camera = 42 # battle/cameras camera 42
effect = 0
calculation = { category = "magic", formula = "fixed" }
power = 5
condition = "hp"
status_operation = { operation = "none" }
additional_effect = "none"
additional_argument = 255
allow_sell = true
allow_battle = true
allow_menu = true
allow_throw = false
allow_unknown_4 = false
# ... allow_unknown_5 to allow_unknown_15
target_cursor = true
target_start_on_enemies = false
# ... a key for each targeting bit
status_death = true
# ... a key for each status bit
element_fire = false
# ... a key for each element bit
element_restorative = true
# ...
action_mp = false
# ... a key for each action flag
```

| Key | Range | Effect |
| --- | --- | --- |
| `camera` | Camera ID, 65535 none | Camera program for the item in battle, for one and several targets. |
| `allow_<permission>` | Boolean each | Where the item can be used. |
| `calculation`, `power`, `condition`, `status_operation`, `additional_effect`, `additional_argument` | | As in the [attack records](../battle/attacks.md#parameters). Items always hit with accuracy 255. Example: formula `fixed` with power 5 and the Restorative element heals 100 HP. |
| `target_<bit>`, `status_<status>`, `element_<element>`, `action_<flag>` | Boolean each | The targeting, statuses, elements, and action flags, as in the [attack records](../battle/attacks.md#parameters). |
| `effect` | 0 to 255 | Item animation in battle. |

Using an item outside battle (in the menu) follows the menu's own rules;
not every battle formula works there.

## Weapons

```toml
[[weapon]]
id = 0
name = "buster_sword"
effect = 255
calculation = { category = "physical", formula = "physical" }
power = 18
status = "none"
growth = 1
critical = 0
accuracy = 96
model = 0
camera = 65535
stats = [{ stat = "magic", amount = 2 }]
slots = ["linked"]
sounds = [18, 27, 5]
impact_effect = 9
target_cursor = true
target_start_on_enemies = true
target_start_on_group = false
target_toggle_group = false
target_fixed_side = false
target_short_range = true
target_all_rows = false
target_random = false
equip_cloud = true
equip_barret = false
# ... a key for each character bit
equip_young_cloud = true
# ...
element_cut = true
# ... a key for each element bit
unknown_sound_flag_3 = true
unknown_sound_flag_4 = true
unknown_sound_flag_5 = true
unknown_sound_flag_6 = true
unknown_sound_flag_7 = true
action_mp = false
# ... a key for each action flag
allow_sell = false
# ... a key for each permission bit
```

| Key | Range | Effect |
| --- | --- | --- |
| `effect` | 0 to 255 | Attack animation; 255 none. |
| `calculation` | `{ category, formula }` | `{ category = "physical", formula = "physical" }`: ordinary physical damage. Category `"weapon"`: physical damage with the [weapon modifier](../battle/attacks.md#calculation) that `formula` names, such as power that grows with HP. |
| `power` | 0 to 255 | Attack points added to Strength. |
| `status` | [Status](../battle/attacks.md#status-bits) name, or `"none"` | Status the attack can add, with chance scale 20. |
| `growth` | 0 to 3 | AP that materia in the weapon earn: 0 none, 1 normal, 2 double, 3 triple. |
| `critical` | 0 to 255 | Added to the critical chance: `(level + luck - target level) / 4 + critical` percent. |
| `accuracy` | 0 to 255 | Hit chance base of the Attack command. |
| `model` | 8 bits | Bits 0 to 3: weapon mesh `w<nn>` of the character's [battle model](../battle/model.md). Bits 4 to 7: Barret's (0 to 3) and Vincent's (0 to 2) body model; no effect for others. |
| `camera` | Camera ID, 65535 none | Camera program of the attack when the command has none. |
| `stats` | Up to four `{ stat, amount }` | Stat bonuses; see [stat bonuses](#stat-bonuses). |
| `slots` | Up to eight sockets | Materia sockets; see [sockets](#sockets). |
| `sounds` | Three of 0 to 511 | Hit, critical, and miss sound IDs. |
| `impact_effect` | 0 to 71 | Hit flash on the target. |
| `target_<bit>` | Boolean each | Target rules of the Attack command; a command's own targeting replaces it. Without `target_short_range`, the weapon reaches every enemy and has no row penalty. |
| `equip_<character>` | Boolean each | Who can equip it. |
| `element_<element>` | Boolean each | Elements of the attack, combined with Elemental materia. |
| `unknown_sound_flag_3` to `unknown_sound_flag_7` | Boolean each | Bits 3 to 7 of the sound flags; no known effect. Stock weapons set all five. Bits 0 to 2 come from `sounds`. |
| `action_<flag>` | Boolean each | The attack modifiers that the weapon enables. |
| `allow_<permission>` | Boolean each | Allowed uses. |

## Armor

```toml
[[armor]]
id = 0
name = "bronze_bangle"
unused_0 = 0
element_reduction = "none"
defense = [8, 0, 0, 0]
status = "none"
unused_8 = 0
slots = []
growth = 0
stats = [{ stat = "strength", amount = 0 }]
equip_cloud = true
# ... a key for each character bit
element_fire = false
# ... a key for each element bit
allow_sell = true
# ... a key for each permission bit
```

| Key | Range | Effect |
| --- | --- | --- |
| `element_reduction` | `"absorb"`, `"nullify"`, `"halve"`, `"none"` | Response to the elements set by the `element_` keys. |
| `defense` | Four of 0 to 255 | Physical defense, magic defense, physical evade, magic evade. Magic defense shows in the equip menu, but the PC game's battle magic defense comes from Spirit only. |
| `status` | [Status](../battle/attacks.md#status-bits) name, or `"none"` | Protects from that status. |
| `slots` | Up to eight sockets | See [sockets](#sockets). |
| `growth` | 0 to 3 | AP that materia in the armor earn, as for weapons. |
| `stats` | Up to four `{ stat, amount }` | See [stat bonuses](#stat-bonuses). |
| `equip_<character>` | Boolean each | Who can equip it. |
| `element_<element>` | Boolean each | Elements that `element_reduction` affects. |
| `allow_<permission>` | Boolean each | Allowed uses. |
| `unused_0`, `unused_8` | 0 to 255 | No known effect; stock leftovers. |

## Accessories

```toml
[[accessory]]
id = 0
name = "power_wrist"
stats = [{ stat = "strength", amount = 10 }]
element_reduction = "none"
special = "none"
element_fire = true
# ... a key for each element bit
protect_death = false
# ... a key for each status bit
equip_cloud = true
# ... a key for each character bit
allow_sell = true
# ... a key for each permission bit
```

| Key | Range | Effect |
| --- | --- | --- |
| `stats` | Up to two `{ stat, amount }` | See [stat bonuses](#stat-bonuses). |
| `element_reduction` | Name | As for armor. |
| `special` | Name, or `"none"` | `"haste"`, `"berserk"`, `"death_sentence"`, `"reflect"`: starts battles with that status, kept for the battle. `"steal_plus"`: better Steal (level factor at least 100). `"manipulate_plus"`: Manipulate chance at least 100. `"barriers"`: starts with Barrier and Magic Barrier. Values 7 to 254 have no name and no known effect. |
| `element_<element>` | Boolean each | Elements that `element_reduction` affects. |
| `protect_<status>` | Boolean each | `true`: protects from the [status](../battle/attacks.md#status-bits). |
| `equip_<character>` | Boolean each | Who can equip it. |
| `allow_<permission>` | Boolean each | Allowed uses. |

Accessory 25 (Curse Ring) also gives +15 to Strength, Vitality, Magic,
Spirit, Dexterity and +10 Luck because of its ID, not its record.

## Shared values

### Permissions

A `true` key allows the use (natively, the bit is clear):

| Key | Use |
| --- | --- |
| `allow_sell` | Can be sold |
| `allow_battle` | Usable in battle |
| `allow_menu` | Usable in the menu |
| `allow_throw` | Can be thrown |
| `allow_unknown_4` to `allow_unknown_15` | Unknown |

### Characters

A `true` key lets the character equip the record: `equip_cloud`,
`equip_barret`, `equip_tifa`, `equip_aerith`, `equip_red_xiii`,
`equip_yuffie`, `equip_cait_sith`, `equip_vincent`, `equip_cid`,
`equip_young_cloud`, `equip_sephiroth`. Bits 11 to 15 are
`equip_unknown_11` to `equip_unknown_15`, with no known effect.

### Stat bonuses

Each `{ stat, amount }` adds `amount` (0 to 255) points to `stat`:
`"strength"`, `"vitality"`, `"magic"`, `"spirit"`, `"dexterity"`, `"luck"`,
or `"none"`. Other stats are integers 6 to 254 and add nothing. Missing
entries at the end are empty. Amounts add up in bytes, so large values wrap;
they cannot lower a stat.

### Sockets

`slots` lists the sockets from the left. A linked pair is one entry and
takes two of the eight sockets. Missing sockets at the end are empty.

| Name | Codes | Socket |
| --- | --- | --- |
| `"none"` | 0 | None |
| `"single"` | 5 | Single socket |
| `"linked"` | 6, 7 | Linked pair |
| `"single_alt"` | 1 | Single socket, other graphic |
| `"linked_alt"` | 2, 3 | Linked pair, other graphic |

An integer is a single code. Codes 4 and 8 to 255, and a 6 or 2 without
its partner, are unknown.

## Invariants

- Exactly 128 items, 128 weapons, 32 armor, 32 accessories, with `id` equal
  to the position.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``the file needs N `[[key]]` records`` | Wrong record count |
| `this record needs `id = N`` | `id` out of order |
| `` `key` needs N values `` | Wrong list length |
| ``"`stats` needs up to N `{ stat = name, amount = 0..255 }` entries"`` | Too many stats, or no list |
| ``a stat needs `{ stat = name, amount = 0..255 }` `` | A stat is no inline table |
| ``"`slots` needs up to 8 sockets: …"`` | Unknown socket name, or more than eight sockets |
| A [named value or bit field](../README.md#conventions) error | An unknown name in a named key, or a missing or misspelled bit key |
| A range error | A value outside its range |

## Rebuild

Fields that every stock record fills with the same value have no key; the
compiler writes that value. Records rebuild identical.

## Sources

- `test2/src/asset/kernel/inventory.rs`
