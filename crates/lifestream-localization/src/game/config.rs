//! Defines the Config menu text of the game executable.

/// Text of the Config menu.
pub struct ConfigText {
    /// Row captions in menu order, from Window color to Magic order.
    pub rows: [&'static str; 10],
    /// Controller choices: normal, customize.
    pub controller: [&'static str; 2],
    /// Cursor choices: initial, memory.
    pub cursor: [&'static str; 2],
    /// ATB choices: active, recommended, wait.
    pub atb: [&'static str; 3],
    /// Camera angle choices: auto, fixed.
    pub camera: [&'static str; 2],
    /// Magic categories that the magic order arranges.
    pub magic: MagicCategories,
    /// Prefix of the magic order number.
    pub number: &'static str,
    /// Label at the fast end of a speed track.
    pub fast: &'static str,
    /// Label at the slow end of a speed track.
    pub slow: &'static str,
    /// Text of the key binding rows.
    pub bindings: BindingText,
}

/// Magic categories that the magic order arranges.
pub struct MagicCategories {
    /// Restorative magic.
    pub restore: &'static str,
    /// Attack magic.
    pub attack: &'static str,
    /// Indirect magic.
    pub indirect: &'static str,
}

/// Text of the key binding rows.
pub struct BindingText {
    /// Help line while the menu waits for the new key.
    pub capture: &'static str,
    /// Action labels of the binding rows.
    pub actions: BindingActions,
}

/// Action labels of the binding rows.
pub struct BindingActions {
    /// OK button.
    pub ok: &'static str,
    /// Cancel button.
    pub cancel: &'static str,
    /// Menu button.
    pub menu: &'static str,
    /// Switch button.
    pub switch: &'static str,
    /// Page up button.
    pub page_up: &'static str,
    /// Page down button.
    pub page_down: &'static str,
    /// Camera button.
    pub camera: &'static str,
    /// Target button.
    pub target: &'static str,
    /// Assist button.
    pub assist: &'static str,
    /// Start button.
    pub start: &'static str,
    /// Up direction.
    pub up: &'static str,
    /// Down direction.
    pub down: &'static str,
    /// Left direction.
    pub left: &'static str,
    /// Right direction.
    pub right: &'static str,
}
