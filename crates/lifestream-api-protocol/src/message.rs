//! Defines the messages of both directions.
//!
//! Every message is a JSON object in one WebSocket text message. The `type`
//! field selects the message.

use crate::action::{Action, ActionName};
use crate::event::Event;
use crate::state::{Topic, TopicState};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A message from the client to the game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Opens the session. It must be the first message.
    Hello {
        /// Protocol version that the client uses.
        protocol: u32,
        /// Access token from the token file of the game.
        token: String,
        /// Name of the client program, for the log of the game.
        client: String,
        /// Topics that the client wants to receive.
        #[serde(default)]
        topics: Vec<Topic>,
        /// Whether the client wants to receive events.
        #[serde(default)]
        events: bool,
    },
    /// Requests an action.
    Action {
        /// Id that the client selects. The answers carry it. It must differ
        /// from the ids of the client's other unfinished actions.
        #[schemars(length(min = 1, max = 64))]
        id: String,
        /// Name of the viewer who triggered the action. The game shows it.
        #[serde(default)]
        #[schemars(length(max = 25))]
        viewer: Option<String>,
        /// Action to run.
        action: Action,
    },
    /// Withdraws an action that is still queued.
    Cancel {
        /// Id of the action.
        id: String,
    },
    /// Requests a list of the things that an action can give. The game
    /// answers with `list_entries`.
    List {
        /// List to send.
        list: ListName,
    },
}

/// The lists that a client can request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ListName {
    /// Items, weapons, armor and accessories for `give_item`.
    Items,
    /// Materia for `give_materia`.
    Materia,
}

/// An entry of a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListEntry {
    /// Id for the action.
    pub id: u16,
    /// Name in the language of the game.
    pub name: String,
    /// Kind of the item or materia.
    pub kind: EntryKind,
    /// Whether the game gives it; false for progression items of the
    /// randomizer. It does not tell whether the player allows actions.
    pub allowed: bool,
}

/// Kinds of items and materia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// Consumable item.
    Item,
    /// Weapon.
    Weapon,
    /// Armor.
    Armor,
    /// Accessory.
    Accessory,
    /// Magic materia.
    Magic,
    /// Support materia.
    Support,
    /// Command materia.
    Command,
    /// Independent materia.
    Independent,
    /// Summon materia.
    Summon,
}

/// A message from the game to the client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GameMessage {
    /// Accepts the session.
    Welcome {
        /// Protocol version of the game.
        protocol: u32,
        /// Version of the game.
        game_version: String,
        /// Whether the player allows actions.
        actions_allowed: bool,
        /// Actions that this game version knows.
        actions: Vec<ActionName>,
    },
    /// Carries the full value of a topic. The game sends it after `welcome`
    /// and after every change.
    State {
        /// Topic and its value.
        state: TopicState,
    },
    /// Reports an event.
    Event {
        /// Event that happened.
        event: Event,
    },
    /// Reports the progress of an action.
    ActionStatus {
        /// Id of the action, as the client sent it.
        id: String,
        /// Progress of the action.
        status: ActionStatus,
        /// Explanation of a rejected action; null for the other states.
        reason: Option<String>,
    },
    /// Answers `list` with all entries of the list, in the order of their ids.
    ListEntries {
        /// List that the client requested.
        list: ListName,
        /// Entries that exist in the game data.
        entries: Vec<ListEntry>,
    },
    /// Reports a message that the game does not accept. After an error during
    /// `hello` the game closes the connection.
    Error {
        /// Explanation for the author of the client.
        reason: String,
    },
}

/// Progress of an action. `applied`, `rejected`, `cancelled` and `expired`
/// are final.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActionStatus {
    /// The action waits for its moment.
    Queued,
    /// The action took effect.
    Applied,
    /// The game does not run the action; `reason` explains why.
    Rejected,
    /// The client withdrew the action.
    Cancelled,
    /// The game ended or another save was loaded before the action ran.
    Expired,
}
