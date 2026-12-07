//! Parsing helpers for FF7 field and battle text streams.
//!
//! Final Fantasy 7 uses a custom single-byte character encoding (not ASCII)
//! where `0x00`–`0xD3` map to printable characters and the remaining range
//! encodes control codes for text formatting, window behavior, and in-game
//! variable substitution. The mapping is defined in the [`CHARACTERS`] table.
//!
//! Text comes in two flavors distinguished at the type level:
//!
//! - [`Text<Field>`] — used in field dialog boxes. Supports character name
//!   placeholders (`0xEA`–`0xF2`), party member names (`0xF3`–`0xF5`),
//!   dialog variable display (`0xFE 0xDE`/`0xDF`/`0xE1`),
//!   color changes, and window timing controls.
//!
//! - [`Text<Battle>`] — used in battle UI messages. Supports skill/item/target
//!   name substitution, window color changes, and an inline compression scheme
//!   (`0xF9`) that references earlier bytes in the same data buffer to save
//!   space.
//!
//! Both types are terminated by `0xFF`.
//!
//! # Usage
//!
//! Text is parsed from raw byte slices via `Text::<Field>::parse(&data)` or
//! `Text::<Battle>::parse(&data)`, then converted to UTF-8 with
//! [`Text::to_utf8`]. Control codes are rendered as `{ControlName}` tokens
//! in the UTF-8 output.
//! Runtime-authored strings can be converted with [`Text::from_str_lossy`].
//! The conversion stores [`Character::Unicode`] entries, so the font of the
//! active language selects their glyphs.
//!
//! # Japanese
//!
//! Japanese text uses the same control codes and another glyph mapping, which
//! [`japanese`] describes. The decoders do not depend on the language. The other
//! languages do not use the bytes that only Japanese gives a meaning.
//!
//! This module is used by the FLD script/dialog system, KERNEL2.BIN text
//! tables, and `scene.bin` attack/enemy names.
pub mod japanese;
pub mod names;

use japanese::FIRST_FE_CONTROL;
use std::fmt;

use anyhow::Result;
use binrw::BinRead;
use std::{
    fmt::{Debug, Display, Formatter},
    io::Cursor,
    marker::PhantomData,
};

/// Raw printable byte used when lossy string encoding sees an unsupported character.
///
/// Source: `0x1F` maps to `?` in [`CHARACTERS`].
const UNKNOWN_CHARACTER_RAW: u8 = 0x1f;

/// Represents text in battle contexts.
pub enum Battle {}

/// Represents text in field contexts.
pub enum Field {}

/// Trait to distinguish between different text context types.
pub trait TextType {}
impl TextType for Battle {}
impl TextType for Field {}

/// Represents text from Final Fantasy 7 with specific formatting and control codes.
///
/// The type parameter `S` specifies whether this is battle or field text,
/// which affects how the text is parsed and interpreted.
pub struct Text<S: TextType> {
    /// The sequence of characters and control codes that make up the text.
    pub text: Vec<Character>,
    _s: PhantomData<S>,
}

impl<S> Text<S>
where
    S: TextType,
{
    /// Creates a new empty text.
    pub fn new() -> Self {
        Text {
            text: vec![],
            _s: PhantomData,
        }
    }

    /// Converts the text to a UTF-8 string.
    ///
    /// Control codes are represented as descriptive strings in curly braces.
    pub fn to_utf8(&self) -> String {
        self.text
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<String>>()
            .join("")
    }

    /// Converts a Rust string into printable text.
    ///
    /// Every character becomes a [`Character::Unicode`], so the font of the
    /// active language selects its glyph when the text draws. The result
    /// contains no control codes or terminator byte.
    pub fn from_str_lossy(text: impl AsRef<str>) -> Self {
        Self {
            text: text.as_ref().chars().map(Character::Unicode).collect(),
            _s: PhantomData,
        }
    }
}

impl<S> Clone for Text<S>
where
    S: TextType,
{
    fn clone(&self) -> Self {
        Self {
            text: self.text.clone(),
            _s: PhantomData,
        }
    }
}

impl Text<Field> {
    /// Encodes a Japanese string into raw bytes without a terminator.
    ///
    /// Characters that the Japanese font sheets do not show become a question mark.
    pub fn encode_japanese(text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for character in text.chars() {
            if let Some(glyph) =
                japanese::japanese_glyph(character).or_else(|| japanese::japanese_glyph('?'))
            {
                glyph.write_raw_bytes(&mut out);
            }
        }
        out
    }

