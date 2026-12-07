//! Ends the running battle as a won battle on request.
//!
//! Development tools, such as the control channel of the game, send
//! [`BattleWinRequest`]; [`apply_win_requests`] then inflicts Death on every
//! enemy, as the victory scenario of the inspector does. The battle ends
//! through its normal victory path, with rewards, result screens and the
//! battle checks of other plugins.

use super::combatant::{enemy::EnemyMember, state::LiveVitals, status::StatusState};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Asks the running battle to end as a won battle.
///
/// Producers: development tools. The battle plugin consumes it in the next
/// [`Update`]; without a running battle it does nothing.
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct BattleWinRequest;

/// Inflicts Death on every enemy of the running battle when a
/// [`BattleWinRequest`] arrives.
pub(crate) fn apply_win_requests(
    mut requests: MessageReader<BattleWinRequest>,
    mut enemies: Query<(&mut StatusState, &mut LiveVitals), With<EnemyMember>>,
) {
    if requests.read().count() == 0 {
        return;
    }
    for (mut statuses, mut vitals) in &mut enemies {
        statuses.current.insert(&StatusEffect::Death);
        vitals.0.hp = 0;
    }
}
