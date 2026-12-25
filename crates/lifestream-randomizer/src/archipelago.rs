//! Connects randomizer games to an Archipelago server.
//!
//! [`ArchipelagoClient`] holds the connection and polls it once per frame.
//! A connection has one of two purposes:
//!
//! - **New game:** [`ConnectArchipelago`] from the connection window. After
//!   the connection, the client checks the definition version of the slot,
//!   scouts the items at the slot's locations and starts the game.
//! - **Session:** a randomizer session whose save holds a [`RemoteGame`]. The
//!   client connects with the saved login, refuses another seed, and retries
//!   with a growing pause after a lost connection. The game stays playable
//!   offline. [`ChangeArchipelagoLogin`] replaces the saved server and password.
//!
//! While connected with a session, the client:
//!
//! - sends every checked location of the save that the server has not got
//!   from this connection, so checks made offline arrive after a reconnect;
//! - writes [`ExternalItem`] for every received item from the save's
//!   received index on; delivery advances the index, so a reloaded older save
//!   receives the newer items again;
//! - sends the goal status after [`GoalReached`], and on every connection of a
//!   game that reached its goal;
//! - records the hints that townspeople show ([`HintShown`]);
//! - with the `death_link` option on, takes part in the Death Link: it sends
//!   [`PartyDied`] and writes [`DeathLinkReceived`] for the deaths of the
//!   other players.
//!
//! [`ArchipelagoStatus`] reports the state for the connection window and the
//! status materia.

use crate::connection::CONNECTION_OWNER;
use crate::death_link::{death_link_on, DeathLinkReceived, PartyDied};
use crate::hints::HintShown;
use crate::session::{ExternalItem, RandomizerSession, ReceivedIndex};
use crate::start::{start_game, RandomizerStartOverride};
use crate::RandomizerDefinition;

use archipelago_rs::{
    ClientStatus, Connection, ConnectionOptions, CreateAsHint, DeathLinkOptions, Error as ApError,
    Event, ItemHandling, LocatedItem,
};
use bevy::prelude::{
    Commands, Message, MessageReader, MessageWriter, NonSendMut, Res, ResMut, Resource,
};
use lifestream_app::game::GameMemory;
use lifestream_menu::option_list::OptionList;
use lifestream_menu::title::StartNewGame;
use lifestream_randomizer_logic::definition::{Character, Definition};
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::{RemoteGame, RemoteItem, SaveState, SAVE_SECTION};
use log::{error, info, warn};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::str::FromStr;
use std::time::{Duration, Instant};

/// Game name of the world.
const GAME: &str = "Lifestream";
/// Connection tag of the Death Link.
const DEATH_LINK_TAG: &str = "DeathLink";
/// Pause before the first retry after a lost connection.
const FIRST_RETRY: Duration = Duration::from_secs(2);
/// Longest pause between retries.
const LAST_RETRY: Duration = Duration::from_secs(60);

/// Holds the login of a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchipelagoLogin {
    /// Server address, such as `localhost:38281`; without a scheme the
    /// client tries `wss://`, then `ws://`.
    pub server: String,
    /// Slot name.
    pub slot: String,
    /// Room password; empty for none.
    pub password: String,
}

/// Requests a connection that starts a new Archipelago game.
///
/// The connection window writes it; the client replaces any connection.
#[derive(Message, Debug, Clone)]
pub struct ConnectArchipelago(pub ArchipelagoLogin);

/// Changes the login of the running Archipelago game and connects again.
///
/// The connection window writes it during a game. The slot stays, because the
/// checks of the game belong to it.
#[derive(Message, Debug, Clone)]
pub(crate) struct ChangeArchipelagoLogin {
    /// Server address with the port.
    pub server: String,
    /// Room password; empty for none.
    pub password: String,
}

/// Reports that the player reached the goal of the game.
///
/// Goal content writes it (the final fight and the Holy goal, R9; a
/// development option until then). The client sends the goal status now or
/// after the next connection.
#[derive(Message, Debug, Clone)]
pub struct GoalReached;

/// Requests [`GoalReached`] once an Archipelago session exists.
///
/// Development tools insert it, so that the goal status can be tested before
/// goal content exists.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ArchipelagoGoalTest;

/// Lists the connection states.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LinkState {
    /// No Archipelago game and no connection attempt.
    #[default]
    Off,
    /// A connection attempt runs, or the client waits for the scouted items.
    Connecting,
    /// The server accepted the slot.
    Connected,
    /// The connection failed or ended; sessions retry.
    Disconnected,
}

