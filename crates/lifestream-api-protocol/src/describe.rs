//! Describes the messages for the authors of client programs.
//!
//! [`json_schema`] returns the message types as JSON Schema for class
//! generators; [`async_api`] returns the AsyncAPI document of the connection,
//! which contains the same types. `tools api export` writes both files.
//!
//! # Schema shape
//!
//! Class generators work best with named types and plain string enums, so
//! [`simplify`] changes the derived schema without changing its meaning:
//!
//! - An enum of names becomes one `enum` list; the descriptions of the names
//!   move into the description of the type.
//! - Each variant of a tagged union becomes a definition of its own, such as
//!   `TrapAction` for the `trap` variant of `Action`.

use crate::action::{Action, ActionName, Trap};
use crate::event::Event;
use crate::message::{ActionStatus, ClientMessage, EntryKind, GameMessage, ListEntry, ListName};
use crate::state::{Character, GameMode, GameState, Scene, Topic, TopicState};
use crate::{DEFAULT_PORT, PROTOCOL_VERSION};

use anyhow::{Context, Result};
use schemars::generate::SchemaSettings;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{json, Map, Value};

/// Lists the message types as the schema root.
///
/// Class generators start from the root, so it reaches every type.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[expect(dead_code, reason = "only its schema is used")]
enum StreamApi {
    /// A message from the client to the game.
    Client(ClientMessage),
    /// A message from the game to the client.
    Game(GameMessage),
}

/// Returns the JSON Schema (draft 7) of the messages.
pub fn json_schema() -> Result<Value> {
    let schema = SchemaSettings::draft07()
        .into_generator()
        .into_root_schema_for::<StreamApi>();
    let mut root = schema.to_value();
    let object = root.as_object_mut().context("schema root is no object")?;
    let definitions = object
        .get_mut("definitions")
        .and_then(Value::as_object_mut)
        .context("schema has no definitions")?;
    simplify(definitions)?;
    object.insert("title".to_string(), json!("StreamApi"));
    object.insert(
        "description".to_string(),
        json!("Messages of the Lifestream stream API."),
    );
    Ok(root)
}

/// Rewrites the definitions into the shape that class generators expect.
fn simplify(definitions: &mut Map<String, Value>) -> Result<()> {
    let mut variants = Map::new();
    for (name, definition) in definitions.iter_mut() {
        let Some(object) = definition.as_object_mut() else {
            continue;
        };
        let Some(Value::Array(choices)) = object.remove("oneOf") else {
            continue;
        };
        if choices.iter().all(|choice| {
            choice.get("const").is_some_and(Value::is_string) || choice.get("enum").is_some()
        }) {
            let (names, text) = merge_names(&choices);
            let description = object
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let description = format!("{description}\n\n{text}").trim().to_string();
            object.insert("description".to_string(), json!(description));
            object.insert("type".to_string(), json!("string"));
            object.insert("enum".to_string(), Value::Array(names));
            continue;
        }
        let mut references = Vec::new();
        for choice in choices {
            let tag =
                tag_value(&choice).with_context(|| format!("a variant of {name} has no tag"))?;
            let variant = format!("{}{name}", pascal_case(tag));
            references.push(json!({ "$ref": format!("#/definitions/{variant}") }));
            let mut choice = choice;
            if let Some(choice) = choice.as_object_mut() {
                choice.insert("title".to_string(), json!(variant));
            }
            variants.insert(variant, choice);
        }
        object.insert("oneOf".to_string(), Value::Array(references));
    }
    definitions.extend(variants);
    Ok(())
}

/// Returns the names of an enum and a text that lists their descriptions.
///
/// The derived schema groups names without a description in one entry.
fn merge_names(choices: &[Value]) -> (Vec<Value>, String) {
    let mut names = Vec::new();
    let mut lines = Vec::new();
    for choice in choices {
        if let Some(Value::Array(group)) = choice.get("enum") {
            names.extend(group.iter().cloned());
        }
        if let Some(Value::String(name)) = choice.get("const") {
            names.push(json!(name));
            if let Some(Value::String(description)) = choice.get("description") {
                let description = description.replace('\n', " ");
                lines.push(format!("- `{name}`: {description}"));
            }
        }
    }
    (names, lines.join("\n"))
}

