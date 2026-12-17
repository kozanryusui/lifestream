//! Retains recipient groups and targeting modes for fixed menu selection.
//!
//! Projection owns eligibility and group membership until the next fixed tick.
//! Input retains a focus actor and mode; admission and preparation recheck them.
//! Rendering uses the selected group's identities for target indicators.
//!
//! # Directional selection
//!
//! A direction press in individual mode moves the recipient to the nearest
//! selectable actor on screen in that direction. Positions are the latched
//! projected positions in high-resolution screen pixels, X right and Y down.
//! With `d = candidate - current`, a candidate qualifies when:
//!
//! | Direction | Condition |
//! | --- | --- |
//! | Up | `abs(d.y) >= abs(d.x)` and `d.y <= 0` |
//! | Right | `abs(d.x) >= abs(d.y)` and `d.x >= 0` |
//! | Down | `abs(d.y) >= abs(d.x)` and `d.y >= 0` |
//! | Left | `abs(d.x) >= abs(d.y)` and `d.x <= 0` |
//! | Diagonals | Both axis signs match, for example `d.x >= 0` and `d.y <= 0` for up-right |
//!
//! The qualifying candidate with the smallest `(abs(d.x) + abs(d.y)) / 2`
//! wins; ties keep the lowest actor identity. Without a candidate the
//! recipient stays.
//!
//! # Group selection
//!
//! In group mode Left and Right move between whole groups as [`GroupMoves`]
//! states; Up and Down do nothing.

use crate::{action::target::FormationGroup, combatant::ActorId};

use bevy::math::IVec2;
use lifestream_formats::battle::action::TargetScope;

/// Supplies recipient identities and group-mode availability for the focused action.
pub(crate) struct TargetChoices {
    /// Projection-owned selectable actors, preferred side first; the first actor
    /// is the initial recipient ([`choices`](crate::action::target::choices) gives the order).
    pub actors: Vec<ActorId>,
    /// Projection-owned eligible groups keyed by their focused actor identity.
    pub groups: Vec<TargetGroup>,
    /// Action-selected initial mode; All availability selects group mode.
    pub default_scope: TargetScope,
    /// Action-owned permission to switch between individual and group modes.
    pub toggle_scope: bool,
    /// Group movement that the action's targeting and the formation layout select.
    pub moves: GroupMoves,
}

impl Default for TargetChoices {
    /// Supplies empty individual selection until projection has an action definition.
    fn default() -> Self {
        Self {
            actors: Vec::new(),
            groups: Vec::new(),
            default_scope: TargetScope::Individual,
            toggle_scope: false,
            moves: GroupMoves::Fixed,
        }
    }
}

/// Associates a focused actor with its eligible group recipients.
pub(crate) struct TargetGroup {
    /// Projection-owned actor identity used to navigate among target groups.
    pub focus: ActorId,
    /// Projection-owned recipient identities in AI lane order, including the focus actor.
    pub actors: Vec<ActorId>,
    /// Side and formation group of the focus actor, which identify the group in group movement.
    pub key: GroupKey,
}

/// Identifies a recipient group by its side and formation group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroupKey {
    /// The group holds party members.
    pub party: bool,
    /// Formation group of the group's actors.
    pub formation: FormationGroup,
}

/// Selects how Left and Right move between recipient groups in group mode.
///
/// Up and Down never move a group. A move to a group without eligible actors
/// keeps the current group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GroupMoves {
    /// The action selects every actor; directions do nothing and make no sound.
    All,
    /// The group stays; Left and Right still play the cursor sound.
    Fixed,
    /// Either direction switches between the party and the enemies.
    ///
    /// Normal, preemptive, back attack and forced front-row layouts. The original
    /// also switches when the other side has no eligible actor; the menu keeps the
    /// group instead, because that side has no group to show.
    Sides,
    /// Right cycles first outer, second outer, center; Left cycles the reverse.
    ///
    /// Side attack layouts `3`, `5`, `6` and `7`: the party fills the outer groups.
    SideAttack,
    /// Right cycles first outer, center, second outer; Left cycles the reverse.
    ///
    /// Pincer layout `4`: the enemies fill the outer groups.
    Pincer,
    /// Either direction swaps the first and second outer group of the current side.
    ///
    /// Side-restricted actions in a side attack or pincer layout.
    Outer,
}

