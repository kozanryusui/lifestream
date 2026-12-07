//! MenuSettings rows translate typed memory choices to display indices.

use super::selection::ConfigRow;
use lifestream_localization::game::{ConfigText, MagicCategories};
use lifestream_state::{AtbMode, CameraMode, ControllerMode, CursorMode, MagicOrder, MenuSettings};

/// Magic category that a magic order arranges.
pub(super) enum MagicCategory {
    /// Restorative magic.
    Restore,
    /// Attack magic.
    Attack,
    /// Indirect magic.
    Indirect,
}

impl MagicCategory {
    /// Returns the label of the category.
    pub(super) fn label(&self, text: &MagicCategories) -> &'static str {
        match self {
            Self::Restore => text.restore,
            Self::Attack => text.attack,
            Self::Indirect => text.indirect,
        }
    }
}

/// Magic categories in the original six-choice order.
pub(super) const MAGIC: [[MagicCategory; 3]; 6] = {
    use MagicCategory::{Attack, Indirect, Restore};
    [
        [Restore, Attack, Indirect],
        [Restore, Indirect, Attack],
        [Attack, Indirect, Restore],
        [Attack, Restore, Indirect],
        [Indirect, Restore, Attack],
        [Indirect, Attack, Restore],
    ]
};

/// Returns the number of choices and the active index of a discrete choice row.
pub(super) fn selected(config: &MenuSettings, row: &ConfigRow) -> (usize, usize) {
    match row {
        ConfigRow::Controller => (
            2,
            usize::from(config.controller_mode() == ControllerMode::Customize),
        ),
        ConfigRow::Cursor => (2, usize::from(config.cursor_mode() == CursorMode::Memory)),
        ConfigRow::Atb => (
            3,
            match config.atb_mode() {
                AtbMode::Active => 0,
                AtbMode::Recommended => 1,
                AtbMode::Wait => 2,
            },
        ),
        ConfigRow::Camera => (2, usize::from(config.camera_mode() == CameraMode::Fixed)),
        ConfigRow::MagicOrder => (MAGIC.len(), config.magic_order().index()),
        _ => (0, 0),
    }
}

/// Returns the choice labels of a row that shows its choices side by side.
pub(super) fn labels(text: &'static ConfigText, row: &ConfigRow) -> &'static [&'static str] {
    match row {
        ConfigRow::Controller => &text.controller,
        ConfigRow::Cursor => &text.cursor,
        ConfigRow::Atb => &text.atb,
        ConfigRow::Camera => &text.camera,
        _ => &[],
    }
}

/// Changes a discrete choice with endpoint clamping and preservation of other bits.
pub(super) fn adjust(config: &mut MenuSettings, row: &ConfigRow, direction: i8) -> bool {
    let (count, previous) = selected(config, row);
    if count == 0 {
        return false;
    }
    let next = (previous as i16 + i16::from(direction)).clamp(0, count as i16 - 1) as usize;
    if next == previous {
        return false;
    }
    match row {
        ConfigRow::Controller => config.set_controller_mode(if next == 0 {
            ControllerMode::Normal
        } else {
            ControllerMode::Customize
        }),
        ConfigRow::Cursor => config.set_cursor_mode(if next == 0 {
            CursorMode::Initial
        } else {
            CursorMode::Memory
        }),
        ConfigRow::Atb => config.set_atb_mode(match next {
            0 => AtbMode::Active,
            1 => AtbMode::Recommended,
            _ => AtbMode::Wait,
        }),
        ConfigRow::Camera => config.set_camera_mode(if next == 0 {
            CameraMode::Auto
        } else {
            CameraMode::Fixed
        }),
        ConfigRow::MagicOrder => config.set_magic_order(match next {
            0 => MagicOrder::RestoreAttackIndirect,
            1 => MagicOrder::RestoreIndirectAttack,
            2 => MagicOrder::AttackIndirectRestore,
            3 => MagicOrder::AttackRestoreIndirect,
            4 => MagicOrder::IndirectRestoreAttack,
            _ => MagicOrder::IndirectAttackRestore,
        }),
        _ => return false,
    }
    true
}
