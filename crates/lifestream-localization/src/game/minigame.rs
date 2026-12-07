//! Defines the minigame text of the game executable.

/// Names of the chocobo race, in field text encoding without a terminator.
pub struct ChocoboText {
    /// Runner names; the table length differs per language.
    pub runner_names: &'static [&'static [u8]],
    /// Prize names per prize slot.
    pub prize_names: &'static [&'static [u8]],
}

/// Text of the snowboard HUD, in the byte codes of the snowboard font.
pub struct SnowboardText {
    /// Label before the best time.
    pub best: &'static [u8],
    /// Pause label of the story run.
    pub pause: &'static [u8],
    /// Record list title. The standalone word `A` holds the course letter.
    pub course_record: &'static [u8],
    /// Result row labels.
    pub result_labels: [&'static [u8]; 5],
    /// Result row value suffixes.
    pub result_suffixes: [&'static [u8]; 5],
    /// Record list rank labels.
    pub ranks: [&'static [u8]; 5],
    /// Labels of the menus: pause, timed pause, options, ghost, surface and result.
    pub menus: [&'static [&'static [u8]]; 6],
}
