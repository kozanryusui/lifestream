//! Writes the text that a game executable holds as a typed Rust static.
//!
//! The command reads every text slot that [`addresses::GAME_TEXT`] names and
//! writes the `GameText` static of the selected language to the localization
//! crate. The tree mirrors the types of `crates/lifestream-localization/src/game`:
//! groups become struct literals, slots become string literals, and slot lists
//! or rows of words become arrays. Item name ranks and the byte strings of the
//! snowboard font keep their raw values.
//!
//! The tree names the slots by their `ff7_en.exe` address. The other languages
//! translate these addresses through their own table, because every executable
//! places and sizes its tables differently. A line that an executable splits
//! into several slots is joined with a space.
//!
//! Slots hold field text that ends with `0xFF`. The command decodes every
//! slot to Unicode and fails when the decoded text does not encode back to
//! the same bytes, so the runtime encoder reproduces the original glyphs.
//! Japanese slots decode through the Japanese glyph table instead, and the
//! `ff7_ja` executable uses the addresses of `ff7_en.exe`.

mod addresses;
mod de;
mod es;
mod fr;

use super::image::ExecutableImage;
use super::snowboard_tables::{byte_literal, byte_string};
use addresses::{Node, GAME_TEXT};

use anyhow::{bail, Context, Result};
use clap::{Args, ValueEnum};
use lifestream_formats::common::text::{
    japanese::{japanese_character, japanese_glyph, JapaneseGlyph},
    Character, Field, Text,
};
use std::{collections::BTreeSet, fmt::Write, fs, path::PathBuf};

/// Selects the language, the executable and the output file.
#[derive(Args)]
pub struct Options {
    /// Language of the executable.
    #[arg(long, value_enum, default_value = "en")]
    language: Language,
    /// Game executable of the language.
    #[arg(long)]
    exe: PathBuf,
    /// Output Rust file; defaults to the language file of the localization crate.
    #[arg(long)]
    output: Option<PathBuf>,
}

/// Language of a game executable.
#[derive(Clone, Copy, ValueEnum)]
enum Language {
    /// `ff7_en.exe`.
    En,
    /// `ff7_de.exe`.
    De,
    /// `ff7_fr.exe`.
    Fr,
    /// `ff7_es.exe`.
    Es,
    /// `ff7_ja`, the executable without a file extension of the newer Steam release.
    Ja,
}

impl Language {
    /// Returns the module name and the English name of the language.
    fn names(&self) -> (&'static str, &'static str) {
        match self {
            Self::En => ("en", "English"),
            Self::De => ("de", "German"),
            Self::Fr => ("fr", "French"),
            Self::Es => ("es", "Spanish"),
            Self::Ja => ("ja", "Japanese"),
        }
    }

    /// Returns the column count of the name entry character grid.
    ///
    /// The executables compare the column index with this value when they draw the grid.
    fn grid_columns(&self) -> usize {
        match self {
            Self::En | Self::Fr | Self::Ja => 10,
            Self::De => 11,
            Self::Es => 12,
        }
    }

    /// Returns the first column X of the name entry character grid in logical pixels.
    ///
    /// The executables add `0x50`, `0x43` or `0x3F` native menu pixels to the
    /// column position; a logical pixel is two native menu pixels.
    fn grid_first_x(&self) -> f32 {
        match self {
            Self::En | Self::Fr | Self::Ja => 40.0,
            Self::De => 33.5,
            Self::Es => 31.5,
        }
    }

    /// Returns the first address, stride and record count of a table of field
    /// text records, by its English address.
    ///
    /// The executables give these tables other strides and counts per language.
    fn records(&self, address: u32) -> Result<(u32, u32, u32)> {
        Ok(match (address, self) {
            (addresses::RUNNER_NAMES, Self::En | Self::Ja) => (address, 7, 45),
            (addresses::RUNNER_NAMES, Self::De) => (0x0097_0388, 8, 41),
            (addresses::RUNNER_NAMES, Self::Fr) => (0x0097_03B8, 10, 40),
            (addresses::RUNNER_NAMES, Self::Es) => (0x0097_1388, 8, 41),
            (addresses::PRIZE_NAMES, Self::En | Self::Ja) => (address, 16, 24),
            (addresses::PRIZE_NAMES, Self::De) => (0x0097_00E8, 17, 24),
            (addresses::PRIZE_NAMES, Self::Fr) => (0x0097_0100, 18, 24),
            (addresses::PRIZE_NAMES, Self::Es) => (0x0097_10E8, 17, 24),
            _ => bail!("no record table at English address {address:#x}"),
        })
    }

