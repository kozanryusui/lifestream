//! Native field resume capture updates persistent placement before encoding.

use crate::{autosave::SaveTargetSpawn, FF7Memory, WorldSnapshot};
use anyhow::Result;
use lifestream_formats::common::text::Character;

impl FF7Memory {
    /// Records field resume placement in a candidate for native saving.
    ///
    /// `map_id` is the active maplist identity. Coordinates in [`SaveTargetSpawn`]
    /// are field units and facing uses 256 units per turn. Other module bytes,
    /// script-owned location text, and gameplay records remain unchanged.
    pub fn capture_native_field(&mut self, map_id: u16, spawn: &SaveTargetSpawn) {
        self.savemap.prior_module_context = 0;
        self.savemap.current_module = 1;
        self.savemap.current_location = map_id;
        self.savemap.field_position_x = spawn.x;
        self.savemap.field_position_y = spawn.y;
        self.savemap.field_walkmesh_id = spawn.walkmesh;
        self.savemap.field_direction = spawn.direction;
    }

    /// Records the accepted world placement and module request for native saving.
    pub fn capture_native_world(&mut self, snapshot: &WorldSnapshot) -> Result<()> {
        self.write_world_snapshot(snapshot)?;
        self.savemap.prior_module_context = 0;
        self.savemap.current_module = 3;
        Ok(())
    }

    /// Copies the current world area name into the persistent area field and save preview.
    ///
    /// The native area field accepts 24 encoded bytes; text beyond the last
    /// terminator position is omitted at a character boundary.
    pub fn capture_world_area_name(&mut self, text: &[Character]) {
        let mut name = [0xff; 24];
        let mut offset = 0usize;
        for character in text {
            let mut encoded = Vec::new();
            character.write_raw_bytes(&mut encoded);
            let Some(end) = offset.checked_add(encoded.len()) else {
                break;
            };
            if end >= name.len() {
                break;
            }
            let Some(destination) = name.get_mut(offset..end) else {
                break;
            };
            destination.copy_from_slice(&encoded);
            offset = end;
        }
        if let Some(bank) = self.field_banks.get_mut(3) {
            bank[0x68..0x80].copy_from_slice(&name);
        }
        self.savemap.preview.location_text.fill(0xff);
        self.savemap.preview.location_text[..name.len()].copy_from_slice(&name);
    }
}
