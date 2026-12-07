//! Typed choices decode and update the packed configuration flags.
//!
//! Memory retains unknown bits. Invalid choice encodings read as the first
//! choice and remain unchanged until a caller explicitly replaces that choice.

use crate::MenuSettings;

/// Defines a choice and its packed read and write operations on [`MenuSettings`].
macro_rules! choice {
    ($name:ident, $get:ident, $set:ident, $shift:expr, $mask:expr,
     $(#[$doc:meta])* $first:ident = $zero:expr,
     $($(#[$variant_doc:meta])* $variant:ident = $value:expr),+ $(,)?) => {
        /// Selects behavior controlled by the saved configuration.
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum $name {
            $(#[$doc])* $first,
            $($(#[$variant_doc])* $variant),+
        }
        impl MenuSettings {
            /// Decodes the saved choice, treating an invalid encoding as the first choice.
            pub fn $get(&self) -> $name {
                let bits = u16::from_le_bytes([self.general_configuration_1, self.general_configuration_2]);
                match (bits >> $shift) & $mask {
                    $($value => $name::$variant,)+
                    _ => $name::$first,
                }
            }
            /// Replaces the saved choice while preserving every unrelated bit.
            pub fn $set(&mut self, value: $name) {
                let encoded: u16 = match value {
                    $name::$first => $zero,
                    $($name::$variant => $value,)+
                };
                let bits = u16::from_le_bytes([self.general_configuration_1, self.general_configuration_2]);
                let [low, high] = ((bits & !($mask << $shift)) | (encoded << $shift)).to_le_bytes();
                self.general_configuration_1 = low;
                self.general_configuration_2 = high;
            }
        }
    };
}

choice!(ControllerMode, controller_mode, set_controller_mode, 2, 3,
    /// Uses default physical bindings.
    Normal = 0,
    /// Uses application-owned custom physical bindings.
    Customize = 1,
);
choice!(CursorMode, cursor_mode, set_cursor_mode, 4, 3,
    /// Starts battle selections at their initial positions.
    Initial = 0,
    /// Remembers battle selections.
    Memory = 1,
);
choice!(AtbMode, atb_mode, set_atb_mode, 6, 3,
    /// Advances battle time during command selection.
    Active = 0,
    /// Uses the recommended battle waiting rules.
    Recommended = 1,
    /// Waits during battle submenu selection.
    Wait = 2,
);
choice!(CameraMode, camera_mode, set_camera_mode, 8, 3,
    /// Allows automatic battle camera changes.
    Auto = 0,
    /// Uses the fixed battle camera.
    Fixed = 1,
);
choice!(BattleHelp, battle_help, set_battle_help, 14, 1,
    /// Hides battle context help.
    Hidden = 0,
    /// Shows battle context help.
    Visible = 1,
);
choice!(MagicOrder, magic_order, set_magic_order, 10, 7,
    /// Orders Restore, Attack, Indirect magic.
    RestoreAttackIndirect = 0,
    /// Orders Restore, Indirect, Attack magic.
    RestoreIndirectAttack = 1,
    /// Orders Attack, Indirect, Restore magic.
    AttackIndirectRestore = 2,
    /// Orders Attack, Restore, Indirect magic.
    AttackRestoreIndirect = 3,
    /// Orders Indirect, Restore, Attack magic.
    IndirectRestoreAttack = 4,
    /// Orders Indirect, Attack, Restore magic.
    IndirectAttackRestore = 5,
);

impl MagicOrder {
    /// Returns the category ordering index used by menu lists.
    pub fn index(&self) -> usize {
        match self {
            Self::RestoreAttackIndirect => 0,
            Self::RestoreIndirectAttack => 1,
            Self::AttackIndirectRestore => 2,
            Self::AttackRestoreIndirect => 3,
            Self::IndirectRestoreAttack => 4,
            Self::IndirectAttackRestore => 5,
        }
    }
}
