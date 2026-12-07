//! UI-domain commands.

use lifestream_formats::common::text::Character;

use crate::host::WindowCorner;
use crate::opcode::WindowSpecialType;
use lifestream_types::{MenuType, WindowId, WindowMode};

/// A UI command for the host.
#[derive(Debug, Clone, PartialEq)]
pub enum UiCommand {
    /// Create or resize a dialog window.
    CreateWindow {
        window: WindowId,
        x: i16,
        y: i16,
        w: u16,
        h: u16,
    },
    /// Show dialog text in a window. The text has all placeholders resolved.
    ShowMessage {
        window: WindowId,
        text: Vec<Character>,
    },
    /// Show selectable dialog choices in a window. The text has all
    /// placeholders resolved.
    ShowAsk {
        window: WindowId,
        text: Vec<Character>,
        first: u8,
        last: u8,
    },
    /// Close a dialog window.
    CloseWindow { window: WindowId },
    /// Update window style and interactability.
    SetWindowMode {
        window: WindowId,
        mode: WindowMode,
        interactable: bool,
    },
    /// Update window geometry. Closes any active dialog on the slot.
    ResizeWindowSync {
        window: WindowId,
        x: i16,
        y: i16,
        w: u16,
        h: u16,
    },
    /// Set window special behavior.
    SetWindowSpecial {
        window: WindowId,
        special_type: WindowSpecialType,
        x: u8,
        y: u8,
    },
    /// Set the resolved numeric value and digit count for a window number.
    SetWindowNumber {
        window: WindowId,
        value: u32,
        digits: u8,
    },
    /// Opens a menu screen; the `MENU` script waits until the host completes it.
    OpenMenu { menu_type: MenuType },
    /// Enables or disables opening the main menu; `MENU2` sends it.
    SetMenuState { enabled: bool },
    /// Move an existing window.
    MoveWindowRaw { window: WindowId, x: i16, y: i16 },
    /// Restore a window to prior state.
    RestoreWindow { window: WindowId },
    /// Remove every dialog window at once before the next VM tick.
    ///
    /// Window geometry, mode and specials stay. The host answers with
    /// [`VmSignal::WindowReset`](crate::VmSignal::WindowReset).
    ResetWindows,
    /// Set window height in pixels. Computed from the row count as `rows * 16 + 9`.
    SetWindowHeight { window: WindowId, height: u16 },
    /// Sets the RGB color of a window gradient corner; `SWCOL` sends it.
    SetWindowColor {
        corner: WindowCorner,
        r: u8,
        g: u8,
        b: u8,
    },
    /// Opens a tutorial whose host completion releases the requesting script.
    ShowTutorial {
        /// Field id of the requesting field, from `maplist`.
        map: u16,
        /// Script tutorial number.
        tutorial_id: u8,
    },
    /// Suppress or allow the field player marker hand.
    SetPlayerMarkerSuppressed { suppressed: bool },
}
