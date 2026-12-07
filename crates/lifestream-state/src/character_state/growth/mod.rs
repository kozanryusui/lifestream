//! Calculates EXP awards and base-stat growth from character snapshots.
//!
//! Callers own saved records and the gameplay random stream. Calculation returns
//! a replacement record and EXP intervals for result presentation. Persistent
//! transactions own writeback and derived-vital rebuilding.

mod materia;

pub use materia::award as award_materia;
pub use materia::MateriaGrowthNotice;

use crate::catalog::{CharacterGrowthDefinition, GrowthCatalog, GrowthCurve};
use lifestream_formats::kernel::kernel1::init::CharacterRecord;

use anyhow::{ensure, Context, Result};
use rand::{Rng, RngExt};

/// Supplies a level's EXP range for result presentation.
#[derive(Clone, Copy, Debug)]
pub struct ExperienceInterval {
    /// Character level authoritative while displayed EXP is within this interval.
    pub level: u8,
    /// Cumulative EXP points at the start of the level.
    pub start: u32,
    /// Cumulative EXP points required to advance from this level.
    pub end: u32,
}

/// Supplies the grown record and intervals after an EXP calculation.
#[derive(Debug)]
pub struct ExperienceGrowth {
    /// Replacement snapshot retaining unrelated persistent character fields.
    pub record: CharacterRecord,
    /// Level ranges crossed or entered by the award, in ascending level order.
    pub intervals: Vec<ExperienceInterval>,
}

/// Calculates an EXP award using eight gameplay random bytes per level increase.
///
/// EXP caps at 999999999, attributes at 100, base HP at 9999 and base MP at 999.
/// Zero base values become 1 before growth. Current and maximum HP/MP remain
/// unchanged for the transaction owner to resolve.
///
/// `definition` is the character's [`GrowthCatalog::definition`]. Without one,
/// as for the flashback guests Young Cloud and Sephiroth, the record receives
/// the capped EXP without level growth and draws no random bytes. The original
/// indexes the nine growth records with the guest identity and reads curve
/// data from past the table's end.
pub fn award(
    catalog: &GrowthCatalog,
    definition: Option<&CharacterGrowthDefinition>,
    source: &CharacterRecord,
    experience: u64,
    random: &mut impl Rng,
) -> Result<ExperienceGrowth> {
    ensure!(
        (1..=99).contains(&source.level),
        "character growth level is outside 1..=99"
    );
    let mut record = source.clone();
    let Some(definition) = definition else {
        record.exp_current = u32::try_from(
            (u64::from(source.exp_current) + experience.min(999999999)).min(999999999),
        )?;
        return Ok(ExperienceGrowth {
            record,
            intervals: Vec::new(),
        });
    };
    let mut attributes = [
        record.strength,
        record.vitality,
        record.magic,
        record.spirit,
        record.dexterity,
        record.luck,
    ]
    .map(|value| value.max(1));
    record.hp_base = record.hp_base.max(1);
    record.mp_base = record.mp_base.max(1);
    record.exp_current =
        u32::try_from((u64::from(source.exp_current) + experience.min(999999999)).min(999999999))?;
    let mut previous = threshold(&definition.experience, record.level - 1)?;
    let mut intervals = Vec::new();
    while record.level < 99 {
        let next = threshold(&definition.experience, record.level)?;
        ensure!(
            next >= previous,
            "character EXP thresholds decrease across levels"
        );
        intervals.push(ExperienceInterval {
            level: record.level,
            start: previous,
            end: next,
        });
        if record.exp_current < next {
            record.exp_to_next = next - record.exp_current;
            record.level_progress_bar = if next == previous {
                0
            } else {
                // The saved EXP gauge spans 0x3d units over its retained threshold pair.
                let progress = u64::from(record.exp_current.saturating_sub(previous)) * 61
                    / u64::from(next - previous);
                u8::try_from(progress.min(61))?
            };
            break;
        }
        let section = section(record.level);
        for (attribute, curve) in attributes.iter_mut().zip(&definition.attributes) {
            let segment = curve
                .segments
                .get(section)
                .context("attribute growth section is absent")?;
            let target = i64::from(segment.coefficient) * (i64::from(record.level) + 1) / 100
                + i64::from(segment.intercept);
            let bucket = bucket(target - i64::from(*attribute), random)?;
            let bonus = catalog
                .attribute_bonuses
                .get(bucket)
                .context("attribute bonus bucket is absent")?;
            *attribute = u8::try_from((u16::from(*attribute) + u16::from(*bonus)).min(100))?;
        }
        for (value, curve, bonuses, maximum, divisor, intercept_scale) in [
            (
                &mut record.hp_base,
                &definition.hp,
                &catalog.hp_bonuses,
                9999_i64,
                1_i64,
                40_i64,
            ),
            (
                &mut record.mp_base,
                &definition.mp,
                &catalog.mp_bonuses,
                999_i64,
                10_i64,
                2_i64,
            ),
        ] {
            let segment = curve
                .segments
                .get(section)
                .context("resource growth section is absent")?;
            let target = i64::from(segment.coefficient) * i64::from(record.level) / divisor
                + i64::from(segment.intercept) * intercept_scale;
            // Both targets use the pre-growth section when the next level crosses its boundary.
            let following = i64::from(segment.coefficient) * (i64::from(record.level) + 1)
                / divisor
                + i64::from(segment.intercept) * intercept_scale;
            let bucket = bucket(target * 100 / i64::from(*value) - 100, random)?;
            let bonus = bonuses
                .get(bucket)
                .context("resource bonus bucket is absent")?;
            let grown = i64::from(*value) + (following - target) * i64::from(*bonus) / 100;
            *value = u16::try_from(grown.min(maximum))?;
        }
        record.level += 1;
        previous = next;
    }
    if record.level == 99 {
        record.exp_to_next = 0;
        record.level_progress_bar = 61;
    }
    [
        record.strength,
        record.vitality,
        record.magic,
        record.spirit,
        record.dexterity,
        record.luck,
    ] = attributes;
    Ok(ExperienceGrowth { record, intervals })
}

/// Returns the cumulative EXP that completes `level` with a growth definition, in points.
pub fn experience_threshold(definition: &CharacterGrowthDefinition, level: u8) -> Result<u32> {
    threshold(&definition.experience, level)
}

/// Selects the curve range for a pre-growth level in 0..=99.
fn section(level: u8) -> usize {
    if level < 61 {
        usize::from(level.saturating_sub(1) / 10)
    } else {
        usize::from((level - 61) / 20 + 6)
    }
}

/// Sums cumulative EXP using the requested level's coefficient throughout the sum.
fn threshold(curve: &GrowthCurve, level: u8) -> Result<u32> {
    let segment = curve
        .segments
        .get(section(level))
        .context("EXP growth section is absent")?;
    let total: u32 = (1..=u32::from(level))
        .map(|step| u32::from(segment.coefficient) * step * step / 10)
        .sum();
    Ok(total)
}

/// Samples a bonus bucket by adding the low three random bits to the target deficit.
fn bucket(delta: i64, random: &mut impl Rng) -> Result<usize> {
    let random_bits = i64::from(random.random::<u8>() & 7);
    let index = (delta + 1 + random_bits).clamp(0, 11);
    Ok(usize::try_from(index)?)
}