/// Reports the connection state.
///
/// The client writes it every frame; the connection window shows the message
/// and the status materia shows the state.
#[derive(Resource, Debug, Clone, Default)]
pub struct ArchipelagoStatus {
    /// Connection state.
    pub state: LinkState,
    /// Last error or state text; empty for none.
    pub message: String,
}

/// Holds the slot data that the world writes.
#[derive(Debug, Clone, Deserialize)]
struct SlotData {
    /// Definition version of the world as 16 hex digits.
    version: String,
    /// Option values of the slot.
    options: BTreeMap<String, OptionValue>,
    /// Key of the start location.
    #[serde(default)]
    start: String,
    /// Characters of the start roster; the first one leads.
    #[serde(default)]
    roster: Vec<Character>,
    /// Keys of the area key items of the open areas.
    #[serde(default)]
    open_keys: Vec<String>,
    /// Boss location id by site location id of the boss shuffle.
    #[serde(default, deserialize_with = "map_from_json")]
    boss_map: BTreeMap<u32, u32>,
    /// Placed formation id by site formation id of the enemy shuffle.
    #[serde(default, deserialize_with = "map_from_json")]
    formation_map: BTreeMap<u16, u16>,
    /// Area destination by trigger destination of the entrance shuffle.
    #[serde(default, deserialize_with = "map_from_json")]
    entrance_map: BTreeMap<u8, u8>,
}

/// Reads a site map of the slot data: the boss, formation or entrance map.
///
/// JSON object keys are strings, so the world sends each site id as a
/// decimal string. A key that is not a number of the id type fails the slot
/// data.
fn map_from_json<'de, D, T>(deserializer: D) -> Result<BTreeMap<T, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + FromStr + Ord,
    T::Err: Display,
{
    BTreeMap::<String, T>::deserialize(deserializer)?
        .into_iter()
        .map(|(site, placed)| {
            site.parse()
                .map(|site| (site, placed))
                .map_err(|error| D::Error::custom(format!("site {site}: {error}")))
        })
        .collect()
}

/// Lists what a connection is for.
enum Purpose {
    /// Starts a new game once the scouted items arrive.
    NewGame,
    /// Serves the running session.
    Session {
        /// Seed name of the saved game; another seed is refused.
        seed_name: String,
    },
}

/// Returns the next scout result, or `None` while it is pending.
type ScoutPoll = Box<dyn FnMut() -> Option<Result<Vec<LocatedItem>, ApError>>>;

/// Holds a connection and its progress.
struct Link {
    /// Connection to the server.
    connection: Connection<SlotData>,
    /// Login of the connection.
    login: ArchipelagoLogin,
    /// What the connection is for.
    purpose: Purpose,
    /// Pending scout of a new game.
    scout: Option<ScoutPoll>,
    /// Location ids of the slot, known after the connection.
    slot_locations: BTreeSet<u32>,
    /// Locations sent on this connection.
    sent: BTreeSet<u32>,
    /// Pause before the next retry and when it ends; `None` while connected or connecting.
    retry: Option<(Duration, Instant)>,
    /// Whether the goal status waits for a connection.
    goal_pending: bool,
    /// Whether the slot was refused, for example for another seed; the link
    /// stops polling and no retry follows.
    refused: bool,
    /// Whether the connection carries the Death Link tag.
    death_link: bool,
}

impl Link {
    /// Starts a connection.
    fn new(login: ArchipelagoLogin, purpose: Purpose) -> Self {
        Self {
            connection: connect(&login),
            login,
            purpose,
            scout: None,
            slot_locations: BTreeSet::new(),
            sent: BTreeSet::new(),
            retry: None,
            goal_pending: false,
            refused: false,
            death_link: false,
        }
    }
}

/// Holds the Archipelago connection; a non-send resource, because the
/// connection is not `Sync`.
#[derive(Default)]
pub(crate) struct ArchipelagoClient {
    /// Current connection; `None` without an Archipelago game or request.
    link: Option<Link>,
}

/// Returns a new connection for the login.
fn connect(login: &ArchipelagoLogin) -> Connection<SlotData> {
    let mut options = ConnectionOptions::new().receive_items(ItemHandling::OtherWorlds {
        // Items of this world apply when the game checks their location, also offline.
        own_world: false,
        starting_inventory: true,
    });
    if !login.password.is_empty() {
        options = options.password(login.password.clone());
    }
    Connection::new(
        login.server.clone(),
        login.slot.clone(),
        Some(GAME),
        options,
    )
}

