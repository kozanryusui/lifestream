//! Commits character progression calculated from persistent snapshots.
//!
//! Hosts own growth equations and derived vitals. Memory checks every expected
//! record and replacement before committing the batch, so a rejected update
//! leaves all character records unchanged.

use crate::{FF7Memory, MateriaInstance};
use lifestream_formats::{kernel::kernel1::init::CharacterRecord, CharacterId, MateriaId};

/// Supplies a character progression replacement guarded by its source snapshot.
pub struct CharacterProgressUpdate {
    /// Persistent identity selecting the memory-owned record.
    pub character: CharacterId,
    /// Source record that must still equal persistent memory when the batch commits.
    pub expected: CharacterRecord,
    /// Host-calculated record with the same saved identity and bounded vitals.
    ///
    /// The host preserves unrelated fields and resolves equipment-derived maxima
    /// before submission. EXP is capped at 999999999 and the progress byte at 61.
    pub record: CharacterRecord,
}

impl FF7Memory {
    /// Commits character progression after checking all snapshots and record bounds.
    ///
    /// Duplicate memory records, stale snapshots, changed saved identities, invalid
    /// levels, EXP or vitals reject the batch without writes. Guest identities that
    /// alias the same persistent record also count as duplicates.
    /// Born materia enters stock at zero AP using its replacement policy. Failure
    /// to find a replacement in full modded stock rejects the entire batch.
    pub fn apply_character_progress(
        &mut self,
        updates: Vec<CharacterProgressUpdate>,
        births: Vec<MateriaId>,
    ) -> bool {
        // Stock replacement and character writeback commit together after every check passed.
        let mut staged = self.clone();
        let mut seen = Vec::with_capacity(updates.len());
        for update in updates {
            let Some(slot) = self.record_slot(&update.character) else {
                return false;
            };
            if seen.contains(&slot)
                || self.character_record(&update.character) != Some(&update.expected)
                || update.record.character_id != update.expected.character_id
                || !(1..=99).contains(&update.record.level)
                || update.record.exp_current > 999999999
                || update.record.level_progress_bar > 61
                || update.record.hp_base == 0
                || update.record.mp_base == 0
                || update.record.hp_max < 10
                || update.record.mp_max < 10
                || update.record.hp_current > update.record.hp_max
                || update.record.mp_current > update.record.mp_max
            {
                return false;
            }
            seen.push(slot);
            let Some(record) = staged.record_at_mut(slot) else {
                return false;
            };
            *record = update.record;
        }
        for id in births {
            if !staged.add_or_replace_materia(MateriaInstance::Unmastered { id, ap: 0 }) {
                return false;
            }
        }
        *self = staged;
        true
    }
}
