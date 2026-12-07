//! Window, dialog, and menu opcode handlers.
//!
//! FF7 field UI opcodes address four dialog windows (IDs `0..=3`) that can be
//! independently created, positioned, styled, and closed. `MESSAGE` and `ASK`
//! block the calling entity until the player closes the window. `ASK` also
//! disables player movement until a selection is reported.
//!
//! - `WINDOW`: Create or resize a window.
//! - `MESSAGE`: Show text and block until dismissed.
//! - `ASK`: Show selectable choices, block until selection, and gate player movement.
//!
//! A window that shows a `MESSAGE` or `ASK` belongs to the calling script
//! until it closes. A `MESSAGE` or `ASK` of another script on the same window
//! waits until then. Field `tin_4` exercises this: talking to an NPC while
//! another dialog is open must not stream into the open window.
//! - `WMODE`: Set window style (normal, borderless, transparent).
//! - `WSPCL`: Overlay a clock or numeric counter on a window.
//! - `MENU`: Open a game menu (shop, save, name entry, etc.) or stop the active movie.

use crate::command::{BattleCommand, MovementCommand, MovieCommand, UiCommand};
use crate::handler_macros::{handlers, warn_state};
use crate::host::{WindowCorner, WindowTextParameterIndex, WindowTextParameterValue};
use crate::opcode::*;
use crate::wait_condition::WaitCondition;
use lifestream_formats::WindowColor;
use lifestream_state::CountdownTimer;
use lifestream_types::{MenuType, WindowId, WindowMode};

