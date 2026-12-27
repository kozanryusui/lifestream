//! Normalizes action recipients using the formation masks and formation relationships.
//!
//! Preparation redirects unavailable selections, filters short-range reachability
//! and freezes recipients. Presence, Death, captivity and cover come from
//! [`FormationMasks`], which [`refresh_masks`] samples at the settled action
//! boundary; flag and status changes made during an action therefore affect
//! targeting once that action ends. Random reduction consumes the scene gameplay stream
//! in AI lane order. Formation construction assigns selection groups.

use crate::{
    combatant::{
        state::{ActorFlags, AiActor, TargetProperties},
        status::StatusState,
        ActorId,
    },
    presentation::completion::PlaybackFinished,
    turn::{clock::TimerHolds, command::ActiveCommand},
};

use bevy::prelude::*;
use lifestream_formats::battle::action::{
    ActionDefinition, AdditionalEffect, Modifier, StatusDefinition, TargetDefinition, TargetScope,
    TargetSelection, TargetSide,
};
use lifestream_formats::StatusEffect;
use rand::{rngs::SmallRng, RngExt};

/// Identifies a selection group independently of depth and cover rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FormationGroup {
    /// Group zero holds the first outer side.
    FirstOuter,
    /// Group one holds the central side.
    #[default]
    Center,
    /// Group two holds the second outer side.
    SecondOuter,
}

/// Retains actor relationships used by targeting and result eligibility.
#[derive(Component, Default)]
pub(crate) struct TargetRelations {
    /// Setup-assigned group, authoritative until actor replacement changes it.
    pub group: FormationGroup,
    /// AI-assigned recipient replacing an unavailable selection; absent until state transfer.
    pub replacement: Option<ActorId>,
    /// Resolution-assigned removal flag, excluding dead-target selection and rewards.
    pub(in crate::mechanics) excluded: bool,
    /// Resolution-assigned flag of a removal that counts as an escape; implies [`Self::excluded`].
    ///
    /// Additional effects 0x12 and 0x1b set it; additional effect 0x11 removes without it.
    pub escaped: bool,
    /// Resolution-assigned flag that suppresses the actor's AI reactions, including death scripts.
    ///
    /// Odin's successful enemy recipients and every enemy recipient of a pursuit
    /// receive it. It persists until the actor leaves [`StatusEffect::Death`].
    pub ignored: bool,
}

/// Retains battle-wide captivity interpretation and the formation masks used by recipient eligibility.
#[derive(Component, Default)]
pub(crate) struct TargetingPolicy {
    /// Action-selected captivity mode from zero through three; zero at formation setup.
    pub captivity_mode: u8,
    /// Lane masks sampled at the last settled action boundary; absent before the first sample.
    pub masks: Option<FormationMasks>,
}

/// Holds actor lane masks sampled at a settled action boundary.
///
/// Bit `n` stands for AI lane `n`. Targeting, TARGET labels and AI script
/// inputs read these masks instead of the live flags and statuses.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FormationMasks {
    /// Lanes with targeting flag `8`.
    pub active: u16,
    /// Lanes whose turns the AI drives.
    pub scripted: u16,
    /// Lanes with Death, or Imprisoned under captivity modes 0 and 3.
    pub unavailable: u16,
    /// Lanes with Petrify.
    pub petrified: u16,
    /// Active enemy lanes behind an active enemy in a nearer row that shares a cover category.
    pub covered: u16,
}

impl FormationMasks {
    /// Samples the masks from live actor flags, statuses and formation properties.
    pub(crate) fn sample<'a>(
        actors: impl Iterator<Item = (usize, &'a ActorFlags, &'a StatusState, &'a TargetProperties)>
            + Clone,
        captivity_mode: u8,
    ) -> Self {
        let mut masks = Self::default();
        for (lane, flags, statuses, _) in actors.clone() {
            let bit = 1u16 << lane;
            if flags.targetable {
                masks.active |= bit;
            }
            if flags.ai_controlled {
                masks.scripted |= bit;
            }
            if statuses.current.contains(&StatusEffect::Death)
                || (matches!(captivity_mode, 0 | 3)
                    && statuses.current.contains(&StatusEffect::Imprisoned))
            {
                masks.unavailable |= bit;
            }
            if statuses.current.contains(&StatusEffect::Petrify) {
                masks.petrified |= bit;
            }
        }
        for (lane, _, _, properties) in actors.clone() {
            let bit = 1u16 << lane;
            if lane < 4 || masks.active & bit == 0 {
                continue;
            }
            let nearer = actors
                .clone()
                .filter(|(earlier, _, _, other)| {
                    *earlier >= 4
                        && masks.active & (1 << *earlier) != 0
                        && other.row < properties.row
                })
                .fold(0u16, |cover, (.., other)| cover | other.cover);
            if nearer & properties.cover != 0 {
                masks.covered |= bit;
            }
        }
        masks
    }

