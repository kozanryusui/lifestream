//! Native PC save loading and writing assemble persistent memory here.
//!
//! The format crate owns the fifteen-slot container. Memory validates and loads
//! a selected slot, preserving unknown persistent bytes. Callers own file
//! publication and runtime placement; native saves exclude transient VM state.

use crate::{
    persistence::extension::SaveExtension, script::runtime::BattleResult, Config, FF7Memory,
    NativeResumeDestination, PcSavePreview,
};
use lifestream_formats::{
    Parsable, PcSave, PcSaveSlot, SavePreview, Savemap, PC_SAVE_SLOT_COUNT, PC_SAVE_SLOT_SIZE,
};

use anyhow::{ensure, Context, Result};
use binrw::{BinReaderExt, BinWriterExt};
use std::io::{Cursor, Read, Seek, Write};

/// Identifies a native PC save slot in the zero-based range `0..15`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcSaveSlotIndex(
    /// Validated zero-based position in the fifteen-slot container.
    pub(crate) usize,
);

impl PcSaveSlotIndex {
    /// Validates a zero-based container slot index.
    pub fn new(index: usize) -> Result<Self> {
        ensure!(
            index < PC_SAVE_SLOT_COUNT,
            "PC save slot {index} is outside 0..15"
        );
        Ok(Self(index))
    }
}

impl FF7Memory {
    /// Decodes an occupied slot's presentation without restoring gameplay memory.
    ///
    /// Empty slots return [`None`], regardless of stale payload bytes. A bad
    /// checksum does not suppress a decodable preview; activation still validates
    /// the checksum through [`Self::load_pc_save_slot`].
    pub fn pc_save_preview(
        save: &PcSave,
        index: &PcSaveSlotIndex,
    ) -> Result<Option<PcSavePreview>> {
        if !save.occupied_slots.contains(index.0) {
            return Ok(None);
        }
        let slot = &save.slots[index.0];
        let mut cursor = Cursor::new(slot.bytes.as_slice());
        cursor.set_position(4);
        Ok(Some(PcSavePreview {
            values: cursor.read_le().context("decode save preview")?,
            colors: cursor.read_le().context("decode save window colors")?,
            checksum_valid: slot.checksum_matches(),
        }))
    }

    /// Interprets the saved module request without changing memory.
    pub fn native_resume_destination(&self) -> NativeResumeDestination {
        match self.savemap.current_module {
            0 | 1 => NativeResumeDestination::Field {
                map_id: self.savemap.current_location,
                x: self.savemap.field_position_x,
                y: self.savemap.field_position_y,
                triangle: self.savemap.field_walkmesh_id,
                direction: self.savemap.field_direction,
            },
            3 => NativeResumeDestination::World,
            module => NativeResumeDestination::Unsupported { module },
        }
    }

    /// Loads an occupied slot after validating its container, checksum, and data.
    ///
    /// Failure leaves memory unchanged. Success replaces all persistent regions
    /// and clears temporary field state and prior battle results. Kernel metadata
    /// remains installed. Saved party order, masks, colors, and script bits are
    /// preserved without gameplay reconciliation. The returned [`PcSave`] retains
    /// other slots for later writing. The host validates and enters the saved location.
    pub fn load_pc_save<R: Read + Seek>(
        &mut self,
        reader: &mut R,
        index: &PcSaveSlotIndex,
    ) -> Result<PcSave> {
        let save = PcSave::from_reader(reader).context("read PC save container")?;
        self.load_pc_save_slot(&save, index)?;
        Ok(save)
    }

