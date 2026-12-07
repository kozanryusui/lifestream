//! Supplies the self-target snapshot used by enemy death presentation.
//!
//! AI admission selects this command after death-entry scripts. Resolution keeps
//! HP and statuses unchanged, while playback owns model disappearance and waits
//! for its finite appearance workers before releasing command ownership.

use lifestream_formats::battle::action::{
    ActionDefinition, Calculation, DamageDefinition, PresentationDefinition, StatusDefinition,
    TargetDefinition,
};

/// Defines a self-target result that preserves combat values and suppresses numbers.
pub(super) fn definition() -> ActionDefinition {
    ActionDefinition {
        action_flags: 0xffff,
        damage: DamageDefinition {
            accuracy: 255,
            calculation: Calculation::from_raw(0),
            power: 0,
            elements: Vec::new(),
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
