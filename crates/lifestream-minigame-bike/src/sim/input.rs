//! Holds the player input of a simulation frame.

/// Holds the buttons of a frame.
///
/// The presentation fills it from the semantic player input. A locked
/// simulation uses the default value without buttons.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BikeInput {
    /// Ok was pressed in this frame.
    pub ok: bool,
    /// Switch was pressed in this frame.
    pub switch: bool,
    /// Up is held.
    pub up: bool,
    /// Down is held.
    pub down: bool,
    /// Left is held.
    pub left: bool,
    /// Right is held.
    pub right: bool,
}

impl BikeInput {
    /// Returns the road-relative steering angle of the D-pad, or `None`.
    ///
    /// `0` points right and `0x400` forward. Left overrides Right. Without a
    /// horizontal direction Down overrides Up; with one, Up overrides Down.
    pub(crate) fn direction(&self) -> Option<i32> {
        let diagonal = |up: i32, down: i32, level: i32| {
            if self.up {
                up
            } else if self.down {
                down
            } else {
                level
            }
        };
        if self.left {
            Some(diagonal(0x600, 0xa00, 0x800))
        } else if self.right {
            Some(diagonal(0x200, 0xe00, 0))
        } else if self.down {
            Some(0xc00)
        } else if self.up {
            Some(0x400)
        } else {
            None
        }
    }
}
