//! Links the deaths of the party with the other players of an Archipelago game.
//!
//! With the `death_link` option on, the Archipelago client sends a death when
//! the game over screen opens ([`PartyDied`]), and writes
//! [`DeathLinkReceived`] when another player dies. [`apply_death_link`] then
//! ends the game where the party is:
//!
//! | Active scene | Effect |
//! | --- | --- |
//! | Battle | [`BattleDefeatRequest`]: the party dies and the battle ends through its defeat |
//! | Field, world map, minigame, menu | The game over screen |
//! | Boot, attract, title, game over, credits | Nothing; the party is not in play, so the death drops |
//!
//! A game over that a received death causes sends no death back. Local games
//! ignore the option.

use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::prelude::{Message, MessageReader, MessageWriter, Res, ResMut, Resource, State};
use lifestream_app::scene::{Scene, SceneRequest, SceneStack};
use lifestream_battle::BattleDefeatRequest;
use lifestream_randomizer_logic::rule::OptionValue;
use log::info;
use std::mem;

/// Reports that another player of the Death Link died.
///
/// The Archipelago client writes it; [`apply_death_link`] reads it in the same
/// update.
#[derive(Message, Debug, Clone)]
pub(crate) struct DeathLinkReceived {
    /// Name of the player who died.
    pub(crate) source: String,
    /// Text that explains the death, such as "Alice fell in a pit"; `None` when the sender gave none.
    pub(crate) cause: Option<String>,
}

/// Reports that the party died in a game with Death Link, for the
/// Archipelago client to send.
///
/// [`report_game_over`] writes it when the game over screen opens and no
/// received death caused it.
#[derive(Message, Debug, Clone, Copy)]
pub(crate) struct PartyDied;

/// Holds where the last received death applied; the next game over screen
/// then sends nothing.
#[derive(Resource, Debug, Default)]
pub(crate) struct DeathLinkState {
    /// Scene kind that the last received death ended.
    caused: Option<CausedDeath>,
}

/// Names where a received death applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CausedDeath {
    /// The game over screen follows.
    GameOver,
    /// The battle ends through its defeat, which can continue the game.
    Battle,
}

/// Returns whether the session has the `death_link` option on.
pub(crate) fn death_link_on(
    session: &RandomizerSession,
    definition: &RandomizerDefinition,
) -> bool {
    session.state.option(&definition.0, "death_link") == Some(OptionValue::Integer(1))
}

/// Applies a received death in the active scene.
///
/// Runs every update while a session exists. A death that arrives while no
/// game scene runs drops, so a game that loads later does not end at once.
pub(crate) fn apply_death_link(
    mut received: MessageReader<DeathLinkReceived>,
    mut state: ResMut<DeathLinkState>,
    session: Res<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    stack: Res<State<SceneStack>>,
    mut defeats: MessageWriter<BattleDefeatRequest>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    let Some(death) = received.read().last() else {
        return;
    };
    if !death_link_on(&session, &definition) {
        return;
    }
    info!(
        "Death Link from {}: {}",
        death.source,
        death.cause.as_deref().unwrap_or("no cause")
    );
    state.caused = Some(match stack.get().active {
        Scene::Battle => {
            defeats.write(BattleDefeatRequest);
            CausedDeath::Battle
        }
        Scene::Field | Scene::World | Scene::Menu | Scene::Minigame(_) => {
            scenes.write(SceneRequest::Goto(Scene::GameOver));
            CausedDeath::GameOver
        }
        Scene::Boot | Scene::Attract | Scene::Title | Scene::GameOver | Scene::Credits => return,
    });
}

/// Writes [`PartyDied`] when the game over screen opens in a session with
/// Death Link, unless a received death caused the game over.
///
/// Runs on entering [`Scene::GameOver`].
pub(crate) fn report_game_over(
    mut state: ResMut<DeathLinkState>,
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    mut deaths: MessageWriter<PartyDied>,
) {
    if mem::take(&mut state.caused).is_some() {
        return;
    }
    if session.is_some_and(|session| death_link_on(&session, &definition)) {
        info!("Death Link: the party died");
        deaths.write(PartyDied);
    }
}

/// Clears the mark of a death that a battle applied once the game runs on
/// without a game over, such as after a Battle Square defeat.
///
/// Runs every update; a field or the world map that is active after the
/// battle shows that the defeat did not end the game.
pub(crate) fn clear_caused_death(mut state: ResMut<DeathLinkState>, stack: Res<State<SceneStack>>) {
    if state.caused == Some(CausedDeath::Battle)
        && matches!(stack.get().active, Scene::Field | Scene::World)
    {
        state.caused = None;
    }
}
