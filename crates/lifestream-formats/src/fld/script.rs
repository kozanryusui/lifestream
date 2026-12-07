//! Script section parsing for FF7 field files.
//!
//! The script section contains the logic and dialog for a field. It defines
//! a set of named entities (NPCs, triggers, the player character, etc.),
//! each with up to 32 script entry points. Script bytecode is stored as one
//! contiguous arena. This module keeps raw bytecode and entry offsets without
//! interpreting opcodes.
//!
//! The section also embeds:
//! - A dialog table with field-encoded text strings ([`Text<Field>`])
//! - AKAO sound/music entries (extracted but not parsed beyond their headers)
//!
//! # Robustness
//!
//! Several field files contain malformed data (broken dialog offsets,
//! truncated AKAO entries, implausible counts). The parser uses sanity checks
//! so malformed optional data does not abort field loading.
use crate::common::text::{Field, Text};
use binrw::{binread, BinRead, BinResult, Endian, FilePtr, NullString};
use log::{trace, warn};
use std::io::{Read, Seek, SeekFrom};

/// Number of script entry slots per field entity.
pub const ENTITY_SCRIPT_COUNT: usize = 32;

/// Script section containing entities and dialog data.
#[binread]
#[derive(Debug)]
pub struct ScriptSection {
    #[br(magic = 0x0502u16)]
    #[br(temp)]
    entity_count: u8,
    #[br(temp)]
    model_count: u8,
    dialogs: FilePtr<u16, DialogSection>,
    #[br(temp)]
    akao_count: u16,
    #[br(pad_after = 6)]
    #[br(temp)]
    scale: u16,
    #[br(pad_size_to = 8, map = |x: NullString| x.to_string().to_lowercase())]
    #[br(temp)]
    creator: String,
    #[br(pad_size_to = 8, map = |x: NullString| x.to_string().to_lowercase())]
    /// Field name identifier stored in the script section header.
    #[br(temp)]
    pub name: String,
    #[br(count = entity_count, map = |v: Vec<[u8; 8]>| v.iter().map(|s| String::from_utf8_lossy(s).replace('\0', "")).collect())]
    entity_names: Vec<String>,
    #[br(count = akao_count)]
    akaos: Vec<FilePtr<u32, AkaoEntry>>,
    #[br(count = entity_count)]
    entity_scripts_offsets: Vec<[u16; ENTITY_SCRIPT_COUNT]>,
    #[br(calc = 2 + 1 + 1 + 2 + 2 + 6 + 2 + 8 + 8 + (entity_count as usize)*8 + (akao_count as usize)*4 + (entity_count as usize)*2*ENTITY_SCRIPT_COUNT)]
    offset_scripts: usize,
    /// Validated byte count between script entries and the next section.
    #[br(temp, try_calc = (std::cmp::min(dialogs.ptr as u32, akaos.iter().map(|fp| fp.ptr).min().unwrap_or(dialogs.ptr as u32)) as usize).checked_sub(offset_scripts).ok_or_else(|| anyhow::anyhow!("script arena ends before its start")))]
    script_size: usize,
    /// Script bytes bounded by the earliest following section.
    #[br(count = script_size)]
    scripts_raw: Vec<u8>,
}

#[derive(Debug)]
struct DialogSection {
    // This section handles malformed field data. "nivgate" stores a dialog
    // pointer beyond EOF. "las4_42" stores a dialog pointer into the AKAO
    // region and produces an implausible count.
    /// Dialog text entries.
    dialogs: Vec<Text<Field>>,
}

impl BinRead for DialogSection {
    type Args<'a> = ();

    /// Reads a dialog table from the current reader position.
    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let section_start = reader.stream_position()?;
        let raw_dialog_count = match u16::read_options(reader, endian, ()) {
            Ok(count) => count,
            Err(error) => {
                warn!("failed to read dialog count, ignoring dialog table: {error}");
                return Ok(Self::empty());
            }
        };

        let Some(dialog_count) = Self::normalized_dialog_count(reader, endian, raw_dialog_count)?
        else {
            return Ok(Self::empty());
        };

        let mut dialog_offsets = Vec::with_capacity(usize::from(dialog_count));
        for _ in 0..dialog_count {
            match u16::read_options(reader, endian, ()) {
                Ok(offset) => dialog_offsets.push(offset),
                Err(error) => {
                    warn!("failed to read dialog offset, ignoring dialog table: {error}");
                    return Ok(Self::empty());
                }
            }
        }

