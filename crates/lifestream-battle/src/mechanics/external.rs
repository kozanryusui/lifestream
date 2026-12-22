//! Applies condition changes that other plugins request during a battle.
//!
//! [`BattleStatusRequest`] arrives in [`Update`]; [`queue`] keeps it until
//! the next settled action boundary of the fixed battle schedule, where
//! [`apply`] changes every living party member: a status (Sadness and Fury
//! cancel each other and Slow and Haste replace each other as an action's
//! would; a protected status, such as from a Ribbon, stays off, as with the
//! Battle Square handicaps), the HP divided with at least 1 left, the
//! limit gauge emptied or filled, and HP and MP restored. The settle systems that follow publish
//! the HP and settle the statuses in the same frame, and the battle writeback
//! saves them as usual.

use crate::checks::BattleStatusRequest;
use crate::mechanics::combatant::affinities::Affinities;
use crate::mechanics::combatant::limit::LimitGauge;
use crate::mechanics::combatant::party::PartyMember;
use crate::mechanics::combatant::state::LiveVitals;
use crate::mechanics::combatant::status::StatusState;
use crate::mechanics::status::apply_hit_status;
use crate::mechanics::turn::atb::AtbState;
use crate::presentation::resources::DisplayedActor;

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Holds requests that wait for the next settled action boundary.
#[derive(Resource, Debug, Default)]
pub(crate) struct PendingStatusRequests(Vec<BattleStatusRequest>);

/// Keeps the requests of the update until a settled boundary applies them.
pub(crate) fn queue(
    mut requests: MessageReader<BattleStatusRequest>,
    mut pending: ResMut<PendingStatusRequests>,
) {
    pending.0.extend(requests.read().cloned());
}

/// Applies the waiting requests to the living party members.
///
/// Runs in the battle frame at a settled action boundary, before the settle
/// systems, so no resolving action overwrites the changes.
#[allow(clippy::type_complexity)]
pub(crate) fn apply(
    mut pending: ResMut<PendingStatusRequests>,
    mut actors: Query<
        (
            &mut StatusState,
            &mut LiveVitals,
            &Affinities,
            Option<&mut LimitGauge>,
            Option<&mut AtbState>,
            Option<&mut DisplayedActor>,
        ),
        With<PartyMember>,
    >,
) {
    for request in pending.0.drain(..) {
        for (mut statuses, mut vitals, affinities, limit, atb, displayed) in &mut actors {
            if statuses.current.contains(&StatusEffect::Death) {
                continue;
            }
            let before = statuses.current;
            if let Some(status) = request
                .add_status
                .as_ref()
                .filter(|status| !affinities.protection.contains(status))
            {
                match status {
                    StatusEffect::Sadness | StatusEffect::Fury => {
                        let opposite = if *status == StatusEffect::Sadness {
                            StatusEffect::Fury
                        } else {
                            StatusEffect::Sadness
                        };
                        if statuses.current.contains(&opposite) {
                            statuses.current.remove(&opposite);
                        } else {
                            statuses.current.insert(status);
                        }
                    }
                    StatusEffect::Slow => {
                        statuses.current.remove(&StatusEffect::Haste);
                        statuses.current.insert(status);
                    }
                    _ => statuses.current.insert(status),
                }
            }
            if let Some(divisor) = request.hp_divisor {
                let hp = vitals.0.hp;
                vitals.0.hp = (hp / u32::from(divisor.get())).max(1).min(hp);
            }
            if request.restore {
                vitals.0.hp = vitals.0.hp_max;
                vitals.0.mp = vitals.0.mp_max;
            }
            if let Some(mut limit) = limit {
                if request.empty_limit_gauge {
                    limit.amount = 0;
                    limit.target = 0;
                    limit.displayed = 0;
                } else if request.fill_limit_gauge && !limit.blocked {
                    // The displayed gauge rises to the target, as after a hit.
                    limit.amount = u8::MAX;
                    limit.target = u8::MAX;
                }
            }
            if request.empty_limit_gauge {
                if let Some(mut atb) = atb {
                    atb.limit_boost = false;
                }
            }
            if let Some(mut displayed) = displayed {
                // The settle step publishes the HP; the status display needs
                // the change pushed as a hit would.
                let after = statuses.current;
                if before != after {
                    let current = after;
                    apply_hit_status(&mut displayed.snapshot.statuses, &before, &after, &current);
                    displayed.detail = after;
                    displayed.refreshes = displayed.refreshes.wrapping_add(1);
                }
            }
        }
    }
}

/// Drops requests that no settled boundary applied before the battle ended.
pub(crate) fn clear(mut pending: ResMut<PendingStatusRequests>) {
    pending.0.clear();
}
