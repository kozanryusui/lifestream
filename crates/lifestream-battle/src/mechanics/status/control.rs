//! Selects party weapon commands under forced status control.
//!
//! Turn selection reads live statuses and preparation-time party commands.
//! The pending command owner retains readiness and playback ownership. Combat
//! preparation chooses recipients from live targeting rules.

use crate::{
    combatant::{party::PartyMember, status::StatusState},
    turn::command::{BattleCommand, Slash},
};

use lifestream_formats::{Command, StatusEffect};

/// Selects the party's primary weapon command for status-controlled turns.
///
/// [`StatusEffect::Frog`] uses [`BattleCommand::Attack`]. Other actors use the
/// primary weapon command from their loadout. Empty recipients defer selection
/// to combat preparation, including [`StatusEffect::Confusion`] side inversion.
/// Loadouts without a supported primary weapon command use [`BattleCommand::Attack`].
pub(crate) fn party_command(member: &PartyMember, statuses: &StatusState) -> BattleCommand {
    let primary = member.initial.commands.first().and_then(Option::as_ref);
    let slash = if statuses.current.contains(&StatusEffect::Frog) {
        None
    } else {
        match primary {
            Some(Command::SlashAll) => Some(Slash::All),
            Some(Command::X2Cut) => Some(Slash::Double),
            Some(Command::Flash) => Some(Slash::Flash),
            Some(Command::X4Cut) => Some(Slash::Quadruple),
            _ => None,
        }
    };
    if let Some(slash) = slash {
        BattleCommand::Slash {
            slash,
            targets: Vec::new(),
            pass: 0,
        }
    } else if !statuses.current.contains(&StatusEffect::Frog)
        && matches!(primary, Some(Command::Mug))
    {
        BattleCommand::Mug {
            targets: Vec::new(),
        }
    } else {
        BattleCommand::Attack {
            targets: Vec::new(),
        }
    }
}
