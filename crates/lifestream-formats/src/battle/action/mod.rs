//! Projects kernel, scene and weapon records into battle action definitions.
//!
//! Record owners normalize selectors, sentinels and probability units before
//! gameplay builds an invocation. Definitions retain mechanical policy and
//! presentation choices; live resources and execution state belong to gameplay.

mod calculation;
mod modifier;
mod status;
mod target;

pub use calculation::{Accuracy, Calculation, Formula, StatLane};
pub use modifier::Modifier;
pub use status::{StatusDefinition, StatusOperation};
pub use target::{TargetDefinition, TargetScope, TargetSelection, TargetSide};

use crate::Element;

/// Retains amount, accuracy and resistance inputs supplied by a definition.
#[derive(Clone, Debug)]
pub struct DamageDefinition {
    /// Definition accuracy in percentile units or the level-divisibility divisor.
    pub accuracy: u8,
    /// Definition calculation rules applied before amount calculation.
    pub calculation: Calculation,
    /// Definition power interpreted in units selected by the calculation.
    pub power: u8,
    /// Definition element identities in ascending element-bit order.
    pub elements: Vec<Element>,
    /// Definition modifiers selected by cleared action flag bits.
    pub modifiers: Vec<Modifier>,
}

/// Selects an additional mechanical effect of an action, with its definition-supplied argument.
///
/// Records select the effect with a selector byte and an argument byte; the
/// variant docs give the selector. A weapon formula modifier (calculations
/// `0xa0` to `0xaf`) selects the effect through a table instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AdditionalEffect {
    /// `0x00`: repeats the target scans.
    Repeat {
        /// Scan count; zero performs the initial scan without random reduction.
        count: u8,
    },
    /// `0x01`: Odin's Steel-Bladed Sword continues with Gunge Lance when it kills no recipient.
    OdinSword,
    /// `0x02`: Choco/Mog becomes Fat Chocobo when a random byte falls below `chance`.
    FatChocobo {
        /// Chance in 256ths.
        chance: u8,
    },
    /// `0x03`: transforms the acting party member after the action.
    Transform {
        /// Form 0 Galian Beast, 1 Death Gigas, 2 Hellmasker, 3 Chaos.
        form: u8,
    },
    /// `0x04`: clears criticals and selects directional damage from recipient facing.
    Facing {
        /// Facing comparison; only zero and one can match the actor bit.
        facing: u8,
    },
    /// `0x05`: ends the battle as an escape.
    Escape,
    /// `0x06`: steals gil from a party recipient.
    StealGil,
    /// `0x07`: steals an inventory item from a party recipient.
    StealItem,
    /// `0x08`: Toy Box chooses its effect variant and power.
    ToyBox,
    /// `0x09`: multiplies the amount by eight when actor levels match.
    EqualLevel,
    /// `0x0a`: multiplies the amount by the acting actor's weighted status count.
    StatusCount,
    /// `0x0b`: multiplies the amount by the Death Sentence count.
    DeathSentence,
    /// `0x0c`: multiplies the amount by the number of dead party members.
    DeadParty,
    /// `0x0d`: scales the amount by the enemy level.
    EnemyLevel,
    /// `0x0e`: revives dead party members.
    ReviveParty,
    /// `0x10`: merges the present party members into the acting member.
    Combine,
    /// `0x11`: removes party recipients without an escape.
    RemoveParty,
    /// `0x12`: removes any recipient as an escape.
    RemoveAny,
    /// `0x14`: fills the other party members' Limit gauges.
    FillPartyLimit,
    /// `0x15`: changes the recipient's combat statistics.
    CombatStats {
        /// Change in percent of the statistic plus 100.
        percent: u8,
    },
    /// `0x16`: changes the acting actor's evasion.
    SourceEvasion {
        /// Change in percent of the statistic plus 100.
        percent: u8,
    },
    /// `0x17`: changes the acting actor's attack.
    SourceAttack {
        /// Change in percent of the statistic plus 100.
        percent: u8,
    },
    /// `0x18`: continues with a kernel attack against the surviving recipients.
    Pursuit {
        /// Kernel attack of the second action.
        attack: u8,
    },
    /// `0x19`: toggles a party recipient's row.
    Row,
    /// `0x1a`: continues with a kernel attack against the side's unselected living actors.
    FollowUp {
        /// Kernel attack of the second action.
        attack: u8,
    },
    /// `0x1b`: removes enemy recipients as an escape.
    RemoveEnemies,
    /// `0x1c`: changes the recipient's defenses.
    Defenses {
        /// Change in percent of the statistic plus 100.
        percent: u8,
    },
    /// `0x1d`: lets target selection reach dead and captured actors.
    ReachCaptives,
    /// `0x1e`: scales power by the acting actor's HP.
    HpPower,
    /// `0x1f`: scales power by the acting actor's MP.
    MpPower,
    /// `0x20`: scales power by the acting weapon's materia AP.
    ApPower,
    /// `0x21`: scales power by the acting member's kill count.
    KillPower,
    /// `0x22`: scales power by the acting Limit gauge and level.
    LimitPower,
    /// `0x23`: removes enemy recipients without Death immunity.
    Exit,
    /// A selector without a known effect.
    Unknown {
        /// Selector byte.
        selector: u8,
        /// Argument byte.
        parameter: u8,
    },
}