    /// Encodes the text into FF7's raw byte representation.
    ///
    /// Each [`Character`] variant is converted to its original byte(s).
    /// The output is terminated with `0xFF`.
    pub fn to_raw_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.text.len() + 1);
        for ch in &self.text {
            ch.write_raw_bytes(&mut out);
        }
        out.push(0xFF);
        out
    }

    /// Parses field text from raw bytes.
    ///
    /// Field text uses specific control codes for formatting, character names,
    /// and other special effects.
    ///
    /// # Examples
    ///
    /// ```
    /// # use lifestream_formats::common::text::{Text, Field};
    /// # use anyhow::Result;
    /// # fn example() -> Result<()> {
    /// let data = [0x41, 0x42, 0x43, 0xFF]; // "ABC" followed by terminator
    /// let text = Text::<Field>::parse(&data)?;
    /// assert_eq!(text.to_utf8(), "ABC");
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut text = vec![];

        let mut iter = data.iter();
        while let Some(&c) = iter.next() {
            let char = match c {
                // Printable characters: 0x00-0xDF map to glyphs in FF7's
                // character table (letters, digits, symbols, accented chars).
                0x00..=0xDF => Character::Text(c),
                0xE0 => Character::TabWide,
                0xE1 => Character::Tab,
                // Punctuation ligatures in most languages, single glyphs in Japanese.
                0xE2..=0xE4 => Character::Ligature(c),
                // 0xE5-0xE6 are special symbol slots. Their atlas positions
                // are empty in English PC font textures and no known
                // expansion exist.
                0xE5..=0xE6 => Character::Text(c),
                0xE7 => Character::EndOfLine,
                0xE8 => Character::ClearWindow,
                0xE9 => Character::ClearWindow,
                0xEA => Character::NameCharacter(0),
                0xEB => Character::NameCharacter(1),
                0xEC => Character::NameCharacter(2),
                0xED => Character::NameCharacter(3),
                0xEE => Character::NameCharacter(4),
                0xEF => Character::NameCharacter(5),
                0xF0 => Character::NameCharacter(6),
                0xF1 => Character::NameCharacter(7),
                0xF2 => Character::NameCharacter(8),
                0xF3 => Character::PartyCharacterName(0),
                0xF4 => Character::PartyCharacterName(1),
                0xF5 => Character::PartyCharacterName(2),
                0xF6 => match iter
                    .as_slice()
                    .first()
                    .and_then(|raw| ButtonCode::after_f6(*raw))
                {
                    Some(button) => {
                        iter.next();
                        Character::Button(button)
                    }
                    None => Character::Text(c),
                },
                0xF7 => Character::Button(ButtonCode::Menu),
                0xF8 => Character::Button(ButtonCode::Switch),
                0xF9 => Character::Button(ButtonCode::Cancel),
                // Two-byte extended character codes. The original game writes
                // the first byte, then falls through to write the second byte,
                // producing a single glyph from an extended character page.
                0xFA..=0xFD => {
                    let &second = iter.next().ok_or(anyhow::anyhow!(
                        "Out of input trying to read extended char second byte \
                         after 0x{:02X}.",
                        c
                    ))?;
                    Character::ExtendedChar(c, second)
                }
                0xFE => {
                    let &param = iter.next().ok_or(anyhow::anyhow!(
                        "Out of input trying to read 0xFE opcode parameter."
                    ))?;

                    match param {
                        // Japanese glyphs of the last font sheet.
                        0x00..FIRST_FE_CONTROL => Character::ExtendedChar(c, param),
                        0xD2..=0xDB => Character::TextColor(TextColor::from_u8(param)),
                        0xE9 => Character::MonospaceToggle,
                        // Wait for player to press OK. No payload bytes.
                        0xDC => Character::WaitForOk,
                        // Timed wait. Reads a 16-bit LE duration in game ticks.
                        0xDD => {
                            let &lo = iter.next().ok_or(anyhow::anyhow!(
                                "Out of input trying to read 0xFEDD timer low byte."
                            ))?;
                            let &hi = iter.next().ok_or(anyhow::anyhow!(
                                "Out of input trying to read 0xFEDD timer high byte."
                            ))?;
                            Character::Wait(u16::from_le_bytes([lo, hi]))
                        }
                        0xDE => Character::VariableDecimal,
                        0xDF => Character::VariableHex,
                        // Scroll window text up and wait for input.
                        0xE0 => Character::ScrollWait,
                        0xE1 => Character::VariableDecimalPadded,
                        // Inline data reference. Reads 4 payload bytes:
                        // offset (u16 LE) and length (u16 LE).
                        0xE2 => {
                            let &off_lo = iter.next().ok_or(anyhow::anyhow!(
                                "Out of input reading 0xFEE2 offset low byte."
                            ))?;
                            let &off_hi = iter.next().ok_or(anyhow::anyhow!(
                                "Out of input reading 0xFEE2 offset high byte."
                            ))?;
                            let &len_lo = iter.next().ok_or(anyhow::anyhow!(
                                "Out of input reading 0xFEE2 length low byte."
                            ))?;
                            let &len_hi = iter.next().ok_or(anyhow::anyhow!(
                                "Out of input reading 0xFEE2 length high byte."
                            ))?;
                            Character::InlineData {
                                offset: u16::from_le_bytes([off_lo, off_hi]),
                                length: u16::from_le_bytes([len_lo, len_hi]),
                            }
                        }
                        _ => Character::UnknownFEParameter(param),
                    }
                }
                0xFF => break,
            };
            text.push(char);
        }
        Ok(Text {
            text,
            _s: PhantomData,
        })
    }
}

