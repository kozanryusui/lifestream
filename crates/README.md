# Purpose

- Hold the library crates of the workspace. Each directory has the name of its package.
- The `lifestream` binary, `tools` and `test2` live at the repository root.

# Responsibilities

- Data access: parsers, the virtual file system and the game state, without the Bevy engine.
- Script VMs: field, world and battle AI interpreters that talk to the engine through typed host interfaces.
- Engine: the Bevy application core, rendering, media and the scene crates.

# Key Files

| Layer | Crate | Content |
| --- | --- | --- |
| Data | `lifestream-fixed` | Q12 fixed-point factors and vectors, angles in `0x1000` units per turn and the named sine, arctangent and vector variants of the original routines |
| Data | [lifestream-formats](lifestream-formats/README.md) | Parsers and writers of the game file formats, game-domain value types |
| Data | [lifestream-vfs](lifestream-vfs/README.md) | Virtual file system over loose files and LGP archives, installation discovery |
| Data | [lifestream-state](lifestream-state/README.md) | Game memory, catalogs, persistence and save codecs |
| Data | `lifestream-types` | Value types that the VMs emit and the engine reads: frame durations, fades, sounds, windows, menu requests, movies |
| VM | [lifestream-vm-field](lifestream-vm-field/README.md) | Field script VM |
| VM | [lifestream-vm-world](lifestream-vm-world/src/README.md) | World script VM |
| VM | [lifestream-vm-battle](lifestream-vm-battle/src/README.md) | Battle AI compilation and execution |
| Data | `lifestream-randomizer-logic` | Randomizer definition (items, locations, regions, rules), reachability and the APWorld JSON |
| Data | `lifestream-api-protocol` | Messages of the stream API and their AsyncAPI and JSON Schema documents |
| VM | `lifestream-lang` | test2 language core: syntax, diagnostics, saved memory names, field language compiler and decompiler |
| Engine | [lifestream-app](lifestream-app/src/README.md) | Scene stack, boot states, input, preferences, game memory resources |
| Engine | `lifestream-media` | Audio playback and movie decoding |
| Engine | [lifestream-render](lifestream-render/src/README.md) | Model materials, render layers and camera passes |
| Engine | [lifestream-ui](lifestream-ui/src/README.md) | UI toolkit: cameras, windows, text, gauges, dialogs and fades |
| Engine | `lifestream-randomizer` | Randomizer plugin: main screen variant, start profile, field patches, location checks and item grants |
| Engine | [lifestream-localization](lifestream-localization/src/README.md) | Executable and Lifestream text of each language |
| Engine | `lifestream-api` | Stream API: WebSocket server, access token, game state topics, events and the action queue |
| Scene | [lifestream-field](lifestream-field/src/README.md) | Field exploration and field VM hosting |
| Scene | [lifestream-worldmap](lifestream-worldmap/src/README.md) | World map simulation and world VM hosting |
| Scene | [lifestream-battle](lifestream-battle/src/README.md) | Battle simulation, presentation and the effect engine |
| Scene | [lifestream-battle-visuals](lifestream-battle-visuals/src/README.md) | Battle effect definitions |
| Scene | [lifestream-menu](lifestream-menu/src/README.md) | Party menus, shops, tutorials and save browsers |
| Scene | [lifestream-credits](lifestream-credits/src/README.md) | Startup attract sequence and ending credits |
| Scene | `lifestream-minigame-*` | [Bike](lifestream-minigame-bike/src/README.md), [chocobo race](lifestream-minigame-chocobo/src/README.md), [Speed Square](lifestream-minigame-coaster/src/README.md), [Fort Condor](lifestream-minigame-condor/src/README.md), [snowboard](lifestream-minigame-snowboard/src/README.md), [submarine](lifestream-minigame-submarine/src/README.md); `lifestream-minigame-kit` holds the shared scene schedule, clock switch and run guard |

# VM hosts

Each VM talks to its scene crate through a host trait. The traits differ
because the scripts use the engine in different ways:

| VM | Host | Shape |
| --- | --- | --- |
| Field | `FieldHost` | Many entity scripts run each tick and wait on each other. Reads (keys, positions, operation status) answer at once. Requests come as domain command enums. The field host applies placements, facing, fades, camera and windows in the tick, because later opcodes of the same tick read them. It forwards the other commands as `FieldScript<T>` streams, which the consumers apply after the tick. Scripts poll completion through status reads and completion signals. |
| World | `WorldHost` | Each call returns a `Result` and changes physical state before the next instruction, because world scripts query positions, terrain and system values between instructions. Events come from the preceding physics phase. |
| Battle | `BattleHost` | AI scripts run to the end within the battle frame and read and write combat values in place. Actions and texts go to latched output queues that the battle schedule consumes. |

# Integration Links

- Workspace root: [`../README.md`](../README.md)
- Game binary: [`../lifestream/README.md`](../lifestream/README.md)
- Inspection and generation commands: [`../tools/README.md`](../tools/README.md)