    /// Returns the table index of each record in English order.
    ///
    /// The translated prize tables sort the same 24 prizes differently. English
    /// prize slots stay authoritative, so each slot receives its translated name.
    fn record_order(&self, address: u32, count: u32) -> Vec<u32> {
        if address == addresses::PRIZE_NAMES && !matches!(self, Self::En | Self::Ja) {
            return TRANSLATED_PRIZE_ORDER.to_vec();
        }
        (0..count).collect()
    }

    /// Returns the slots of the language for an English slot address.
    fn slots(&self, address: u32) -> Result<Vec<u32>> {
        let table = match self {
            // The Japanese executable has the addresses of the English one.
            Self::En | Self::Ja => return Ok(vec![address]),
            Self::De => de::SLOTS,
            Self::Fr => fr::SLOTS,
            Self::Es => es::SLOTS,
        };
        table
            .iter()
            .find(|(english, _)| *english == address)
            .map(|(_, slots)| slots.to_vec())
            .with_context(|| format!("no slot for English address {address:#x}"))
    }

    /// Returns the first slot of the language for an English slot address.
    fn slot(&self, address: u32) -> Result<u32> {
        self.slots(address)?
            .first()
            .copied()
            .with_context(|| format!("empty slot list for English address {address:#x}"))
    }
}

/// Table index in the translated prize tables of each English prize slot.
const TRANSLATED_PRIZE_ORDER: [u32; 24] = [
    0, 1, 2, 3, 8, 10, 11, 9, 12, 13, 19, 20, 21, 22, 4, 5, 6, 7, 14, 15, 17, 18, 23, 16,
];

/// Row count of the name entry character grid in every language.
const GRID_ROWS: usize = 7;

/// Rows that complete the Japanese name entry grid, one byte per character.
///
/// `ff7_ja` holds the rows from あ to ま. The rows after them are not in its
/// grid table, because the newer Steam release names characters on another screen.
const JAPANESE_EXTRA_GRID: &str = "やゆよらりるれろわをんっゃゅょー・！？";

/// Longest slot text in bytes, a guard against reading past a missing terminator.
const SLOT_LIMIT: usize = 256;

/// Slot of `ff7_es.exe` that fills its `0x46` bytes with `0x00` padding and has
/// no terminator, with the length of its text: `Núm`.
const UNTERMINATED: (u32, usize) = (0x0099_214C, 3);

/// Reads the text slots and writes the Rust static.
pub fn run(options: Options) -> Result<()> {
    let image = ExecutableImage::read(&options.exe)?;
    let (module, name) = options.language.names();
    let mut types = BTreeSet::new();
    collect_types(&GAME_TEXT, &mut types);
    let mut body = String::new();
    write_node(&image, &options.language, &GAME_TEXT, 0, &mut body)?;

    let mut source = String::new();
    writeln!(
        source,
        "//! Holds the {name} text of the game executable.\n//!\n//! Written by `tools gen ui-text` from `ff7_{module}.exe`. Do not edit by hand.\n"
    )?;
    let imports = types.into_iter().collect::<Vec<_>>().join(", ");
    writeln!(source, "use super::{{{imports}}};\n")?;
    writeln!(source, "/// {name} text of the game executable.")?;
    writeln!(source, "pub(crate) static GAME_TEXT: GameText = {body};")?;
    let output = options.output.unwrap_or_else(|| {
        PathBuf::from(format!(
            "crates/lifestream-localization/src/game/{module}.rs"
        ))
    });
    fs::write(&output, source).with_context(|| format!("cannot write {}", output.display()))?;
    println!("wrote {}", output.display());
    Ok(())
}

