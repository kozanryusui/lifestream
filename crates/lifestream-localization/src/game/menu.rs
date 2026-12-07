//! Defines the main menu and quit window text of the game executable.

/// Labels of the main menu and its character rows.
pub struct MenuText {
    /// Labels of the main menu commands.
    pub commands: MenuCommands,
    /// Play time heading.
    pub time: &'static str,
    /// Gil heading.
    pub gil: &'static str,
    /// Heading of the experience gauge.
    pub next_level: &'static str,
    /// Heading of the Limit level value.
    pub limit_level: &'static str,
    /// Title of the tutorial window.
    pub tutorial: &'static str,
    /// Notice of a level gain.
    pub level_up: &'static str,
    /// Fury status marker of a character row.
    pub fury: &'static str,
    /// Sadness status marker of a character row.
    pub sadness: &'static str,
}

/// Labels of the main menu commands, which also title their submenus.
pub struct MenuCommands {
    /// Item command.
    pub item: &'static str,
    /// Magic command.
    pub magic: &'static str,
    /// Materia command.
    pub materia: &'static str,
    /// Equip command.
    pub equip: &'static str,
    /// Status command.
    pub status: &'static str,
    /// Order command.
    pub order: &'static str,
    /// Limit command.
    pub limit: &'static str,
    /// Config command.
    pub config: &'static str,
    /// PHS command.
    pub phs: &'static str,
    /// Save command.
    pub save: &'static str,
    /// Quit command.
    pub quit: &'static str,
}

/// Text of the quit confirmation window.
pub struct QuitText {
    /// First question line.
    pub question: &'static str,
    /// Second question line with the game name.
    pub game: &'static str,
    /// Confirming choice.
    pub yes: &'static str,
    /// Declining choice.
    pub no: &'static str,
}
