# Stream API

The stream API lets other programs read the state of a running game and
trigger actions in it, such as a trap or a healed party. Use it for stream
overlays, chat commands and channel rewards.

The game has no connection to a streaming platform. A separate program
connects to the platform and to the game.

- [Setup](#setup)
- [Connection](#connection)
- [Topics](#topics)
- [Events](#events)
- [Actions](#actions)
- [Schema and code generation](#schema-and-code-generation)
- [Versions](#versions)

## Setup

Set `Stream API` in the [Options window](features.md#options-window):

| Value | Effect |
| --- | --- |
| Off | No server runs. This is the default. |
| Read only | Programs read the game state. Waiting actions stay in the queue. |
| Read and actions | Programs also trigger actions. |

Programs need an access token. OK on the row copies it to the clipboard. The
token is also in the file `stream-api-token.txt` in the settings folder:

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\lifestream` |
| Linux | `~/.config/lifestream` |

Do not show the token on a stream. Delete the file and restart the game to
get a new token.

[api/example/overlay.html](../api/example/overlay.html) is a small party
overlay that you can use as an OBS browser source. The top of the file
explains how to add the token.

## Connection

- The server is a WebSocket at `ws://127.0.0.1:7778`. Only programs on the
  same computer reach it.
- `stream_api.port` in `preferences.json` in the settings folder sets another
  port. Change it while the game is closed.
- Every message is a JSON object in one text message. The field `type`
  selects the message.

The client sends `hello` first:

```json
{
  "type": "hello",
  "protocol": 1,
  "token": "<token>",
  "client": "My overlay",
  "topics": ["game", "party"],
  "events": true
}
```

The game answers with `welcome` and then sends every requested topic:

```json
{"type": "welcome", "protocol": 1, "game_version": "0.2.0", "actions_allowed": true, "actions": ["trap", "heal_party"]}
{"type": "state", "state": {"topic": "game", "data": {"mode": "normal", "scene": "field", "...": "..."}}}
```

The game closes the connection when:

- the token or the protocol version is wrong; an `error` message comes first
- no `hello` arrives within 5 seconds
- a message is larger than 64 KiB
- the client does not read its messages, and 4 MiB wait for it

At most 8 clients connect at the same time.

## Topics

| Topic | Content |
| --- | --- |
| `game` | Normal or randomizer game, scene, place, play time, gil, and whether actions run now |
| `party` | Name, level, HP, MP, limit gauge, statuses, stats, equipment and materia of each party member |
| `battle` | Formation, and the name, level, HP, MP, statuses and stats of each enemy |
| `randomizer` | Goal and its conditions, checked locations per area, owned progression items |
| `effects` | Remaining time of Reverse Controls and the waiting actions |
| `run` | Battles, escapes, game overs and defeated bosses |

A `state` message always has the full value of its topic, so a client only
replaces the old value. The game sends a topic when it changed, at most 10
times per second. While the title screen shows, the topics are empty.

The API never tells which item is at a location that the player did not check.

## Events

A client with `"events": true` in `hello` gets an `event` message when
something happens:

| Event | Reported when |
| --- | --- |
| `game_loaded` | A game was loaded or started |
| `battle_started` | A battle starts |
| `battle_won` | The party wins a battle. Fights that follow each other without a break count as one, with the last formation |
| `battle_left` | A battle ends without a victory or a game over |
| `character_died` | A party member dies in battle |
| `limit_used` | A party member uses a limit break |
| `level_up` | A character reaches a new level |
| `game_over` | The game over screen opens |
| `boss_defeated` | A boss of the randomizer is defeated for the first time |
| `location_checked` | A randomizer location is checked |
| `item_received` | An item from another player arrives |
| `goal_reached` | The goal of the randomizer game is reached |

```json
{"type": "event", "event": {"name": "limit_used", "character": "cloud", "character_name": "Cloud"}}
```

## Actions

An `action` message has an id that the client selects, the action, and
optionally the name of the viewer who triggered it:

```json
{"type": "action", "id": "reward-17", "viewer": "Alice", "action": {"name": "trap", "trap": "frog"}}
```

When the message has a viewer, the game shows a line such as "Frog Trap from
Alice".

| Action | Parameters | Runs |
| --- | --- | --- |
| `trap` | `trap` | See the table of traps |
| `heal_party` | | At once; on the result screen of a battle it waits |
| `fill_limit` | | As `heal_party` |
| `give_gil` | `amount` | In the field or on the world map |
| `give_item` | `item`, `count` | In the field or on the world map |
| `give_materia` | `materia` | In the field or on the world map |
| `rename_character` | `character`, `new_name` | In the field or on the world map |
| `show_message` | `text` | At once |
| `play_sound` | `sound` | At once |

| Trap | Springs |
| --- | --- |
| `sound`, `depression`, `aggression`, `damage`, `limit_reset`, `reverse_controls` | At once; on the result screen of a battle they wait |
| `frog`, `mini`, `poison`, `slow`, `confusion` | In the current or the next battle |
| `gil_tax`, `ap_drain` | In the field or on the world map |
| `encounter`, `tonberry` | At the next step in a place with random battles |

[randomizer.md](randomizer.md) describes the effects of the traps. They also
work in normal games.

- `give_item` and `give_materia` refuse the items that open locations in the
  randomizer, in normal games too. Key items cannot be given.
- `rename_character` takes 1 to 9 letters of the game font. The character
  must have joined.

### Items and materia

A `list` message returns the ids for `give_item` and `give_materia`:

```json
{"type": "list", "list": "items"}
{"type": "list_entries", "list": "items", "entries": [{"id": 0, "name": "Potion", "kind": "item", "allowed": true}]}
```

- `list` is `items` or `materia`.
- `name` is in the language of the game. The ids are the same in all
  languages, so save the id and not the name.
- `kind` is `item`, `weapon`, `armor` or `accessory`, and for materia `magic`,
  `support`, `command`, `independent` or `summon`.
- `allowed` is false for the progression items that the game refuses.
- The list is also available at the title screen and with `Read only`.

### Progress of an action

The game answers with `action_status` messages:

| Status | Meaning |
| --- | --- |
| `queued` | The action waits for its moment |
| `applied` | The action ran |
| `rejected` | The action does not run; `reason` tells why |
| `cancelled` | The client withdrew the action |
| `expired` | Another game was loaded, or the game ended, before the action ran |

An accepted action always becomes `queued` first. The other four statuses are
final. A program that takes channel points can refund them after `rejected`,
`cancelled` and `expired`.

- `{"type": "cancel", "id": "reward-17"}` withdraws a waiting action.
- At most 32 actions wait, of all clients together.
- Waiting actions are not saved.
- When a client disconnects, the game drops its waiting actions.

## Schema and code generation

The game generates these files from its message types:

| File | Content |
| --- | --- |
| [api/schema.json](../api/schema.json) | JSON Schema of all messages |
| [api/asyncapi.json](../api/asyncapi.json) | AsyncAPI 3.0 document with the connection, the directions and examples |

Each release has both files. [quicktype](https://quicktype.io) generates
classes from the schema:

```sh
quicktype -s schema api/schema.json -o messages.ts
quicktype -s schema api/schema.json -l c++ -o messages.hpp
quicktype -s schema api/schema.json -l java --package example -o java/Messages.java
```

The C++ code needs `json.hpp` of
[nlohmann/json](https://github.com/nlohmann/json), and the Java code needs
[Jackson](https://github.com/FasterXML/jackson).

The WebSocket connection is not part of the generated code. Browsers have
one, Java has `java.net.http.WebSocket`, and C++ needs a library.

## Versions

`protocol` in `hello` must be the version that the game uses, now 1. A new
version means that old clients no longer work.

New fields, topics, events and actions can appear without a new version. A
client must ignore what it does not know.
