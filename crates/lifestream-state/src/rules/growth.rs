//! Applies character EXP and materia AP through snapshot-checked party transactions.
//!
//! Battle result preparation supplies ordered awards and the gameplay random
//! stream. Calculation resolves every replacement before memory accepts the
//! batch. Result presentation retains the returned changes after writeback.
//! Name entry raises a joining character to the party's level through the same
//! growth equations, or applies the values that a New Game+ start carried for it.

use crate::catalog::JoinLevelRule;
use crate::character_state::{
    character_derived_vitals,
    growth::{self, ExperienceInterval, MateriaGrowthNotice},
};
use crate::{
    catalog::{GrowthCatalog, ItemCatalog},
    FF7Memory,
};

use crate::CharacterProgressUpdate;
use lifestream_formats::{kernel::kernel1::init::CharacterRecord, CharacterId};

use anyhow::{ensure, Context, Result};
use rand::Rng;

/// Supplies progression for a persistent character after battle eligibility.
pub struct GrowthAward {
    /// Persistent character identity selected by battle result eligibility.
    pub character: CharacterId,
    /// Battle participation selects EXP/AP or reserve EXP and resource adjustment.
    pub kind: GrowthAwardKind,
}

/// Selects the progression permitted by the character's battle participation.
pub enum GrowthAwardKind {
    /// Awards an eligible party actor EXP and equipment-scaled AP.
    Party {
        /// EXP points before the persistent cap.
        experience: u64,
        /// AP points narrowed to sixteen bits before equipment growth.
        ap: u32,
    },
    /// Awards a reserve character EXP and base HP/MP increases while living.
    Reserve {
        /// Half of the battle EXP total in points before the persistent cap.
        experience: u64,
    },
}

/// Retains applied progression for result counters and learned-rank notifications.
#[derive(Debug)]
pub struct GrowthChange {
    /// Persistent owner of the committed growth.
    pub character: CharacterId,
    /// Source snapshot supplying displayed EXP and level before progression.
    pub previous: CharacterRecord,
    /// Committed snapshot supplying final EXP, base values and derived maxima.
    pub grown: CharacterRecord,
    /// EXP intervals traversed by the award, in ascending level order.
    pub intervals: Vec<ExperienceInterval>,
    /// Equipped materia rank increases committed with the character replacement.
    pub materia: Vec<MateriaGrowthNotice>,
}

/// Calculates ordered awards and commits them together after derived-vital resolution.
///
/// Rejected batches leave persistent memory unchanged. The caller owns random
/// rollback if calculation or snapshot checking fails after drawing growth bytes.
pub fn apply(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    growth: &GrowthCatalog,
    awards: Vec<GrowthAward>,
    random: &mut impl Rng,
) -> Result<Vec<GrowthChange>> {
    let mut changes = Vec::with_capacity(awards.len());
    let mut updates = Vec::with_capacity(awards.len());
    let mut births = Vec::new();
    for award in awards {
        let previous = memory
            .character_snapshot(&award.character)
            .context("growth recipient has no saved character record")?;
        let mut source = previous.clone();
        let mut materia = Vec::new();
        let (experience, reserve) = match award.kind {
            GrowthAwardKind::Party { experience, ap } => {
                let calculated = growth::award_materia(catalog, &mut source, ap)?;
                materia = calculated.notices;
                births.extend(calculated.births);
                (experience, false)
            }
            GrowthAwardKind::Reserve { experience } => (experience, true),
        };
        let definition = growth.definition(memory, &award.character);
        let calculated = growth::award(growth, definition, &source, experience, random)?;
        let mut grown = calculated.record;
        if reserve && previous.hp_current != 0 {
            grown.hp_current = grown
                .hp_current
                .saturating_add(grown.hp_base.saturating_sub(previous.hp_base));
            grown.mp_current = grown
                .mp_current
                .saturating_add(grown.mp_base.saturating_sub(previous.mp_base));
        }
        let vitals = character_derived_vitals(catalog, &grown);
        grown.hp_max = vitals.maximum_hp;
        grown.mp_max = vitals.maximum_mp;
        grown.hp_current = grown.hp_current.min(grown.hp_max);
        grown.mp_current = grown.mp_current.min(grown.mp_max);
        updates.push(CharacterProgressUpdate {
            character: award.character,
            expected: previous.clone(),
            record: grown.clone(),
        });
        changes.push(GrowthChange {
            character: award.character,
            previous,
            grown,
            intervals: calculated.intervals,
            materia,
        });
    }
    ensure!(
        memory.apply_character_progress(updates, births),
        "character progression transaction rejected its snapshots, bounds or materia stock"
    );
    Ok(changes)
}

