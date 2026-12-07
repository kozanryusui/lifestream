//! Prepares requested status changes and commits their ordered bit operations.
//!
//! Status probability runs before accuracy and amount calculation. Final hit
//! handling supplies the immunity mask and commits successful changes before
//! resource mutation. Captivity requires its battle-wide execution owner.

use crate::combatant::status::StatusSet;

use lifestream_formats::battle::action::{
    ActionDefinition, StatusDefinition, StatusOperation, TargetDefinition, TargetScope,
};
use lifestream_formats::StatusEffect;
use rand::{rngs::SmallRng, RngExt};
use std::num::NonZeroUsize;

/// Retains status operations that passed the action's probability roll.
#[derive(Default)]
pub(super) struct StatusChanges {
    /// Requested additions, masked by recipient immunity at application.
    pub added: StatusSet,
    /// Requested removals, masked by recipient immunity at application.
    pub removed: StatusSet,
    /// Requested toggles, applied after addition and removal.
    pub toggled: StatusSet,
}

/// Retains status probability and the operations available to later hit stages.
pub(super) struct StatusRoll {
    /// Operations that passed probability before accuracy and resistance.
    pub changes: StatusChanges,
    /// Failed status probability; zero-power actions also fail their hit.
    pub failed: bool,
}

/// Borrows recipient state and selection metadata for status probability.
pub(super) struct StatusInput<'a> {
    /// Prepared definition supplying requested statuses and probability.
    pub definition: &'a ActionDefinition,
    /// Recipient's current statuses before this hit.
    pub current: &'a StatusSet,
    /// Checked recipient lane, with party zero through two and enemies four through nine.
    pub lane: usize,
    /// Actor-owned exclusion flag preventing [`StatusEffect::Death`] requests.
    pub excluded: bool,
    /// Nonempty current recipient group count.
    pub recipients: NonZeroUsize,
    /// Group repeat of a Quadra Magic cast, which halves the chance.
    pub repeat: bool,
}

/// Resolves status probability before accuracy and amount operations.
pub(super) fn prepare(input: &StatusInput<'_>, random: &mut SmallRng) -> StatusRoll {
    let mut changes = StatusChanges::default();
    let imprisoned = [StatusEffect::Imprisoned];
    let (operation, effects, threshold) = match &input.definition.statuses {
        StatusDefinition::None => {
            return StatusRoll {
                changes,
                failed: false,
            }
        }
        StatusDefinition::Change {
            operation,
            effects,
            threshold,
        } => (operation, &effects[..], threshold),
        // Captivity adds Imprisoned with the ordinary probability.
        StatusDefinition::Captivity { threshold, .. } => {
            (&StatusOperation::Add, &imprisoned[..], threshold)
        }
    };
    let requested = StatusSet::from_effects(effects);
    // A request for exactly the Frog or Small that the target has always lands.
    // A target without either status also matches an empty request.
    let forced = [StatusEffect::Frog, StatusEffect::Small]
        .iter()
        .any(|effect| {
            input
                .current
                .intersection(&StatusSet::from_effects([effect]))
                == requested
        })
        || (input.lane < 3 && requested.intersects(&StatusSet::PARTY_FORCED));
    let mut chance = if forced { 252 } else { u32::from(*threshold) };
    let mut success = true;
    if chance < 252 {
        let bypass = matches!(&input.definition.targets,
            TargetDefinition::Selection(selection)
                if matches!(selection.scope, TargetScope::Group) && !selection.toggle_scope);
        if !bypass && input.recipients.get() > 1 {
            chance = chance * 2 / 3;
        }
        if input.repeat {
            chance >>= 1;
        }
        let roll = u32::from(random.random::<u8>()) * 100 / 256;
        success = chance > roll + 1;
    }
    if requested.contains(&StatusEffect::Death) && input.excluded {
        success = false;
    }
    if success {
        match operation {
            StatusOperation::Add => changes.added = requested,
            StatusOperation::Remove => changes.removed = requested,
            StatusOperation::Toggle => changes.toggled = requested,
        }
    }
    StatusRoll {
        changes,
        failed: !success,
    }
}

/// Applies mutual exclusion and immunity before returning the next status snapshot.
pub(super) fn apply(
    current: &StatusSet,
    mut changes: StatusChanges,
    immunity: &StatusSet,
) -> StatusSet {
    // Haste and Slow replace each other; Sadness and Fury cancel an active opposite.
    for (first, second, cancel_opposite) in [
        (StatusEffect::Slow, StatusEffect::Haste, false),
        (StatusEffect::Sadness, StatusEffect::Fury, true),
    ] {
        for (status, opposite) in [(&first, &second), (&second, &first)] {
            if changes.added.contains(status) {
                if cancel_opposite && current.contains(opposite) {
                    changes.added.remove(status);
                }
                changes.removed.insert(opposite);
            }
        }
    }
    current
        .union(&changes.added.difference(immunity))
        .difference(&changes.removed.difference(immunity))
        .symmetric_difference(&changes.toggled.difference(immunity))
}
