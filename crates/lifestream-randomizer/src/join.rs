//! Applies the party options when a character joins and when materia comes from a check.
//!
//! | Option | Effect when a character joins |
//! | --- | --- |
//! | `limits` | Items and Progressive: the character forgets its limits; Random start: it knows a random selection of its limits instead |
//! | `random_equipment` | A random weapon and armor that it can equip, and a random accessory or none, from the share that `random_equipment_strength` opens |
//! | `starting_materia` | Up to this many random materia in the slots of its weapon and armor, without master materia |
//! | `materia_ap` | Starting materia and materia from checks receive random AP |
//! | `enemy_skill_mode` | Enemy Skill materia start empty, with randomly selected skills or with all skills received as items |
//!
//! The start roster joins on the first frame of the session, when the
//! catalogs exist; later characters join when their item arrives. The limit
//! items teach their limit, or the next limit of their character.

use crate::goal::session_options;
use crate::session::{character_id, PendingItem, RandomizerSession};
use crate::{RandomizerDefinition, SAVE_SECTION};

use anyhow::{ensure, Context, Result};
use bevy::prelude::{DetectChangesMut, Res, ResMut};
use lifestream_app::game::save::encode_text;
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{GrowthCatalog, ItemCatalog};
use lifestream_battle::checks::LimitLearning;
use lifestream_formats::kernel::kernel1::MateriaSlotType;
use lifestream_formats::{
    decode_packed_materia, CharacterId, Equipped, ItemId, LimitAttackSlot, LimitLevel, MateriaId,
    MateriaInstance,
};
use lifestream_localization::Localization;
use lifestream_randomizer_logic::definition::{Definition, LimitRef};
use lifestream_randomizer_logic::generate::starts_with;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::SaveState;
use lifestream_state::catalog::{CharacterMateriaEffect, MateriaLevelEffect, WIND_MATERIA};
use lifestream_state::rules::{derived, growth};
use lifestream_state::{EquipmentId, FF7Memory, StartingEquipment};
use log::{error, info};
use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};

/// Lists the modes of the `limits` option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LimitMode {
    /// Limits are learned as in the original game.
    Vanilla,
    /// Each limit is an item.
    Items,
    /// Each character has progressive limit items.
    Progressive,
    /// Each character starts with random limits.
    RandomStart,
}

/// Selects the share of the equipment that random starting equipment draws from.
///
/// Weapons rank by Attack and armor by Defense among the pieces the character
/// can equip; ties keep item order. Accessories follow [`ACCESSORY_TIERS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EquipmentStrength {
    /// The weakest third of the weapons and armor, and accessories of tier 0.
    Low,
    /// The weakest two thirds of the weapons and armor, and accessories of tiers 0 and 1.
    Medium,
    /// Every weapon, armor and accessory.
    High,
}

impl EquipmentStrength {
    /// Returns how many of `count` ranked pieces the strength opens, at least one.
    fn share(&self, count: usize) -> usize {
        let opened = match self {
            Self::Low => count.div_ceil(3),
            Self::Medium => (count * 2).div_ceil(3),
            Self::High => count,
        };
        opened.max(1).min(count)
    }

    /// Returns the pieces that the strength opens from `(strength, piece)` pairs, weakest first.
    ///
    /// The stable sort keeps item order among pieces of equal strength.
    fn opened<T>(&self, mut pieces: Vec<(u16, T)>) -> Vec<T> {
        pieces.sort_by_key(|(strength, _)| *strength);
        let share = self.share(pieces.len());
        pieces
            .into_iter()
            .take(share)
            .map(|(_, piece)| piece)
            .collect()
    }

    /// Returns the highest accessory tier that the strength opens.
    fn accessory_tier(&self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
        }
    }
}