impl Text<Battle> {
    /// Parses battle text from raw bytes.
    ///
    /// Substitution tokens `0xEA..=0xF1` retain their big-endian word payloads.
    /// Formatting tokens consume only their own parameters. Truncated parameters
    /// return an error. [`Text::decompress`] expands compression references before
    /// this method runs; runtime consumers resolve names and numbers afterward.
    ///
    /// # Examples
    ///
    /// ```
    /// # use lifestream_formats::common::text::{Text, Battle};
    /// # use anyhow::Result;
    /// # fn example() -> Result<()> {
    /// let data = [0x41, 0x42, 0x43, 0xFF]; // "ABC" followed by terminator
    /// let text = Text::<Battle>::parse(&data)?;
    /// assert_eq!(text.to_utf8(), "ABC");
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut text = vec![];

        let mut input = Cursor::new(data);
        while input.position() < data.len() as u64 {
            let c = u8::read(&mut input)?;
            let char = match c {
                // Japanese text uses all of 0xD4-0xDF; the other languages do not use them.
                0x00..=0xDF => Character::Text(c),
                0xE0 => Character::TabWide,
                0xE1 => Character::Tab,
                0xE2..=0xE4 => Character::Text(c),
                0xE6 => Character::Text(c),
                0xE7 => Character::EndOfLine,
                0xE8 => Character::ClearWindow,
                0xE9 => Character::ClearWindow,
                0xEA => Character::NameCharacterBattle(u16::read_be(&mut input)?),
                0xEB => Character::NameItem(u16::read_be(&mut input)?),
                0xEC => Character::Number(u16::read_be(&mut input)?),
                0xED => Character::NameTarget(u16::read_be(&mut input)?),
                0xEE => Character::NameUsedSkill(u16::read_be(&mut input)?),
                0xEF => Character::NameTargetLetter(u16::read_be(&mut input)?),
                0xF0 => Character::NameWeakElement(u16::read_be(&mut input)?),
                0xF1 => Character::NameText {
                    family: u8::read(&mut input)?,
                    index: u8::read(&mut input)?,
                },
                0xF8 => {
                    let param = u8::read(&mut input)?;
                    Character::WindowColor(WindowColor::from_u8(param))
                }
                0xF9 => {
                    let param = u8::read(&mut input)?;
                    Character::Compression(param)
                }
                0xFA..=0xFD => Character::ExtendedChar(c, u8::read(&mut input)?),
                0xFE => {
                    let param = u8::read(&mut input)?;
                    if param < FIRST_FE_CONTROL {
                        Character::ExtendedChar(c, param)
                    } else {
                        Character::UnknownFEParameter(param)
                    }
                }
                0xFF => break,
                _ => Character::Unknown(c),
            };

            text.push(char);
        }
        Ok(Text {
            text,
            _s: PhantomData,
        })
    }

    /// Decompresses compressed battle text segments.
    ///
    /// Battle text can contain compression markers that reference other parts
    /// of the data to save space.
    ///
    /// # Arguments
    ///
    /// * `text` - The compressed text data
    /// * `data` - The full data buffer that contains the text
    /// * `text_offset_in_data` - The offset of the text within the data buffer
    ///
    /// # Returns
    ///
    /// The decompressed text as a vector of bytes
    ///
    /// # Errors
    ///
    /// Returns an error if the compression parameters reference invalid offsets
    pub fn decompress(text: &[u8], data: &[u8], text_offset_in_data: usize) -> Result<Vec<u8>> {
        let mut output = vec![];
        let mut input = Cursor::new(text);
        while input.position() < text.len() as u64 {
            let i = input.position() as usize;
            let c = u8::read(&mut input)?;
            if c == 0xF9 {
                let param = u8::read(&mut input)?;

                // References start before the marker in the original source buffer.
                let relative_offset = (usize::from(param) & 0x3F) + 1;
                let length = (param as usize >> 6) * 2 + 4;
                let offset = text_offset_in_data
                    .checked_add(i)
                    .and_then(|position| position.checked_sub(relative_offset))
                    .ok_or_else(|| {
                        anyhow::anyhow!("Battle text decompression offset out of range.")
                    })?;
                let end = offset.checked_add(length).ok_or_else(|| {
                    anyhow::anyhow!("Battle text decompression length out of range.")
                })?;
                let referenced = data.get(offset..end).ok_or_else(|| {
                    anyhow::anyhow!("Battle text decompression reference out of range.")
                })?;
                output.extend_from_slice(referenced);
            } else {
                output.push(c);
                if (0xEA..=0xF1).contains(&c) {
                    // Payload bytes can equal compression or termination tokens.
                    output.extend_from_slice(&u16::read_be(&mut input)?.to_be_bytes());
                } else if c == 0xF8 || (0xFA..=0xFE).contains(&c) {
                    // The cell after a Japanese prefix can equal a token byte.
                    output.push(u8::read(&mut input)?);
                } else if c == 0xFF {
                    break;
                }
            }
        }
        Ok(output)
    }
}

