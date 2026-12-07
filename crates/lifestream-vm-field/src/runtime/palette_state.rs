//! Palette memory owned by the field VM.

use crate::vm::{
    Palette, ACTIVE_PALETTE_SLOT_COUNT, DRAW_ACTIVE_PALETTE_SLOT_COUNT, FIELD_PALETTE_SLOT_COUNT,
    PALETTE_ENTRY_COUNT,
};

use lifestream_formats::common::image::Color;
use lifestream_formats::FLD;

/// Output color for opaque entries with zero quantized RGB channels.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum ZeroChannelOutput {
    /// Emits RGB `(1, 1, 1)` for raw `0x8000` and palette-opcode zero results.
    #[default]
    NearBlackWhite,
    /// Emits RGB `(0, 0, 1)` for field-specific near-black palette entries.
    NearBlackBlue,
}

/// Palette entry stored in FF7's 5-bit RGB space.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct PaletteColor {
    /// Red channel in 5-bit palette space.
    red: u8,
    /// Green channel in 5-bit palette space.
    green: u8,
    /// Blue channel in 5-bit palette space.
    blue: u8,
    /// Whether the source palette word is nonzero.
    raw_word_is_nonzero: bool,
    /// Output color used when all 5-bit channels are zero and the entry is opaque.
    zero_channel_output: ZeroChannelOutput,
}

impl PaletteColor {
    /// Builds a quantized palette entry from an unpacked [`Color`].
    fn from_color(color: &Color) -> Self {
        let red = quantize_channel_to_5_bit(color.r);
        let green = quantize_channel_to_5_bit(color.g);
        let blue = quantize_channel_to_5_bit(color.b);
        let zero_channel_output = if color.a != 0
            && red == 0
            && green == 0
            && blue == 0
            && color.r == 0
            && color.g == 0
            && color.b == 1
        {
            ZeroChannelOutput::NearBlackBlue
        } else {
            ZeroChannelOutput::NearBlackWhite
        };

        Self {
            red,
            green,
            blue,
            raw_word_is_nonzero: color.a != 0 || color.r != 0 || color.g != 0 || color.b != 0,
            zero_channel_output,
        }
    }

    /// Converts this entry back to an unpacked [`Color`].
    fn to_color(&self) -> Color {
        if !self.raw_word_is_nonzero {
            return Color {
                b: 0,
                g: 0,
                r: 0,
                a: 0,
            };
        }

        if self.red == 0 && self.green == 0 && self.blue == 0 {
            return match self.zero_channel_output {
                ZeroChannelOutput::NearBlackWhite => Color {
                    b: 1,
                    g: 1,
                    r: 1,
                    a: 255,
                },
                ZeroChannelOutput::NearBlackBlue => Color {
                    b: 1,
                    g: 0,
                    r: 0,
                    a: 255,
                },
            };
        }

        Color {
            b: expand_5_bit_channel(self.blue),
            g: expand_5_bit_channel(self.green),
            r: expand_5_bit_channel(self.red),
            a: 255,
        }
    }

    /// Returns whether this entry corresponds to an exact raw zero word.
    pub(crate) fn is_raw_zero(&self) -> bool {
        !self.raw_word_is_nonzero
    }

    /// Builds an entry from explicit 5-bit channels and raw-word state.
    pub(crate) fn from_components(red: u8, green: u8, blue: u8, raw_word_is_nonzero: bool) -> Self {
        Self {
            red: red.min(31),
            green: green.min(31),
            blue: blue.min(31),
            raw_word_is_nonzero,
            zero_channel_output: ZeroChannelOutput::NearBlackWhite,
        }
    }

    /// Returns the red channel in 5-bit space.
    pub(crate) fn red(&self) -> u8 {
        self.red
    }

    /// Returns the green channel in 5-bit space.
    pub(crate) fn green(&self) -> u8 {
        self.green
    }

    /// Returns the blue channel in 5-bit space.
    pub(crate) fn blue(&self) -> u8 {
        self.blue
    }
}

/// Quantized palette tracked by the field VM palette opcodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuantizedPalette([PaletteColor; PALETTE_ENTRY_COUNT]);

impl Default for QuantizedPalette {
    fn default() -> Self {
        Self(std::array::from_fn(|_| PaletteColor::default()))
    }
}

impl QuantizedPalette {
    /// Builds a quantized palette from an unpacked palette.
    fn from_palette(field_name: &str, palette: &Palette) -> Self {
        Self(std::array::from_fn(|index| {
            PaletteColor::from_color(&initial_field_palette_color(field_name, &palette[index]))
        }))
    }

    /// Writes this quantized palette back into an unpacked palette.
    fn write_into_palette(&self, palette: &mut Palette) {
        for entry_index in 0..PALETTE_ENTRY_COUNT {
            palette[entry_index] = self.0[entry_index].to_color();
        }
    }

