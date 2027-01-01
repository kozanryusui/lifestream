//! Prepares battles that source scenes request with a formation.
//!
//! Source adapters write [`EncounterRequest`]. Preparation runs in [`Last`]
//! before acceptance, applies the [`FormationSwaps`] and the source rules to
//! the formation and requests battle ownership until the result completes.
//! Failures release the source through [`EncounterFailed`].

use super::{
    catalog::{self, BattleCatalog, FormationId, FormationMode},
    checks::{EnemyChecks, EnemyStatParameters, FormationSwaps},
    entry::{self, EntryOptions},
    outcome::reward::{RewardItem, StealChance},
    state::{BattleDuration, BattleRequest, BattleSession, EncounterFailed, EncounterRequest},
};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_app::resource::ItemCatalog;
use lifestream_app::vfs::VFS;

use anyhow::anyhow;
use bevy::prelude::*;
use lifestream_app::game::encounter::EncounterMode;
use log::{error, info};
use rand::RngExt;

/// Prepares the first pending encounter in [`Last`] and requests its acceptance.
///
/// A second request in the same frame or a request during an active session
/// fails, because battle owns one scene at a time.
pub(super) fn prepare(
    mut commands: Commands,
    mut encounters: MessageReader<EncounterRequest>,
    session: Option<Res<BattleSession>>,
    vfs: Res<VFS>,
    battle: Res<BattleCatalog>,
    memory: Res<GameMemory>,
    catalog: Res<ItemCatalog>,
    enemy_stats: Res<EnemyStatParameters>,
    swaps: Res<FormationSwaps>,
    checks: Res<EnemyChecks>,
    mut random: ResMut<GameRandom>,
    mut requests: MessageWriter<BattleRequest>,
    mut failures: MessageWriter<EncounterFailed>,
) {
    let mut occupied = session.is_some();
    for encounter in encounters.read() {
        if occupied {
            error!(
                "Rejected encounter formation {} while battle is occupied",
                encounter.formation
            );
            failures.write(EncounterFailed {
                source: encounter.source.clone(),
            });
            continue;
        }
        let swap = swaps
            .formations
            .get(&encounter.formation)
            .or_else(|| {
                encounter
                    .rules
                    .random
                    .then(|| swaps.random.get(&encounter.formation))
                    .flatten()
            })
            .copied();
        let id = FormationId {
            value: swap.unwrap_or(encounter.formation),
        };
        let options = EntryOptions {
            party: true,
            actors: true,
            model: None,
            weapon: None,
            motion: 0,
            seed: random.rng.random(),
        };
        let requested = battle
            .scene
            .battle_collections
            .get(usize::from(encounter.formation / 4))
            .and_then(|collection| {
                collection
                    .battle_configs
                    .get(usize::from(encounter.formation % 4))
            });
        // The scene of the source counts on a win where its own battle has no escape.
        let inescapable = swaps.formations.contains_key(&encounter.formation)
            && requested.is_some_and(|config| !config.escapable);
        // Battle Square starts from initial camera 0x60 + random(4).
        let mode = if matches!(encounter.rules.mode, EncounterMode::BattleSquare) {
            Ok(FormationMode::BattleSquare {
                camera: 0x60 + (random.rng.random::<u8>() & 3),
            })
        } else if let Some(stage) = encounter.rules.stage {
            Ok(FormationMode::Stage { stage })
        } else if swap.is_some() {
            // A swap fights on the stage of the requested formation.
            requested
                .and_then(|config| config.location_id)
                .map(|stage| FormationMode::Stage { stage })
                .ok_or_else(|| anyhow!("requested formation {} has no stage", encounter.formation))
        } else {
            Ok(FormationMode::Ordinary)
        };
        let prepared = mode
            .and_then(|mode| {
                catalog::formation_view(
                    &vfs,
                    &battle,
                    &id,
                    &mode,
                    encounter.rules.preemptive,
                    &enemy_stats,
                )
            })
            .and_then(|mut view| {
                // Use the actual enemies after the shuffle. Replace their
                // items before equipment removal can discard any slot rates.
                if encounter.rules.random {
                    for member in &mut view.combat.members {
                        if let Some(check) = checks.morphs.get(&member.enemy) {
                            member.rewards.morph_check = *check;
                            // Ghost Ship also gives the Guide Book for the Kalm traveler.
                            if member.enemy != 246 {
                                member.rewards.morph = None;
                            }
                        }
                        let Some(check) = checks.steals.get(&member.enemy) else {
                            continue;
                        };
                        let slots = &mut member.rewards.steals;
                        let Some(id) = check else {
                            slots.clear();
                            continue;
                        };
                        if checks.guaranteed || slots.is_empty() {
                            slots.clear();
                            slots.push(StealChance {
                                item: RewardItem::Extension(*id),
                                rate: None,
                            });
                        } else {
                            for slot in slots {
                                slot.item = RewardItem::Extension(*id);
                            }
                        }
                    }
                }
                if let Some(scaling) = &enemy_stats.level {
                    for member in &view.combat.members {
                        info!(
                            "Enemy {} scaled toward level {}: level {}, Strength {}",
                            member.enemy,
                            scaling.anchor,
                            member.combat.stats.level,
                            member.combat.stats.attack
                        );
                    }
                }
                view.escapable &= !encounter.rules.disable_escape && !inescapable;
                entry::prepare(
                    &vfs,
                    &battle,
                    &memory,
                    &catalog,
                    &id,
                    view,
                    &options,
                    encounter.rules.clone(),
                )
            });
        match prepared {
            Ok(prepared) => {
                commands.insert_resource(prepared);
                requests.write(BattleRequest {
                    source: encounter.source.clone(),
                    duration: BattleDuration::UntilResult,
                });
                occupied = true;
                info!(
                    "Prepared encounter formation {} for request {}",
                    id.value, encounter.formation
                );
            }
            Err(failure) => {
                error!(
                    "Encounter formation {} preparation failed: {failure:#}",
                    id.value
                );
                failures.write(EncounterFailed {
                    source: encounter.source.clone(),
                });
            }
        }
    }
}
