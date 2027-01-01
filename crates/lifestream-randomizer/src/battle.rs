//! Turns boss, enemy and Enemy Skill locations into battle check items.
//!
//! Each battle location has a check item: an extension item of kind
//! [`ExtItemKind::Check`] whose id is [`CHECK_ITEM_BASE`] plus the location id
//! and whose name is the name of the item placed there. While a location is
//! open, [`ExtraDrops`] grants its check item on victory for the formation,
//! a defeated enemy or a skill an enemy used on the party. [`EnemyChecks`]
//! grants checks for steals and Morph kills. [`ExtItemCredited`] records
//! both kinds of check for delivery. Won boss battles count for the
//! boss and group goals, also when boss locations are off.
//!
//! The boss shuffle starts the boss of a site through the [`FormationSwaps`]
//! of the battle while the field of the site is loaded; the sites on the
//! world map always apply. [`sync_weapon_flags`] keeps the spawns of Emerald
//! and Ruby WEAPON with their sites.
//!
//! The Yuffie world fight rolls in a randomizer game without the Yuffie bit
//! and returns to the world map; Yuffie joins through her character item.
//!
//! Enemies give no equipment in a randomizer game: their weapon, armor and
//! accessory drops, steals and Morph items are pool items instead. The
//! original items of the boss locations leave the enemy drops, steals and
//! Morph too, because the boss check gives the placed item instead.

use crate::ending::{EMERALD_DEFEATED, RUBY_DEFEATED, WEAPON_FLAGS};
use crate::session::{PendingItem, RandomizerSession};
use crate::shops;
use crate::{RandomizerDefinition, SAVE_SECTION};

use bevy::prelude::*;
use lifestream_app::game::encounter::EncounterRate;
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_battle::checks::{
    BattleWon, CommandRules, EnemyChecks, EnemyItemRemovals, EnemyStatParameters, ExtItemCredited,
    ExtraDrops, FormationSwaps, GrowthParameters, LevelScaling, ScalingExemption,
};
use lifestream_field::map::FieldMapList;
use lifestream_field::vm::FieldVmResource;
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_formats::{ItemId, MateriaId};
use lifestream_randomizer_logic::definition::{Binding, Definition, Effect, LocationKind};
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::StockOffer;
use lifestream_state::catalog::{ExtItemDefinition, ExtItemId, ExtItemKind};
use lifestream_state::rules::reward::RewardItem;
use lifestream_state::BankId;
use lifestream_worldmap::WorldYuffieEncounters;
use log::{error, info};
use std::collections::{BTreeSet, HashMap};
use std::ops::RangeInclusive;

/// First extension item id of the check items; the location id is added.
pub(crate) const CHECK_ITEM_BASE: u32 = 0x0100_0000;

/// Battle context of the boss locations on the world map.
const WORLD_CONTEXT: &str = "world";

/// Key of the boss location of the Yuffie fight (Mystery Ninja).
const YUFFIE_FIGHT: &str = "boss_yuffie";