impl<S> Display for Text<S>
where
    S: TextType,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_utf8())
    }
}

impl<S> Debug for Text<S>
where
    S: TextType,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_utf8())
    }
}

/// Represents a single character or control code in Final Fantasy 7 text.
#[derive(Debug, Clone, PartialEq)]
pub enum Character {
    /// End of line marker (0xE7)
    EndOfLine,
    /// Clears the text window (0xE8, 0xE9)
    ClearWindow,
    /// Compression marker with parameter (0xF9 + param)
    Compression(u8),
    /// Token `0xEA` references a character's saved name.
    NameCharacterBattle(
        /// Character identity supplied by the text stream or its parameter array.
        u16,
    ),
    /// Reference to a specific character by ID (0xEA-0xF2)
    NameCharacter(u8),
    /// Token `0xEE` references a kernel skill's name.
    NameUsedSkill(
        /// Kernel skill-name index supplied by the text stream or its parameter array.
        u16,
    ),
    /// Token `0xEB` references a unified inventory item's name.
    NameItem(
        /// Item identity supplied by the text stream or its parameter array.
        u16,
    ),
    /// Token `0xED` references a battle actor's name.
    NameTarget(
        /// Actor lane supplied by the text stream or its parameter array.
        u16,
    ),
    /// Token `0xEF` displays a target's letter designation.
    NameTargetLetter(
        /// Zero-based letter index supplied by the text stream; values above 25 display nothing.
        u16,
    ),
    /// Token `0xF0` references an element's name.
    NameWeakElement(
        /// Element-text index supplied by the text stream or its parameter array.
        u16,
    ),
    /// Token `0xEC` displays an unsigned decimal number.
    Number(
        /// Unitless value supplied by the text stream or its parameter array.
        u16,
    ),
    /// Token `0xF1` references a kernel text section and entry.
    NameText {
        /// Kernel text-section identifier supplied by the text stream.
        family: u8,
        /// Entry index inside the selected text family.
        index: u8,
    },
    /// Reference to a party character by position (0xF3-0xF5)
    PartyCharacterName(u8),
    /// Small tab (0xE1)
    Tab,
    /// Wide tab (0xE0)
    TabWide,
    /// Controller button in field text (0xF6 + code, 0xF7-0xF9).
    Button(ButtonCode),
    /// Punctuation byte (0xE2-0xE4) that depends on the language.
    ///
    /// The Japanese executable draws the glyph of the byte. Other executables
    /// draw two glyphs, which [`Self::ligature_glyphs`] names.
    Ligature(u8),
    /// Character of a string that Lifestream builds at runtime.
    ///
    /// The font of the active language selects its glyph. A character without a
    /// glyph draws as a question mark.
    Unicode(char),
    /// Regular text character (0x00-0xDF, 0xE5-0xE6, 0xF6).
    ///
    /// Ligature bytes 0xE2-0xE4 are expanded into multiple `Text`
    /// entries during field text parsing, so they never appear as
    /// a single `Text` value at those indices.
    Text(u8),
    /// Two-byte extended character (0xFA-0xFD + second byte, or 0xFE + a second byte below 0xD2).
    ///
    /// Both bytes together select a glyph of a Japanese font sheet. The other
    /// languages do not use these bytes.
    ExtendedChar(u8, u8),
    /// Scroll the window text up and wait for player input (0xFE 0xE0).
    ///
    /// Used when a dialog has more text than fits in the window. The
    /// game scrolls the existing lines up and waits for the player to
    /// press a button before continuing.
    ScrollWait,
    /// Inline data reference from a memory table (0xFE 0xE2 + 4 bytes).
    ///
    /// The original game copies bytes from an offset in a text parameter
    /// table. The four payload bytes are: offset low, offset high, length
    /// low, length high (all little-endian).
    InlineData {
        /// Byte offset into the source data table.
        offset: u16,
        /// Number of bytes to copy.
        length: u16,
    },
    /// Text color change (0xFE + 0xD2-0xDB)
    TextColor(TextColor),
    /// Toggles fixed-advance glyph placement (0xFE 0xE9).
    ///
    /// Dialog text uses it to align columns, such as the price lists of field
    /// `games_1`. Each dialog window draw starts with the toggle off.
    MonospaceToggle,
    /// Unknown character code
    Unknown(u8),
    /// Display a dialog variable as decimal, skipping leading zeros (0xFE 0xDE).
    ///
    /// Consumes the next `MPARA`/`MPRA2` parameter slot and formats the value
    /// as a decimal number. Leading zeros are omitted.
    VariableDecimal,
    /// Display a dialog variable as hexadecimal, skipping leading zeros (0xFE 0xDF).
    ///
    /// Consumes the next `MPARA`/`MPRA2` parameter slot and formats the value
    /// as a hexadecimal number. Leading zeros are omitted.
    VariableHex,
    /// Display a dialog variable as decimal with space padding (0xFE 0xE1).
    ///
    /// Consumes the next `MPARA`/`MPRA2` parameter slot and formats the value
    /// as a fixed-width 5-digit decimal number. Leading zero positions are
    /// filled with spaces.
    VariableDecimalPadded,
    /// Unknown parameter following the 0xFE code
    UnknownFEParameter(u8),
    /// Wait for a specified duration (0xFE + 0xDD + 16-bit LE timer).
    ///
    /// The timer value is in game ticks. The original game reads two
    /// bytes in little-endian order after 0xFE 0xDD.
    Wait(u16),
    /// Wait for OK button press (0xFE + 0xDC).
    ///
    /// Pauses text display until the player presses the confirm button.
    /// Unlike [`Wait`](Self::Wait), this has no timer parameter.
    WaitForOk,
    /// Window color change (0xF8 + param)
    WindowColor(WindowColor),
}

