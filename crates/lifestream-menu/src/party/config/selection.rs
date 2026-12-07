//! Config selectors identify fixed choices independently of display coordinates.

/// Identifies the selected config row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConfigRow {
    /// Selects window color.
    WindowColor,
    /// Selects sound.
    Sound,
    /// Selects controller.
    Controller,
    /// Selects cursor.
    Cursor,
    /// Selects atb.
    Atb,
    /// Selects battle speed.
    BattleSpeed,
    /// Selects battle message.
    BattleMessage,
    /// Selects field message.
    FieldMessage,
    /// Selects camera.
    Camera,
    /// Selects magic order.
    MagicOrder,
}
impl ConfigRow {
    /// Choices in the displayed order.
    pub(super) const ALL: [Self; 10] = [
        Self::WindowColor,
        Self::Sound,
        Self::Controller,
        Self::Cursor,
        Self::Atb,
        Self::BattleSpeed,
        Self::BattleMessage,
        Self::FieldMessage,
        Self::Camera,
        Self::MagicOrder,
    ];
    /// Converts this selection to its displayed index.
    pub(super) fn index(&self) -> usize {
        match self {
            Self::WindowColor => 0,
            Self::Sound => 1,
            Self::Controller => 2,
            Self::Cursor => 3,
            Self::Atb => 4,
            Self::BattleSpeed => 5,
            Self::BattleMessage => 6,
            Self::FieldMessage => 7,
            Self::Camera => 8,
            Self::MagicOrder => 9,
        }
    }
    /// Moves by signed rows with wrapping at the first and last choices.
    pub(super) fn adjacent(&self, direction: i8) -> Self {
        let index = (self.index() as i16 + i16::from(direction)).rem_euclid(Self::ALL.len() as i16)
            as usize;
        Self::ALL.get(index).cloned().unwrap_or(*self)
    }
}

/// Identifies the selected color corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ColorCorner {
    /// Selects upper left.
    UpperLeft,
    /// Selects upper right.
    UpperRight,
    /// Selects lower left.
    LowerLeft,
    /// Selects lower right.
    LowerRight,
}
impl ColorCorner {
    /// Converts this selection to its displayed index.
    pub(super) fn index(&self) -> usize {
        match self {
            Self::UpperLeft => 0,
            Self::UpperRight => 1,
            Self::LowerLeft => 2,
            Self::LowerRight => 3,
        }
    }
}

/// Identifies the selected color component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ColorComponent {
    /// Selects red.
    Red,
    /// Selects green.
    Green,
    /// Selects blue.
    Blue,
}
impl ColorComponent {
    /// Choices in the displayed order.
    pub(super) const ALL: [Self; 3] = [Self::Red, Self::Green, Self::Blue];
    /// Converts this selection to its displayed index.
    pub(super) fn index(&self) -> usize {
        match self {
            Self::Red => 0,
            Self::Green => 1,
            Self::Blue => 2,
        }
    }
    /// Moves by signed rows with wrapping at the first and last choices.
    pub(super) fn adjacent(&self, direction: i8) -> Self {
        let index = (self.index() as i16 + i16::from(direction)).rem_euclid(Self::ALL.len() as i16)
            as usize;
        Self::ALL.get(index).cloned().unwrap_or(*self)
    }
}

/// Identifies the selected sound channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SoundChannel {
    /// Selects music.
    Music,
    /// Selects effects.
    Effects,
}
impl SoundChannel {
    /// Converts this selection to its displayed index.
    pub(super) fn index(&self) -> usize {
        match self {
            Self::Music => 0,
            Self::Effects => 1,
        }
    }
}

/// Identifies the selected binding device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BindingDevice {
    /// Selects keyboard.
    Keyboard,
    /// Selects gamepad.
    Gamepad,
}
impl BindingDevice {
    /// Converts this selection to its displayed index.
    pub(super) fn index(&self) -> usize {
        match self {
            Self::Keyboard => 0,
            Self::Gamepad => 1,
        }
    }
}
