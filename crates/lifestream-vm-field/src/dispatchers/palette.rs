//! Palette opcode handlers.
//!
//! FF7 field palette opcodes do not operate on full 256-entry BGRA palettes.
//! They mutate quantized RGB555 palette entries and then expose the visible result
//! through the host-facing active palette cache. The VM keeps the public
//! `RGB888` surface, but it performs the opcode math in quantized 5-bit space
//! so the visible colors match the original game.

use crate::command::BackgroundCommand;
use crate::current_context::CurrentContext;
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use crate::runtime::PaletteColor;
use crate::vm::{ACTIVE_PALETTE_SLOT_COUNT, FIELD_PALETTE_SLOT_COUNT, PALETTE_ENTRY_COUNT};

use lifestream_state::BankId;

/// A validated palette entry range.
struct PaletteRange {
    start: usize,
    end: usize,
}

impl PaletteRange {
    /// Builds a range from a start index and entry count.
    fn from_start_and_count(start: usize, entry_count: usize) -> Option<Self> {
        let end = start.checked_add(entry_count)?;
        if end > PALETTE_ENTRY_COUNT {
            return None;
        }

        Some(Self { start, end })
    }

    /// Builds a range that starts at entry `0`.
    fn from_entry_count(entry_count: usize) -> Option<Self> {
        Self::from_start_and_count(0, entry_count)
    }
}

/// Resolves an active palette slot id to an in-bounds index.
fn active_slot_index(slot: u8) -> Option<usize> {
    let slot_index = usize::from(slot);
    if slot_index >= ACTIVE_PALETTE_SLOT_COUNT {
        return None;
    }

    Some(slot_index)
}

