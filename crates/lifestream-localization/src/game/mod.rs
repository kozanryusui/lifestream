//! Defines the text that the game executable holds, grouped by screen.
//!
//! `tools gen ui-text` reads every field from the text tables of an
//! executable and writes the static of its language, such as [`en`]. The
//! generator owns the executable addresses; this module owns the field
//! names and their meaning. A field that the generator does not write fails
//! the build of the generated file.

mod battle;
mod config;
pub(crate) mod de;
pub(crate) mod en;
pub(crate) mod es;
pub(crate) mod fr;
pub(crate) mod ja;
mod menu;
mod minigame;
mod party;
mod save;
mod title;

pub use battle::{BattleText, PartySwitchText, RaiseText, SquareText};
pub use config::{BindingActions, BindingText, ConfigText, MagicCategories};
pub use menu::{MenuCommands, MenuText, QuitText};
pub use minigame::{ChocoboText, SnowboardText};
pub use party::{
    ElementNames, EquipText, IndependentEffects, ItemText, LimitText, MagicText, MateriaStats,
    MateriaText, StatusNames, StatusText,
};
pub use save::{
    DefaultNames, NameEntryText, PartySelectText, SaveText, ShopGrowth, ShopLabels,
    ShopMateriaText, ShopPrompts, ShopText,
};
pub use title::TitleText;

/// Text from the text tables of the game executable.
pub struct GameText {
    /// Title screen text.
    pub title: TitleText,
    /// Main menu text.
    pub menu: MenuText,
    /// Quit window text.
    pub quit: QuitText,
    /// Config menu text.
    pub config: ConfigText,
    /// Item menu text.
    pub item: ItemText,
    /// Magic menu text.
    pub magic: MagicText,
    /// Equip menu text.
    pub equip: EquipText,
    /// Status menu text.
    pub status: StatusText,
    /// Limit menu text.
    pub limit: LimitText,
    /// Materia menu text.
    pub materia: MateriaText,
    /// Save and load screen text.
    pub save: SaveText,
    /// Party selection text.
    pub party_select: PartySelectText,
    /// Name entry text.
    pub name_entry: NameEntryText,
    /// Shop text.
    pub shop: ShopText,
    /// Battle HUD text.
    pub battle: BattleText,
    /// Snowboard HUD text.
    pub snowboard: SnowboardText,
    /// Chocobo race names.
    pub chocobo: ChocoboText,
}
