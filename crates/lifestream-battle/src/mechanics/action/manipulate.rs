//! Supplies the Manipulate command's mechanics and keeps control links consistent.
//!
//! A successful Manipulate adds [`StatusEffect::Manipulate`] to the enemy and
//! attaches a [`Manipulation`] link to the acting party member. The link lasts
//! while both actors keep their state:
//!
//! - The enemy losing the status, for example to a physical hit, releases the link.
//! - The party member's death removes the enemy's status and the link.
//!
//! While linked, the enemy's ATB does not advance and its scripts select no turn.
//! The party member's turns choose the enemy's Manipulate attacks, which the enemy performs.
//!
//! | Attribute | Value |
//! | --- | --- |
//! | Calculation | `0x90`: Manipulate roll, no amount |
//! | Chance | `max(0, level + 50 - recipient level)`, times 4/5 for several recipients, at least 100 with the accessory |
//! | Status | Adds Manipulate at an unrolled threshold when the roll succeeds |
//! | Messages | Battle text `0x5a` on success, `0x59` once when no recipient is controlled |

use crate::{
    ai::runtime::AiFault,
    combatant::{status::StatusState, ActorId, ActorIdentity},
    turn::clock::TimerHolds,
};

use bevy::prelude::*;
use lifestream_formats::battle::action::{
    ActionDefinition, Calculation, DamageDefinition, PresentationDefinition, StatusDefinition,
    StatusOperation, TargetDefinition,
};
use lifestream_formats::StatusEffect;

/// Links a party member to the enemy it controls through Manipulate.
///
/// Resolution inserts it on a successful roll. [`maintain`] removes it when the
/// enemy loses [`StatusEffect::Manipulate`] or either actor dies.
#[derive(Component, Clone, Debug)]
pub(crate) struct Manipulation {
    /// Scene-owned enemy identity that performs the party member's selected attacks.
    pub target: ActorId,
}

/// Defines Manipulate's roll and status; preparation replaces its targeting and cameras.
pub(crate) fn definition() -> ActionDefinition {
    ActionDefinition {
        action_flags: 0xffff,
        damage: DamageDefinition {
            accuracy: 0,
            calculation: Calculation::from_raw(0x90),
            power: 0,
            elements: Vec::new(),
            modifiers: Vec::new(),
        },
        targets: TargetDefinition::AllLiving { random: false },
        statuses: StatusDefinition::Change {
            operation: StatusOperation::Add,
            effects: vec![StatusEffect::Manipulate],
            threshold: 0xff,
        },
        additional: None,
        presentation: PresentationDefinition {
            effect: None,
            impact: None,
            hurt_action: None,
            cameras: [None, None],
            sounds: [None, None, None],
            condition: None,
        },
        mp_cost: 0,
    }
}

/// Releases stale control links in [`FixedUpdate`] after resolution.
///
/// A controller whose Death has settled at the action end frees its enemy, which
/// loses [`StatusEffect::Manipulate`]; an enemy without the status, or a dead
/// enemy, frees its controller.
pub(crate) fn maintain(
    mut commands: Commands,
    scenes: Query<&TimerHolds, Without<AiFault>>,
    links: Query<(Entity, &Manipulation, &StatusState)>,
    mut actors: Query<(&ActorIdentity, &mut StatusState), Without<Manipulation>>,
) {
    if scenes.single().is_ok_and(|holds| holds.paused) {
        return;
    }
    for (entity, link, controller) in &links {
        // The controller loses control when its Death settles at the action end,
        // so a fatal multi-hit action keeps the link until the action ends.
        let controller_dead = controller.settled.contains(&StatusEffect::Death);
        let target = actors
            .iter_mut()
            .find(|(identity, _)| identity.id == link.target);
        let released = match target {
            Some((_, mut statuses)) => {
                if controller_dead {
                    statuses.current.remove(&StatusEffect::Manipulate);
                }
                controller_dead
                    || !statuses.current.contains(&StatusEffect::Manipulate)
                    || statuses.current.contains(&StatusEffect::Death)
            }
            None => true,
        };
        if released {
            commands.entity(entity).remove::<Manipulation>();
        }
    }
}