/// Returns the save state of a new game from the scouted items of the slot.
fn new_game_state(
    definition: &Definition,
    login: &ArchipelagoLogin,
    seed_name: &str,
    this_slot: u32,
    slot_data: &SlotData,
    scouted: &[LocatedItem],
) -> SaveState {
    let mut placement = BTreeMap::new();
    let mut items = BTreeMap::new();
    for located in scouted {
        let Ok(location) = u32::try_from(located.location().id()) else {
            warn!(
                "Archipelago location id {} is out of range",
                located.location().id()
            );
            continue;
        };
        // Items of other games can have ids above the range of this world;
        // only the items of this world need their id.
        let own = (located.receiver().slot() == this_slot)
            .then(|| u32::try_from(located.item().id()).ok())
            .flatten()
            .filter(|item| {
                definition
                    .items
                    .iter()
                    .any(|candidate| candidate.id == *item)
            });
        if let Some(item) = own {
            placement.insert(location, item);
        } else {
            items.insert(
                location,
                RemoteItem {
                    name: located.item().name().to_string(),
                    player: located.receiver().alias().to_string(),
                },
            );
        }
    }
    SaveState {
        options: slot_data.options.clone(),
        start: slot_data.start.clone(),
        roster: slot_data.roster.clone(),
        open_keys: slot_data.open_keys.clone(),
        boss_map: slot_data.boss_map.clone(),
        formation_map: slot_data.formation_map.clone(),
        entrance_map: slot_data.entrance_map.clone(),
        placement,
        remote: Some(RemoteGame {
            server: login.server.clone(),
            slot: login.slot.clone(),
            password: login.password.clone(),
            seed_name: seed_name.to_string(),
            items,
        }),
        ..SaveState::default()
    }
}

/// Stores a changed login in the running game and drops the connection.
///
/// [`poll_archipelago`] runs after it and connects with the stored login. The
/// next save of the game keeps the login.
pub(crate) fn change_login(
    mut client: NonSendMut<ArchipelagoClient>,
    mut changes: MessageReader<ChangeArchipelagoLogin>,
    session: Option<ResMut<RandomizerSession>>,
    mut memory: ResMut<GameMemory>,
    mut status: ResMut<ArchipelagoStatus>,
) {
    let Some(change) = changes.read().last() else {
        return;
    };
    let Some(mut session) = session else {
        return;
    };
    let Some(remote) = session.state.remote.as_mut() else {
        return;
    };
    remote.server = change.server.clone();
    remote.password = change.password.clone();
    if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
        error!("Randomizer save section: {failure:#}");
    }
    client.link = None;
    status.message = "Connecting...".to_string();
}

