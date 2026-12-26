//! Defines the text of Lifestream features that the original game does not have.
//!
//! Every language has a handwritten static of [`LifestreamText`], such as
//! [`en`]. The strings use only characters of the game font.

pub(crate) mod de;
pub(crate) mod en;
pub(crate) mod es;
pub(crate) mod fr;
pub(crate) mod ja;

/// Text of Lifestream features, grouped by screen.
pub struct LifestreamText {
    /// Title screen text.
    pub title: TitleText,
    /// Quit window text.
    pub quit: QuitText,
    /// Config menu text.
    pub config: ConfigText,
    /// Party selection text.
    pub party_select: PartySelectText,
    /// Name entry text.
    pub name_entry: NameEntryText,
    /// Save and load screen text.
    pub save: SaveText,
    /// New Game+ carry-over window text.
    pub carry_over: CarryOverText,
    /// Graphics options text.
    pub options: OptionsText,
    /// Battle result text.
    pub battle: BattleText,
    /// Materia menu text.
    pub materia: MateriaText,
    /// Equipment text of the equip menu and the shops.
    pub equip: EquipText,
}

/// Title screen labels of Lifestream features.
pub struct TitleText {
    /// Label of the row that opens the graphics options.
    pub options: &'static str,
    /// Suffix that turns the new game label into the `NEW GAME+` label.
    pub new_game_plus_suffix: &'static str,
}

/// Quit window text of Lifestream.
pub struct QuitText {
    /// Third question line, which names the destination after quitting.
    pub return_to_desktop: &'static str,
    /// Choice below Yes and No that ends the game and opens the main screen.
    pub main_screen: &'static str,
}

/// Config menu text of Lifestream.
pub struct ConfigText {
    /// Heading of the keyboard binding column.
    pub keyboard: &'static str,
    /// Heading of the gamepad binding column.
    pub gamepad: &'static str,
    /// Help line of the key binding rows.
    pub binding_help: &'static str,
    /// Row label of the button that turns random battles off and on.
    pub encounters: &'static str,
}

/// Party selection text of Lifestream.
pub struct PartySelectText {
    /// Instruction for a party of one.
    pub party_of_one: &'static str,
    /// Size instruction of a party split, whose parties close on one to three members.
    pub party_of_one_or_more: &'static str,
}

/// Name entry text of Lifestream.
pub struct NameEntryText {
    /// Prompt above the name.
    pub prompt: &'static str,
    /// Command that switches the Japanese character grid between its kana sets.
    ///
    /// Empty in other languages, whose grids have one set.
    pub kana_switch: &'static str,
}

/// Save and load screen text of Lifestream.
pub struct SaveText {
    /// Notice of a slot that the save file does not hold.
    pub unknown_location: &'static str,
    /// Message for a save slot that cannot be selected.
    pub invalid_slot: &'static str,
}

/// New Game+ carry-over window text.
pub struct CarryOverText {
    /// Window title.
    pub title: &'static str,
    /// Equipment category.
    pub equipment: &'static str,
    /// Accessories category.
    pub accessories: &'static str,
    /// Items category.
    pub items: &'static str,
    /// Sources category.
    pub sources: &'static str,
    /// Levels category.
    pub levels: &'static str,
    /// Limits category.
    pub limits: &'static str,
    /// Command that starts the new game.
    pub start: &'static str,
}

/// Graphics options text.
pub struct OptionsText {
    /// Screen title.
    pub title: &'static str,
    /// Row labels in display order: display, aspect ratio, resolution, anti-aliasing, frame rate, stream API, language.
    pub rows: [&'static str; 7],
    /// Help lines of the rows in display order.
    pub help: [&'static str; 7],
    /// Windowed display value.
    pub windowed: &'static str,
    /// Borderless display value.
    pub borderless: &'static str,
    /// Aspect ratio value that follows the monitor.
    pub monitor: &'static str,
    /// Anti-aliasing value without smoothing and stream API value without a server.
    pub off: &'static str,
    /// Frame rate value without a limit.
    pub unlimited: &'static str,
    /// Frame rate value that limits drawing to 30 frames per second, and to 15 in battles.
    pub original: &'static str,
    /// Stream API value that lets programs read the game state.
    pub read_only: &'static str,
    /// Stream API value that also lets programs run actions.
    pub read_and_actions: &'static str,
    /// Lines of the message box that rejects a language without installed files.
    /// Names of the languages in [`lifestream_vfs::Language::ALL`] order, in characters that the font shows.
    pub language_names: [&'static str; 5],
    /// Message box that rejects a language that the game data does not hold.
    pub language_unavailable: [&'static str; 2],
}

/// Battle result text of Lifestream.
pub struct BattleText {
    /// Notice of a drop selection above the inventory capacity.
    pub inventory_full: &'static str,
}

/// Materia menu text of Lifestream.
pub struct MateriaText {
    /// Command family of the Check grid.
    pub command: &'static str,
}

/// Equipment text of Lifestream.
pub struct EquipText {
    /// Materia growth label of equipment whose materia gains four times the AP.
    pub growth_quadruple: &'static str,
}