/// Lists the tier of each accessory by accessory index, the item id minus `0x120`.
///
/// | Tier | Accessories |
/// | --- | --- |
/// | 0 | Single stat raises, single status or element guards, Fury Ring, Sneak Glove, HypnoCrown |
/// | 1 | Champion Belt, Tough Ring, Circlet, Jem Ring, Peace Ring, Safety Bit, Protect Ring, Cat's Bell, Reflect Ring |
/// | 2 | Sprint Shoes, Ribbon, Tetra Elemental, Curse Ring |
const ACCESSORY_TIERS: [u8; 32] = [
    0, 0, 0, 0, 0, 0, 1, 0, // Power Wrist .. Poison Ring
    1, 1, 0, 0, 0, 0, 1, 0, // Tough Ring .. White Cape
    2, 1, 2, 0, 0, 0, 2, 1, // Sprint Shoes .. Safety Bit
    0, 2, 1, 1, 1, 0, 0, 0, // Fury Ring .. HypnoCrown
];

/// First item id of the accessories.
const FIRST_ACCESSORY_ITEM: u16 = 0x120;

/// Holds the party options that apply when a character joins.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JoinRules {
    /// Limit mode.
    limits: LimitMode,
    /// Whether joining characters get random equipment.
    random_equipment: bool,
    /// Share of the equipment that random equipment draws from.
    equipment_strength: EquipmentStrength,
    /// Highest number of starting materia.
    starting_materia: usize,
    /// Whether the game has the items that the original game does not have,
    /// such as the Wind materia.
    extended_items: bool,
    /// Whether granted materia comes with random AP.
    materia_ap: bool,
    /// Maximum number of randomly drawn Enemy Skills.
    enemy_skills: u32,
    /// Draws a count from zero through the maximum for each materia.
    up_to: bool,
    /// Skills received before the materia.
    unlocked: u32,
    /// Game seed ([`SaveState::game_seed`]); [`join_rng`] derives the draws of
    /// each join from it.
    seed: u64,
}

impl JoinRules {
    /// Reads the rules from the options of a save state.
    pub(crate) fn of(definition: &Definition, state: &SaveState) -> Self {
        let number = |key: &str| match state.option(definition, key) {
            Some(OptionValue::Integer(value)) => value,
            _ => 0,
        };
        let limits = match state.option(definition, "limits") {
            Some(OptionValue::Text(mode)) => match mode.as_str() {
                "items" => LimitMode::Items,
                "progressive" => LimitMode::Progressive,
                "random_start" => LimitMode::RandomStart,
                _ => LimitMode::Vanilla,
            },
            _ => LimitMode::Vanilla,
        };
        let equipment_strength = match state.option(definition, "random_equipment_strength") {
            Some(OptionValue::Text(strength)) => match strength.as_str() {
                "low" => EquipmentStrength::Low,
                "high" => EquipmentStrength::High,
                "random_tier" => {
                    match SmallRng::seed_from_u64(state.game_seed()).random_range(0..3) {
                        0 => EquipmentStrength::Low,
                        1 => EquipmentStrength::Medium,
                        _ => EquipmentStrength::High,
                    }
                }
                _ => EquipmentStrength::Medium,
            },
            _ => EquipmentStrength::Medium,
        };
        Self {
            limits,
            random_equipment: number("random_equipment") == 1,
            equipment_strength,
            starting_materia: usize::try_from(number("starting_materia")).unwrap_or(0),
            extended_items: number("extended_items") == 1,
            materia_ap: number("materia_ap") == 1,
            enemy_skills: match state.option(definition, "enemy_skill_mode") {
                Some(OptionValue::Text(mode)) if mode == "random_skills" => {
                    number("enemy_skills").clamp(0, 24) as u32
                }
                _ => 0,
            },
            up_to: matches!(state.option(definition, "enemy_skill_count"), Some(OptionValue::Text(mode)) if mode == "up_to"),
            unlocked: state.enemy_skill_bits,
            seed: state.game_seed(),
        }
    }

    /// Returns whether battles teach limits in this game.
    fn learns_limits(&self) -> bool {
        matches!(self.limits, LimitMode::Vanilla | LimitMode::RandomStart)
    }
}

