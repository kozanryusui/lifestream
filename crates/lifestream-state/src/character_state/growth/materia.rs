//! Calculates equipped materia AP and mastery from character snapshots.
//!
//! The caller owns the replacement record. Equipment definitions select AP
//! multipliers, materia definitions select ranks, and calculation emits notices
//! and zero-AP birth identities for the persistent transaction.

use crate::catalog::ItemCatalog;

use crate::{EquipmentId, EquipmentMateriaRow, MateriaInstance, MateriaSocketIndex};
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, kernel::kernel1::types::GrowthRate, MateriaId,
};

use anyhow::{Context, Result};

/// Supplies a materia rank increase for result notification.
#[derive(Debug)]
pub struct MateriaGrowthNotice {
    /// Equipment row owning the affected instance throughout this award.
    pub row: EquipmentMateriaRow,
    /// Zero-based socket within the equipment row, from zero through seven.
    pub socket: MateriaSocketIndex,
    /// Catalog identity of the progressed materia.
    pub id: MateriaId,
    /// Learned rank after growth, starting at one.
    pub level: usize,
    /// Mastery changes the equipped instance to its sentinel and emits a birth identity.
    pub mastered: bool,
}

/// Supplies notices and born materia after equipped AP calculation.
pub struct MateriaGrowth {
    /// Rank increases in weapon-then-armor socket order.
    pub notices: Vec<MateriaGrowthNotice>,
    /// Catalog identities whose zero-AP copies must commit with the replacement record.
    pub births: Vec<MateriaId>,
}

/// Applies AP to an owned replacement using equipment growth and materia rank thresholds.
///
/// The award narrows to sixteen bits before multiplication. Enemy Skill and
/// mastered instances retain their progress. AP caps at `0xfffffe` for modded
/// thresholds that exceed the packed unmastered domain.
pub fn award(
    catalog: &ItemCatalog,
    record: &mut CharacterRecord,
    points: u32,
) -> Result<MateriaGrowth> {
    let weapon = catalog
        .equipment(&EquipmentId::weapon(&record.weapon))
        .context("materia growth weapon definition is absent")?
        .growth;
    let armor = catalog
        .equipment(&EquipmentId::armor(&record.armor))
        .context("materia growth armor definition is absent")?
        .growth;
    let points = u32::from(u16::try_from(points & 0xffff)?);
    let mut result = MateriaGrowth {
        notices: Vec::new(),
        births: Vec::new(),
    };
    for (row, instances, growth) in [
        (
            EquipmentMateriaRow::Weapon,
            &mut record.materia_weapon,
            weapon,
        ),
        (EquipmentMateriaRow::Armor, &mut record.materia_armor, armor),
    ] {
        let multiplier = match growth {
            GrowthRate::None => 0_u32,
            GrowthRate::Normal => 1,
            GrowthRate::Double => 2,
            GrowthRate::Triple => 3,
            GrowthRate::Quadruple => 4,
        };
        if multiplier == 0 {
            continue;
        }
        for (index, slot) in instances.iter_mut().enumerate() {
            let Some(MateriaInstance::Unmastered { id, ap }) = slot.as_ref() else {
                continue;
            };
            if id.raw() == 0x2c {
                continue;
            }
            let definition = catalog
                .materia(id)
                .context("equipped materia growth definition is absent")?;
            let previous = definition
                .learned_level(slot.as_ref().context("materia growth source disappeared")?);
            let mut progressed = MateriaInstance::Unmastered {
                id: id.clone(),
                ap: ap.saturating_add(points * multiplier).min(0xfffffe),
            };
            let level = definition.learned_level(&progressed);
            if level > previous {
                let mastered = level == definition.maximum_level();
                result.notices.push(MateriaGrowthNotice {
                    row,
                    socket: MateriaSocketIndex::new(index)
                        .context("materia growth socket is out of range")?,
                    id: id.clone(),
                    level,
                    mastered,
                });
                if mastered {
                    result.births.push(id.clone());
                    progressed = MateriaInstance::Mastered { id: id.clone() };
                }
            }
            *slot = Some(progressed);
        }
    }
    Ok(result)
}
