//! Retains ordered battle results and their resource/status snapshots.
//!
//! Fixed resolution commits actor state and appends immutable actions to the
//! scene outbox. Playback consumes groups and reveals hits by identity. Repeated
//! recipients retain separate hit identities; teardown drops pending results.

use super::{DiceFace, PreparationFailure};
use crate::combatant::{state::Vitals, status::StatusSet, ActorId};

use bevy::prelude::*;
use lifestream_formats::battle::action::{ActionDefinition, Formula};
use std::{
    collections::VecDeque,
    fmt::{self, Display, Formatter},
};

/// Identifies an action within its battle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ActionId {
    /// Resolution-assigned monotonic action ordinal, starting at zero.
    pub sequence: u64,
}

/// Identifies a reveal independently of its recipient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResultId {
    /// Parent action identity retained throughout playback.
    pub action: ActionId,
    /// Zero-based visual group ordinal within the action.
    pub group: usize,
    /// Zero-based hit ordinal within the group; repeated recipients remain distinct.
    pub hit: usize,
}

/// Retains resource and status values at an ordered hit boundary.
#[derive(Clone, Debug)]
pub(crate) struct ActorSnapshot {
    /// Actor-owned HP/MP points and maxima at this boundary.
    pub vitals: Vitals,
    /// Actor-owned combat statuses at this boundary.
    pub statuses: StatusSet,
    /// Party Limit units at this boundary, from zero through 255; absent for enemies.
    pub limit: Option<u8>,
}

/// Selects the resource represented by an amount result.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ResourceKind {
    /// Supplies hit points.
    Hp,
    /// Supplies magic points.
    Mp,
}

/// Selects the display produced by an ordered recipient result.
#[derive(Clone, Debug)]
pub(crate) enum HitOutcome {
    /// Displays failed eligibility or accuracy.
    Miss,
    /// Suppresses the numeric display for the successful hit.
    NoNumber,
    /// Displays resource points after caps and elemental modifiers.
    Amount {
        /// Computed points before clamping to the recipient's remaining resource.
        points: u32,
        /// Resource selected by the action.
        resource: ResourceKind,
        /// Healing direction after elemental absorption.
        healing: bool,
        /// Critical presentation decision for this result.
        critical: bool,
    },
    /// Displays an elemental instant-Death result.
    Death,
    /// Displays elemental restoration of both resources to their maxima.
    FullRestoration,
    /// Sends the hit to a later reflected group without changing the recipient.
    ///
    /// Only the recipient's [`Reflect`](lifestream_formats::StatusEffect::Reflect) bounce count or status changes.
    Reflected,
}

/// Selects the actor response retained by an ordered hit.
#[derive(Clone, Debug)]
pub(crate) enum ActorReaction {
    /// Starts the Cover response with the original recipient's placement binding.
    Cover {
        /// Resolution-owned protected actor identity, authoritative for this response.
        protected: ActorId,
    },
    /// Restarts the recipient's requested idle presentation after revival.
    Idle,
    /// Retains the current actor pose for selector 0x33.
    KeepPose,
    /// Displays an acting-actor transfer and requests disappearance if that enemy died.
    Transfer,
    /// Keeps the pose of an enemy that Odin's Steel Bladed Sword splits, without a disappearance.
    ///
    /// The effect hides the recipient after capturing its image; a canceled
    /// action hides a dead recipient at once.
    Split,
    /// Starts a recipient reaction stream when its cue arrives.
    Stream {
        /// Resolution-selected actor action-stream index.
        selector: u8,
    },
}

/// Selects the defense mesh shown when a recipient's result is revealed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefenseShield {
    /// Shows `JO_BA` after Barrier halves a physical amount.
    Barrier,
    /// Shows `JO_MBA` after Magic Barrier halves a magical amount.
    MagicBarrier,
    /// Shows `JO_RIF` when the recipient reflects the hit.
    Reflect,
}

/// Retains recipient presentation choices until delivery.
#[derive(Clone, Debug)]
pub(crate) struct HitPresentation {
    /// Resolution-selected actor response; AI hurt-selector changes rebind its
    /// stream until playback starts.
    pub reaction: ActorReaction,
    /// Definition-selected sound identifier; absence suppresses sound.
    pub sound: Option<u16>,
    /// Definition-selected common impact identifier; absence suppresses the impact.
    pub impact: Option<u8>,
    /// Resolution-selected defense mesh; absence shows none.
    pub shield: Option<DefenseShield>,
}

/// Retains a battle text entry that a hit announces when it is revealed.
#[derive(Clone, Debug)]
pub(crate) struct ResultMessage {
    /// Kernel battle text entry (section 16) or a check announcement.
    pub entry: usize,
    /// Values replacing the entry's `0xffff` placeholders in order.
    pub parameters: Vec<u32>,
    /// Display duration in battle frames; absence uses the saved message speed.
    pub duration: Option<u16>,
    /// Battle frames the message waits as the first queued message before it shows.
    ///
    /// Sense sets `0x20 - 1` on its first text; other texts show at once.
    pub delay: u16,
    /// Plays the centered sound `0x2d7` when the message starts to show.
    ///
    /// Sense sets it on each recipient's name and level line.
    pub sound: bool,
}