/// Polls the connection, starts new games and serves the session.
///
/// Runs every update before the session systems queue the external items.
#[allow(clippy::too_many_arguments)]
pub(crate) fn poll_archipelago(
    mut client: NonSendMut<ArchipelagoClient>,
    mut requests: MessageReader<ConnectArchipelago>,
    mut goals: MessageReader<GoalReached>,
    mut hints: MessageReader<HintShown>,
    mut party_deaths: MessageReader<PartyDied>,
    mut linked_deaths: MessageWriter<DeathLinkReceived>,
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    start_override: Option<Res<RandomizerStartOverride>>,
    mut status: ResMut<ArchipelagoStatus>,
    mut items: MessageWriter<ExternalItem>,
    mut starts: MessageWriter<StartNewGame>,
    window: Option<Res<OptionList>>,
    goal_test: Option<Res<ArchipelagoGoalTest>>,
    mut commands: Commands,
) {
    if let Some(ConnectArchipelago(login)) = requests.read().last() {
        info!("Archipelago connects to {} as {}", login.server, login.slot);
        client.link = Some(Link::new(login.clone(), Purpose::NewGame));
        status.message = "Connecting...".to_string();
    }
    // Closing the connection window drops a connection that has not started a game.
    let window_open = window.is_some_and(|window| window.owner == CONNECTION_OWNER);
    if !window_open
        && client
            .link
            .as_ref()
            .is_some_and(|link| matches!(link.purpose, Purpose::NewGame))
    {
        client.link = None;
        status.message.clear();
    }
    let remote = session
        .as_ref()
        .and_then(|session| session.state.remote.as_ref());
    // The link follows the session: a session of another slot replaces it,
    // and the end of a session (title screen, vanilla save) ends it.
    let follows = match (&client.link, session.is_some(), remote) {
        (Some(link), _, Some(remote)) => {
            link.login.server == remote.server
                && link.login.slot == remote.slot
                && matches!(&link.purpose, Purpose::Session { seed_name } if *seed_name == remote.seed_name)
        }
        // A local game ends the link, unless it is about to start a new game.
        (Some(link), true, None) => matches!(link.purpose, Purpose::NewGame),
        // Without a session the link stays: the title screen, or a new game
        // whose memory is not active yet.
        (Some(_), false, None) => true,
        (None, _, None) => true,
        (None, _, Some(_)) => false,
    };
    if !follows {
        client.link = remote.map(|remote| {
            let login = ArchipelagoLogin {
                server: remote.server.clone(),
                slot: remote.slot.clone(),
                password: remote.password.clone(),
            };
            info!(
                "Archipelago reconnects to {} as {}",
                login.server, login.slot
            );
            Link::new(
                login,
                Purpose::Session {
                    seed_name: remote.seed_name.clone(),
                },
            )
        });
    }
    let mut goal = goals.read().count() > 0;
    if goal_test.is_some() && remote.is_some() {
        info!("Archipelago goal test");
        goal = true;
        commands.remove_resource::<ArchipelagoGoalTest>();
    }
    let Some(link) = client.link.as_mut() else {
        status.state = LinkState::Off;
        return;
    };
    link.goal_pending |= goal;
    if link.refused {
        status.state = LinkState::Disconnected;
        return;
    }

    if link.connection.is_disconnected() {
        if link.refused || matches!(link.purpose, Purpose::NewGame) {
            status.state = LinkState::Disconnected;
            return;
        }
        let now = Instant::now();
        match link.retry {
            None => link.retry = Some((FIRST_RETRY, now + FIRST_RETRY)),
            Some((pause, at)) if now >= at => {
                let next = (pause * 2).min(LAST_RETRY);
                link.retry = Some((next, now + next));
                link.connection = connect(&link.login);
                link.sent.clear();
                link.death_link = false;
            }
            Some(_) => {}
        }
        status.state = LinkState::Disconnected;
        return;
    }

    let mut deaths = Vec::new();
    for event in link.connection.update() {
        match event {
            Event::DeathLink { source, cause, .. } => {
                deaths.push(DeathLinkReceived { source, cause })
            }
            Event::Connected => {
                link.retry = None;
                status.message.clear();
                // The goal can be reached offline, also before the game was saved and loaded.
                link.goal_pending |= matches!(link.purpose, Purpose::Session { .. })
                    && session
                        .as_ref()
                        .is_some_and(|session| session.state.goal_reached);
                on_connected(link, &definition.0, &mut status);
            }
            Event::Error(_) => {
                let message = format!("{}", link.connection.err());
                error!("Archipelago: {message}");
                status.message = message;
            }
            _ => {}
        }
    }
    if link.connection.is_disconnected() {
        status.state = LinkState::Disconnected;
        return;
    }
    if !link.connection.is_connected() {
        status.state = LinkState::Connecting;
        return;
    }

    if let Some(poll) = link.scout.as_mut() {
        status.state = LinkState::Connecting;
        let Some(result) = poll() else {
            return;
        };
        link.scout = None;
        let scouted = match result {
            Ok(scouted) => scouted,
            Err(failure) => {
                status.message = format!("Scout failed: {failure}");
                error!("Archipelago: {}", status.message);
                return;
            }
        };
        let Some(ap) = link.connection.client() else {
            return;
        };
        let seed_name = ap.seed_name().to_string();
        let state = new_game_state(
            &definition.0,
            &link.login,
            &seed_name,
            ap.this_player().slot(),
            ap.slot_data(),
            &scouted,
        );
        info!(
            "Archipelago game of seed {seed_name} with {} own and {} remote items",
            state.placement.len(),
            state.remote.as_ref().map_or(0, |remote| remote.items.len())
        );
        start_game(&mut starts, start_override.as_deref(), &definition, state);
        // The main screen closes the list when it unloads.
        link.purpose = Purpose::Session { seed_name };
        status.state = LinkState::Connecting;
        return;
    }
    status.state = LinkState::Connected;

    let Some(session) = session else {
        return;
    };
    let Some(ap) = link.connection.client_mut() else {
        return;
    };
    let death_link = death_link_on(&session, &definition);
    if link.death_link != death_link {
        let tags: &[&str] = if death_link { &[DEATH_LINK_TAG] } else { &[] };
        match ap.update_connection(None, Some(tags.iter().copied())) {
            Ok(()) => link.death_link = death_link,
            Err(failure) => error!("Archipelago Death Link tag: {failure}"),
        }
    }
    if link.death_link {
        // The server sends a death to every linked client, the sender too.
        let own = ap.this_player().alias().to_string();
        linked_deaths.write_batch(deaths.into_iter().filter(|death| death.source != own));
        if party_deaths.read().count() > 0 {
            let options = DeathLinkOptions::new().cause(format!("{own}'s party fell."));
            match ap.death_link(options) {
                Ok(()) => info!("Archipelago Death Link sent"),
                Err(failure) => error!("Archipelago Death Link: {failure}"),
            }
        }
    }
    let unsent: Vec<i64> = session
        .state
        .checked
        .iter()
        .filter(|location| link.slot_locations.contains(location) && !link.sent.contains(location))
        .map(|location| i64::from(*location))
        .collect();
    if !unsent.is_empty() {
        match ap.mark_checked(unsent.iter().copied()) {
            Ok(()) => link
                .sent
                .extend(unsent.iter().filter_map(|id| u32::try_from(*id).ok())),
            Err(failure) => error!("Archipelago checks: {failure}"),
        }
    }
    let hinted: Vec<i64> = hints.read().map(|hint| i64::from(hint.location)).collect();
    if !hinted.is_empty() {
        // The receiver of the scout is dropped; the server records the hint.
        drop(ap.scout_locations(hinted, CreateAsHint::New));
    }
    if link.goal_pending {
        match ap.set_status(ClientStatus::Goal) {
            Ok(()) => {
                info!("Archipelago goal sent");
                link.goal_pending = false;
            }
            Err(failure) => error!("Archipelago goal: {failure}"),
        }
    }
    // Items already queued in this session wait for delivery; the rest
    // follow the save's received index.
    let next = session
        .pending
        .iter()
        .filter_map(|pending| pending.index.map(|received| received.index))
        .max()
        .map_or(session.state.received, |index| index + 1)
        .max(session.state.received);
    for received in ap.received_items().iter().skip(next as usize) {
        let (Ok(item), Ok(index)) = (
            u32::try_from(received.item().id()),
            u32::try_from(received.index()),
        ) else {
            warn!("Archipelago item id or index out of range");
            continue;
        };
        items.write(ExternalItem {
            item,
            sender: received.sender().alias().to_string(),
            index: Some(ReceivedIndex {
                index,
                // Negative locations mark the starting inventory and the
                // cheat console.
                from_check: received.location().id() >= 0,
            }),
        });
    }
}

