//! Supplies the Throw command's mechanics, which load no attack record.
//!
//! Preparation consumes the reserved weapon and supplies its attack and impact.
//! Command targeting and cameras come from the kernel command record; this
//! module supplies the remaining attack attributes.
//!
//! | Attribute | Value |
//! | --- | --- |
//! | Calculation | `0x09`: no accuracy roll, physical formula with attack `2 * (weapon attack + Strength)` |
//! | Power | 16 |
//! | Effect | The thrown weapon's index, its item identity minus `0x80` |
//! | Impact | The thrown weapon's impact visual |
//! | Elements, statuses, sounds | None |

use lifestream_formats::battle::action::{
    ActionDefinition, Calculation, DamageDefinition, PresentationDefinition, StatusDefinition,
    TargetDefinition,
};

/// Defines a Throw of weapon `effect` with the weapon's `impact`; preparation replaces its targeting and cameras.
pub(crate) fn definition(effect: u8, impact: Option<u8>) -> ActionDefinition {
    ActionDefinition {
        action_flags: 0xffff,
        damage: DamageDefinition {
            accuracy: 0,
            calculation: Calculation::from_raw(0x09),
            power: 16,
            elements: Vec::new(),
            modifiers: Vec::new(),
        },
        targets: TargetDefinition::AllLiving { random: false },
        statuses: StatusDefinition::None,
        additional: None,
        presentation: PresentationDefinition {
            effect: Some(effect),
            impact,
            hurt_action: None,
            cameras: [None, None],
            sounds: [None, None, None],
            condition: None,
        },
        mp_cost: 0,
    }
}