        if !Self::offset_table_matches_count(dialog_count, &dialog_offsets) {
            warn!("dialog offset table does not match dialog count, ignoring dialog table");
            return Ok(Self::empty());
        }

        let mut dialogs = Vec::with_capacity(dialog_offsets.len());
        for offset in &dialog_offsets {
            reader.seek(SeekFrom::Start(section_start + u64::from(*offset)))?;
            match read_dialog_line(reader, endian, ()) {
                Ok(dialog) => dialogs.push(dialog),
                Err(error) => {
                    warn!("failed to read dialog line, ignoring dialog table: {error}");
                    return Ok(Self::empty());
                }
            }
        }

        Ok(Self { dialogs })
    }
}

impl DialogSection {
    /// Returns an empty dialog section.
    fn empty() -> Self {
        Self {
            dialogs: Vec::new(),
        }
    }

    /// Returns the decoded dialog count from the raw table count.
    ///
    /// A raw `0x0000` count with first offset `0x0202` stores 256 entries.
    /// The first offset is the end of the offset table, so `0x0202` derives
    /// from the count word plus 256 `u16` offsets.
    fn normalized_dialog_count<R: Read + Seek>(
        reader: &mut R,
        endian: Endian,
        raw_count: u16,
    ) -> BinResult<Option<u16>> {
        if raw_count > 1000 {
            warn!("implausible dialog count {raw_count}, ignoring dialog table");
            return Ok(None);
        }

        if raw_count != 0 {
            return Ok(Some(raw_count));
        }

        let offsets_start = reader.stream_position()?;
        let first_offset = match u16::read_options(reader, endian, ()) {
            Ok(offset) => offset,
            Err(error) => {
                warn!("failed to read first dialog offset, ignoring dialog table: {error}");
                return Ok(None);
            }
        };
        reader.seek(SeekFrom::Start(offsets_start))?;

        if first_offset == 0x0202 {
            Ok(Some(256))
        } else {
            Ok(Some(0))
        }
    }

    /// Returns whether the first text offset matches the decoded table size.
    fn offset_table_matches_count(dialog_count: u16, dialog_offsets: &[u16]) -> bool {
        let Some(first_offset) = dialog_offsets.first() else {
            return dialog_count == 0;
        };
        let expected_first_offset = 2u16.saturating_add(dialog_count.saturating_mul(2));
        *first_offset == expected_first_offset
    }
}

#[derive(BinRead, Debug, Clone)]
pub enum AkaoEntry {
    #[br(magic = b"AKAO")]
    Akao(Akao),
    #[br(magic = b"KAO")]
    Kao(Akao),
    #[br(magic = b"AKA")]
    Aka(Akao),
    #[br(magic = 0x0A000A12u32)]
    Tutorial,
    /// Entry whose pointer does not reach a known header, for example the
    /// first entry of `las4_0` in the German and Spanish releases, which
    /// points 6 bytes past its `AKAO` header.
    Unmarked {
        /// Byte at the entry pointer `+4`, which the music opcodes read as the
        /// one-based track.
        #[br(pad_before = 4)]
        reference: u8,
    },
}

impl AkaoEntry {
    /// Returns the zero-based music track that the entry plays, or `None` for none.
    ///
    /// Music headers store a one-based track in the low ID byte; zero selects
    /// no music. A malformed `KAO` or `AKA` entry starts one byte into its
    /// magic, so its track byte is the high byte of the parsed ID. Fields
    /// `sininb1` and `sininb2` store zero there. An [`AkaoEntry::Unmarked`]
    /// entry uses the byte at its pointer `+4`, as the music opcodes do.
    pub fn music_track(&self) -> Option<u16> {
        match self {
            Self::Akao(akao) => (akao.id & 0x00ff).checked_sub(1),
            Self::Kao(akao) | Self::Aka(akao) => (akao.id >> 8).checked_sub(1),
            Self::Tutorial => None,
            Self::Unmarked { reference } => u16::from(*reference).checked_sub(1),
        }
    }
}