/// Returns the fixed string property that tells the variants of a union apart.
fn tag_value(variant: &Value) -> Option<&str> {
    variant
        .get("properties")?
        .as_object()?
        .values()
        .find_map(|property| property.get("const")?.as_str())
}

/// Converts a `snake_case` name to `PascalCase`.
fn pascal_case(name: &str) -> String {
    name.split('_')
        .flat_map(|word| {
            let mut letters = word.chars();
            let first = letters.next().map(|letter| letter.to_ascii_uppercase());
            first.into_iter().chain(letters)
        })
        .collect()
}

/// Returns the AsyncAPI 3.0 document of the connection and its messages.
///
/// The document describes the game: it receives the client messages and
/// sends the game messages.
pub fn async_api() -> Result<Value> {
    let schema = json_schema()?;
    let definitions = schema
        .get("definitions")
        .and_then(Value::as_object)
        .context("schema has no definitions")?;
    let mut messages = Map::new();
    let received = add_messages(
        &mut messages,
        definitions,
        "ClientMessage",
        &client_examples(),
    )?;
    let sent = add_messages(&mut messages, definitions, "GameMessage", &game_examples())?;
    let channel_messages: Map<String, Value> = messages
        .keys()
        .map(|name| {
            let reference = json!({ "$ref": format!("#/components/messages/{name}") });
            (name.clone(), reference)
        })
        .collect();
    let mut schemas = Value::Object(definitions.clone());
    move_references(&mut schemas);
    Ok(json!({
        "asyncapi": "3.0.0",
        "info": {
            "title": "Lifestream stream API",
            "version": format!("{PROTOCOL_VERSION}.0.0"),
            "description": "Lets programs on the same computer read the state of a running \
                game and trigger actions in it. The client connects, sends `hello` and \
                receives `welcome`, the wanted topics and events. The guide is \
                `doc/stream-api.md`.",
        },
        "defaultContentType": "application/json",
        "servers": {
            "local": {
                "host": format!("127.0.0.1:{DEFAULT_PORT}"),
                "protocol": "ws",
                "description": "The game accepts connections from the same computer only. \
                    The player can change the port.",
            },
        },
        "channels": {
            "game": {
                "address": "/",
                "description": "Each WebSocket text message holds one JSON object.",
                "messages": channel_messages,
            },
        },
        "operations": {
            "receive": {
                "action": "receive",
                "channel": { "$ref": "#/channels/game" },
                "summary": "Messages from the client to the game.",
                "messages": received,
            },
            "send": {
                "action": "send",
                "channel": { "$ref": "#/channels/game" },
                "summary": "Messages from the game to the client.",
                "messages": sent,
            },
        },
        "components": { "messages": messages, "schemas": schemas },
    }))
}

/// Adds a component message per variant of the union `union` and returns the
/// channel references of the added messages.
fn add_messages(
    messages: &mut Map<String, Value>,
    definitions: &Map<String, Value>,
    union: &str,
    examples: &[Value],
) -> Result<Vec<Value>> {
    let variants = definitions
        .get(union)
        .and_then(|definition| definition.get("oneOf"))
        .and_then(Value::as_array)
        .with_context(|| format!("{union} has no variants"))?;
    let mut references = Vec::new();
    for variant in variants {
        let name = variant
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|reference| reference.strip_prefix("#/definitions/"))
            .with_context(|| format!("a variant of {union} has no reference"))?;
        let definition = definitions
            .get(name)
            .with_context(|| format!("{name} is not defined"))?;
        let tag = tag_value(definition).with_context(|| format!("{name} has no tag"))?;
        let examples: Vec<Value> = examples
            .iter()
            .filter(|example| example.get("type").and_then(Value::as_str) == Some(tag))
            .map(|example| json!({ "payload": example }))
            .collect();
        messages.insert(
            tag.to_string(),
            json!({
                "name": tag,
                "summary": definition.get("description"),
                "payload": { "$ref": format!("#/components/schemas/{name}") },
                "examples": examples,
            }),
        );
        references.push(json!({ "$ref": format!("#/channels/game/messages/{tag}") }));
    }
    Ok(references)
}

