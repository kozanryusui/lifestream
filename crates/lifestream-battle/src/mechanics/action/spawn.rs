//! Assigns formation selection groups before fixed command execution.
//!
//! Construction reads the prepared layout and actor lanes. It installs actor
//! relationships and battle-wide captivity policy, then timer construction
//! consumes the remaining formation preparation inputs.

use super::{
    lucky::LuckySevens,
    mime::MimicHistory,
    reaction::ReactionQueue,
    result::ResolvedActions,
    target::{FormationGroup, TargetRelations, TargetingPolicy},
};
use crate::{
    catalog::FormationId,
    combatant::state::{ActorFlags, AiActor},
    turn::PreparedTurns,
};

use bevy::prelude::*;
use lifestream_formats::BattleLayout;

/// Installs groups on scene root `root` during scene construction in [`Last`].
///
/// It runs after combat registration and before timer construction, which
/// consumes the same [`PreparedTurns`].
pub(crate) fn spawn(
    InRef((root, prepared)): InRef<(Entity, PreparedTurns)>,
    mut commands: Commands,
    mut actors: Query<(Entity, &AiActor, &Transform, &mut ActorFlags)>,
) {
    let root = *root;
    commands.entity(root).insert((
        TargetingPolicy::default(),
        ResolvedActions::default(),
        ReactionQueue::default(),
        MimicHistory::default(),
        LuckySevens::default(),
    ));
    for (entity, ai, home, mut flags) in &mut actors {
        let relations = relate(
            &prepared.layout,
            &prepared.formation,
            usize::from(&ai.slot),
            home,
            &mut flags,
        );
        commands.entity(entity).insert(relations);
    }
}

/// Selects an actor's formation group and updates its side and facing flags.
///
/// [`ActorFlags::second_outer_group`] and [`ActorFlags::facing`] follow the
/// selected group. Party actors in a back attack toggle [`ActorFlags::back_row`];
/// other layouts except the normal and preemptive layouts clear it. `home` is the Bevy battle world pose.
pub(crate) fn relate(
    layout: &BattleLayout,
    formation: &FormationId,
    lane: usize,
    home: &Transform,
    flags: &mut ActorFlags,
) -> TargetRelations {
    let party = lane < 4;
    let group = match *layout {
        BattleLayout::Normal | BattleLayout::Preemptive => {
            if party {
                FormationGroup::FirstOuter
            } else {
                FormationGroup::Center
            }
        }
        BattleLayout::BackAttack => {
            if party {
                FormationGroup::Center
            } else {
                FormationGroup::FirstOuter
            }
        }
        BattleLayout::PincerAttack => {
            if party {
                FormationGroup::Center
            } else if !flags.second_outer_group {
                FormationGroup::FirstOuter
            } else {
                FormationGroup::SecondOuter
            }
        }
        _ => {
            if !party {
                FormationGroup::Center
            } else {
                let first = lane != 1;
                if first {
                    FormationGroup::FirstOuter
                } else {
                    FormationGroup::SecondOuter
                }
            }
        }
    };
    let facing = match *layout {
        BattleLayout::Normal => !party,
        BattleLayout::Preemptive => false,
        BattleLayout::BackAttack => party,
        BattleLayout::PincerAttack => {
            if party {
                lane == 1 && formation.value != 0x3d6
            } else {
                group == FormationGroup::SecondOuter
            }
        }
        _ => {
            if party {
                group == FormationGroup::SecondOuter
            } else {
                // Native Z >= 0 becomes Bevy Z <= 0 because setup reverses the Z axis.
                home.translation.z <= 0.0
            }
        }
    };
    flags.second_outer_group = group == FormationGroup::SecondOuter;
    flags.facing = facing;
    if party {
        match *layout {
            BattleLayout::BackAttack => flags.back_row = !flags.back_row,
            BattleLayout::Normal | BattleLayout::Preemptive => {}
            _ => flags.back_row = false,
        }
    }
    TargetRelations { group, ..default() }
}