    /// Returns an entry by validated row index.
    pub(crate) fn entry(&self, index: usize) -> &PaletteColor {
        &self.0[index]
    }

    /// Stores an entry by validated row index.
    pub(crate) fn set_entry(&mut self, index: usize, color: PaletteColor) {
        self.0[index] = color;
    }
}

/// Stores quantized field palettes, quantized active palettes, and host-facing active views.
#[derive(Debug)]
pub struct PaletteState {
    field_palettes: [QuantizedPalette; FIELD_PALETTE_SLOT_COUNT],
    active_palettes_quantized: [QuantizedPalette; ACTIVE_PALETTE_SLOT_COUNT],
    active_palettes: [Palette; ACTIVE_PALETTE_SLOT_COUNT],
}

impl PaletteState {
    /// Builds palette state from parsed field data.
    pub fn from_field(field: &FLD) -> Self {
        let mut field_palettes = std::array::from_fn(|_| QuantizedPalette::default());
        let mut active_palettes_quantized = std::array::from_fn(|_| QuantizedPalette::default());
        let mut active_palettes = std::array::from_fn(|_| Palette::zero());

        for (palette_slot, source_palette) in field
            .palette
            .iter()
            .take(FIELD_PALETTE_SLOT_COUNT)
            .enumerate()
        {
            let mut unpacked_palette = Palette::zero();
            for (entry_index, color) in source_palette.iter().take(PALETTE_ENTRY_COUNT).enumerate()
            {
                unpacked_palette[entry_index] = *color;
            }

            field_palettes[palette_slot] =
                QuantizedPalette::from_palette(field.name.as_str(), &unpacked_palette);

            if palette_slot < DRAW_ACTIVE_PALETTE_SLOT_COUNT {
                active_palettes_quantized[palette_slot] = field_palettes[palette_slot].clone();
            }

            if palette_slot < DRAW_ACTIVE_PALETTE_SLOT_COUNT {
                active_palettes[palette_slot] = unpacked_palette;
            }
        }

        let mut state = Self {
            field_palettes,
            active_palettes_quantized,
            active_palettes,
        };

        for slot in 0..ACTIVE_PALETTE_SLOT_COUNT {
            state.rebuild_active_palette(slot);
        }

        state
    }

    /// Returns the field quantized palette at the given slot index.
    pub(crate) fn field_palette(&self, slot: usize) -> &QuantizedPalette {
        &self.field_palettes[slot]
    }

    /// Returns the mutable field quantized palette at the given slot index.
    pub(crate) fn field_palette_mut(&mut self, slot: usize) -> &mut QuantizedPalette {
        &mut self.field_palettes[slot]
    }

    /// Returns the active quantized palette at the given slot index.
    pub(crate) fn active_palette_quantized(&self, slot: usize) -> &QuantizedPalette {
        &self.active_palettes_quantized[slot]
    }

    /// Returns the mutable active quantized palette at the given slot index.
    pub(crate) fn active_palette_quantized_mut(&mut self, slot: usize) -> &mut QuantizedPalette {
        &mut self.active_palettes_quantized[slot]
    }

    /// Returns the host-facing active palette at the given slot index.
    pub fn active_palette(&self, slot: usize) -> &Palette {
        &self.active_palettes[slot]
    }

    /// Rebuilds the host-facing active palette from the stored quantized palette.
    pub(crate) fn rebuild_active_palette(&mut self, slot: usize) {
        let palette = self.active_palettes_quantized[slot].clone();
        palette.write_into_palette(&mut self.active_palettes[slot]);
    }
}

/// Quantizes an 8-bit color channel into FF7's 5-bit channel space.
fn quantize_channel_to_5_bit(channel: u8) -> u8 {
    let scaled = (u16::from(channel) * 31 + 127) / 255;
    scaled.min(31) as u8
}

/// Expands a 5-bit color channel into 8-bit space.
fn expand_5_bit_channel(channel: u8) -> u8 {
    (channel << 3) | (channel >> 2)
}

/// Applies load-time field-specific palette color rewrites.
fn initial_field_palette_color(field_name: &str, color: &Color) -> Color {
    if field_uses_near_black_palette_quirk(field_name)
        && color.a != 0
        && color.r == 0
        && color.g == 0
        && color.b < 0x15
    {
        Color {
            b: 1,
            g: 0,
            r: 0,
            a: 255,
        }
    } else {
        *color
    }
}

/// Returns whether the field rewrites near-black background palette entries.
fn field_uses_near_black_palette_quirk(field_name: &str) -> bool {
    matches!(field_name, "nmkin_1" | "onna_4")
}
