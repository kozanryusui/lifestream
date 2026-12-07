//! Defines the item, magic, equip, status and Limit menu text of the game executable.

/// Text of the Item menu.
pub struct ItemText {
    /// Tab that uses an item.
    pub use_item: &'static str,
    /// Tab that opens the sort choices.
    pub arrange: &'static str,
    /// Tab that lists the key items.
    pub key_items: &'static str,
    /// Sort choices in menu order, from Customize to Least.
    pub sort: [&'static str; 8],
    /// Character feedback on final Limit manuals, in success, prerequisite and wrong-manual order; Cait Sith is last.
    pub limit_messages: [&'static str; 25],
    /// Name sort ranks indexed by item identifier. The executable keeps them apart from the kernel names.
    pub name_ranks: [u16; 320],
}

/// Text of the Magic menu.
pub struct MagicText {
    /// Title of the magic category.
    pub magic: &'static str,
    /// Title of the summon category.
    pub summon: &'static str,
    /// Title of the enemy skill category.
    pub enemy_skill: &'static str,
    /// Heading of the added abilities.
    pub added_ability: &'static str,
    /// Prefix of the remaining uses that target all.
    pub all: &'static str,
    /// Prefix of the remaining uses that cast four times.
    pub quadra: &'static str,
    /// MP absorption ability.
    pub absorb_mp: &'static str,
    /// HP absorption ability.
    pub absorb_hp: &'static str,
    /// Stealing ability.
    pub steal_as_well: &'static str,
    /// Added cut ability.
    pub extra_cut: &'static str,
    /// Prefix of the MP Turbo level.
    pub turbo_mp: &'static str,
    /// Line shown without added abilities.
    pub nothing: &'static str,
    /// Notice of insufficient MP.
    pub not_enough_mp: &'static str,
}

/// Text of the Equip menu, which the Status menu shares for equipment rows.
pub struct EquipText {
    /// Weapon row.
    pub weapon: &'static str,
    /// Armor row.
    pub armor: &'static str,
    /// Accessory row.
    pub accessory: &'static str,
    /// Comparison rows in menu order, from Attack to Magic def%.
    pub attributes: [&'static str; 7],
    /// Heading of the materia slots.
    pub slot: &'static str,
    /// Heading of the materia growth.
    pub growth: &'static str,
    /// Growth rate without growth.
    pub growth_none: &'static str,
    /// Normal growth rate.
    pub growth_normal: &'static str,
    /// Double growth rate.
    pub growth_double: &'static str,
    /// Triple growth rate.
    pub growth_triple: &'static str,
}

/// Names of the elements.
pub struct ElementNames {
    /// Fire element.
    pub fire: &'static str,
    /// Ice element.
    pub ice: &'static str,
    /// Lightning element.
    pub lightning: &'static str,
    /// Earth element.
    pub earth: &'static str,
    /// Poison element.
    pub poison: &'static str,
    /// Gravity element.
    pub gravity: &'static str,
    /// Water element.
    pub water: &'static str,
    /// Wind element.
    pub wind: &'static str,
    /// Holy element.
    pub holy: &'static str,
}

/// Text of the Status menu.
pub struct StatusText {
    /// Heading of the element page.
    pub element: &'static str,
    /// Heading of the status effect page.
    pub effect: &'static str,
    /// Row of attack elements and inflicted effects.
    pub attack: &'static str,
    /// Row of status immunities.
    pub defend: &'static str,
    /// Row of halved elements.
    pub halve: &'static str,
    /// Row of voided elements.
    pub invalid: &'static str,
    /// Row of absorbed elements.
    pub absorb: &'static str,
    /// Element names.
    pub elements: ElementNames,
    /// Status effect names.
    pub statuses: StatusNames,
    /// Base statistic rows in menu order: strength, dexterity, vitality, magic, spirit, luck.
    pub base_stats: [&'static str; 6],
    /// Derived statistic rows in menu order, from Attack to Magic def%.
    pub derived_stats: [&'static str; 7],
}

/// Status effect names of the Status menu.
pub struct StatusNames {
    /// Status menu name of the Death status.
    pub death: &'static str,
    /// Status menu name of the Near-death status.
    pub near_death: &'static str,
    /// Status menu name of the Sleep status.
    pub sleep: &'static str,
    /// Status menu name of the Poison status.
    pub poison: &'static str,
    /// Status menu name of the Sadness status.
    pub sadness: &'static str,
    /// Status menu name of the Fury status.
    pub fury: &'static str,
    /// Status menu name of the Confusion status.
    pub confusion: &'static str,
    /// Status menu name of the Silence status.
    pub silence: &'static str,
    /// Status menu name of the Haste status.
    pub haste: &'static str,
    /// Status menu name of the Slow status.
    pub slow: &'static str,
    /// Status menu name of the Stop status.
    pub stop: &'static str,
    /// Status menu name of the Frog status.
    pub frog: &'static str,
    /// Status menu name of the Small status.
    pub small: &'static str,
    /// Slow-numb.
    pub numb: &'static str,
    /// Status menu name of the Petrify status.
    pub petrify: &'static str,
    /// Status menu name of the Regen status.
    pub regen: &'static str,
    /// Status menu name of the Barrier status.
    pub barrier: &'static str,
    /// MBarrier.
    pub magic_barrier: &'static str,
    /// Status menu name of the Reflect status.
    pub reflect: &'static str,
    /// Status menu name of the Shield status.
    pub shield: &'static str,
    /// Status menu name of the Death-sentence status.
    pub death_sentence: &'static str,
    /// Status menu name of the Manipulate status.
    pub manipulate: &'static str,
    /// Status menu name of the Berserk status.
    pub berserk: &'static str,
    /// Status menu name of the Peerless status.
    pub peerless: &'static str,
    /// Status menu name of the Paralyzed status.
    pub paralyzed: &'static str,
    /// Status menu name of the Darkness status.
    pub darkness: &'static str,
}

/// Text of the Limit menu.
pub struct LimitText {
    /// Level names from level 1 to level 4.
    pub levels: [&'static str; 4],
    /// Help line of the Set command.
    pub set_help: &'static str,
    /// Help line of the Check command.
    pub check_help: &'static str,
    /// Set command.
    pub set: &'static str,
    /// Check command.
    pub check: &'static str,
    /// Lines of the level change confirmation.
    pub change_lines: [&'static str; 3],
    /// Confirming choice.
    pub yes: &'static str,
    /// Declining choice.
    pub no: &'static str,
    /// Notice of a set level.
    pub limit_set: &'static str,
}

/// Text of the Materia menu.
pub struct MateriaText {
    /// Question of the trash confirmation.
    pub remove_question: &'static str,
    /// Confirming trash choice.
    pub confirm: &'static str,
    /// Declining trash choice.
    pub cancel: &'static str,
    /// Weapon row.
    pub weapon: &'static str,
    /// Armor row.
    pub armor: &'static str,
    /// Heading of the ability list.
    pub ability_list: &'static str,
    /// Heading of the equipment effects.
    pub equip_effect: &'static str,
    /// Check command.
    pub check: &'static str,
    /// Arrange command.
    pub arrange: &'static str,
    /// AP heading.
    pub ap: &'static str,
    /// Heading of the AP that the next level needs.
    pub to_next_level: &'static str,
    /// Value of mastered materia.
    pub master: &'static str,
    /// Arrange row of the Arrange popup.
    pub popup_arrange: &'static str,
    /// Exchange row of the Arrange popup.
    pub exchange: &'static str,
    /// Remove all row of the Arrange popup.
    pub remove_all: &'static str,
    /// Trash row of the Arrange popup.
    pub trash: &'static str,
    /// Equipment effect statistic names.
    pub stats: MateriaStats,
    /// Effect names of independent materia.
    pub independent: IndependentEffects,
}

/// Equipment effect statistic names of the Materia menu.
pub struct MateriaStats {
    /// Materia menu label of the Strength equipment effect.
    pub strength: &'static str,
    /// Materia menu label of the Vitality equipment effect.
    pub vitality: &'static str,
    /// Materia menu label of the Magic equipment effect.
    pub magic: &'static str,
    /// Magic defense.
    pub spirit: &'static str,
    /// Materia menu label of the Dexterity equipment effect.
    pub dexterity: &'static str,
    /// Materia menu label of the Luck equipment effect.
    pub luck: &'static str,
    /// Maximum HP.
    pub max_hp: &'static str,
    /// Maximum MP.
    pub max_mp: &'static str,
}

/// Effect names of independent materia, listed by materia identifier.
pub struct IndependentEffects {
    /// Identifier `0x00`.
    pub max_mp_up: &'static str,
    /// Identifier `0x01`.
    pub max_hp_up: &'static str,
    /// Identifier `0x02`.
    pub dexterity: &'static str,
    /// Identifier `0x03`.
    pub magic: &'static str,
    /// Identifier `0x04`.
    pub luck: &'static str,
    /// Identifier `0x05`.
    pub exp_up: &'static str,
    /// Identifier `0x06`.
    pub gil_up: &'static str,
    /// Identifier `0x07`.
    pub encounter_down: &'static str,
    /// Identifier `0x08`.
    pub encounter_up: &'static str,
    /// Identifier `0x09`.
    pub meet_chocobos: &'static str,
    /// Identifier `0x0A`.
    pub pre_emptive: &'static str,
    /// Identifier `0x0B`.
    pub long_range: &'static str,
    /// Identifier `0x0C`.
    pub attack_all: &'static str,
    /// Identifier `0x0D`.
    pub counter_attack: &'static str,
    /// Identifier `0x0E`.
    pub attack_all_hits: &'static str,
    /// Identifier `0x0F`.
    pub continuous_attack: &'static str,
    /// Identifier `0x10`.
    pub cover: &'static str,
}