/// Keeps the items that the game places as progression out of enemy drops,
/// steals and Morph, as the shops do ([`shops::withheld_offers`]), and keeps
/// them in the inventory: they cannot be used, thrown, sold or stolen by
/// enemies. Progression materia stay in the stock: they cannot be sold or
/// trashed.
///
/// Enemies of a randomizer game give no weapons, armor or accessories either:
/// the equipment that enemies give in the original is in the Unique pool.
/// The original items and materia of the boss locations leave the enemy
/// items too, also when they are not in the pool, such as the Cosmo Memory
/// of Lost Number; they stay usable in the inventory.
///
/// Runs when the session starts or changes, and clears both when it ends.
pub(crate) fn sync_withheld_items(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut removals: ResMut<EnemyItemRemovals>,
    catalog: Option<ResMut<ItemCatalog>>,
    mut active: Local<bool>,
) {
    let Some(mut catalog) = catalog else {
        return;
    };
    match &session {
        Some(session) if *active && !session.is_changed() => return,
        None if !*active => return,
        _ => {}
    }
    *active = session.is_some();
    let offers = match session.map(|session| shops::withheld_offers(&definition.0, &session)) {
        Some(Ok(offers)) => offers,
        Some(Err(failure)) => {
            error!("Randomizer rules: {failure:#}");
            Vec::new()
        }
        None => Vec::new(),
    };
    let mut items: Vec<RewardItem> = offers
        .iter()
        .filter_map(|offer| match offer {
            StockOffer::Item(id) => ItemId::new(*id).map(RewardItem::Item),
            StockOffer::Materia(id) => MateriaId::new(*id).map(RewardItem::Materia),
        })
        .collect();
    let kept: Vec<ItemId> = items
        .iter()
        .filter_map(|item| match item {
            RewardItem::Item(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    catalog.0.keep_items(&kept);
    let kept_materia: Vec<MateriaId> = items
        .iter()
        .filter_map(|item| match item {
            RewardItem::Materia(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    catalog.0.keep_materia(&kept_materia);
    if *active {
        items.extend(
            definition
                .0
                .locations
                .iter()
                .filter(|location| location.kind == LocationKind::Boss)
                .filter_map(|location| location.vanilla.as_deref())
                .filter_map(|key| definition.0.items.iter().find(|item| item.key == key))
                .filter_map(|item| match item.effect {
                    Effect::Item(id) => ItemId::new(id).map(RewardItem::Item),
                    Effect::Materia(id) => MateriaId::new(id).map(RewardItem::Materia),
                    _ => None,
                }),
        );
    }
    removals.set_if_neq(EnemyItemRemovals {
        items,
        equipment: *active,
    });
}

/// Registers check items and sets victory, steal and Morph rewards for the session.
///
/// Runs when the session starts or changes, and clears both when it ends.
pub(crate) fn sync_battle_checks(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    catalog: Option<ResMut<ItemCatalog>>,
    mut drops: ResMut<ExtraDrops>,
    mut checks: ResMut<EnemyChecks>,
    mut enemy_stats: ResMut<EnemyStatParameters>,
    mut active: Local<bool>,
) {
    let Some(mut catalog) = catalog else {
        return;
    };
    // The catalog and the drops change only when a session starts, changes or ends.
    match &session {
        Some(session) if *active && !session.is_changed() => return,
        None if !*active => return,
        _ => {}
    }
    *active = session.is_some();
    let items = &mut catalog.0.extension_items;
    items.retain(|item| item.kind != ExtItemKind::Check);
    *drops = ExtraDrops::default();
    *checks = EnemyChecks::default();
    enemy_stats.skill_costs.clear();
    let Some(session) = session else {
        return;
    };
    checks.guaranteed = matches!(session.state.option(&definition.0, "steal_rate"),
        Some(OptionValue::Text(rate)) if rate == "guaranteed");
    for location in &definition.0.locations {
        let id = ExtItemId(CHECK_ITEM_BASE + location.id);
        // Locations of a kind that is off have no placement and no drop.
        let open =
            session.state.is_filled(location.id) && !session.state.checked.contains(&location.id);
        match &location.binding {
            Binding::Battle(battle) => {
                // Every formation of the location carries the same check item.
                for formation in battle.formations() {
                    let target = drops.formations.entry(formation).or_default();
                    if open {
                        target.push(RewardItem::Extension(id));
                    }
                }
            }
            Binding::EnemySkill(index) => {
                if open {
                    // Enemy Skill attacks start at 0x48 in the kernel.
                    drops
                        .skills
                        .insert(0x48 + u16::from(*index), RewardItem::Extension(id));
                }
            }
            Binding::EnemySteal(check) | Binding::EnemyMorph(check) => {
                if !session.state.is_filled(location.id) {
                    continue;
                }
                let rewards = if location.kind == LocationKind::EnemyMorph {
                    &mut checks.morphs
                } else {
                    &mut checks.steals
                };
                for enemy in &check.enemies {
                    rewards.insert(*enemy, open.then_some(id));
                }
            }
            Binding::Enemy(check) => {
                // Every enemy of the location carries the same check item.
                for enemy in &check.enemies {
                    let target = drops.enemies.entry(*enemy).or_default();
                    if open {
                        target.push(RewardItem::Extension(id));
                        // Grosspanzer Mobile (293) destroys Big (291) and
                        // Small (292) without a separate kill for each turret.
                        // The result screen credits duplicate check items once.
                        if matches!(*enemy, 291 | 292) {
                            drops
                                .enemies
                                .entry(293)
                                .or_default()
                                .push(RewardItem::Extension(id));
                        }
                    }
                }
            }
            Binding::Site(_) | Binding::Shop(_) => continue,
        }
        items.push(ExtItemDefinition {
            id,
            name: Text::<FieldText>::from_str_lossy(
                session
                    .state
                    .placed_name(&definition.0, location.id)
                    .unwrap_or_else(|| "Nothing".to_string()),
            )
            .text,
            description: Vec::new(),
            kind: ExtItemKind::Check,
        });
    }
    for &attack in drops.skills.keys() {
        if let Some(action) = catalog.0.kernel_action(attack) {
            enemy_stats.skill_costs.insert(attack, action.mp_cost);
        } else {
            error!("Missing kernel attack {attack} for Enemy Skill check");
        }
    }
}

/// Sets [`CommandRules`], reward and enemy stat percentages and [`EncounterRate`]
/// from the session options.
///
/// Runs when the session starts or changes and restores defaults when it ends.
pub(crate) fn sync_growth(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut growth: ResMut<GrowthParameters>,
    mut commands: ResMut<CommandRules>,
    mut enemy_stats: ResMut<EnemyStatParameters>,
    mut encounter_rate: ResMut<EncounterRate>,
) {
    let Some(session) = session else {
        growth.set_if_neq(GrowthParameters::default());
        commands.set_if_neq(CommandRules::default());
        enemy_stats.set_if_neq(EnemyStatParameters::default());
        encounter_rate.set_if_neq(EncounterRate::default());
        return;
    };
    if !session.is_changed() {
        return;
    }
    let percent = |key: &str| match session.state.option(&definition.0, key) {
        Some(OptionValue::Integer(value)) => u32::try_from(value).unwrap_or(0),
        other => {
            error!("Randomizer option {key} has no percentage: {other:?}");
            100
        }
    };
    commands.set_if_neq(CommandRules {
        unrestricted_sense: true,
        skills_from_items: matches!(session.state.option(&definition.0, "enemy_skill_mode"),
            Some(OptionValue::Text(mode)) if mode == "items"),
    });
    growth.set_if_neq(GrowthParameters {
        experience_percent: percent("exp_percent"),
        ap_percent: percent("ap_percent"),
        gil_percent: percent("gil_percent"),
    });
    // The level scaling has its own system, because the roster levels change
    // without the session.
    let stat_percent = percent("enemy_stats_percent");
    let boss_percent = percent("boss_stats_percent");
    if enemy_stats.boss_percent != boss_percent {
        enemy_stats.boss_percent = boss_percent;
    }
    let bosses = boss_formations(&definition.0);
    if enemy_stats.bosses != bosses {
        enemy_stats.bosses = bosses;
    }
    if enemy_stats.percent != stat_percent {
        enemy_stats.percent = stat_percent;
    }
    encounter_rate.set_if_neq(EncounterRate {
        percent: if session.state.encounters_off {
            0
        } else {
            u16::try_from(percent("encounter_rate")).unwrap_or(u16::MAX)
        },
    });
}

/// Formations of the last bosses: Jenova SYNTHESIS (908) and 912 to 939,
/// which hold the Bizarro Sephiroth variants of the party split, Safer
/// Sephiroth (924, 926) and the final duel (925, 927).
const LAST_BOSS_FORMATIONS: [RangeInclusive<u16>; 2] = [908..=908, 912..=939];

/// Formations of Ruby WEAPON (982, 983) and Emerald WEAPON (984 to 987).
const WEAPON_FORMATIONS: [RangeInclusive<u16>; 1] = [982..=987];

/// Returns the formations of the boss locations, the last bosses and the
/// optional WEAPONs, which take the boss stat percentage.
fn boss_formations(definition: &Definition) -> BTreeSet<u16> {
    definition
        .locations
        .iter()
        .filter(|location| location.kind == LocationKind::Boss)
        .filter_map(|location| match &location.binding {
            Binding::Battle(battle) => Some(battle),
            _ => None,
        })
        .flat_map(|battle| battle.formations())
        .chain(LAST_BOSS_FORMATIONS.iter().cloned().flatten())
        .chain(WEAPON_FORMATIONS.iter().cloned().flatten())
        .collect()
}

/// Sets the enemy level scaling from the level scaling options.
///
/// Runs every frame while a session exists, so a level up or a received
/// item moves the anchor for the next battle; [`sync_growth`] clears the
/// scaling when the session ends. The `level_scaling` option selects the
/// anchor:
///
/// | Value | Anchor |
/// | --- | --- |
/// | Party level | Highest level of the roster |
/// | Checks | `start + (final - start) * received / total` |
///
/// The roster is every available character, not only the party. Checks
/// counts the items of this world received from checks, in this world and
/// in other worlds, out of the item total of this world; see
/// [`SaveState::received_counts`](lifestream_randomizer_logic::save::SaveState::received_counts).
///
/// `level_scaling_up` and `level_scaling_down` give the share of the level
/// gap that weaker and stronger enemies close, 0 to 100 percent.
/// With party level, `level_scaling_fade` multiplies the share of stronger
/// enemies, or of all enemies, by `1 - level / fade level`, so it is 0 from
/// the fade-out level. The boss options exempt their formations.
pub(crate) fn sync_level_scaling(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    memory: Res<GameMemory>,
    mut enemy_stats: ResMut<EnemyStatParameters>,
) {
    let Some(session) = session else {
        return;
    };
    let choice = |key: &str| match session.state.option(&definition.0, key) {
        Some(OptionValue::Text(value)) => value,
        _ => String::new(),
    };
    let number = |key: &str| match session.state.option(&definition.0, key) {
        Some(OptionValue::Integer(value)) => u32::try_from(value).unwrap_or(0),
        _ => 0,
    };
    let (up, down) = (number("level_scaling_up"), number("level_scaling_down"));
    let memory = &memory.memory;
    let roster = memory
        .available_characters()
        .filter_map(|character| {
            memory
                .character_record(&character)
                .map(|record| record.level)
        })
        .max();
    let (anchor, up, down) = match choice("level_scaling").as_str() {
        "party" => {
            let fade = number("level_scaling_fade_level").max(1);
            let left = roster.map_or(fade, |level| fade.saturating_sub(u32::from(level)));
            // The share times `left / fade`, rounded to the nearest percent.
            let faded = |share: u32| (share * left * 2 + fade) / (2 * fade);
            match choice("level_scaling_fade").as_str() {
                "stronger" => (roster, up, faded(down)),
                "all" => (roster, faded(up), faded(down)),
                _ => (roster, up, down),
            }
        }
        "checks" => {
            let start = number("level_scaling_start_level");
            let last = number("level_scaling_final_level");
            let (received, total) = session.state.received_counts();
            let level = if total == 0 {
                start
            } else if last >= start {
                start + (last - start) * received / total
            } else {
                start - (start - last) * received / total
            };
            (u8::try_from(level.clamp(1, 99)).ok(), up, down)
        }
        _ => (None, 0, 0),
    };
    let percent = |share: u32| u8::try_from(share.min(100)).unwrap_or(100);
    let level = anchor
        .filter(|_| up > 0 || down > 0)
        .map(|anchor| LevelScaling {
            anchor,
            weaken_percent: percent(down),
            strengthen_percent: percent(up),
            rewards: session.state.option(&definition.0, "level_scaling_rewards")
                == Some(OptionValue::Integer(1)),
        });
    let exempt = |key: &str| match choice(key).as_str() {
        "only_up" => (true, false),
        "only_down" => (false, true),
        "unscaled" => (true, true),
        _ => (false, false),
    };
    let mut exemptions = Vec::new();
    for (key, formations) in [
        ("level_scaling_last_bosses", &LAST_BOSS_FORMATIONS[..]),
        ("level_scaling_weapons", &WEAPON_FORMATIONS[..]),
    ] {
        let (weaken, strengthen) = exempt(key);
        if weaken || strengthen {
            let ids = formations.iter().cloned().flatten();
            exemptions.extend(ids.map(|formation| ScalingExemption {
                formation,
                weaken,
                strengthen,
            }));
        }
    }
    if enemy_stats.level != level {
        enemy_stats.level = level;
    }
    if enemy_stats.exemptions != exemptions {
        enemy_stats.exemptions = exemptions;
    }
}

/// Checks the locations of credited check items and queues their placed items.
pub(crate) fn handle_credited_checks(
    mut credits: MessageReader<ExtItemCredited>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
) {
    for credit in credits.read() {
        let Some(location) = credit.item.0.checked_sub(CHECK_ITEM_BASE) else {
            continue;
        };
        if !session.state.checked.insert(location) {
            continue;
        }
        info!("Randomizer battle location {location} is checked");
        if let Some(item) = session.state.placement.get(&location).copied() {
            session.pending.push_back(PendingItem {
                item,
                sender: None,
                index: None,
            });
        }
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}

/// Keeps the [`FormationSwaps`] of the boss and enemy shuffles current for
/// the loaded field.
///
/// Runs every frame. While a session exists, the swaps start the boss of each
/// site whose battle context is the `maplist` name of the loaded field, and of
/// the sites on the world map, whose formations no field requests. A site
/// swaps its alternate formations too, such as the Emerald WEAPON fight
/// without the countdown. Encounter preparation reads the swaps when a scene
/// requests a battle, so a field swap applies only in the field of its site.
/// While a session exists, the random encounter swaps hold the formation map
/// of the enemy shuffle in every field and on the world map.
pub(crate) fn sync_formation_swaps(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    vm: Option<Res<FieldVmResource>>,
    maps: Option<Res<FieldMapList>>,
    mut swaps: ResMut<FormationSwaps>,
) {
    let mut formations = HashMap::new();
    // A loaded field is in the maplist, so a missing name only occurs
    // without a field; the swaps then hold the world map sites only.
    let field = vm
        .as_ref()
        .zip(maps.as_ref())
        .and_then(|(vm, maps)| maps.field_name_for_map_id(vm.field_id()).ok());
    if let Some(session) = &session {
        let field = field.as_deref();
        let battle_of = |id: &u32| {
            definition
                .0
                .locations
                .iter()
                .find(|location| location.id == *id)
                .and_then(|location| match &location.binding {
                    Binding::Battle(battle) => Some(battle),
                    _ => None,
                })
        };
        for (site, boss) in &session.state.boss_map {
            if site == boss {
                continue;
            }
            if let (Some(site), Some(boss)) = (battle_of(site), battle_of(boss)) {
                let context = site.context.as_deref();
                if context == Some(WORLD_CONTEXT) || (context.is_some() && context == field) {
                    formations.extend(site.formations().map(|id| (id, boss.formation)));
                }
            }
        }
    }
    let random = session
        .as_ref()
        .map(|session| {
            session
                .state
                .formation_map
                .iter()
                .filter(|(site, placed)| site != placed)
                .map(|(site, placed)| (*site, *placed))
                .collect()
        })
        .unwrap_or_default();
    swaps.set_if_neq(FormationSwaps { formations, random });
}

/// Records the won battles: the count for the statistics, and the boss
/// battles for the boss and group goals.
///
/// A boss location counts once one of its formations is won, whether the location
/// kind is on or not. The field or world context of a location is not
/// compared yet; the boss content that needs it follows in R9.
pub(crate) fn record_boss_wins(
    mut wins: MessageReader<BattleWon>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
    definition: Res<RandomizerDefinition>,
) {
    for win in wins.read() {
        session.state.battles_won += 1;
        for location in &definition.0.locations {
            if let Binding::Battle(battle) = &location.binding {
                if location.kind == LocationKind::Boss
                    && battle
                        .formations()
                        .any(|formation| formation == win.formation)
                {
                    session.state.defeated.insert(location.id);
                }
            }
        }
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}

/// Keeps the defeat flags of Emerald and Ruby WEAPON with their sites while the
/// boss shuffle moves them.
///
/// The battle script of a WEAPON sets its flag wherever it is fought, and the
/// world map spawns the WEAPON only while the flag is clear. For a site of the
/// boss map, the flag follows the win of the boss that fights there, so the
/// site stays open until then and closes after it. Runs every frame in `Last`,
/// before the world map accepts an arrival.
pub(crate) fn sync_weapon_flags(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut memory: ResMut<GameMemory>,
) {
    let Some(session) = session else {
        return;
    };
    let state = &session.state;
    let current = memory.memory.read_u8(&BankId::Bank1U8, WEAPON_FLAGS);
    let mut flags = current;
    for (key, flag) in [
        ("boss_emerald_weapon", EMERALD_DEFEATED),
        ("boss_ruby_weapon", RUBY_DEFEATED),
    ] {
        let boss = definition
            .0
            .locations
            .iter()
            .find(|location| location.key == key)
            .and_then(|location| state.boss_map.get(&location.id));
        match boss {
            Some(boss) if state.defeated.contains(boss) => flags |= flag,
            Some(_) => flags &= !flag,
            None => {}
        }
    }
    if flags != current {
        info!("Randomizer sets the WEAPON defeat flags to {flags:#04x}");
        memory
            .memory
            .write_u8(&BankId::Bank1U8, WEAPON_FLAGS, flags);
    }
}

/// Selects the Yuffie fight without her recruitment field in a randomizer game.
///
/// Runs every frame. While a session is active and the fight is not won
/// (the boss location [`YUFFIE_FIGHT`] is not in the defeated list), the
/// world rolls the Yuffie battle whatever field scripts write to the Yuffie
/// bit, also after Yuffie joined, and a returned battle re-enters the world
/// instead of `yougan2`, whose scene would make Yuffie join outside her
/// character item. After the win the world no longer rolls it. Without a
/// session the original behaviour applies.
pub(crate) fn sync_yuffie_fight(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    yuffie: Option<ResMut<WorldYuffieEncounters>>,
) {
    if let Some(mut yuffie) = yuffie {
        yuffie.set_if_neq(match session {
            Some(session) => {
                let won = definition
                    .0
                    .locations
                    .iter()
                    .find(|location| location.key == YUFFIE_FIGHT)
                    .is_some_and(|location| session.state.defeated.contains(&location.id));
                if won {
                    WorldYuffieEncounters::Off
                } else {
                    WorldYuffieEncounters::FightOnly
                }
            }
            None => WorldYuffieEncounters::Original,
        });
    }
}