/// Checks the slot after the server accepted it and starts the scout of a new game.
fn on_connected(link: &mut Link, definition: &Definition, status: &mut ArchipelagoStatus) {
    let Some(ap) = link.connection.client_mut() else {
        return;
    };
    let version = format!("{:016x}", definition.version);
    let refusal = if ap.slot_data().version != version {
        Some(format!(
            "The slot has definition {}, the game {version}.",
            ap.slot_data().version
        ))
    } else {
        match &link.purpose {
            Purpose::Session { seed_name } if seed_name != ap.seed_name() => {
                Some("This room has another seed.".to_string())
            }
            _ => None,
        }
    };
    if let Some(message) = refusal {
        error!("Archipelago: {message}");
        status.message = message;
        // The connection stays open but unpolled; no check or item passes.
        link.refused = true;
        return;
    }
    link.slot_locations = ap
        .checked_locations()
        .chain(ap.unchecked_locations())
        .filter_map(|location| u32::try_from(location.id()).ok())
        .collect();
    info!(
        "Archipelago connected to seed {} with {} locations",
        ap.seed_name(),
        link.slot_locations.len()
    );
    if matches!(link.purpose, Purpose::NewGame) {
        let ids: Vec<i64> = link
            .slot_locations
            .iter()
            .map(|id| i64::from(*id))
            .collect();
        let receiver = ap.scout_locations(ids, CreateAsHint::No);
        link.scout = Some(Box::new(move || receiver.try_recv().ok()));
    }
}