/// Raises a character to its join level after name entry.
///
/// The character's [`JoinLevelRule`] selects the target level:
/// [`JoinLevelRule::PartyAverage`] averages the levels of the other available
/// characters, or uses the character's own level when none is available, and
/// adds the rule offset; [`JoinLevelRule::GlobalLevel`] restarts growth from
/// level 1 and uses [`FF7Memory::global_join_level`](crate::FF7Memory::global_join_level).
/// The target level is at least 1. The record gains the EXP that completes the
/// level before the target and grows through the normal level-up equations,
/// drawing growth bytes from `random`.
///
/// A [`CarriedCharacter`](crate::CarriedCharacter) entry of a New Game+
/// start replaces the join level when it carries levels, and its other carried
/// values replace the joined values. The entry is removed after the record is
/// committed. Current HP and MP become the new base values, limited by the
/// derived maxima. Rejected snapshots leave memory unchanged.
pub fn join(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    growth: &GrowthCatalog,
    character: &CharacterId,
    random: &mut impl Rng,
) -> Result<()> {
    let previous = memory
        .character_snapshot(character)
        .context("joining character has no saved character record")?;
    let carried = memory.carried_character(character).cloned();
    let grown = match &carried {
        Some(carried) if carried.levels => previous.clone(),
        _ => join_level_record(memory, growth, character, &previous, random)?,
    };
    commit_joined(memory, catalog, character, previous, grown)
}

/// Raises a character by `levels` levels, at most to level 99.
///
/// The record gains the EXP that completes the level before the target and
/// grows through the normal level-up equations, drawing growth bytes from
/// `random`. Current HP and MP become the new base values, limited by the
/// derived maxima. Rejected snapshots leave memory unchanged.
pub fn raise_levels(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    growth: &GrowthCatalog,
    character: &CharacterId,
    levels: u8,
    random: &mut impl Rng,
) -> Result<()> {
    let previous = memory
        .character_snapshot(character)
        .context("raised character has no saved character record")?;
    let target = previous.level.saturating_add(levels).clamp(1, 99);
    let definition = growth
        .definition(memory, character)
        .context("raised character has no growth definition")?;
    let threshold = growth::experience_threshold(definition, target - 1)?;
    let experience = threshold.saturating_sub(previous.exp_current);
    let grown = growth::award(
        growth,
        Some(definition),
        &previous,
        u64::from(experience),
        random,
    )?
    .record;
    commit_joined(memory, catalog, character, previous, grown)
}

/// Applies the New Game+ values that wait for a character that never joins.
///
/// The host calls it for Cloud when a New Game+ starts. Without a waiting
/// entry the record stays unchanged.
pub fn apply_carried(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    character: &CharacterId,
) -> Result<()> {
    if memory.carried_character(character).is_none() {
        return Ok(());
    }
    let previous = memory
        .character_snapshot(character)
        .context("carried character has no saved character record")?;
    commit_joined(memory, catalog, character, previous.clone(), previous)
}

/// Grows a joining character's record to the level its join rule selects.
fn join_level_record(
    memory: &FF7Memory,
    growth: &GrowthCatalog,
    character: &CharacterId,
    previous: &CharacterRecord,
    random: &mut impl Rng,
) -> Result<CharacterRecord> {
    let definition = growth
        .definition(memory, &previous.character_id)
        .context("joining character has no growth definition")?;
    let rule = definition.join_level;
    let mut source = previous.clone();
    let target = match rule {
        JoinLevelRule::PartyAverage { offset } => {
            let peers: Vec<u8> = memory
                .available_characters()
                .filter(|peer| peer != character)
                .filter_map(|peer| memory.character_record(&peer).map(|record| record.level))
                .collect();
            let average = if peers.is_empty() {
                i32::from(previous.level)
            } else {
                peers.iter().map(|level| i32::from(*level)).sum::<i32>() / peers.len() as i32
            };
            average + i32::from(offset)
        }
        JoinLevelRule::GlobalLevel => {
            source.level = 1;
            source.exp_current = 0;
            source.strength = 0;
            source.vitality = 0;
            source.magic = 0;
            source.spirit = 0;
            source.dexterity = 0;
            source.luck = 0;
            source.hp_base = 0;
            source.mp_base = 0;
            i32::from(memory.global_join_level())
        }
    };
    let target = u8::try_from(target.clamp(1, 99))?;
    let experience = growth::experience_threshold(definition, target - 1)?;
    Ok(growth::award(
        growth,
        Some(definition),
        &source,
        u64::from(experience),
        random,
    )?
    .record)
}

/// Applies waiting New Game+ values, refreshes HP and MP, and commits the record.
fn commit_joined(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    character: &CharacterId,
    previous: CharacterRecord,
    mut grown: CharacterRecord,
) -> Result<()> {
    if let Some(carried) = memory.carried_character(character) {
        carried.apply(&mut grown);
    }
    let vitals = character_derived_vitals(catalog, &grown);
    grown.hp_max = vitals.maximum_hp;
    grown.mp_max = vitals.maximum_mp;
    grown.hp_current = grown.hp_base.min(grown.hp_max);
    grown.mp_current = grown.mp_base.min(grown.mp_max);
    ensure!(
        memory.apply_character_progress(
            vec![CharacterProgressUpdate {
                character: *character,
                expected: previous,
                record: grown,
            }],
            Vec::new(),
        ),
        "join level transaction rejected its snapshot or bounds"
    );
    memory.remove_carried_character(character);
    Ok(())
}
