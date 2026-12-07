//! Defines the save screen, party selection, name entry and shop text of the game executable.

use super::{IndependentEffects, MateriaStats};

/// Text of the save and load screens.
pub struct SaveText {
    /// Title of the load screen.
    pub load: &'static str,
    /// Help line of the file grid.
    pub select_file: &'static str,
    /// Help line of the slot list.
    pub select_game: &'static str,
    /// Label of an empty slot.
    pub empty: &'static str,
    /// Heading of the slot number.
    pub game: &'static str,
    /// Heading of the party level in a slot.
    pub level: &'static str,
    /// Notice of a finished save.
    pub saved: &'static str,
    /// Notice of a failed save.
    pub could_not_save: &'static str,
    /// Notice of a failed load.
    pub could_not_load: &'static str,
    /// Notice of a damaged slot.
    pub ruined: &'static str,
    /// Question before an overwrite.
    pub confirm_save: &'static str,
    /// Confirming choice.
    pub yes: &'static str,
    /// Declining choice.
    pub no: &'static str,
    /// Notice of a missing file.
    pub no_file: &'static str,
    /// Notice of an unreadable file.
    pub invalid_file: &'static str,
    /// File grid labels from file 1 to file 10, padded to equal columns.
    pub files: [&'static str; 10],
}

/// Text of the party selection screen.
pub struct PartySelectText {
    /// Title while the screen forms groups.
    pub reform: &'static str,
    /// Instruction for a party of two.
    pub party_of_two: &'static str,
    /// Instruction for a party of three.
    pub party_of_three: &'static str,
    /// Instruction to split into two groups.
    pub split_two: &'static str,
    /// Instruction to split into three groups.
    pub split_three: &'static str,
    /// Instruction to finish with the Start button.
    pub select_start: &'static str,
    /// Weapon row of the character inspection.
    pub weapon: &'static str,
    /// Armor row of the character inspection.
    pub armor: &'static str,
    /// Accessory row of the character inspection.
    pub accessory: &'static str,
}

/// Text of the name entry screen.
pub struct NameEntryText {
    /// Command labels from top to bottom: space, delete, select, default.
    pub commands: [&'static str; 4],
    /// Default names of the characters and the Chocobo.
    pub default_names: DefaultNames,
    /// Glyph bytes of the character grid, row by row.
    pub grid: &'static [u8],
    /// Column count of the character grid; the grid has 7 rows, 9 in Japanese.
    pub grid_columns: usize,
    /// X of the first grid column in logical window pixels.
    ///
    /// The grid starts further left in languages with more columns.
    pub grid_first_x: f32,
}

/// Default names of the name entry screen.
pub struct DefaultNames {
    /// Default name of Cloud on the name entry screen.
    pub cloud: &'static str,
    /// Default name of Barret on the name entry screen.
    pub barret: &'static str,
    /// Default name of Tifa on the name entry screen.
    pub tifa: &'static str,
    /// Default name of Aeris on the name entry screen.
    pub aeris: &'static str,
    /// Default name of Red XIII on the name entry screen.
    pub red_xiii: &'static str,
    /// Default name of Yuffie on the name entry screen.
    pub yuffie: &'static str,
    /// Default name of Cait Sith on the name entry screen.
    pub cait_sith: &'static str,
    /// Default name of Vincent on the name entry screen.
    pub vincent: &'static str,
    /// Default name of Cid on the name entry screen.
    pub cid: &'static str,
    /// Default name of the Chocobo on the name entry screen.
    pub chocobo: &'static str,
}

/// Text of the shop screens.
pub struct ShopText {
    /// Shop titles indexed by the title index of a shop definition.
    pub titles: [&'static str; 9],
    /// Prompts selected by the shop screen.
    pub prompts: ShopPrompts,
    /// Fixed labels of the shop windows.
    pub labels: ShopLabels,
    /// Equipment growth text.
    pub growth: ShopGrowth,
    /// Materia detail text.
    pub materia: ShopMateriaText,
}

/// Prompts selected by the shop screen.
pub struct ShopPrompts {
    /// Greeting of the root screen.
    pub welcome: &'static str,
    /// Prompt of the buy list.
    pub buy: &'static str,
    /// Prompt of the buy quantity.
    pub buy_quantity: &'static str,
    /// Prompt of the sell lists.
    pub sell: &'static str,
    /// Prompt of the sell quantity.
    pub sell_quantity: &'static str,
}

/// Fixed labels of the shop windows.
pub struct ShopLabels {
    /// Root commands in column order: buy, sell, exit.
    pub root_commands: [&'static str; 3],
    /// Sell categories in column order: item, materia.
    pub sell_categories: [&'static str; 2],
    /// Gil balance heading.
    pub gil: &'static str,
    /// Owned count heading.
    pub owned: &'static str,
    /// Equipped count heading.
    pub equipped: &'static str,
    /// Transaction total heading.
    pub total: &'static str,
    /// Quantity heading.
    pub how_many: &'static str,
    /// Heading of the gil after a transaction.
    pub gil_remaining: &'static str,
    /// Price heading of mastered materia.
    pub price_for_master: &'static str,
    /// Price heading of materia by current AP.
    pub price_through_ap: &'static str,
}

/// Equipment growth text of the shop.
pub struct ShopGrowth {
    /// Heading of the growth value.
    pub heading: &'static str,
    /// Growth rate without growth.
    pub none: &'static str,
    /// Normal growth rate.
    pub normal: &'static str,
    /// Double growth rate.
    pub double: &'static str,
    /// Triple growth rate.
    pub triple: &'static str,
}

/// Materia detail text of the shop.
pub struct ShopMateriaText {
    /// Heading of the ability list.
    pub ability_list: &'static str,
    /// Heading of the equipment effects.
    pub equip_effect: &'static str,
    /// AP heading.
    pub ap: &'static str,
    /// Heading of the AP that the next level needs.
    pub to_next_level: &'static str,
    /// Value of mastered materia.
    pub mastered: &'static str,
    /// Equipment effect statistic names.
    pub stats: MateriaStats,
    /// Effect names of independent materia.
    pub independent: IndependentEffects,
}