/// Adds the type names of every group in `node` to `types`.
fn collect_types(node: &Node, types: &mut BTreeSet<&'static str>) {
    if let Node::Group(name, fields) = node {
        types.insert(name);
        for (_, field) in fields.iter() {
            collect_types(field, types);
        }
    }
}

/// Appends the Rust expression of `node` to `out`.
fn write_node(
    image: &ExecutableImage,
    language: &Language,
    node: &Node,
    depth: usize,
    out: &mut String,
) -> Result<()> {
    let indent = "    ".repeat(depth + 1);
    match node {
        Node::Group(name, fields) => {
            writeln!(out, "{name} {{")?;
            for (field, value) in fields.iter() {
                write!(out, "{indent}{field}: ")?;
                write_node(image, language, value, depth + 1, out)?;
                writeln!(out, ",")?;
            }
            write!(out, "{}}}", "    ".repeat(depth))?;
        }
        Node::Text(address) => write!(out, "{:?}", joined_text(image, language, *address)?)?,
        Node::List(addresses) => {
            let texts = addresses
                .iter()
                .map(|address| {
                    joined_text(image, language, *address).map(|text| format!("{text:?}"))
                })
                .collect::<Result<Vec<_>>>()?;
            write!(out, "[{}]", texts.join(", "))?;
        }
        Node::Grid(address) => {
            let bytes = image.bytes(
                language.slot(*address)?,
                language.grid_columns() * GRID_ROWS,
            )?;
            let mut bytes = bytes.to_vec();
            if matches!(language, Language::Ja) {
                bytes.extend(Text::<Field>::encode_japanese(JAPANESE_EXTRA_GRID));
            }
            let values = bytes.iter().map(u8::to_string).collect::<Vec<_>>();
            write!(out, "&[{}]", values.join(", "))?;
        }
        Node::GridColumns => write!(out, "{}", language.grid_columns())?,
        Node::GridFirstX => write!(out, "{:?}", language.grid_first_x())?,
        Node::Words(address, count) => {
            let first = language.slot(*address)?;
            let values = (0..*count as u32)
                .map(|index| image.u16(first + 2 * index).map(|value| value.to_string()))
                .collect::<Result<Vec<_>>>()?;
            write!(out, "[{}]", values.join(", "))?;
        }
        Node::Ascii(address) => {
            let bytes = byte_string(image, language.slot(*address)?)?;
            write!(out, "{}", byte_literal(&bytes))?;
        }
        Node::AsciiTable(table, count) => {
            let table = language.slot(*table)?;
            let strings = (0..*count as u32)
                .map(|index| {
                    Ok(byte_literal(&byte_string(
                        image,
                        image.u32(table + 4 * index)?,
                    )?))
                })
                .collect::<Result<Vec<_>>>()?;
            write!(out, "[{}]", strings.join(", "))?;
        }
        Node::Records(address) => {
            let (first, stride, count) = language.records(*address)?;
            let records = language
                .record_order(*address, count)
                .into_iter()
                .map(|index| {
                    let record = image.bytes(first + stride * index, stride as usize)?;
                    // A record ends at `0xFF`; zero is a padding space, except in
                    // Japanese prize names, where it is a glyph.
                    let end = record.iter().position(|byte| *byte == 0xff);
                    let text = record.get(..end.unwrap_or(record.len())).unwrap_or(record);
                    let length = match language {
                        Language::Ja if *address == addresses::PRIZE_NAMES => text.len(),
                        _ => text
                            .iter()
                            .rposition(|byte| *byte != 0)
                            .map_or(0, |last| last + 1),
                    };
                    let text = text.get(..length).unwrap_or(text);
                    // `ff7_ja` keeps the English runner names in the English encoding.
                    if matches!(language, Language::Ja) && *address == addresses::RUNNER_NAMES {
                        let mut raw = text.to_vec();
                        raw.push(0xff);
                        let name = Text::<Field>::parse(&raw)?.to_utf8();
                        return Ok(byte_literal(&Text::<Field>::encode_japanese(&name)));
                    }
                    Ok(byte_literal(text))
                })
                .collect::<Result<Vec<_>>>()?;
            write!(out, "&[{}]", records.join(", "))?;
        }
        Node::AsciiMenus(table, count) => {
            let table = language.slot(*table)?;
            let menus = (0..*count as u32)
                .map(|menu| {
                    let record = table + 0x14 * menu;
                    let labels = image.u32(record + 0x10)?;
                    let strings = (0..image.i16(record + 4)? as u32)
                        .map(|index| {
                            Ok(byte_literal(&byte_string(
                                image,
                                image.u32(labels + 4 * index)?,
                            )?))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    Ok(format!("&[{}]", strings.join(", ")))
                })
                .collect::<Result<Vec<_>>>()?;
            write!(out, "[{}]", menus.join(", "))?;
        }
        // English holds the row in one slot, the other languages one word per slot.
        Node::Split(address) => {
            let words = language
                .slots(*address)?
                .into_iter()
                .map(|slot| slot_text(image, language, slot))
                .collect::<Result<Vec<_>>>()?
                .iter()
                .flat_map(|text| match language {
                    Language::En | Language::Ja => {
                        text.split_whitespace().map(str::to_owned).collect()
                    }
                    _ => vec![text.clone()],
                })
                .map(|word| format!("{word:?}"))
                .collect::<Vec<_>>();
            write!(out, "[{}]", words.join(", "))?;
        }
    }
    Ok(())
}

/// Returns the text of the slots that hold an English slot, joined with a space.
fn joined_text(image: &ExecutableImage, language: &Language, address: u32) -> Result<String> {
    let texts = language
        .slots(address)?
        .into_iter()
        .map(|slot| slot_text(image, language, slot))
        .collect::<Result<Vec<_>>>()?;
    Ok(texts.join(" "))
}

/// Decodes the field text slot at `address` and checks that it encodes back to the same bytes.
fn slot_text(image: &ExecutableImage, language: &Language, address: u32) -> Result<String> {
    let bytes = image.bytes(address, SLOT_LIMIT)?;
    let end = match UNTERMINATED {
        (slot, length) if slot == address => length,
        _ => bytes
            .iter()
            .position(|byte| *byte == 0xFF)
            .with_context(|| format!("text slot {address:#x} has no terminator"))?,
    };
    let mut slot = bytes
        .get(..end)
        .with_context(|| format!("text slot {address:#x} is truncated"))?
        .to_vec();
    slot.push(0xFF);
    let parsed = Text::<Field>::parse(&slot)
        .with_context(|| format!("cannot parse text slot {address:#x}"))?;
    if matches!(language, Language::Ja) {
        return japanese_text(&parsed)
            .with_context(|| format!("cannot decode Japanese text slot {address:#x}"));
    }
    let text = parsed.to_utf8();
    if Text::<Field>::from_str_lossy(&text).to_raw_bytes() != slot {
        bail!("text slot {address:#x} ({text:?}) does not encode back to its bytes");
    }
    Ok(text)
}

/// Decodes Japanese field text and checks that every glyph has a character.
///
/// The sheets repeat some kanji, so the bytes need not encode back, but the
/// characters select the same image.
fn japanese_text(text: &Text<Field>) -> Result<String> {
    let mut decoded = String::new();
    for character in &text.text {
        let glyph = match character {
            Character::Text(cell) => JapaneseGlyph {
                page: 0,
                cell: *cell,
            },
            // The Japanese menus write the button symbols with this prefix on empty cells.
            Character::ExtendedChar(0xFD, cell @ 0xF6..=0xF9) => {
                decoded.push(['〇', '△', '☐', '✕'][usize::from(*cell - 0xF6)]);
                continue;
            }
            Character::ExtendedChar(prefix, cell) => JapaneseGlyph::extended(*prefix, *cell)
                .with_context(|| format!("invalid prefix {prefix:#x}"))?,
            other => bail!("Japanese text holds the control code {other:?}"),
        };
        // The space cell shows nothing, so the table has no character for it.
        if japanese_glyph(' ') == Some(glyph) {
            decoded.push(' ');
            continue;
        }
        decoded
            .push(japanese_character(&glyph).with_context(|| format!("cell {glyph:?} is empty"))?);
    }
    Ok(decoded)
}
