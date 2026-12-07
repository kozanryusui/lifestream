//! Selects the special battle mode of a running battle and carries its state.
//!
//! Scene construction latches the source's [`EncounterMode`] as
//! [`RequestedMode`]. [`spawn`] replaces it with [`BattleMode`] on the scene
//! root. The setup scripts can then switch an ordinary battle to the final
//! duel. The mode stays until scene teardown and is the only mode source after
//! construction.
//!
//! | Mode | Selected by | State |
//! | --- | --- | --- |
//! | [`BattleMode::Ordinary`] | Default | None |
//! | [`BattleMode::Timed`] | Mode bit `0x02` of the source | The countdown in field memory |
//! | [`BattleMode::BattleSquare`] | Mode bit `0x40` of the source | Handicap reels, victories and the participant's battle record |
//! | [`BattleMode::FinalDuel`] | Final duel option of the setup scripts | Limit gauge fill clock |
//!
//! The modes exclude each other. No field sets mode bits `0x02` and `0x40`
//! together. The final duel setup in a timed or Battle Square battle is ignored
//! with a warning.

use crate::{chain::FinalDuel, square::BattleSquare, turn::command::PendingCommands};

use bevy::prelude::*;
use lifestream_app::game::encounter::EncounterMode;
use log::error;

/// Latches the source's requested mode on the scene root until [`spawn`] installs [`BattleMode`].
///
/// Scene construction inserts it; [`spawn`] removes it. An absent component
/// requests [`EncounterMode::Ordinary`].
#[derive(Component)]
pub(crate) struct RequestedMode(pub EncounterMode);

/// Holds the special mode of the running battle and its state.
///
/// [`spawn`] inserts it on the scene root at battle entry; the final duel
/// setup replaces [`BattleMode::Ordinary`] after the setup scripts. Outcome,
/// menu, timer and HUD systems read it for the rest of the battle.
#[derive(Component)]
pub(crate) enum BattleMode {
    /// Runs without special rules.
    Ordinary,
    /// Ends the battle when the field countdown reaches zero and shows the countdown.
    Timed,
    /// Continues each victory with a handicap draw and another arena formation.
    BattleSquare(Box<BattleSquare>),
    /// Runs the final duel with its Limit gauge fill.
    FinalDuel(FinalDuel),
}

impl BattleMode {
    /// Returns the Battle Square state when the battle runs Battle Square rounds.
    pub(crate) fn square(&self) -> Option<&BattleSquare> {
        match self {
            Self::BattleSquare(square) => Some(square),
            _ => None,
        }
    }

    /// Returns the mutable Battle Square state when the battle runs Battle Square rounds.
    pub(crate) fn square_mut(&mut self) -> Option<&mut BattleSquare> {
        match self {
            Self::BattleSquare(square) => Some(square),
            _ => None,
        }
    }

    /// Returns the final duel state when the battle is the final duel.
    pub(crate) fn duel(&self) -> Option<&FinalDuel> {
        match self {
            Self::FinalDuel(duel) => Some(duel),
            _ => None,
        }
    }
}

/// Installs [`BattleMode`] in [`Last`] after party and outcome construction.
///
/// A Battle Square battle whose handicap table or party is absent logs an
/// error and runs as [`BattleMode::Ordinary`]; the battle then ends after the
/// first victory.
pub(crate) fn spawn(world: &mut World) {
    let mut roots = world.query_filtered::<Entity, (With<PendingCommands>, Without<BattleMode>)>();
    let Ok(root) = roots.single(world) else {
        return;
    };
    let requested = world
        .entity_mut(root)
        .take::<RequestedMode>()
        .map(|requested| requested.0)
        .unwrap_or_default();
    let mode = match requested {
        EncounterMode::Ordinary => BattleMode::Ordinary,
        EncounterMode::Timed => BattleMode::Timed,
        EncounterMode::BattleSquare => match BattleSquare::new(world) {
            Ok(square) => BattleMode::BattleSquare(Box::new(square)),
            Err(failure) => {
                error!("Battle Square setup failed: {failure:#}");
                BattleMode::Ordinary
            }
        },
    };
    world.entity_mut(root).insert(mode);
}
