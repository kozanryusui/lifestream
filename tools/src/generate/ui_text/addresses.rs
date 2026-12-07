//! Names the text slots of `ff7_en.exe` that the localization crate uses.
//!
//! The tree mirrors `crates/lifestream-localization/src/game`. Addresses are
//! virtual addresses of the first text byte of a slot, and the other
//! languages translate them through their slot tables.

use self::Node::{
    Ascii, AsciiMenus, AsciiTable, Grid, GridColumns, GridFirstX, Group, List, Records, Split,
    Text, Words,
};

/// Part of the generated text tree.
pub(super) enum Node {
    /// Struct literal of the named type with named fields.
    Group(&'static str, &'static [(&'static str, Node)]),
    /// String literal of the slot at the address.
    Text(u32),
    /// Array of the string literals of the slots at the addresses.
    List(&'static [u32]),
    /// Array of the whitespace-separated words of the slot at the address.
    Split(u32),
    /// Byte slice of the name entry character grid at the address.
    Grid(u32),
    /// Column count of the name entry character grid.
    GridColumns,
    /// First column X of the name entry character grid in logical window pixels.
    GridFirstX,
    /// Array of the little-endian `u16` values at the address, with the count.
    Words(u32, usize),
    /// Byte string of the NUL-terminated string at the address.
    Ascii(u32),
    /// Array of the byte strings that a pointer table at the address names, with the count.
    AsciiTable(u32, usize),
    /// Array of byte string lists from a menu record table at the address, with the count.
    ///
    /// A record of `0x14` bytes holds its label count as `i16` at `0x04` and
    /// its label pointer table at `0x10`.
    AsciiMenus(u32, usize),
    /// Slice of the field text byte strings of a fixed-stride table at the English address.
    Records(u32),
}

/// Text slots of the `GameText` static.
pub(super) const GAME_TEXT: Node = Group(
    "GameText",
    &[
        (
            "title",
            Group(
                "TitleText",
                &[
                    ("new_game", Text(0x0092_5BE0)),
                    ("continue_game", Text(0x0092_58C8)),
                ],
            ),
        ),
        ("menu", MENU),
        ("quit", QUIT),
        ("config", CONFIG),
        ("item", ITEM),
        ("magic", MAGIC),
        ("equip", EQUIP),
        ("status", STATUS),
        ("limit", LIMIT),
        ("materia", MATERIA),
        ("save", SAVE),
        ("party_select", PARTY_SELECT),
        ("name_entry", NAME_ENTRY),
        ("shop", SHOP),
        ("battle", BATTLE),
        ("snowboard", SNOWBOARD),
        ("chocobo", CHOCOBO),
    ],
);

/// Main menu table: commands, then the headings that follow them.
const MENU: Node = Group(
    "MenuText",
    &[
        (
            "commands",
            Group(
                "MenuCommands",
                &[
                    ("item", Text(0x0091_A8C0)),
                    ("magic", Text(0x0091_A8D4)),
                    ("materia", Text(0x0091_A8E8)),
                    ("equip", Text(0x0091_A8FC)),
                    ("status", Text(0x0091_A910)),
                    ("order", Text(0x0091_A924)),
                    ("limit", Text(0x0091_A938)),
                    ("config", Text(0x0091_A94C)),
                    ("phs", Text(0x0091_A960)),
                    ("save", Text(0x0091_A974)),
                    ("quit", Text(0x0091_A988)),
                ],
            ),
        ),
        ("time", Text(0x0091_A9D8)),
        ("gil", Text(0x0091_A9EC)),
        ("next_level", Text(0x0091_AA00)),
        ("limit_level", Text(0x0091_AA14)),
        ("tutorial", Text(0x0091_AA28)),
        ("level_up", Text(0x0091_AA50)),
        ("fury", Text(0x0091_AA64)),
        ("sadness", Text(0x0091_AA78)),
    ],
);

/// Quit window table.
const QUIT: Node = Group(
    "QuitText",
    &[
        ("question", Text(0x0091_9970)),
        ("game", Text(0x0091_998E)),
        ("yes", Text(0x0091_99D0)),
        ("no", Text(0x0091_99D4)),
    ],
);

/// Config table: rows of `0x30` bytes from `0x919EA8`, then the key binding table.
const CONFIG: Node = Group(
    "ConfigText",
    &[
        (
            "rows",
            List(&[
                0x0091_9EA8,
                0x0091_9ED8,
                0x0091_9F08,
                0x0091_9F38,
                0x0091_9F68,
                0x0091_9F98,
                0x0091_9FC8,
                0x0091_9FF8,
                0x0091_A028,
                0x0091_A4D8,
            ]),
        ),
        ("controller", List(&[0x0091_A208, 0x0091_A238])),
        ("cursor", List(&[0x0091_A268, 0x0091_A298])),
        ("atb", List(&[0x0091_A2C8, 0x0091_A2F8, 0x0091_A328])),
        ("camera", List(&[0x0091_A358, 0x0091_A388])),
        (
            "magic",
            Group(
                "MagicCategories",
                &[
                    ("restore", Text(0x0091_A508)),
                    ("attack", Text(0x0091_A538)),
                    ("indirect", Text(0x0091_A568)),
                ],
            ),
        ),
        ("number", Text(0x0091_A5C8)),
        ("fast", Text(0x0091_A418)),
        ("slow", Text(0x0091_A3E8)),
        (
            "bindings",
            Group(
                "BindingText",
                &[
                    ("capture", Text(0x0091_AD14)),
                    (
                        "actions",
                        Group(
                            "BindingActions",
                            &[
                                ("ok", Text(0x0091_AD46)),
                                ("cancel", Text(0x0091_AD78)),
                                ("menu", Text(0x0091_ADAA)),
                                ("switch", Text(0x0091_ADDC)),
                                ("page_up", Text(0x0091_AE0E)),
                                ("page_down", Text(0x0091_AE40)),
                                ("camera", Text(0x0091_AE72)),
                                ("target", Text(0x0091_AEA4)),
                                ("assist", Text(0x0091_AED6)),
                                ("start", Text(0x0091_AF08)),
                                ("up", Text(0x0091_AF3A)),
                                ("down", Text(0x0091_AF6C)),
                                ("left", Text(0x0091_AF9E)),
                                ("right", Text(0x0091_AFD0)),
                            ],
                        ),
                    ),
                ],
            ),
        ),
    ],
);

/// Item menu table.
const ITEM: Node = Group(
    "ItemText",
    &[
        ("use_item", Text(0x0092_1168)),
        ("arrange", Text(0x0092_1174)),
        ("key_items", Text(0x0092_1180)),
        (
            "sort",
            List(&[
                0x0092_118C,
                0x0092_1198,
                0x0092_11A4,
                0x0092_11B0,
                0x0092_11BC,
                0x0092_11C8,
                0x0092_11D4,
                0x0092_11E0,
            ]),
        ),
        (
            "limit_messages",
            List(&[
                0x0092_11F0,
                0x0092_1212,
                0x0092_1234,
                0x0092_1256,
                0x0092_1278,
                0x0092_129A,
                0x0092_12BC,
                0x0092_12DE,
                0x0092_1300,
                0x0092_1322,
                0x0092_1344,
                0x0092_1366,
                0x0092_1388,
                0x0092_13AA,
                0x0092_13CC,
                0x0092_13EE,
                0x0092_1410,
                0x0092_1432,
                0x0092_1454,
                0x0092_1476,
                0x0092_1498,
                0x0092_14BA,
                0x0092_14DC,
                0x0092_14FE,
                0x0092_1520,
            ]),
        ),
        ("name_ranks", Words(0x0092_1548, 320)),
    ],
);

/// Magic menu table with slots of `0x14` bytes.
const MAGIC: Node = Group(
    "MagicText",
    &[
        ("magic", Text(0x0092_0FE8)),
        ("summon", Text(0x0092_0FFC)),
        ("enemy_skill", Text(0x0092_1010)),
        ("added_ability", Text(0x0092_1024)),
        ("all", Text(0x0092_1038)),
        ("quadra", Text(0x0092_104C)),
        ("absorb_mp", Text(0x0092_1060)),
        ("absorb_hp", Text(0x0092_1074)),
        ("steal_as_well", Text(0x0092_109C)),
        ("extra_cut", Text(0x0092_10B0)),
        ("turbo_mp", Text(0x0092_10C4)),
        ("nothing", Text(0x0092_10D8)),
        ("not_enough_mp", Text(0x0092_10EC)),
    ],
);

/// Equip menu table with slots of `0xC` bytes.
const EQUIP: Node = Group(
    "EquipText",
    &[
        ("weapon", Text(0x0092_09A8)),
        ("armor", Text(0x0092_09B4)),
        ("accessory", Text(0x0092_09C0)),
        (
            "attributes",
            List(&[
                0x0092_0A20,
                0x0092_0A2C,
                0x0092_0A38,
                0x0092_0A44,
                0x0092_0A50,
                0x0092_0A5C,
                0x0092_0A68,
            ]),
        ),
        ("slot", Text(0x0092_0A74)),
        ("growth", Text(0x0092_0A80)),
        ("growth_none", Text(0x0092_0A8C)),
        ("growth_normal", Text(0x0092_0A98)),
        ("growth_double", Text(0x0092_0AA4)),
        ("growth_triple", Text(0x0092_0AB0)),
    ],
);

/// Status menu tables: element names, status names, headings and statistics.
const STATUS: Node = Group(
    "StatusText",
    &[
        ("element", Text(0x0092_07C0)),
        ("effect", Text(0x0092_07CF)),
        ("attack", Text(0x0092_07DE)),
        ("defend", Text(0x0092_07ED)),
        ("halve", Text(0x0092_07FC)),
        ("invalid", Text(0x0092_080B)),
        ("absorb", Text(0x0092_081A)),
        (
            "elements",
            Group(
                "ElementNames",
                &[
                    ("fire", Text(0x0092_0540)),
                    ("ice", Text(0x0092_054A)),
                    ("lightning", Text(0x0092_0554)),
                    ("earth", Text(0x0092_055E)),
                    ("poison", Text(0x0092_0568)),
                    ("gravity", Text(0x0092_0572)),
                    ("water", Text(0x0092_057C)),
                    ("wind", Text(0x0092_0586)),
                    ("holy", Text(0x0092_0590)),
                ],
            ),
        ),
        (
            "statuses",
            Group(
                "StatusNames",
                &[
                    ("death", Text(0x0092_05A0)),
                    ("near_death", Text(0x0092_05B4)),
                    ("sleep", Text(0x0092_05C8)),
                    ("poison", Text(0x0092_05DC)),
                    ("sadness", Text(0x0092_05F0)),
                    ("fury", Text(0x0092_0604)),
                    ("confusion", Text(0x0092_0618)),
                    ("silence", Text(0x0092_062C)),
                    ("haste", Text(0x0092_0640)),
                    ("slow", Text(0x0092_0654)),
                    ("stop", Text(0x0092_0668)),
                    ("frog", Text(0x0092_067C)),
                    ("small", Text(0x0092_0690)),
                    ("numb", Text(0x0092_06A4)),
                    ("petrify", Text(0x0092_06B8)),
                    ("regen", Text(0x0092_06CC)),
                    ("barrier", Text(0x0092_06E0)),
                    ("magic_barrier", Text(0x0092_06F4)),
                    ("reflect", Text(0x0092_0708)),
                    ("shield", Text(0x0092_0730)),
                    ("death_sentence", Text(0x0092_0744)),
                    ("manipulate", Text(0x0092_0758)),
                    ("berserk", Text(0x0092_076C)),
                    ("peerless", Text(0x0092_0780)),
                    ("paralyzed", Text(0x0092_0794)),
                    ("darkness", Text(0x0092_07A8)),
                ],
            ),
        ),
        (
            "base_stats",
            List(&[
                0x0092_0856,
                0x0092_0865,
                0x0092_0874,
                0x0092_0883,
                0x0092_0892,
                0x0092_08A1,
            ]),
        ),
        (
            "derived_stats",
            List(&[
                0x0092_08B0,
                0x0092_08BF,
                0x0092_08CE,
                0x0092_08DD,
                0x0092_08EC,
                0x0092_08FB,
                0x0092_090A,
            ]),
        ),
    ],
);

/// Limit menu table with slots of `0x24` bytes.
const LIMIT: Node = Group(
    "LimitText",
    &[
        (
            "levels",
            List(&[0x0091_F4D8, 0x0091_F4FC, 0x0091_F520, 0x0091_F544]),
        ),
        ("set_help", Text(0x0091_F568)),
        ("check_help", Text(0x0091_F6AC)),
        ("set", Text(0x0091_F58C)),
        ("check", Text(0x0091_F5B0)),
        (
            "change_lines",
            List(&[0x0091_F5D4, 0x0091_F5F8, 0x0091_F61C]),
        ),
        ("yes", Text(0x0091_F640)),
        ("no", Text(0x0091_F664)),
        ("limit_set", Text(0x0091_F688)),
    ],
);

/// Materia menu table.
const MATERIA: Node = Group(
    "MateriaText",
    &[
        ("remove_question", Text(0x0092_0B18)),
        ("confirm", Text(0x0092_0B3C)),
        ("cancel", Text(0x0092_0B60)),
        ("weapon", Text(0x0092_0BA8)),
        ("armor", Text(0x0092_0BBC)),
        ("ability_list", Text(0x0092_0BD0)),
        ("equip_effect", Text(0x0092_0BE4)),
        ("check", Text(0x0092_0BF8)),
        ("arrange", Text(0x0092_0C0C)),
        ("ap", Text(0x0092_0C34)),
        ("to_next_level", Text(0x0092_0C48)),
        ("master", Text(0x0092_0C5C)),
        ("popup_arrange", Text(0x0092_0C70)),
        ("exchange", Text(0x0092_0C84)),
        ("remove_all", Text(0x0092_0C98)),
        ("trash", Text(0x0092_0CAC)),
        (
            "stats",
            Group(
                "MateriaStats",
                &[
                    ("strength", Text(0x0092_0D38)),
                    ("vitality", Text(0x0092_0D4C)),
                    ("magic", Text(0x0092_0D60)),
                    ("spirit", Text(0x0092_0D74)),
                    ("dexterity", Text(0x0092_0D88)),
                    ("luck", Text(0x0092_0D9C)),
                    ("max_hp", Text(0x0092_0DB0)),
                    ("max_mp", Text(0x0092_0DC4)),
                ],
            ),
        ),
        (
            "independent",
            Group(
                "IndependentEffects",
                &[
                    ("max_mp_up", Text(0x0092_0DEC)),
                    ("max_hp_up", Text(0x0092_0DD8)),
                    ("dexterity", Text(0x0092_0CD4)),
                    ("magic", Text(0x0092_0CFC)),
                    ("luck", Text(0x0092_0D10)),
                    ("exp_up", Text(0x0092_0E00)),
                    ("gil_up", Text(0x0092_0E14)),
                    ("encounter_down", Text(0x0092_0E28)),
                    ("encounter_up", Text(0x0092_0E3C)),
                    ("meet_chocobos", Text(0x0092_0E50)),
                    ("pre_emptive", Text(0x0092_0E64)),
                    ("long_range", Text(0x0092_0E78)),
                    ("attack_all", Text(0x0092_0E8C)),
                    ("counter_attack", Text(0x0092_0EA0)),
                    ("attack_all_hits", Text(0x0092_0EB4)),
                    ("continuous_attack", Text(0x0092_0EC8)),
                    ("cover", Text(0x0092_0CE8)),
                ],
            ),
        ),
    ],
);

/// Save and load screen table.
const SAVE: Node = Group(
    "SaveText",
    &[
        ("load", Text(0x0092_5760)),
        ("select_file", Text(0x0092_5784)),
        ("select_game", Text(0x0092_57A8)),
        ("empty", Text(0x0092_5880)),
        ("game", Text(0x0092_58A4)),
        ("level", Text(0x0092_61F0)),
        ("saved", Text(0x0092_5B50)),
        ("could_not_save", Text(0x0092_5B74)),
        ("could_not_load", Text(0x0092_5B98)),
        ("ruined", Text(0x0092_5BBC)),
        ("confirm_save", Text(0x0092_5C04)),
        ("yes", Text(0x0092_5C28)),
        ("no", Text(0x0092_5C4C)),
        ("no_file", Text(0x0092_5E18)),
        ("invalid_file", Text(0x0092_60E8)),
        (
            "files",
            List(&[
                0x0092_6118,
                0x0092_6124,
                0x0092_6130,
                0x0092_613C,
                0x0092_6148,
                0x0092_6154,
                0x0092_6160,
                0x0092_616C,
                0x0092_6178,
                0x0092_6184,
            ]),
        ),
    ],
);

/// Party selection table.
const PARTY_SELECT: Node = Group(
    "PartySelectText",
    &[
        ("reform", Text(0x0091_F140)),
        ("party_of_two", Text(0x0091_F1B2)),
        ("party_of_three", Text(0x0091_F1D8)),
        ("split_two", Text(0x0091_F166)),
        ("split_three", Text(0x0091_F18C)),
        ("select_start", Text(0x0091_F1FE)),
        ("weapon", Text(0x0091_F422)),
        ("armor", Text(0x0091_F438)),
        ("accessory", Text(0x0091_F44E)),
    ],
);

/// Name entry command table.
const NAME_ENTRY: Node = Group(
    "NameEntryText",
    &[
        (
            "commands",
            List(&[0x0092_1D48, 0x0092_1D50, 0x0092_1D58, 0x0092_1D60]),
        ),
        (
            "default_names",
            Group(
                "DefaultNames",
                &[
                    ("cloud", Text(0x0092_1CB8)),
                    ("barret", Text(0x0092_1CC4)),
                    ("tifa", Text(0x0092_1CD0)),
                    ("aeris", Text(0x0092_1CDC)),
                    ("red_xiii", Text(0x0092_1CE8)),
                    ("yuffie", Text(0x0092_1CF4)),
                    ("cait_sith", Text(0x0092_1D00)),
                    ("vincent", Text(0x0092_1D0C)),
                    ("cid", Text(0x0092_1D18)),
                    ("chocobo", Text(0x0092_1D24)),
                ],
            ),
        ),
        ("grid", Grid(0x0092_1D70)),
        ("grid_columns", GridColumns),
        ("grid_first_x", GridFirstX),
    ],
);

/// Shop tables. The English command rows hold several words in a slot.
const SHOP: Node = Group(
    "ShopText",
    &[
        (
            "titles",
            List(&[
                0x0092_2FC8,
                0x0092_2FDC,
                0x0092_2FF0,
                0x0092_3004,
                0x0092_3018,
                0x0092_302C,
                0x0092_3040,
                0x0092_3054,
                0x0092_3068,
            ]),
        ),
        (
            "prompts",
            Group(
                "ShopPrompts",
                &[
                    ("welcome", Text(0x0092_3080)),
                    ("buy", Text(0x0092_30AE)),
                    ("buy_quantity", Text(0x0092_30DC)),
                    ("sell", Text(0x0092_310A)),
                    ("sell_quantity", Text(0x0092_3138)),
                ],
            ),
        ),
        (
            "labels",
            Group(
                "ShopLabels",
                &[
                    ("root_commands", Split(0x0092_2D00)),
                    ("sell_categories", Split(0x0092_2D78)),
                    ("gil", Text(0x0092_2D14)),
                    ("owned", Text(0x0092_2D28)),
                    ("equipped", Text(0x0092_2D3C)),
                    ("total", Text(0x0092_2D50)),
                    ("how_many", Text(0x0092_2D64)),
                    ("gil_remaining", Text(0x0092_2D8C)),
                    ("price_for_master", Text(0x0092_2DA0)),
                    ("price_through_ap", Text(0x0092_2DB4)),
                ],
            ),
        ),
        (
            "growth",
            Group(
                "ShopGrowth",
                &[
                    ("heading", Text(0x0092_2F54)),
                    ("none", Text(0x0092_2F6A)),
                    ("normal", Text(0x0092_2F80)),
                    ("double", Text(0x0092_2F96)),
                    ("triple", Text(0x0092_2FAC)),
                ],
            ),
        ),
        (
            "materia",
            Group(
                "ShopMateriaText",
                &[
                    ("ability_list", Text(0x0092_29D8)),
                    ("equip_effect", Text(0x0092_29EC)),
                    ("ap", Text(0x0092_2A3C)),
                    ("to_next_level", Text(0x0092_2A50)),
                    ("mastered", Text(0x0092_2A64)),
                    (
                        "stats",
                        Group(
                            "MateriaStats",
                            &[
                                ("strength", Text(0x0092_2B40)),
                                ("vitality", Text(0x0092_2B54)),
                                ("magic", Text(0x0092_2B68)),
                                ("spirit", Text(0x0092_2B7C)),
                                ("dexterity", Text(0x0092_2B90)),
                                ("luck", Text(0x0092_2BA4)),
                                ("max_hp", Text(0x0092_2BB8)),
                                ("max_mp", Text(0x0092_2BCC)),
                            ],
                        ),
                    ),
                    (
                        "independent",
                        Group(
                            "IndependentEffects",
                            &[
                                ("max_mp_up", Text(0x0092_2BF4)),
                                ("max_hp_up", Text(0x0092_2BE0)),
                                ("dexterity", Text(0x0092_2ADC)),
                                ("magic", Text(0x0092_2B04)),
                                ("luck", Text(0x0092_2B18)),
                                ("exp_up", Text(0x0092_2C08)),
                                ("gil_up", Text(0x0092_2C1C)),
                                ("encounter_down", Text(0x0092_2C30)),
                                ("encounter_up", Text(0x0092_2C44)),
                                ("meet_chocobos", Text(0x0092_2C58)),
                                ("pre_emptive", Text(0x0092_2C6C)),
                                ("long_range", Text(0x0092_2C80)),
                                ("attack_all", Text(0x0092_2C94)),
                                ("counter_attack", Text(0x0092_2CA8)),
                                ("attack_all_hits", Text(0x0092_2CBC)),
                                ("continuous_attack", Text(0x0092_2CD0)),
                                ("cover", Text(0x0092_2AF0)),
                            ],
                        ),
                    ),
                ],
            ),
        ),
    ],
);

/// Battle HUD tables: status names with slots of `0xA` bytes, then the window text.
const BATTLE: Node = Group(
    "BattleText",
    &[
        (
            "statuses",
            List(&[
                0x0091_E828,
                0x0091_E832,
                0x0091_E83C,
                0x0091_E846,
                0x0091_E850,
                0x0091_E85A,
                0x0091_E864,
                0x0091_E86E,
                0x0091_E878,
                0x0091_E882,
                0x0091_E88C,
                0x0091_E896,
                0x0091_E8A0,
                0x0091_E8AA,
                0x0091_E8B4,
                0x0091_E8BE,
                0x0091_E8C8,
                0x0091_E8D2,
                0x0091_E8DC,
                0x0091_E8E6,
                0x0091_E8F0,
                0x0091_E8FA,
                0x0091_E904,
                0x0091_E90E,
                0x0091_E918,
                0x0091_E922,
                0x0091_E92C,
            ]),
        ),
        ("pause", Text(0x0091_E7E0)),
        (
            "raise",
            Group(
                "RaiseText",
                &[
                    ("question", Text(0x0091_E9A0)),
                    ("gil", Text(0x0091_E9BC)),
                    ("after", Text(0x0091_E9C0)),
                    ("on_hand", Text(0x0091_E9C8)),
                ],
            ),
        ),
        (
            "party_switch",
            Group(
                "PartySwitchText",
                &[
                    ("question", Text(0x0091_EF28)),
                    ("leave", Text(0x0091_EF4A)),
                    ("stay", Text(0x0091_EF6C)),
                ],
            ),
        ),
        (
            "square",
            Group(
                "SquareText",
                &[
                    (
                        "handicaps",
                        List(&[
                            0x0091_EC28,
                            0x0091_EC48,
                            0x0091_EC68,
                            0x0091_EC88,
                            0x0091_ECA8,
                            0x0091_ECC8,
                            0x0091_ECE8,
                            0x0091_ED08,
                            0x0091_ED28,
                            0x0091_ED48,
                            0x0091_ED68,
                            0x0091_ED88,
                            0x0091_EDA8,
                            0x0091_EDC8,
                            0x0091_EDE8,
                            0x0091_EE08,
                            0x0091_EE28,
                            0x0091_EE48,
                            0x0091_EE68,
                            0x0091_EE88,
                            0x0091_EEA8,
                            0x0091_EEC8,
                            0x0091_EEE8,
                            0x0091_EF08,
                        ]),
                    ),
                    ("great", Text(0x0091_EBDC)),
                    ("keep_going", Text(0x0091_EB88)),
                    ("choices", Text(0x0091_EB98)),
                    ("current_points", Text(0x0091_EBB0)),
                    ("slot_start", Text(0x0091_EBC6)),
                    ("go_for_it", Text(0x0091_EC08)),
                ],
            ),
        ),
    ],
);

/// Chocobo race names: tables of fixed-stride records in field text encoding.
const CHOCOBO: Node = Group(
    "ChocoboText",
    &[
        ("runner_names", Records(RUNNER_NAMES)),
        ("prize_names", Records(PRIZE_NAMES)),
    ],
);

/// English address of the chocobo runner name table.
pub(super) const RUNNER_NAMES: u32 = 0x0097_CC58;

/// English address of the chocobo prize name table.
pub(super) const PRIZE_NAMES: u32 = 0x0097_C9D0;

/// Snowboard HUD strings: NUL-terminated byte strings in the code of the snowboard font.
const SNOWBOARD: Node = Group(
    "SnowboardText",
    &[
        ("best", Ascii(0x0095_6DA0)),
        ("pause", Ascii(0x0095_6E40)),
        ("course_record", Ascii(0x0095_6A10)),
        ("result_labels", AsciiTable(0x0095_69E0, 5)),
        ("result_suffixes", AsciiTable(0x0095_69F8, 5)),
        ("ranks", AsciiTable(0x0095_6A40, 5)),
        ("menus", AsciiMenus(0x0095_6928, 6)),
    ],
);