/// Resolves a field palette slot id to an in-bounds index.
fn field_slot_index(slot: u8) -> Option<usize> {
    let slot_index = usize::from(slot);
    if slot_index >= FIELD_PALETTE_SLOT_COUNT {
        return None;
    }

    Some(slot_index)
}

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Copies an active palette slice into a field palette slice.
    fn copy_active_to_field_range(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        range: &PaletteRange,
    ) {
        let source_palette = self.active_palette(source_slot).clone();
        for entry_index in range.start..range.end {
            self.field_palette_mut(destination_slot)
                .set_entry(entry_index, source_palette.entry(entry_index).clone());
        }
    }

    /// Copies a field palette slice into an active palette slice.
    fn copy_field_to_active_range(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        range: &PaletteRange,
    ) {
        let source_palette = self.field_palette(source_slot).clone();
        for entry_index in range.start..range.end {
            self.active_palette_mut(destination_slot)
                .set_entry(entry_index, source_palette.entry(entry_index).clone());
        }
        self.rebuild_active_palette(destination_slot);
    }

    /// Copies a field palette slice into another field palette slice.
    fn copy_field_to_field_range(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        range: &PaletteRange,
    ) {
        let source_palette = self.field_palette(source_slot).clone();
        for entry_index in range.start..range.end {
            self.field_palette_mut(destination_slot)
                .set_entry(entry_index, source_palette.entry(entry_index).clone());
        }
    }

    /// Copies a field palette slice into another field palette slice.
    fn copy_field_to_field_slice(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        source_start: usize,
        destination_start: usize,
        entry_count: usize,
    ) {
        let source_palette = self.field_palette(source_slot).clone();
        for offset in 0..entry_count {
            self.field_palette_mut(destination_slot).set_entry(
                destination_start + offset,
                source_palette.entry(source_start + offset).clone(),
            );
        }
    }

    /// Applies an additive RGB transform across a field palette range.
    fn apply_additive_field_palette_range(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        range: &PaletteRange,
        red_delta: i16,
        green_delta: i16,
        blue_delta: i16,
    ) {
        let source_palette = self.field_palette(source_slot).clone();
        for entry_index in range.start..range.end {
            let transformed = apply_adpal_palette_color(
                source_palette.entry(entry_index),
                red_delta,
                green_delta,
                blue_delta,
            );
            self.field_palette_mut(destination_slot)
                .set_entry(entry_index, transformed);
        }
    }

    /// Applies a multiplicative RGB transform across a field palette range.
    fn apply_mppal_field_palette_range(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        range: &PaletteRange,
        red_factor: u8,
        green_factor: u8,
        blue_factor: u8,
    ) {
        let source_palette = self.field_palette(source_slot).clone();
        for entry_index in range.start..range.end {
            let source_color = source_palette.entry(entry_index);
            if source_color.is_raw_zero() {
                // Transparent entries are unaffected, so copy them over verbatim.
                self.field_palette_mut(destination_slot)
                    .set_entry(entry_index, source_color.clone());
                continue;
            }

            let transformed =
                apply_mppal_palette_color(source_color, red_factor, green_factor, blue_factor);
            self.field_palette_mut(destination_slot)
                .set_entry(entry_index, transformed);
        }
    }

    /// Rotates a field palette prefix using the original loop structure.
    fn rotate_field_palette_prefix(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        destination_start: usize,
        inclusive_end: usize,
    ) -> bool {
        let source_palette = self.field_palette(source_slot).clone();
        let mut source_index = 0usize;
        let mut destination_index = destination_start;
        while destination_index <= inclusive_end {
            if source_index >= PALETTE_ENTRY_COUNT || destination_index >= PALETTE_ENTRY_COUNT {
                return false;
            }

            self.field_palette_mut(destination_slot).set_entry(
                destination_index,
                source_palette.entry(source_index).clone(),
            );
            source_index += 1;
            destination_index += 1;
        }

        let mut source_index = inclusive_end.saturating_sub(destination_start);
        let mut destination_index = 0usize;
        while source_index <= inclusive_end {
            if source_index >= PALETTE_ENTRY_COUNT || destination_index >= PALETTE_ENTRY_COUNT {
                return false;
            }

            self.field_palette_mut(destination_slot).set_entry(
                destination_index,
                source_palette.entry(source_index).clone(),
            );
            source_index += 1;
            destination_index += 1;
        }

        true
    }

    /// Rotates a field palette subrange using the original loop structure.
    fn rotate_field_palette_subrange(
        &mut self,
        source_slot: usize,
        destination_slot: usize,
        source_start: usize,
        destination_start: usize,
        inclusive_end: usize,
    ) -> bool {
        let source_palette = self.field_palette(source_slot).clone();
        let mut source_index = source_start;
        let mut destination_index = destination_start;
        while destination_index <= inclusive_end {
            if source_index >= PALETTE_ENTRY_COUNT || destination_index >= PALETTE_ENTRY_COUNT {
                return false;
            }

            self.field_palette_mut(destination_slot).set_entry(
                destination_index,
                source_palette.entry(source_index).clone(),
            );
            source_index += 1;
            destination_index += 1;
        }

        let mut source_index = inclusive_end.saturating_sub(destination_start);
        let mut destination_index = source_start;
        while source_index <= inclusive_end {
            if source_index >= PALETTE_ENTRY_COUNT || destination_index >= PALETTE_ENTRY_COUNT {
                return false;
            }

            self.field_palette_mut(destination_slot).set_entry(
                destination_index,
                source_palette.entry(source_index).clone(),
            );
            source_index += 1;
            destination_index += 1;
        }

        true
    }

    /// Emits a palette-changed notification for active palette consumers.
    fn notify_palette_changed(&mut self, palette_index: u8) {
        self.send_background(BackgroundCommand::PaletteChanged { palette_index });
    }
}