/// Maps text bytes to their characters.
///
/// Glyph bytes below `0xE0` follow Mac Roman shifted down by `0x20`, checked
/// against the glyph images of `usfont_h.tex`. The table deviates from Mac
/// Roman (with `¤` at `0xBB`, as before Mac OS 8.5) where the image shows
/// another character (`⌘` at `0x80`, `■` at `0xC0`). The bytes of
/// [`UNNAMED_GLYPHS`] have no character. Entries from `0xE0` up are the text
/// of control codes that some text types show as glyphs.
const CHARACTERS: [&str; 256] = [
    " ", "!", "\"", "#", "$", "%", "&", "'", "(", ")", "*", "+", ",", "-", ".", "/", "0", "1", "2",
    "3", "4", "5", "6", "7", "8", "9", ":", ";", "<", "=", ">", "?", "@", "A", "B", "C", "D", "E",
    "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X",
    "Y", "Z", "[", "\\", "]", "^", "_", "`", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k",
    "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "{", "|", "}", "~",
    "", "Ä", "Å", "Ç", "É", "Ñ", "Ö", "Ü", "á", "à", "â", "ä", "ã", "å", "ç", "é", "è", "ê", "ë",
    "í", "ì", "î", "ï", "ñ", "ó", "ò", "ô", "ö", "õ", "ú", "ù", "û", "ü", "⌘", "°", "¢", "£", "",
    "", "¶", "ß", "®", "©", "™", "´", "¨", "≠", "Æ", "Ø", "∞", "±", "≤", "≥", "¥", "µ", "∂", "Σ",
    "Π", "π", "∫", "ª", "º", "Ω", "æ", "ø", "¿", "¡", "¬", "√", "ƒ", "≈", "∆", "«", "»", "…", "",
    "À", "Ã", "Õ", "Œ", "œ", "–", "—", "“", "”", "‘", "’", "÷", "◊", "ÿ", "Ÿ", "⁄", "¤", "‹", "›",
    "ﬁ", "ﬂ", "■", "·", "‚", "„", "‰", "Â", "Ê", "Á", "Ë", "È", "Í", "Î", "Ï", "Ì", "Ó", "Ô", "",
    "Ò", "Ú", "Û", "", "ı", "ˆ", "˜", "¯", "˘", "˙", "˚", "¸", "˝", "˛", "ˇ", " ", " ", ",", ".\"",
    "...\"", "", "ⅩⅢ", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "〇", "△", "☐",
    "✕", "", "", "", "", "", "",
];

/// Lists the glyph bytes whose image shows no character: the apple at
/// `0xD0`, `ú` and `û` again at `0x84` and `0x85`, and `U` without its
/// accent at `0xD4`.
const UNNAMED_GLYPHS: [u8; 4] = [0x84, 0x85, 0xD0, 0xD4];

/// Describes the image of a glyph byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// The glyph shows this character, and no other glyph byte shows it.
    Character(char),
    /// The glyph shows an image that no character names.
    Unnamed,
}

/// Returns the glyph of a byte below `0xE0`, or `None` for an empty slot.
///
/// Bytes from `0xE0` up are control codes, not glyphs.
pub fn glyph(byte: u8) -> Option<Glyph> {
    if byte >= 0xE0 {
        return None;
    }
    if UNNAMED_GLYPHS.contains(&byte) {
        return Some(Glyph::Unnamed);
    }
    let mut chars = CHARACTERS[usize::from(byte)].chars();
    match (chars.next(), chars.next()) {
        (Some(character), None) => Some(Glyph::Character(character)),
        _ => None,
    }
}

