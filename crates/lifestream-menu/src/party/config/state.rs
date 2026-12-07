//! Config selectors retain temporary editing state during the party session.

use super::selection::{BindingDevice, ColorComponent, ColorCorner, ConfigRow, SoundChannel};
use lifestream_formats::WindowCornerColors;
use lifestream_state::FF7Memory;

/// Selects the active Config interaction panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Focus {
    /// Selects a root configuration row.
    Root,
    /// Selects a corner of the color preview.
    Corner,
    /// Adjusts an RGB component of the selected corner.
    Component,
    /// Adjusts music or effect volume.
    Sound,
    /// Selects an action and physical input column.
    Bindings,
    /// Waits for the input subsystem to assign the selected binding.
    Capture,
}

/// Owns Config selection and uncommitted window colors until the screen closes.
#[derive(Debug)]
pub(crate) struct ConfigMenuState {
    /// Root selection in the ten-row menu.
    pub(super) row: ConfigRow,
    /// Active editor selected by menu input.
    pub(super) focus: Focus,
    /// Preview colors committed when leaving corner selection.
    pub(super) colors: WindowCornerColors,
    /// Selected corner in row-major order, `0..4`.
    pub(super) corner: ColorCorner,
    /// Selected RGB component, `0..3`.
    pub(super) component: ColorComponent,
    /// Selected volume row, `0..2`.
    pub(super) sound: SoundChannel,
    /// Selected binding action, `0..14`.
    pub(super) binding: usize,
    /// Device column, keyboard zero or gamepad one.
    pub(super) column: BindingDevice,
    /// Last sampled native menu frame at sixty updates per real second.
    pub(super) slider_frame: Option<u64>,
}

impl ConfigMenuState {
    /// Initializes selectors and copies the current window colors for preview.
    pub(crate) fn new(memory: &FF7Memory) -> Self {
        Self {
            row: ConfigRow::WindowColor,
            focus: Focus::Root,
            colors: memory.window_corner_colors().clone(),
            corner: ColorCorner::UpperLeft,
            component: ColorComponent::Red,
            sound: SoundChannel::Music,
            binding: 0,
            column: BindingDevice::Keyboard,
            slider_frame: None,
        }
    }
}
