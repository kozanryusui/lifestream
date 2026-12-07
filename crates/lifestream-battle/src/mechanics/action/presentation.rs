//! Freezes recipient animation, sound and impact choices during resolution.
//!
//! Resolution supplies pre-hit statuses and the actor's hurt selector before AI
//! reactions run. Results retain these choices until their presentation cue.

use super::{
    hit::HitApplication,
    result::{
        ActorReaction, ActorSnapshot, DefenseShield, HitOutcome, HitPresentation, ResolutionFailure,
    },
};
use crate::{actor::pose::HurtAction, ai::status::ScriptScratch, combatant::ActorSource};

use lifestream_formats::{
    battle::action::{ActionDefinition, AdditionalEffect, StatLane},
    StatusEffect,
};

/// Party hurt-selector mapping in action-stream units, indexed by definition selectors 0 through 7.
const PARTY_HURT_STREAMS: [u8; 8] = [0x05, 0x06, 0x07, 0x12, 0x0f, 0, 0, 0];

/// Holds the recipient's reaction streams chosen before resolution mutates actors.
#[derive(Clone, Copy)]
pub(super) struct HurtStreams {
    /// Stream for a damaging hit, in action-stream units.
    ordinary: u8,
    /// Stream for a miss or a hit without a hurt response, from AI field `0x56`;
    /// party members start with 8 and enemies with 2.
    initial: u8,
    /// Definition-owned selector `0x1d` suppresses successful-hit reaction motion.
    captivity: bool,
    /// Definition-owned selectors `0x11` (Eat) and `0x12` (Blown Away) play the
    /// ordinary stream on success; party stream `0x12` slides the member away and hides it.
    removal: bool,
}

/// Selects the recipient's ordinary and initial reaction streams before resolution mutates actors.
pub(super) fn prepare(
    source: &ActorSource,
    definition: &ActionDefinition,
    (hurt, scratch): (&HurtAction, Option<&ScriptScratch>),
) -> Result<HurtStreams, ResolutionFailure> {
    let enemy = matches!(source, ActorSource::Enemy { .. });
    let initial = scratch.map_or_else(
        || ScriptScratch::initial(enemy).miss_reaction,
        |scratch| scratch.miss_reaction,
    );
    let ordinary = if matches!(source, ActorSource::Party { .. }) {
        match definition.presentation.hurt_action {
            Some(selector) => PARTY_HURT_STREAMS
                .get(usize::from(selector))
                .cloned()
                .ok_or(ResolutionFailure::HurtAction(selector))?,
            None => 0x05,
        }
    } else {
        hurt.selector
    };
    Ok(HurtStreams {
        ordinary,
        initial,
        captivity: definition
            .additional
            .as_ref()
            .is_some_and(|additional| matches!(additional, AdditionalEffect::ReachCaptives)),
        removal: definition.additional.as_ref().is_some_and(|additional| {
            matches!(
                additional,
                AdditionalEffect::RemoveParty | AdditionalEffect::RemoveAny
            )
        }),
    })
}

/// Retains hit choices from pre-hit status, definition and final calculation decisions.
pub(super) fn select(
    source: &ActorSource,
    definition: &ActionDefinition,
    streams: &HurtStreams,
    acting_enemy: bool,
    before: &ActorSnapshot,
    application: &HitApplication,
) -> HitPresentation {
    let enemy = matches!(source, ActorSource::Enemy { .. });
    let initial = if definition.damage.power == 0 {
        ActorReaction::KeepPose
    } else {
        ActorReaction::Stream {
            selector: streams.initial,
        }
    };
    let hurt = if before.statuses.contains(&StatusEffect::Stop) {
        // The original hurt selector checks status bit 0x400 before Frog's 0x800.
        0x30
    } else if before.statuses.contains(&StatusEffect::Frog) {
        0x05
    } else {
        streams.ordinary
    };
    let mut reaction = match &application.outcome {
        HitOutcome::Miss => initial,
        // A removal selects the ordinary stream without the Stop or Frog check.
        HitOutcome::NoNumber if !application.hurt_response && streams.removal => {
            ActorReaction::Stream {
                selector: streams.ordinary,
            }
        }
        HitOutcome::NoNumber if !application.hurt_response => initial,
        HitOutcome::Amount {
            points, healing, ..
        } if *healing || *points == 0 => ActorReaction::KeepPose,
        HitOutcome::FullRestoration => ActorReaction::KeepPose,
        _ => ActorReaction::Stream { selector: hurt },
    };
    if !matches!(application.outcome, HitOutcome::Miss) && application.status_death_changed {
        if !before.statuses.contains(&StatusEffect::Death) {
            reaction = ActorReaction::Stream { selector: hurt };
        } else if enemy {
            reaction = ActorReaction::Stream { selector: 0x39 };
        }
    }
    // Selector 0x1d sets reaction 0x33 after successful eligibility; the capture stream owns motion.
    if (streams.captivity && !matches!(application.outcome, HitOutcome::Miss))
        || matches!(reaction, ActorReaction::Stream { selector: 0x33 })
    {
        reaction = ActorReaction::KeepPose;
    }
    if enemy
        && application.after.statuses.contains(&StatusEffect::Death)
        && !matches!(application.outcome, HitOutcome::Miss)
        && definition
            .additional
            .as_ref()
            .is_some_and(|additional| matches!(additional, AdditionalEffect::OdinSword))
    {
        // Odin suppresses death scripts and reactions. A split recipient has no
        // disappearance: the effect hides it after capturing its image.
        reaction = ActorReaction::Split;
    }
    let sound = match &application.outcome {
        HitOutcome::Miss if acting_enemy && definition.presentation.sounds[2].is_some() => Some(5),
        HitOutcome::Miss => definition.presentation.sounds[2],
        HitOutcome::Amount { critical: true, .. } => definition.presentation.sounds[1],
        _ => definition.presentation.sounds[0],
    };
    let impact = match application.outcome {
        HitOutcome::Miss | HitOutcome::NoNumber => None,
        _ => definition.presentation.impact,
    };
    let shield = application.shielded.then_some({
        if matches!(definition.damage.calculation.lane, StatLane::Physical) {
            DefenseShield::Barrier
        } else {
            DefenseShield::MagicBarrier
        }
    });
    HitPresentation {
        reaction,
        sound,
        impact,
        shield,
    }
}