/// Returns the glyph byte of a character, or `None` when no glyph shows it.
pub fn glyph_byte(character: char) -> Option<u8> {
    (0u8..0xE0).find(|byte| glyph(*byte) == Some(Glyph::Character(character)))
}

impl Character {
    /// Returns the glyphs that a [`Self::Ligature`] draws outside Japanese, or none for other characters.
    ///
    /// `0xE2` is a comma and a space, `0xE3` a period and a closing quote, and
    /// `0xE4` an ellipsis and a closing quote.
    pub fn ligature_glyphs(&self) -> &'static [u8] {
        match self {
            Self::Ligature(0xE2) => &[0x0C, 0x00],
            Self::Ligature(0xE3) => &[0x0E, 0x02],
            Self::Ligature(0xE4) => &[0xA9, 0x02],
            _ => &[],
        }
    }

    /// Appends this character's raw FF7 byte(s) to `out`.
    ///
    /// This is the inverse of the parsing step in [`Text::<Field>::parse`]
    /// and [`Text::<Battle>::parse`]. Multi-byte control codes emit all
    /// their constituent bytes in order.
    pub fn write_raw_bytes(&self, out: &mut Vec<u8>) {
        match self {
            Self::Text(c) | Self::Ligature(c) => out.push(*c),
            Self::Unicode(c) => out.push(glyph_byte(*c).unwrap_or(UNKNOWN_CHARACTER_RAW)),
            Self::Button(button) => button.write_raw_bytes(out),
            Self::EndOfLine => out.push(0xE7),
            Self::ClearWindow => out.push(0xE8),
            Self::TabWide => out.push(0xE0),
            Self::Tab => out.push(0xE1),
            Self::NameCharacter(id) => out.push(0xEA + id),
            Self::PartyCharacterName(id) => out.push(0xF3 + id),
            Self::TextColor(color) => {
                out.push(0xFE);
                out.push(*color as u8);
            }
            Self::MonospaceToggle => {
                out.push(0xFE);
                out.push(0xE9);
            }
            Self::WaitForOk => {
                out.push(0xFE);
                out.push(0xDC);
            }
            Self::Wait(time) => {
                out.push(0xFE);
                out.push(0xDD);
                let bytes = time.to_le_bytes();
                out.push(bytes[0]);
                out.push(bytes[1]);
            }
            Self::ScrollWait => {
                out.push(0xFE);
                out.push(0xE0);
            }
            Self::InlineData { offset, length } => {
                out.push(0xFE);
                out.push(0xE2);
                let ob = offset.to_le_bytes();
                out.push(ob[0]);
                out.push(ob[1]);
                let lb = length.to_le_bytes();
                out.push(lb[0]);
                out.push(lb[1]);
            }
            Self::ExtendedChar(first, second) => {
                out.push(*first);
                out.push(*second);
            }
            Self::UnknownFEParameter(param) => {
                out.push(0xFE);
                out.push(*param);
            }
            Self::Unknown(c) => out.push(*c),
            Self::VariableDecimal => {
                out.push(0xFE);
                out.push(0xDE);
            }
            Self::VariableHex => {
                out.push(0xFE);
                out.push(0xDF);
            }
            Self::VariableDecimalPadded => {
                out.push(0xFE);
                out.push(0xE1);
            }
            Self::NameCharacterBattle(value)
            | Self::NameItem(value)
            | Self::Number(value)
            | Self::NameTarget(value)
            | Self::NameUsedSkill(value)
            | Self::NameTargetLetter(value)
            | Self::NameWeakElement(value) => {
                let token = match self {
                    Self::NameCharacterBattle(_) => 0xEA,
                    Self::NameItem(_) => 0xEB,
                    Self::Number(_) => 0xEC,
                    Self::NameTarget(_) => 0xED,
                    Self::NameUsedSkill(_) => 0xEE,
                    Self::NameTargetLetter(_) => 0xEF,
                    _ => 0xF0,
                };
                out.push(token);
                out.extend_from_slice(&value.to_be_bytes());
            }
            Self::NameText { family, index } => {
                out.extend_from_slice(&[0xF1, *family, *index]);
            }
            Self::WindowColor(color) => {
                out.push(0xF8);
                match color {
                    WindowColor::Red => out.push(0x02),
                    WindowColor::Unknown(v) => out.push(*v),
                }
            }
            Self::Compression(param) => {
                out.push(0xF9);
                out.push(*param);
            }
        }
    }
}