handlers!(
    self;
    /// `STPAL`: Copy active palette entries into a field palette slot.
    ///
    /// FF7 encodes transfer length as `size + 1` entries.
    StPal {banks: BankPair, source: u8, destination: u8, size: u8}  {
        let source = self.memory().read_u8(banks.high(), *source);
        let destination = self.memory().read_u8(banks.low(), *destination);
        let entry_count = usize::from(*size).saturating_add(1);
        let Some(source_slot) = active_slot_index(source) else {
            warn_state!(self, "invalid active source slot"; source, destination, *size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination) else {
            warn_state!(self, "invalid field destination slot"; source, destination, *size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_entry_count(entry_count) else {
            warn_state!(self, "entry range out of bounds"; source, destination, *size, entry_count);
            return;
        };

        self.copy_active_to_field_range(source_slot, destination_slot, &range);
    },

    /// `LDPAL`: Copy field palette entries into an active palette slot.
    ///
    /// FF7 encodes transfer length as `size + 1` entries.
    LdPal {banks: BankPair, source: u8, destination: u8, size: u8}  {
        let source = self.memory().read_u8(banks.high(), *source);
        let destination = self.memory().read_u8(banks.low(), *destination);
        let entry_count = usize::from(*size).saturating_add(1);
        let Some(source_slot) = field_slot_index(source) else {
            warn_state!(self, "invalid field source slot"; source, destination, *size, entry_count);
            return;
        };
        let Some(destination_slot) = active_slot_index(destination) else {
            warn_state!(self, "invalid active destination slot"; source, destination, *size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_entry_count(entry_count) else {
            warn_state!(self, "entry range out of bounds"; source, destination, *size, entry_count);
            return;
        };

        self.copy_field_to_active_range(source_slot, destination_slot, &range);
        self.notify_palette_changed(destination);
    },

    /// `STPLS`: Copy active palette entries into a field palette slot, starting at `start`.
    StPls {source: u8, destination: u8, start: u8, size: u8}  {
        let entry_count = usize::from(*size).saturating_add(1);
        let Some(source_slot) = active_slot_index(*source) else {
            warn_state!(self, "invalid active source slot"; *source, *destination, *start, *size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(*destination) else {
            warn_state!(self, "invalid field destination slot"; *source, *destination, *start, *size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_start_and_count(usize::from(*start), entry_count) else {
            warn_state!(self, "entry range out of bounds"; *source, *destination, *start, *size, entry_count);
            return;
        };

        self.copy_active_to_field_range(source_slot, destination_slot, &range);
    },

    /// `LDPLS`: Copy field palette entries into an active palette slot, starting at `start`.
    LdPls {source: u8, destination: u8, start: u8, size: u8}  {
        let entry_count = usize::from(*size).saturating_add(1);
        let Some(source_slot) = field_slot_index(*source) else {
            warn_state!(self, "invalid field source slot"; *source, *destination, *start, *size, entry_count);
            return;
        };
        let Some(destination_slot) = active_slot_index(*destination) else {
            warn_state!(self, "invalid active destination slot"; *source, *destination, *start, *size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_start_and_count(usize::from(*start), entry_count) else {
            warn_state!(self, "entry range out of bounds"; *source, *destination, *start, *size, entry_count);
            return;
        };

        self.copy_field_to_active_range(source_slot, destination_slot, &range);
        self.notify_palette_changed(*destination);
    },

    /// `CPPAL`: Copy field palette entries between field palette slots.
    CpPal {banks: BankPair, source: u8, destination: u8, size: u8}  {
        let source = self.memory().read_u8(banks.high(), *source);
        let destination = self.memory().read_u8(banks.low(), *destination);
        let entry_count = usize::from(*size).saturating_add(1);
        let Some(source_slot) = field_slot_index(source) else {
            warn_state!(self, "invalid field source slot"; source, destination, *size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination) else {
            warn_state!(self, "invalid field destination slot"; source, destination, *size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_entry_count(entry_count) else {
            warn_state!(self, "entry range out of bounds"; source, destination, *size, entry_count);
            return;
        };

        self.copy_field_to_field_range(source_slot, destination_slot, &range);
    },

    /// `CPPAL2`: Copy a contiguous field palette slice into another field palette slot.
    CpPal2 {first_banks: BankPair, second_banks: BankPair, source: u8, destination: u8, source_size: u8, destination_size: u8, start: u8}  {
        let source_palette = *source;
        let destination_palette = *destination;
        let source_start = self.memory().read_u8(first_banks.high(), *source_size);
        let destination_start = self.memory().read_u8(first_banks.low(), *destination_size);
        let size = self.memory().read_u8(second_banks.low(), *start);
        let entry_count = usize::from(size).saturating_add(1);

        let Some(source_slot) = field_slot_index(source_palette) else {
            warn_state!(self, "invalid field source slot"; source_palette, destination_palette, source_start, destination_start, size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination_palette) else {
            warn_state!(self, "invalid field destination slot"; source_palette, destination_palette, source_start, destination_start, size, entry_count);
            return;
        };
        if PaletteRange::from_start_and_count(usize::from(source_start), entry_count).is_none() {
            warn_state!(self, "source range out of bounds"; source_palette, destination_palette, source_start, destination_start, size, entry_count);
            return;
        }
        if PaletteRange::from_start_and_count(usize::from(destination_start), entry_count).is_none() {
            warn_state!(self, "destination range out of bounds"; source_palette, destination_palette, source_start, destination_start, size, entry_count);
            return;
        }

        self.copy_field_to_field_slice(
            source_slot,
            destination_slot,
            usize::from(source_start),
            usize::from(destination_start),
            entry_count,
        );
    },

    /// `ADPAL`: Apply additive RGB offsets in quantized 5-bit channel space.
    AdPal {
        first_banks: BankPair,
        second_banks: BankPair,
        third_bank: HighNibbleBank,
        source_palette: u8,
        destination_palette: u8,
        blue: u8,
        green: u8,
        red: u8,
        size: u8,
    }  {
        let source_palette = self.memory().read_u8(first_banks.high(), *source_palette);
        let destination_palette = self.memory().read_u8(first_banks.low(), *destination_palette);
        let blue = self.memory().read_u8(second_banks.high(), *blue);
        let green = self.memory().read_u8(second_banks.low(), *green);
        let red = self.memory().read_u8(third_bank.id(), *red);
        let entry_count = usize::from(*size).saturating_add(1);
        let Some(source_slot) = field_slot_index(source_palette) else {
            warn_state!(self, "invalid field source slot"; source_palette, destination_palette, blue, green, red, *size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination_palette) else {
            warn_state!(self, "invalid field destination slot"; source_palette, destination_palette, blue, green, red, *size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_entry_count(entry_count) else {
            warn_state!(self, "entry range out of bounds"; source_palette, destination_palette, *size, entry_count);
            return;
        };

        self.apply_additive_field_palette_range(
            source_slot,
            destination_slot,
            &range,
            decode_signed_palette_delta(red),
            decode_signed_palette_delta(green),
            decode_signed_palette_delta(blue),
        );
    },

    /// `ADPAL2`: Apply additive RGB offsets in quantized 5-bit channel space.
    AdPal2 {first_banks: BankPair, second_banks: BankPair, third_banks: BankPair, source_palette: u8, destination_palette: u8, start: u8, blue: u8, green: u8, red: u8, size: u8}  {
        let source_palette = *source_palette;
        let destination_palette = *destination_palette;
        let start = self.memory().read_u8(first_banks.high(), *start);
        let blue = self.memory().read_u8(first_banks.low(), *blue);
        let green = self.memory().read_u8(second_banks.high(), *green);
        let red = self.memory().read_u8(second_banks.low(), *red);
        let size = self.memory().read_u8(third_banks.low(), *size);
        let entry_count = usize::from(size).saturating_add(1);
        let Some(source_slot) = field_slot_index(source_palette) else {
            warn_state!(self, "invalid field source slot"; source_palette, destination_palette, start, blue, green, red, size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination_palette) else {
            warn_state!(self, "invalid field destination slot"; source_palette, destination_palette, start, blue, green, red, size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_start_and_count(usize::from(start), entry_count) else {
            warn_state!(self, "entry range out of bounds"; source_palette, destination_palette, start, size, entry_count);
            return;
        };

        self.apply_additive_field_palette_range(
            source_slot,
            destination_slot,
            &range,
            decode_signed_palette_delta(red),
            decode_signed_palette_delta(green),
            decode_signed_palette_delta(blue),
        );
    },

    /// `MPPAL`: Apply multiplicative RGB factors in quantized 5-bit channel space.
    MpPal {first_banks: BankPair, second_banks: BankPair, third_bank: LowNibbleBank, source_palette: u8, destination_palette: u8, start: u8, blue: u8, green: u8, red: u8, size: u8}  {
        let start = self.memory().read_u8(first_banks.high(), *start);
        let blue = self.memory().read_u8(first_banks.low(), *blue);
        let green = self.memory().read_u8(second_banks.high(), *green);
        let red = self.memory().read_u8(second_banks.low(), *red);
        let size = self.memory().read_u8(third_bank.id(), *size);
        let entry_count = usize::from(size).saturating_add(1);
        let Some(source_slot) = field_slot_index(*source_palette) else {
            warn_state!(self, "invalid field source slot"; *source_palette, *destination_palette, start, red, green, blue, size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(*destination_palette) else {
            warn_state!(self, "invalid field destination slot"; *source_palette, *destination_palette, start, red, green, blue, size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_start_and_count(usize::from(start), entry_count) else {
            warn_state!(self, "entry range out of bounds"; *source_palette, *destination_palette, start, size, entry_count);
            return;
        };

        self.apply_mppal_field_palette_range(source_slot, destination_slot, &range, red, green, blue);
    },

    /// `MPPAL2`: Apply multiplicative RGB factors in quantized 5-bit channel space from index `0`.
    MpPal2 {first_banks: BankPair, second_banks: BankPair, third_bank: HighNibbleBank, source_palette: u8, destination_palette: u8, blue: u8, green: u8, red: u8, size: u8}  {
        let source_palette = self.memory().read_u8(first_banks.high(), *source_palette);
        let destination_palette = self.memory().read_u8(first_banks.low(), *destination_palette);
        let blue = self.memory().read_u8(second_banks.high(), *blue);
        let green = self.memory().read_u8(second_banks.low(), *green);
        let red = self.memory().read_u8(third_bank.id(), *red);
        let entry_count = usize::from(*size).saturating_add(1);
        let Some(source_slot) = field_slot_index(source_palette) else {
            warn_state!(self, "invalid field source slot"; source_palette, destination_palette, red, green, blue, *size, entry_count);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination_palette) else {
            warn_state!(self, "invalid field destination slot"; source_palette, destination_palette, red, green, blue, *size, entry_count);
            return;
        };
        let Some(range) = PaletteRange::from_entry_count(entry_count) else {
            warn_state!(self, "entry range out of bounds"; source_palette, destination_palette, *size, entry_count);
            return;
        };

        self.apply_mppal_field_palette_range(source_slot, destination_slot, &range, red, green, blue);
    },

    /// `RTPAL`: Rotate a field palette prefix with the original wrap-copy layout.
    RtPal {first_banks: BankPair, second_banks: BankPair, source: u8, destination: u8, count: u8, amount: u8}  {
        let source = self.memory().read_u8(first_banks.high(), *source);
        let destination = self.memory().read_u8(first_banks.low(), *destination);
        let destination_start = self.memory().read_u8(second_banks.low(), *count);
        let Some(inclusive_end) = usize::from(*amount).checked_add(1) else {
            warn_state!(self, "rotation bound overflow"; source, destination, destination_start, *amount);
            return;
        };
        let Some(source_slot) = field_slot_index(source) else {
            warn_state!(self, "invalid field source slot"; source, destination, destination_start, *amount);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination) else {
            warn_state!(self, "invalid field destination slot"; source, destination, destination_start, *amount);
            return;
        };
        if usize::from(destination_start) > inclusive_end || inclusive_end >= PALETTE_ENTRY_COUNT {
            warn_state!(self, "rotation range out of bounds"; source, destination, destination_start, *amount, inclusive_end);
            return;
        }
        if !self.rotate_field_palette_prefix(
            source_slot,
            destination_slot,
            usize::from(destination_start),
            inclusive_end,
        ) {
            warn_state!(self, "rotation indices out of bounds"; source, destination, destination_start, *amount, inclusive_end);
        }
    },

    /// `RTPAL2`: Rotate a field palette subrange with the original wrap-copy layout.
    RtPal2 {param1: u8, param2: u8, param3: u8, param4: u8, param5: u8, param6: u8, param7: u8}  {
        let source = *param3;
        let destination = *param4;
        let Some(source_start_bank) = decode_bank_id((*param1 >> 4) & 0x0f) else {
            warn_state!(self, "invalid source-start bank"; *param1, *param2, source, destination, *param5, *param6, *param7);
            return;
        };
        let Some(destination_start_bank) = decode_bank_id(*param1 & 0x0f) else {
            warn_state!(self, "invalid destination-start bank"; *param1, *param2, source, destination, *param5, *param6, *param7);
            return;
        };
        let Some(size_bank) = decode_bank_id(*param2 & 0x0f) else {
            warn_state!(self, "invalid size bank"; *param1, *param2, source, destination, *param5, *param6, *param7);
            return;
        };
        let source_start = self.memory().read_u8(&source_start_bank, *param5);
        let destination_start = self.memory().read_u8(&destination_start_bank, *param6);
        let size = self.memory().read_u8(&size_bank, *param7);
        let Some(inclusive_end) = usize::from(size)
            .checked_add(1)
            .and_then(|value| value.checked_add(usize::from(source_start)))
        else {
            warn_state!(self, "rotation bound overflow"; source, destination, source_start, destination_start, size);
            return;
        };
        let Some(source_slot) = field_slot_index(source) else {
            warn_state!(self, "invalid field source slot"; source, destination, source_start, destination_start, size);
            return;
        };
        let Some(destination_slot) = field_slot_index(destination) else {
            warn_state!(self, "invalid field destination slot"; source, destination, source_start, destination_start, size);
            return;
        };
        if inclusive_end >= PALETTE_ENTRY_COUNT {
            warn_state!(self, "rotation range out of bounds"; source, destination, source_start, destination_start, size, inclusive_end);
            return;
        }
        if !self.rotate_field_palette_subrange(
            source_slot,
            destination_slot,
            usize::from(source_start),
            usize::from(destination_start),
            inclusive_end,
        ) {
            warn_state!(self, "rotation indices out of bounds"; source, destination, source_start, destination_start, size, inclusive_end);
        }
    },
);

/// Decodes a palette delta operand as a signed 8-bit channel step.
fn decode_signed_palette_delta(channel: u8) -> i16 {
    i16::from(i8::from_ne_bytes([channel]))
}

/// Converts a raw bank nibble into a [`BankId`].
fn decode_bank_id(raw: u8) -> Option<BankId> {
    BankId::from_raw(raw).ok()
}

/// Applies the original `ADPAL` channel math to a palette entry.
fn apply_adpal_palette_color(
    source: &PaletteColor,
    red_delta: i16,
    green_delta: i16,
    blue_delta: i16,
) -> PaletteColor {
    let red = (i16::from(source.red()) + red_delta).clamp(0, 31) as u8;
    let green = (i16::from(source.green()) + green_delta).clamp(0, 31) as u8;
    let blue = (i16::from(source.blue()) + blue_delta).clamp(0, 31) as u8;
    let raw_word_is_nonzero = red != 0 || green != 0 || blue != 0 || !source.is_raw_zero();

    PaletteColor::from_components(red, green, blue, raw_word_is_nonzero)
}

/// Applies the original `MPPAL` channel math to a palette entry.
fn apply_mppal_palette_color(
    source: &PaletteColor,
    red_factor: u8,
    green_factor: u8,
    blue_factor: u8,
) -> PaletteColor {
    let red = scale_mppal_channel(source.red(), red_factor);
    let green = scale_mppal_channel(source.green(), green_factor);
    let blue = scale_mppal_channel(source.blue(), blue_factor);

    PaletteColor::from_components(red, green, blue, true)
}

/// Scales a 5-bit channel with the original `MPPAL` fixed-point rule.
fn scale_mppal_channel(source: u8, factor: u8) -> u8 {
    let doubled = u16::from(source).saturating_mul(2);
    let scaled = (u16::from(factor) * doubled) >> 7;
    scaled.min(31) as u8
}