/// Returns the limits that a character has in the kernel, in level and slot order.
fn assigned_limits(
    catalog: &ItemCatalog,
    character: &CharacterId,
) -> Vec<(LimitLevel, LimitAttackSlot)> {
    LimitLevel::ALL
        .into_iter()
        .flat_map(|level| {
            LimitAttackSlot::ALL
                .into_iter()
                .map(move |slot| (level, slot))
        })
        .filter(|(level, slot)| catalog.limit_attack(character, level, slot).is_some())
        .collect()
}

/// Returns whether a materia is a master materia, which starting materia leaves out.
fn is_master(catalog: &ItemCatalog, id: &MateriaId) -> bool {
    catalog.materia(id).is_some_and(|definition| {
        definition
            .levels
            .iter()
            .flat_map(|level| &level.effects)
            .any(|effect| {
                matches!(
                    effect,
                    MateriaLevelEffect::Character(
                        CharacterMateriaEffect::MasterCommand
                            | CharacterMateriaEffect::MasterMagic
                            | CharacterMateriaEffect::MasterSummon
                    )
                )
            })
    })
}

/// Returns a materia instance of a granted materia with the AP and Enemy Skill rules.
///
/// Random AP is uniform from 0 to the AP of the last level, which is mastered.
/// Enemy Skill materia start empty, with a random selection or with the skills received so far.
pub(crate) fn granted_materia(
    catalog: &ItemCatalog,
    rules: &JoinRules,
    id: &MateriaId,
    rng: &mut SmallRng,
) -> Result<MateriaInstance> {
    let raw = u32::from(id.raw());
    let plain = decode_packed_materia(raw)?.context("empty materia")?;
    // The packed form holds the id in its low byte and the AP or the
    // Enemy Skill bits above it; 0xFFFFFF marks a mastered materia.
    let progress = match plain {
        MateriaInstance::EnemySkill { .. } => {
            let mut free: Vec<u32> = (0..24).collect();
            let mut bits = rules.unlocked;
            let count = if rules.up_to && rules.enemy_skills > 0 {
                rng.random_range(0..=rules.enemy_skills)
            } else {
                rules.enemy_skills
            };
            for _ in 0..count {
                let bit = free.remove(rng.random_range(0..free.len()));
                bits |= 1 << bit;
            }
            bits
        }
        _ if rules.materia_ap => {
            let mastered = catalog
                .materia(id)
                .and_then(|definition| definition.ap_thresholds.last().copied())
                .unwrap_or(0);
            let ap = rng.random_range(0..=mastered);
            if ap >= mastered {
                0x00FF_FFFF
            } else {
                u32::try_from(ap).unwrap_or(0)
            }
        }
        _ => 0,
    };
    let materia = decode_packed_materia(raw | (progress << 8))?.context("empty materia")?;
    info!("Randomizer materia {materia:?}");
    Ok(materia)
}