/// Controller button that a field text code names.
///
/// The Steam release with Japanese holds these codes where the 2013 release
/// spells out the label, such as `[SWITCH]`. The variant meanings come from
/// aligning the dialogs of both releases. In a few dialogs [`Self::PageUp`] and
/// [`Self::PageDown`] pair with the opposite 2013 label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonCode {
    /// OK: `0xF6 0x10`.
    Ok,
    /// Page down: `0xF6 0x11`.
    PageDown,
    /// Camera: `0xF6 0x12`.
    Camera,
    /// Page up: `0xF6 0x13`.
    PageUp,
    /// Target: `0xF6 0x14`.
    Target,
    /// Start: `0xF6 0x15`.
    Start,
    /// Assist: `0xF6 0x16`.
    Assist,
    /// Directional up: `0xF6 0x17`.
    Up,
    /// Directional down: `0xF6 0x18`.
    Down,
    /// Directional left: `0xF6 0x19`.
    Left,
    /// Directional right: `0xF6 0x1A`.
    Right,
    /// Menu: `0xF7`.
    Menu,
    /// Switch: `0xF8`.
    Switch,
    /// Cancel: `0xF9`.
    Cancel,
}

impl ButtonCode {
    /// Lists every button.
    pub const ALL: [ButtonCode; 14] = [
        ButtonCode::Ok,
        ButtonCode::PageDown,
        ButtonCode::Camera,
        ButtonCode::PageUp,
        ButtonCode::Target,
        ButtonCode::Start,
        ButtonCode::Assist,
        ButtonCode::Up,
        ButtonCode::Down,
        ButtonCode::Left,
        ButtonCode::Right,
        ButtonCode::Menu,
        ButtonCode::Switch,
        ButtonCode::Cancel,
    ];

    /// Returns the button of the byte after `0xF6`, or `None` when the byte names no button.
    ///
    /// The byte is the button number in the digit glyphs of the language: `0x10`
    /// is the digit `0`, and `0x33` in Japanese.
    fn after_f6(raw: u8) -> Option<Self> {
        Some(match raw {
            0x10 | 0x33 => Self::Ok,
            0x11 | 0x34 => Self::PageDown,
            0x12 | 0x35 => Self::Camera,
            0x13 | 0x36 => Self::PageUp,
            0x14 | 0x37 => Self::Target,
            0x15 | 0x38 => Self::Start,
            0x16 | 0x39 => Self::Assist,
            0x17 | 0x3A => Self::Up,
            0x18 | 0x3B => Self::Down,
            0x19 | 0x3C => Self::Left,
            0x1A | 0x3D => Self::Right,
            _ => return None,
        })
    }

    /// Appends the raw bytes of the button to `out`, with the digit glyphs of the other languages.
    fn write_raw_bytes(&self, out: &mut Vec<u8>) {
        let second = match self {
            Self::Menu => return out.push(0xF7),
            Self::Switch => return out.push(0xF8),
            Self::Cancel => return out.push(0xF9),
            Self::Ok => 0x10,
            Self::PageDown => 0x11,
            Self::Camera => 0x12,
            Self::PageUp => 0x13,
            Self::Target => 0x14,
            Self::Start => 0x15,
            Self::Assist => 0x16,
            Self::Up => 0x17,
            Self::Down => 0x18,
            Self::Left => 0x19,
            Self::Right => 0x1A,
        };
        out.extend_from_slice(&[0xF6, second]);
    }
}

/// Text color codes used for formatting text.
///
/// These colors are specified with the 0xFE prefix followed by
/// a color code (0xD2-0xDB).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextColor {
    /// Grey text (0xD2)
    Grey = 0xD2,
    /// Blue text (0xD3)
    Blue = 0xD3,
    /// Red text (0xD4)
    Red = 0xD4,
    /// Purple text (0xD5)
    Purple = 0xD5,
    /// Green text (0xD6)
    Green = 0xD6,
    /// Cyan text (0xD7)
    Cyan = 0xD7,
    /// Yellow text (0xD8)
    Yellow = 0xD8,
    /// White text (0xD9)
    White = 0xD9,
    /// Flashing text (0xDA)
    Flash = 0xDA,
    /// Rainbow-colored text (0xDB)
    Rainbow = 0xDB,
}

impl TextColor {
    /// Creates a TextColor from its byte representation.
    ///
    /// # Arguments
    ///
    /// * `u8` - The byte value of the color code (0xD2-0xDB)
    ///
    /// # Returns
    ///
    /// The corresponding TextColor, or White if the byte is not a valid color code
    pub fn from_u8(u8: u8) -> Self {
        match u8 {
            0xD2 => TextColor::Grey,
            0xD3 => TextColor::Blue,
            0xD4 => TextColor::Red,
            0xD5 => TextColor::Purple,
            0xD6 => TextColor::Green,
            0xD7 => TextColor::Cyan,
            0xD8 => TextColor::Yellow,
            0xD9 => TextColor::White,
            0xDA => TextColor::Flash,
            0xDB => TextColor::Rainbow,
            _ => TextColor::White,
        }
    }
}

