//! Dialog text placeholder resolution.
//!
//! Field dialog text contains placeholder control codes for numeric variables
//! set by `MPARA`/`MPRA2` and inline field bank data. This module replaces those
//! placeholders with concrete [`Character`] sequences using data from the field
//! banks and window text parameter storage. Map labels also expand character and
//! party names here; dialogs leave them to the receiver of the text.

/// Resolves character and party names while retaining other map-label controls.
pub use lifestream_formats::common::text::names::resolve_names as resolve_map_name_text;
use lifestream_formats::common::text::{Character, Field, Text};
use lifestream_state::FF7Memory;
use log::warn;

use crate::host::{WindowTextParameterIndex, WindowTextParameterValue};
use crate::runtime::WindowTextParameters;
use lifestream_types::WindowId;

/// Resolves placeholder control codes in a dialog character sequence.
///
/// Replaces [`Character::VariableDecimal`], [`Character::VariableHex`], and
/// [`Character::VariableDecimalPadded`] with [`Character::Unicode`] digits, which
/// select the glyphs of the font that draws the text. [`Character::InlineData`] expands to the text in the field
/// banks of `memory` at its offset, up to its length or the first `0xFF`
/// byte; it consumes no parameter slot. All other control codes pass through
/// unchanged, including [`Character::NameCharacter`] and
/// [`Character::PartyCharacterName`], which the receiver of the text expands.
///
/// Variable placeholders consume parameter slots in increasing order,
/// tracked by an internal counter that increments for each variable
/// encountered regardless of its display format.
pub fn resolve_dialog_text(
    characters: &[Character],
    text_params: &WindowTextParameters,
    window: &WindowId,
    memory: &FF7Memory,
) -> Vec<Character> {
    let mut result = Vec::with_capacity(characters.len());
    let mut param_slot: u8 = 0;

    for character in characters {
        match character {
            Character::VariableDecimal => {
                append_variable_decimal(&mut result, text_params, window, &mut param_slot);
            }
            Character::VariableHex => {
                append_variable_hex(&mut result, text_params, window, &mut param_slot);
            }
            Character::VariableDecimalPadded => {
                append_variable_decimal_padded(&mut result, text_params, window, &mut param_slot);
            }
            Character::InlineData { offset, length } => {
                match Text::<Field>::parse(&memory.read_field_bank_bytes(*offset, *length)) {
                    Ok(text) => result.extend(text.text),
                    Err(error) => warn!("Failed to parse inline dialog data: {error}"),
                }
            }
            other => {
                result.push(other.clone());
            }
        }
    }

    result
}

/// Consumes the next window text parameter slot and returns its numeric value.
///
/// Increments `param_slot` regardless of whether the slot was set.
/// Returns `None` when the slot index is out of range or was never set.
fn consume_param(
    text_params: &WindowTextParameters,
    window: &WindowId,
    param_slot: &mut u8,
) -> Option<u32> {
    let Some(index) = WindowTextParameterIndex::new(*param_slot) else {
        warn!(
            "Variable parameter slot {} out of range, skipping",
            param_slot
        );
        *param_slot = param_slot.saturating_add(1);
        return None;
    };
    *param_slot = param_slot.saturating_add(1);

    let value = text_params.get(window, index)?;
    Some(match value {
        WindowTextParameterValue::Byte(v) => u32::from(*v),
        WindowTextParameterValue::Word(v) => u32::from(*v),
    })
}

/// Appends a variable value as decimal digits without leading zeros.
///
/// This corresponds to `0xFE 0xDE` in the original game's text stepper.
fn append_variable_decimal(
    out: &mut Vec<Character>,
    text_params: &WindowTextParameters,
    window: &WindowId,
    param_slot: &mut u8,
) {
    let Some(number) = consume_param(text_params, window, param_slot) else {
        return;
    };
    out.extend(number.to_string().chars().map(Character::Unicode));
}

/// Appends a variable value as uppercase hexadecimal digits without leading zeros.
///
/// This corresponds to `0xFE 0xDF` in the original game's text stepper.
fn append_variable_hex(
    out: &mut Vec<Character>,
    text_params: &WindowTextParameters,
    window: &WindowId,
    param_slot: &mut u8,
) {
    let Some(number) = consume_param(text_params, window, param_slot) else {
        return;
    };
    out.extend(format!("{number:X}").chars().map(Character::Unicode));
}

/// Appends a variable value as a decimal right-aligned in 5 characters with spaces.
///
/// Parameters hold at most 16 bits, so the value fits the width. This corresponds
/// to `0xFE 0xE1` in the original game's text stepper.
fn append_variable_decimal_padded(
    out: &mut Vec<Character>,
    text_params: &WindowTextParameters,
    window: &WindowId,
    param_slot: &mut u8,
) {
    let Some(number) = consume_param(text_params, window, param_slot) else {
        return;
    };
    out.extend(format!("{number:>5}").chars().map(Character::Unicode));
}