/// Applies the limit, equipment and materia rules to a joining character.
pub(crate) fn join_extras(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    rules: &JoinRules,
    character: &CharacterId,
    rng: &mut SmallRng,
) -> Result<()> {
    if rules.limits != LimitMode::Vanilla {
        memory.forget_limits(character);
    }
    if rules.limits == LimitMode::RandomStart {
        let mut limits = assigned_limits(catalog, character);
        if !limits.is_empty() {
            let count = rng.random_range(1..=limits.len());
            for _ in 0..count {
                let (level, slot) = limits.remove(rng.random_range(0..limits.len()));
                memory.learn_limit(character, &level, &slot);
            }
        }
    }
    let record = memory
        .character_record(character)
        .context("the character has no record")?;
    let mut equipment = StartingEquipment {
        weapon: record.weapon.clone(),
        armor: record.armor.clone(),
        accessory: record.accessory.clone(),
        materia_weapon: record.materia_weapon.clone(),
        materia_armor: record.materia_armor.clone(),
    };
    if rules.random_equipment {
        let mut weapons = Vec::new();
        let mut armor = Vec::new();
        let mut accessories = Vec::new();
        for raw in 0..=0x013Fu16 {
            let Some(definition) = ItemId::new(raw).and_then(|id| catalog.equipment_for_item(&id))
            else {
                continue;
            };
            if !definition.can_equip(character) {
                continue;
            }
            // Extended equipment comes only from checks, never from joins.
            match &definition.id {
                EquipmentId::Weapon(id) => {
                    weapons.push((definition.comparison.attack, Equipped::Kernel(id.clone())))
                }
                EquipmentId::Armor(id) => {
                    armor.push((definition.comparison.defense, Equipped::Kernel(id.clone())))
                }
                EquipmentId::Accessory(id) => {
                    let tier = raw
                        .checked_sub(FIRST_ACCESSORY_ITEM)
                        .and_then(|index| ACCESSORY_TIERS.get(usize::from(index)))
                        .copied()
                        .unwrap_or(u8::MAX);
                    if tier <= rules.equipment_strength.accessory_tier() {
                        accessories.push(Equipped::Kernel(id.clone()));
                    }
                }
                EquipmentId::Extended { .. } => {}
            }
        }
        let mut weapons = rules.equipment_strength.opened(weapons);
        let mut armor = rules.equipment_strength.opened(armor);
        if !weapons.is_empty() {
            equipment.weapon = weapons.swap_remove(rng.random_range(0..weapons.len()));
        }
        if !armor.is_empty() {
            equipment.armor = armor.swap_remove(rng.random_range(0..armor.len()));
        }
        // One more draw than accessories leaves the slot empty.
        let pick = rng.random_range(0..=accessories.len());
        equipment.accessory = (pick < accessories.len()).then(|| accessories.swap_remove(pick));
        // Materia of slots that the new equipment lacks would be lost; the
        // starting materia below fills the new slots.
        equipment.materia_weapon = Default::default();
        equipment.materia_armor = Default::default();
    }
    if rules.starting_materia > 0 {
        let slots = |id: EquipmentId| {
            catalog
                .equipment(&id)
                .and_then(|definition| definition.materia_slots)
                .map(|slots| slots.map(|slot| slot != MateriaSlotType::None))
                .unwrap_or([false; 8])
        };
        let weapon_slots = slots(EquipmentId::weapon(&equipment.weapon));
        let armor_slots = slots(EquipmentId::armor(&equipment.armor));
        let mut free: Vec<(bool, usize)> = (0..8)
            .filter(|index| weapon_slots[*index] && equipment.materia_weapon[*index].is_none())
            .map(|index| (true, index))
            .chain(
                (0..8)
                    .filter(|index| {
                        armor_slots[*index] && equipment.materia_armor[*index].is_none()
                    })
                    .map(|index| (false, index)),
            )
            .collect();
        let candidates: Vec<MateriaId> = (0..=0x7F)
            .filter_map(MateriaId::new)
            .filter(|id| {
                catalog
                    .materia(id)
                    .is_some_and(|definition| !definition.name.is_empty())
            })
            .filter(|id| !is_master(catalog, id))
            .filter(|id| rules.extended_items || id.raw() != WIND_MATERIA)
            .collect();
        let count = rng.random_range(0..=rules.starting_materia).min(free.len());
        for _ in 0..count {
            if candidates.is_empty() {
                break;
            }
            let id = &candidates[rng.random_range(0..candidates.len())];
            let materia = granted_materia(catalog, rules, id, rng)?;
            let (weapon, index) = free.remove(rng.random_range(0..free.len()));
            let target = if weapon {
                &mut equipment.materia_weapon
            } else {
                &mut equipment.materia_armor
            };
            if let Some(position) = target.get_mut(index) {
                *position = Some(materia);
            }
        }
    }
    info!(
        "Randomizer {character:?} joins with {:?}, {:?}, {:?}",
        equipment.weapon, equipment.armor, equipment.accessory
    );
    memory.set_starting_equipment(character, equipment);
    derived::rebuild_character(memory, catalog, character);
    Ok(())
}

/// Teaches a limit item's limit.
pub(crate) fn grant_limit(
    memory: &mut FF7Memory,
    character: &CharacterId,
    limit: &LimitRef,
) -> Result<()> {
    let level = LimitLevel::from_raw(limit.level).context("limit level")?;
    let slot = LimitAttackSlot::ALL
        .get(usize::from(limit.slot.saturating_sub(1)))
        .copied()
        .context("limit slot")?;
    memory.learn_limit(character, &level, &slot);
    info!("Randomizer teaches {character:?} the limit {level:?} {slot:?}");
    Ok(())
}

