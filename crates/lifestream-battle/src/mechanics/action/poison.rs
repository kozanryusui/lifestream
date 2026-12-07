//! Defines self-target damage produced by Poison countdowns.
//!
//! Status timing queues the command. Ordinary hit resolution applies maximum-HP
//! damage and Poison elemental defenses, then presentation delivers its result.

use lifestream_formats::battle::action::{
    ActionDefinition, Calculation, DamageDefinition, PresentationDefinition, StatusDefinition,
    TargetDefinition,
};
use lifestream_formats::Element;

/// Defines maximum HP divided by 32 with unconditional accuracy and Poison affinity.
pub(super) fn definition() -> ActionDefinition {
    ActionDefinition {
        action_flags: 0,
        damage: DamageDefinition {
            accuracy: 255,
            calculation: Calculation::from_raw(0x04),
            power: 1,
            elements: vec![Element::Poison],
            modifiers: Vec::new(),
        },
        targets: TargetDefinition::SelfOnly,
        statuses: StatusDefinition::None,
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