    /// Reports whether `lane` is set in `mask`.
    pub(crate) fn has(mask: u16, lane: usize) -> bool {
        u32::from(mask) & (1u32 << lane.min(31)) != 0
    }
}

/// Samples [`FormationMasks`] in [`FixedUpdate`] at the settled action boundary.
///
/// Runs after status settlement in the frame whose action playback finishes,
/// when actors join the scene, or while no masks exist, and only while no
/// command is active and the scene is unpaused. Script writes between actions
/// therefore take effect after the next action: an enemy that a script makes
/// targetable, such as Hojo's revived arm, becomes targetable after its
/// appear action plays. A refresh that falls due while a command is active or
/// the scene is paused stays `owed` until then.
pub(crate) fn refresh_masks(
    mut owed: Local<bool>,
    mut scenes: Query<(&mut TargetingPolicy, &TimerHolds, &ActiveCommand)>,
    actors: Query<(&AiActor, &ActorFlags, &StatusState, &TargetProperties)>,
    finished: Query<(), Added<PlaybackFinished>>,
    joined: Query<(), Added<AiActor>>,
) {
    let Ok((mut policy, holds, active)) = scenes.single_mut() else {
        return;
    };
    *owed |= policy.masks.is_none() || !finished.is_empty() || !joined.is_empty();
    if holds.paused || !*owed || (active.current.is_some() && policy.masks.is_some()) {
        return;
    }
    let masks = FormationMasks::sample(
        actors.iter().map(|(ai, flags, statuses, properties)| {
            (usize::from(&ai.slot), flags, statuses, properties)
        }),
        policy.captivity_mode,
    );
    policy.masks = Some(masks);
    *owed = false;
}

/// Borrows recipient properties for a preparation or menu pass.
///
/// Presence, Death, captivity and cover come from [`FormationMasks`].
pub(crate) struct TargetActor<'a> {
    /// Scene identity retained by the roster for this actor.
    pub id: &'a ActorId,
    /// Checked AI lane, used for side selection and deterministic traversal.
    pub lane: usize,
    /// The actor holds Confusion now; an owner's Confusion selects at random among its targets.
    pub confused: bool,
    /// The actor holds Manipulate now; Confusion and Manipulate each invert an owner's sides.
    pub manipulated: bool,
    /// Actor-owned selection group, replacement and removal state.
    pub relations: &'a TargetRelations,
}

/// Determines whether the actor belongs to the dead-target eligibility branch.
///
/// An actor that died during the action in playback stays in the living branch
/// until the masks refresh at the end of that action.
fn unavailable(actor: &TargetActor<'_>, policy: &TargetingPolicy) -> bool {
    policy
        .masks
        .as_ref()
        .is_some_and(|masks| FormationMasks::has(masks.unavailable, actor.lane))
}

/// Reports whether the actor carried targeting flag `8` at the last mask refresh.
fn active(actor: &TargetActor<'_>, policy: &TargetingPolicy) -> bool {
    policy
        .masks
        .as_ref()
        .is_some_and(|masks| FormationMasks::has(masks.active, actor.lane))
}

/// Selects an ordinal using `floor(random_byte * recipient_count / 256)`.
fn reduce<'a>(actors: &mut Vec<&'a TargetActor<'a>>, random: &mut SmallRng) {
    if actors.is_empty() {
        return;
    }
    let ordinal = usize::from(random.random::<u8>()) * actors.len() / 256;
    if let Some(actor) = actors.get(ordinal) {
        let selected = *actor;
        actors.clear();
        actors.push(selected);
    }
}