/// Teaches the next limit of a character that it does not know, in level and slot order.
pub(crate) fn grant_progressive_limit(
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
    character: &CharacterId,
) -> Result<()> {
    let record = memory
        .character_record(character)
        .context("the character has no record")?;
    let next = assigned_limits(catalog, character)
        .into_iter()
        .find(|(level, slot)| !record.has_learned_limit(level, slot));
    if let Some((level, slot)) = next {
        memory.learn_limit(character, &level, &slot);
        info!("Randomizer teaches {character:?} the limit {level:?} {slot:?}");
    }
    Ok(())
}

/// Gives a character the default name of the name entry in the active language.
///
/// Randomizer games skip the name entries, which set the names in the
/// original; without them Cloud keeps the name "Ex-SOLDIER" of the initial
/// memory.
fn set_default_name(memory: &mut FF7Memory, character: &CharacterId, localization: &Localization) {
    let names = &localization.game.name_entry.default_names;
    let name = match character {
        CharacterId::Cloud => names.cloud,
        CharacterId::Barret => names.barret,
        CharacterId::Tifa => names.tifa,
        CharacterId::Aeris => names.aeris,
        CharacterId::RedXIII => names.red_xiii,
        CharacterId::Yuffie => names.yuffie,
        CharacterId::CaitSith => names.cait_sith,
        CharacterId::Vincent => names.vincent,
        CharacterId::Cid => names.cid,
        _ => return,
    };
    // A name has 12 bytes, padded with the terminator 0xFF.
    let mut bytes = [0xFF; 12];
    for (target, byte) in bytes.iter_mut().zip(encode_text(localization, name)) {
        *target = byte;
    }
    memory.set_character_name(character, bytes);
}