impl ResultMessage {
    /// Announces a pending victory reward with the attack ID as its parameter.
    pub(crate) const SKILL_CHECK: usize = 0x100;
    /// Announces a successful theft with the extension item ID as its parameter.
    pub(crate) const STOLEN_CHECK: usize = 0x101;
    /// Names the check item earned from a Morph kill.
    pub(crate) const MORPH_CHECK: usize = 0x102;
}

/// Retains a hit's identity, display and authoritative boundary snapshots.
#[derive(Clone, Debug)]
pub(crate) struct HitResult {
    /// Resolution identity used by actor cues and playback reveals.
    pub id: ResultId,
    /// Recipient identity retained even when later hits use the same actor.
    pub target: ActorId,
    /// Display choice frozen by resolution.
    pub outcome: HitOutcome,
    /// Recipient animation, sound and impact choices frozen before AI reactions.
    pub presentation: HitPresentation,
    /// Successful amount or status transition retained for per-actor reaction aggregation.
    pub secondary_reaction: bool,
    /// Steal or Sense messages announced in order when the hit is revealed.
    pub messages: Vec<ResultMessage>,
    /// Live values before this ordered hit applies changes.
    pub before: ActorSnapshot,
    /// Live values after status and resource application.
    pub after: ActorSnapshot,
    /// Starts the recipient's Death-qualified disappearance when the hit is delivered.
    ///
    /// Resolution sets it on the last hit of the action against each recipient
    /// that is dead after it, so a recipient killed by an early hit of a multi-hit
    /// action keeps reacting to the later hits and disappears at its last one.
    /// Earlier hits against that recipient keep it clear. Resolution also clears
    /// it on every hit against an enemy that a later pass of the same command or
    /// a later reel strike hits again. The recipient's death entry clears it on
    /// every pending hit against the recipient when the death script queues an
    /// action or the recipient is death immune; that script
    /// then owns the death presentation.
    pub final_death: bool,
}

/// Retains an ordered set of hits for a playback segment.
#[derive(Debug)]
pub(crate) struct VisualGroup {
    /// Resolution-selected delivery policy retained throughout playback.
    pub kind: VisualGroupKind,
    /// Hits in execution order, including repeated recipient identities.
    pub hits: Vec<HitResult>,
}

/// Selects the trigger that delivers a visual group's results.
#[derive(Debug)]
pub(crate) enum VisualGroupKind {
    /// Receives cues from the source animation and effect program.
    Primary,
    /// Delivers results after preceding groups and the source animation finish.
    AfterAction,
    /// Replays the action's effect from a reflecting recipient after the preceding groups finish.
    Reflected {
        /// Resolution-selected reflecting actor that sends this group's hits.
        source: ActorId,
    },
}

/// Selects how a failed or effectless action presents itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FailurePresentation {
    /// Plays this acting stream; its self result is delivered after the stream.
    ///
    /// Failed party casting uses 0x38 for Magic, 0x36 for Summon, 0x37 for Enemy
    /// Skill, 0x35 for Limit and 3 for other commands; a row change uses 4 into
    /// the back row and 3 into the front row.
    Stream(u8),
    /// Plays no stream, camera or label and only shows the self result's messages.
    ///
    /// A failed enemy action uses it; without MP the message is battle text `0x5c`.
    Silent,
}

/// Retains mechanics and playback groups after successful action resolution.
#[derive(Debug)]
pub(crate) struct ActionResult {
    /// Preparation-rolled pip counts in draw order, retained until playback retires; empty outside [`Formula::Dice`].
    pub dice: Vec<DiceFace>,
    /// Prepared definition retained for actor, effect, camera and sound playback.
    pub definition: ActionDefinition,
    /// Kernel attack whose name the action label shows in place of the command's name, latched at preparation.
    pub label: Option<u16>,
    /// Visual groups in execution order, retaining reflection and repeat boundaries.
    pub groups: Vec<VisualGroup>,
    /// Result texts that queue when the action's playback starts and show while it plays.
    ///
    /// Sense fills it: the original queues these texts before the action's
    /// visual, while hit texts follow it.
    pub leading: Vec<ResultMessage>,
    /// Presentation that replaces the command's stream and effect when the action fails.
    ///
    /// The action has a no-op self result carrying any failure message.
    pub failure: Option<FailurePresentation>,
    /// Long Range let the acting party actor reach a recipient in a row past 15; the
    /// actor then plays its group stream.
    pub ranged: bool,
    /// Second action of the same command, prepared after this action's playback completes.
    pub follow_up: Option<FollowUp>,
    /// Recipients that leave the battle through this action.
    ///
    /// Resolution fills it when the action is resolved. Playback reads it
    /// instead of the live removal flag, which only rule code may read.
    pub removed: Vec<ActorId>,
}

