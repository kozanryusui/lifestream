//! Runtime materia level-effect projections live here.

use lifestream_formats::kernel::kernel1::types::ReductionType;
use lifestream_formats::kernel::kernel1::{CharacterEffect, MateriaEffect, Support};
use lifestream_formats::{MateriaAbility, StatChange};

/// Stores a character effect granted at a materia level.
#[derive(Debug, Clone)]
pub enum CharacterMateriaEffect {
    /// Changes the Chocobo encounter rate by the contained ratio.
    ChocoboLure(f64),
    /// Counters physical attacks at the contained activation ratio.
    CounterAttack(f64),
    /// Covers allies at the contained activation ratio.
    Cover(f64),
    /// Multiplies earned experience by the contained ratio.
    ExpPlus(f64),
    /// Multiplies earned gil by the contained ratio.
    GilPlus(f64),
    /// Reduces encounter frequency by the contained ratio.
    EnemyAway(f64),
    /// Increases encounter frequency by the contained ratio.
    EnemyLure(f64),
    /// Exchanges maximum HP and MP.
    HpMpSwap,
    /// Enables long-range physical attacks.
    LongRange,
    /// Applies All behavior for the contained use count.
    MegaAll(u8),
    /// Grants the command-materia ability set.
    MasterCommand,
    /// Grants the magic-materia ability set.
    MasterMagic,
    /// Grants the summon-materia ability set.
    MasterSummon,
    /// Increases preemptive battle chance by the contained ratio.
    PreemptiveAttack(f64),
    /// Removes the underwater battle timer.
    Underwater,
}

/// Stores a linked support effect granted at a materia level.
#[derive(Debug, Clone)]
pub enum MateriaSupportEffect {
    /// Adds an attack after the linked action.
    AddedCut,
    /// Applies the linked status or grants its immunity.
    AddedEffect,
    /// Enables multi-target casting for the contained use count.
    All(u8),
    /// Counters with a linked command at the contained activation ratio.
    CommandCounter(f64),
    /// Applies the linked element through the parser's reduction category.
    Elemental(ReductionType),
    /// Executes the linked action on death for the contained use count.
    FinalAttack(u8),
    /// Restores HP from linked damage.
    HpAbsorb,
    /// Counters with linked magic at the contained activation ratio.
    MagicCounter(f64),
    /// Restores MP from linked damage.
    MpAbsorb,
    /// Increases linked MP cost and damage by the contained ratio.
    MpTurbo(f64),
    /// Casts the linked action four times for the contained use count.
    QuadraMagic(u8),
    /// Executes the linked action before battle for the contained ratio.
    SneakAttack(f64),
    /// Adds Steal to the linked action.
    StealAsWell,
    /// Contributes no linked effect.
    None,
}

/// Stores an effect available at a materia level.
#[derive(Debug, Clone)]
pub enum MateriaLevelEffect {
    /// Changes a character statistic.
    Stat(StatChange),
    /// Grants a character-level effect.
    Character(CharacterMateriaEffect),
    /// Grants a Magic, Summon, or Command ability.
    Ability(MateriaAbility),
    /// Modifies a linked materia.
    Support(MateriaSupportEffect),
    /// Grants no effect at this level.
    None,
}

/// Converts a level effect into its runtime representation.
pub(super) fn project_effect(effect: &MateriaEffect) -> MateriaLevelEffect {
    match effect {
        MateriaEffect::StatChange(change) => MateriaLevelEffect::Stat(change.clone()),
        MateriaEffect::EnableCharacterEffect(effect) => {
            MateriaLevelEffect::Character(character_effect(effect))
        }
        MateriaEffect::Ability(ability) => MateriaLevelEffect::Ability(ability.clone()),
        MateriaEffect::Support(effect) => MateriaLevelEffect::Support(support_effect(effect)),
        MateriaEffect::None => MateriaLevelEffect::None,
    }
}

/// Converts a character effect into its runtime representation.
fn character_effect(effect: &CharacterEffect) -> CharacterMateriaEffect {
    match effect {
        CharacterEffect::ChocoboLure(value) => CharacterMateriaEffect::ChocoboLure(*value),
        CharacterEffect::CounterAttack(value) => CharacterMateriaEffect::CounterAttack(*value),
        CharacterEffect::Cover(value) => CharacterMateriaEffect::Cover(*value),
        CharacterEffect::ExpPlus(value) => CharacterMateriaEffect::ExpPlus(*value),
        CharacterEffect::GilPlus(value) => CharacterMateriaEffect::GilPlus(*value),
        CharacterEffect::EnemyAway(value) => CharacterMateriaEffect::EnemyAway(*value),
        CharacterEffect::EnemyLure(value) => CharacterMateriaEffect::EnemyLure(*value),
        CharacterEffect::HPMPSwap => CharacterMateriaEffect::HpMpSwap,
        CharacterEffect::LongRange => CharacterMateriaEffect::LongRange,
        CharacterEffect::MegaAll(uses) => CharacterMateriaEffect::MegaAll(*uses),
        CharacterEffect::MasterCommand => CharacterMateriaEffect::MasterCommand,
        CharacterEffect::MasterMagic => CharacterMateriaEffect::MasterMagic,
        CharacterEffect::MasterSummon => CharacterMateriaEffect::MasterSummon,
        CharacterEffect::PreemptiveAttack(value) => {
            CharacterMateriaEffect::PreemptiveAttack(*value)
        }
        CharacterEffect::Underwater => CharacterMateriaEffect::Underwater,
    }
}

/// Converts a support effect into its runtime representation.
fn support_effect(effect: &Support) -> MateriaSupportEffect {
    match effect {
        Support::AddedCut => MateriaSupportEffect::AddedCut,
        Support::AddedEffect => MateriaSupportEffect::AddedEffect,
        Support::All(uses) => MateriaSupportEffect::All(*uses),
        Support::CommandCounter(value) => MateriaSupportEffect::CommandCounter(*value),
        Support::Elemental(reduction) => MateriaSupportEffect::Elemental(*reduction),
        Support::FinalAttack(uses) => MateriaSupportEffect::FinalAttack(*uses),
        Support::HPAbsorb => MateriaSupportEffect::HpAbsorb,
        Support::MagicCounter(value) => MateriaSupportEffect::MagicCounter(*value),
        Support::MPAbsorb => MateriaSupportEffect::MpAbsorb,
        Support::MPTurbo(value) => MateriaSupportEffect::MpTurbo(*value),
        Support::QuadraMagic(uses) => MateriaSupportEffect::QuadraMagic(*uses),
        Support::SneakAttack(value) => MateriaSupportEffect::SneakAttack(*value),
        Support::StealAsWell => MateriaSupportEffect::StealAsWell,
        Support::None => MateriaSupportEffect::None,
    }
}