/// Returns the generator of the join draws of a character.
///
/// The draws follow the seed and the character, so a character that joins
/// again after a load of an older save gets the same equipment, materia,
/// limits and growth.
fn join_rng(rules: &JoinRules, character: &CharacterId) -> SmallRng {
    // The golden ratio constant spreads the character ids over the seed bits.
    let salt = (u64::from(*character as u8) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    SmallRng::seed_from_u64(rules.seed ^ salt)
}

/// Makes a character join: default name, available, join extras and its join level.
///
/// Cait Sith and Vincent share their records with Young Cloud and Sephiroth
/// until they join. The original seeds their join record in the name entry,
/// which randomizer games skip, so the join applies the record instead.
/// Sephiroth joins with his own record in the save extension, built from
/// the growth catalog's join record; he keeps the name of that record.
/// Yuffie joins at the average level of the other available characters; the
/// join sets the global join level to that average.
pub(crate) fn join_character(
    memory: &mut FF7Memory,
    catalogs: (&ItemCatalog, &GrowthCatalog),
    rules: &JoinRules,
    character: &CharacterId,
    localization: &Localization,
) -> Result<()> {
    let rng = &mut join_rng(rules, character);
    match character {
        CharacterId::CaitSith | CharacterId::Vincent => ensure!(
            memory.apply_name_entry_default_record(*character),
            "no join record for {character:?}"
        ),
        CharacterId::Sephiroth => {
            memory.add_playable_sephiroth(catalogs.1.sephiroth_record.clone())
        }
        _ => {
            memory.set_record_identity(character);
        }
    }
    set_default_name(memory, character, localization);
    memory.set_character_available(character, true);
    join_extras(memory, catalogs.0, rules, character, rng)?;
    if *character == CharacterId::Yuffie {
        // Yuffie's join rule selects the global join level, which the
        // original sets in the Mystery Ninja battle. Her item join has no
        // such battle, so she joins at the average level of the other
        // available characters, as the other characters do.
        let levels: Vec<u32> = memory
            .available_characters()
            .filter(|peer| peer != character)
            .filter_map(|peer| memory.character_record(&peer).map(|record| record.level))
            .map(u32::from)
            .collect();
        let average = levels.iter().sum::<u32>() / u32::try_from(levels.len().max(1))?;
        memory.set_global_join_level(u8::try_from(average)?.max(1));
    }
    // The character joins at the level of its join rule, as after the
    // naming screen, which randomizer games skip.
    growth::join(memory, catalogs.0, catalogs.1, character, rng)?;
    Ok(())
}

/// Lets the start roster join on the first frame with the catalogs, once per game.
///
/// The first character starts at Cloud's level of the initial memory plus
/// the levels of `start_level_bonus`. The others join after it, at the join
/// levels that follow the characters before them, and then get the same
/// extra levels, at most up to the level of the first one. The items whose
/// start rule holds queue for delivery, unless Archipelago sends them as
/// starting items. The save state records the join, so a load does not
/// repeat it.
pub(crate) fn join_start_roster(
    mut session: ResMut<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    catalogs: Option<(Res<ItemCatalog>, Res<GrowthCatalog>)>,
    mut memory: ResMut<GameMemory>,
    localization: Res<Localization>,
) {
    if session.state.start_joined {
        return;
    }
    let Some((items, growth_catalog)) = catalogs else {
        return;
    };
    let rules = JoinRules::of(&definition.0, &session.state);
    let levels = match session.state.option(&definition.0, "start_level_bonus") {
        Some(OptionValue::Integer(levels)) => u8::try_from(levels.clamp(0, 99)).unwrap_or(0),
        _ => 0,
    };
    let start_level = memory
        .memory
        .character_record(&CharacterId::Cloud)
        .map_or(1, |record| record.level)
        .saturating_add(levels)
        .min(99);
    let roster: Vec<CharacterId> = session.state.roster.iter().map(character_id).collect();
    // A join level follows the levels of the available characters, so the
    // characters become available one after the other.
    for character in roster.iter().skip(1) {
        memory.memory.set_character_available(character, false);
    }
    for (index, character) in roster.iter().enumerate() {
        if let Err(failure) = join_character(
            &mut memory.memory,
            (&items, &growth_catalog),
            &rules,
            character,
            &localization,
        ) {
            error!("Randomizer start roster: {failure:#}");
        }
        let level = memory
            .memory
            .character_record(character)
            .map_or(start_level, |record| record.level);
        let missing = start_level.saturating_sub(level);
        let raised = if index == 0 {
            missing
        } else {
            levels.min(missing)
        };
        if raised == 0 {
            continue;
        }
        if let Err(failure) = growth::raise_levels(
            &mut memory.memory,
            &items,
            &growth_catalog,
            character,
            raised,
            &mut join_rng(&rules, character),
        ) {
            error!("Randomizer start level: {failure:#}");
        }
    }
    let member = |index: usize| roster.get(index).copied().unwrap_or(CharacterId::None);
    memory
        .memory
        .set_phs_party([member(0), member(1), member(2)]);
    info!("Randomizer start roster joined: {:?}", session.state.roster);
    if session.state.remote.is_none() {
        match Logic::new(&definition.0) {
            Ok(logic) => {
                let options = session_options(&logic, &session);
                let starting: Vec<u32> = (0..definition.0.items.len())
                    .filter(|index| starts_with(&logic, &options, *index))
                    .filter_map(|index| definition.0.items.get(index).map(|item| item.id))
                    .collect();
                for item in starting {
                    session.pending.push_back(PendingItem {
                        item,
                        sender: None,
                        index: None,
                    });
                }
            }
            Err(failure) => error!("Randomizer start items: {failure:#}"),
        }
    }
    session.state.start_joined = true;
    if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
        error!("Randomizer save section: {failure:#}");
    }
}

/// Sets the limit learning of battles from the limit option of the session.
pub(crate) fn sync_limit_learning(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut learning: ResMut<LimitLearning>,
) {
    let from_progress = session
        .as_ref()
        .is_none_or(|session| JoinRules::of(&definition.0, &session.state).learns_limits());
    learning.set_if_neq(LimitLearning { from_progress });
}
