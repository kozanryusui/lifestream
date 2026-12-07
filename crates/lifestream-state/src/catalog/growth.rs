//! Projects kernel growth definitions into runtime character equations.
//!
//! Boot loading builds this immutable catalog. Character growth reads
//! selected curves and bonus buckets; saved records and random draws remain with
//! the caller.
//!
//! # Playable Sephiroth
//!
//! The kernel has growth data for identities 0 through 8 only. A randomizer
//! game can make Sephiroth a playable character; he then grows with Cloud's
//! curves, made stronger by [`SEPHIROTH_GROWTH_NUMERATOR`] /
//! [`SEPHIROTH_GROWTH_DENOMINATOR`] for the attributes, HP and MP. His EXP
//! curve is Cloud's. He joins from [`GrowthCatalog::sephiroth_record`].

use super::JoinLevelRule;
use crate::character::record_index;
use crate::FF7Memory;
use anyhow::{anyhow, Context, Result};
use lifestream_formats::{kernel::kernel1::init::CharacterRecord, CharacterId, Kernel1};

/// Numerator of the scale of Sephiroth's attribute, HP and MP growth over Cloud's.
pub const SEPHIROTH_GROWTH_NUMERATOR: i32 = 9;
/// Denominator of the scale of Sephiroth's attribute, HP and MP growth over Cloud's.
pub const SEPHIROTH_GROWTH_DENOMINATOR: i32 = 8;

/// Supplies integer coefficients for a pre-growth level range.
#[derive(Clone, Copy)]
pub struct GrowthSegment {
    /// Kernel coefficient, scaled by the statistic's growth equation.
    pub coefficient: u8,
    /// Kernel intercept, signed and scaled by the statistic's growth equation.
    pub intercept: i8,
}

/// Supplies eight level ranges for a character statistic.
#[derive(Clone)]
pub struct GrowthCurve {
    /// Kernel segments for ten-level ranges below 61, then levels 61 through 80 and 81 through 99.
    pub segments: [GrowthSegment; 8],
}

impl GrowthCurve {
    /// Returns the curve with every coefficient and intercept scaled by
    /// [`SEPHIROTH_GROWTH_NUMERATOR`] / [`SEPHIROTH_GROWTH_DENOMINATOR`].
    ///
    /// Both terms scale, so the target value of each level scales. Results
    /// stay within the stored `u8` and `i8` ranges.
    fn stronger(&self) -> Self {
        Self {
            segments: self.segments.map(|segment| GrowthSegment {
                coefficient: u8::try_from(
                    i32::from(segment.coefficient) * SEPHIROTH_GROWTH_NUMERATOR
                        / SEPHIROTH_GROWTH_DENOMINATOR,
                )
                .unwrap_or(u8::MAX),
                intercept: (i32::from(segment.intercept) * SEPHIROTH_GROWTH_NUMERATOR
                    / SEPHIROTH_GROWTH_DENOMINATOR)
                    .clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8,
            }),
        }
    }
}

/// Supplies the growth equations selected by a playable character definition.
#[derive(Clone)]
pub struct CharacterGrowthDefinition {
    /// Kernel curves in Strength, Vitality, Magic, Spirit, Dexterity and Luck order.
    pub attributes: [GrowthCurve; 6],
    /// Kernel curve for base HP growth in hit points.
    pub hp: GrowthCurve,
    /// Kernel curve for base MP growth in magic points.
    pub mp: GrowthCurve,
    /// Kernel curve whose coefficient supplies cumulative EXP thresholds.
    pub experience: GrowthCurve,
    /// Level rule applied when the character joins after name entry.
    pub join_level: JoinLevelRule,
}

/// Retains character growth definitions throughout gameplay after kernel loading.
pub struct GrowthCatalog {
    /// Kernel definitions indexed by saved character identity, covering identities 0 through 8.
    pub characters: Vec<CharacterGrowthDefinition>,
    /// Kernel attribute increments in points, indexed by the sampled bucket 0 through 11.
    pub attribute_bonuses: [u8; 12],
    /// Kernel HP growth percentages indexed by the sampled bucket 0 through 11.
    pub hp_bonuses: [u8; 12],
    /// Kernel MP growth percentages indexed by the sampled bucket 0 through 11.
    pub mp_bonuses: [u8; 12],
    /// Growth of the playable Sephiroth: Cloud's curves with stronger
    /// attributes, HP and MP, and the party average level on joining.
    pub sephiroth: CharacterGrowthDefinition,
    /// Record that the playable Sephiroth joins from, at Cloud's start level.
    ///
    /// Name, identity and the Masamune come from his flashback record. Level,
    /// EXP and Cloud's armor come from Cloud's start record; the base
    /// attributes, HP and MP are Cloud's start values scaled like the growth.
    /// He has no accessory and no materia.
    pub sephiroth_record: CharacterRecord,
}

