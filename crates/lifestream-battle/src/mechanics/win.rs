//! Ends the running battle as a won or a lost battle on request.
//!
//! | Request | Sender | Effect |
//! | --- | --- | --- |
//! | [`BattleWinRequest`] | Development tools, such as the control channel | Death on every enemy; the battle ends through its victory path, with rewards, result screens and the battle checks of other plugins |
//! | [`BattleDefeatRequest`] | The randomizer, for a received Death Link | Death on every party member; the battle ends through its defeat path |
//!
//! Death sets the HP to 0 without a status check, so Death immunity and
//! Ribbon do not stop it.

use super::combatant::{
    enemy::EnemyMember, party::PartyMember, state::LiveVitals, status::StatusState,
};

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

/// Asks the running battle to end as a lost battle.
///
/// Producers: the randomizer, when another player of a Death Link dies. The
/// battle plugin consumes it in the next [`Update`]; without a running
/// battle it does nothing. A battle whose defeat does not end the game, such
/// as a Battle Square fight, continues the game as its defeat would.
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct BattleDefeatRequest;

/// Inflicts Death on every party member of the running battle when a
/// [`BattleDefeatRequest`] arrives.
pub(crate) fn apply_defeat_requests(
    mut requests: MessageReader<BattleDefeatRequest>,
    mut party: Query<(&mut StatusState, &mut LiveVitals), With<PartyMember>>,
) {
    if requests.read().count() == 0 {
        return;
    }
    for (mut statuses, mut vitals) in &mut party {
        statuses.current.insert(&StatusEffect::Death);
        vitals.0.hp = 0;
    }
}
