//! Defines the battle HUD text of the game executable.

/// Text of the battle HUD.
pub struct BattleText {
    /// Status names indexed by status bit 0 through 26. Unnamed bits are empty.
    pub statuses: [&'static str; 27],
    /// Title of the pause window.
    pub pause: &'static str,
    /// Text of the gil raise window.
    pub raise: RaiseText,
    /// Text of the party switch window.
    pub party_switch: PartySwitchText,
    /// Text of the Battle Square windows.
    pub square: SquareText,
}

/// Text of the gil raise window.
pub struct RaiseText {
    /// Question of the window.
    pub question: &'static str,
    /// Heading of the selected gil.
    pub gil: &'static str,
    /// Heading of the gil after the raise.
    pub after: &'static str,
    /// Heading of the gil on hand.
    pub on_hand: &'static str,
}

/// Text of the party switch window.
pub struct PartySwitchText {
    /// Question of the window.
    pub question: &'static str,
    /// Choice that ends the battle.
    pub leave: &'static str,
    /// Choice that continues the battle.
    pub stay: &'static str,
}

/// Text of the Battle Square windows.
pub struct SquareText {
    /// Result text of handicap icons 0 through 23.
    pub handicaps: [&'static str; 24],
    /// Greeting of a won round.
    pub great: &'static str,
    /// Question after a won round.
    pub keep_going: &'static str,
    /// Choice row of the question. The executable holds both choices in one slot.
    pub choices: &'static str,
    /// Heading of the battle points.
    pub current_points: &'static str,
    /// Prompt of the handicap slot.
    pub slot_start: &'static str,
    /// Line after a declined handicap.
    pub go_for_it: &'static str,
}