    /// Loads an occupied slot from a decoded container without rereading its source.
    /// Validation and transient-state reset follow [`Self::load_pc_save`]. The
    /// save extension becomes empty; [`Self::load_save_extension`] installs the slot's entry.
    pub fn load_pc_save_slot(&mut self, save: &PcSave, index: &PcSaveSlotIndex) -> Result<()> {
        ensure!(
            save.occupied_slots.contains(index.0),
            "PC save slot {} is empty",
            index.0
        );
        let slot = &save.slots[index.0];
        ensure!(
            slot.checksum_matches(),
            "PC save slot {} checksum mismatch",
            index.0
        );
        let mut cursor = Cursor::new(slot.bytes.as_slice());
        let savemap = Savemap::from_savemap_bytes(&cursor.read_le()?)
            .with_context(|| format!("decode PC save slot {} savemap", index.0))?;
        let field_banks = cursor.read_le()?;
        let config = Config::from_config_bytes(&cursor.read_le()?)
            .with_context(|| format!("decode PC save slot {} configuration", index.0))?;
        ensure!(
            cursor.position() == PC_SAVE_SLOT_SIZE as u64,
            "PC save slot layout mismatch"
        );

        self.savemap = savemap;
        self.field_banks = field_banks;
        self.config = config;
        self.field_temp.fill(0);
        self.last_field_id = 0;
        self.last_battle_result = BattleResult::Victory;
        self.extension = SaveExtension::default();
        Ok(())
    }

    /// Encodes persistent state with a recalculated checksum and existing preview.
    ///
    /// This preserves a loaded preview for byte-level inspection. Use
    /// [`Self::write_pc_save`] to refresh it before a gameplay save. Temporary
    /// field variables, battle results, and kernel metadata are excluded.
    pub fn to_pc_save_slot(&self) -> Result<PcSaveSlot> {
        self.encode_pc_save_slot(&self.savemap)
    }

    /// Encodes the supplied savemap with current banks, configuration, and checksum.
    fn encode_pc_save_slot(&self, savemap: &Savemap) -> Result<PcSaveSlot> {
        let mut slot = PcSaveSlot {
            bytes: [0; PC_SAVE_SLOT_SIZE],
        };
        let mut cursor = Cursor::new(slot.bytes.as_mut_slice());
        cursor.write_all(&savemap.to_savemap_bytes()?)?;
        cursor.write_le(&self.field_banks)?;
        cursor.write_all(&self.config.to_config_bytes()?)?;
        ensure!(
            cursor.position() == PC_SAVE_SLOT_SIZE as u64,
            "PC save slot layout mismatch"
        );
        let checksum = u32::from(slot.payload_checksum());
        slot.bytes[..4].copy_from_slice(&checksum.to_le_bytes());
        Ok(slot)
    }

    /// Writes a container with the selected slot replaced by current memory.
    ///
    /// Refreshes preview and checksum, marks the slot occupied, and preserves
    /// the source header and every other slot, including unused data. The source
    /// container and live memory stay unchanged. Callers commit output only after
    /// success; an I/O failure may leave the writer partially filled. Callers must
    /// supply current saved placement, location text, and derived HP/MP maxima.
    pub fn write_pc_save<W: Write>(
        &self,
        writer: &mut W,
        source: &PcSave,
        index: &PcSaveSlotIndex,
    ) -> Result<()> {
        let mut savemap = self.savemap.clone();
        savemap.preview = self.build_save_preview();
        let mut save = source.clone();
        save.slots[index.0] = self.encode_pc_save_slot(&savemap)?;
        save.occupied_slots.insert(index.0);
        let mut encoded = Cursor::new(Vec::new());
        encoded
            .write_le(&save)
            .context("encode PC save container")?;
        writer
            .write_all(encoded.get_ref())
            .context("write PC save container")
    }

    /// Builds preview values from menu party records and persistent clocks.
    fn build_save_preview(&self) -> SavePreview {
        let party = self.party_members();
        let mut preview = SavePreview {
            lead_portrait: party[0],
            second_portrait: party[1],
            third_portrait: party[2],
            gil: self.savemap.gil,
            total_seconds_played: self.savemap.total_seconds_played,
            location_text: self.savemap.preview.location_text,
            ..SavePreview::default()
        };
        if let Some(record) = party.iter().find_map(|id| self.character_record(id)) {
            preview.lead_level = record.level;
            preview.lead_name.fill(0xFF);
            preview.lead_name[..record.name.len()].copy_from_slice(&record.name);
            preview.lead_current_hp = record.hp_current;
            preview.lead_max_hp = record.hp_max;
            preview.lead_current_mp = record.mp_current;
            preview.lead_max_mp = record.mp_max;
        }
        preview
    }
}