impl AdditionalEffect {
    /// Converts a selector and its argument.
    pub fn from_raw(selector: u8, parameter: u8) -> Self {
        match selector {
            0x00 => Self::Repeat { count: parameter },
            0x01 => Self::OdinSword,
            0x02 => Self::FatChocobo { chance: parameter },
            0x03 => Self::Transform { form: parameter },
            0x04 => Self::Facing { facing: parameter },
            0x05 => Self::Escape,
            0x06 => Self::StealGil,
            0x07 => Self::StealItem,
            0x08 => Self::ToyBox,
            0x09 => Self::EqualLevel,
            0x0a => Self::StatusCount,
            0x0b => Self::DeathSentence,
            0x0c => Self::DeadParty,
            0x0d => Self::EnemyLevel,
            0x0e => Self::ReviveParty,
            0x10 => Self::Combine,
            0x11 => Self::RemoveParty,
            0x12 => Self::RemoveAny,
            0x14 => Self::FillPartyLimit,
            0x15 => Self::CombatStats { percent: parameter },
            0x16 => Self::SourceEvasion { percent: parameter },
            0x17 => Self::SourceAttack { percent: parameter },
            0x18 => Self::Pursuit { attack: parameter },
            0x19 => Self::Row,
            0x1a => Self::FollowUp { attack: parameter },
            0x1b => Self::RemoveEnemies,
            0x1c => Self::Defenses { percent: parameter },
            0x1d => Self::ReachCaptives,
            0x1e => Self::HpPower,
            0x1f => Self::MpPower,
            0x20 => Self::ApPower,
            0x21 => Self::KillPower,
            0x22 => Self::LimitPower,
            0x23 => Self::Exit,
            selector => Self::Unknown {
                selector,
                parameter,
            },
        }
    }

    /// Returns the effective effect of a record: the weapon modifier's, or the record's.
    ///
    /// `record` holds the record's selector and argument; selector `0xff` selects none.
    /// Weapon modifiers 0 to 8 select `0x0a` to `0x0d` and `0x1e` to `0x22`,
    /// modifiers 9 to 13 select `0x00`, and 14 and 15 select the unknown
    /// selectors `0x80` and `0x3b`. A weapon effect takes the record's argument.
    pub(crate) fn effective(calculation: &Calculation, record: (u8, u8)) -> Option<Self> {
        const WEAPON_SELECTORS: [u8; 16] = [
            0x0a, 0x0b, 0x0c, 0x0d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x80, 0x3b,
        ];
        let (selector, parameter) = record;
        let parameter = if selector == 0xff { 0 } else { parameter };
        match calculation
            .weapon_modifier
            .and_then(|modifier| WEAPON_SELECTORS.get(usize::from(modifier)))
        {
            Some(weapon) => Some(Self::from_raw(*weapon, parameter)),
            None => (selector != 0xff).then(|| Self::from_raw(selector, parameter)),
        }
    }
}

/// Retains definition-selected presentation before invocation overrides.
#[derive(Clone, Debug)]
pub struct PresentationDefinition {
    /// Definition visual effect identifier, absent for the 0xff sentinel.
    pub effect: Option<u8>,
    /// Definition impact identifier, absent when preparation supplies the impact.
    pub impact: Option<u8>,
    /// Definition hurt-action selector, absent when preparation supplies the reaction.
    pub hurt_action: Option<u8>,
    /// Definition camera identifiers for individual and group selection; absent retains caller selection.
    pub cameras: [Option<u16>; 2],
    /// Definition sound identifiers for hit, critical and miss; absent requests no sound.
    pub sounds: [Option<u16>; 3],
    /// Party resource that the target-detail window lists during recipient
    /// selection; absent for the 0xff selector and for actions without a record.
    pub condition: Option<ConditionDisplay>,
}

/// Selects the party resource that the target-detail window lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionDisplay {
    /// Selector 0: current and maximum HP.
    Hp,
    /// Selector 1: current and maximum MP.
    Mp,
    /// Selector 2: status names.
    Status,
}

/// Retains the immutable action attributes supplied by a source record.
#[derive(Clone, Debug)]
pub struct ActionDefinition {
    /// Record action bits retained for script-visible current-action flags.
    pub action_flags: u16,
    /// Definition-selected amount, accuracy and resistance rules.
    pub damage: DamageDefinition,
    /// Definition-selected recipient policy before live filtering.
    pub targets: TargetDefinition,
    /// Definition-selected status mutation.
    pub statuses: StatusDefinition,
    /// Additional mechanics of the record or of its weapon modifier; absent when neither selects one.
    pub additional: Option<AdditionalEffect>,
    /// Definition-selected visual, camera and sound choices.
    pub presentation: PresentationDefinition,
    /// Definition MP cost in magic points before invocation modifiers.
    pub mp_cost: u16,
}

/// Retains weapon attack attributes and the additional critical chance.
#[derive(Clone, Debug)]
pub struct WeaponAttack {
    /// Definition used by ordinary weapon attacks, with formula power 0x10.
    pub action: ActionDefinition,
    /// Weapon critical chance bonus in percentage points.
    pub critical_bonus: u8,
}