handlers!(
    self;
    /// Create a new dialog window with the given ID, position, and size.
    Window {window: WindowId, x: i16, y: i16, w: u16, h: u16}  {
        self.send_ui(UiCommand::CreateWindow {
            window: *window,
            x: *x,
            y: *y,
            w: *w,
            h: *h,
        });
    },

    /// Show a text dialog and block until the player dismisses it.
    Message {window: WindowId, dialog: u8}  {
        if self.dialog_state().is_window_open(window) {
            self.retry_current_opcode_and_yield();
            return;
        }
        let Some(text) = self.resolve_dialog(window, *dialog) else {
            warn_state!(self, "MESSAGE dialog {} not found", dialog);
            return;
        };
        self.dialog_state_mut().mark_window_open(window);
        self.send_ui(UiCommand::ShowMessage {
            window: *window,
            text,
        });
        let retry_pc = self.executing_pc();
        self.wait(WaitCondition::message_closed(*window, retry_pc));
    },

    /// Show a selectable choice dialog and block movement until the player picks one.
    ///
    /// Movement stays disabled while the choice waits. The selection enables
    /// it again from the last [`FieldOpcode::UC`] setting, including a `UC`
    /// that another script ran meanwhile.
    Ask {bank: Bank, window: WindowId, dialog: u8, first: u8, last: u8, address: u8}  {
        if self.dialog_state().is_window_open(window) {
            self.retry_current_opcode_and_yield();
            return;
        }
        let Some(text) = self.resolve_dialog(window, *dialog) else {
            warn_state!(self, "ASK dialog {} not found", dialog);
            return;
        };
        self.set_movement_control_enabled(false);
        self.dialog_state_mut().mark_window_open(window);
        // A selection from an earlier window must not answer this choice.
        self.signals_mut().ask_selections[window.as_index()] = None;
        self.send_ui(UiCommand::ShowAsk {
            window: *window,
            text,
            first: *first,
            last: *last,
        });
        self.send_movement(MovementCommand::MovementControl {
            enabled: false,
        });
        let retry_pc = self.executing_pc();
        self.wait(WaitCondition::ask_selection(
            *window,
            bank.clone(),
            *address,
            retry_pc,
        ));
    },

    /// Set the window's visual style (normal, borderless, transparent).
    ///
    /// The raw WMODE `no_interact` operand sets `wmode_flags` bit 0 in
    /// the original engine. When that bit is set, the window skips the
    /// confirm-button wait at end-of-text.
    WMode {window: WindowId, mode: WindowMode, no_interact: BinarySwitch}  {
        self.send_ui(UiCommand::SetWindowMode {
            window: *window,
            mode: *mode,
            interactable: !no_interact.enabled(),
        });
    },

    /// Reposition a window by translation coordinates.
    WMove {window: WindowId, x: i16, y: i16}  {
        self.send_ui(UiCommand::MoveWindowRaw {
            window: *window,
            x: *x,
            y: *y,
        });
    },

    /// Reset a window to default position, style, and special data.
    WRest {window: WindowId}  {
        self.send_ui(UiCommand::RestoreWindow {
            window: *window,
        });
    },

    /// Request a window close without waiting for the close animation.
    /// Script execution continues immediately.
    WClse {window: WindowId}  {
        self.send_ui(UiCommand::CloseWindow {
            window: *window,
        });
    },

    /// Request a window close and block until the close animation finishes.
    WCls {window: WindowId}  {
        self.send_ui(UiCommand::CloseWindow {
            window: *window,
        });
        self.wait(WaitCondition::dialog_closed(*window));
    },

    /// Resize and/or reposition a window.
    ///
    /// If the window has no owner, behaves like [`WINDOW`](UiCommand::CreateWindow):
    /// stores the new geometry for use by the next `MESSAGE`/`ASK`. If the
    /// window is already active, closes the existing dialog so the next
    /// `MESSAGE`/`ASK` reopens with the updated geometry.
    WSizW {window: WindowId, x: i16, y: i16, w: u16, h: u16}  {
        self.send_ui(UiCommand::ResizeWindowSync {
            window: *window,
            x: *x,
            y: *y,
            w: *w,
            h: *h,
        });
    },

    /// Overlay a clock or numeric counter on top of a window.
    WSpcl {window: WindowId, special_type: WindowSpecialType, x: u8, y: u8}  {
        self.send_ui(UiCommand::SetWindowSpecial {
            window: *window,
            special_type: *special_type,
            x: *x,
            y: *y,
        });
    },

    /// Set the numeric value and digit count for a window number.
    /// `WNumb` stores the number as two 16-bit words in FF7 memory.
    WNumb {banks: BankPair, window: WindowId, value_low: u16, value_high: u16, digits: u8}  {
        let value_low = self.memory().read_u16(banks.high(), *value_low);
        let value_high = self.memory().read_u16(banks.low(), *value_high);
        let value = u32::from(value_low) | (u32::from(value_high) << 16);

        self.send_ui(UiCommand::SetWindowNumber {
            window: *window,
            value,
            digits: *digits,
        });
    },

    /// Set the timer values shown by a timer-style window special.
    StTim {hm_banks: BankPair, s_bank: LowNibbleBank, hours: u8, minutes: u8, seconds: u8}  {
        let hours = self.memory().read_u8(hm_banks.high(), *hours);
        let minutes = self.memory().read_u8(hm_banks.low(), *minutes);
        let seconds = self.memory().read_u8(s_bank.id(), *seconds);

        let timer = CountdownTimer::from_components(hours, minutes, seconds);
        timer.write_to_memory(self.memory());
        self.set_countdown_timer(timer);
    },

    /// Read a window corner color from the savemap into script memory.
    ///
    /// The corner colors are stored in the savemap's `window_corner_colors`
    /// block (`0x0048..0x0053`). GWCOL reads a corner by index and writes
    /// the RGB triplet back into banked script memory addresses.
    GWcol {first_banks: BankPair, second_banks: BankPair, corner: u8, r: u8, g: u8, b: u8}  {
        let corner = self.memory().read_u8(first_banks.high(), *corner);
        let Some(corner) = WindowCorner::from_raw(corner) else {
            warn_state!(self, "invalid GWCOL window corner");
            return;
        };
        let color =
            *self.memory().savemap().window_corner_colors.get(corner.as_index());

        self.write_u8(first_banks.low(), *r, color.r);
        self.write_u8(second_banks.high(), *g, color.g);
        self.write_u8(second_banks.low(), *b, color.b);
    },

    /// Write a window corner color to the savemap and notify the host.
    ///
    /// SWCOL updates the savemap's `window_corner_colors` block so
    /// subsequent GWCOL calls see the new value, then emits a
    /// [`UiCommand::SetWindowColor`] so the host can update the visible
    /// window gradient.
    SWcol {first_banks: BankPair, second_banks: BankPair, corner: u8, r: u8, g: u8, b: u8}  {
        let corner = self.memory().read_u8(first_banks.high(), *corner);
        let Some(corner) = WindowCorner::from_raw(corner) else {
            warn_state!(self, "invalid SWCOL window corner");
            return;
        };
        let r = self.memory().read_u8(first_banks.low(), *r);
        let g = self.memory().read_u8(second_banks.high(), *g);
        let b = self.memory().read_u8(second_banks.low(), *b);

        self.memory()
            .window_corner_colors_mut()
            .set(corner.as_index(), WindowColor::new(r, g, b));
        self.send_ui(UiCommand::SetWindowColor { corner, r, g, b });
    },

    /// Set an 8-bit dialog variable parameter for a window message.
    MPara {banks: BankPair, window: WindowId, index: u8, value: u8}  {
        let index = self.memory().read_u8(banks.high(), *index);
        let Some(index) = WindowTextParameterIndex::new(index) else {
            warn_state!(self, "invalid MPARA window text parameter index");
            return;
        };
        let value = self.memory().read_u8(banks.low(), *value);

        self.window_text_parameters_mut().set(
            window,
            index,
            WindowTextParameterValue::Byte(value),
        );
    },

    /// Set a 16-bit dialog variable parameter for a window message.
    MPra2 {banks: BankPair, window: WindowId, index: u8, value: u16}  {
        let index = self.memory().read_u8(banks.high(), *index);
        let Some(index) = WindowTextParameterIndex::new(index) else {
            warn_state!(self, "invalid MPRA2 window text parameter index");
            return;
        };
        let value = self.memory().read_u16(banks.low(), *value);

        self.window_text_parameters_mut().set(
            window,
            index,
            WindowTextParameterValue::Word(value),
        );
    },

    /// Set the savemap location name shown by menus to a resolved dialog entry.
    MpNam {dialog_id: u8}  {
        let Some(characters) = self
            .dialog_state()
            .dialog(*dialog_id)
            .map(|dialog| dialog.text.clone())
        else {
            warn_state!(self, "invalid MPNAM dialog id {}", dialog_id);
            self.memory().set_current_location_name(&[]);
            return;
        };
        let text = self.resolve_map_name(&characters);
        self.memory().set_current_location_name(&text);
    },

    /// Open a game menu screen (shop, save, name entry, etc.).
    ///
    /// Every request removes the dialog windows before the next tick.
    /// [`MenuType::AbortMovie`] stops the active movie instead of a menu. The `MENU`
    /// and a `MOVIE` that waits for that movie both resume on the same movie
    /// completion signal (fields `lastmap` and `white2`).
    Menu {bank: Bank, menu_type: MenuKind, param: u8}  {
        let param = self.memory().read_u8(bank.id(), *param);
        let menu_type = match menu_request(menu_type, param) {
            Ok(menu_type) => menu_type,
            Err(error) => {
                warn_state!(self, "invalid MENU parameter for {:?}: {}", menu_type, error);
                return;
            }
        };

        // Every menu request removes the dialog windows before the next tick.
        self.send_ui(UiCommand::ResetWindows);
        if menu_type == MenuType::AbortMovie {
            self.signals_mut().movie_complete = false;
            self.send_movie(MovieCommand::StopMovie);
            self.wait(WaitCondition::movie_complete());
            return;
        }

        self.send_ui(UiCommand::OpenMenu { menu_type });
        self.signals_mut().menu_complete = false;
        self.wait(WaitCondition::menu_complete());
    },

    /// Enable or disable the player's ability to open the main menu.
    Menu2 {setting: InvertedBinarySwitch}  {
        self.send_ui(UiCommand::SetMenuState {
            enabled: setting.enabled(),
        });
    },

    /// WROW: Set window height from a row count.
    ///
    /// The original computes pixel height as `rows * 0x10 + 9` and passes
    /// it to the window system via `field_window_set_row_height`.
    WRow {window: WindowId, rows: u8}  {
        let height = u16::from(*rows) * 16 + 9;
        self.send_ui(UiCommand::SetWindowHeight {
            window: *window,
            height,
        });
    },

    /// Removes the dialog windows, opens the tutorial and waits until its menu session closes.
    Tutor {tutorial_id: u8}  {
        let map = self.current_field_id();
        self.send_ui(UiCommand::ResetWindows);
        self.send_ui(UiCommand::ShowTutorial {
            map,
            tutorial_id: *tutorial_id,
        });
        self.signals_mut().menu_complete = false;
        self.wait(WaitCondition::menu_complete());
    },

    /// Trigger the game over screen.
    GameOver {}  {
        self.send_battle(BattleCommand::GameOver);
    },
);
