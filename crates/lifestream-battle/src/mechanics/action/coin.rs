//! Supplies the Coin command's mechanics, which load no attack record.
//!
//! Preparation spends the party's gil and sets the formula power to the spent
//! gil divided by ten. Command targeting and cameras come from the kernel command
//! record; this module supplies the remaining attack attributes.
//!
//! | Attribute | Value |
//! | --- | --- |
//! | Calculation | `0x0a`: no accuracy roll, power divided across the recipients and rounded up |
//! | Power | Spent gil / 10, at most `600000 / 10 = 60000` |
//! | Elements, statuses, sounds | None |

use lifestream_formats::battle::action::{
    ActionDefinition, Calculation, DamageDefinition, PresentationDefinition, StatusDefinition,
    TargetDefinition,
};

/// Largest gil amount a Coin can spend.
pub(crate) const MAXIMUM_GIL: u32 = 600000;

/// Defines Coin's damage; preparation replaces its targeting and cameras from the command record.
pub(crate) fn definition() -> ActionDefinition {
    ActionDefinition {
        action_flags: 0xffff,
        damage: DamageDefinition {
            accuracy: 0,
            calculation: Calculation::from_raw(0x0a),
            power: 0,
            elements: Vec::new(),
            modifiers: Vec::new(),
        },
        targets: TargetDefinition::AllLiving { random: false },
        statuses: StatusDefinition::None,
        additional: None,
        presentation: PresentationDefinition {
            // The Coin effect family has a single entry.
            effect: Some(0),
            impact: None,
            hurt_action: None,
            cameras: [None, None],
            sounds: [None, None, None],
            condition: None,
        },
        mp_cost: 0,
    }
}