#[binread]
#[derive(Debug, Clone, Copy)]
pub struct Akao {
    /// Music or sound id stored in the AKAO entry header.
    pub id: u16,
    /// Payload length stored in the entry header.
    pub length: u16,
    /// Reverb preset id.
    pub reverb_type: u16,
    /// Timestamp year field from the entry header.
    pub created_year: u8,
    /// Timestamp month field from the entry header.
    pub created_month: u8,
    /// Timestamp day field from the entry header.
    pub created_day: u8,
    /// Timestamp hour field from the entry header.
    pub created_hour: u8,
    /// Timestamp minute field from the entry header.
    pub created_minute: u8,
    /// Timestamp second field from the entry header.
    pub created_second: u8,
    // Some files are up to 4 bytes shorter than claimed in the header.
    // Since we don't parse them anyway, just discard them for now.
    #[br(try, count = length)]
    #[br(temp)]
    data: Vec<u8>,
}

#[binrw::parser(reader, endian)]
fn read_dialog_line() -> BinResult<Text<Field>> {
    let mut out = Vec::<u8>::with_capacity(1000);
    // Normally, terminating dialog parsing when encountering 0xFF is enough.
    // However, the field "life" claims to have one dialog, but actually doesn't,
    // and the respective dialog offset points to an AKAO section instead.
    // In this case we just accept that the file is broken, parse until EOF, and discard the data.
    while let Ok(input) = u8::read_options(reader, endian, ()) {
        if input != 0xFF {
            out.push(input);
        } else {
            let dialog = Text::<Field>::parse(&out).map_err(|e| {
                warn!("failed to parse dialog: {}", e);
                binrw::Error::Io(std::io::Error::other(e.to_string()))
            })?;
            trace!("parsed dialog:\n{:?}", dialog);
            return Ok(dialog);
        }
    }

    // We did not terminate on 0xFF, indicating a broken dialog.
    warn!("read past EOF, ignoring broken dialog");
    Ok(Text::new())
}

impl ScriptSection {
    /// Returns the raw script arena for the field.
    ///
    /// The arena starts at `offset_scripts` and ends right before the next
    /// section (dialog or AKAO). Script entry slots in [`Entity`] point into
    /// this arena.
    pub fn get_script_arena(&self) -> Vec<u8> {
        self.scripts_raw.clone()
    }

    /// Builds entity records with script entry offsets.
    pub fn get_entities(&self) -> Vec<Entity> {
        std::iter::zip(
            self.entity_names.clone(),
            self.entity_scripts_offsets.clone(),
        )
        .map(|(name, raw_offsets)| {
            let mut script_entry_offsets = [None; ENTITY_SCRIPT_COUNT];
            for (index, raw_offset) in raw_offsets.iter().enumerate() {
                let corrected = usize::from(*raw_offset).checked_sub(self.offset_scripts);
                let corrected = corrected.filter(|offset| *offset < self.scripts_raw.len());
                let Some(corrected) = corrected.and_then(|offset| u16::try_from(offset).ok())
                else {
                    warn!(
                        "script offset outside arena: raw={} start={} length={}",
                        raw_offset,
                        self.offset_scripts,
                        self.scripts_raw.len()
                    );
                    continue;
                };
                script_entry_offsets[index] = Some(corrected);
            }

            Entity {
                name,
                script_entry_offsets,
            }
        })
        .collect()
    }

    /// Returns the AKAO entries from the script section.
    ///
    /// The script section stores these entries separately from the bytecode
    /// arena. Header ids identify the corresponding music entries
    /// from field-script opcode operands.
    pub fn get_akao_entries(&self) -> Vec<AkaoEntry> {
        self.akaos.iter().map(|entry| entry.value.clone()).collect()
    }

    /// Returns the dialog text vector from the script section.
    pub fn get_dialogs(&self) -> Vec<Text<Field>> {
        self.dialogs.value.dialogs.clone()
    }
}

#[derive(Debug)]
/// Entity name and its associated script entry offsets.
pub struct Entity {
    /// Entity name.
    pub name: String,
    /// Script entry offsets into the field-level script arena.
    ///
    /// Each offset is relative to the start of the script arena in the same
    /// [`ScriptSection`]. Invalid entries are absent and must not execute arena
    /// offset zero. The field format stores 32 entry slots per entity.
    pub script_entry_offsets: [Option<u16>; ENTITY_SCRIPT_COUNT],
}
