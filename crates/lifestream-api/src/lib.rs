//! Serves the stream API: other programs read the game state and request actions over a local WebSocket.
//!
//! The game contains no integration with a streaming platform. A program that
//! has one connects to the server, reads the topics and events, and requests
//! actions. The messages are defined in `lifestream-api-protocol`.
//!
//! # Modules
//!
//! | Module | Content |
//! | --- | --- |
//! | [`server`] | Connections, handshake, limits and subscriptions |
//! | [`token`] | Access token file |
//! | [`snapshot`] | Values of the topics |
//! | [`events`] | Events of the battle, the party and the randomizer |
//! | [`actions`] | Checks, the queue and the effects of actions |
//! | [`text`] | Game text as strings |
//!
//! # Schedule
//!
//! All systems run in [`Update`] in this order:
//!
//! | System | Work |
//! | --- | --- |
//! | [`copy_token`] | Copies the token when Options asks |
//! | [`serve`] | Starts and stops the server, reads the clients |
//! | [`run_actions`] | Queues and runs actions, before the randomizer plugin springs traps |
//! | [`report_events`] | Sends the events of the frame |
//! | [`publish_topics`] | Sends the changed topics, at most every [`PUBLISH_INTERVAL`] |
//!
//! The server runs only while the player allows it in Options
//! ([`StreamApiPreferences`]). A topic is built only while a client wants it.

mod actions;
mod events;
mod server;
mod snapshot;
mod text;
mod token;

use actions::{run_actions, ActionQueue};
use events::{report_events, GameOvers};
use server::{Greeting, Request, Server};

use lifestream_api_protocol::state::{EffectsState, PartyState, RunState, Topic, TopicState};
use lifestream_app::game::GameMemory;
use lifestream_app::preferences::{
    CopyStreamApiToken, Preferences, StreamApiAccess, StreamApiPreferences,
};
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_battle::view::BattleView;
use lifestream_localization::Localization;
use lifestream_randomizer::{
    ExternalTrapSystems, ProgressView, RandomizerSession, ReverseControls,
};

use anyhow::{anyhow, Result};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_clipboard::Clipboard;
use log::{info, warn};
use std::time::Duration;

/// Shortest time between two values of a topic.
const PUBLISH_INTERVAL: Duration = Duration::from_millis(100);

/// Plugin that adds the stream API.
///
/// Requires the application preferences, the game memory resources and the
/// randomizer plugin.
pub struct StreamApiPlugin;

impl Plugin for StreamApiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Clipboard>()
            .init_resource::<StreamApi>()
            .init_resource::<ActionQueue>()
            .init_resource::<GameOvers>()
            .add_systems(OnEnter(Scene::GameOver), events::count_game_over)
            .add_systems(
                Update,
                (
                    (copy_token, serve, run_actions)
                        .chain()
                        .before(ExternalTrapSystems),
                    (report_events, publish_topics).chain().after(run_actions),
                ),
            );
    }
}

/// Holds the running server.
#[derive(Resource, Default)]
struct StreamApi {
    /// Server and its access token; `None` while the API is off or the port is taken.
    server: Option<(Server, String)>,
    /// Preferences that [`Self::server`] was started for.
    ///
    /// A failed start is not repeated until the player changes them.
    applied: Option<StreamApiPreferences>,
    /// Requests of the clients that [`run_actions`] has not handled yet.
    requests: Vec<Request>,
}

/// Copies the access token to the clipboard when Options asks for it.
fn copy_token(mut requests: MessageReader<CopyStreamApiToken>, mut clipboard: ResMut<Clipboard>) {
    if requests.read().count() == 0 {
        return;
    }
    let copied = token::load_or_create().and_then(|token| {
        clipboard
            .set_text(token)
            .map_err(|failure| anyhow!("{failure}"))
    });
    match copied {
        Ok(()) => info!("Stream API token copied to the clipboard"),
        Err(failure) => warn!("Stream API token cannot be copied: {failure:#}"),
    }
}

/// Starts the server with its token.
fn start(preferences: &StreamApiPreferences) -> Result<(Server, String)> {
    let token = token::load_or_create()?;
    let server = Server::bind(preferences.port)?;
    info!(
        "Stream API listens on 127.0.0.1:{}; the token is in {}",
        preferences.port,
        token::path()?.display()
    );
    Ok((server, token))
}