/// Moves the schema references to the place of the schemas in the AsyncAPI document.
fn move_references(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if let Some(Value::String(reference)) = object.get_mut("$ref") {
                *reference = reference.replace("#/definitions/", "#/components/schemas/");
            }
            object.values_mut().for_each(move_references);
        }
        Value::Array(values) => values.iter_mut().for_each(move_references),
        _ => {}
    }
}

/// Converts example messages to JSON.
fn to_json<T: Serialize>(messages: Vec<T>) -> Vec<Value> {
    messages
        .iter()
        // Plain data with string keys always converts.
        .filter_map(|message| serde_json::to_value(message).ok())
        .collect()
}

/// Returns an example of every client message.
fn client_examples() -> Vec<Value> {
    to_json(vec![
        ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            token: "3f9a1c0d5e7b2468".to_string(),
            client: "My overlay".to_string(),
            topics: vec![Topic::Game, Topic::Party],
            events: true,
        },
        ClientMessage::Action {
            id: "redeem-17".to_string(),
            viewer: Some("Alice".to_string()),
            action: Action::Trap { trap: Trap::Frog },
        },
        ClientMessage::Action {
            id: "redeem-18".to_string(),
            viewer: Some("Bob".to_string()),
            action: Action::RenameCharacter {
                character: Character::Barret,
                new_name: "Bob".to_string(),
            },
        },
        ClientMessage::Cancel {
            id: "redeem-17".to_string(),
        },
        ClientMessage::List {
            list: ListName::Items,
        },
    ])
}

/// Returns an example of every game message.
fn game_examples() -> Vec<Value> {
    to_json(vec![
        GameMessage::Welcome {
            protocol: PROTOCOL_VERSION,
            game_version: "0.3.0".to_string(),
            actions_allowed: true,
            actions: ActionName::ALL.to_vec(),
        },
        GameMessage::State {
            state: TopicState::Game(GameState {
                mode: GameMode::Randomizer,
                scene: Scene::Field,
                location: "Kalm".to_string(),
                play_time_seconds: 1830,
                gil: 4200,
                actions_enabled: true,
            }),
        },
        GameMessage::Event {
            event: Event::LevelUp {
                character: Character::Tifa,
                character_name: "Tifa".to_string(),
                level: 21,
            },
        },
        GameMessage::ActionStatus {
            id: "redeem-17".to_string(),
            status: ActionStatus::Queued,
            reason: None,
        },
        GameMessage::ListEntries {
            list: ListName::Items,
            entries: vec![ListEntry {
                id: 0,
                name: "Potion".to_string(),
                kind: EntryKind::Item,
                allowed: true,
            }],
        },
        GameMessage::Error {
            reason: "the token is wrong".to_string(),
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    use anyhow::ensure;

    /// Every message of the schema has an example that parses back.
    #[test]
    fn examples_cover_the_messages() -> Result<()> {
        let document = async_api()?;
        let messages = document
            .pointer("/components/messages")
            .and_then(Value::as_object)
            .context("no messages")?;
        ensure!(messages.len() == 10, "{} messages", messages.len());
        for (name, message) in messages {
            let examples = message
                .get("examples")
                .and_then(Value::as_array)
                .context("no example list")?;
            ensure!(!examples.is_empty(), "{name} has no example");
        }
        for example in client_examples() {
            serde_json::from_value::<ClientMessage>(example)?;
        }
        for example in game_examples() {
            serde_json::from_value::<GameMessage>(example)?;
        }
        Ok(())
    }

    /// Every reference of the schema has a definition.
    #[test]
    fn references_resolve() -> Result<()> {
        fn check(value: &Value, root: &Value) -> Result<()> {
            if let Some(reference) = value.get("$ref").and_then(Value::as_str) {
                let pointer = reference.trim_start_matches('#');
                ensure!(root.pointer(pointer).is_some(), "{reference} is missing");
            }
            match value {
                Value::Object(object) => object.values().try_for_each(|value| check(value, root)),
                Value::Array(values) => values.iter().try_for_each(|value| check(value, root)),
                _ => Ok(()),
            }
        }
        let schema = json_schema()?;
        check(&schema, &schema)?;
        let document = async_api()?;
        check(&document, &document)
    }
}