impl GrowthCatalog {
    /// Projects selected curves and rejects character references outside the kernel curve table.
    pub fn new(kernel: &Kernel1) -> Result<Self> {
        let curves: Vec<_> = kernel
            .stat_curves
            .iter()
            .map(|curve| GrowthCurve {
                segments: curve
                    .curve_sections
                    .each_ref()
                    .map(|segment| GrowthSegment {
                        coefficient: segment.coefficient,
                        intercept: segment.intercept,
                    }),
            })
            .collect();
        let mut characters = Vec::with_capacity(kernel.character_data.len());
        for definition in &kernel.character_data {
            let mut selected = Vec::with_capacity(9);
            for id in [
                definition.str_curve_id,
                definition.vit_curve_id,
                definition.mag_curve_id,
                definition.spi_curve_id,
                definition.dex_curve_id,
                definition.lck_curve_id,
                definition.hp_curve_id,
                definition.mp_curve_id,
                definition.exp_curve_id,
            ] {
                selected.push(
                    curves
                        .get(usize::from(id))
                        .context("character growth curve identity is out of range")?
                        .clone(),
                );
            }
            let mut selected = selected.into_iter();
            let attributes = selected
                .by_ref()
                .take(6)
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| anyhow!("character growth attributes are absent"))?;
            characters.push(CharacterGrowthDefinition {
                attributes,
                hp: selected
                    .next()
                    .context("character HP growth curve is absent")?,
                mp: selected
                    .next()
                    .context("character MP growth curve is absent")?,
                experience: selected
                    .next()
                    .context("character EXP growth curve is absent")?,
                join_level: definition.join_level_rule,
            });
        }
        let cloud = characters
            .get(usize::from(CharacterId::Cloud.to_raw()))
            .context("Cloud has no growth definition")?;
        let sephiroth = CharacterGrowthDefinition {
            attributes: cloud.attributes.each_ref().map(GrowthCurve::stronger),
            hp: cloud.hp.stronger(),
            mp: cloud.mp.stronger(),
            experience: cloud.experience.clone(),
            join_level: JoinLevelRule::PartyAverage { offset: 0 },
        };
        Ok(Self {
            sephiroth,
            sephiroth_record: sephiroth_record(kernel)?,
            characters,
            attribute_bonuses: kernel.bonuses_stats,
            hp_bonuses: kernel.bonuses_hp,
            mp_bonuses: kernel.bonuses_mp,
        })
    }

    /// Returns the growth definition of a character.
    ///
    /// Sephiroth uses [`Self::sephiroth`] while `memory` holds his playable
    /// record. Young Cloud and the flashback Sephiroth have no definition;
    /// they gain EXP without level growth.
    pub fn definition(
        &self,
        memory: &FF7Memory,
        character: &CharacterId,
    ) -> Option<&CharacterGrowthDefinition> {
        match character {
            CharacterId::Sephiroth if memory.has_playable_sephiroth() => Some(&self.sephiroth),
            _ => self.characters.get(usize::from(character.to_raw())),
        }
    }
}

/// Builds the record that the playable Sephiroth joins from.
fn sephiroth_record(kernel: &Kernel1) -> Result<CharacterRecord> {
    let records = &kernel.initial_character_records;
    let cloud = records
        .get(usize::from(CharacterId::Cloud.to_raw()))
        .context("kernel has no start record of Cloud")?;
    let mut record = record_index(&CharacterId::Sephiroth)
        .and_then(|index| records.get(index))
        .context("kernel has no flashback record of Sephiroth")?
        .clone();
    let stronger =
        |value: u16| i32::from(value) * SEPHIROTH_GROWTH_NUMERATOR / SEPHIROTH_GROWTH_DENOMINATOR;
    // Base attributes stay within 0..=100 like grown attributes.
    let attribute = |value: u8| u8::try_from(stronger(u16::from(value)).min(100)).unwrap_or(100);
    record.character_id = CharacterId::Sephiroth;
    record.level = cloud.level;
    record.exp_current = cloud.exp_current;
    record.exp_to_next = cloud.exp_to_next;
    record.level_progress_bar = cloud.level_progress_bar;
    record.strength = attribute(cloud.strength);
    record.vitality = attribute(cloud.vitality);
    record.magic = attribute(cloud.magic);
    record.spirit = attribute(cloud.spirit);
    record.dexterity = attribute(cloud.dexterity);
    record.luck = attribute(cloud.luck);
    record.strength_bonus = 0;
    record.vitality_bonus = 0;
    record.magic_bonus = 0;
    record.spirit_bonus = 0;
    record.dexterity_bonus = 0;
    record.luck_bonus = 0;
    record.hp_base = u16::try_from(stronger(cloud.hp_base).min(9999)).unwrap_or(9999);
    record.mp_base = u16::try_from(stronger(cloud.mp_base).min(999)).unwrap_or(999);
    // The join rebuilds the maxima and the current values from the equipment.
    record.hp_max = record.hp_base;
    record.mp_max = record.mp_base;
    record.hp_current = record.hp_base;
    record.mp_current = record.mp_base;
    record.armor = cloud.armor.clone();
    record.accessory = None;
    record.materia_weapon = Default::default();
    record.materia_armor = Default::default();
    record.status_effects = Default::default();
    record.limit_bar_status = 0;
    record.kill_count = 0;
    record.limit_usage_count = [0; 3];
    Ok(record)
}
