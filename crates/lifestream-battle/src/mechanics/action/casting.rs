//! Applies execution-time casting status and MP requirements.
//!
//! Preparation supplies the effective casting family and loaded cost. Successful
//! admission debits live MP once before target normalization. Casting failures
//! preserve MP; later targeting failures retain a successful debit.

use super::PreparationFailure;
use crate::combatant::{
    state::{ActorFlags, Vitals},
    status::StatusState,
};

use lifestream_formats::StatusEffect;

/// Selects casting restrictions for the prepared command.
pub(super) enum CastingKind {
    /// Applies Magic restrictions, including the Death Sentence expiry bypass.
    Magic {
        /// Resolved kernel spell identity retained by command preparation.
        attack: u16,
    },
    /// Applies scene-command restrictions after its attack-family substitution.
    SceneAttack {
        /// Actual attack identity retained by command preparation.
        attack: u16,
    },
}

/// Debits live MP after status admission and before target normalization.
///
/// The caller runs this once for a selected command. Death Sentence expiry clears its
/// status before checking the bypass; rejected commands preserve MP.
pub(super) fn admit(
    kind: CastingKind,
    cost: u16,
    flags: &ActorFlags,
    statuses: &mut StatusState,
    vitals: &mut Vitals,
) -> Result<(), PreparationFailure> {
    let (silence_blocks, frog_blocks, death_sentence) = match kind {
        CastingKind::Magic { attack } => (true, attack != 10, attack == 0x36),
        CastingKind::SceneAttack { attack } => (
            attack < 0x60 || (attack >= 0x100 && cost != 0),
            (attack < 0x100 || cost != 0) && attack != 10,
            false,
        ),
    };
    if death_sentence {
        // The unnamed Death Sentence expiry record 0x36 clears its timer status before casting.
        statuses.current.remove(&StatusEffect::DeathSentence);
        return Ok(());
    }
    if flags.free_actions {
        return Ok(());
    }
    if silence_blocks && statuses.current.contains(&StatusEffect::Silence) {
        return Err(PreparationFailure::Silence);
    }
    if frog_blocks && statuses.current.contains(&StatusEffect::Frog) {
        return Err(PreparationFailure::Frog);
    }
    if vitals.mp < cost {
        return Err(PreparationFailure::InsufficientMp {
            required: cost,
            available: vitals.mp,
        });
    }
    vitals.mp -= cost;
    Ok(())
}