/// Follows the preferences and handles the messages of the clients.
fn serve(mut api: ResMut<StreamApi>, preferences: Res<Preferences>) {
    let wanted = &preferences.stream_api;
    if api.applied.as_ref() != Some(wanted) {
        // A change between the two active values keeps the connections.
        let keep = wanted.access != StreamApiAccess::Off
            && api
                .applied
                .as_ref()
                .is_some_and(|applied| applied.port == wanted.port);
        if !keep || api.server.is_none() {
            if api.server.take().is_some() {
                info!("Stream API stops");
            }
            if wanted.access != StreamApiAccess::Off {
                match start(wanted) {
                    Ok(server) => api.server = Some(server),
                    Err(failure) => warn!("Stream API cannot start: {failure:#}"),
                }
            }
        }
        api.applied = Some(wanted.clone());
    }
    let Some((server, token)) = &mut api.server else {
        return;
    };
    let greeting = Greeting {
        token: token.clone(),
        actions_allowed: wanted.access == StreamApiAccess::Actions,
    };
    let requests = server.poll(&greeting);
    api.requests.extend(requests);
}

/// Holds the parts of the game that the topics show.
#[derive(SystemParam)]
struct GameView<'w, 's> {
    stack: Res<'w, State<SceneStack>>,
    localization: Res<'w, Localization>,
    memory: Option<Res<'w, GameMemory>>,
    catalog: Option<Res<'w, ItemCatalog>>,
    session: Option<Res<'w, RandomizerSession>>,
    battle: BattleView<'w, 's>,
    progress: ProgressView<'w, 's>,
    reverse: Res<'w, ReverseControls>,
    queue: Res<'w, ActionQueue>,
    game_overs: Res<'w, GameOvers>,
}

impl GameView<'_, '_> {
    /// Returns the value of a topic; `None` until the game data loads.
    ///
    /// Without a running game every topic has its empty value.
    fn topic(&mut self, topic: Topic, allowed: bool) -> Option<TopicState> {
        let memory = &self.memory.as_ref()?.memory;
        let catalog = &self.catalog.as_ref()?.0;
        let scene = &self.stack.get().active;
        let runs = snapshot::game_runs(scene);
        let language = &self.localization.language;
        Some(match topic {
            Topic::Game => TopicState::Game(snapshot::game(
                memory,
                scene,
                self.session.is_some(),
                allowed && actions::accepts_actions(scene),
                language,
            )),
            Topic::Party if runs => TopicState::Party(snapshot::party(
                memory,
                catalog,
                &self.battle.party(),
                language,
            )),
            Topic::Party => TopicState::Party(PartyState::default()),
            Topic::Battle => TopicState::Battle(snapshot::battle(&self.battle, language)),
            Topic::Randomizer => {
                let progress = if runs { self.progress.read() } else { None };
                TopicState::Randomizer(snapshot::randomizer(progress))
            }
            Topic::Effects => {
                let reverse = self.reverse.remaining().as_secs_f32().ceil();
                TopicState::Effects(EffectsState {
                    reverse_controls_seconds: reverse as u32,
                    queue: self.queue.list(),
                })
            }
            Topic::Run => {
                let mut run = RunState {
                    game_overs: self.game_overs.0,
                    ..RunState::default()
                };
                if runs {
                    run.battles = memory.battle_count();
                    run.escapes = memory.battle_escape_count();
                    run.bosses_defeated = self.session.as_ref().map_or(0, |session| {
                        u32::try_from(session.state.defeated.len()).unwrap_or(u32::MAX)
                    });
                }
                TopicState::Run(run)
            }
        })
    }
}

/// Sends the topics that clients want.
///
/// The server sends a value only to clients whose last value differs.
fn publish_topics(
    mut api: ResMut<StreamApi>,
    preferences: Res<Preferences>,
    mut game: GameView,
    time: Res<Time<Real>>,
    mut elapsed: Local<Duration>,
) {
    let Some((server, _)) = &mut api.server else {
        return;
    };
    *elapsed += time.delta();
    if *elapsed < PUBLISH_INTERVAL {
        return;
    }
    *elapsed = Duration::ZERO;
    let allowed = preferences.stream_api.access == StreamApiAccess::Actions;
    for topic in Topic::ALL {
        if !server.wants(topic) {
            continue;
        }
        if let Some(state) = game.topic(topic, allowed) {
            server.publish(&state);
        }
    }
}
