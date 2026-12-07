//! Background rendering and background-state opcode handlers.
//!
//! This module handles field background operations:
//!
//! - **Background presentation**: `BGMOVIE` toggles background FMV playback.
//!   `BGPDH` sets a background layer Z value and `BGSCR` updates layer
//!   scroll offsets.
//! - **Background-state bytes**: `BGON`/`BGOFF`/`BGROL`/`BGRO2`/`BGCLR`
//!   update VM background-state bytes used by tile visibility masks.

use crate::command::BackgroundCommand;
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;

handlers!(
    self;
    /// Enable or disable the movie background
    BgMovie {setting: BinarySwitch}  {
        self.send_background(BackgroundCommand::SetBackgroundMovieState {
            enabled: setting.enabled(),
        });
    },

    /// Set the Z depth of layer 2 or 3
    BgPdh {bank: HighNibbleBank, layer: BackgroundDepthLayer, depth: i16}  {
        let z = self.memory().read_i16(bank.id(), *depth);

        self.send_background(BackgroundCommand::SetBackgroundLayerZ {
            layer: *layer,
            z,
        });
    },

    /// Set the scroll of layer 2 or 3
    BgScr {banks: BankPair, layer: BackgroundDepthLayer, x: i16, y: i16}  {
        let x = self.memory().read_i16(banks.high(), *x);
        let y = self.memory().read_i16(banks.low(), *y);

        self.send_background(BackgroundCommand::SetBackgroundScroll {
            layer: *layer,
            x,
            y,
        });
    },

    /// Set a bit on a background-state byte.
    BgOn {banks: BankPair, background_state_id: u8, background_state_bit: u8}  {
        let background_state_id = self
            .memory()
            .read_u8(banks.high(), *background_state_id);
        let background_state_bit = self
            .memory()
            .read_u8(banks.low(), *background_state_bit);
        let Some(bit_mask) = 1u8.checked_shl(u32::from(background_state_bit)) else {
            warn_state!(self, "background-state bit out of bounds"; background_state_id, background_state_bit);
            return;
        };

        let value = self.background_state().read(background_state_id) | bit_mask;
        let value = self.background_state_mut().write(background_state_id, value);

        self.send_background(BackgroundCommand::BackgroundChange {
            background_state_id,
            value,
        });
    },

    /// Clear a bit from a background-state byte.
    BgOff {banks: BankPair, background_state_id: u8, background_state_bit: u8}  {
        let background_state_id = self
            .memory()
            .read_u8(banks.high(), *background_state_id);
        let background_state_bit = self
            .memory()
            .read_u8(banks.low(), *background_state_bit);
        let Some(bit_mask) = 1u8.checked_shl(u32::from(background_state_bit)) else {
            warn_state!(self, "background-state bit out of bounds"; background_state_id, background_state_bit);
            return;
        };

        let value = self.background_state().read(background_state_id) & !bit_mask;
        let value = self.background_state_mut().write(background_state_id, value);

        self.send_background(BackgroundCommand::BackgroundChange {
            background_state_id,
            value,
        });
    },

    /// Rotate a background-state byte left by one bit.
    BgRol {bank: Bank, background_state_id: u8}  {
        let background_state_id = self.memory().read_u8(bank.id(), *background_state_id);
        let value = self.background_state().read(background_state_id).rotate_left(1);
        let value = self.background_state_mut().write(background_state_id, value);

        self.send_background(BackgroundCommand::BackgroundChange {
            background_state_id,
            value,
        });
    },

    /// Rotate a background-state byte right by one bit.
    BgRol2 {bank: Bank, background_state_id: u8}  {
        let background_state_id = self.memory().read_u8(bank.id(), *background_state_id);
        let value = self.background_state().read(background_state_id).rotate_right(1);
        let value = self.background_state_mut().write(background_state_id, value);

        self.send_background(BackgroundCommand::BackgroundChange {
            background_state_id,
            value,
        });
    },

    /// Clear a background-state byte.
    BgClr {bank: Bank, background_state_id: u8}  {
        let background_state_id = self.memory().read_u8(bank.id(), *background_state_id);
        self.background_state_mut().write(background_state_id, 0);

        self.send_background(BackgroundCommand::BackgroundChange {
            background_state_id,
            value: 0,
        });
    },
);