/// Resolves initial recipients with side, depth, replacement and status policy.
///
/// [`StatusDefinition::Captivity`] keeps explicitly requested living recipients
/// after their targeting flag clears, unless they have left the battle.
pub(super) fn normalize(
    owner: &TargetActor<'_>,
    requested: &[ActorId],
    definition: &ActionDefinition,
    actors: &[TargetActor<'_>],
    policy: &TargetingPolicy,
    random: &mut SmallRng,
) -> Vec<ActorId> {
    match &definition.targets {
        TargetDefinition::SelfOnly => return vec![*owner.id],
        TargetDefinition::AllLiving { .. } => {
            return actors
                .iter()
                .filter(|actor| active(actor, policy) && !unavailable(actor, policy))
                .map(|actor| *actor.id)
                .collect();
        }
        TargetDefinition::Selection(_) => {}
    }
    let TargetDefinition::Selection(selection) = &definition.targets else {
        return Vec::new();
    };
    let mut eligible = eligible(definition, actors, policy, Stage::Execution);
    if matches!(definition.statuses, StatusDefinition::Captivity { .. }) {
        // Capture scripts disable their selected recipient before the queued action starts.
        // Keep that living recipient so the stored prisoner and capture placement agree.
        for actor in actors {
            if requested.contains(actor.id)
                && !actor.relations.excluded
                && !unavailable(actor, policy)
                && !eligible.iter().any(|selected| selected.id == actor.id)
            {
                eligible.push(actor);
            }
        }
    }
    let mut redirected = requested.to_vec();
    // Replacement precedes side and range filtering; cover alone does not trigger replacement.
    for id in requested {
        if eligible.iter().any(|actor| actor.id == id) {
            continue;
        }
        if let Some(replacement) = actors
            .iter()
            .find(|actor| actor.id == id)
            .and_then(|actor| actor.relations.replacement.as_ref())
        {
            if !redirected.contains(replacement) {
                redirected.push(*replacement);
            }
        }
    }
    let preferred_party = filter_selection(owner, selection, policy, &mut eligible);
    let mut selected: Vec<_> = eligible
        .iter()
        .cloned()
        .filter(|actor| redirected.contains(actor.id))
        .collect();
    if owner.confused {
        selected = eligible
            .iter()
            .cloned()
            .filter(|actor| (actor.lane < 4) == preferred_party)
            .collect();
        reduce(&mut selected, random);
    }
    // A party actor without a requested recipient selects as if it chose several.
    let multiple = requested.len() > 1 || (requested.is_empty() && owner.lane < 4);
    // A toggleable scope keeps a single requested recipient, even when the group is its default.
    let group = if selection.toggle_scope {
        multiple
    } else {
        matches!(selection.scope, TargetScope::Group)
    };
    // A group scope without toggle also expands an empty selection. The empty
    // selection names no party actor and no outer group, so the expansion
    // selects the center group of the enemy side, whoever acts. A berserk
    // enemy has no requested recipient, so its group attack, such as
    // Earthquake of Land Worm, hits its own side.
    if group && (!selected.is_empty() || !selection.toggle_scope) {
        selected = group_members(&selected, &eligible);
    }
    if selected.is_empty() {
        selected = eligible
            .iter()
            .cloned()
            .filter(|actor| (actor.lane < 4) == preferred_party)
            .collect();
    }
    if !group {
        reduce(&mut selected, random);
    }
    let first = selected
        .iter()
        .any(|actor| actor.relations.group == FormationGroup::FirstOuter);
    let second = selected
        .iter()
        .any(|actor| actor.relations.group == FormationGroup::SecondOuter);
    if first && second {
        let keep = if random.random::<u8>() & 2 == 0 {
            FormationGroup::FirstOuter
        } else {
            FormationGroup::SecondOuter
        };
        selected.retain(|actor| actor.relations.group == keep);
    }
    selected.sort_by_key(|actor| actor.lane);
    selected.into_iter().map(|actor| *actor.id).collect()
}

/// Projects player-selectable actors without consuming gameplay randomness or freezing recipients.
///
/// Selection uses the formation masks, row, cover and captivity rules; party
/// members with Death stay selectable ([`Stage::Menu`]). Preferred-side actors
/// appear first. With the party preferred, a party owner comes first and the
/// party lanes follow it in wrapping order (owner + 1, owner + 2, ... modulo 4),
/// so the cursor starts on the acting character; other actors keep lane order.
/// Admission and action preparation still check the selection against their
/// current combat state.
pub(crate) fn choices(
    owner: &TargetActor<'_>,
    definition: &ActionDefinition,
    actors: &[TargetActor<'_>],
    policy: &TargetingPolicy,
) -> Vec<ActorId> {
    match &definition.targets {
        TargetDefinition::SelfOnly => vec![*owner.id],
        TargetDefinition::AllLiving { .. } => actors
            .iter()
            .filter(|actor| active(actor, policy) && !unavailable(actor, policy))
            .map(|actor| *actor.id)
            .collect(),
        TargetDefinition::Selection(selection) => {
            let mut eligible = eligible(definition, actors, policy, Stage::Menu);
            let preferred = filter_selection(owner, selection, policy, &mut eligible);
            // A party lane counts from the owner's lane; enemy lanes keep their
            // order, as does a party seen by a controlled enemy.
            let start = if preferred && owner.lane < 4 {
                owner.lane
            } else {
                0
            };
            eligible.sort_by_key(|actor| {
                let order = if actor.lane < 4 {
                    (actor.lane + 4 - start) % 4
                } else {
                    actor.lane
                };
                ((actor.lane < 4) != preferred, order)
            });
            eligible.into_iter().map(|actor| *actor.id).collect()
        }
    }
}

/// Projects a focused actor's eligible group without consuming gameplay randomness.
///
/// Returned identities follow AI lane order. Preparation repeats eligibility
/// checks and retains its status-dependent random reduction rules.
pub(crate) fn group_choices(
    owner: &TargetActor<'_>,
    focus: &ActorId,
    definition: &ActionDefinition,
    actors: &[TargetActor<'_>],
    policy: &TargetingPolicy,
) -> Vec<ActorId> {
    let TargetDefinition::Selection(selection) = &definition.targets else {
        return choices(owner, definition, actors, policy);
    };
    let mut eligible = eligible(definition, actors, policy, Stage::Menu);
    filter_selection(owner, selection, policy, &mut eligible);
    let selected: Vec<_> = eligible
        .iter()
        .cloned()
        .filter(|actor| actor.id == focus)
        .collect();
    if selected.is_empty() {
        return Vec::new();
    }
    let mut group = group_members(&selected, &eligible);
    group.sort_by_key(|actor| actor.lane);
    group.into_iter().map(|actor| *actor.id).collect()
}

/// Selects eligible actors on the chosen side and formation groups.
///
/// Returned references borrow the supplied actor records for their lifetime.
fn group_members<'actor>(
    selected: &[&'actor TargetActor<'actor>],
    eligible: &[&'actor TargetActor<'actor>],
) -> Vec<&'actor TargetActor<'actor>> {
    let party = selected.iter().any(|actor| actor.lane < 4);
    let first = selected
        .iter()
        .any(|actor| actor.relations.group == FormationGroup::FirstOuter);
    let second = selected
        .iter()
        .any(|actor| actor.relations.group == FormationGroup::SecondOuter);
    eligible
        .iter()
        .cloned()
        .filter(|actor| {
            (actor.lane < 4) == party
                && (first || actor.relations.group != FormationGroup::FirstOuter)
                && (second || actor.relations.group != FormationGroup::SecondOuter)
        })
        .collect()
}

/// Selects when a recipient list is built.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The command menu offers recipients: party members with Death stay
    /// selectable for every action, so W-Item can queue a revival and a
    /// healing item for the same member.
    Menu,
    /// The action resolves: party members with Death take part only in the
    /// dead recipient branch.
    Execution,
}

/// Selects actors eligible for the definition's living or dead recipient branch.
fn eligible<'a>(
    definition: &ActionDefinition,
    actors: &'a [TargetActor<'a>],
    policy: &TargetingPolicy,
    stage: Stage,
) -> Vec<&'a TargetActor<'a>> {
    let retain_dead = definition.damage.modifiers.iter().any(|modifier| {
        matches!(
            modifier,
            Modifier::OnlyOnDeadTargets | Modifier::DontRetargetIfDead
        )
    });
    // Additional effect 0x1d also selects dead and captured actors.
    let captive = definition
        .additional
        .as_ref()
        .is_some_and(|additional| matches!(additional, AdditionalEffect::ReachCaptives));
    actors
        .iter()
        .filter(|actor| {
            let dead = unavailable(actor, policy);
            (active(actor, policy) && (stage == Stage::Menu || actor.lane >= 4 || !dead))
                || ((retain_dead || captive) && dead && !actor.relations.excluded)
        })
        .collect()
}

/// Applies forced-side and short-range restrictions and reports the preferred party side.
fn filter_selection<'a>(
    owner: &TargetActor<'_>,
    selection: &TargetSelection,
    policy: &TargetingPolicy,
    eligible: &mut Vec<&'a TargetActor<'a>>,
) -> bool {
    let inverted = owner.confused != owner.manipulated;
    let opponents = matches!(selection.side, TargetSide::Opponents) != inverted;
    let preferred_party = (owner.lane < 4) != opponents;
    if selection.forced_side {
        eligible.retain(|actor| (actor.lane < 4) == preferred_party);
    } else if selection.short_range {
        let covered = policy.masks.as_ref().map_or(0, |masks| masks.covered);
        eligible.retain(|actor| {
            active(actor, policy) && (actor.lane < 4 || !FormationMasks::has(covered, actor.lane))
        });
    }
    preferred_party
}