impl GroupMoves {
    /// Returns the focus actor of the group that a horizontal move from `current` selects.
    ///
    /// `right` is true for Right and false for Left. Returns `None` when the
    /// group stays.
    pub(crate) fn step(
        &self,
        current: &GroupKey,
        right: bool,
        groups: &[TargetGroup],
    ) -> Option<ActorId> {
        let find = |formation: FormationGroup| {
            groups
                .iter()
                .find(|group| group.key.formation == formation)
                .map(|group| group.focus)
        };
        let (first, center, second) = (
            FormationGroup::FirstOuter,
            FormationGroup::Center,
            FormationGroup::SecondOuter,
        );
        match self {
            Self::All | Self::Fixed => None,
            Self::Sides => groups
                .iter()
                .find(|group| group.key.party != current.party)
                .map(|group| group.focus),
            Self::SideAttack => find(match (current.formation, right) {
                (FormationGroup::FirstOuter, true) | (FormationGroup::Center, false) => second,
                (FormationGroup::SecondOuter, true) | (FormationGroup::FirstOuter, false) => center,
                (FormationGroup::Center, true) | (FormationGroup::SecondOuter, false) => first,
            }),
            Self::Pincer => find(match (current.formation, right) {
                (FormationGroup::FirstOuter, true) | (FormationGroup::SecondOuter, false) => center,
                (FormationGroup::Center, true) | (FormationGroup::FirstOuter, false) => second,
                (FormationGroup::SecondOuter, true) | (FormationGroup::Center, false) => first,
            }),
            Self::Outer => {
                let other = match current.formation {
                    FormationGroup::FirstOuter => second,
                    FormationGroup::SecondOuter => first,
                    FormationGroup::Center => return None,
                };
                groups
                    .iter()
                    .find(|group| group.key.party == current.party && group.key.formation == other)
                    .map(|group| group.focus)
            }
        }
    }
}

/// Selects the screen direction of a recipient move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetDirection {
    /// Up alone.
    Up,
    /// Up and Right together.
    UpRight,
    /// Right alone.
    Right,
    /// Down and Right together.
    DownRight,
    /// Down alone.
    Down,
    /// Down and Left together.
    DownLeft,
    /// Left alone.
    Left,
    /// Up and Left together.
    UpLeft,
}

impl TargetDirection {
    /// Returns the direction of the pressed buttons, or `None` for no press or
    /// opposite buttons together.
    pub(crate) fn from_buttons(up: bool, down: bool, left: bool, right: bool) -> Option<Self> {
        match (up, down, left, right) {
            (true, false, false, false) => Some(Self::Up),
            (true, false, false, true) => Some(Self::UpRight),
            (false, false, false, true) => Some(Self::Right),
            (false, true, false, true) => Some(Self::DownRight),
            (false, true, false, false) => Some(Self::Down),
            (false, true, true, false) => Some(Self::DownLeft),
            (false, false, true, false) => Some(Self::Left),
            (true, false, true, false) => Some(Self::UpLeft),
            _ => None,
        }
    }

    /// Returns whether a candidate at `delta` from the current recipient lies in this direction.
    fn accepts(&self, delta: IVec2) -> bool {
        let horizontal = delta.x.abs() >= delta.y.abs();
        let vertical = delta.y.abs() >= delta.x.abs();
        match self {
            Self::Up => vertical && delta.y <= 0,
            Self::UpRight => delta.y <= 0 && delta.x >= 0,
            Self::Right => horizontal && delta.x >= 0,
            Self::DownRight => delta.y >= 0 && delta.x >= 0,
            Self::Down => vertical && delta.y >= 0,
            Self::DownLeft => delta.y >= 0 && delta.x <= 0,
            Self::Left => horizontal && delta.x <= 0,
            Self::UpLeft => delta.y <= 0 && delta.x <= 0,
        }
    }
}

/// Returns the nearest selectable actor from `current` in `direction`.
///
/// `positions` holds the latched screen positions; actors without a position
/// cannot be chosen, and a current recipient without a position stays. The
/// module documentation states the rule.
pub(crate) fn directional_target(
    current: &ActorId,
    selectable: &[ActorId],
    positions: &[(ActorId, IVec2)],
    direction: &TargetDirection,
) -> Option<ActorId> {
    let position_of = |actor: &ActorId| {
        positions
            .iter()
            .find(|(id, _)| id == actor)
            .map(|(_, position)| *position)
    };
    let origin = position_of(current)?;
    let mut candidates = selectable
        .iter()
        .filter(|actor| *actor != current)
        .filter_map(|actor| Some((actor, position_of(actor)? - origin)))
        .filter(|(_, delta)| direction.accepts(*delta))
        .collect::<Vec<_>>();
    candidates.sort_by_key(|(left, _)| *left);
    let mut best: Option<(&ActorId, i32)> = None;
    for (actor, delta) in candidates {
        let distance = (delta.x.abs() + delta.y.abs()) / 2;
        if best.is_none_or(|(_, nearest)| distance < nearest) {
            best = Some((actor, distance));
        }
    }
    best.map(|(actor, _)| *actor)
}
