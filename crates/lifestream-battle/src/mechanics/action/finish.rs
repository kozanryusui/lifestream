//! Projects party changes produced after an action's ordered target hits.
//!
//! Resolution supplies live snapshots after drain transfers. This owner returns
//! changed party snapshots; resolution commits them and appends result groups.
//! Presentation delivers the groups after the preceding animation releases.

use super::{
    additional::HitEffect,
    result::{ActorSnapshot, ResolutionFailure},
};

use lifestream_formats::StatusEffect;

/// Projects revival or other-party Limit filling from the settled hit snapshot.
///
/// `acting` identifies the command source. Revival clears Death and restores HP
/// to its maximum without changing other statuses, MP or Limit. A zero maximum
/// fails without mutation. Limit filling preserves the acting actor's gauge.
pub(super) fn apply(
    effect: &HitEffect,
    before: &ActorSnapshot,
    acting: bool,
) -> Result<Option<ActorSnapshot>, ResolutionFailure> {
    let mut after = before.clone();
    match effect {
        HitEffect::ReviveParty if before.statuses.contains(&StatusEffect::Death) => {
            if before.vitals.hp_max == 0 {
                return Err(ResolutionFailure::ResourceMaximum);
            }
            after.statuses.remove(&StatusEffect::Death);
            after.vitals.hp = before.vitals.hp_max;
        }
        HitEffect::FillPartyLimit
            if !acting && before.limit.is_some_and(|amount| amount != 255) =>
        {
            after.limit = Some(255);
        }
        _ => return Ok(None),
    }
    Ok(Some(after))
}
