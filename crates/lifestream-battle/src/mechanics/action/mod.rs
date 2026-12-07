//! Prepares command mechanics and resolves actor-relative targeting.
//!
//! Fixed command selection supplies accepted work. Preparation freezes definition
//! choices and initial recipients for resolution; actor components remain the
//! authority for live resources, defenses and statuses.

mod accuracy;
mod additional;
mod apply;
pub(crate) mod casting;
pub(crate) mod coin;
mod cover;
mod death;
mod direction;
mod drain;
mod finish;
mod formula;
mod hit;
pub(crate) mod lucky;
pub(crate) mod manipulate;
pub(crate) mod mime;
mod poison;
pub(crate) mod prepare;
mod presentation;
pub(crate) mod reaction;
mod resistance;
pub(crate) mod resolve;
pub(crate) mod result;
mod sense;
pub(crate) mod spawn;
mod status;
mod steal;
pub(crate) mod target;
pub(crate) mod throw;
pub(crate) mod trigger;

use crate::combatant::ActorId;

use lifestream_formats::battle::action::ActionDefinition;
use std::fmt::{self, Display, Formatter};

/// Retains prepared mechanics until resolution and presentation release them.
#[derive(Debug, Clone)]
pub(crate) struct ActionInvocation {
    /// Definition choices latched at preparation, including loadout modifiers.
    pub definition: ActionDefinition,
    /// Initial recipients in ascending AI lane order, frozen for this invocation.
    pub targets: Vec<ActorId>,
    /// Long Range lets the acting party actor reach a recipient in a row past 15.
    ///
    /// The actor plays its group stream and attacks from its position.
    pub ranged: bool,
    /// Weapon critical chance bonus in percentage points; zero for Magic and Item.
    pub critical_bonus: u8,
    /// Formula power; Coin supplies its spent gil divided by ten, other commands the definition's power.
    pub power: u32,
    /// Thrown weapon attack plus the thrower's Strength, in points; zero outside Throw.
    ///
    /// Formula 9 doubles this value as the attack statistic.
    pub thrown: u32,
    /// Support materia linked to the selected ability or command.
    pub support: Support,
    /// Preparation-rolled pip counts in draw order; empty outside [`lifestream_formats::battle::action::Formula::Dice`].
    pub dice: Vec<DiceFace>,
    /// Kernel attack whose name the action label shows in place of the command's name.
    ///
    /// Preparation sets attack `0x60` when Choco/Mog becomes Fat Chocobo.
    pub label: Option<u16>,
}

/// Identifies the pip count of a rolled die.
#[derive(Clone, Copy, Debug)]
pub enum DiceFace {
    /// Shows a pip.
    One = 1,
    /// Shows two pips.
    Two = 2,
    /// Shows three pips.
    Three = 3,
    /// Shows four pips.
    Four = 4,
    /// Shows five pips.
    Five = 5,
    /// Shows six pips.
    Six = 6,
}

/// Retains linked support effects that change an action's resolution.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Support {
    /// Returns a tenth of each resolved amount to the acting actor's HP (HP Absorb).
    pub hp_absorb: bool,
    /// Returns a hundredth of each resolved amount to the acting actor's MP (MP Absorb).
    pub mp_absorb: bool,
    /// Rolls a steal on each successful hit (Steal as Well).
    pub steal: bool,
    /// Queues a weapon attack on the original recipients after the action (Added Cut).
    pub added_cut: bool,
    /// Percentage added to each amount after Barrier: 10 per MP Turbo level.
    pub bonus: u32,
}

/// Reports a selected command that cannot prepare its mechanics.
#[derive(Debug)]
pub(crate) enum PreparationFailure {
    /// Reports an acting actor or definition absent during preparation.
    MissingDefinition,
    /// Reports a selection with no eligible recipient after normalization.
    NoTargets,
    /// Reports a short reach action whose recipients all stand in rows past 15.
    OutOfReach,
    /// Reports Silence blocking the selected casting family.
    Silence,
    /// Reports Frog blocking the selected casting family.
    Frog,
    /// Reports current MP below the execution-time cost.
    InsufficientMp {
        /// Prepared cost in MP points.
        required: u16,
        /// Acting actor's available MP points at execution.
        available: u16,
    },
    /// Reports a selected summon without remaining battle uses.
    SummonExhausted,
    /// Reports an escape effect in a formation that forbids escape.
    Inescapable,
    /// Reports a reel command without strikes left; the actor plays its closing stream.
    ReelsSpent,
    /// Reports a model restoration, which plays its stream without results.
    Restoring,
    /// Reports a row change, which resolution applies without results.
    RowChange,
    /// Reports a party merge with fewer than two present party members.
    NoPartner,
}

impl Display for PreparationFailure {
    /// Describes the unavailable definition, recipient, support mechanic or casting resource.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingDefinition => {
                write!(formatter, "acting actor or action definition is absent")
            }
            Self::NoTargets => write!(formatter, "action has no eligible recipients"),
            Self::OutOfReach => write!(formatter, "action cannot reach its recipients"),
            Self::Silence => write!(formatter, "Silence blocks this casting command"),
            Self::Frog => write!(formatter, "Frog blocks this casting command"),
            Self::InsufficientMp {
                required,
                available,
            } => write!(
                formatter,
                "action requires {required} MP; acting actor has {available}"
            ),
            Self::SummonExhausted => write!(formatter, "selected summon has no uses remaining"),
            Self::Inescapable => write!(formatter, "this battle forbids escape"),
            Self::ReelsSpent => write!(formatter, "the reel command has no strikes left"),
            Self::Restoring => write!(formatter, "the model restoration has no mechanics"),
            Self::RowChange => write!(formatter, "the row change has no mechanics"),
            Self::NoPartner => write!(formatter, "a party merge needs two present members"),
        }
    }
}