/// Requests a second attack that continues the current command.
#[derive(Clone, Debug)]
pub(crate) struct FollowUp {
    /// Kernel attack identity of the second action.
    pub attack: u16,
    /// Recipients chosen when the first action resolved, in lane order; empty selects the actor itself.
    pub targets: Vec<ActorId>,
    /// Marks a pursuit, whose enemy recipients take no AI reactions until revived.
    pub quiet: bool,
    /// Continues a summon: the second action keeps the summon's stream and effect family.
    pub summon: bool,
    /// Discards the first action before presentation; the command continues
    /// with the second action at once.
    ///
    /// Odin's Steel Bladed Sword sets it when no recipient succumbs: the
    /// original rewinds the queued visual and its target rows and casts only
    /// Gunge Lance.
    pub replaces: bool,
}

/// Reports command preparation or a mechanic awaiting its execution owner.
#[derive(Debug)]
pub(crate) enum ResolutionFailure {
    /// Retains the command's preparation failure.
    Preparation(
        /// Preparation-owned reason for missing mechanics or recipients.
        PreparationFailure,
    ),
    /// Reports a roster actor absent at resolution.
    MissingActor,
    /// Reports a zero maximum or a current resource outside its maximum.
    ResourceMaximum,
    /// Reports missing catalog data required by weapon-materia power.
    Materia,
    /// Reports a formula requiring contextual mechanics.
    Formula(
        /// Definition-selected amount rule.
        Formula,
    ),
    /// Reports a definition additional effect awaiting its phase owner.
    Additional(
        /// Numeric mechanical selector from the definition.
        u8,
    ),
    /// Reports a party hurt selector outside the supported mapping.
    HurtAction(
        /// Definition-owned selector awaiting an action-stream mapping.
        u8,
    ),
    /// Reports reflection chains that exceed the resolver's pass bound.
    Reflect,
}

impl Display for ResolutionFailure {
    /// Describes the missing actor, preparation outcome or unsupported mechanic.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Preparation(failure) => {
                write!(formatter, "action preparation failed: {failure}")
            }
            Self::MissingActor => write!(formatter, "action actor is absent"),
            Self::ResourceMaximum => write!(
                formatter,
                "power calculation requires a positive resource maximum and an in-range amount"
            ),
            Self::Materia => write!(
                formatter,
                "weapon-materia power requires its catalog definition"
            ),
            Self::Formula(formula) => write!(
                formatter,
                "formula {formula:?} requires contextual mechanics"
            ),
            Self::Additional(selector) => write!(
                formatter,
                "additional effect {selector:#04x} requires its phase owner"
            ),
            Self::HurtAction(selector) => write!(
                formatter,
                "party hurt selector {selector:#04x} requires an action-stream mapping"
            ),
            Self::Reflect => write!(formatter, "Reflect chain exceeds its pass bound"),
        }
    }
}

/// Retains the resolution outcome associated with accepted command work.
#[derive(Debug)]
pub(crate) struct ResolvedAction {
    /// Resolution-assigned identity, unique within the battle.
    pub id: ActionId,
    /// Acting actor retained for playback and reaction scheduling.
    pub actor: ActorId,
    /// Ordered results or an explicit execution failure.
    ///
    /// Death entry changes the results by deferring hit disappearances, and
    /// [`ResolvedActions::rebind_reactions`] by replacing reaction streams.
    pub outcome: Result<ActionResult, ResolutionFailure>,
}

/// Owns unresolved playback work until consumption or scene teardown.
#[derive(Component, Default)]
pub(crate) struct ResolvedActions {
    /// Next action ordinal, advanced with checked arithmetic before actor mutation.
    pub next_sequence: u64,
    /// Resolution-produced actions retained in execution order for playback.
    pub pending: VecDeque<ResolvedAction>,
}

impl ResolvedActions {
    /// Replaces reaction stream `old` with `new` in the pending results of `target`.
    ///
    /// Runs when an AI script changes the target's hurt selector, AI field
    /// `0x11`. Results of actions that have not started playback then show the
    /// new stream; a playing action keeps its streams. Every reaction stream equal
    /// to `old` changes, not only hurt responses. In formation 469 the Midgar
    /// Zolom's counter changes its hurt selector from 1 to 6 on the first hit
    /// after its idle selector changed, so that hit already shows stream 6.
    pub(crate) fn rebind_reactions(&mut self, target: &ActorId, old: u8, new: u8) {
        let hits = self
            .pending
            .iter_mut()
            .filter_map(|action| action.outcome.as_mut().ok())
            .flat_map(|result| result.groups.iter_mut())
            .flat_map(|group| group.hits.iter_mut())
            .filter(|hit| hit.target == *target);
        for hit in hits {
            if let ActorReaction::Stream { selector } = &mut hit.presentation.reaction {
                if *selector == old {
                    *selector = new;
                }
            }
        }
    }
}