/// Window color codes used for formatting text windows.
///
/// These colors are specified with the 0xF8 prefix followed by
/// a color code.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(u8)]
pub enum WindowColor {
    /// Red window color (0x2)
    Red = 0x2,
    /// Unknown window color
    Unknown(u8),
}

impl WindowColor {
    /// Creates a WindowColor from its byte representation.
    ///
    /// # Arguments
    ///
    /// * `u8` - The byte value of the window color code
    ///
    /// # Returns
    ///
    /// The corresponding WindowColor, or Unknown if the byte is not a known color code
    pub fn from_u8(u8: u8) -> Self {
        match u8 {
            0x2 => WindowColor::Red,
            _ => WindowColor::Unknown(u8),
        }
    }
}

impl fmt::Display for Character {
    /// Writes a text character as its UTF-8 character and a control code as a name in braces.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text: String = {
            match self {
                Character::ClearWindow => "{ClearWindow}\n".to_string(),
                Character::Compression(id) => format!("{{Compression_{:X}}}", id),
                Character::TextColor(color) => color.to_string(),
                Character::MonospaceToggle => "{Monospace}".to_string(),
                Character::EndOfLine => "\n".to_string(),
                Character::NameCharacter(id) => format!("{{Character_{:X}}}", id),
                Character::NameUsedSkill(value) => format!("{{NameUsedSkill_{value:X}}}"),
                Character::NameItem(value) => format!("{{NameItem_{value:X}}}"),
                Character::NameTarget(value) => format!("{{NameTarget_{value:X}}}"),
                Character::NameTargetLetter(value) => format!("{{NameTargetLetter_{value:X}}}"),
                Character::NameCharacterBattle(value) => {
                    format!("{{NameCharacterBattle_{value:X}}}")
                }
                Character::Number(value) => format!("{{Number_{value}}}"),
                Character::NameText { family, index } => {
                    format!("{{NameText_{family:X}_{index:X}}}")
                }
                Character::PartyCharacterName(id) => format!("{{PartyCharacter_{:X}}}", id),
                Character::Tab => "{Tab}".to_string(),
                Character::TabWide => "{TabWide}".to_string(),
                Character::NameWeakElement(value) => format!("{{NameWeakElement_{value:X}}}"),
                Character::Text(c) => CHARACTERS[*c as usize].to_string(),
                Character::Ligature(_) => self
                    .ligature_glyphs()
                    .iter()
                    .map(|glyph| CHARACTERS[*glyph as usize])
                    .collect(),
                Character::Unicode(c) => c.to_string(),
                Character::Button(button) => format!("{{Button({button:?})}}"),
                Character::Unknown(c) => format!("{{Unknown({:X})}}", c),
                Character::VariableDecimal => "{VariableDecimal}".to_string(),
                Character::VariableHex => "{VariableHex}".to_string(),
                Character::VariableDecimalPadded => "{VariableDecimalPadded}".to_string(),
                Character::UnknownFEParameter(param) => {
                    format!("{{UnknownFEParameter({:X})}}", param)
                }
                Character::Wait(time) => format!("{{Wait({:X})}}", time),
                Character::WaitForOk => "{WaitForOk}".to_string(),
                Character::ExtendedChar(a, b) => {
                    format!("{{Extended({:02X}{:02X})}}", a, b)
                }
                Character::ScrollWait => "{ScrollWait}".to_string(),
                Character::InlineData { offset, length } => {
                    format!("{{InlineData({:04X},{:04X})}}", offset, length)
                }
                Character::WindowColor(color) => color.to_string(),
            }
        };
        f.write_str(&text)
    }
}

impl fmt::Display for TextColor {
    /// Writes the color as `{Color::Name}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text: String = {
            match self {
                TextColor::Grey => "{Color::Grey}".to_string(),
                TextColor::Blue => "{Color::Blue}".to_string(),
                TextColor::Red => "{Color::Red}".to_string(),
                TextColor::Purple => "{Color::Purple}".to_string(),
                TextColor::Green => "{Color::Green}".to_string(),
                TextColor::Cyan => "{Color::Cyan}".to_string(),
                TextColor::Yellow => "{Color::Yellow}".to_string(),
                TextColor::White => "{Color::White}".to_string(),
                TextColor::Flash => "{Color::Flash}".to_string(),
                TextColor::Rainbow => "{Color::Rainbow}".to_string(),
            }
        };
        f.write_str(&text)
    }
}

impl fmt::Display for WindowColor {
    /// Writes the color as `{WindowColor::Name}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text: String = {
            match self {
                WindowColor::Red => "{WindowColor::Red}".to_string(),
                WindowColor::Unknown(u8) => format!("{{WindowColor::Unknown({:X})}}", u8),
            }
        };
        f.write_str(&text)
    }
}
